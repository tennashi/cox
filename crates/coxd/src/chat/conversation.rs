//! What the window shows of a chat, and what the human's input means,
//! without GPUI: the conversation, as the agent's events change it, and
//! the commands the human's lines turn into (see [`crate::agent`]).
//!
//! The goal and the triggers that run as a turn ends, or as something
//! else happens, live in `checks`.

use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};

use cox_acp::{Compaction, CompactionTrigger, PermissionAnswer, SlashCommand, StopReason};
use cox_core::diff::Line;
use cox_core::entry::{self, OnStep, alike};
pub use cox_core::entry::{
    Answer, Attachment, Check, CheckState, Committed, Content, Entry, LoginOption, Picked,
    Proposal, Proposed, Question, QuestionAnswer, QuestionOption, Report, Reports, Revision,
    Reworded, Stands, Step, StepState, StepsDone, TerminalLogin, ToolCallResult, Wake, WokenBy,
};
use cox_core::goal;
use cox_core::settings::Setting;
use cox_core::store::ChatId;
use cox_core::store::{Ended as TurnOver, TurnEnd};

use crate::agent::mcp::{Ended, Ran};
use crate::agent::{AgentEvent, Command, Opened, Prompt};
use crate::chat::spent::Spent;

mod checks;

use checks::{At, Checks, Met};
pub use checks::{Came, Does, Due, Happened};

/// Whose move it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum State {
    /// Waiting for the human to send a line.
    Idle,
    /// A turn is running.
    Busy,
    /// The agent waits for the human to answer the entry of
    /// [`Conversation::asked_at`].
    Asking,
    /// The human asked the agent to stop the turn, and it has not ended
    /// yet.
    Stopping,
    /// The turn ended, and the command of the chat's goal runs, or its
    /// judge is asked, to see whether the goal is met, or one of the
    /// triggers due runs.
    Checking,
    /// The connection has closed; nothing more can be sent.
    Closed,
}

/// The note that says the agent went on by itself after its turn ended,
/// as when work it left running ended, ahead of what it said then.
pub const WENT_ON: &str = "The agent went on by itself.";

/// The note that says the agent compacted its context, in place of the
/// tool call it reports it with: what started it, and how many tokens the
/// context held before and after, as "Context compacted while idle: 207k
/// → 12k tokens.", or why it failed.
#[must_use]
pub fn compaction_note(compaction: &Compaction) -> String {
    let when = match compaction.trigger {
        Some(CompactionTrigger::Idle) => " while idle",
        Some(CompactionTrigger::Automatic) => " as it filled up",
        Some(CompactionTrigger::Manual) | None => "",
    };
    if let Some(error) = &compaction.failed {
        return if error.is_empty() {
            format!("Compacting the context{when} failed.")
        } else {
            format!("Compacting the context{when} failed: {error}")
        };
    }
    match (compaction.before, compaction.after) {
        (Some(before), Some(after)) => format!(
            "Context compacted{when}: {} → {} tokens.",
            tokens(before),
            tokens(after)
        ),
        (Some(before), None) => {
            format!("Context compacted{when}, from {} tokens.", tokens(before))
        }
        (None, _) => format!("Context compacted{when}."),
    }
}

/// `count` tokens, as the human reads them at a glance: as many as they
/// are below a thousand, in thousands, as `207k`, below a million, and in
/// millions, as `1.2M`, from there.
fn tokens(count: u64) -> String {
    const K: u64 = 1_000;
    const M: u64 = 1_000_000;
    if count < K {
        count.to_string()
    } else if count < M - K / 2 {
        format!("{}k", (count + K / 2) / K)
    } else {
        let tenths = (count + M / 20) / (M / 10);
        if tenths.is_multiple_of(10) {
            format!("{}M", tenths / 10)
        } else {
            format!("{}.{}M", tenths / 10, tenths % 10)
        }
    }
}

/// How many turns a chat takes toward its goal on one line of the human's,
/// at most.
pub const GOAL_TURNS: usize = 10;

/// How alike a step of a plan must read to one of the plan before, as
/// [`alike`] measures it, to be that step reworded, which keeps what it
/// was known by and when it came to its state.
const REWORDED: f64 = 0.5;

/// How many receipts of how the plan changed a turn keeps, at most (see
/// [`Entry::PlanRevised`]): its last takes in each change after it.
const REVISIONS: usize = 10;

/// The most of what the goal's command printed, or its judge said, that
/// the agent is told, in characters, from the end.
const OUTPUT_TAIL: usize = 4000;

/// What a trigger that gathers what the human needs to answer a
/// permission request came back with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gathered {
    /// What its agent said.
    Said(String),
    /// What its command printed, and how it ended.
    Printed(Ran),
    /// Why it could not run.
    Broken(String),
}

/// What a chat works until, and how far it has come.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Goal {
    /// The goal, as the human set it.
    what: goal::Goal,
    /// How many turns the agent has taken toward it on the human's last
    /// line.
    turns: usize,
}

impl Goal {
    fn new(what: goal::Goal) -> Self {
        Self { what, turns: 0 }
    }

    /// The goal, as the human set it.
    #[must_use]
    pub fn what(&self) -> &goal::Goal {
        &self.what
    }

    /// The command, for a goal that is one.
    #[must_use]
    pub fn command(&self) -> Option<&str> {
        self.what.command()
    }

    /// The words, for a goal that is words.
    #[must_use]
    pub fn words(&self) -> Option<&str> {
        self.what.words()
    }

    /// How the goal reads, after "Goal:".
    #[must_use]
    pub fn line(&self) -> String {
        line(&self.what)
    }

    /// How many turns the agent has taken toward it on the human's last
    /// line, counting the one that runs.
    #[must_use]
    pub fn turns(&self) -> usize {
        self.turns
    }
}

/// The texts of `steps`.
fn texts(steps: &[Step]) -> Vec<String> {
    steps.iter().map(|step| step.text.clone()).collect()
}

/// The steps `added` to the plan and `removed` from it, a line each.
fn changed_steps(added: &[String], removed: &[String]) -> String {
    let lines: Vec<String> = added
        .iter()
        .map(|step| format!("+ {step}"))
        .chain(removed.iter().map(|step| format!("- {step}")))
        .collect();
    if lines.is_empty() {
        return "The plan is back to the one the line started with.".to_owned();
    }
    lines.join("\n")
}

/// How `goal` reads, after "Goal:".
#[must_use]
pub fn line(goal: &goal::Goal) -> String {
    match goal {
        goal::Goal::Command(command) => format!("until `{command}` passes."),
        goal::Goal::Words(words) => words.clone(),
    }
}

/// How a conversation changed, as the daemon, where it goes on, tells the
/// window that shows it (see [`Conversation::patch`]): the entries that
/// changed, by their places, and all the rest it holds as it is now.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Patch {
    /// How many entries it holds.
    pub len: usize,
    /// The entries that changed, with their places, in order.
    pub entries: Vec<(usize, Entry)>,
    pub state: State,
    pub title: Option<String>,
    pub goal: Option<Goal>,
    pub settings: Vec<Setting>,
    pub commands: Vec<SlashCommand>,
    /// From a daemon of before the agent asked between turns, it was said
    /// of logging in only.
    #[serde(alias = "before_login")]
    pub before_asking: State,
    pub keeps: bool,
    /// Whether the agent takes a line into the turn it takes: from a
    /// daemon of before it was said, it does not.
    #[serde(default)]
    pub steers: bool,
    /// The lines the human sent that the agent has not been given yet:
    /// from a daemon of before it held any, none.
    #[serde(default)]
    pub unread: Vec<Unread>,
    /// When each of the entries that changed was first said, with its
    /// place, in milliseconds since the epoch, of those a time is known
    /// of: from a daemon of before it told any, none.
    #[serde(default)]
    pub times: Vec<(usize, i64)>,
}

/// A line the human sent while the agent took none, which waits for the
/// chat to wait for a line: the agent has not been given it, so it is
/// in no entry yet, and the human may still take it back.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Unread {
    /// What the line goes by while it waits, in its chat.
    pub id: u64,
    pub text: String,
    /// What the human handed the chat with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attached: Vec<Attachment>,
}

/// The last receipt of how the plan changed, which a change after it
/// may be taken into: the entry it is, by its place, and the plan it
/// tells the change from.
#[derive(Debug)]
struct Revising {
    at: usize,
    from: Vec<Step>,
}

/// How the agent's plan stands against the one the human left it to: the
/// first it sent after the human's last line.
#[derive(Debug, Default)]
struct Drift {
    /// The steps of the plan the agent first sent after the human's last
    /// line, which they left it to, once it sent one: the plan is told
    /// against it as it changes.
    baseline: Option<Vec<String>>,
    /// Whether the next plan the agent sends is the baseline, as the
    /// first after a line of the human's.
    rebase: bool,
    /// Whether the baseline changed since it was last taken, to keep.
    unkept: bool,
    /// Where the entries told against the baseline start: it changed
    /// there.
    from: usize,
    /// What the plan's change since the baseline tells the triggers that
    /// run on it, once the agent changed a step, until they are fired.
    fired: Option<String>,
    /// How many times the agent changed a step of the plan since the
    /// baseline, for the human to be told each.
    changes: usize,
}

/// Which of what the agent told of its session changed since it was last
/// taken, to keep.
#[derive(Debug, Default)]
struct Unkept {
    settings: bool,
    commands: bool,
    spent: bool,
    /// The turns that ended, the first first, which the entries keep no
    /// end of.
    turns: Vec<TurnEnd>,
}

/// The conversation the window shows.
#[derive(Debug)]
pub struct Conversation {
    entries: Vec<Entry>,
    /// When each entry was first said, in milliseconds since the epoch,
    /// as long as `entries`: none of one whose time nothing told, as one
    /// a daemon of before it told any sent.
    times: Vec<Option<i64>>,
    /// The last time [`Self::tick`] gave.
    clock: i64,
    state: State,
    /// The indexes of the entries added or changed since they were last
    /// taken, to keep.
    changed: BTreeSet<usize>,
    /// The title the agent gave its session, if it gave one.
    title: Option<String>,
    /// What the chat works until, if the human set one.
    goal: Option<Goal>,
    /// What the agent lets the human choose of its session, such as its
    /// model, each as it is set, once the agent has said, or as it was
    /// kept.
    settings: Vec<Setting>,
    /// The commands the agent runs when a line starts with `/` and one of
    /// their names, as it last told them, while it runs or since, as they
    /// were kept: a line sent to a closed chat starts it again.
    commands: Vec<SlashCommand>,
    /// What the agent spent, once it told any of it, as it was kept.
    spent: Option<Spent>,
    /// Which of the settings, the commands and what the agent spent
    /// changed since that was last taken, to keep.
    unkept: Unkept,
    /// How the last turn ended in this run, if one did.
    last_turn: Option<TurnEnd>,
    /// Whose move it was when the agent asked the human to log in, or for
    /// their permission, which it is again once they have answered: the
    /// agent's, when it asked in a turn, the human's, when it asked as it
    /// went on by itself after its turn ended, or Cox's, when it asked as
    /// what runs as the turn ended ran, which goes on then unless it was
    /// given up meanwhile.
    before_asking: State,
    /// Whether the chat's agent can keep what it learned in the wiki, so
    /// that the chat asks the human whether to at its milestones.
    keeps: bool,
    /// Whether the agent takes a line the human sends while it takes a
    /// turn into that turn, as its session said as it opened.
    steers: bool,
    /// How many lines the human steered into the turn that the agent
    /// side has not taken yet: a turn that ends meanwhile is not the end
    /// of the human's line, as the agent goes on with them.
    steering: usize,
    /// The lines the human sent that wait for the chat to wait for a
    /// line, the first first: every line of theirs among the entries was
    /// given the agent, and none of these was.
    unread: Vec<Unread>,
    /// The last id a line that waited got, or 0 before any did.
    unread_made: u64,
    /// How the agent's plan stands against the one the human left it to.
    drift: Drift,
    /// The triggers due as the turn that runs ends, as the host said.
    due: Vec<Due>,
    /// What runs as the turn ended, or as something else happened, while
    /// it does.
    checks: Option<Checks>,
    /// Whether the goal was met as the turn ended, which asks the human
    /// whether to keep what was learned once the triggers pass too, and
    /// the host runs the triggers of.
    met: Met,
    /// Whether the goal was met as the last turn ended, for as long as
    /// no later turn ended: what tells a turn that ended with its goal
    /// met from any other, after its triggers ran.
    goal_met: bool,
    /// How many turns the chat took on the human's last line.
    turns: usize,
    /// What happened whose triggers wait for the chat to wait for the
    /// human, the first first.
    waiting: VecDeque<(Happened, Vec<Due>)>,
    /// The triggers `by: this` that told the agent on the last line, by
    /// their files, which a turn's end does not run again until the next.
    told_line: BTreeSet<PathBuf>,
    /// What happened on the last line whose triggers ran, as the goal
    /// being met, which the turns after on the line meet again.
    raised_line: BTreeSet<&'static str>,
    /// What the session did not offer of the model the agent that opened
    /// the chat asked for, as Cox told it, if anything.
    unoffered: Option<String>,
    /// The last id a step of the agent's plans got, as [`Self::stamped`]
    /// gave it, or as the plans kept had, which a step of a plan sent in
    /// place of another keeps once it is gone from the plan, or 0 before
    /// any did.
    steps_made: u64,
    /// The last receipt of how the plan changed, while coxd runs.
    revising: Option<Revising>,
}

impl Default for Conversation {
    fn default() -> Self {
        Self::new()
    }
}

/// How what Cox tells the agent with a line of the human's starts, after
/// the line (see [`Conversation::submit_told`]), closed by a `]`.
pub const TOLD_WITH_LINE: &str = "[Cox tells you with this line: ";

impl Conversation {
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            times: Vec::new(),
            clock: 0,
            state: State::Idle,
            changed: BTreeSet::new(),
            title: None,
            goal: None,
            settings: Vec::new(),
            commands: Vec::new(),
            spent: None,
            unkept: Unkept::default(),
            last_turn: None,
            before_asking: State::Idle,
            keeps: true,
            steers: false,
            steering: 0,
            unread: Vec::new(),
            unread_made: 0,
            drift: Drift::default(),
            due: Vec::new(),
            checks: None,
            met: Met::No,
            goal_met: false,
            turns: 0,
            waiting: VecDeque::new(),
            told_line: BTreeSet::new(),
            raised_line: BTreeSet::new(),
            unoffered: None,
            steps_made: 0,
            revising: None,
        }
    }

    /// A conversation that opens with `note`, a note from Cox.
    #[must_use]
    pub fn noting(note: String) -> Self {
        Self::noting_each([note])
    }

    /// A conversation that starts with `notes` from Cox, in order.
    #[must_use]
    pub fn noting_each(notes: impl IntoIterator<Item = String>) -> Self {
        let mut conversation = Self::new();
        for note in notes {
            conversation.push(Entry::Note(note));
        }
        conversation
    }

    /// The conversation of a chat that has closed, which showed `entries`,
    /// for the human to read.
    #[must_use]
    pub fn closed(entries: Vec<Entry>) -> Self {
        let times = vec![None; entries.len()];
        Self::closed_with(entries, times)
    }

    /// The conversation of a chat that has closed, which showed `kept`,
    /// each with when it was first said, as the store keeps them (see
    /// [`cox_core::store::Store::entries_at`]).
    #[must_use]
    pub fn closed_at(kept: Vec<(i64, Entry)>) -> Self {
        let (times, entries) = kept
            .into_iter()
            .map(|(at, entry)| (Some(at), entry))
            .unzip();
        Self::closed_with(entries, times)
    }

    fn closed_with(entries: Vec<Entry>, times: Vec<Option<i64>>) -> Self {
        // Read once, rather than at each plan the agent sends.
        let steps_made = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Plan(steps) => steps.iter().filter_map(|step| step.id).max(),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        Self {
            entries,
            clock: times.iter().flatten().copied().max().unwrap_or(0),
            times,
            state: State::Closed,
            changed: BTreeSet::new(),
            title: None,
            goal: None,
            settings: Vec::new(),
            commands: Vec::new(),
            spent: None,
            unkept: Unkept::default(),
            last_turn: None,
            before_asking: State::Idle,
            keeps: true,
            steers: false,
            steering: 0,
            unread: Vec::new(),
            unread_made: 0,
            drift: Drift::default(),
            due: Vec::new(),
            checks: None,
            met: Met::No,
            goal_met: false,
            turns: 0,
            waiting: VecDeque::new(),
            told_line: BTreeSet::new(),
            raised_line: BTreeSet::new(),
            unoffered: None,
            steps_made,
            revising: None,
        }
    }

    /// The conversation, of a chat that works toward `goal`, if the human
    /// set one.
    #[must_use]
    pub fn with_goal(mut self, goal: Option<goal::Goal>) -> Self {
        self.goal = goal.map(Goal::new);
        self
    }

    /// The conversation, of a chat whose agent's plan started the human's
    /// last line as `baseline` says, as it was kept.
    #[must_use]
    pub fn with_baseline(mut self, baseline: Option<Vec<String>>) -> Self {
        self.drift.baseline = baseline;
        self.drift.from = self.entries.len();
        self
    }

    /// The conversation, of a chat whose session was set as `settings`
    /// say, as they were kept.
    #[must_use]
    pub fn with_settings(mut self, settings: Vec<Setting>) -> Self {
        self.settings = settings;
        self
    }

    /// The conversation, of a chat whose agent told `commands` as those it
    /// runs, as they were kept.
    #[must_use]
    pub fn with_commands(mut self, commands: Vec<SlashCommand>) -> Self {
        self.commands = commands;
        self
    }

    /// The conversation, of a chat whose agent spent `spent`, as it was
    /// kept, if it told any of it.
    #[must_use]
    pub fn with_spent(mut self, spent: Option<Spent>) -> Self {
        self.spent = spent;
        self
    }

    /// The conversation, of a chat whose agent can keep what it learned
    /// in the wiki, as `keeps` says, or not, when it has not the tool.
    #[must_use]
    pub fn with_keeping(mut self, keeps: bool) -> Self {
        self.keeps = keeps;
        self
    }

    /// Asks the human, on a card, whether to keep what a chat learned in
    /// the wiki, at the milestone `why` says: this chat's, or, given
    /// `chat`, another's, as a sketch that ended beside it.
    pub fn ask_to_keep(&mut self, why: String, chat: Option<ChatId>) {
        self.push(Entry::Keep {
            why,
            chat,
            kept: None,
        });
    }

    /// Asks the human whether to keep what the chat learned, at the
    /// milestone `why` says, when its agent can: once for a line of the
    /// human's, so that the turn that keeps it, which meets the goal
    /// again, does not ask again.
    fn ask_to_keep_here(&mut self, why: &str) {
        let asked = self
            .entries
            .iter()
            .rev()
            .take_while(|entry| !matches!(entry, Entry::Human(_)))
            .any(|entry| matches!(entry, Entry::Keep { .. }));
        if self.keeps && !asked {
            self.ask_to_keep(why.to_owned(), None);
        }
    }

    /// Takes whether the human chose to keep what a chat learned, as
    /// asked at `index`, and answers which chat is to keep it, `None`
    /// for this one, unless they answered already.
    pub fn answer_keep(&mut self, index: usize, keep: bool) -> Option<Option<ChatId>> {
        let Some(Entry::Keep {
            chat,
            kept: kept @ None,
            ..
        }) = self.entries.get_mut(index)
        else {
            return None;
        };
        *kept = Some(keep);
        self.changed.insert(index);
        Some(*chat)
    }

    /// What the agent lets the human choose of its session, each as it is
    /// set.
    #[must_use]
    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    /// The commands the agent runs when a line starts with `/` and one of
    /// their names, as it last told them, while it runs or since.
    #[must_use]
    pub fn commands(&self) -> &[SlashCommand] {
        &self.commands
    }

    /// What the agent spent, once it told any of it.
    #[must_use]
    pub fn spent(&self) -> Option<&Spent> {
        self.spent.as_ref()
    }

    /// Whether what the agent spent changed since this was last called,
    /// to keep.
    pub fn take_spent_changed(&mut self) -> bool {
        std::mem::take(&mut self.unkept.spent)
    }

    /// The turns that ended since this was last called, each with when
    /// and how, to keep.
    pub fn take_turns_ended(&mut self) -> Vec<TurnEnd> {
        std::mem::take(&mut self.unkept.turns)
    }

    /// Notes that the turn ended now, as `how` says, for `why`, as the
    /// agent said it, if it did.
    fn turn_over(&mut self, how: TurnOver, why: Option<&str>) {
        let mut end = TurnEnd::now(how, why.map(why_of));
        end.at = self.tick();
        self.last_turn = Some(end.clone());
        self.unkept.turns.push(end);
    }

    /// How the last turn ended in this run, if one did.
    #[must_use]
    pub const fn last_turn(&self) -> Option<&TurnEnd> {
        self.last_turn.as_ref()
    }

    /// Whether the settings changed since this was last called, to keep.
    pub fn take_settings_changed(&mut self) -> bool {
        std::mem::take(&mut self.unkept.settings)
    }

    /// Whether the commands changed since this was last called, to keep.
    pub fn take_commands_changed(&mut self) -> bool {
        std::mem::take(&mut self.unkept.commands)
    }

    /// Sets the setting `id` to `value` here, as for a closed chat, whose
    /// agent sets it once it starts again. Answers whether it changed.
    pub fn set(&mut self, id: &str, value: &str) -> bool {
        let Some(setting) = self.settings.iter_mut().find(|setting| setting.id == id) else {
            return false;
        };
        if setting.value == value || !setting.offers(value) {
            return false;
        }
        value.clone_into(&mut setting.value);
        self.unkept.settings = true;
        true
    }

    /// Opens the conversation of a chat that has closed again, for the
    /// human to go on with it once its agent starts again.
    pub fn reopen(&mut self) {
        if self.state == State::Closed {
            self.state = State::Idle;
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// When each of [`Self::entries`] was first said, in milliseconds
    /// since the epoch, by its place: none of one whose time is not known,
    /// which is shown with none rather than with a guess.
    #[must_use]
    pub fn times(&self) -> &[Option<i64>] {
        &self.times
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// The indexes of the entries added or changed since this was last
    /// called, in order.
    pub fn take_changed(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    /// What a window that shows the conversation needs to show it as it
    /// is now, given that the entries at `changed` are all that changed
    /// since it was last told: those entries, and the rest of what the
    /// conversation holds, which is small.
    #[must_use]
    pub fn patch(&self, changed: &[usize]) -> Patch {
        Patch {
            len: self.entries.len(),
            entries: changed
                .iter()
                .filter_map(|&index| Some((index, self.entries.get(index)?.clone())))
                .collect(),
            state: self.state,
            title: self.title.clone(),
            goal: self.goal.clone(),
            settings: self.settings.clone(),
            commands: self.commands.clone(),
            before_asking: self.before_asking,
            keeps: self.keeps,
            steers: self.steers,
            unread: self.unread.clone(),
            times: changed
                .iter()
                .filter_map(|&index| Some((index, (*self.times.get(index)?)?)))
                .collect(),
        }
    }

    /// What a window that shows the conversation needs to show all of it,
    /// as when it first shows it.
    #[must_use]
    pub fn whole(&self) -> Patch {
        let all: Vec<usize> = (0..self.entries.len()).collect();
        self.patch(&all)
    }

    /// Changes the conversation as `patch` says, for a window that shows
    /// a conversation that goes on elsewhere, in the daemon.
    pub fn apply_patch(&mut self, patch: Patch) {
        let Patch {
            len,
            entries,
            state,
            title,
            goal,
            settings,
            commands,
            before_asking,
            keeps,
            steers,
            unread,
            times,
        } = patch;
        self.entries.truncate(len);
        self.times.truncate(len);
        for (index, entry) in entries {
            if index < self.entries.len() {
                self.entries[index] = entry;
            } else if index == self.entries.len() {
                self.entries.push(entry);
                self.times.push(None);
            }
        }
        for (index, at) in times {
            if let Some(time) = self.times.get_mut(index) {
                *time = Some(at);
            }
        }
        self.state = state;
        self.title = title;
        self.goal = goal;
        self.settings = settings;
        self.commands = commands;
        self.before_asking = before_asking;
        self.keeps = keeps;
        self.steers = steers;
        self.unread = unread;
    }

    fn push(&mut self, entry: Entry) {
        self.changed.insert(self.entries.len());
        self.entries.push(entry);
        let at = self.tick();
        self.times.push(Some(at));
    }

    /// The time now, in milliseconds since the epoch, past every time
    /// this gave before: when an entry is said, and when a turn ends. The
    /// store tells the entries said since a turn ended by their times
    /// (see [`cox_core::store::Store::cut_off`]), so an entry said in the
    /// millisecond a turn ended in has to read as after it.
    fn tick(&mut self) -> i64 {
        self.clock = cox_core::store::now().max(self.clock + 1);
        self.clock
    }

    /// Adds `note`, a note from Cox beside the turns: what it did around
    /// the chat, which is no part of what a turn told, whenever it comes
    /// (see [`Entry::Aside`]).
    pub fn note(&mut self, note: String) {
        self.push(Entry::Aside(note));
    }

    /// Shows `commits`, which the agent made in the turn that ends, if it
    /// made any.
    pub fn committed(&mut self, commits: Vec<Committed>) {
        if !commits.is_empty() {
            self.push(Entry::Commits(commits));
        }
    }

    /// The entry that started the last turn, by its place, with the line
    /// it sent: the human's, or Cox's in their place.
    #[must_use]
    pub fn turn_start(&self) -> Option<(usize, &str)> {
        self.entries
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, entry)| match entry {
                Entry::Human(text) | Entry::Cox(text) => Some((index, text.as_str())),
                Entry::Wake(wake) => Some((index, wake.line.as_str())),
                Entry::Reports(reports) => Some((index, reports.line.as_str())),
                _ => None,
            })
    }

    /// The entry the last turn started on: a line of the human's, one Cox
    /// sent in their place, a wake, or the reports of chats it opened.
    #[must_use]
    pub fn turn_opener(&self) -> Option<&Entry> {
        self.entries.iter().rev().find(|entry| is_turn_start(entry))
    }

    /// Closes the conversation, as `note` says why: its agent is gone.
    pub fn close(&mut self, note: String) {
        self.push(Entry::Note(note));
        self.state = State::Closed;
        self.checks = None;
    }

    /// Closes the conversation without a note, as its agent closes once
    /// the chat is marked done: what the agent said last stays its last.
    pub fn rest(&mut self) {
        self.state = State::Closed;
        self.checks = None;
    }

    /// Closes the conversation as the human switches it from the agent
    /// named `from` to the one named `to`, which goes on from it. The
    /// settings and the commands were of the agent before.
    pub fn switch(&mut self, from: &str, to: &str) {
        self.push(Entry::Switched {
            from: from.to_owned(),
            to: to.to_owned(),
        });
        self.state = State::Closed;
        self.checks = None;
        self.settings.clear();
        self.commands.clear();
    }

    /// Takes what the human entered, and returns the prompt to send the
    /// agent, when it waits for one.
    pub fn submit(&mut self, input: &str) -> Option<Command> {
        self.submit_with(input, Vec::new())
    }

    /// Takes what the human entered, with what they handed the chat with
    /// it, and returns the prompt to send the agent, when it waits for
    /// one.
    /// one, or, for an agent that [`Conversation::steers`], into the turn
    /// it takes.
    pub fn submit_with(&mut self, input: &str, attached: Vec<Attachment>) -> Option<Command> {
        self.submit_on(input, attached, None)
    }

    /// Takes what the human entered, with what they handed the chat with
    /// it, on the step of the agent's plan `step` names, if it does, and
    /// returns the prompt to send the agent, as [`Self::submit_with`]
    /// does: which tells the agent the step, before the line.
    pub fn submit_on(
        &mut self,
        input: &str,
        attached: Vec<Attachment>,
        step: Option<OnStep>,
    ) -> Option<Command> {
        self.submit_told(input, attached, step, None)
    }

    /// As [`Self::submit_on`], telling the agent `also` after the line, under
    /// [`TOLD_WITH_LINE`]:
    /// what Cox has to tell it with the human's line, which the
    /// conversation does not keep, as it is not the human's.
    pub fn submit_told(
        &mut self,
        input: &str,
        attached: Vec<Attachment>,
        step: Option<OnStep>,
        also: Option<&str>,
    ) -> Option<Command> {
        if !entry::says_something(input, &attached) {
            return None;
        }
        let command = match self.steer(input) {
            Some(command) => command,
            None => self.start_turn(input, Entry::Human(input.to_owned()))?,
        };
        // The human leaves the agent to the line from here: the first
        // plan it sends after is the one its plan is told against.
        self.drift.rebase = true;
        if !attached.is_empty() {
            self.push(Entry::Attached(attached.clone()));
        }
        let told = |text: String| {
            let text = match &step {
                Some(on) => format!(
                    "[The human writes this on the step of your plan: {}]\n\n{text}",
                    on.text
                ),
                None => text,
            };
            match also {
                Some(also) => format!("{text}\n\n{TOLD_WITH_LINE}{also}]"),
                None => text,
            }
        };
        let command = match command {
            Command::Prompt(prompt) => Command::Prompt(Prompt {
                text: told(prompt.text),
                attached,
            }),
            Command::Steer(prompt) => Command::Steer(Prompt {
                text: told(prompt.text),
                attached,
            }),
            command => command,
        };
        if let Some(on) = step {
            self.push(Entry::OnStep(on));
        }
        Some(command)
    }

    /// Holds what the human entered, with what they handed the chat with
    /// it, until the chat waits for a line (see [`Self::submit_unread`]),
    /// and answers whether it does: a line the agent takes now is
    /// [`Self::submit_told`]'s, and a closed chat holds none, as its
    /// agent is gone.
    pub fn hold_unread(&mut self, input: &str, attached: Vec<Attachment>) -> bool {
        if matches!(self.state, State::Idle | State::Closed)
            || !entry::says_something(input, &attached)
        {
            return false;
        }
        self.unread_made += 1;
        self.unread.push(Unread {
            id: self.unread_made,
            text: input.to_owned(),
            attached,
        });
        true
    }

    /// The lines the human sent that the agent has not been given yet,
    /// the first first.
    #[must_use]
    pub fn unread(&self) -> &[Unread] {
        &self.unread
    }

    /// Takes back the lines that wait, of the ids `lines`, or all of
    /// them given `None`, and answers them: they do not go.
    pub fn take_back(&mut self, lines: Option<&[u64]>) -> Vec<Unread> {
        let (taken, left) = std::mem::take(&mut self.unread)
            .into_iter()
            .partition(|line| lines.is_none_or(|lines| lines.contains(&line.id)));
        self.unread = left;
        taken
    }

    /// Gives the agent the lines that wait, once the chat waits for a
    /// line, and returns the prompt to send it: one turn takes them all,
    /// as the human sent them before any of it, each kept as the line
    /// it is. `also` is told with them, as [`Self::submit_told`] tells it.
    pub fn submit_unread(&mut self, also: Option<&str>) -> Option<Command> {
        if self.state != State::Idle || self.unread.is_empty() {
            return None;
        }
        let lines = std::mem::take(&mut self.unread);
        let mut attached = Vec::new();
        for line in &lines {
            self.push(Entry::Human(line.text.clone()));
            if !line.attached.is_empty() {
                self.push(Entry::Attached(line.attached.clone()));
                attached.extend(line.attached.iter().cloned());
            }
        }
        self.state = State::Busy;
        self.new_line();
        self.drift.rebase = true;
        let said: Vec<&str> = lines
            .iter()
            .map(|line| line.text.as_str())
            .filter(|text| !text.trim().is_empty())
            .collect();
        let mut text = said.join("\n\n");
        if let Some(also) = also {
            let _ = write!(text, "\n\n{TOLD_WITH_LINE}{also}]");
        }
        Some(Command::Prompt(Prompt { text, attached }))
    }

    /// Whether a line the human sends now goes into the turn the agent
    /// takes, as it goes, rather than waiting for it to end: the agent
    /// takes lines so, and a turn runs that the human has not stopped.
    #[must_use]
    pub fn steers(&self) -> bool {
        let turning = match self.state {
            State::Busy => true,
            State::Asking => self.before_asking == State::Busy,
            _ => false,
        };
        self.steers && turning
    }

    /// Whether the agent side has yet to take a line the human steered
    /// into the turn: a turn that ends meanwhile does not end their line.
    #[must_use]
    pub fn steering(&self) -> bool {
        self.steering > 0
    }

    /// Steers `text`, a line of the human's, into the turn the agent
    /// takes, when it [`Conversation::steers`]: the line counts as the
    /// human's last, as one that starts a turn does.
    fn steer(&mut self, text: &str) -> Option<Command> {
        if !self.steers() {
            return None;
        }
        self.push(Entry::Human(text.to_owned()));
        self.steering += 1;
        self.new_line();
        Some(Command::Steer(text.to_owned().into()))
    }

    /// Takes `text`, a line Cox sends in the human's place, such as the
    /// first line of a chat opened from a chat, and returns the prompt to
    /// send the agent, when it waits for one.
    pub fn told(&mut self, text: &str) -> Option<Command> {
        if text.trim().is_empty() {
            return None;
        }
        self.start_turn(text, Entry::Cox(text.to_owned()))
    }

    /// Whether a line another chat's agent sends now goes into the turn
    /// the agent takes: the agent takes lines so, and a turn runs that
    /// neither waits for the human, whose answer comes first, nor was
    /// stopped.
    #[must_use]
    pub fn takes_told(&self) -> bool {
        self.steers && self.state == State::Busy
    }

    /// Steers `text`, a line Cox sends for another chat's agent, into the
    /// turn the agent takes, when it [`Conversation::takes_told`]: kept as
    /// Cox's, so that the turn is no more the human's for it.
    pub fn told_into(&mut self, text: &str) -> Option<Command> {
        if text.trim().is_empty() || !self.takes_told() {
            return None;
        }
        self.push(Entry::Cox(text.to_owned()));
        self.steering += 1;
        self.new_line();
        Some(Command::Steer(text.to_owned().into()))
    }

    /// Takes `wake`, a schedule waking the standing thread, and returns
    /// the prompt to send the agent, when it waits for one: its line, as
    /// [`Self::told`] sends one of Cox's, kept as the wake it is.
    pub fn woken(&mut self, wake: Wake) -> Option<Command> {
        let line = wake.line.clone();
        self.start_turn(&line, Entry::Wake(wake))
    }

    /// Takes `reports`, of the chats the agent opened, and returns the
    /// prompt to send the agent, when it waits for one: their line, as
    /// [`Self::told`] sends one of Cox's, kept as the reports it tells,
    /// for the human to read them without what Cox tells the agent with
    /// them.
    pub fn reported(&mut self, reports: Reports) -> Option<Command> {
        let line = reports.line.clone();
        self.start_turn(&line, Entry::Reports(reports))
    }

    /// Starts a turn on `text`, shown as `entry`, when the agent waits for
    /// a line: whether the line says anything is its caller's to tell, as
    /// a line of the human's may be what they handed alone.
    fn start_turn(&mut self, text: &str, entry: Entry) -> Option<Command> {
        if self.state != State::Idle {
            return None;
        }
        self.push(entry);
        self.state = State::Busy;
        self.new_line();
        Some(Command::Prompt(text.to_owned().into()))
    }

    /// Counts what runs from now on toward a new line of the human's.
    fn new_line(&mut self) {
        self.turns = 1;
        self.told_line.clear();
        self.raised_line.clear();
        if let Some(goal) = &mut self.goal {
            goal.turns = 1;
        }
    }

    /// What the chat works until, if the human set a goal.
    #[must_use]
    pub fn goal(&self) -> Option<&Goal> {
        self.goal.as_ref()
    }

    /// Sets the chat to work toward `goal`, or, given `None`, toward no
    /// goal, and notes so. A check of the goal that runs is given up.
    pub fn set_goal(&mut self, goal: Option<goal::Goal>) {
        if goal.as_ref() == self.goal.as_ref().map(Goal::what) {
            return;
        }
        self.goal = goal.map(Goal::new);
        let note = match &self.goal {
            Some(goal) => format!("Goal: {}", goal.line()),
            None => "The goal is cleared.".to_owned(),
        };
        self.push(Entry::Note(note));
        if self.checks.is_some() {
            self.stop_checks(CheckState::Waiting);
        }
    }

    /// Shows what the agent proposes, `proposed`, for the human to answer,
    /// with `why` it proposes it, if it said.
    pub fn propose(&mut self, proposed: Proposed, why: Option<String>) {
        self.push(Entry::Proposal(Proposal {
            proposed,
            why: why.filter(|why| !why.trim().is_empty()),
            answer: None,
        }));
    }

    /// What was proposed at `index`, while the human has not answered it.
    #[must_use]
    pub fn proposed(&self, index: usize) -> Option<&Proposed> {
        match self.entries.get(index)? {
            Entry::Proposal(Proposal {
                proposed,
                answer: None,
                ..
            }) => Some(proposed),
            _ => None,
        }
    }

    /// Takes the human's `answer` to what was proposed at `index`, unless
    /// they answered it already. Carrying it out is the caller's.
    pub fn answer_proposal(&mut self, index: usize, answer: Answer) {
        if let Some(Entry::Proposal(Proposal {
            answer: taken @ None,
            ..
        })) = self.entries.get_mut(index)
        {
            *taken = Some(answer);
            self.changed.insert(index);
        }
    }

    /// The options of the permission request the agent waits on, if it
    /// waits on one.
    #[must_use]
    pub fn asked(&self) -> Option<&[String]> {
        match self.asked_entry() {
            Some(Entry::Permission { options, .. }) => Some(options),
            _ => None,
        }
    }

    /// How many options the human chooses between, by their numbers, while
    /// the agent waits on them: those of a permission request, the ways
    /// to log in, or the options of a question the agent asks alone, of
    /// which the human picks one.
    #[must_use]
    pub fn options_asked(&self) -> usize {
        match self.asked_entry() {
            Some(Entry::Permission { options, .. }) => options.len(),
            Some(Entry::Login { options, .. }) => options.len(),
            Some(Entry::Question { questions, .. }) => match questions.as_slice() {
                [question] if !question.multiple => question.options.len(),
                _ => 0,
            },
            _ => 0,
        }
    }

    /// Whether the agent waits for the human to log in.
    #[must_use]
    pub fn logging_in(&self) -> bool {
        matches!(self.asked_entry(), Some(Entry::Login { .. }))
    }

    /// The index of the entry the agent waits on the human to answer, a
    /// permission request, a question, or the ways to log in, while it
    /// does. The agent
    /// asks one thing at a time, and nothing more until it is answered,
    /// so it is the last ask, wherever notes Cox added since put it.
    #[must_use]
    pub fn asked_at(&self) -> Option<usize> {
        if self.state != State::Asking {
            return None;
        }
        self.entries
            .iter()
            .rposition(|entry| {
                matches!(
                    entry,
                    Entry::Permission { .. } | Entry::Login { .. } | Entry::Question { .. }
                )
            })
            .filter(|&index| {
                matches!(
                    self.entries[index],
                    Entry::Permission { chosen: None, .. }
                        | Entry::Login { chosen: None, .. }
                        | Entry::Question { answer: None, .. }
                )
            })
    }

    /// The entry of [`Self::asked_at`].
    fn asked_entry(&self) -> Option<&Entry> {
        self.asked_at().map(|index| &self.entries[index])
    }

    /// Whether the goal was met as the last turn ended.
    #[must_use]
    pub fn goal_met(&self) -> bool {
        self.goal_met
    }

    /// What the agent waits on the human to answer, while it does: the
    /// entry, and its index, which tells this ask from the next.
    #[must_use]
    pub fn asks_now(&self) -> Option<(usize, &Entry)> {
        self.asked_at().map(|index| (index, &self.entries[index]))
    }

    /// Shows that the agent asks the human to log in, one of the ways of
    /// `options`, and waits for them.
    fn ask_to_log_in(&mut self, options: Vec<LoginOption>, failed: Option<String>) {
        self.push(Entry::Login {
            options,
            failed,
            chosen: None,
        });
        self.wait_on_human();
    }

    /// Has the chat wait for the human to answer what the agent asks, and
    /// then go back to what it was in the middle of: the agent's turn,
    /// what runs as the turn ended, or waiting for the human, as when the
    /// agent first asked, if it asks again meanwhile. Asked as the human
    /// stopped the agent, the agent side gives up without them.
    fn wait_on_human(&mut self) {
        self.before_asking = match self.state {
            State::Stopping | State::Asking => return,
            State::Busy | State::Checking => self.state,
            State::Idle | State::Closed => State::Idle,
        };
        self.state = State::Asking;
    }

    /// Chooses the way at `index` of logging in, while the agent waits for
    /// the human to log in, and returns it.
    pub fn choose_login(&mut self, index: usize) -> Option<LoginOption> {
        let at = self.asked_at()?;
        let Entry::Login {
            options, chosen, ..
        } = &mut self.entries[at]
        else {
            return None;
        };
        let option = options.get(index)?.clone();
        *chosen = Some(index);
        self.changed.insert(at);
        self.state = self.before_asking;
        Some(option)
    }

    /// What the agent asks the human's permission for, while it waits on
    /// the human, as the triggers that gather what the human needs to
    /// answer are told: the call, what it is about to do, and the options.
    #[must_use]
    pub fn asked_about(&self) -> Option<String> {
        let Some(Entry::Permission {
            title,
            content,
            options,
            ..
        }) = self.asked_entry()
        else {
            return None;
        };
        let mut about =
            format!("The chat's agent asks the human's permission for a tool call: {title}");
        for content in content {
            match content {
                Content::Text(text) => {
                    let _ = write!(about, "\n\n{}", text.trim());
                }
                Content::Diff { path, lines } => {
                    let _ = write!(about, "\n\nIts change to {path}:\n");
                    for line in lines {
                        let _ = match line {
                            Line::Same(text) => writeln!(about, " {text}"),
                            Line::Removed(text) => writeln!(about, "-{text}"),
                            Line::Added(text) => writeln!(about, "+{text}"),
                            Line::Skipped(count) => writeln!(about, "[{count} lines]"),
                        };
                    }
                }
            }
        }
        let _ = write!(
            about,
            "\n\nThe human chooses one of: {}.",
            options.join(", ")
        );
        Some(about)
    }

    /// Shows the human the picture or video `shown`, kept from the path
    /// `from`, with `caption`, if given.
    pub fn show_media(
        &mut self,
        shown: crate::media::Shown,
        from: String,
        caption: Option<String>,
    ) {
        self.push(Entry::Media {
            file: shown.file,
            kind: shown.kind,
            from,
            caption,
            size: shown.size,
        });
    }

    /// Notes that the agent showed the human the file at `path`, as it
    /// named it, kept as `file`, Markdown if it is `markdown`, or else
    /// code at `lines`, if it named them.
    pub fn show_file(
        &mut self,
        file: String,
        path: String,
        markdown: bool,
        lines: Option<(usize, usize)>,
    ) {
        self.push(Entry::Shown {
            file,
            path,
            markdown,
            lines,
        });
    }

    /// Notes that the agent showed the human a page of the stage at a
    /// place: `shown`, a map, a trace or a contract shown.
    pub fn show_page(&mut self, shown: Entry) {
        self.push(shown);
    }

    /// Has the triggers named `names` gather what the human needs to
    /// answer the permission request the agent waits on, which shows that
    /// they do until each has said, or [`Self::stop_gathering`].
    pub fn gather(&mut self, names: Vec<String>) {
        if self.asked().is_none() {
            return;
        }
        if let Some(gathered) = self.gathered_mut() {
            *gathered = names
                .into_iter()
                .map(|name| Check {
                    name,
                    state: CheckState::Running,
                    said: None,
                })
                .collect();
        }
    }

    /// Takes what the trigger at `at` of those that gather said, as
    /// `gathered` says.
    pub fn gathered(&mut self, at: usize, gathered: Gathered) {
        let (state, said) = match gathered {
            Gathered::Said(said) => (CheckState::Passed, head(&said, OUTPUT_TAIL)),
            Gathered::Printed(Ran {
                output,
                ended: Ended::Exited(0),
            }) => (CheckState::Passed, tail(&output, OUTPUT_TAIL)),
            Gathered::Printed(Ran { output, ended }) => {
                let output = tail(&output, OUTPUT_TAIL);
                (CheckState::Failed, format!("{output}\n\n({ended})"))
            }
            Gathered::Broken(why) => (CheckState::Broken, why),
        };
        if let Some(check) = self
            .gathered_mut()
            .and_then(|gathered| gathered.get_mut(at))
            .filter(|check| check.state == CheckState::Running)
        {
            check.state = state;
            check.said = Some(said).filter(|said| !said.trim().is_empty());
        }
    }

    /// Stops what gathers yet, as `why` says, as when the human answered
    /// first, or it took too long.
    pub fn stop_gathering(&mut self, why: &str) {
        let Some(gathered) = self.gathered_mut() else {
            return;
        };
        for check in gathered {
            if check.state == CheckState::Running {
                check.state = CheckState::Broken;
                check.said = Some(why.to_owned());
            }
        }
    }

    /// Whether triggers gather yet what the human needs to answer the
    /// permission request the agent waits on.
    #[must_use]
    pub fn gathering(&self) -> bool {
        match self.asked_entry() {
            Some(Entry::Permission { gathered, .. }) => gathered
                .iter()
                .any(|check| check.state == CheckState::Running),
            _ => false,
        }
    }

    /// The headlines of what the triggers gathered for the permission
    /// request the agent waits on: the first line each said.
    #[must_use]
    pub fn headlines(&self) -> Vec<&str> {
        match self.asked_entry() {
            Some(Entry::Permission { gathered, .. }) => gathered
                .iter()
                .filter(|check| matches!(check.state, CheckState::Passed | CheckState::Failed))
                .filter_map(|check| check.said.as_deref().and_then(headline))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// What the triggers gathered for the last permission request, as it
    /// stands, to change.
    fn gathered_mut(&mut self) -> Option<&mut Vec<Check>> {
        let index = self
            .entries
            .iter()
            .rposition(|entry| matches!(entry, Entry::Permission { .. }))?;
        self.changed.insert(index);
        match &mut self.entries[index] {
            Entry::Permission { gathered, .. } => Some(gathered),
            _ => None,
        }
    }

    /// Chooses the option at `index` of the permission request the agent
    /// waits on, or of the one question it asks, of which the human picks
    /// one, and returns the answer to send.
    pub fn choose(&mut self, index: usize) -> Option<Command> {
        let at = self.asked_at()?;
        if let Entry::Question { questions, .. } = &self.entries[at] {
            let [question] = questions.as_slice() else {
                return None;
            };
            if question.multiple {
                return None;
            }
            return self.answer_question(QuestionAnswer::Given(vec![Picked {
                chosen: vec![index],
                other: None,
            }]));
        }
        let Entry::Permission {
            options, chosen, ..
        } = &mut self.entries[at]
        else {
            return None;
        };
        if index >= options.len() {
            return None;
        }
        *chosen = Some(index);
        self.changed.insert(at);
        self.state = self.before_asking;
        // The human answered as the plan stands: it is the one the plan
        // is told against from here.
        let planned = self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Plan(steps) => Some(texts(steps)),
            _ => None,
        });
        match planned {
            Some(steps) => self.set_baseline(steps),
            None => self.drift.rebase = true,
        }
        Some(Command::Answer(PermissionAnswer::Select(index)))
    }

    /// Answers the questions the agent waits on the human to answer with
    /// `answer`, when it answers each of them as it may be answered, and
    /// returns the answer to send.
    pub fn answer_question(&mut self, answer: QuestionAnswer) -> Option<Command> {
        let at = self.asked_at()?;
        let Entry::Question {
            questions,
            answer: answered,
            answered_at,
            ..
        } = &mut self.entries[at]
        else {
            return None;
        };
        if let QuestionAnswer::Given(picked) = &answer {
            let takes = picked.len() == questions.len()
                && questions
                    .iter()
                    .zip(picked)
                    .all(|(question, picked)| question.takes(picked));
            if !takes {
                return None;
            }
        }
        *answered = Some(answer.clone());
        *answered_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok());
        self.changed.insert(at);
        self.state = self.before_asking;
        Some(Command::AnswerQuestion(answer))
    }

    /// Takes `steps` as the baseline, the plan told against from here.
    fn set_baseline(&mut self, steps: Vec<String>) {
        self.drift.rebase = false;
        self.drift.from = self.entries.len();
        if self.drift.baseline.as_ref() != Some(&steps) {
            self.drift.baseline = Some(steps);
            self.drift.unkept = true;
        }
    }

    /// The steps of the plan the agent first sent after the human's last
    /// line, once it sent one.
    #[must_use]
    pub fn baseline(&self) -> Option<&[String]> {
        self.drift.baseline.as_deref()
    }

    /// Whether the baseline changed since this was last called, to keep.
    pub fn take_baseline_changed(&mut self) -> bool {
        std::mem::take(&mut self.drift.unkept)
    }

    /// What the plan's change since the baseline tells the triggers that
    /// run on it, once the agent changed a step of it, if it did since
    /// this was last called.
    pub fn take_plan_changed(&mut self) -> Option<String> {
        self.drift.fired.take()
    }

    /// How many times the agent changed a step of the plan since the
    /// baseline, as the human is told each time, and what the last time
    /// says, as the news of it.
    #[must_use]
    pub fn plan_changes(&self) -> (usize, Option<String>) {
        let last = self.entries.iter().rev().find_map(|entry| match entry {
            Entry::PlanChanged { added, removed } => Some(changed_steps(added, removed)),
            _ => None,
        });
        (self.drift.changes, last)
    }

    /// Tells the steps of the plan the agent sent, `steps`, against the
    /// baseline, or takes them as the baseline, as the first after a
    /// line of the human's: a step added, removed or changed shows how
    /// the plan stands against it, and is fired for the triggers that run
    /// on it. A step that only went further changes nothing.
    fn follow_plan(&mut self, steps: Vec<String>) {
        let Some(baseline) = self.drift.baseline.as_ref().filter(|_| !self.drift.rebase) else {
            self.set_baseline(steps);
            return;
        };
        let added: Vec<String> = steps
            .iter()
            .filter(|step| !baseline.contains(step))
            .cloned()
            .collect();
        let removed: Vec<String> = baseline
            .iter()
            .filter(|step| !steps.contains(step))
            .cloned()
            .collect();
        let told = self.entries[self.drift.from.min(self.entries.len())..]
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::PlanChanged { added, removed } => Some((added.clone(), removed.clone())),
                _ => None,
            })
            .unwrap_or_default();
        if (&added, &removed) == (&told.0, &told.1) {
            return;
        }
        let new_added: Vec<String> = added
            .iter()
            .filter(|step| !told.0.contains(step))
            .cloned()
            .collect();
        let new_removed: Vec<String> = removed
            .iter()
            .filter(|step| !told.1.contains(step))
            .cloned()
            .collect();
        if !new_added.is_empty() || !new_removed.is_empty() {
            self.drift.changes += 1;
            self.drift.fired = Some(format!(
                "The chat's agent changed the plan it started the human's last line with, \
                 which the human left it to.\n\n{}",
                changed_steps(&added, &removed)
            ));
        }
        self.push(Entry::PlanChanged { added, removed });
    }

    /// Asks the agent to stop the turn it is taking, if one is running and
    /// the human has not asked already, and returns the command to send. The
    /// conversation stays: once the turn ends, the human can send the next
    /// line.
    pub fn cancel(&mut self) -> Option<Command> {
        match self.state {
            State::Busy | State::Asking => {
                if self.checks.is_some() {
                    self.stop_checks(CheckState::Waiting);
                    self.waiting.clear();
                }
                self.state = State::Stopping;
                Some(Command::Cancel)
            }
            // What runs as the turn ended stops; there is no turn to stop.
            State::Checking => {
                self.push(Entry::Note("Stopped.".to_owned()));
                self.stop_checks(CheckState::Waiting);
                self.waiting.clear();
                None
            }
            State::Idle | State::Stopping | State::Closed => None,
        }
    }

    /// The turn ended as `reason` says: a turn the agent ended as it
    /// does, having done what it was asked, is when the goal is looked
    /// at, and the triggers due run.
    fn turn_ended(&mut self, reason: StopReason) {
        self.turn_over(super::meter::ended_for(reason), None);
        if let Some(note) = ended(reason) {
            self.push(Entry::Note(note.to_owned()));
        }
        // A line steered into the turn, which the agent side has not
        // taken yet, starts a turn of its own, which ends the human's line.
        if self.steering() {
            self.state = State::Busy;
            return;
        }
        // A trigger by: this tells the agent once for a line, so that the
        // turn it starts does not tell it again.
        let mut due = std::mem::take(&mut self.due);
        due.retain(|due| !matches!(due.does, Does::Tell(_)) || !self.told_line.contains(&due.file));
        let mut rest = VecDeque::from(due);
        let first = if self.goal.is_some() {
            Some(At::Goal)
        } else {
            rest.pop_front().map(At::Trigger)
        };
        self.goal_met = false;
        match first {
            Some(at) if reason == StopReason::EndTurn && self.state == State::Busy => {
                self.met = Met::No;
                self.run_checks(at, rest, None);
            }
            _ => self.state = State::Idle,
        }
    }

    /// The index of the entry of tool call `id`, if it has one.
    fn tool_call_entry(&self, id: &str) -> Option<usize> {
        self.entries.iter().rposition(
            |entry| matches!(entry, Entry::ToolCall { id: shown_id, .. } if shown_id == id),
        )
    }

    /// Shows news of a tool call: in place of the call's entry once it has
    /// one, so a call shows as running until it ends. What a permission
    /// request for the call shows already, the call does not show again.
    fn show_tool_call(
        &mut self,
        id: String,
        title: Option<String>,
        command: bool,
        content: Option<Vec<Content>>,
        result: Option<ToolCallResult>,
    ) {
        // What a command shows while it runs says what it is for, as
        // Claude's description of its Bash call: kept, as what it printed
        // takes its place once it ends.
        let told_about = || {
            content
                .as_deref()
                .filter(|_| result.is_none())
                .and_then(|content| {
                    content.iter().find_map(|content| match content {
                        Content::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
                        Content::Diff { .. } => None,
                    })
                })
        };
        let Some(index) = self.tool_call_entry(&id) else {
            self.push(Entry::ToolCall {
                id,
                title: title.unwrap_or_else(|| "a tool call".to_owned()),
                command,
                about: told_about().filter(|_| command).map(str::to_owned),
                content: content.unwrap_or_default(),
                result,
            });
            return;
        };
        let told_about = told_about().map(str::to_owned);
        let content = content.map(|content| {
            let asked = self.entries[index + 1..].iter().any(|entry| {
                matches!(entry, Entry::Permission { id: asked_id, content: asked, .. }
                    if *asked_id == id && *asked == content)
            });
            if asked { Vec::new() } else { content }
        });
        self.changed.insert(index);
        if let Entry::ToolCall {
            title: shown_title,
            command: shown_command,
            about,
            content: shown_content,
            result: shown_result,
            ..
        } = &mut self.entries[index]
        {
            if let Some(title) = title {
                *shown_title = title;
            }
            *shown_command |= command;
            if *shown_command && about.is_none() {
                *about = told_about;
            }
            if let Some(content) = content {
                *shown_content = content;
            }
            // News of a call that ended does not start it again.
            if result.is_some() {
                *shown_result = result;
            }
        }
    }

    /// Shows the plan the agent works to: in place of the plan it sent
    /// before in the turn, if it did, so that the turn shows one plan, as
    /// it stands. Each step keeps when it came to its state from the
    /// plan the agent sent last, in this turn or one before, if it was
    /// so there, and is stamped now otherwise.
    fn plan(&mut self, steps: Vec<Step>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok());
        let was = self.last_steps();
        let (steps, matched) = self.stamped(was.as_deref().unwrap_or_default(), steps, now);
        let texts = texts(&steps);
        let turn = self
            .entries
            .iter()
            .rposition(is_turn_start)
            .map_or(0, |start| start + 1);
        let planned = self.entries[turn..]
            .iter()
            .rposition(|entry| matches!(entry, Entry::Plan(_)));
        match planned {
            Some(index) => {
                self.entries[turn + index] = Entry::Plan(steps.clone());
                self.changed.insert(turn + index);
            }
            None => self.push(Entry::Plan(steps.clone())),
        }
        if let Some(was) = was {
            self.revise(was, &steps, &matched);
        }
        self.follow_plan(texts);
    }

    /// The steps of the plan the agent sent last, in this turn or one
    /// before, if it sent one.
    fn last_steps(&self) -> Option<Vec<Step>> {
        self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Plan(steps) => Some(steps.clone()),
            _ => None,
        })
    }

    /// Writes a receipt of how `steps`, the plan the agent sent, differ
    /// from `was`, the one it sent before, each step of `steps` the one
    /// of `was` that `matched` names, if any, when a step came, went, was
    /// reworded or was undone: as an entry of its own after what came
    /// before it, or, once the turn has [`REVISIONS`] of them, in place
    /// of its last, which then takes in the change.
    fn revise(&mut self, was: Vec<Step>, steps: &[Step], matched: &[Option<usize>]) {
        let revision = Revision::between(&was, steps, matched);
        if revision.is_empty() {
            return;
        }
        let turn = self
            .entries
            .iter()
            .rposition(is_turn_start)
            .map_or(0, |start| start + 1);
        let receipts: Vec<usize> = (turn..self.entries.len())
            .filter(|&at| matches!(self.entries[at], Entry::PlanRevised(_)))
            .collect();
        if receipts.len() >= REVISIONS
            && let Some(&last) = receipts.last()
            && let Some(revising) = self
                .revising
                .as_ref()
                .filter(|revising| revising.at == last)
            && let Entry::PlanRevised(kept) = &self.entries[last]
        {
            // The step of the plan before the last receipt each step is,
            // by what coxd knows it by, which a reworded step keeps.
            let from = &revising.from;
            let matched: Vec<Option<usize>> = steps
                .iter()
                .map(|step| {
                    step.id
                        .and_then(|id| from.iter().position(|was| was.id == Some(id)))
                })
                .collect();
            let changes = kept.changes + 1;
            self.entries[last] = Entry::PlanRevised(Revision {
                changes,
                ..Revision::between(from, steps, &matched)
            });
            self.changed.insert(last);
            return;
        }
        self.revising = Some(Revising {
            at: self.entries.len(),
            from: was,
        });
        self.push(Entry::PlanRevised(revision));
    }

    /// `steps`, each with when it came to its state and what the chat
    /// knows it by, as the step of `was`, the plan the agent sent last,
    /// it is has them: the one by the same text, or else the one it reads
    /// most like, as reworded, once alike enough. A step keeps when it
    /// came to its state if it was so there, and is stamped `now`
    /// otherwise; one that is new, or that an older Cox kept, is known by
    /// the next id. With them, the step of `was` each is, by its place
    /// there, if any.
    fn stamped(
        &mut self,
        was: &[Step],
        steps: Vec<Step>,
        now: Option<i64>,
    ) -> (Vec<Step>, Vec<Option<usize>>) {
        let mut taken = vec![false; was.len()];
        let mut matched: Vec<Option<usize>> = Vec::with_capacity(steps.len());
        for step in &steps {
            let same = (0..was.len()).find(|&at| !taken[at] && was[at].text == step.text);
            if let Some(at) = same {
                taken[at] = true;
            }
            matched.push(same);
        }
        for (step, matched) in steps.iter().zip(&mut matched) {
            if matched.is_some() {
                continue;
            }
            let reworded = (0..was.len())
                .filter(|&at| !taken[at])
                .map(|at| (at, alike(&was[at].text, &step.text)))
                .filter(|(_, score)| *score >= REWORDED)
                .max_by(|one, other| one.1.total_cmp(&other.1))
                .map(|(at, _)| at);
            if let Some(at) = reworded {
                taken[at] = true;
            }
            *matched = reworded;
        }
        let mut last = self.last_step_id();
        let steps = steps
            .into_iter()
            .zip(&matched)
            .map(|(step, &matched)| {
                let before = matched.map(|at| &was[at]);
                let since = before
                    .filter(|before| before.state == step.state)
                    .map_or(now, |before| before.since);
                let started = match step.state {
                    StepState::Pending => None,
                    // Under way since it was seen so, or since now; done,
                    // since it was seen under way, if it was.
                    StepState::InProgress => before.and_then(started_of).or(now),
                    StepState::Completed => before.and_then(started_of),
                };
                let id = before.and_then(|before| before.id).unwrap_or_else(|| {
                    last += 1;
                    last
                });
                Step {
                    since,
                    started,
                    id: Some(id),
                    ..step
                }
            })
            .collect();
        self.steps_made = last;
        (steps, matched)
    }

    /// The last id a step of the chat's plans got, or 0 before any did:
    /// of those its plans have, or had in a plan since sent in its place.
    fn last_step_id(&self) -> u64 {
        self.steps_made
    }

    /// The title the agent gave its session, if it gave one.
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The first line sent to the agent, by the human or by Cox in their
    /// place, if one was.
    #[must_use]
    pub fn first_line(&self) -> Option<&str> {
        self.entries.iter().find_map(|entry| match entry {
            Entry::Human(text) | Entry::Cox(text) => {
                text.lines().map(str::trim).find(|line| !line.is_empty())
            }
            _ => None,
        })
    }

    /// The first line of what came last in the last turn, the agent's
    /// reply or Cox's note of how the turn ended, if anything did.
    #[must_use]
    pub fn last_said(&self) -> Option<&str> {
        self.last_told()?
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
    }

    /// What the agent told in the last turn, whole, as [`Self::last_told`]
    /// says, but for what ran as the turn ended and the notes it added,
    /// which the judge of the goal, or the agent of a trigger, is not told
    /// as the turn's.
    #[must_use]
    pub fn turn_told(&self) -> Option<&str> {
        let start = self
            .entries
            .iter()
            .rposition(is_turn_start)
            .map_or(0, |start| start + 1);
        told_in(&self.entries[start..])
    }

    /// What the agent replied last in the last turn, whole, if it replied:
    /// for one stopped, what it said before it stopped, ahead of Cox's
    /// note that it did.
    #[must_use]
    pub fn turn_reply(&self) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .take_while(|entry| !is_turn_start(entry))
            .find_map(|entry| match entry {
                Entry::Reply(text) => Some(text.as_str()),
                _ => None,
            })
    }

    /// What came last in the last turn, whole: the agent's reply or Cox's
    /// note of how the turn ended, if anything did.
    /// That the agent compacted its context since
    /// ([`Entry::Compacted`]), and what Cox noted beside the turn
    /// ([`Entry::Aside`]), as that it took away the chat's worktree once
    /// the chat was done, are no part of it, so that it stays what the
    /// agent that ran the chat is told as its report.
    #[must_use]
    pub fn last_told(&self) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .take_while(|entry| !is_turn_start(entry))
            .find_map(|entry| match entry {
                Entry::Reply(text) | Entry::Note(text) => Some(text.as_str()),
                _ => None,
            })
    }

    /// What the session did not offer of the model the agent that opened
    /// the chat asked for, as Cox told it, if anything.
    #[must_use]
    pub fn unoffered(&self) -> Option<&str> {
        self.unoffered.as_deref()
    }

    /// What the agent asks permission for, what it asks the human, or that
    /// it asks the human to log in, while it waits on the human.
    #[must_use]
    pub fn asking_for(&self) -> Option<&str> {
        match self.asked_entry() {
            Some(Entry::Permission { title, .. }) => Some(title),
            Some(Entry::Login { .. }) => Some("log in"),
            Some(Entry::Question {
                message, questions, ..
            }) => Some(match questions.as_slice() {
                [
                    Question {
                        header: Some(header),
                        ..
                    },
                ] => header,
                _ => message,
            }),
            _ => None,
        }
    }

    /// The plan the agent worked to in the last turn, as it stands, if it
    /// sent one: the turn that runs, or the one that ended, until the
    /// human sends the next line.
    #[must_use]
    pub fn last_plan(&self) -> Option<&[Step]> {
        self.entries
            .iter()
            .rev()
            .take_while(|entry| !is_turn_start(entry))
            .find_map(|entry| match entry {
                Entry::Plan(steps) => Some(steps.as_slice()),
                _ => None,
            })
    }

    /// The last receipt of how the plan changed in the last turn, if it
    /// changed: what tells why how far the plan [`Self::last_plan`] went
    /// moved as it did.
    #[must_use]
    pub fn last_revision(&self) -> Option<&Revision> {
        self.entries
            .iter()
            .rev()
            .take_while(|entry| !is_turn_start(entry))
            .find_map(|entry| match entry {
                Entry::PlanRevised(revision) => Some(revision),
                _ => None,
            })
    }

    /// Shows a permission request with what its tool call is about to do:
    /// what the request tells, or else what the call shows, which then
    /// shows only here. The request waits on the human, unless Cox
    /// `decided` it already, as the chat's setup says.
    fn ask(
        &mut self,
        id: String,
        title: Option<String>,
        content: Option<Vec<Content>>,
        options: Vec<String>,
        decided: Option<usize>,
    ) {
        let call = self.tool_call_entry(&id);
        let shown = call.and_then(|index| match &mut self.entries[index] {
            Entry::ToolCall { content, .. } => Some(content),
            _ => None,
        });
        let content = match shown {
            Some(shown) => {
                let content = content.unwrap_or_else(|| shown.clone());
                if *shown == content {
                    shown.clear();
                    self.changed.extend(call);
                }
                content
            }
            None => content.unwrap_or_default(),
        };
        self.push(Entry::Permission {
            id,
            title: title.unwrap_or_else(|| "a tool call".to_owned()),
            content,
            options,
            chosen: decided,
            by_setup: decided.is_some(),
            gathered: Vec::new(),
        });
    }

    /// Takes `commands` as those the agent runs now.
    fn commands_told(&mut self, commands: Vec<SlashCommand>) {
        if commands != self.commands {
            self.commands = commands;
            self.unkept.commands = true;
        }
    }

    /// Takes `settings` as how the session is set now.
    fn settings_set(&mut self, settings: Vec<Setting>) {
        if settings != self.settings {
            self.settings = settings;
            self.unkept.settings = true;
        }
    }

    /// Notes how the agent's session opened, as `how` says.
    fn opened(&mut self, how: Opened) {
        match how {
            Opened::New => {}
            Opened::Resumed => {
                self.push(Entry::Note(
                    "Resumed: the agent goes on from here.".to_owned(),
                ));
            }
            Opened::Retold {
                lost,
                instructions,
                context,
            } => {
                // A chat with no session to go on with, as one that
                // moved into a sketch, goes on as if it had one.
                if lost {
                    self.push(Entry::Note(
                    "The agent could not resume its session: a new one is told the conversation so far."
                        .to_owned(),
                ));
                }
                for path in instructions {
                    self.push(Entry::Note(instructions_note(&path)));
                }
                if let Some(context) = context {
                    self.push(Entry::Note(context_note(&context)));
                }
            }
        }
    }

    /// Shows what the agent side sent.
    pub fn apply(&mut self, event: AgentEvent) {
        if Spent::hear(&mut self.spent, &event) {
            self.unkept.spent = true;
        }
        match event {
            AgentEvent::Titled(title) => self.title = Some(title),
            AgentEvent::Commands(commands) => self.commands_told(commands),
            AgentEvent::Settings(settings) => self.settings_set(settings),
            AgentEvent::SettingFailed { name, error } => {
                self.push(Entry::Note(format!(
                    "The agent did not set {name}: {error}"
                )));
            }
            AgentEvent::Unoffered(unoffered) => {
                self.push(Entry::Note(unoffered.clone()));
                self.unoffered = Some(unoffered);
            }
            AgentEvent::Steered => self.steering = self.steering.saturating_sub(1),
            AgentEvent::WentOn => self.push(Entry::Note(WENT_ON.to_owned())),
            AgentEvent::Compacted(compaction) => {
                self.push(Entry::Compacted(compaction_note(&compaction)));
            }
            // The chat keeps which tasks run, for coxd's updates, and
            // shows what the agent spent apart from the conversation,
            // which shows neither. That Cox is connected to the agent is
            // for the telemetry.
            AgentEvent::Task(_)
            | AgentEvent::Usage(_)
            | AgentEvent::TurnTokens(_)
            | AgentEvent::Connected => {}
            AgentEvent::Opened { how, steers, .. } => {
                self.steers = steers;
                self.opened(how);
            }
            AgentEvent::ReplyText(text) => {
                if let Some(Entry::Reply(reply)) = self.entries.last_mut() {
                    reply.push_str(&text);
                    self.changed.insert(self.entries.len() - 1);
                } else {
                    self.push(Entry::Reply(text));
                }
            }
            AgentEvent::ThoughtText(text) => {
                if let Some(Entry::Thought(thought)) = self.entries.last_mut() {
                    thought.push_str(&text);
                    self.changed.insert(self.entries.len() - 1);
                } else {
                    self.push(Entry::Thought(text));
                }
            }
            AgentEvent::Plan(steps) => self.plan(steps),
            AgentEvent::ToolCall {
                id,
                title,
                kind,
                content,
                result,
            } => {
                let command = kind == Some(cox_acp::ToolKind::Execute);
                self.show_tool_call(id, title, command, content, result);
            }
            AgentEvent::PermissionRequest {
                id,
                title,
                content,
                options,
            } => {
                self.ask(id, title, content, options, None);
                self.wait_on_human();
            }
            // Cox answered, as the chat is set up: the human sees what was
            // asked, and what was chosen, and the turn goes on.
            AgentEvent::PermissionDecided {
                id,
                title,
                content,
                options,
                chosen,
            } => self.ask(id, title, content, options, Some(chosen)),
            AgentEvent::TurnEnded(reason) => self.turn_ended(reason),
            AgentEvent::LoginNeeded { options, failed } => self.ask_to_log_in(options, failed),
            AgentEvent::Question { message, questions } => {
                self.push(Entry::Question {
                    message,
                    questions,
                    answer: None,
                    answered_at: None,
                });
                self.wait_on_human();
            }
            AgentEvent::Note(note) => self.push(Entry::Aside(note)),
            AgentEvent::TurnFailed(error) => self.turn_failed(TurnOver::Failed, &error),
            AgentEvent::TurnLimited(error) => self.turn_failed(TurnOver::Limited, &error),
            AgentEvent::Closed(error) => self.agent_closed(error.as_deref()),
        }
    }

    /// The turn failed, as `how` says, for `error`, as the agent said.
    fn turn_failed(&mut self, how: TurnOver, error: &str) {
        self.turn_over(how, Some(error));
        self.push(Entry::Note(if how == TurnOver::Limited {
            format!("The turn stopped at a limit: {error}")
        } else {
            format!("The turn failed: {error}")
        }));
        // A line steered into it, which the agent side has not taken yet,
        // starts a turn of its own.
        self.state = if self.steering() {
            State::Busy
        } else {
            State::Idle
        };
    }

    /// The agent closed, for `error` if it failed.
    fn agent_closed(&mut self, error: Option<&str>) {
        let note = match error {
            Some(error) => format!("The agent closed: {error}"),
            None => "The agent closed.".to_owned(),
        };
        // A turn running ends with the agent.
        if matches!(self.state, State::Busy | State::Asking | State::Stopping) {
            self.turn_over(TurnOver::Closed, error);
        }
        self.push(Entry::Note(note));
        self.state = State::Closed;
        self.checks = None;
        self.steering = 0;
        // The commands stay, for the line that starts the agent again.
    }
}

/// What the card that asks the human to log in says, with why logging
/// in `failed`, as the agent said, if it did.
#[must_use]
pub fn login_title(failed: Option<&str>) -> String {
    match failed {
        Some(failed) => format!("The agent asks you to log in: {failed}"),
        None => "The agent asks you to log in.".to_owned(),
    }
}

/// What the button of a way to log in says: its name, what it is, and, for
/// a way carried out in a terminal, that it runs there.
#[must_use]
pub fn login_label(option: &LoginOption) -> String {
    let mut label = option.name.clone();
    if let Some(description) = option.description.as_deref().map(str::trim)
        && !description.is_empty()
    {
        label = format!("{label}: {description}");
    }
    if option.terminal.is_some() {
        label.push_str(" (in a terminal)");
    }
    label
}

/// The note that says the human switched the chat from the agent named
/// `from` to the one named `to`.
#[must_use]
pub fn switched_note(from: &str, to: &str) -> String {
    format!("Agent: {to}, in place of {from}. It goes on from the conversation so far.")
}

/// The row that says what woke the standing thread, a schedule by its
/// name, a wake it booked by what for, or what happened in the chats by
/// how many chats, and when, in the time of `zone`.
#[must_use]
pub fn woke_note(wake: &Wake, zone: &jiff::tz::TimeZone) -> String {
    let name = wake.by.label();
    let at = jiff::Timestamp::from_millisecond(wake.at).map_or_default(|at| {
        at.to_zoned(zone.clone())
            .strftime("%m/%d %H:%M")
            .to_string()
    });
    format!("Woke · {name} · {at}")
}

/// The row of `wakes`, one after another, that found nothing: what woke
/// the standing thread, when, in the time of `zone`, and how many times,
/// when more than once. What woke it is not said of wakes that differ in
/// it.
#[must_use]
pub fn quiet_note(wakes: &[&Wake], zone: &jiff::tz::TimeZone) -> String {
    let (Some(first), Some(last)) = (wakes.first(), wakes.last()) else {
        return String::new();
    };
    let at = |wake: &Wake, format: &str| {
        jiff::Timestamp::from_millisecond(wake.at)
            .map_or_default(|at| at.to_zoned(zone.clone()).strftime(format).to_string())
    };
    let mut row = vec![match wakes.len() {
        1 => "Woke".to_owned(),
        times => format!("Woke ×{times}"),
    }];
    if wakes.iter().all(|wake| wake.by == first.by) {
        row.push(first.by.label());
    }
    let from = at(first, "%m/%d %H:%M");
    row.push(if wakes.len() == 1 {
        from
    } else if at(first, "%m/%d") == at(last, "%m/%d") {
        format!("{from}–{}", at(last, "%H:%M"))
    } else {
        format!("{from}–{}", at(last, "%m/%d %H:%M"))
    });
    row.push("Nothing found".to_owned());
    row.join(" · ")
}

/// The note that tells the human which instructions the agent gets,
/// those of the file at `path`.
#[must_use]
pub fn instructions_note(path: &Path) -> String {
    format!("Instructions: {}", crate::paths::shortened(path))
}

/// The note that tells the human the context the agent was set up with,
/// by the chat that opened its chat.
#[must_use]
pub fn context_note(context: &str) -> String {
    format!("Context: {}", context.trim())
}

/// The note that tells the human a chat works in `folder`, a sketch's,
/// apart from the project.
#[must_use]
pub fn sketch_note(folder: &Path) -> String {
    format!(
        "Sketch: works in {}, apart from the project.",
        folder.display()
    )
}

/// The note that tells the human a chat works in `folder`, in place of
/// its project's, as the chat of a schedule works where it says.
#[must_use]
pub fn folder_note(folder: &Path) -> String {
    format!("Works in: {}", crate::paths::shortened(folder))
}

/// Whether `entry` starts a turn: a line sent to the agent, by the human
/// or by Cox in their place, a wake, or the reports of chats it opened.
fn is_turn_start(entry: &Entry) -> bool {
    matches!(
        entry,
        Entry::Human(_) | Entry::Cox(_) | Entry::Wake(_) | Entry::Reports(_)
    )
}

/// What the agent told in `turn`, the entries after the one that started
/// it, as [`Conversation::turn_told`] says.
fn told_in(turn: &[Entry]) -> Option<&str> {
    let checked = turn
        .iter()
        .rposition(|entry| entry.checks().is_some())
        .unwrap_or(turn.len());
    turn[..checked].iter().rev().find_map(|entry| match entry {
        Entry::Reply(text) | Entry::Note(text) => Some(text.as_str()),
        _ => None,
    })
}

/// What the agent told in `turn`, the entries after the one that started
/// it until the next that starts one, as [`Conversation::turn_told`] says
/// of the last turn.
#[must_use]
pub fn told_in_turn(turn: &[Entry]) -> Option<&str> {
    told_in(turn)
}

/// How long the one line of what a turn told is, at most, in characters.
const GIST_MOST: usize = 120;

/// What `told`, what the agent told in a turn, says, in one line, for a
/// place that has room for no more, as the hover of a wake's mark: how
/// it starts, its first line that says something, without the marks of
/// Markdown, [`GIST_MOST`] characters of it at most. Of a table, the
/// first row under its head, its cells one after another. Nothing when it
/// says nothing but [`QUIET`].
#[must_use]
pub fn gist(told: &str) -> Option<String> {
    let lines: Vec<&str> = told.lines().map(str::trim).collect();
    let rule = |line: &str| {
        line.len() >= 3
            && line
                .chars()
                .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '*' | '_'))
    };
    let line = lines.iter().enumerate().find_map(|(at, line)| {
        let heads = lines
            .get(at + 1)
            .is_some_and(|next| next.starts_with('|') && rule(next));
        if line.is_empty() || rule(line) || line.starts_with("```") || heads {
            return None;
        }
        let said = if line.starts_with('|') {
            let cells: Vec<&str> = line
                .split('|')
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect();
            cells.join(" · ")
        } else {
            let line = line.trim_start_matches(['#', '>', ' ']);
            let line = ["- ", "* ", "+ "]
                .iter()
                .find_map(|bullet| line.strip_prefix(bullet))
                .unwrap_or(line);
            line.to_owned()
        };
        let said = said.replace("**", "").replace("__", "").replace('`', "");
        let said = said.trim();
        (!said.is_empty() && !said.eq_ignore_ascii_case(QUIET)).then(|| said.to_owned())
    })?;
    Some(match line.char_indices().nth(GIST_MOST) {
        Some((cut, _)) => format!("{}\u{2026}", line[..cut].trim_end()),
        None => line,
    })
}

/// The line a wake's reply ends with when it found nothing for the human.
/// A wake's line asks for it, [`found_nothing`] reads it, and the phone's
/// page is told it: nothing else knows it.
pub const QUIET: &str = "NOTHING TO TELL";

/// Whether `told`, what the agent told in a wake's turn, says that the
/// wake found nothing for the human: its last line that says anything is
/// [`QUIET`], whatever its case and the marks around it.
#[must_use]
pub fn found_nothing(told: Option<&str>) -> bool {
    let last = told.and_then(|told| {
        told.lines()
            .map(|line| line.trim_matches(|c: char| !c.is_alphanumeric()))
            .rfind(|line| !line.is_empty())
    });
    last.is_some_and(|last| last.eq_ignore_ascii_case(QUIET))
}

/// The turns of the wakes among `entries` that found nothing for the
/// human, in order, each from its wake to the entry before the next turn.
/// The last turn is none of them while it is `running`: it has yet to
/// find something or nothing.
#[must_use]
pub fn quiet_wakes(entries: &[Entry], running: bool) -> Vec<Range<usize>> {
    let mut quiet = Vec::new();
    for (wake, entry) in entries.iter().enumerate() {
        // A wake that tells of a chat that ended is never quiet.
        if !matches!(entry, Entry::Wake(woke) if woke.by.may_be_quiet()) {
            continue;
        }
        let end = entries[wake + 1..]
            .iter()
            .position(is_turn_start)
            .map_or(entries.len(), |next| wake + 1 + next);
        let over = end < entries.len() || !running;
        if over && found_nothing(told_in(&entries[wake + 1..end])) {
            quiet.push(wake..end);
        }
    }
    quiet
}

/// The runs of [`quiet_wakes`] among `entries`: the turns of the wakes
/// that found nothing, those right after one another as one.
#[must_use]
pub fn quiet_runs(entries: &[Entry], running: bool) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for turn in quiet_wakes(entries, running) {
        match runs.last_mut() {
            Some(run) if run.end == turn.start => run.end = turn.end,
            _ => runs.push(turn),
        }
    }
    runs
}

/// The last `length` characters of `text`, at most, less blank lines at
/// its end, with a mark of what is left out.
/// The start of `text`, at most `length` characters of it.
fn head(text: &str, length: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(length) {
        Some((end, _)) => format!("{}[…]", &text[..end]),
        None => text.to_owned(),
    }
}

/// The headline of what a trigger gathered, `said`: its first line, as
/// it reads, without the marks of a Markdown heading or strong text.
#[must_use]
pub fn headline(said: &str) -> Option<&str> {
    let line = said.lines().map(str::trim).find(|line| !line.is_empty())?;
    let line = line.trim_start_matches('#').trim();
    let line = line
        .strip_prefix("**")
        .and_then(|line| line.strip_suffix("**"))
        .unwrap_or(line);
    Some(line)
}

fn tail(text: &str, length: usize) -> String {
    let text = text.trim_end();
    let count = text.chars().count();
    if count <= length {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(count - length).collect();
    format!("[…]{kept}")
}

/// When `step` was first seen under way, as the step it was before: when
/// it says, or, for one under way an older Cox kept, since it was so.
fn started_of(step: &Step) -> Option<i64> {
    step.started.or_else(|| {
        (step.state == StepState::InProgress)
            .then_some(step.since)
            .flatten()
    })
}

/// What the conversation notes of a turn that ended for `reason`: nothing
/// when the agent ended it as it does, having done what it was asked.
/// What is kept of why a turn ended, of what the agent said, `why`: its
/// first line, as long as [`WHY_KEPT`] at most, for the human to read at
/// a glance where the chat is listed.
fn why_of(why: &str) -> String {
    let line = why
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    match line.char_indices().nth(WHY_KEPT) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line.to_owned(),
    }
}

/// How many characters of why a turn ended are kept, at most.
const WHY_KEPT: usize = 200;

fn ended(reason: StopReason) -> Option<&'static str> {
    match reason {
        StopReason::EndTurn => None,
        StopReason::Cancelled => Some("Stopped."),
        StopReason::MaxTokens => Some("The turn ended: the agent's reply grew too long."),
        StopReason::MaxTurnRequests => {
            Some("The turn ended: the agent asked the model as often as a turn allows.")
        }
        StopReason::Refusal => Some("The turn ended: the agent refused to go on."),
        StopReason::Other => Some("The turn ended, for a reason Cox does not know."),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::agent::Prompt;

    fn asks_to_log_in() -> AgentEvent {
        AgentEvent::LoginNeeded {
            options: vec![
                LoginOption {
                    id: "key".to_owned(),
                    name: "API key".to_owned(),
                    description: Some("Use the key ".to_owned()),
                    terminal: None,
                },
                LoginOption {
                    id: "terminal".to_owned(),
                    name: "Claude".to_owned(),
                    description: None,
                    terminal: Some(TerminalLogin {
                        args: vec!["login".to_owned()],
                        env: BTreeMap::new(),
                    }),
                },
            ],
            failed: None,
        }
    }

    #[test]
    fn waits_for_the_human_to_log_in_and_goes_back_to_the_turn() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");
        conversation.apply(asks_to_log_in());

        assert_eq!(conversation.state(), State::Asking);
        assert!(conversation.logging_in());
        assert_eq!(conversation.options_asked(), 2);
        assert_eq!(conversation.asking_for(), Some("log in"));
        assert_eq!(conversation.choose_login(2), None);
        let chosen = conversation.choose_login(1).expect("there is a second way");
        assert_eq!(chosen.id, "terminal");
        assert_eq!(conversation.state(), State::Busy);
        assert!(!conversation.logging_in());
        assert_eq!(
            conversation.entries().last(),
            Some(&Entry::Login {
                options: match asks_to_log_in() {
                    AgentEvent::LoginNeeded { options, .. } => options,
                    _ => unreachable!(),
                },
                failed: None,
                chosen: Some(1),
            })
        );
    }

    #[test]
    fn the_agents_commands_are_kept_and_stay_once_it_closes() {
        let review = SlashCommand {
            name: "review".to_owned(),
            description: "Review the changes".to_owned(),
            hint: None,
        };
        let mut conversation = Conversation::new();
        conversation.apply(AgentEvent::Commands(vec![review.clone()]));
        assert!(conversation.take_commands_changed());
        conversation.apply(AgentEvent::Commands(vec![review.clone()]));
        assert!(!conversation.take_commands_changed());

        conversation.apply(AgentEvent::Closed(None));
        assert_eq!(conversation.commands(), std::slice::from_ref(&review));

        conversation.switch("claude", "codex");
        assert_eq!(conversation.commands(), []);
    }

    #[test]
    fn logging_in_before_a_line_is_sent_leaves_the_chat_idle() {
        let mut conversation = Conversation::new();
        conversation.apply(asks_to_log_in());
        assert_eq!(conversation.submit("hello"), None);
        conversation.choose_login(0);

        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.submit("hello"),
            Some(Command::Prompt("hello".to_owned().into()))
        );
    }

    #[test]
    fn a_line_on_a_step_tells_the_agent_the_step_and_shows_after_the_line() {
        let mut conversation = Conversation::new();
        let on = OnStep {
            id: 2,
            text: "Rename the setting".to_owned(),
        };

        assert_eq!(
            conversation.submit_on("keep the old name too", Vec::new(), Some(on.clone())),
            Some(Command::Prompt(
                "[The human writes this on the step of your plan: Rename the setting]\n\n\
                 keep the old name too"
                    .to_owned()
                    .into()
            ))
        );
        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("keep the old name too".to_owned()),
                Entry::OnStep(on.clone()),
            ]
        );
        // Not while a turn runs that the line does not go into.
        assert_eq!(conversation.submit_on("and?", Vec::new(), Some(on)), None);
        assert_eq!(conversation.entries().len(), 2);
    }

    #[test]
    fn what_the_human_handed_goes_with_the_line_and_shows_after_it() {
        let mut conversation = Conversation::new();
        let attached = vec![Attachment {
            label: "main.rs:2".to_owned(),
            uri: "file:///work/src/main.rs#L2".to_owned(),
            text: "println!(\"hello\");".to_owned(),
            picture: None,
        }];

        assert_eq!(
            conversation.submit_with("why hello?", attached.clone()),
            Some(Command::Prompt(Prompt {
                text: "why hello?".to_owned(),
                attached: attached.clone(),
            }))
        );
        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("why hello?".to_owned()),
                Entry::Attached(attached.clone()),
            ]
        );
        // Not while a turn runs: the human sends it again after.
        assert_eq!(conversation.submit_with("and?", attached), None);
        assert_eq!(conversation.entries().len(), 2);
    }

    /// A picture the human handed alone.
    fn a_picture() -> Vec<Attachment> {
        let picture =
            cox_core::entry::Picture::named([5; 16], cox_core::entry::PictureFormat::Png, (40, 30));
        vec![Attachment::picture("shot.png".to_owned(), picture)]
    }

    #[test]
    fn a_line_of_pictures_alone_starts_a_turn_and_one_of_nothing_does_not() {
        let mut conversation = Conversation::new();

        assert_eq!(conversation.submit_with(" ", Vec::new()), None);
        assert_eq!(conversation.entries(), []);
        assert_eq!(
            conversation.submit_with("", a_picture()),
            Some(Command::Prompt(Prompt {
                text: String::new(),
                attached: a_picture(),
            }))
        );

        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(
            conversation.entries(),
            [Entry::Human(String::new()), Entry::Attached(a_picture())]
        );
        assert_eq!(conversation.turn_start(), Some((0, "")));
    }

    #[test]
    fn lines_sent_while_a_turn_runs_wait_unread_and_go_as_one_turn_once_it_ends() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");
        conversation.take_changed();

        assert_eq!(conversation.submit("and the tests"), None);
        assert!(conversation.hold_unread("and the tests", Vec::new()));
        assert!(conversation.hold_unread("", a_picture()));
        assert!(
            !conversation.hold_unread(" ", Vec::new()),
            "it says nothing"
        );

        // The agent was given neither: no entry holds them.
        assert_eq!(conversation.entries(), [Entry::Human("hello".to_owned())]);
        let unread: Vec<_> = conversation.unread().iter().map(|line| line.id).collect();
        assert_eq!(unread, [1, 2]);
        assert_eq!(conversation.whole().unread, conversation.unread());
        assert_eq!(conversation.submit_unread(None), None, "the turn runs");

        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(
            conversation.submit_unread(Some("the projects")),
            Some(Command::Prompt(Prompt {
                text: format!("and the tests\n\n{TOLD_WITH_LINE}the projects]"),
                attached: a_picture(),
            }))
        );

        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.unread(), []);
        assert_eq!(
            conversation.entries()[1..],
            [
                Entry::Human("and the tests".to_owned()),
                Entry::Human(String::new()),
                Entry::Attached(a_picture()),
            ]
        );
    }

    #[test]
    fn a_line_that_waits_unread_is_taken_back_and_does_not_go() {
        let mut conversation = Conversation::new();
        assert!(
            !conversation.hold_unread("early", Vec::new()),
            "it goes now"
        );
        conversation.submit("hello");
        conversation.hold_unread("first", Vec::new());
        conversation.hold_unread("second", Vec::new());
        conversation.hold_unread("third", Vec::new());

        let taken = conversation.take_back(Some(&[2, 9]));
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].text, "second");
        let all: Vec<_> = conversation.take_back(None);
        assert_eq!(all.len(), 2);

        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(conversation.submit_unread(None), None);
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn a_window_holds_the_unread_lines_the_daemon_tells_it() {
        let mut daemon = Conversation::new();
        daemon.submit("hello");
        daemon.hold_unread("and the tests", Vec::new());
        let mut window = Conversation::new();

        window.apply_patch(daemon.whole());
        assert_eq!(window.unread(), daemon.unread());

        daemon.take_back(None);
        window.apply_patch(daemon.patch(&[]));
        assert_eq!(window.unread(), []);
    }

    #[test]
    fn a_window_is_told_when_each_entry_was_said() {
        let before = cox_core::store::now();
        let mut daemon = Conversation::new();
        daemon.submit("hello");
        daemon.apply(AgentEvent::ReplyText("Hi".to_owned()));
        let said = daemon.times().to_vec();
        assert_eq!(said.len(), daemon.entries().len());
        assert!(said.iter().all(|at| at.is_some_and(|at| at >= before)));

        let mut window = Conversation::new();
        window.apply_patch(daemon.whole());
        assert_eq!(window.times(), said);

        // A reply that goes on arriving was said when it started; what
        // comes after it has a time of its own.
        daemon.take_changed();
        daemon.apply(AgentEvent::ReplyText(" there.".to_owned()));
        daemon.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        daemon.submit("and again");
        let changed = daemon.take_changed();
        window.apply_patch(daemon.patch(&changed));
        assert_eq!(window.entries(), daemon.entries());
        assert_eq!(window.times(), daemon.times());
        assert_eq!(window.times()[..said.len()], said);
    }

    #[test]
    fn what_a_daemon_that_tells_no_times_said_has_none() {
        let mut daemon = Conversation::new();
        daemon.submit("hello");
        daemon.apply(AgentEvent::ReplyText("Hi".to_owned()));
        let mut told = serde_json::to_value(daemon.whole()).unwrap();
        told.as_object_mut().unwrap().remove("times").unwrap();
        let old: Patch = serde_json::from_value(told).unwrap();

        let mut window = Conversation::new();
        window.apply_patch(old.clone());
        assert_eq!(window.entries(), daemon.entries());
        assert_eq!(window.times(), vec![None; daemon.entries().len()]);

        // Told the times after all, it holds them; cut short, as long as
        // its entries; and a time of no entry it holds is left out.
        window.apply_patch(daemon.whole());
        assert_eq!(window.times(), daemon.times());
        window.apply_patch(Patch {
            len: 1,
            entries: Vec::new(),
            times: vec![(5, 1_000)],
            ..old
        });
        assert_eq!(window.entries().len(), 1);
        assert_eq!(window.times(), &daemon.times()[..1]);
    }

    #[test]
    fn a_chat_read_back_holds_when_each_entry_was_kept() {
        let read = Conversation::closed_at(vec![
            (1_000, Entry::Human("hello".to_owned())),
            (2_000, Entry::Reply("Hi".to_owned())),
        ]);
        assert_eq!(read.times(), [Some(1_000), Some(2_000)]);
        assert_eq!(read.whole().times, [(0, 1_000), (1, 2_000)]);

        let untimed = Conversation::closed(vec![Entry::Human("hello".to_owned())]);
        assert_eq!(untimed.times(), [None]);
        assert_eq!(untimed.whole().times, []);
    }

    #[test]
    fn a_line_of_pictures_alone_steers_into_a_turn() {
        let mut conversation = steering();
        conversation.submit("hello");

        assert_eq!(conversation.submit_with("", Vec::new()), None);
        assert_eq!(
            conversation.submit_with("", a_picture()),
            Some(Command::Steer(Prompt {
                text: String::new(),
                attached: a_picture(),
            }))
        );

        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("hello".to_owned()),
                Entry::Human(String::new()),
                Entry::Attached(a_picture()),
            ]
        );
    }

    #[test]
    fn a_wake_starts_a_turn_on_its_line_and_is_kept_as_the_wake_it_is() {
        let wake = Wake {
            at: 1_764_547_200_000,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look at the pull requests.".to_owned(),
        };
        let mut conversation = Conversation::new();

        let sent = conversation.woken(wake.clone());

        assert_eq!(
            sent,
            Some(Command::Prompt(
                "Look at the pull requests.".to_owned().into()
            ))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.entries(), [Entry::Wake(wake.clone())]);
        assert_eq!(conversation.turn_opener(), Some(&Entry::Wake(wake.clone())));
        // The thread is not named after what a schedule asks.
        assert_eq!(conversation.first_line(), None);

        // A wake that comes while a turn runs does not go.
        assert_eq!(conversation.woken(wake), None);
        assert_eq!(conversation.entries().len(), 1);
    }

    #[test]
    fn reports_start_a_turn_on_their_line_and_are_kept_as_what_each_chat_reported() {
        let reports = Reports {
            of: vec![Report {
                name: "Fix the cart".to_owned(),
                stands: Stands::Ended,
                said: Some("Fixed.".to_owned()),
                ci: Vec::new(),
            }],
            line: "The subagent \"Fix the cart\" ended its turn.".to_owned(),
        };
        let mut conversation = Conversation::new();

        let sent = conversation.reported(reports.clone());

        // The agent is sent the whole line; the conversation keeps who
        // reported what beside it.
        assert_eq!(sent, Some(Command::Prompt(reports.line.clone().into())));
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.entries(), [Entry::Reports(reports.clone())]);
        assert_eq!(conversation.turn_start(), Some((0, reports.line.as_str())));
        // The reports of chats it opened do not name a chat.
        assert_eq!(conversation.first_line(), None);

        // Reports that come while a turn runs do not go.
        assert_eq!(conversation.reported(reports), None);
        assert_eq!(conversation.entries().len(), 1);
    }

    #[test]
    fn a_line_the_human_steers_into_a_wakes_turn_makes_the_turn_theirs() {
        let mut conversation = steering();
        conversation.woken(Wake {
            at: 0,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        });

        conversation.submit("and at the reviews");

        assert_eq!(
            conversation.turn_opener(),
            Some(&Entry::Human("and at the reviews".to_owned()))
        );
    }

    #[test]
    fn what_a_turn_told_is_said_in_one_line_by_how_it_starts() {
        assert_eq!(
            gist("CI failed on #540.\nSee the log.").as_deref(),
            Some("CI failed on #540.")
        );
        assert_eq!(
            gist("\n## **Review** of `float.rs`\n- two comments").as_deref(),
            Some("Review of float.rs")
        );
        assert_eq!(
            gist("- two comments on #561").as_deref(),
            Some("two comments on #561")
        );
        // Of a table, the first row under its head.
        assert_eq!(
            gist("| 項目 | 内容 |\n|---|---|\n| cox #556 | CI 7/7 通過 |\n| その他 | 変化なし |")
                .as_deref(),
            Some("cox #556 · CI 7/7 通過")
        );
        assert_eq!(
            gist(&"é".repeat(GIST_MOST + 5)),
            Some(format!("{}…", "é".repeat(GIST_MOST)))
        );
        assert_eq!(gist("\n---\n```\n"), None);
        assert_eq!(gist("Nothing to tell"), None, "the quiet line says nothing");
    }

    #[test]
    fn the_row_of_a_wake_says_its_schedule_and_when() {
        let wake = Wake {
            at: 1_764_579_600_000,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        };

        assert_eq!(
            woke_note(&wake, &jiff::tz::TimeZone::UTC),
            "Woke · hourly · 12/01 09:00"
        );
        let booked = Wake {
            by: WokenBy::Booked {
                why: "look at the review".to_owned(),
            },
            ..wake
        };
        assert_eq!(
            woke_note(&booked, &jiff::tz::TimeZone::UTC),
            "Woke · Booked · look at the review · 12/01 09:00"
        );
        assert_eq!(
            quiet_note(&[&booked], &jiff::tz::TimeZone::UTC),
            "Woke · Booked · look at the review · 12/01 09:00 · Nothing found"
        );
        let chats = Wake {
            by: WokenBy::Chats {
                chats: 2,
                ended: 0,
                named: Vec::new(),
            },
            ..booked
        };
        assert_eq!(
            woke_note(&chats, &jiff::tz::TimeZone::UTC),
            "Woke · Chats · 2 chats · 12/01 09:00"
        );
        assert_eq!(
            quiet_note(&[&chats], &jiff::tz::TimeZone::UTC),
            "Woke · Chats · 2 chats · 12/01 09:00 · Nothing found"
        );
    }

    fn woke(at: i64, name: &str) -> Wake {
        Wake {
            at,
            by: WokenBy::Schedule {
                name: name.to_owned(),
            },
            line: "Look.".to_owned(),
        }
    }

    #[test]
    fn the_wakes_that_found_nothing_are_those_whose_turns_end_on_the_quiet_line() {
        let wake = |at| Entry::Wake(woke(at, "hourly"));
        let reply = |text: &str| Entry::Reply(text.to_owned());
        let entries = [
            wake(0),
            reply("Checked.\n\nNOTHING TO TELL"),
            wake(1),
            reply("CI failed on #540."),
            Entry::Human("Which check?".to_owned()),
            reply("NOTHING TO TELL"),
            wake(2),
            Entry::Thought("Nothing new.".to_owned()),
            reply("Checked.\n**nothing to tell**"),
            Entry::Note("[EndTurn]".to_owned()),
            wake(3),
            reply("Checked.\n\nNOTHING TO TELL"),
        ];

        // The human's line is no wake, whatever its turn ends on, and a
        // note of how the turn ended is no word of the agent's on what it
        // found.
        let (first, last) = (0..2, 10..12);
        assert_eq!(quiet_wakes(&entries, false), [first.clone(), last]);
        // The last turn has yet to end.
        assert_eq!(quiet_wakes(&entries, true), std::slice::from_ref(&first));
        assert_eq!(quiet_wakes(&entries[..11], false), [first]);
    }

    #[test]
    fn the_row_of_wakes_that_found_nothing_says_when_and_how_many_times() {
        const NINE: i64 = 1_764_579_600_000;
        const MINUTE: i64 = 60_000;
        let utc = jiff::tz::TimeZone::UTC;
        let hourly = [
            woke(NINE, "hourly"),
            woke(NINE + MINUTE, "hourly"),
            woke(NINE + 2 * MINUTE, "hourly"),
        ];
        let hourly: Vec<&Wake> = hourly.iter().collect();

        assert_eq!(
            quiet_note(&hourly[..1], &utc),
            "Woke · hourly · 12/01 09:00 · Nothing found"
        );
        assert_eq!(
            quiet_note(&hourly, &utc),
            "Woke ×3 · hourly · 12/01 09:00–09:02 · Nothing found"
        );
        // Over midnight, the day is told again.
        assert_eq!(
            quiet_note(&[hourly[0], &woke(NINE + 15 * 60 * MINUTE, "hourly")], &utc),
            "Woke ×2 · hourly · 12/01 09:00–12/02 00:00 · Nothing found"
        );
        // Schedules of several names are not named.
        assert_eq!(
            quiet_note(&[hourly[0], &woke(NINE + MINUTE, "pulls")], &utc),
            "Woke ×2 · 12/01 09:00–09:01 · Nothing found"
        );
    }

    #[test]
    fn a_line_of_coxs_with_no_words_starts_no_turn() {
        let mut conversation = Conversation::new();

        assert_eq!(conversation.told(" \n"), None);

        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(conversation.entries(), []);
    }

    #[test]
    fn names_each_way_to_log_in_with_what_it_is_and_where_it_runs() {
        let AgentEvent::LoginNeeded { options, .. } = asks_to_log_in() else {
            unreachable!();
        };
        assert_eq!(login_label(&options[0]), "API key: Use the key");
        assert_eq!(login_label(&options[1]), "Claude (in a terminal)");
        assert_eq!(login_title(None), "The agent asks you to log in.");
        assert_eq!(
            login_title(Some("no key")),
            "The agent asks you to log in: no key"
        );
    }

    #[test]
    fn a_closed_conversation_reopens_to_go_on() {
        let mut conversation = Conversation::closed(vec![
            Entry::Human("hello".to_owned()),
            Entry::Reply("echo: hello".to_owned()),
        ]);
        assert_eq!(conversation.submit("again"), None);

        conversation.reopen();
        assert_eq!(
            conversation.submit("again"),
            Some(Command::Prompt("again".to_owned().into()))
        );
        conversation.apply(AgentEvent::Opened {
            id: "session-1".to_owned(),
            how: Opened::Resumed,
            steers: false,
        });
        assert_eq!(conversation.take_changed(), [2, 3]);
        assert_eq!(
            conversation.entries()[2..],
            [
                Entry::Human("again".to_owned()),
                Entry::Note("Resumed: the agent goes on from here.".to_owned()),
            ]
        );
    }

    #[test]
    fn sends_a_line_when_idle_and_waits_for_the_turn() {
        let mut conversation = Conversation::new();

        assert_eq!(
            conversation.submit("hello"),
            Some(Command::Prompt("hello".to_owned().into()))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.submit("again"), None);
    }

    /// A conversation whose agent steers, as its session said as it
    /// opened.
    fn steering() -> Conversation {
        let mut conversation = Conversation::new();
        conversation.apply(AgentEvent::Opened {
            id: "session-1".to_owned(),
            how: Opened::New,
            steers: true,
        });
        conversation
    }

    #[test]
    fn steers_a_line_into_the_turn_of_an_agent_that_takes_it() {
        let mut conversation = steering();
        assert!(!conversation.steers());
        conversation.submit("hello");
        assert!(conversation.steers());
        conversation.apply(AgentEvent::ReplyText("Working".to_owned()));

        let attached = vec![Attachment {
            label: "main.rs:1".to_owned(),
            uri: "file:///main.rs#L1".to_owned(),
            text: "fn main() {}".to_owned(),
            picture: None,
        }];
        assert_eq!(
            conversation.submit_with("and this too", attached.clone()),
            Some(Command::Steer(Prompt {
                text: "and this too".to_owned(),
                attached: attached.clone(),
            }))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert!(conversation.steering());
        conversation.apply(AgentEvent::Steered);
        assert!(!conversation.steering());
        conversation.apply(AgentEvent::ReplyText("Both done.".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("hello".to_owned()),
                Entry::Reply("Working".to_owned()),
                Entry::Human("and this too".to_owned()),
                Entry::Attached(attached),
                Entry::Reply("Both done.".to_owned()),
            ]
        );
        assert_eq!(conversation.state(), State::Idle);
        assert!(!conversation.steers());
    }

    #[test]
    fn steers_a_line_on_a_step_into_the_turn_with_the_step_after_it() {
        let mut conversation = steering();
        conversation.submit("rename it");
        conversation.apply(AgentEvent::ReplyText("Renaming".to_owned()));
        let on = OnStep {
            id: 1,
            text: "Rename the setting".to_owned(),
        };

        assert_eq!(
            conversation.submit_on("keep the old name", Vec::new(), Some(on.clone())),
            Some(Command::Steer(
                "[The human writes this on the step of your plan: Rename the setting]\n\n\
                 keep the old name"
                    .to_owned()
                    .into()
            ))
        );
        conversation.apply(AgentEvent::Steered);
        conversation.apply(AgentEvent::ReplyText("Kept it.".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("rename it".to_owned()),
                Entry::Reply("Renaming".to_owned()),
                Entry::Human("keep the old name".to_owned()),
                Entry::OnStep(on),
                Entry::Reply("Kept it.".to_owned()),
            ]
        );
    }

    #[test]
    fn holds_a_line_while_an_agent_that_does_not_steer_takes_a_turn() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");

        assert!(!conversation.steers());
        assert_eq!(conversation.submit("and this too"), None);
        assert_eq!(conversation.entries(), [Entry::Human("hello".to_owned())]);
    }

    #[test]
    fn a_turn_that_ends_before_the_agent_side_took_a_steered_line_goes_on() {
        let mut conversation = steering();
        conversation.submit("hello");
        conversation.submit("and this too");

        // The turn ended before the agent side heard the line, which
        // starts a turn of its own.
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(conversation.state(), State::Busy);
        conversation.apply(AgentEvent::Steered);
        conversation.apply(AgentEvent::ReplyText("Done too.".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn a_line_cox_steers_into_a_turn_is_kept_as_cox_s_and_ends_with_the_turn() {
        let mut conversation = steering();
        assert_eq!(conversation.told_into("early"), None, "no turn runs");
        conversation.submit("hello");
        conversation.apply(AgentEvent::ReplyText("Working".to_owned()));

        assert_eq!(conversation.told_into("  "), None);
        assert_eq!(
            conversation.told_into("and the tests"),
            Some(Command::Steer("and the tests".to_owned().into()))
        );
        assert!(conversation.steering());
        conversation.apply(AgentEvent::Steered);
        conversation.apply(AgentEvent::ReplyText("Both done.".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("hello".to_owned()),
                Entry::Reply("Working".to_owned()),
                Entry::Cox("and the tests".to_owned()),
                Entry::Reply("Both done.".to_owned()),
            ]
        );
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(conversation.turn_told(), Some("Both done."));
    }

    #[test]
    fn a_line_cox_steers_into_a_wakes_turn_does_not_make_the_turn_the_human_s() {
        let mut conversation = steering();
        conversation.woken(Wake {
            at: 0,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        });

        conversation.told_into("and at the reviews");

        assert_eq!(
            conversation.turn_opener(),
            Some(&Entry::Cox("and at the reviews".to_owned()))
        );
    }

    #[test]
    fn a_turn_that_ends_before_the_agent_side_took_a_line_cox_steered_goes_on() {
        let mut conversation = steering();
        conversation.told("look");
        conversation.told_into("and the tests");

        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(conversation.state(), State::Busy);
        conversation.apply(AgentEvent::Steered);
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn cox_steers_no_line_into_a_turn_that_asks_was_stopped_or_takes_none() {
        let mut asking = steering();
        asking.submit("hello");
        asking.apply(permission(None));
        assert_eq!(asking.state(), State::Asking);
        assert!(asking.steers(), "a line of the human's goes in");
        assert_eq!(asking.told_into("and the tests"), None);

        let mut stopped = steering();
        stopped.submit("hello");
        stopped.cancel();
        assert_eq!(stopped.told_into("and the tests"), None);

        let mut plain = Conversation::new();
        plain.submit("hello");
        assert_eq!(plain.told_into("and the tests"), None);
        assert_eq!(plain.entries(), [Entry::Human("hello".to_owned())]);
    }

    #[test]
    fn steers_no_line_into_a_turn_the_human_stopped() {
        let mut conversation = steering();
        conversation.submit("hello");
        conversation.cancel();

        assert!(!conversation.steers());
        assert_eq!(conversation.submit("and this too"), None);
    }

    #[test]
    fn joins_reply_pieces_and_returns_to_idle_when_the_turn_ends_as_it_does() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");

        conversation.apply(AgentEvent::ReplyText("echo: ".to_owned()));
        conversation.apply(AgentEvent::ReplyText("hello".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("hello".to_owned()),
                Entry::Reply("echo: hello".to_owned()),
            ]
        );
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn shows_the_commits_of_a_turn_and_names_the_line_it_started_on() {
        let mut conversation = Conversation::new();
        conversation.submit("commit it");
        conversation.apply(AgentEvent::ReplyText("done".to_owned()));
        assert_eq!(conversation.turn_start(), Some((0, "commit it")));
        conversation.committed(Vec::new());
        let commit = Committed {
            folder: "/work".into(),
            repository: None,
            id: "0123456789abcdef".to_owned(),
            subject: "Commit it".to_owned(),
            added: 1,
            removed: 0,
            amended: None,
        };
        conversation.committed(vec![commit.clone()]);
        assert_eq!(commit.short(), "0123456");
        assert_eq!(
            conversation.entries()[1..],
            [
                Entry::Reply("done".to_owned()),
                Entry::Commits(vec![commit])
            ]
        );
    }

    #[test]
    fn joins_thought_pieces_apart_from_the_reply() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");

        conversation.apply(AgentEvent::ThoughtText("Say ".to_owned()));
        conversation.apply(AgentEvent::ThoughtText("it back.".to_owned()));
        conversation.apply(AgentEvent::ReplyText("echo".to_owned()));
        conversation.apply(AgentEvent::ThoughtText("Done.".to_owned()));

        assert_eq!(
            conversation.entries()[1..],
            [
                Entry::Thought("Say it back.".to_owned()),
                Entry::Reply("echo".to_owned()),
                Entry::Thought("Done.".to_owned()),
            ]
        );
    }

    /// `entry`, with no step of a plan told when it came to its state.
    pub(super) fn unstamped(entry: &Entry) -> Entry {
        match entry {
            Entry::Plan(steps) => Entry::Plan(unstamped_steps(steps)),
            entry => entry.clone(),
        }
    }

    /// `steps`, none told when it came to its state.
    pub(super) fn unstamped_steps(steps: &[Step]) -> Vec<Step> {
        steps
            .iter()
            .map(|step| Step {
                since: None,
                started: None,
                id: None,
                ..step.clone()
            })
            .collect()
    }

    pub(super) fn step(text: &str, state: StepState) -> Step {
        Step {
            text: text.to_owned(),
            state,
            since: None,
            started: None,
            id: None,
        }
    }

    #[test]
    fn tells_the_steps_the_agent_changed_from_the_plan_the_human_left_it_to() {
        let mut conversation = Conversation::new();
        conversation.submit("fix it");
        let planned = vec![
            step("Read", StepState::InProgress),
            step("Fix", StepState::Pending),
        ];
        conversation.apply(AgentEvent::Plan(planned));
        assert_eq!(
            conversation.baseline(),
            Some(&["Read".to_owned(), "Fix".to_owned()][..])
        );
        assert!(conversation.take_baseline_changed());

        // A step that only goes further changes nothing.
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::Completed),
            step("Fix", StepState::InProgress),
        ]));
        assert_eq!(conversation.take_plan_changed(), None);
        assert_eq!(conversation.plan_changes().0, 0);

        // A step it adds, and one it leaves out, are told.
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::Completed),
            step("Skip the tests: they need a network", StepState::InProgress),
        ]));
        let told = conversation.take_plan_changed().unwrap();
        assert!(
            told.contains("+ Skip the tests: they need a network"),
            "{told}"
        );
        assert!(told.contains("- Fix"), "{told}");
        assert_eq!(
            conversation.entries().last(),
            Some(&Entry::PlanChanged {
                added: vec!["Skip the tests: they need a network".to_owned()],
                removed: vec!["Fix".to_owned()],
            })
        );
        assert_eq!(
            conversation.plan_changes(),
            (
                1,
                Some("+ Skip the tests: they need a network\n- Fix".to_owned())
            )
        );
        // Told once.
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::Completed),
            step("Skip the tests: they need a network", StepState::Completed),
        ]));
        assert_eq!(conversation.take_plan_changed(), None);
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        // A line Cox sends in the human's place leaves the baseline be.
        conversation.told("go on");
        conversation.apply(AgentEvent::Plan(vec![step("Push", StepState::Pending)]));
        assert!(conversation.take_plan_changed().is_some());
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));

        // The human's next line leaves the plan sent after it as the new
        // baseline.
        conversation.submit("now push");
        conversation.apply(AgentEvent::Plan(vec![step("Push", StepState::Pending)]));
        assert_eq!(conversation.baseline(), Some(&["Push".to_owned()][..]));
        assert_eq!(conversation.take_plan_changed(), None);
    }

    #[test]
    fn answering_the_agent_takes_the_plan_as_it_stands_as_the_baseline() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        conversation.apply(AgentEvent::Plan(vec![step("Edit", StepState::Pending)]));
        conversation.apply(AgentEvent::Plan(vec![
            step("Edit", StepState::Pending),
            step("Also rename it", StepState::Pending),
        ]));
        assert!(conversation.take_plan_changed().is_some());
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("Edit x.txt".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        });

        conversation.choose(0);
        assert_eq!(
            conversation.baseline(),
            Some(&["Edit".to_owned(), "Also rename it".to_owned()][..])
        );
        conversation.apply(AgentEvent::Plan(vec![
            step("Edit", StepState::Completed),
            step("Also rename it", StepState::InProgress),
        ]));
        assert_eq!(conversation.take_plan_changed(), None);
    }

    #[test]
    fn stamps_each_step_with_when_it_came_to_its_state() {
        let mut conversation = Conversation::new();
        conversation.submit("plan");
        let since = |conversation: &Conversation| -> Vec<Option<i64>> {
            conversation
                .last_plan()
                .unwrap()
                .iter()
                .map(|step| step.since)
                .collect()
        };
        let before = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let before = i64::try_from(before).unwrap();
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::InProgress),
            step("Fix", StepState::Pending),
        ]));
        let first = since(&conversation);
        assert!(first.iter().all(|at| at.is_some_and(|at| at >= before)));

        // A step that went further is stamped anew; one as it was keeps
        // its stamp.
        let later = Some(i64::MAX);
        let was = conversation.last_plan().unwrap().to_vec();
        let then: Vec<Option<i64>> = conversation
            .stamped(
                &was,
                vec![
                    step("Read", StepState::Completed),
                    step("Fix", StepState::Pending),
                ],
                later,
            )
            .0
            .iter()
            .map(|step| step.since)
            .collect();
        assert_eq!(then, [later, first[1]]);

        // The next turn's plan keeps the stamps of the steps it carries.
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        conversation.submit("again");
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::InProgress),
            step("Fix", StepState::Pending),
        ]));
        assert_eq!(since(&conversation), first);
    }

    #[test]
    fn keeps_when_a_step_started_once_it_is_done() {
        let mut conversation = Conversation::new();
        conversation.submit("plan");
        let started = |conversation: &Conversation| -> Vec<Option<i64>> {
            conversation
                .last_plan()
                .unwrap()
                .iter()
                .map(|step| step.started)
                .collect()
        };
        conversation.apply(AgentEvent::Plan(vec![
            step("Read", StepState::InProgress),
            step("Fix", StepState::Pending),
            step("Lint", StepState::Completed),
        ]));
        let first = started(&conversation);
        assert!(first[0].is_some(), "under way: started now");
        // Not started, and done without being seen under way: no start.
        assert_eq!(first[1..], [None, None]);

        // Done later: it keeps when it started, its `since` is when it
        // was done.
        let later = Some(i64::MAX);
        let was = conversation.last_plan().unwrap().to_vec();
        let (then, _) = conversation.stamped(
            &was,
            vec![
                step("Read", StepState::Completed),
                step("Fix", StepState::InProgress),
                step("Lint", StepState::Completed),
            ],
            later,
        );
        assert_eq!((then[0].started, then[0].since), (first[0], later));
        assert_eq!((then[1].started, then[1].since), (later, later));
        assert_eq!(then[2].started, None);

        // A step an older Cox kept under way, with no start: it started
        // when it came to be under way.
        let old = Step {
            since: Some(5),
            ..step("Old", StepState::InProgress)
        };
        assert_eq!(started_of(&old), Some(5));
        assert_eq!(started_of(&step("Old", StepState::Completed)), None);
    }

    #[test]
    fn tells_how_and_when_each_turn_ended() {
        let hows = |conversation: &mut Conversation| -> Vec<TurnOver> {
            conversation
                .take_turns_ended()
                .iter()
                .map(|end| end.how)
                .collect()
        };
        let before = cox_core::store::now();
        let mut conversation = Conversation::new();
        conversation.submit("one");
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        let ended = conversation.take_turns_ended();
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].how, TurnOver::Done);
        assert!(ended[0].at >= before);
        assert_eq!(hows(&mut conversation), [], "each told once");

        conversation.submit("two");
        conversation.cancel();
        conversation.apply(AgentEvent::TurnEnded(StopReason::Cancelled));
        conversation.submit("three");
        conversation.apply(AgentEvent::TurnFailed("lost".to_owned()));
        conversation.submit("four");
        conversation.apply(AgentEvent::TurnEnded(StopReason::MaxTokens));
        assert_eq!(
            hows(&mut conversation),
            [TurnOver::Stopped, TurnOver::Failed, TurnOver::TooLong]
        );

        // The agent closing ends a turn that runs, and no other.
        conversation.apply(AgentEvent::Closed(None));
        assert_eq!(hows(&mut conversation), []);
        let mut busy = Conversation::new();
        busy.submit("five");
        busy.apply(AgentEvent::Closed(Some("crashed".to_owned())));
        assert_eq!(hows(&mut busy), [TurnOver::Closed]);
        assert_eq!(
            busy.last_turn().and_then(|end| end.why.as_deref()),
            Some("crashed")
        );
    }

    #[test]
    fn a_turn_at_a_limit_ends_with_what_the_agent_said_of_it_in_a_line() {
        let mut conversation = Conversation::new();
        assert_eq!(conversation.last_turn(), None);
        conversation.submit("one");
        conversation.apply(AgentEvent::TurnLimited(
            "You've hit your limit · resets 3pm".to_owned(),
        ));
        assert_eq!(conversation.state(), State::Idle);
        let last = conversation.last_turn().unwrap();
        assert_eq!(last.how, TurnOver::Limited);
        assert_eq!(
            last.why.as_deref(),
            Some("You've hit your limit · resets 3pm")
        );
        assert!(conversation.entries().iter().any(|entry| matches!(
            entry,
            Entry::Note(note) if note == "The turn stopped at a limit: You've hit your limit · resets 3pm"
        )));

        // What a failure printed is kept to its first line, cut short.
        conversation.submit("two");
        let long = format!("\n  {}\nat node:internal", "x".repeat(300));
        conversation.apply(AgentEvent::TurnFailed(long));
        let why = conversation.last_turn().unwrap().why.clone().unwrap();
        assert_eq!(why.chars().count(), WHY_KEPT + 1, "{why}");
        assert!(why.starts_with("xxx") && why.ends_with('…'), "{why}");

        conversation.submit("three");
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(conversation.last_turn().unwrap().how, TurnOver::Done);
    }

    #[test]
    fn knows_a_step_by_one_id_as_the_agent_rewords_it() {
        let mut conversation = Conversation::new();
        conversation.submit("plan");
        let known = |conversation: &Conversation| -> Vec<(String, Option<u64>, Option<i64>)> {
            conversation
                .last_plan()
                .unwrap()
                .iter()
                .map(|step| (step.text.clone(), step.id, step.since))
                .collect()
        };
        conversation.apply(AgentEvent::Plan(vec![
            step("Read the code", StepState::Completed),
            step("Fix the greeting", StepState::Pending),
        ]));
        let first = known(&conversation);
        assert_eq!(
            first.iter().map(|step| step.1).collect::<Vec<_>>(),
            [Some(1), Some(2)]
        );

        // Reworded, done as it was: the same step, done when it was.
        conversation.apply(AgentEvent::Plan(vec![
            step("Read all the code", StepState::Completed),
            step("Fix the greeting", StepState::Pending),
        ]));
        let reworded = known(&conversation);
        assert_eq!((reworded[0].1, reworded[0].2), (first[0].1, first[0].2));
        assert_eq!(reworded[1], first[1]);

        // A step gone leaves its id behind, and the next turn's plan
        // goes on from the last given.
        conversation.apply(AgentEvent::Plan(vec![step(
            "Fix the greeting",
            StepState::InProgress,
        )]));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        conversation.submit("again");
        conversation.apply(AgentEvent::Plan(vec![
            step("Fix the greeting", StepState::InProgress),
            step("Lint", StepState::Pending),
        ]));
        assert_eq!(
            known(&conversation)
                .iter()
                .map(|step| step.1)
                .collect::<Vec<_>>(),
            [Some(2), Some(3)]
        );
        let reopened = Conversation::closed(conversation.entries().to_vec());
        assert_eq!(reopened.last_step_id(), 3);
    }

    #[test]
    fn shows_one_plan_a_turn_as_it_stands() {
        let mut conversation = Conversation::new();
        conversation.submit("plan");
        let first = vec![
            step("Read", StepState::InProgress),
            step("Fix", StepState::Pending),
        ];
        let then = vec![
            step("Read", StepState::Completed),
            step("Fix", StepState::InProgress),
        ];

        conversation.apply(AgentEvent::Plan(first.clone()));
        assert_eq!(
            conversation.last_plan().map(unstamped_steps),
            Some(first.clone())
        );
        conversation.apply(AgentEvent::ReplyText("reading".to_owned()));
        conversation.take_changed();
        conversation.apply(AgentEvent::Plan(then.clone()));
        assert_eq!(conversation.take_changed(), [1]);
        assert_eq!(
            conversation.entries()[1..]
                .iter()
                .map(unstamped)
                .collect::<Vec<_>>(),
            [
                Entry::Plan(then.clone()),
                Entry::Reply("reading".to_owned())
            ]
        );
        assert_eq!(
            conversation.last_plan().map(unstamped_steps),
            Some(then.clone())
        );

        // What the turn did stays in sight once it ends.
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        assert_eq!(
            conversation.last_plan().map(unstamped_steps),
            Some(then.clone())
        );
        // The next turn plans anew.
        conversation.submit("again");
        assert_eq!(conversation.last_plan(), None);
        conversation.apply(AgentEvent::Plan(first.clone()));
        assert_eq!(conversation.entries().len(), 6);
        assert_eq!(unstamped(&conversation.entries()[1]), Entry::Plan(then));
        // Its step done before, and not now, is told after it.
        assert!(matches!(
            &conversation.entries()[5],
            Entry::PlanRevised(revision) if revision.undone == ["Read"]
        ));
    }

    /// The receipts of how the plan changed in `conversation`, in order.
    fn revisions(conversation: &Conversation) -> Vec<&Revision> {
        conversation
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::PlanRevised(revision) => Some(revision),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn writes_a_receipt_of_each_change_of_the_plan_where_it_came() {
        let mut conversation = Conversation::new();
        conversation.submit("ship it");
        let done = |text: &str| step(text, StepState::Completed);
        let pending = |text: &str| step(text, StepState::Pending);
        conversation.apply(AgentEvent::Plan(vec![
            done("Read"),
            done("Fix"),
            done("Test"),
            done("Lint"),
            pending("Commit"),
        ]));
        // The first plan is told against none.
        assert_eq!(revisions(&conversation), Vec::<&Revision>::new());
        conversation.apply(AgentEvent::ReplyText("working".to_owned()));
        // A step only going further changes nothing.
        conversation.apply(AgentEvent::Plan(vec![
            done("Read"),
            done("Fix"),
            done("Test"),
            done("Lint"),
            step("Commit", StepState::InProgress),
        ]));
        assert_eq!(revisions(&conversation), Vec::<&Revision>::new());

        // In the turn, steps the agent adds are told after what came
        // before them, with how far the plan went before and after.
        conversation.apply(AgentEvent::Plan(vec![
            done("Read"),
            done("Fix"),
            done("Test"),
            done("Lint"),
            done("Commit"),
            pending("Write the docs"),
            pending("Push"),
            pending("Open a pull request"),
        ]));
        let revised = conversation
            .entries()
            .iter()
            .position(|entry| matches!(entry, Entry::PlanRevised(_)));
        assert_eq!(revised, Some(3), "after the reply");
        let [revision] = revisions(&conversation)[..] else {
            panic!("one receipt");
        };
        assert_eq!(
            (revision.before, revision.after),
            (StepsDone { done: 4, of: 5 }, StepsDone { done: 5, of: 8 })
        );
        assert_eq!(revision.headline(), "+3 steps · 80% → 62%");
        // The turn still shows one plan.
        assert_eq!(
            conversation
                .entries()
                .iter()
                .filter(|entry| matches!(entry, Entry::Plan(_)))
                .count(),
            1
        );

        // A step reworded is told as it read and reads.
        conversation.apply(AgentEvent::Plan(vec![
            done("Read"),
            done("Fix"),
            done("Test"),
            done("Lint"),
            done("Commit"),
            pending("Write the docs for --shout"),
            pending("Push"),
            pending("Open a pull request"),
        ]));
        assert_eq!(
            revisions(&conversation)[1].reworded,
            [Reworded {
                from: "Write the docs".to_owned(),
                to: "Write the docs for --shout".to_owned(),
            }]
        );

        // The next turn's plan is told against the last turn's.
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        conversation.told("go on");
        conversation.apply(AgentEvent::Plan(vec![
            pending("Push"),
            pending("Open a pull request"),
        ]));
        let last = revisions(&conversation)[2];
        assert_eq!(last.removed.len(), 6);
        assert_eq!(
            (last.before, last.after),
            (StepsDone { done: 5, of: 8 }, StepsDone { done: 0, of: 2 })
        );
    }

    #[test]
    fn a_turn_keeps_so_many_receipts_and_its_last_takes_in_the_changes_after() {
        let mut conversation = Conversation::new();
        conversation.submit("plan");
        let planned = |count: usize| -> Vec<Step> {
            (0..count)
                .map(|at| step(&format!("Step number {at}"), StepState::Pending))
                .collect()
        };
        conversation.apply(AgentEvent::Plan(planned(1)));
        for count in 2..=REVISIONS + 1 {
            conversation.apply(AgentEvent::Plan(planned(count)));
        }
        assert_eq!(revisions(&conversation).len(), REVISIONS);
        let last = revisions(&conversation)[REVISIONS - 1].clone();
        assert_eq!(last.before.of, REVISIONS);

        // Past them, the last takes in each change, from the plan before
        // it.
        conversation.take_changed();
        conversation.apply(AgentEvent::Plan(planned(REVISIONS + 3)));
        let [.., merged] = revisions(&conversation)[..] else {
            panic!("receipts");
        };
        assert_eq!(revisions(&conversation).len(), REVISIONS);
        assert_eq!(
            (merged.before.of, merged.after.of, merged.added.len()),
            (REVISIONS, REVISIONS + 3, 3)
        );
        assert_eq!(merged.changes, 2);
        assert!(
            merged.headline().ends_with("over 2 changes"),
            "{}",
            merged.headline()
        );
        assert!(
            conversation.take_changed().contains(
                &conversation
                    .entries()
                    .iter()
                    .rposition(|entry| matches!(entry, Entry::PlanRevised(_)))
                    .unwrap()
            ),
            "kept again"
        );

        // The next turn keeps its own.
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
        conversation.told("go on");
        conversation.apply(AgentEvent::Plan(planned(REVISIONS + 4)));
        assert_eq!(revisions(&conversation).len(), REVISIONS + 1);
    }

    #[test]
    fn shows_a_tool_call_as_running_until_it_ends() {
        let mut conversation = Conversation::new();
        conversation.submit("tool");
        let tool_call = |title: Option<&str>, result| AgentEvent::ToolCall {
            id: "call-1".to_owned(),
            title: title.map(str::to_owned),
            kind: None,
            content: None,
            result,
        };

        conversation.apply(tool_call(Some("ls"), None));
        assert_eq!(
            conversation.entries()[1],
            Entry::ToolCall {
                id: "call-1".to_owned(),
                title: "ls".to_owned(),
                command: false,
                about: None,
                content: Vec::new(),
                result: None,
            }
        );

        conversation.apply(AgentEvent::ReplyText("listing".to_owned()));
        conversation.apply(tool_call(None, Some(ToolCallResult::Completed)));
        assert_eq!(
            conversation.entries()[1..],
            [
                Entry::ToolCall {
                    id: "call-1".to_owned(),
                    title: "ls".to_owned(),
                    command: false,
                    about: None,
                    content: Vec::new(),
                    result: Some(ToolCallResult::Completed),
                },
                Entry::Reply("listing".to_owned()),
            ]
        );
    }

    fn compaction(trigger: Option<CompactionTrigger>) -> Compaction {
        Compaction {
            trigger,
            before: Some(206_713),
            after: Some(12_136),
            took: None,
            failed: None,
        }
    }

    #[test]
    fn a_compaction_while_idle_shows_as_one_note_and_leaves_the_chat_idle() {
        let mut conversation = Conversation::new();
        conversation.apply(AgentEvent::Compacted(compaction(Some(
            CompactionTrigger::Idle,
        ))));

        assert_eq!(
            conversation.entries(),
            [Entry::Compacted(
                "Context compacted while idle: 207k → 12k tokens.".to_owned()
            )]
        );
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn a_compaction_says_what_started_it_and_how_it_went() {
        let failed = Compaction {
            failed: Some("Not enough messages to compact.".to_owned()),
            ..compaction(Some(CompactionTrigger::Manual))
        };
        let untold = Compaction {
            before: None,
            after: None,
            ..compaction(None)
        };

        assert_eq!(
            compaction_note(&compaction(Some(CompactionTrigger::Automatic))),
            "Context compacted as it filled up: 207k → 12k tokens."
        );
        assert_eq!(
            compaction_note(&compaction(Some(CompactionTrigger::Manual))),
            "Context compacted: 207k → 12k tokens."
        );
        assert_eq!(
            compaction_note(&failed),
            "Compacting the context failed: Not enough messages to compact."
        );
        assert_eq!(compaction_note(&untold), "Context compacted.");
    }

    #[test]
    fn tokens_read_at_a_glance() {
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(12_136), "12k");
        assert_eq!(tokens(999_400), "999k");
        assert_eq!(tokens(999_600), "1M");
        assert_eq!(tokens(1_250_000), "1.3M");
    }

    #[test]
    fn news_of_a_tool_call_that_ended_does_not_start_it_again() {
        let mut conversation = Conversation::new();
        let news = |title: Option<&str>, result| AgentEvent::ToolCall {
            id: "compact".to_owned(),
            title: title.map(str::to_owned),
            kind: None,
            content: None,
            result,
        };

        conversation.apply(news(Some("Compact conversation"), None));
        conversation.apply(news(None, Some(ToolCallResult::Completed)));
        conversation.apply(news(None, None));

        assert!(matches!(
            conversation.entries(),
            [Entry::ToolCall { title, result: Some(ToolCallResult::Completed), .. }]
                if title == "Compact conversation"
        ));
    }

    #[test]
    fn a_tool_call_the_agent_said_runs_a_command_stays_one_until_it_ends() {
        let mut conversation = Conversation::new();
        conversation.submit("test");
        let news = |kind, text: &str, result| AgentEvent::ToolCall {
            id: "call-1".to_owned(),
            title: Some("cargo test".to_owned()),
            kind,
            content: Some(vec![Content::Text(text.to_owned())]),
            result,
        };

        conversation.apply(news(
            Some(cox_acp::ToolKind::Execute),
            "Run the tests\n",
            None,
        ));
        conversation.apply(news(None, "ok", Some(ToolCallResult::Completed)));

        let Entry::ToolCall {
            command,
            about,
            content,
            result,
            ..
        } = &conversation.entries()[1]
        else {
            panic!("a tool call");
        };
        assert!(command);
        assert_eq!(
            about.as_deref(),
            Some("Run the tests"),
            "kept once it printed"
        );
        assert_eq!(content, &[Content::Text("ok".to_owned())]);
        assert_eq!(*result, Some(ToolCallResult::Completed));
    }

    /// News of tool call `call-1`, showing `content` when it is given.
    fn tool_call(content: Option<Vec<Content>>, result: Option<ToolCallResult>) -> AgentEvent {
        AgentEvent::ToolCall {
            id: "call-1".to_owned(),
            title: Some("cargo xtask ci".to_owned()),
            kind: None,
            content,
            result,
        }
    }

    /// What tool call `call-1` and the permission requests for it show.
    fn shown(conversation: &Conversation) -> Vec<(&'static str, Vec<Content>)> {
        conversation
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::ToolCall { content, .. } => Some(("call", content.clone())),
                Entry::Permission { content, .. } => Some(("permission", content.clone())),
                _ => None,
            })
            .collect()
    }

    fn text(text: &str) -> Content {
        Content::Text(text.to_owned())
    }

    fn permission(content: Option<Vec<Content>>) -> AgentEvent {
        AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("cargo xtask ci".to_owned()),
            content,
            options: vec!["Allow once".to_owned()],
        }
    }

    #[test]
    fn replaces_what_a_tool_call_shows_when_it_changes() {
        let mut conversation = Conversation::new();
        conversation.submit("tool");

        conversation.apply(tool_call(Some(vec![text("Run the checks")]), None));
        conversation.apply(tool_call(None, None));
        assert_eq!(
            shown(&conversation),
            [("call", vec![text("Run the checks")])]
        );

        conversation.apply(tool_call(
            Some(vec![text("error: 1 test failed")]),
            Some(ToolCallResult::Failed),
        ));
        assert_eq!(
            shown(&conversation),
            [("call", vec![text("error: 1 test failed")])]
        );
    }

    #[test]
    fn shows_what_a_permission_request_asks_for_only_there() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        let change = || {
            vec![Content::Diff {
                path: "/work/x.txt".to_owned(),
                lines: cox_core::diff::lines(Some("one\n"), "1\n"),
            }]
        };

        conversation.apply(tool_call(Some(change()), None));
        conversation.apply(permission(Some(change())));
        assert_eq!(
            shown(&conversation),
            [("call", Vec::new()), ("permission", change())]
        );

        conversation.choose(0);
        // Told again, the change still shows only where it was asked for.
        conversation.apply(tool_call(Some(change()), None));
        assert_eq!(
            shown(&conversation),
            [("call", Vec::new()), ("permission", change())]
        );
        conversation.apply(tool_call(
            Some(vec![text("done")]),
            Some(ToolCallResult::Completed),
        ));
        assert_eq!(
            shown(&conversation),
            [("call", vec![text("done")]), ("permission", change())]
        );
    }

    #[test]
    fn a_permission_request_that_tells_nothing_shows_what_its_call_shows() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");

        conversation.apply(tool_call(Some(vec![text("Run the checks")]), None));
        conversation.apply(permission(None));

        assert_eq!(
            shown(&conversation),
            [
                ("call", Vec::new()),
                ("permission", vec![text("Run the checks")])
            ]
        );
    }

    #[test]
    fn shows_what_the_triggers_gathered_for_the_human_to_answer_with() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("Edit x.txt".to_owned()),
            content: Some(vec![Content::Diff {
                path: "x.txt".to_owned(),
                lines: vec![
                    Line::Removed("old".to_owned()),
                    Line::Added("new".to_owned()),
                ],
            }]),
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        });
        assert_eq!(
            conversation.asked_about().as_deref(),
            Some(
                "The chat's agent asks the human's permission for a tool call: Edit x.txt\n\n\
                 Its change to x.txt:\n-old\n+new\n\n\nThe human chooses one of: Allow, Reject."
            )
        );
        assert!(!conversation.gathering());

        conversation.gather(vec!["summary".to_owned(), "tests".to_owned()]);
        assert!(conversation.gathering());
        conversation.gathered(
            0,
            Gathered::Said("## Only x.txt changes\n\nNothing else is touched.".to_owned()),
        );
        assert!(conversation.gathering());
        conversation.gathered(
            1,
            Gathered::Printed(Ran {
                output: "2 failed".to_owned(),
                ended: Ended::Exited(1),
            }),
        );
        // Each came, so the human is asked, the headlines first.
        assert!(!conversation.gathering());
        assert_eq!(conversation.headlines(), ["Only x.txt changes", "2 failed"]);
        let Some(Entry::Permission { gathered, .. }) = conversation.entries().last() else {
            panic!("{:?}", conversation.entries());
        };
        assert_eq!(gathered[0].state, CheckState::Passed);
        assert_eq!(gathered[1].state, CheckState::Failed);
        assert_eq!(
            gathered[1].said.as_deref(),
            Some("2 failed\n\n(exit code 1)")
        );
        assert_eq!(conversation.state(), State::Asking);
        assert!(conversation.choose(0).is_some());
    }

    #[test]
    fn answers_a_permission_request_noted_past() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("Run make".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        });
        conversation.set_goal(Some(goal::Goal::Command("make".to_owned())));
        conversation.note("A trigger ran.".to_owned());

        assert_eq!(conversation.asking_for(), Some("Run make"));
        assert_eq!(
            conversation.asked(),
            Some(&["Allow".to_owned(), "Reject".to_owned()][..])
        );
        assert_eq!(conversation.options_asked(), 2);
        assert_eq!(
            conversation.choose(1),
            Some(Command::Answer(PermissionAnswer::Select(1)))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert!(conversation.entries().iter().any(|entry| matches!(
            entry,
            Entry::Permission {
                chosen: Some(1),
                ..
            }
        )));
    }

    #[test]
    fn logs_in_noted_past() {
        let mut conversation = Conversation::new();
        conversation.submit("hello");
        conversation.apply(asks_to_log_in());
        conversation.note("A trigger ran.".to_owned());

        assert!(conversation.logging_in());
        assert_eq!(conversation.options_asked(), 2);
        let chosen = conversation.choose_login(1).expect("there is a second way");
        assert_eq!(chosen.id, "terminal");
        assert_eq!(conversation.state(), State::Busy);
    }

    #[test]
    fn asks_without_what_has_not_come_once_gathering_stops() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("touch x.txt".to_owned()),
            content: None,
            options: vec!["Allow".to_owned()],
        });
        conversation.gather(vec!["slow".to_owned()]);
        conversation.stop_gathering("It took too long.");

        assert!(!conversation.gathering());
        assert_eq!(conversation.headlines(), Vec::<&str>::new());
        let Some(Entry::Permission { gathered, .. }) = conversation.entries().last() else {
            panic!("{:?}", conversation.entries());
        };
        assert_eq!(gathered[0].state, CheckState::Broken);
        assert_eq!(gathered[0].said.as_deref(), Some("It took too long."));
        // What comes after is let be.
        conversation.gathered(0, Gathered::Said("Late".to_owned()));
        assert_eq!(conversation.headlines(), Vec::<&str>::new());
    }

    #[test]
    fn answers_a_permission_request_with_the_option_chosen() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        assert_eq!(conversation.asked(), None);
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("touch x.txt".to_owned()),
            content: None,
            options: vec!["Allow once".to_owned(), "Reject once".to_owned()],
        });

        assert_eq!(
            conversation.asked(),
            Some(&["Allow once".to_owned(), "Reject once".to_owned()][..])
        );
        assert_eq!(conversation.submit("2"), None);
        assert_eq!(conversation.choose(2), None);
        assert_eq!(
            conversation.choose(1),
            Some(Command::Answer(PermissionAnswer::Select(1)))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.asked(), None);
    }

    #[test]
    fn a_permission_request_cox_answered_waits_on_nobody() {
        let mut conversation = Conversation::new();
        conversation.submit("edit");
        conversation.apply(tool_call(Some(vec![text("the change")]), None));
        conversation.apply(AgentEvent::PermissionDecided {
            id: "call-1".to_owned(),
            title: Some("Edit x.txt".to_owned()),
            content: None,
            options: vec!["Allow once".to_owned(), "Reject once".to_owned()],
            chosen: 1,
        });

        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.asked(), None);
        assert_eq!(conversation.asking_for(), None);
        assert_eq!(conversation.choose(0), None);
        // The request shows what the call showed.
        assert_eq!(
            shown(&conversation),
            [("call", vec![]), ("permission", vec![text("the change")])]
        );
        assert!(matches!(
            conversation.entries().last(),
            Some(Entry::Permission {
                chosen: Some(1),
                by_setup: true,
                ..
            })
        ));
    }

    #[test]
    fn stops_a_turn_and_takes_the_next_line_once_it_has_ended() {
        let mut conversation = Conversation::new();
        assert_eq!(conversation.cancel(), None);
        conversation.submit("wait");
        conversation.apply(AgentEvent::ReplyText("waiting".to_owned()));

        assert_eq!(conversation.cancel(), Some(Command::Cancel));
        assert_eq!(conversation.state(), State::Stopping);
        assert_eq!(conversation.cancel(), None);
        assert_eq!(conversation.submit("again"), None);

        conversation.apply(AgentEvent::TurnEnded(StopReason::Cancelled));
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.submit("again"),
            Some(Command::Prompt("again".to_owned().into()))
        );
        assert_eq!(
            conversation.entries(),
            [
                Entry::Human("wait".to_owned()),
                Entry::Reply("waiting".to_owned()),
                Entry::Note("Stopped.".to_owned()),
                Entry::Human("again".to_owned()),
            ]
        );
    }

    #[test]
    fn stops_a_turn_that_waits_for_permission() {
        let mut conversation = Conversation::new();
        conversation.submit("permission");
        let request = || AgentEvent::PermissionRequest {
            id: "call-1".to_owned(),
            title: Some("touch x.txt".to_owned()),
            content: None,
            options: vec!["Allow once".to_owned(), "Reject once".to_owned()],
        };
        conversation.apply(request());

        assert_eq!(conversation.cancel(), Some(Command::Cancel));
        assert_eq!(conversation.choose(0), None);

        // A request the agent made before it heard it is to stop.
        conversation.apply(request());
        assert_eq!(conversation.state(), State::Stopping);
        assert_eq!(conversation.asked(), None);
        assert_eq!(conversation.choose(0), None);
    }

    /// What the agent asks as Claude's `AskUserQuestion` does: one
    /// question of which the human picks one, or several, the second
    /// taking more than one option, each with room for other words.
    fn asks(several: bool) -> AgentEvent {
        let options = |labels: &[&str]| {
            labels
                .iter()
                .map(|label| QuestionOption {
                    label: (*label).to_owned(),
                    description: None,
                })
                .collect()
        };
        let language = Question {
            header: Some("Language".to_owned()),
            text: several.then(|| "Which language?".to_owned()),
            options: options(&["Rust", "Go"]),
            multiple: false,
            other: true,
        };
        let fruit = Question {
            header: Some("Fruit".to_owned()),
            text: Some("Which fruits?".to_owned()),
            options: options(&["Apple", "Pear", "Plum"]),
            multiple: true,
            other: true,
        };
        AgentEvent::Question {
            message: if several {
                "Please answer the following questions.".to_owned()
            } else {
                "Which language?".to_owned()
            },
            questions: if several {
                vec![language, fruit]
            } else {
                vec![language]
            },
        }
    }

    fn millis_now() -> i64 {
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        i64::try_from(since.as_millis()).unwrap()
    }

    #[test]
    fn a_question_waits_for_the_human_and_their_pick_goes_to_the_agent() {
        let mut conversation = Conversation::new();
        conversation.submit("ask me");
        conversation.apply(asks(false));
        let asked = millis_now();
        assert_eq!(conversation.state(), State::Asking);
        assert_eq!(conversation.asked_at(), Some(1));
        assert_eq!(conversation.asking_for(), Some("Language"));
        // Its options are chosen by their numbers, as a permission's are.
        assert_eq!(conversation.options_asked(), 2);
        assert_eq!(conversation.choose(2), None);
        let picked = QuestionAnswer::Given(vec![Picked {
            chosen: vec![1],
            other: None,
        }]);
        assert_eq!(
            conversation.choose(1),
            Some(Command::AnswerQuestion(picked.clone()))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.asked_at(), None);
        // When it was answered is kept with it, for what was decided.
        let Entry::Question {
            answer: Some(answer),
            answered_at: Some(at),
            ..
        } = &conversation.entries()[1]
        else {
            panic!("an answered question");
        };
        assert_eq!(*answer, picked);
        assert!((asked..=millis_now()).contains(at));
        // Answered, it is answered for good.
        assert_eq!(conversation.answer_question(QuestionAnswer::Declined), None);
    }

    #[test]
    fn questions_take_only_an_answer_they_may_be_answered_with() {
        let mut conversation = Conversation::new();
        conversation.submit("ask me twice");
        conversation.apply(asks(true));
        // Two questions are answered on the card, not by a number.
        assert_eq!(conversation.options_asked(), 0);
        assert_eq!(conversation.choose(0), None);
        let given = |first: Vec<usize>, second: Vec<usize>| {
            QuestionAnswer::Given(vec![
                Picked {
                    chosen: first,
                    other: None,
                },
                Picked {
                    chosen: second,
                    other: Some("Kiwi".to_owned()),
                },
            ])
        };
        // Two options of a question that takes one, an option it has not,
        // and an answer to one question of two, are no answers.
        assert_eq!(
            conversation.answer_question(given(vec![0, 1], vec![])),
            None
        );
        assert_eq!(conversation.answer_question(given(vec![], vec![3])), None);
        assert_eq!(
            conversation.answer_question(QuestionAnswer::Given(vec![Picked::default()])),
            None
        );
        assert_eq!(conversation.state(), State::Asking);

        let answer = given(vec![], vec![0, 2]);
        assert_eq!(
            conversation.answer_question(answer.clone()),
            Some(Command::AnswerQuestion(answer.clone()))
        );
        assert_eq!(
            answer.said(match &conversation.entries()[1] {
                Entry::Question { questions, .. } => questions,
                _ => panic!("the question is not shown"),
            }),
            "skipped; Apple, Plum, Kiwi"
        );
    }

    #[test]
    fn stops_a_turn_that_waits_on_a_question() {
        let mut conversation = Conversation::new();
        conversation.submit("ask me");
        conversation.apply(asks(false));
        assert_eq!(conversation.cancel(), Some(Command::Cancel));
        assert_eq!(conversation.state(), State::Stopping);
        assert_eq!(conversation.choose(0), None);
        assert_eq!(conversation.answer_question(QuestionAnswer::Declined), None);
        conversation.apply(AgentEvent::TurnEnded(StopReason::Cancelled));
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn tells_which_entries_changed_to_keep_them() {
        let mut conversation = Conversation::noting("Instructions: ~/cox/COX.md".to_owned());
        assert_eq!(conversation.take_changed(), [0]);
        assert_eq!(conversation.take_changed(), Vec::<usize>::new());

        conversation.submit("hello");
        conversation.apply(AgentEvent::ReplyText("echo".to_owned()));
        assert_eq!(conversation.take_changed(), [1, 2]);
        conversation.apply(AgentEvent::ReplyText(": hello".to_owned()));
        assert_eq!(conversation.take_changed(), [2]);

        conversation.apply(tool_call(Some(vec![text("Run the checks")]), None));
        conversation.apply(AgentEvent::ReplyText("Running".to_owned()));
        assert_eq!(conversation.take_changed(), [3, 4]);
        // The request shows what the call showed, which the call then does
        // not.
        conversation.apply(permission(None));
        assert_eq!(conversation.take_changed(), [3, 5]);
        conversation.choose(0);
        assert_eq!(conversation.take_changed(), [5]);
        conversation.apply(tool_call(None, Some(ToolCallResult::Completed)));
        conversation.apply(AgentEvent::TurnFailed("lost".to_owned()));
        assert_eq!(conversation.take_changed(), [3, 6]);
    }

    #[test]
    fn a_proposal_waits_for_the_human_to_answer_it() {
        let mut conversation = Conversation::new();
        conversation.submit("greet the user");
        let make = Proposed::Goal("$ make".to_owned());
        let name = Proposed::Name("greeter".to_owned());
        conversation.propose(make.clone(), Some("make builds it".to_owned()));
        conversation.propose(name.clone(), Some(" ".to_owned()));
        assert_eq!(
            conversation.entries()[1..],
            [
                Entry::Proposal(Proposal {
                    proposed: make.clone(),
                    why: Some("make builds it".to_owned()),
                    answer: None,
                }),
                Entry::Proposal(Proposal {
                    proposed: name.clone(),
                    why: None,
                    answer: None,
                }),
            ]
        );
        // Proposing sets nothing, nor holds up the turn.
        assert_eq!(conversation.goal(), None);
        assert_eq!(conversation.state(), State::Busy);
        conversation.take_changed();

        assert_eq!(conversation.proposed(1), Some(&make));
        assert_eq!(conversation.proposed(2), Some(&name));
        conversation.answer_proposal(1, Answer::Set);
        assert_eq!(conversation.take_changed(), [1]);
        // Answered, it is answered for good.
        assert_eq!(conversation.proposed(1), None);
        conversation.answer_proposal(1, Answer::Dismissed);
        conversation.answer_proposal(0, Answer::Set);
        assert_eq!(conversation.take_changed(), Vec::<usize>::new());
        assert!(matches!(
            conversation.entries()[1],
            Entry::Proposal(Proposal {
                answer: Some(Answer::Set),
                ..
            })
        ));
        assert_eq!(conversation.proposed(2), Some(&name));
    }

    #[test]
    fn a_closed_chats_conversation_is_for_reading() {
        let mut conversation = Conversation::closed(vec![
            Entry::Human("hello".to_owned()),
            Entry::Reply("echo: hello".to_owned()),
        ]);

        assert_eq!(conversation.state(), State::Closed);
        assert_eq!(conversation.submit("again"), None);
        assert_eq!(conversation.cancel(), None);
        assert_eq!(conversation.entries().len(), 2);
        assert_eq!(conversation.take_changed(), Vec::<usize>::new());
    }
}
