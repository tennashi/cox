//! Judging a run against the table: each request of the asking party as
//! the one cell it is, the situation it was sent in by its event, or by
//! the fault that broke it, against the rule's `next`; each stay in an
//! unknown situation against the ways out of it, which are alternatives;
//! and what is given of invariants. Pure: no file, no clock.
//!
//! The unit judged is a request, from the step the party sends to the
//! step it learns how it went, not a step: a rule says what holds after
//! a round trip. What is no cell of the contract is a finding, which
//! makes the whole inconclusive and reaches no record: nothing is
//! conformant unless a decided cell was seen to lead where it says. A
//! run says itself when its requests are not to be judged ([`Judges`]),
//! and a binding with no state and no view has no request to judge: of
//! such a run, only what is given of invariants is judged.

use std::collections::BTreeMap;

use super::recovery::Via;
use super::table::{Decision, EventIx, Item, Kind, Situation, StateIx, Table, ViewIx};
use crate::contracts::trace::{
    Believed, Binding, Carried, CheckSaid as Said, Clock, Exercise, Finding, FindingIs, GivenFrom,
    GivenJudged, Judged, Judges, Lost, Observed, Ruled, Telling, Timed, Viewed, WayJudged,
};

/// What a model checker found of one of the contract's invariants, as
/// the caller of a check gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    pub invariant: String,
    pub holds: bool,
}

/// What a run showed of the contract, in the contract's words: what
/// `check.json` says, and the one verdict of each target its records are
/// written from.
#[derive(Debug)]
pub(crate) struct Walk {
    pub verdict: Said,
    pub exercises: Vec<Exercise>,
    pub ways: Vec<WayJudged>,
    pub given: Vec<GivenJudged>,
    pub findings: Vec<Finding>,
    /// In the contract's order: rules, invariants, ways out.
    pub targets: Vec<Target>,
}

/// A rule, an invariant or a way out the run said something of: all it
/// said of it, folded strictly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub id: String,
    pub is: Judged,
    pub reason: String,
}

/// Why a run cannot be judged by the contract at all.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Unfit {
    /// The binding's words are not the contract's: each with where it is
    /// in the binding.
    pub binding: Vec<String>,
    /// What was given does not fit the contract.
    pub asked: Vec<String>,
}

/// The binding's words resolved against the table.
struct Resolved<'b> {
    /// The events a request may be, each with the labels that show it.
    asks: Vec<(EventIx, &'b Telling)>,
    /// The faults a step tells.
    told: Vec<(EventIx, &'b Telling)>,
    lost_request: Option<EventIx>,
    lost_answer: Option<EventIx>,
    state_none: Option<StateIx>,
    states: BTreeMap<&'b str, StateIx>,
    view_none: Option<ViewIx>,
    view_unknown: Option<ViewIx>,
    views: BTreeMap<&'b str, ViewIx>,
    /// Each invariant something is said of, with where it is from.
    invariants: Vec<(usize, GivenFrom)>,
}

fn ids<'n>(named: impl Iterator<Item = &'n String>) -> String {
    named.map(String::as_str).collect::<Vec<_>>().join(", ")
}

impl<'b> Resolved<'b> {
    fn of(table: &Table, binding: &'b Binding, given: &[Given]) -> Result<Self, Unfit> {
        let mut unfit = Unfit::default();
        let mut resolved = Self::words(table, binding, &mut unfit.binding);
        let place = &binding.place;
        let tabled = !(table.states.is_empty()
            && table.views.is_empty()
            && table.events.is_empty()
            && table.rules.is_empty());
        match &binding.viewed {
            None if tabled => unfit.binding.push(format!(
                "{place}: it says no `state` and no `view`, and the contract has a table of \
                 states, views, events and rules, which judges each request of a party: say \
                 `state.fact` and `view.of`"
            )),
            None if !binding.events.is_empty() => unfit.binding.push(format!(
                "{place}.events: it says no `state` and no `view`, so no request is judged, and \
                 the contract has no event: leave `events` out, and name the invariants the \
                 trace's own verdict is of in `verdict_for`"
            )),
            _ => resolved.events(table, binding, &mut unfit.binding),
        }
        resolved.invariants(table, binding, given, &mut unfit);
        if unfit == Unfit::default() {
            Ok(resolved)
        } else {
            Err(unfit)
        }
    }

    /// The binding's words for states and views, each to the one of the
    /// contract it names.
    fn words(table: &Table, binding: &'b Binding, problems: &mut Vec<String>) -> Self {
        let place = &binding.place;
        let (said_state, said_view) = (binding.viewed.as_ref())
            .map(|viewed| (&viewed.state, &viewed.view))
            .unzip();
        let mut state = |place: String, id: &str| {
            let found = table.states.iter().position(|state| state.id == id);
            if found.is_none() {
                problems.push(format!(
                    "{place}: `{id}` is no state of the contract; it has: {}",
                    ids(table.states.iter().map(|state| &state.id))
                ));
            }
            found.map(StateIx)
        };
        let state_none = said_state
            .and_then(|said| said.none.as_deref())
            .and_then(|id| state(format!("{place}.state.none"), id));
        let states = said_state
            .into_iter()
            .flat_map(|said| &said.values)
            .filter_map(|(word, id)| {
                let at = format!("{place}.state.values.{word}");
                Some((word.as_str(), state(at, id)?))
            })
            .collect();
        let mut view = |place: String, id: &str| {
            let found = table.views.iter().position(|view| view.id == id);
            if found.is_none() {
                problems.push(format!(
                    "{place}: `{id}` is no view of the contract; it has: {}",
                    ids(table.views.iter().map(|view| &view.id))
                ));
            }
            found.map(ViewIx)
        };
        let view_none = said_view
            .and_then(|said| said.none.as_deref())
            .and_then(|id| view(format!("{place}.view.none"), id));
        let view_unknown = said_view
            .and_then(|said| said.unknown.as_deref())
            .and_then(|id| view(format!("{place}.view.unknown"), id));
        let views = said_view
            .into_iter()
            .flat_map(|said| &said.values)
            .filter_map(|(word, id)| {
                let at = format!("{place}.view.values.{word}");
                Some((word.as_str(), view(at, id)?))
            })
            .collect();
        if let Some(ViewIx(unknown)) = view_unknown
            && !table.views[unknown].unknown
        {
            problems.push(format!(
                "{place}.view.unknown: `{}` is not marked `unknown` in the contract",
                table.views[unknown].id
            ));
        }
        Self {
            asks: Vec::new(),
            told: Vec::new(),
            lost_request: None,
            lost_answer: None,
            state_none,
            states,
            view_none,
            view_unknown,
            views,
            invariants: Vec::new(),
        }
    }

    /// How the trace shows each event the binding names: by a step, for
    /// any kind, or by what a request lost, for a fault.
    fn events(&mut self, table: &Table, binding: &'b Binding, problems: &mut Vec<String>) {
        for (id, telling) in &binding.events {
            let place = format!("{}.events.{id}", binding.place);
            let Some(event) = table.events.iter().position(|event| event.id == *id) else {
                problems.push(format!(
                    "{place}: the contract has no event `{id}`; it has: {}",
                    ids(table.events.iter().map(|event| &event.id))
                ));
                continue;
            };
            let kind = table.events[event].kind;
            let event = EventIx(event);
            match telling {
                Telling::Does(_) if kind == Kind::Fault => self.told.push((event, telling)),
                Telling::Does(_) => self.asks.push((event, telling)),
                Telling::Loses(_) if kind != Kind::Fault => problems.push(format!(
                    "{place}: `loses` is for an event of kind `fault`; `{id}` is of kind `{}`: \
                     say the step that takes it, with `does`",
                    kind_word(kind)
                )),
                Telling::Loses(lost) => {
                    let (slot, word) = match lost {
                        Lost::Request => (&mut self.lost_request, "request"),
                        Lost::Answer => (&mut self.lost_answer, "answer"),
                    };
                    if let Some(EventIx(other)) = slot.replace(event) {
                        problems.push(format!(
                            "{place}: `{}` loses the {word} too: one event for a lost {word}",
                            table.events[other].id
                        ));
                    }
                }
            }
        }
    }

    /// The invariants something is said of: those the trace's own
    /// verdict is for, and those `given`, each from one source.
    fn invariants(&mut self, table: &Table, binding: &Binding, given: &[Given], unfit: &mut Unfit) {
        let invariant = |id: &str| table.invariants.iter().position(|known| known.id == id);
        let known = || ids(table.invariants.iter().map(|invariant| &invariant.id));
        let place = &binding.place;
        for (index, id) in binding.verdict_for.iter().enumerate() {
            match invariant(id) {
                Some(at) if self.invariants.iter().any(|(known, _)| *known == at) => {
                    unfit.binding.push(format!(
                        "{place}.verdict_for[{index}]: `{id}` is named twice"
                    ));
                }
                Some(at) => self.invariants.push((at, GivenFrom::Verdict)),
                None => unfit.binding.push(format!(
                    "{place}.verdict_for[{index}]: `{id}` is no invariant of the contract; it \
                     has: {}",
                    known()
                )),
            }
        }
        for given in given {
            let id = &given.invariant;
            let from = if given.holds {
                GivenFrom::Holds
            } else {
                GivenFrom::Violates
            };
            let Some(at) = invariant(id) else {
                unfit.asked.push(format!(
                    "`{id}` is no invariant of the contract; it has: {}",
                    known()
                ));
                continue;
            };
            match self.invariants.iter().find(|(known, _)| *known == at) {
                None => self.invariants.push((at, from)),
                Some((_, GivenFrom::Verdict)) => unfit.asked.push(format!(
                    "`{id}` is given, and the trace's own verdict is of it too \
                     (`{place}.verdict_for`): an invariant has one source in a check"
                )),
                Some((_, other)) if *other == from => {
                    unfit.asked.push(format!("`{id}` is given twice"));
                }
                Some(_) => unfit
                    .asked
                    .push(format!("`{id}` is given as held and as violated")),
            }
        }
        self.invariants.sort_by_key(|(at, _)| *at);
    }

    /// What is said of each invariant: as given, or as the trace's own
    /// verdict has it.
    fn given(&self, table: &Table, seen: &Observed) -> Vec<GivenJudged> {
        let status = seen
            .status
            .as_ref()
            .map_or_else(String::new, |status| format!(" (#meta.status: {status})"));
        self.invariants
            .iter()
            .filter_map(|(invariant, from)| {
                let id = &table.invariants[*invariant].id;
                // Of several bindings, the verdict's reason may be any
                // binding's, so it names the invariant; one binding's says
                // it as it always did.
                let (is, at, says) = match from {
                    GivenFrom::Holds if seen.several => (
                        Judged::Conformant,
                        None,
                        format!("{id} holds, as given{status}."),
                    ),
                    GivenFrom::Holds => (
                        Judged::Conformant,
                        None,
                        format!("Holds, as given{status}."),
                    ),
                    GivenFrom::Violates if seen.several => (
                        Judged::NonConformant,
                        None,
                        format!("{id} is violated, as given{status}."),
                    ),
                    GivenFrom::Violates => (
                        Judged::NonConformant,
                        None,
                        format!("Violated, as given{status}."),
                    ),
                    GivenFrom::Verdict if matches!(seen.judges, Judges::Each(_)) => {
                        let Judges::Each(each) = &seen.judges else {
                            return None;
                        };
                        let own = each.iter().find(|own| own.invariant == *id)?;
                        (own.is, own.at, own.reason.clone())
                    }
                    GivenFrom::Verdict => {
                        let verdict = seen.verdict.as_ref()?;
                        let says = format!("The trace's own verdict: {}", verdict.reason);
                        (verdict.is, verdict.at, says)
                    }
                };
                let of = match from {
                    GivenFrom::Holds | GivenFrom::Violates => {
                        Some(table.invariants[*invariant].says.clone())
                    }
                    GivenFrom::Verdict => None,
                };
                Some(GivenJudged {
                    invariant: id.clone(),
                    is,
                    from: *from,
                    at,
                    says,
                    of,
                })
            })
            .collect()
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Operation => "operation",
        Kind::Retry => "retry",
        Kind::Cancel => "cancel",
        Kind::Fault => "fault",
    }
}

/// What a run said of a target, or of itself: a verdict, the step it is
/// at, and why.
type Saying<'s> = (Judged, Option<usize>, &'s str);

/// Where a run stands at a step, in the table's words: a situation, or
/// what of it the binding has no word for.
type Placed = Result<Situation, String>;

/// Judges `seen` by `table`.
///
/// # Errors
///
/// When the binding's words, or what is `given`, are not the contract's.
pub(super) fn judge(table: &Table, seen: &Observed, given: &[Given]) -> Result<Walk, Unfit> {
    let bound = Resolved::of(table, &seen.binding, given)?;
    let given = bound.given(table, seen);
    let walked = match (&seen.judges, &seen.binding.viewed) {
        (Judges::Requests, Some(of)) => {
            let mut walking = Walking::start(table, &bound, seen, of);
            for n in 1..seen.steps.len() {
                walking.step(n);
            }
            walking.end();
            walking.asked_nothing(&given);
            walking.walked()
        }
        (Judges::Requests, None) if given.is_empty() => Walked {
            findings: vec![Finding {
                at: None,
                is: FindingIs::Nothing,
                cell: None,
                says: format!(
                    "{} says no `state` and no `view`, and nothing is given of an invariant: \
                     nothing of the contract is judged in the trace",
                    seen.binding.place
                ),
            }],
            ..Walked::default()
        },
        (Judges::Requests, None) | (Judges::Each(_), _) => Walked::default(),
    };
    Ok(walked.folded(table, given))
}

/// What walking a run's requests found.
#[derive(Default)]
struct Walked {
    exercises: Vec<Exercise>,
    ways: Vec<WayJudged>,
    findings: Vec<Finding>,
}

/// The asking party's request, as the walk has it.
enum Asking {
    Idle,
    Open(Request),
}

/// A request the party sent and has not learned the outcome of.
struct Request {
    /// The step it was sent at.
    sent: usize,
    /// The situation it was sent in, or why that is not known.
    before: Result<Situation, (FindingIs, String)>,
    /// The event its step shows.
    event: Result<EventIx, FindingIs>,
    /// Its own event's cell is impossible, which was judged as it was
    /// taken.
    judged: bool,
    /// What the party sent, and what was sent to it since by an actor
    /// that received a message of the request: its answers. What another
    /// actor sends the party, as a proxy that answers 504 in the place
    /// of an answer it lost, is no answer of the request.
    requests: Vec<usize>,
    answers: Vec<usize>,
    /// The faults a step told since, each with its step.
    told: Vec<(EventIx, usize)>,
    /// The party sent again before it learned.
    overlapped: bool,
    /// Another actor that waited on the fact meanwhile, and where.
    other: Option<(String, usize)>,
}

/// A span in which the settled situation is unknown.
struct Stay {
    entered: usize,
    at: Situation,
    /// The ways out from where it was entered, by their place in the
    /// table.
    ways: Vec<usize>,
    /// Every deadline was seen to pass: it is judged, whatever follows.
    past: bool,
}

struct Walking<'w> {
    table: &'w Table,
    bound: &'w Resolved<'w>,
    seen: &'w Observed,
    /// Whose view of which fact the run is walked by.
    of: &'w Viewed,
    /// Where the run stands at each step: the state, and the party's
    /// last view that was not pending.
    placed: Vec<Placed>,
    asking: Asking,
    stay: Option<Stay>,
    /// How many requests the party sent.
    sent: usize,
    exercises: Vec<Exercise>,
    ways: Vec<WayJudged>,
    findings: Vec<Finding>,
}

impl<'w> Walking<'w> {
    fn start(
        table: &'w Table,
        bound: &'w Resolved<'w>,
        seen: &'w Observed,
        of: &'w Viewed,
    ) -> Self {
        let mut view: Result<ViewIx, String> =
            Err("the party's belief is pending from the start".to_owned());
        let placed = seen
            .steps
            .iter()
            .map(|step| {
                let words = of;
                let state = match &step.truth {
                    None => bound.state_none.ok_or_else(|| {
                        format!(
                            "{} has no truth, and the binding says no `state.none`",
                            words.fact
                        )
                    }),
                    Some(text) => bound
                        .states
                        .get(text.as_str())
                        .copied()
                        .or_else(|| {
                            let state = table.states.iter().position(|state| state.id == *text);
                            state.map(StateIx)
                        })
                        .ok_or_else(|| format!("the truth `{text}` of {} is no state", words.fact)),
                };
                match &step.belief {
                    Believed::Pending => {}
                    Believed::Nothing => {
                        view = bound.view_none.ok_or_else(|| {
                            format!(
                                "{} believes nothing, and the binding says no `view.none`",
                                words.party
                            )
                        });
                    }
                    Believed::Unknown => {
                        view = bound.view_unknown.ok_or_else(|| {
                            format!(
                                "{} cannot tell, and the binding says no `view.unknown`",
                                words.party
                            )
                        });
                    }
                    Believed::Claims(text) => {
                        view = bound
                            .views
                            .get(text.as_str())
                            .copied()
                            .or_else(|| {
                                let view = table.views.iter().position(|view| view.id == *text);
                                view.map(ViewIx)
                            })
                            .ok_or_else(|| {
                                format!("the belief `{text}` of {} is no view", words.party)
                            });
                    }
                }
                Ok(Situation {
                    state: state?,
                    view: view.clone()?,
                })
            })
            .collect();
        let mut walking = Self {
            table,
            bound,
            seen,
            of,
            placed,
            asking: Asking::Idle,
            stay: None,
            sent: 0,
            exercises: Vec::new(),
            ways: Vec::new(),
            findings: Vec::new(),
        };
        walking.stays(0, None);
        walking
    }

    fn party(&self) -> &'w str {
        &self.of.party
    }

    fn label(&self, n: usize) -> &'w str {
        &self.seen.steps[n].label
    }

    fn message(&self, at: usize) -> &'w Carried {
        &self.seen.messages[at]
    }

    fn finding(&mut self, at: usize, is: FindingIs, says: String) {
        self.findings.push(Finding {
            at: Some(at),
            is,
            cell: None,
            says,
        });
    }

    /// The messages the party sends at the step `n` that are this
    /// binding's to judge: none at a step that another binding of the
    /// party names, and this one does not, which is a request about that
    /// binding's fact.
    fn sends(&self, n: usize) -> Vec<usize> {
        let label = &self.seen.steps[n].label;
        let own = self.seen.binding.events.iter().map(|(_, telling)| telling);
        if !own.into_iter().any(|telling| telling.does(label))
            && self
                .seen
                .elsewhere
                .iter()
                .any(|telling| telling.does(label))
        {
            return Vec::new();
        }
        let messages = self.seen.messages.iter().enumerate();
        messages
            .filter(|(_, message)| message.sent == n && message.from == self.party())
            .map(|(at, _)| at)
            .collect()
    }

    /// Whether the party receives a message at the step `n`.
    fn receives(&self, n: usize) -> bool {
        self.seen
            .messages
            .iter()
            .any(|message| message.to == self.party() && message.delivered.contains(&n))
    }

    /// Whether the fact's truth changed at the step `n`.
    fn moved(&self, n: usize) -> bool {
        n > 0 && self.seen.steps[n].truth != self.seen.steps[n - 1].truth
    }

    /// Whether the party learns how its request went at the step `n`: a
    /// step of its own at which it does not wait, and at which it
    /// receives a message or its belief changed.
    fn learns(&self, n: usize) -> bool {
        let (step, before) = (&self.seen.steps[n], &self.seen.steps[n - 1]);
        step.by.as_deref() == Some(self.party())
            && step.belief != Believed::Pending
            && (self.receives(n) || step.belief != before.belief)
    }

    fn step(&mut self, n: usize) {
        let seen = self.seen;
        let step = &seen.steps[n];
        let sends = self.sends(n);
        let mut closed = None;
        match std::mem::replace(&mut self.asking, Asking::Idle) {
            Asking::Open(mut request) => {
                let party = self.party();
                let reached = |actor: &str| {
                    request.requests.iter().any(|at| {
                        let message = self.message(*at);
                        message.to == actor && message.delivered.iter().any(|step| *step <= n)
                    })
                };
                let answers: Vec<usize> = seen
                    .messages
                    .iter()
                    .enumerate()
                    .filter(|(_, message)| {
                        message.sent == n && message.to == party && reached(&message.from)
                    })
                    .map(|(at, _)| at)
                    .collect();
                request.answers.extend(answers);
                for (event, telling) in &self.bound.told {
                    if telling.does(&step.label) {
                        request.told.push((*event, n));
                    }
                }
                if request.other.is_none()
                    && let Some(other) = step.waiting.first()
                {
                    request.other = Some((other.clone(), n));
                }
                if !sends.is_empty() {
                    self.finding(
                        n,
                        FindingIs::Overlap,
                        format!(
                            "{party} sends at step {n} ({}) while its request of step {} is \
                             open: neither is a cell of the contract",
                            step.label, request.sent
                        ),
                    );
                    request.overlapped = true;
                    request.requests.extend(sends);
                    self.asking = Asking::Open(request);
                } else if self.learns(n) {
                    closed = self.close(&request, n);
                } else {
                    self.asking = Asking::Open(request);
                }
            }
            Asking::Idle if !sends.is_empty() => self.open(n, sends),
            Asking::Idle => self.unexplained(n),
        }
        self.stays(n, closed);
    }

    /// A change at the step `n` that no request of the party explains.
    fn unexplained(&mut self, n: usize) {
        let (step, before) = (&self.seen.steps[n], &self.seen.steps[n - 1]);
        let words = self.of;
        let party = self.party();
        let what = if self.moved(n) {
            format!(
                "the truth of {} changes from {} to {}",
                words.fact,
                before.truth.as_deref().unwrap_or("none"),
                step.truth.as_deref().unwrap_or("none")
            )
        } else if step.belief != before.belief {
            format!(
                "what {party} believes of {} changes from {} to {}",
                words.fact,
                believed(&before.belief),
                believed(&step.belief)
            )
        } else {
            return;
        };
        // Another party bound to the same fact that waits on it there is
        // likely who changed it, by a request its own binding judges.
        let waits = |at: usize| &self.seen.steps[at].waiting;
        let fellow = (self.seen.fellows.iter())
            .find(|(other, _)| waits(n).contains(other) || waits(n - 1).contains(other));
        let says = match fellow {
            Some((other, place)) => format!(
                "{what} at step {n} ({}) while {party} has no request open, and {other}, bound \
                 to {} too by {place}, waits on it: likely {other}'s doing, which this binding \
                 cannot tell: bind each party to a fact of its own",
                step.label, words.fact
            ),
            None => format!(
                "{what} at step {n} ({}) while {party} has no request open: the contract \
                 explains no such change",
                step.label
            ),
        };
        self.finding(n, FindingIs::Unexplained, says);
    }

    /// The party sends at the step `n`, with no request open.
    fn open(&mut self, n: usize, requests: Vec<usize>) {
        self.sent += 1;
        let seen = self.seen;
        let step = &seen.steps[n];
        // A change of the truth just before the send, or just after it,
        // in an order that is not known, may have been either side of it.
        let next = n + 1;
        let uncertain = if step.unordered && self.moved(n - 1) {
            Some(n - 1)
        } else if seen.steps.get(next).is_some_and(|after| after.unordered) && self.moved(next) {
            Some(next)
        } else {
            None
        };
        let before = if let Some(with) = uncertain {
            Err((
                FindingIs::BeforeUncertain,
                format!(
                    "which of step {n} ({}) and step {with} ({}) came first is not known, and \
                     step {with} changes the truth of {}: the situation the request was sent \
                     in may be either",
                    step.label,
                    self.label(with),
                    self.of.fact
                ),
            ))
        } else {
            self.placed[n - 1].clone().map_err(|what| {
                (
                    FindingIs::Unmapped,
                    format!(
                        "{} sends at step {n} ({}), where {what}: the situation is not one of \
                         the contract's",
                        self.party(),
                        step.label
                    ),
                )
            })
        };
        let shown: Vec<EventIx> = self
            .bound
            .asks
            .iter()
            .filter(|(_, telling)| telling.does(&step.label))
            .map(|(event, _)| *event)
            .collect();
        let event = match shown.as_slice() {
            [one] => Ok(*one),
            [] => Err(FindingIs::Unbound),
            _ => Err(FindingIs::Ambiguous),
        };
        let mut judged = false;
        if let (Ok(before), Ok(event)) = (&before, event)
            && let Some(rule) = self.table.cell(*before, event)
            && let Decision::Impossible { reason } = &self.table.rules[rule.0].decision
        {
            judged = true;
            self.exercises.push(Exercise {
                steps: [n, n],
                cell: self.cell(*before, event),
                rule: self.table.rules[rule.0].id.clone(),
                is: Ruled::Impossible.judged(),
                why: Ruled::Impossible,
                at: Some(n),
                expected: None,
                observed: None,
                says: format!(
                    "{} at step {n} in {}, which the rule says cannot happen: {reason}",
                    step.label,
                    self.table.text(*before)
                ),
            });
        }
        self.asking = Asking::Open(Request {
            sent: n,
            before,
            event,
            judged,
            requests,
            answers: Vec::new(),
            told: Vec::new(),
            overlapped: false,
            other: step.waiting.first().map(|other| (other.clone(), n)),
        });
    }

    fn cell(&self, at: Situation, event: EventIx) -> String {
        format!("{}/{}", self.table.text(at), self.table.events[event.0].id)
    }

    /// The faults that broke `request` by the step `c`, each once, with
    /// the step it happened at.
    fn faults(&self, request: &Request, c: usize) -> Vec<(EventIx, usize)> {
        let delivered = |at: &usize| self.message(*at).delivered.iter().any(|step| *step <= c);
        let lost = |at: &usize| self.message(*at).lost.filter(|step| *step <= c);
        let mut faults: Vec<(EventIx, usize)> = Vec::new();
        if let Some(event) = self.bound.lost_request
            && !request.requests.iter().any(delivered)
            && let Some(steps) = request
                .requests
                .iter()
                .map(lost)
                .collect::<Option<Vec<usize>>>()
            && let Some(last) = steps.into_iter().max()
        {
            faults.push((event, last));
        }
        if let Some(event) = self.bound.lost_answer
            && request.requests.iter().any(delivered)
            && !request.answers.iter().any(delivered)
            && let Some(first) = request.answers.iter().filter_map(lost).min()
        {
            faults.push((event, first));
        }
        for (event, at) in &request.told {
            if !faults.iter().any(|(known, _)| known == event) {
                faults.push((*event, *at));
            }
        }
        faults
    }

    /// A loss that kept `request` from going through by the step `c`, as
    /// the faults of [`Self::faults`] are told, whatever the binding
    /// says: a message of a request none of whose messages came in, or
    /// an answer of one none of whose answers came. A lost copy of a
    /// message that came is no such loss.
    fn lost_by(&self, request: &Request, c: usize) -> Option<&'w Carried> {
        let came = |at: &usize| self.message(*at).delivered.iter().any(|step| *step <= c);
        let lost = |at: &&usize| self.message(**at).lost.is_some_and(|step| step <= c);
        let lost = if request.requests.iter().any(came) {
            if request.answers.iter().any(came) {
                None
            } else {
                request.answers.iter().find(lost)
            }
        } else {
            request.requests.iter().find(lost)
        };
        lost.map(|at| self.message(*at))
    }

    /// What makes the "after" of `request`, closed at the step `c`,
    /// doubtful, if anything. `fault` is the step of the fault that broke
    /// it, if one did.
    fn doubt(&self, request: &Request, c: usize, fault: Option<usize>) -> Option<(Ruled, String)> {
        let party = self.party();
        let messages = || request.requests.iter().chain(&request.answers);
        let flying = messages().map(|at| self.message(*at)).find(|message| {
            !message.delivered.iter().any(|step| *step <= c)
                && message.lost.is_none_or(|step| step > c)
        });
        if let Some(message) = flying {
            return Some((
                Ruled::InFlight,
                format!(
                    "{party} learns at step {c} while {} is still on its way: what it does \
                     later is no part of the cell",
                    message.id
                ),
            ));
        }
        if fault.is_none()
            && let Some(message) = self.lost_by(request, c)
        {
            let lost = message.lost.unwrap_or(c);
            return Some((
                Ruled::LostUnbound,
                format!(
                    "{} is lost at step {lost}, and the binding's `events` show no fault for \
                     it: the request is not the cell of its own event",
                    message.id
                ),
            ));
        }
        let steps = &self.seen.steps;
        let matters = |n: usize| {
            self.moved(n)
                || messages().any(|at| {
                    let message = self.message(*at);
                    message.lost == Some(n) || message.delivered.contains(&n)
                })
        };
        let neighbour = [
            (steps[c].unordered, c - 1),
            (steps.get(c + 1).is_some_and(|next| next.unordered), c + 1),
        ]
        .into_iter()
        .find_map(|(unordered, with)| (unordered && matters(with)).then_some(with));
        if let Some(with) = neighbour {
            return Some((
                Ruled::CloseUncertain,
                format!(
                    "{party} learns at step {c}, and which of it and step {with} ({}) came \
                     first is not known: what holds after may be either",
                    self.label(with)
                ),
            ));
        }
        request.other.as_ref().map(|(other, at)| {
            let fact = &self.of.fact;
            let bound = (self.seen.fellows.iter()).find(|(fellow, _)| fellow == other);
            let says = match bound {
                Some((_, place)) => format!(
                    "{other} waits on {fact} too, at step {at}: the outcome may be its doing. \
                     {other} is bound to {fact} too, by {place}: bind each party to a fact of \
                     its own"
                ),
                None => format!(
                    "{other} waits on {fact} too, at step {at}: the outcome may be its doing"
                ),
            };
            (Ruled::OtherWaits, says)
        })
    }

    /// The cell's event of `request`, closed at the step `c`: the fault
    /// that broke it, with the step it happened at, or else its own
    /// event. A request that has none is told as a finding.
    fn event(&mut self, request: &Request, c: usize) -> Option<(EventIx, Option<usize>)> {
        let (party, s) = (self.party(), request.sent);
        let sent = self.label(s);
        let faults = self.faults(request, c);
        let timed_out = self.seen.steps[c].belief == Believed::Unknown && !self.receives(c);
        let lost = self.lost_by(request, c);
        let (at, is, says) = match (faults.as_slice(), request.event) {
            ([], _) if timed_out && lost.is_some() => (
                c,
                FindingIs::TimeoutWithoutFault,
                format!(
                    "{party} gives up at step {c} ({}) on its request of step {s} ({sent}), and \
                     {} is lost, but the binding's `events` show no fault for it: the cell is \
                     not known",
                    self.label(c),
                    lost.map_or("", |message| message.id.as_str())
                ),
            ),
            ([], _) if timed_out => (
                c,
                FindingIs::TimeoutWithoutFault,
                format!(
                    "{party} gives up at step {c} ({}) on its request of step {s} ({sent}), and \
                     the trace shows no fault that broke it: a late answer is not a lost one, \
                     so the cell is not known",
                    self.label(c)
                ),
            ),
            ([], Ok(event)) => return Some((event, None)),
            ([], Err(FindingIs::Ambiguous)) => (
                s,
                FindingIs::Ambiguous,
                format!(
                    "step {s} ({sent}) shows two events of the contract: the binding's `events` \
                     name it twice"
                ),
            ),
            ([], Err(is)) => (
                s,
                is,
                format!(
                    "{party} sends at step {s} ({sent}), which the binding's `events` name as \
                     no event of the contract"
                ),
            ),
            ([(event, at)], _) => return Some((*event, Some(*at))),
            ([(first, at), (second, then), ..], _) => {
                let id = |event: &EventIx| &self.table.events[event.0].id;
                (
                    c,
                    FindingIs::TwoFaults,
                    format!(
                        "the request of step {s} ({sent}) broke twice, by {} at step {at} and \
                         by {} at step {then}: a cell has one event",
                        id(first),
                        id(second)
                    ),
                )
            }
        };
        self.finding(at, is, says);
        None
    }

    /// How an exercise's sentence begins: the request, where it was sent,
    /// and the fault that broke it at the step `fault`, if one did.
    fn head(
        &self,
        request: &Request,
        before: Situation,
        event: EventIx,
        fault: Option<usize>,
    ) -> String {
        let broke = fault.map_or_else(String::new, |at| {
            let how = if Some(event) == self.bound.lost_request {
                "its request lost".to_owned()
            } else if Some(event) == self.bound.lost_answer {
                "its answer lost".to_owned()
            } else {
                let id = &self.table.events[event.0].id;
                format!("{id} ({})", self.label(at))
            };
            format!("; {how} at step {at}")
        });
        format!(
            "{} at step {} in {}{broke}",
            self.label(request.sent),
            request.sent,
            self.table.text(before)
        )
    }

    /// The party learns at the step `c` how `request` went: the cell it
    /// is, judged. Answers the cell's event, of a request that was a
    /// decided cell.
    fn close(&mut self, request: &Request, c: usize) -> Option<EventIx> {
        let (party, s) = (self.party(), request.sent);
        let sent = self.label(s);
        if request.overlapped {
            self.finding(
                s,
                FindingIs::Overlap,
                format!(
                    "{party} sent again before it learned how its request of step {s} ({sent}) \
                     went: it is no cell of the contract"
                ),
            );
            return None;
        }
        let before = match &request.before {
            Ok(before) => *before,
            Err((is, says)) => {
                self.finding(s, *is, says.clone());
                return None;
            }
        };
        let (event, fault) = self.event(request, c)?;
        if fault.is_none() && request.judged {
            return Some(event);
        }
        let table = self.table;
        let event_id = &table.events[event.0].id;
        let Some(rule) = table.cell(before, event) else {
            let situation = table.text(before);
            self.findings.push(Finding {
                at: Some(c),
                is: FindingIs::Undecided,
                cell: Some(format!("{situation}/{event_id}")),
                says: format!(
                    "the request of step {s} ({sent}) is {situation} on {event_id}, which no \
                     rule of the contract decides"
                ),
            });
            return None;
        };
        let head = self.head(request, before, event, fault);
        let rule = &table.rules[rule.0];
        let (why, at, expected, observed, says) = match &rule.decision {
            Decision::Impossible { reason } => {
                let (why, at) = match fault {
                    Some(at) => (Ruled::ImpossibleFault, at),
                    None => (Ruled::Impossible, s),
                };
                let says = format!("{head}, which the rule says cannot happen: {reason}");
                (why, Some(at), None, None, says)
            }
            Decision::Expect { next, .. } => {
                let expected = next.from(before);
                let wanted = table.text(expected);
                let after = self.placed[c].clone();
                let observed = after.as_ref().ok().map(|after| table.text(*after));
                let (why, tail) = match (self.doubt(request, c, fault), after) {
                    (Some((why, doubt)), _) => (why, doubt),
                    (None, Err(what)) => (
                        Ruled::AfterUnmapped,
                        format!(
                            "{party} learns at step {c}, where {what}: it cannot be compared \
                             with {wanted}, which the rule expects"
                        ),
                    ),
                    (None, Ok(after)) if after == expected => (
                        Ruled::AsExpected,
                        format!("{party} learns at step {c}: {wanted}, as the rule expects"),
                    ),
                    (None, Ok(after)) => (
                        Ruled::Differs,
                        format!(
                            "{party} learns at step {c}: {}, where the rule expects {wanted}",
                            table.text(after)
                        ),
                    ),
                };
                let at = (why != Ruled::AsExpected).then_some(c);
                (why, at, Some(wanted), observed, format!("{head}; {tail}."))
            }
        };
        self.exercises.push(Exercise {
            steps: [s, c],
            cell: self.cell(before, event),
            rule: rule.id.clone(),
            is: why.judged(),
            why,
            at,
            expected,
            observed,
            says,
        });
        Some(event)
    }

    /// How long it was from the step `from` to the step `to`, at the
    /// least and at the most, in milliseconds; or why that is not known.
    fn elapsed(&self, from: usize, to: usize) -> Result<(f64, f64), Timed> {
        if self.seen.clock == Clock::Ticks {
            return Err(Timed::Ticks);
        }
        let steps = &self.seen.steps;
        match (steps[from].time, steps[to].time) {
            (Some(from), Some(to)) => Ok((to.0 - from.1, to.1 - from.0)),
            _ => Err(Timed::NoTime),
        }
    }

    /// What the party is stuck in during `stay`, in the contract's words.
    fn stuck_in(&self, stay: &Stay) -> String {
        let view = &self.table.views[stay.at.view.0];
        if view.unknown {
            view.id.clone()
        } else {
            self.table.text(stay.at)
        }
    }

    /// The stays, as they stand at the step `n`, at which a request that
    /// was the cell of `closed` closed, if one did: whether every
    /// deadline of the stay has passed, then whether one is entered or
    /// left. A step whose situation has no word enters and leaves none.
    fn stays(&mut self, n: usize, closed: Option<EventIx>) {
        let table = self.table;
        if let Some(stay) = &self.stay
            && !stay.past
            && n > stay.entered
            && let Some(latest) = stay
                .ways
                .iter()
                .map(|way| table.recovery[*way].within.as_ref())
                .collect::<Option<Vec<_>>>()
                .and_then(|deadlines| deadlines.into_iter().max_by_key(|within| within.millis))
            && let Ok((least, _)) = self.elapsed(stay.entered, n)
            && least > millis(latest.millis)
        {
            let says = format!(
                "{} is still in {} at step {n}, {} after step {}: past the deadline of every \
                 way out, the latest {}.",
                self.party(),
                self.stuck_in(stay),
                span(least),
                stay.entered,
                latest.text
            );
            for way in &stay.ways {
                let way = &table.recovery[*way];
                self.ways.push(WayJudged {
                    steps: [stay.entered, n],
                    way: way.id.clone(),
                    is: Timed::PastEvery.judged(),
                    why: Timed::PastEvery,
                    at: Some(n),
                    took: Some(span(least)),
                    within: way.within.as_ref().map(|within| within.text.clone()),
                    says: says.clone(),
                });
            }
            if let Some(stay) = &mut self.stay {
                stay.past = true;
            }
        }
        let Some(Ok(at)) = self.placed.get(n) else {
            return;
        };
        let at = *at;
        match (self.stay.take(), table.is_unknown(at)) {
            (None, true) => {
                let ways = table.recovery.iter().enumerate();
                self.stay = Some(Stay {
                    entered: n,
                    at,
                    ways: ways
                        .filter(|(_, way)| Table::covers(&way.from, at))
                        .map(|(index, _)| index)
                        .collect(),
                    past: false,
                });
            }
            (Some(stay), true) => self.stay = Some(stay),
            (Some(stay), false) => self.left(&stay, n, closed),
            (None, false) => {}
        }
    }

    /// The party is out of `stay` at the step `x`, by a request that was
    /// the cell of `by`, if by one: each way out that takes that event,
    /// against its deadline.
    fn left(&mut self, stay: &Stay, x: usize, by: Option<EventIx>) {
        let Some(by) = by.filter(|_| !stay.past) else {
            return;
        };
        let table = self.table;
        let elapsed = self.elapsed(stay.entered, x);
        let took = elapsed.ok().map(between);
        for way in &stay.ways {
            let way = &table.recovery[*way];
            if !matches!(way.via, Via::Event { on } if on == by) {
                continue;
            }
            let why = match (&way.within, elapsed) {
                (None, _) => Timed::NoDeadline,
                (Some(_), Err(why)) => why,
                (Some(within), Ok((_, most))) if most <= millis(within.millis) => Timed::InTime,
                (Some(within), Ok((least, _))) if least > millis(within.millis) => Timed::Late,
                (Some(_), Ok(_)) => Timed::Straddles,
            };
            let out = format!(
                "{} is out of {} at step {x}{}, by {}",
                self.party(),
                self.stuck_in(stay),
                took.as_ref().map_or_else(String::new, |took| format!(
                    ", {took} after step {}",
                    stay.entered
                )),
                table.events[by.0].id
            );
            let within = way.within.as_ref().map(|within| within.text.as_str());
            let says = match (why, within) {
                (Timed::InTime, Some(within)) => format!("{out}, within {within}."),
                (Timed::Late, Some(within)) => format!("{out}: the way says within {within}."),
                (Timed::Straddles, Some(within)) => {
                    format!("{out}: the steps' times do not tell whether that is within {within}.")
                }
                (Timed::NoTime, Some(within)) => format!(
                    "{out}: step {} or step {x} says no time, so it cannot be told whether \
                     that is within {within}.",
                    stay.entered
                ),
                (Timed::Ticks, Some(within)) => format!(
                    "{out}: the trace counts ticks, which cannot be measured against {within}."
                ),
                _ => format!("{out}: the way says no deadline."),
            };
            self.ways.push(WayJudged {
                steps: [stay.entered, x],
                way: way.id.clone(),
                is: why.judged(),
                why,
                at: (why.judged() != Judged::Conformant).then_some(x),
                took: took.clone(),
                within: within.map(str::to_owned),
                says,
            });
        }
    }

    fn end(&mut self) {
        let last = self.seen.steps.len().saturating_sub(1);
        let party = self.party();
        if let Asking::Open(request) = std::mem::replace(&mut self.asking, Asking::Idle) {
            self.finding(
                request.sent,
                FindingIs::OpenAtEnd,
                format!(
                    "the run ends while {party} waits on its {} of step {}",
                    self.label(request.sent),
                    request.sent
                ),
            );
        }
        if let Some(stay) = self.stay.take().filter(|stay| !stay.past) {
            let after = self.elapsed(stay.entered, last).ok().map_or_else(
                || format!("since step {}", stay.entered),
                |elapsed| format!("{} after step {}", between(elapsed), stay.entered),
            );
            let why = if stay.ways.is_empty() {
                "the contract says no way out of it"
            } else {
                "the deadlines of its ways out are not all certainly past"
            };
            self.finding(
                last,
                FindingIs::EndsUnknown,
                format!(
                    "the run ends with {party} in {}, {after}: {why}",
                    self.stuck_in(&stay)
                ),
            );
        }
    }

    /// Finds that nothing of the contract happened, when no request was
    /// sent and nothing else says so.
    fn asked_nothing(&mut self, given: &[GivenJudged]) {
        // One party of several that asks nothing shows nothing of the
        // contract, whatever is given of an invariant, which is the
        // contract's and no party's.
        if self.seen.judges == Judges::Requests
            && self.sent == 0
            && (self.seen.several || given.is_empty())
        {
            let says = if self.seen.several {
                format!(
                    "{} sends no request: nothing of the contract happened for it in the trace",
                    self.party()
                )
            } else {
                format!(
                    "{} sends no request, and nothing is given of an invariant: nothing of the \
                     contract happened in the trace",
                    self.party()
                )
            };
            self.findings.push(Finding {
                at: None,
                is: FindingIs::Nothing,
                cell: None,
                says,
            });
        }
    }

    fn walked(self) -> Walked {
        Walked {
            exercises: self.exercises,
            ways: self.ways,
            findings: self.findings,
        }
    }
}

impl Walked {
    /// The folds: one verdict a target, and the whole trace's.
    fn folded(self, table: &Table, given: Vec<GivenJudged>) -> Walk {
        let exercises = self
            .exercises
            .iter()
            .map(|exercise| (&exercise.rule, exercise.is, exercise.at, &exercise.says));
        let invariants = given
            .iter()
            .map(|given| (&given.invariant, given.is, given.at, &given.says));
        let ways = self
            .ways
            .iter()
            .map(|way| (&way.way, way.is, way.at, &way.says));
        let mut said: BTreeMap<Item, Vec<Saying<'_>>> = BTreeMap::new();
        for (id, is, at, says) in exercises.chain(invariants).chain(ways) {
            if let Some(item) = table.item(id) {
                said.entry(item).or_default().push((is, at, says));
            }
        }
        let targets: Vec<Target> = said
            .iter()
            .map(|(item, said)| {
                let is = [Judged::NonConformant, Judged::Inconclusive]
                    .into_iter()
                    .find(|is| said.iter().any(|(one, _, _)| one == is))
                    .unwrap_or(Judged::Conformant);
                let decisive = said.iter().filter(|(one, _, _)| *one == is);
                let first = decisive.clone().next().map_or("", |(_, _, says)| *says);
                let reason = match decisive.count() {
                    0 | 1 => first.to_owned(),
                    all => format!("{first} And {} more in the trace say the same.", all - 1),
                };
                Target {
                    id: table.id(*item).to_owned(),
                    is,
                    reason,
                }
            })
            .collect();

        let judged = said.values().flatten().copied();
        let findings = self
            .findings
            .iter()
            .map(|finding| (Judged::Inconclusive, finding.at, finding.says.as_str()));
        let all: Vec<Saying<'_>> = judged.chain(findings).collect();
        let first = |is: Judged| {
            // The first by its step; what has no step comes last.
            all.iter()
                .filter(|(one, _, _)| *one == is)
                .min_by_key(|(_, at, _)| at.unwrap_or(usize::MAX))
        };
        let verdict = if let Some((_, at, says)) = first(Judged::NonConformant) {
            Said {
                is: Judged::NonConformant,
                at: *at,
                reason: (*says).to_owned(),
            }
        } else if let Some((_, at, says)) = first(Judged::Inconclusive) {
            Said {
                is: Judged::Inconclusive,
                at: *at,
                reason: (*says).to_owned(),
            }
        } else {
            Said {
                is: Judged::Conformant,
                at: None,
                reason: match targets.len() {
                    1 => "1 item of the contract was exercised, as it says.".to_owned(),
                    all => format!("{all} items of the contract were exercised, each as it says."),
                },
            }
        };
        Walk {
            verdict,
            exercises: self.exercises,
            ways: self.ways,
            given,
            findings: self.findings,
            targets,
        }
    }
}

/// A belief, in a word.
fn believed(belief: &Believed) -> &str {
    match belief {
        Believed::Nothing => "nothing",
        Believed::Claims(text) => text,
        Believed::Pending => "pending",
        Believed::Unknown => "unknown",
    }
}

/// A deadline's milliseconds, as a step's times count them.
#[expect(
    clippy::cast_precision_loss,
    reason = "a deadline that long is past any trace"
)]
pub(crate) fn millis(deadline: u64) -> f64 {
    deadline as f64
}

/// A length of time in milliseconds, as a person reads it: `850 ms`,
/// `8 s`, `24h 14m 55s`.
pub(crate) fn span(millis: f64) -> String {
    let millis = millis.max(0.0);
    if millis < 60_000.0 {
        return if (millis / 1000.0).fract() == 0.0 && millis >= 1000.0 {
            format!("{} s", millis / 1000.0)
        } else {
            format!("{} ms", (millis * 1000.0).round() / 1000.0)
        };
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "not negative, and whole seconds of a trace fit"
    )]
    let seconds = (millis / 1000.0).round() as u64;
    let parts = [
        (seconds / 86_400, "d"),
        (seconds / 3600 % 24, "h"),
        (seconds / 60 % 60, "m"),
        (seconds % 60, "s"),
    ];
    let said: Vec<String> = parts
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count}{unit}"))
        .collect();
    said.join(" ")
}

/// A length of time between `least` and `most`.
fn between((least, most): (f64, f64)) -> String {
    let (short, long) = (span(least), span(most));
    if short == long {
        return short;
    }
    match (short.rsplit_once(' '), long.rsplit_once(' ')) {
        (Some((short, unit)), Some((long, same))) if unit == same && matches!(unit, "ms" | "s") => {
            format!("{short}–{long} {unit}")
        }
        _ => format!("{short} to {long}"),
    }
}

#[cfg(test)]
mod tests;
