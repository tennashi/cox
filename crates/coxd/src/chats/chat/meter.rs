//! What a chat's agent does, measured for the telemetry: how long its
//! turns take and how they end, how long until it first says something,
//! its tool calls, what it asks and how long the human takes to answer,
//! what it spends, and whether it starts.
//!
//! A [`Meter`] hears what the chat hears of its agent, and what the chat
//! sends it, and keeps what it [`Noted`]. It knows neither the chat's
//! project nor where the telemetry goes: the daemon, which knows both,
//! takes what was noted as it settles and records it.
//!
//! What is [`Noted`] is the one record of what happened, read twice: as
//! metrics ([`Measured::record`]), and as the spans of a trace
//! ([`Noted::spans`]). Both read the same lengths and the same words, so
//! a turn's histogram and its trace cannot tell two things. A span needs
//! what a metric does not, where it falls in time and in its trace, and
//! that is the [`Place`] beside what was measured.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use cox_acp::{CompactionTrigger, Microdollars, StopReason, Tokens, ToolKind};
use cox_core::entry::{CheckState, ToolCallResult};
use cox_core::store::Ended;

use crate::agent::{AgentEvent, Opened};
use crate::chats::chat::handover::{Brief, Did, Handover, Role, Tally};
use crate::chats::chat::waits::{Split, Wait};
use crate::chats::trigger::{By, Scope};
use crate::host::telemetry::traces::{Ids, Place, Span, Told};
use crate::host::telemetry::{Counter, Histogram, Telemetry};

/// What an agent asks that waits for an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Permission,
    Question,
}

impl Asked {
    const fn word(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Question => "question",
        }
    }
}

/// The most spans under one turn's: a turn of thousands of tool calls
/// would make a trace nothing draws. The turn's own span says how many
/// were left out.
pub const MOST_SPANS: u32 = 512;

/// One thing a [`Meter`] measured.
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    /// The agent's session opened, `took` after Cox started the agent,
    /// whose program was found, started and connected to after
    /// `connected`.
    Started {
        how: &'static str,
        took: Duration,
        connected: Option<Duration>,
    },
    /// The agent did not start, which it told `took` after Cox started
    /// it.
    NotStarted {
        took: Duration,
        connected: Option<Duration>,
    },
    /// A turn ended as `ended` says, in which the agent `did` this. The
    /// first turn of a subagent was `opened_by` the handover that asked
    /// for it.
    Turn {
        ended: Ended,
        /// How long it took after its line was sent, by what that went
        /// to.
        time: Split,
        did: Tally,
        opened_by: Option<Handover>,
    },
    /// The agent asked for a subagent, as `handover` says, which opened
    /// here as the chat numbered `child`, if it did.
    Handed {
        handover: Handover,
        child: Option<i64>,
    },
    /// The agent first said or did something this long after a turn's
    /// line was sent.
    FirstOutput(Duration),
    /// A tool call ended. It `took` this long, without what it `waited`
    /// for the human's permission.
    ToolCall {
        kind: Option<ToolKind>,
        result: ToolCallResult,
        took: Duration,
        waited: Duration,
    },
    /// The agent asked, and the human is to answer, or, with `by_policy`,
    /// the chat's setup answered in their place.
    Asks { asked: Asked, by_policy: bool },
    /// What the agent asked the human was `answered` or not after it
    /// `waited` this long.
    Waited {
        asked: Asked,
        answered: bool,
        waited: Duration,
    },
    /// A turn spent these tokens.
    Tokens(Tokens),
    /// The chat's sessions cost this much more.
    Cost(Microdollars),
    /// The agent told how full its context is, as a share of the whole.
    Context(f64),
    /// The agent compacted its context, which `took` this long when it
    /// told.
    Compacted {
        trigger: Option<CompactionTrigger>,
        failed: bool,
        took: Option<Duration>,
    },
    /// Something of the chat, which this names, could not be kept in the
    /// store.
    NotKept(&'static str),
    /// A trigger started to run on what happened in the chat.
    Fired {
        on: &'static str,
        by: &'static str,
        scope: Scope,
    },
    /// The run of a trigger that fired on `on` ended as `state` says,
    /// `took` after it started.
    TriggerRan {
        on: &'static str,
        by: &'static str,
        scope: Scope,
        state: CheckState,
        took: Duration,
    },
}

/// How a tool call ended, as the telemetry names it.
const fn ended_as(result: ToolCallResult) -> &'static str {
    match result {
        ToolCallResult::Completed => "completed",
        ToolCallResult::Failed => "failed",
        ToolCallResult::Cancelled => "cancelled",
    }
}

/// What started a compaction, as the telemetry names it.
const fn started_by(trigger: Option<CompactionTrigger>) -> &'static str {
    match trigger {
        Some(CompactionTrigger::Idle) => "idle",
        Some(CompactionTrigger::Automatic) => "automatic",
        Some(CompactionTrigger::Manual) => "manual",
        None => "",
    }
}

const fn completed_or(failed: bool) -> &'static str {
    if failed { "failed" } else { "completed" }
}

/// Whose triggers a trigger is among, as the telemetry names it.
const fn among(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Global => "global",
    }
}

/// How a trigger's run ended, as the telemetry names it, or none for one
/// that has not ended.
const fn ran_as(state: CheckState) -> Option<&'static str> {
    match state {
        CheckState::Passed => Some("passed"),
        CheckState::Failed => Some("failed"),
        CheckState::Broken => Some("broken"),
        CheckState::Waiting | CheckState::Running => None,
    }
}

impl Measured {
    /// Records it to `telemetry`, as of a chat that is `role` in the
    /// project named `project`.
    pub fn record(&self, telemetry: &Telemetry, project: &str, role: Role) {
        let yes_no = |yes| if yes { "yes" } else { "no" };
        match *self {
            Self::Started { how, took, .. } => {
                telemetry.record(
                    Histogram::StartDuration,
                    took.as_secs_f64(),
                    &[project, how],
                );
            }
            Self::NotStarted { .. } => telemetry.count(Counter::StartFailures, &[project]),
            Self::Turn { ended, time, .. } => {
                telemetry.lasted(
                    Histogram::TurnDuration,
                    time.whole(),
                    &[project, ended.word(), role.word()],
                );
                time.record(telemetry, role);
            }
            Self::Handed { handover, .. } => handover.record(telemetry, role),
            Self::FirstOutput(took) => {
                telemetry.record(Histogram::TurnFirstOutput, took.as_secs_f64(), &[project]);
            }
            Self::ToolCall {
                kind, result, took, ..
            } => {
                let tool = kind.map_or("", ToolKind::name);
                telemetry.count(
                    Counter::ToolCalls,
                    &[project, tool, ended_as(result), role.word()],
                );
                telemetry.record(Histogram::ToolDuration, took.as_secs_f64(), &[tool]);
            }
            Self::Asks { asked, by_policy } => {
                let by = if by_policy { "policy" } else { "human" };
                telemetry.count(Counter::Asks, &[project, asked.word(), by, role.word()]);
            }
            Self::Waited {
                asked,
                answered,
                waited,
            } => telemetry.record(
                Histogram::HumanWait,
                waited.as_secs_f64(),
                &[project, asked.word(), yes_no(answered)],
            ),
            Self::Tokens(tokens) => {
                for (token, spent) in [
                    ("input", tokens.input),
                    ("output", tokens.output),
                    ("cache_read", tokens.cache_read),
                    ("cache_write", tokens.cache_write),
                ] {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "a turn spends far fewer tokens than a float holds whole"
                    )]
                    telemetry.add(
                        Counter::Tokens,
                        spent as f64,
                        &[project, token, role.word()],
                    );
                }
            }
            Self::Cost(cost) => {
                telemetry.add(Counter::Cost, cost.dollars(), &[project, role.word()]);
            }
            Self::Context(share) => telemetry.record(Histogram::ContextUsed, share, &[project]),
            Self::Compacted {
                trigger, failed, ..
            } => telemetry.count(
                Counter::Compactions,
                &[project, started_by(trigger), completed_or(failed)],
            ),
            Self::NotKept(what) => telemetry.count(Counter::StoreFailures, &[what]),
            Self::Fired { on, by, scope } => {
                telemetry.count(Counter::TriggerFires, &[project, on, by, among(scope)]);
            }
            Self::TriggerRan {
                by, state, took, ..
            } => {
                if let Some(result) = ran_as(state) {
                    telemetry.record(
                        Histogram::TriggerRunDuration,
                        took.as_secs_f64(),
                        &[by, result],
                    );
                }
            }
        }
    }
}

/// One thing a [`Meter`] kept: what it measured, and, for what took time
/// in a turn, for an agent's start and for a trigger's run, where that
/// falls in a trace.
#[derive(Clone, Debug, PartialEq)]
pub struct Noted {
    pub measured: Measured,
    pub place: Option<Place>,
}

impl Noted {
    /// It as the spans of a trace: none for what has no place in one. A
    /// span tells what happened by the words the metrics label it with,
    /// and never by a title or by anything typed.
    #[must_use]
    pub fn spans(&self) -> Vec<Span> {
        let Some(place) = self.place else {
            return Vec::new();
        };
        let word = |key, word| (key, Told::Word(word));
        let span = |name, took, attributes: &[(&'static str, Told)]| Span {
            place,
            name,
            took,
            failed: false,
            attributes: attributes.to_vec(),
        };
        match self.measured {
            Measured::Turn {
                ended,
                time,
                did,
                opened_by,
            } => {
                let failed = matches!(ended, Ended::Failed | Ended::Limited);
                let told = turn_told(ended, time, did, opened_by);
                vec![span("turn", time.whole(), &told).failed_if(failed)]
            }
            Measured::Handed { handover, child } => {
                let mut told = handover.told();
                told.extend(child.map(|child| ("child", Told::Chat(child))));
                vec![span("delegation", Duration::ZERO, &told)]
            }
            Measured::FirstOutput(took) => vec![span("first_output", took, &[])],
            Measured::ToolCall {
                kind,
                result,
                took,
                waited,
            } => {
                let told = [
                    word("tool", kind.map_or("", ToolKind::name)),
                    word("result", ended_as(result)),
                    ("waited", Told::Seconds(waited.as_secs_f64())),
                ];
                let failed = result == ToolCallResult::Failed;
                vec![span("tool_call", took + waited, &told).failed_if(failed)]
            }
            Measured::Waited {
                asked,
                answered,
                waited,
            } => {
                let told = [
                    word("asked", asked.word()),
                    ("answered", Told::Whether(answered)),
                ];
                vec![span("wait", waited, &told)]
            }
            Measured::Compacted {
                trigger,
                failed,
                took,
            } => {
                let told = [
                    word("trigger", started_by(trigger)),
                    word("result", completed_or(failed)),
                ];
                vec![span("compaction", took.unwrap_or_default(), &told).failed_if(failed)]
            }
            Measured::Started {
                how,
                took,
                connected,
            } => start_spans(place, took, connected, Some(how)),
            Measured::NotStarted { took, connected } => start_spans(place, took, connected, None),
            Measured::TriggerRan {
                on,
                by,
                scope,
                state,
                took,
            } => {
                let Some(result) = ran_as(state) else {
                    return Vec::new();
                };
                let told = [
                    word("on", on),
                    word("by", by),
                    word("scope", among(scope)),
                    word("result", result),
                ];
                vec![span("trigger_run", took, &told).failed_if(state != CheckState::Passed)]
            }
            Measured::Asks { .. }
            | Measured::Tokens(_)
            | Measured::Cost(_)
            | Measured::Context(_)
            | Measured::NotKept(_)
            | Measured::Fired { .. } => Vec::new(),
        }
    }
}

/// The spans of an agent's start at `place`, which `took` this long and
/// opened its session as `how` says, or did not: told in two parts when
/// Cox knows when it was `connected` to the agent's program.
fn start_spans(
    place: Place,
    took: Duration,
    connected: Option<Duration>,
    how: Option<&'static str>,
) -> Vec<Span> {
    let failed = how.is_none();
    let whole = Span {
        attributes: how
            .map(|how| ("opened", Told::Word(how)))
            .into_iter()
            .collect(),
        ..Span::new(place, "agent_start", took).failed_if(failed)
    };
    let parts = connected.into_iter().flat_map(|connected| {
        let opening = took.saturating_sub(connected);
        [
            Span::new(place.under(Duration::ZERO), "connect", connected),
            Span::new(place.under(connected), "open_session", opening).failed_if(failed),
        ]
    });
    std::iter::once(whole).chain(parts).collect()
}

/// What the span of a turn that ended as `ended` says carries, whose
/// `time` went to this, in which the agent `did` this, the first of a
/// subagent `opened_by` a handover.
fn turn_told(
    ended: Ended,
    time: Split,
    did: Tally,
    opened_by: Option<Handover>,
) -> Vec<(&'static str, Told)> {
    let mut told = vec![
        ("ended", Told::Word(ended.word())),
        ("cost", Told::Dollars(did.cost.dollars())),
        ("questions", Told::Number(did.questions.into())),
        ("delegations", Told::Number(did.delegations.into())),
    ];
    told.extend(time.told());
    told.extend(opened_by.iter().flat_map(Handover::told));
    told
}

/// What runs a trigger, as the telemetry names it.
#[must_use]
pub const fn run_by(by: &By) -> &'static str {
    match by {
        By::Shell => "shell",
        By::This => "this",
        By::New { .. } => "new",
        By::Standing => "standing",
    }
}

/// How a turn the agent ended for `reason` ended, as Cox keeps it.
#[must_use]
pub const fn ended_for(reason: StopReason) -> Ended {
    match reason {
        StopReason::EndTurn => Ended::Done,
        StopReason::Cancelled => Ended::Stopped,
        StopReason::MaxTokens => Ended::TooLong,
        StopReason::MaxTurnRequests => Ended::TooManyRequests,
        StopReason::Refusal => Ended::Refused,
        StopReason::Other => Ended::Other,
    }
}

/// A turn that runs.
#[derive(Debug)]
struct Turn {
    since: Instant,
    /// Whether the agent said or did anything in it yet.
    said: bool,
    /// Where the turn's own span falls, decided as it starts: the spans
    /// under it are sent before it ends, and what coxd logs meanwhile
    /// points to it. It started by the clock when `since` was, and what
    /// is under it is placed by how long after `since` it started, so
    /// that it falls inside the turn whatever the clock did since.
    place: Place,
    /// How many spans under it have a place.
    spans: u32,
    /// What the agent did in it so far.
    did: Tally,
    /// The handover that opened the chat, for a subagent's first turn:
    /// boxed, as few turns have one.
    opened_by: Option<Box<Handover>>,
    /// What the agent waited for in it so far, the waits that last too.
    waits: Vec<Wait>,
}

impl Turn {
    /// A place under the turn's span for what started at `since`, or
    /// none once [`MOST_SPANS`] have one.
    fn under(&mut self, since: Instant) -> Option<Place> {
        self.room().then(|| {
            self.place
                .under(since.saturating_duration_since(self.since))
        })
    }

    /// Whether one more span may be under the turn's, which counts it,
    /// or as left out.
    const fn room(&mut self) -> bool {
        if self.spans == MOST_SPANS {
            self.place.left_out += 1;
            return false;
        }
        self.spans += 1;
        true
    }
}

/// An agent on its way to a session.
#[derive(Debug)]
struct Starting {
    since: Instant,
    /// When that was by the clock.
    clock: SystemTime,
    /// How long after it Cox was connected to the agent's program.
    connected: Option<Duration>,
}

/// A tool call that has not ended.
#[derive(Debug)]
struct Tool {
    /// Its kind, once the agent said it.
    kind: Option<ToolKind>,
    since: Instant,
    /// How long it waited for the human's permission, which is no part
    /// of its length.
    waited: Duration,
    /// Where its span falls, for one that started in the turn that runs.
    place: Option<Place>,
}

/// What measures one chat's agent.
#[derive(Debug, Default)]
pub struct Meter {
    /// The agent Cox started, until its session opens.
    starting: Option<Starting>,
    /// The turn Cox asked of the agent, while it runs.
    turn: Option<Turn>,
    /// The turn of another chat in which its agent opened this chat,
    /// until this chat's next turn starts.
    led_by: Option<Ids>,
    /// The handover that opened this chat, until its next turn starts.
    opened_by: Option<Box<Handover>>,
    /// The tool calls that have not ended, by their ids.
    tools: HashMap<String, Tool>,
    /// What the agent asks the human, since when, and the tool call it
    /// asks permission for, until they answer.
    asked: Option<(Asked, Instant, Option<String>)>,
    noted: Vec<Noted>,
}

impl Meter {
    /// Cox starts an agent for the chat at `now`, in place of any it had:
    /// a turn of that one ends with it.
    pub fn starts(&mut self, now: Instant) {
        self.closed(now);
        self.starting = Some(Starting {
            since: now,
            clock: SystemTime::now(),
            connected: None,
        });
    }

    /// The agent Cox started did not start, as Cox knew at `now`.
    pub fn not_started(&mut self, now: Instant) {
        if let Some(starting) = self.starting.take() {
            let took = now.saturating_duration_since(starting.since);
            let connected = starting.connected;
            self.keep(
                Measured::NotStarted { took, connected },
                Some(Place::first(starting.clock)),
            );
        }
    }

    /// The chat sent its agent a line at `now`, which starts a turn.
    pub fn prompted(&mut self, now: Instant) {
        if self.turn.is_none() {
            self.turn = Some(Turn {
                since: now,
                said: false,
                place: Place {
                    after: self.led_by.take(),
                    ..Place::first(SystemTime::now())
                },
                spans: 0,
                did: Tally::default(),
                opened_by: self.opened_by.take(),
                waits: Vec::new(),
            });
        }
    }

    /// The span of the turn that runs, if one does.
    #[must_use]
    pub fn turn(&self) -> Option<Ids> {
        self.turn.as_ref().map(|turn| turn.place.ids)
    }

    /// The turn `turn` of another chat, whose agent opened this chat, led
    /// to the turn that runs, or else to the chat's next.
    pub const fn led_by(&mut self, turn: Ids) {
        match &mut self.turn {
            Some(runs) => runs.place.after = Some(turn),
            None => self.led_by = Some(turn),
        }
    }

    /// The agent asked for a subagent at `now`, saying as much as `brief`
    /// says, which opened here as the chat numbered `child`, if it did.
    /// Notes the delegation, with what the turn that runs did so far as
    /// what led up to it, counts it in that turn, and answers it as the
    /// subagent's first turn is to tell it.
    pub fn hands(&mut self, brief: Brief, child: Option<i64>, now: Instant) -> Handover {
        let (lead, age, place) = match &mut self.turn {
            Some(turn) => {
                let lead = turn.did;
                turn.did.delegations = lead.delegations.saturating_add(1);
                let age = now.saturating_duration_since(turn.since);
                (lead, age, turn.under(now))
            }
            None => (Tally::default(), Duration::ZERO, None),
        };
        let handover = Handover { brief, lead, age };
        self.keep(Measured::Handed { handover, child }, place);
        handover
    }

    /// The agent of another chat opened this chat with `handover`, which
    /// the turn that runs tells, or else the chat's next.
    pub fn opened_by(&mut self, handover: Handover) {
        let handover = Some(Box::new(handover));
        match &mut self.turn {
            Some(runs) => runs.opened_by = handover,
            None => self.opened_by = handover,
        }
    }

    /// The agent waits as `wait` says: a wait of the turn that runs, or
    /// of none.
    pub fn waits(&mut self, wait: Wait) {
        if let Some(turn) = &mut self.turn {
            turn.waits.push(wait);
        }
    }

    /// The human answered what the agent asks at `now`.
    pub fn answered(&mut self, now: Instant) {
        self.waited(true, now);
    }

    /// The chat's sessions cost `more` than they did.
    pub fn cost(&mut self, more: Microdollars) {
        if more > Microdollars::default() {
            if let Some(turn) = &mut self.turn {
                turn.did.cost.0 = turn.did.cost.0.saturating_add(more.0);
            }
            self.note(Measured::Cost(more));
        }
    }

    /// Keeps `measured`, which the chat measured of what Cox runs around
    /// its agent, as its triggers.
    pub fn note(&mut self, measured: Measured) {
        self.keep(measured, None);
    }

    /// Keeps `measured` likewise, which started at `since` by the clock
    /// and is a trace of its own.
    pub fn note_since(&mut self, measured: Measured, since: SystemTime) {
        self.keep(measured, Some(Place::first(since)));
    }

    fn keep(&mut self, measured: Measured, place: Option<Place>) {
        self.noted.push(Noted { measured, place });
    }

    /// Takes in `event`, which the agent sent at `now`.
    pub fn hear(&mut self, event: &AgentEvent, now: Instant) {
        match event {
            AgentEvent::Opened { how, .. } => {
                if let Some(starting) = self.starting.take() {
                    let how = match how {
                        Opened::New => "new",
                        Opened::Resumed => "resumed",
                        Opened::Retold { .. } => "retold",
                    };
                    let started = Measured::Started {
                        how,
                        took: now.saturating_duration_since(starting.since),
                        connected: starting.connected,
                    };
                    self.keep(started, Some(Place::first(starting.clock)));
                }
            }
            AgentEvent::Connected => {
                if let Some(starting) = &mut self.starting {
                    starting.connected = Some(now.saturating_duration_since(starting.since));
                }
            }
            AgentEvent::ReplyText(_) | AgentEvent::ThoughtText(_) | AgentEvent::Plan(_) => {
                self.said(now);
            }
            AgentEvent::ToolCall {
                id, kind, result, ..
            } => {
                self.said(now);
                self.tool_call(id, *kind, *result, now);
            }
            AgentEvent::PermissionRequest { id, .. } => {
                self.asks(Asked::Permission, Some(id), now);
            }
            AgentEvent::Question { .. } => self.asks(Asked::Question, None, now),
            AgentEvent::PermissionDecided { .. } => {
                self.said(now);
                self.note(Measured::Asks {
                    asked: Asked::Permission,
                    by_policy: true,
                });
            }
            // A line steered in once the turn had ended starts a turn of
            // its own on the agent's side, with no prompt of the chat's.
            AgentEvent::Steered => self.prompted(now),
            AgentEvent::TurnTokens(tokens) => self.note(Measured::Tokens(*tokens)),
            AgentEvent::Usage(usage) if usage.size > 0 => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a context holds far fewer tokens than a float holds whole"
                )]
                let share = usage.used as f64 / usage.size as f64;
                self.note(Measured::Context(share.min(1.0)));
            }
            AgentEvent::Compacted(compaction) => {
                // What it took is the agent's word, and may reach back
                // before the turn: its span starts no sooner than the
                // turn's.
                let turn = self.turn.as_mut();
                let within = turn
                    .as_ref()
                    .map(|turn| now.saturating_duration_since(turn.since));
                let took = compaction
                    .took
                    .map(|took| within.map_or(took, |within| took.min(within)));
                let since = now.checked_sub(took.unwrap_or_default()).unwrap_or(now);
                let place = turn.and_then(|turn| turn.under(since));
                let compacted = Measured::Compacted {
                    trigger: compaction.trigger,
                    failed: compaction.failed.is_some(),
                    took,
                };
                self.keep(compacted, place);
            }
            AgentEvent::TurnEnded(reason) => self.turn_over(ended_for(*reason), now),
            AgentEvent::TurnFailed(_) => self.turn_over(Ended::Failed, now),
            AgentEvent::TurnLimited(_) => self.turn_over(Ended::Limited, now),
            AgentEvent::Closed(error) => {
                // An agent stopped as it started, as with its chat, did
                // not fail to.
                if error.is_some() {
                    self.not_started(now);
                }
                self.starting = None;
                self.closed(now);
            }
            _ => {}
        }
    }

    /// What was noted since this was last called.
    pub fn take(&mut self) -> Vec<Noted> {
        std::mem::take(&mut self.noted)
    }

    /// The agent said or did something at `now`: the first of the turn
    /// that runs tells how long it took to.
    fn said(&mut self, now: Instant) {
        if let Some(turn) = &mut self.turn
            && !std::mem::replace(&mut turn.said, true)
        {
            let took = now.saturating_duration_since(turn.since);
            let place = turn.under(turn.since);
            self.keep(Measured::FirstOutput(took), place);
        }
    }

    /// Takes in news of the tool call `id`.
    fn tool_call(
        &mut self,
        id: &str,
        kind: Option<ToolKind>,
        result: Option<ToolCallResult>,
        now: Instant,
    ) {
        let turn = &mut self.turn;
        let started = || Tool {
            kind,
            since: now,
            waited: Duration::ZERO,
            place: turn.as_mut().and_then(|turn| turn.under(now)),
        };
        let Some(result) = result else {
            let tool = self.tools.entry(id.to_owned()).or_insert_with(started);
            tool.kind = kind.or(tool.kind);
            return;
        };
        // A call that ends in the news that starts it took no time.
        let tool = self.tools.remove(id).unwrap_or_else(started);
        let waited = tool.waited;
        let kind = kind.or(tool.kind);
        if let Some(turn) = &mut self.turn {
            turn.did.ended(Did::of(kind));
        }
        let call = Measured::ToolCall {
            kind,
            result,
            took: now
                .saturating_duration_since(tool.since)
                .saturating_sub(waited),
            waited,
        };
        self.keep(call, tool.place);
    }

    /// The agent asks the human `asked` at `now`, of the tool call `tool`
    /// for a permission.
    fn asks(&mut self, asked: Asked, tool: Option<&str>, now: Instant) {
        self.said(now);
        if let (Asked::Question, Some(turn)) = (asked, &mut self.turn) {
            turn.did.questions = turn.did.questions.saturating_add(1);
        }
        self.note(Measured::Asks {
            asked,
            by_policy: false,
        });
        self.asked = Some((asked, now, tool.map(str::to_owned)));
    }

    /// What the agent asks the human, if it does, was `answered` or not
    /// at `now`.
    fn waited(&mut self, answered: bool, now: Instant) {
        if let Some((asked, since, tool)) = self.asked.take() {
            let waited = now.saturating_duration_since(since);
            let tool = tool.and_then(|tool| self.tools.get_mut(&tool));
            // Under the tool call it asked permission for, when that has
            // a span, or else under the turn.
            let under_tool = tool
                .as_ref()
                .and_then(|tool| Some((tool.place?, tool.since)));
            if let Some(tool) = tool {
                tool.waited += waited;
            }
            if let Some(turn) = &mut self.turn {
                turn.waits.push(Wait::for_human(since, now));
            }
            let place = self.turn.as_mut().and_then(|turn| match under_tool {
                Some((tool, started)) => turn
                    .room()
                    .then(|| tool.under(since.saturating_duration_since(started))),
                None => turn.under(since),
            });
            let waited = Measured::Waited {
                asked,
                answered,
                waited,
            };
            self.keep(waited, place);
        }
    }

    /// The turn that runs, if one does, ended as `ended` says at `now`,
    /// and with it what the agent asked, and the tool calls it left open.
    fn turn_over(&mut self, ended: Ended, now: Instant) {
        self.waited(false, now);
        self.tools.clear();
        if let Some(turn) = self.turn.take() {
            let ended = Measured::Turn {
                ended,
                time: Split::of(turn.since..now, &turn.waits),
                did: turn.did,
                opened_by: turn.opened_by.map(|handover| *handover),
            };
            self.keep(ended, Some(turn.place));
        }
    }

    /// The agent is gone at `now`: a turn that ran ends with it.
    fn closed(&mut self, now: Instant) {
        self.turn_over(Ended::Closed, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chats::chat::waits::TimeOn;

    /// What `meter` measured since it was last asked, without where it
    /// falls in a trace.
    fn measured(meter: &mut Meter) -> Vec<Measured> {
        let noted = meter.take().into_iter();
        noted.map(|noted| noted.measured).collect()
    }

    /// The length of a turn of `seconds` in which the agent waited for
    /// nothing.
    fn worked(seconds: u64) -> Split {
        let start = Instant::now();
        Split::of(start..start + Duration::from_secs(seconds), &[])
    }

    /// The seconds of the one turn among `measured` that went to the
    /// agent's work, to waiting for the human and to waiting for
    /// subagents.
    fn time_of_turn(measured: &[Measured]) -> [u64; 3] {
        let mut turns = measured.iter().filter_map(|measured| match measured {
            Measured::Turn { time, .. } => Some(TimeOn::EACH.map(|on| time.on(on).as_secs())),
            _ => None,
        });
        let turn = turns.next().expect("a turn ended");
        assert_eq!(turns.next(), None, "one turn ended");
        turn
    }

    fn tool_call(id: &str, kind: Option<ToolKind>, result: Option<ToolCallResult>) -> AgentEvent {
        AgentEvent::ToolCall {
            id: id.to_owned(),
            title: None,
            kind,
            content: None,
            result,
        }
    }

    #[test]
    fn a_turn_is_measured_from_its_line_to_its_end_with_the_first_the_agent_said() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        meter.prompted(start);
        meter.hear(&AgentEvent::Usage(usage(50, 200)), after(1));
        meter.hear(&AgentEvent::ThoughtText("hm".to_owned()), after(2));
        meter.hear(&AgentEvent::ReplyText("Done.".to_owned()), after(3));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(5));
        meter.hear(&AgentEvent::TurnEnded(StopReason::Cancelled), after(6));

        assert_eq!(
            measured(&mut meter),
            [
                Measured::Context(0.25),
                Measured::FirstOutput(Duration::from_secs(2)),
                Measured::Turn {
                    ended: Ended::Done,
                    time: worked(5),
                    did: Tally::default(),
                    opened_by: None,
                },
            ],
            "what the agent stops of what it does by itself is no turn"
        );
        assert_eq!(measured(&mut meter), []);
    }

    fn usage(used: u64, size: u64) -> cox_acp::Usage {
        cox_acp::Usage {
            used,
            size,
            cost: None,
        }
    }

    #[test]
    fn a_tool_call_keeps_the_kind_the_agent_said_as_it_started() {
        let mut meter = Meter::default();
        let start = Instant::now();

        meter.hear(&tool_call("a", Some(ToolKind::Execute), None), start);
        meter.hear(&tool_call("a", None, None), start);
        meter.hear(
            &tool_call("a", None, Some(ToolCallResult::Failed)),
            start + Duration::from_secs(90),
        );
        meter.hear(
            &tool_call("b", Some(ToolKind::Read), Some(ToolCallResult::Completed)),
            start,
        );

        assert_eq!(
            measured(&mut meter),
            [
                Measured::ToolCall {
                    kind: Some(ToolKind::Execute),
                    result: ToolCallResult::Failed,
                    took: Duration::from_secs(90),
                    waited: Duration::ZERO,
                },
                Measured::ToolCall {
                    kind: Some(ToolKind::Read),
                    result: ToolCallResult::Completed,
                    took: Duration::ZERO,
                    waited: Duration::ZERO,
                },
            ]
        );
    }

    #[test]
    fn a_tool_call_s_length_leaves_out_its_wait_for_the_human_s_permission() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let asks = AgentEvent::PermissionRequest {
            id: "edit".to_owned(),
            title: None,
            content: None,
            options: Vec::new(),
        };

        meter.prompted(start);
        meter.hear(&tool_call("edit", Some(ToolKind::Edit), None), after(1));
        meter.hear(&asks, after(2));
        meter.answered(after(16));
        meter.hear(
            &tool_call("edit", None, Some(ToolCallResult::Completed)),
            after(17),
        );

        let lengths: Vec<_> = measured(&mut meter)
            .into_iter()
            .filter_map(|measured| match measured {
                Measured::ToolCall { took, .. } => Some(took),
                Measured::Waited { waited, .. } => Some(waited),
                _ => None,
            })
            .collect();
        assert_eq!(
            lengths,
            [Duration::from_secs(14), Duration::from_secs(2)],
            "the wait, then the call without it"
        );
    }

    #[test]
    fn what_the_agent_asks_waits_until_the_human_answers_or_the_turn_stops() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let question = AgentEvent::Question {
            message: String::new(),
            questions: Vec::new(),
        };

        meter.prompted(start);
        meter.hear(&question, after(1));
        meter.answered(after(31));
        meter.answered(after(32));
        meter.hear(&question, after(40));
        meter.hear(&AgentEvent::TurnEnded(StopReason::Cancelled), after(45));

        let asks = Measured::Asks {
            asked: Asked::Question,
            by_policy: false,
        };
        let mut asked_twice = Tally::default();
        asked_twice.questions = 2;
        assert_eq!(
            measured(&mut meter),
            [
                Measured::FirstOutput(Duration::from_secs(1)),
                asks.clone(),
                Measured::Waited {
                    asked: Asked::Question,
                    answered: true,
                    waited: Duration::from_secs(30),
                },
                asks,
                Measured::Waited {
                    asked: Asked::Question,
                    answered: false,
                    waited: Duration::from_secs(5),
                },
                Measured::Turn {
                    ended: Ended::Stopped,
                    time: Split::of(
                        start..after(45),
                        &[
                            Wait::for_human(after(1), after(31)),
                            Wait::for_human(after(40), after(45)),
                        ],
                    ),
                    did: asked_twice,
                    opened_by: None,
                },
            ]
        );
    }

    #[test]
    fn an_agent_that_closes_with_an_error_before_its_session_opens_did_not_start() {
        let start = Instant::now();
        let closed = |error: Option<&str>| {
            let mut meter = Meter::default();
            meter.starts(start);
            let at = start + Duration::from_secs(3);
            meter.hear(&AgentEvent::Closed(error.map(str::to_owned)), at);
            measured(&mut meter)
        };

        let not_started = Measured::NotStarted {
            took: Duration::from_secs(3),
            connected: None,
        };
        assert_eq!(closed(Some("no such program")), [not_started]);
        assert_eq!(closed(None), [], "stopped as it started");
    }

    #[test]
    fn an_agent_started_in_place_of_one_at_work_ends_that_one_s_turn() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let opened = AgentEvent::Opened {
            id: "s".to_owned(),
            how: Opened::Resumed,
            steers: false,
        };

        meter.starts(start);
        meter.hear(&opened, start + Duration::from_secs(2));
        meter.hear(&opened, start + Duration::from_secs(3));
        meter.prompted(start + Duration::from_secs(3));
        meter.starts(start + Duration::from_secs(10));
        meter.prompted(start + Duration::from_secs(11));
        meter.hear(
            &AgentEvent::TurnFailed("no".to_owned()),
            start + Duration::from_secs(12),
        );

        assert_eq!(
            measured(&mut meter),
            [
                Measured::Started {
                    how: "resumed",
                    took: Duration::from_secs(2),
                    connected: None,
                },
                Measured::Turn {
                    ended: Ended::Closed,
                    time: worked(7),
                    did: Tally::default(),
                    opened_by: None,
                },
                Measured::Turn {
                    ended: Ended::Failed,
                    time: worked(1),
                    did: Tally::default(),
                    opened_by: None,
                },
            ]
        );
    }

    #[test]
    fn what_could_not_be_kept_is_counted_by_what_it_is() {
        use crate::host::telemetry::testing::{Collector, Held, labels};
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let mut meter = Meter::default();

        meter.note(Measured::NotKept("entry"));
        for noted in meter.take() {
            let human = Role::Top(crate::chats::chat::handover::Top::Human);
            noted.measured.record(&telemetry, "shop", human);
        }

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].name, "cox.daemon.store.failures");
        assert_eq!(sent[0].labels, labels(&[("failed", "entry")]));
        assert_eq!(sent[0].held, Held::Total(1.0));
    }

    #[test]
    fn a_turn_of_too_many_tool_calls_says_how_many_spans_it_left_out() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let done = Some(ToolCallResult::Completed);

        meter.hear(&tool_call("before", None, done), start);
        meter.prompted(start);
        for call in 0..MOST_SPANS + 2 {
            meter.hear(&tool_call(&call.to_string(), None, done), start);
        }
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), start);

        let noted = meter.take();
        let placed = |noted: &&Noted| noted.place.is_some();
        assert_eq!(
            noted.len(),
            MOST_SPANS as usize + 5,
            "all of it is measured"
        );
        assert_eq!(noted[0].place, None, "a tool call of no turn");
        let turn = noted.last().unwrap().place.unwrap();
        assert_eq!(noted.iter().filter(placed).count(), MOST_SPANS as usize + 1);
        assert_eq!(turn.left_out, 3, "after the first output");
        for under in noted.iter().filter_map(|noted| noted.place) {
            assert_eq!(under.ids.trace, turn.ids.trace);
        }
    }

    #[test]
    fn a_handover_tells_what_its_turn_did_before_it_and_the_next_that_one_came_before() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let done = Some(ToolCallResult::Completed);
        let brief = Brief::of("Look at src/main.rs.", None);

        meter.prompted(start);
        meter.hear(&tool_call("read", Some(ToolKind::Read), done), after(1));
        meter.hear(&tool_call("edit", Some(ToolKind::Edit), None), after(2));
        let first = meter.hands(brief, Some(7), after(4));
        let second = meter.hands(brief, None, after(5));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(6));

        assert_eq!((first.brief, first.age), (brief, Duration::from_secs(4)));
        let calls = |handover: Handover| Did::EACH.map(|did| handover.lead.calls(did));
        assert_eq!(
            calls(first),
            [1, 0, 0, 0, 0, 0],
            "the call left open is not"
        );
        assert_eq!((first.lead.delegations, second.lead.delegations), (0, 1));
        let noted = meter.take();
        let turn = noted.last().unwrap();
        let Measured::Turn { did, .. } = turn.measured else {
            panic!("{turn:?}");
        };
        assert_eq!(did.delegations, 2);
        let under: Vec<_> = noted
            .iter()
            .filter(|noted| matches!(noted.measured, Measured::Handed { .. }))
            .map(|noted| noted.place.unwrap().under)
            .collect();
        assert_eq!(under, [Some(turn.place.unwrap().ids.span); 2]);

        let outside = meter.hands(brief, None, after(9));
        assert_eq!(
            outside,
            Handover {
                brief,
                ..Handover::default()
            },
            "nothing led up to one asked for in no turn"
        );
    }

    #[test]
    fn a_line_steered_in_after_the_turn_ended_starts_a_turn_of_its_own() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        meter.prompted(start);
        meter.hear(&AgentEvent::Steered, after(1));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(4));
        meter.hear(&AgentEvent::Steered, after(5));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(7));

        let turn = |took| Measured::Turn {
            ended: Ended::Done,
            time: worked(took),
            did: Tally::default(),
            opened_by: None,
        };
        assert_eq!(measured(&mut meter), [turn(4), turn(2)]);
    }

    #[test]
    fn a_turn_s_own_work_leaves_out_its_waits_for_the_human_and_for_subagents() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let asks = AgentEvent::PermissionRequest {
            id: "edit".to_owned(),
            title: None,
            content: None,
            options: Vec::new(),
        };

        meter.prompted(start);
        meter.hear(&tool_call("edit", Some(ToolKind::Edit), None), after(1));
        meter.waits(Wait::for_subagent_at(after(20), Some(after(50))));
        meter.hear(&asks, after(40));
        meter.answered(after(60));
        meter.hear(
            &tool_call("edit", None, Some(ToolCallResult::Completed)),
            after(61),
        );
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(100));

        let measured = measured(&mut meter);
        assert_eq!(
            time_of_turn(&measured),
            [60, 20, 20],
            "the ten seconds waited for both are the human's"
        );
        let waited = Duration::from_secs(20);
        assert!(measured.contains(&Measured::Waited {
            asked: Asked::Permission,
            answered: true,
            waited,
        }));
        assert!(
            measured.contains(&Measured::ToolCall {
                kind: Some(ToolKind::Edit),
                result: ToolCallResult::Completed,
                took: Duration::from_secs(40),
                waited,
            }),
            "a wait for a subagent is no part of what a tool call waited: {measured:?}"
        );
    }

    #[test]
    fn a_wait_that_outlives_its_turn_is_none_of_the_next_turn_s() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let ended = AgentEvent::TurnEnded(StopReason::EndTurn);

        meter.prompted(start);
        meter.waits(Wait::for_subagent_at(after(4), None));
        meter.hear(&ended, after(10));
        assert_eq!(time_of_turn(&measured(&mut meter)), [4, 0, 6]);

        meter.prompted(after(20));
        meter.hear(&ended, after(30));
        assert_eq!(time_of_turn(&measured(&mut meter)), [10, 0, 0]);
    }

    #[test]
    fn a_wait_in_no_turn_is_none_of_the_next_turn_s() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        meter.waits(Wait::for_subagent_at(start, None));
        meter.prompted(after(20));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(30));

        assert_eq!(time_of_turn(&measured(&mut meter)), [10, 0, 0]);
    }
}
