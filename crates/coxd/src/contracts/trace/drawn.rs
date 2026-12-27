//! A trace as the Map page draws it, [`Trace`], and as a file of any
//! form is read before that, [`Sheet`]: whole columns, with nothing
//! worked out of them yet. [`finish`] alone works out what a cell is
//! against the truth, what changed, what is overdue, which steps' order
//! is not known, and what each step is marked for, so that the page and
//! `show_trace` are told the same of every form.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::binding::Bindings;
pub use super::checked::{Check, Glimpse, Noted, OfParty, Stands};
use crate::contracts::pattern;
use crate::contracts::refs::{Atlas, Ref};
pub use crate::contracts::refs::{Link, Place};

/// A trace as the Map page draws it, whatever file it was read from:
/// steps as columns, from the start, step 0; bands of rows, each with a
/// cell per step that says already what it is; and the messages between
/// the lanes. The page lays it out and draws it, and judges nothing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trace {
    pub title: String,
    pub form: Form,
    pub about: About,
    /// What the trace or its lens says of it, if anything. None is "no
    /// verdict", never conformant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The unit its times are in, when they are numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub steps: Vec<Step>,
    /// The truth first, then the lanes in their order; or one band of the
    /// state, for ITF without a lens.
    pub bands: Vec<Band>,
    pub messages: Vec<Message>,
    /// ITF's `loop`: the step the last one goes back to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loops_to: Option<usize>,
    /// What a check of the trace against a contract found, as the file
    /// beside it says, if there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// The run as its pattern draws it, of a run of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<pattern::Drawn>,
}

/// What kind of file a trace was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// Cox's own.
    Cox,
    /// ITF, as it is: its variables.
    Itf,
    /// ITF seen through a lens: lanes, as a Cox trace.
    ItfWithLens,
}

/// A step: a column.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub label: String,
    /// The lane of the actor taking it; none for the world's, and the
    /// start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<Time>,
    /// Which of it and a step next to it came first is not known.
    pub uncertain: bool,
    /// The steps next to it that is so of: the one before, the one
    /// after, or both.
    pub uncertain_with: Vec<usize>,
    pub marks: Vec<Mark>,
    /// The nondet picks of an ITF step, `None` ones left out.
    pub args: Vec<Said>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub see: Vec<Link>,
}

/// When a step was taken: between two moments, as numbers to place it,
/// and as the file wrote it, with the unit.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Time {
    pub earliest: f64,
    pub latest: f64,
    pub text: String,
}

/// What a step is marked for: where the page's Shift+arrows stop, and what
/// `show_trace` lists. Each is worked out, never said, but for the three
/// a check of the trace left beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// A fact with `effect: commit` changed its truth here.
    Commit,
    /// A fact with `effect: irreversible` changed its truth here.
    Irreversible,
    /// A message was lost here.
    Lost,
    /// A message sent here retries another.
    Retry,
    /// An actor's belief turns unknown here.
    Unknown,
    /// An actor's belief starts to differ from the truth here.
    Differs,
    /// A pending or unknown belief is certainly past its `until` from here.
    Overdue,
    /// The verdict's step.
    Verdict,
    /// Its check against a contract found the contract kept here.
    Kept,
    /// Its check against a contract found a breach here.
    Breach,
    /// Its check against a contract could not tell here.
    Doubt,
}

/// Rows drawn together: the truth, an actor's lane, or the state of an
/// ITF trace with no lens.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Band {
    pub id: String,
    pub name: String,
    pub kind: BandKind,
    /// Where a lane's actor runs, with its colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    pub see: Vec<Link>,
    /// Of a lane, only the facts it believes something of at some step.
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BandKind {
    Truth,
    Lane,
    State,
}

/// What a band says of one fact, or of one ITF variable, step by step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    /// A fact's id, or an ITF variable's name.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    pub see: Vec<Link>,
    /// One per step.
    pub cells: Vec<Cell>,
}

/// A row at one step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cell {
    /// What the row holds changed at this step: a truth value, or the
    /// belief itself. Not what it is compared with, nor the clock.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
    #[serde(flatten)]
    pub is: Is,
}

/// What a cell is. A truth or state cell is `Value` or `None`; a belief
/// cell is any of them, `Value` only for a fact the truth never gives.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Is {
    None,
    Value {
        text: String,
    },
    /// A belief that is the truth's value at this step.
    Agrees {
        text: String,
    },
    /// A belief that is not: with the truth's value, if it has one here.
    Differs {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        truth: Option<String>,
    },
    /// The actor asked and waits.
    Pending {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        overdue: bool,
    },
    /// The actor cannot tell.
    Unknown {
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        overdue: bool,
    },
}

/// A message from one lane to another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Message {
    pub id: String,
    pub from: String,
    pub to: String,
    pub says: String,
    pub sent: usize,
    /// Each step it came in at: more than one is a duplicate delivery.
    pub delivered: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<usize>,
    /// Its ends run in different places: what it carries can be lost,
    /// come twice, or come late.
    pub crosses: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<String>,
}

/// What a trace is judged to be, by whoever wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub is: Judged,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Judged {
    Conformant,
    NonConformant,
    /// It cannot be told: never drawn as conformant.
    Inconclusive,
}

impl Judged {
    /// The strictest of `all`: `non_conformant` over inconclusive over
    /// conformant, which nothing said is not.
    pub(crate) fn strictest(all: impl IntoIterator<Item = Self>) -> Option<Self> {
        all.into_iter().min_by_key(|is| is.leniency())
    }

    /// Its place among the verdicts, the strictest first.
    pub(crate) fn leniency(self) -> u8 {
        match self {
            Self::NonConformant => 0,
            Self::Inconclusive => 1,
            Self::Conformant => 2,
        }
    }
}

/// Where a trace is from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct About {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The files of the history Cox took it in from.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<String>,
    /// What an ITF file's `#meta` says, as it says it, each named by its
    /// key there after `#meta.`, as `#meta.source`, the specification's
    /// file, which is not `source`.
    pub said: Vec<Said>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    ModelCheck,
    FaultInjection,
    Test,
    History,
    Hand,
}

/// What a change of a fact's truth does, in the Map's words for a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Commit,
    Irreversible,
}

/// Something a file says by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Said {
    pub name: String,
    pub value: String,
}

/// What step 0 is labelled in every form: what holds before any step.
pub(super) const START: &str = "start";

/// A trace read, before it is drawn: whole columns, nothing worked out
/// yet. `cox` folds its changes into one; `lens` and `itf::alone` read
/// whole states into one.
pub(super) struct Sheet {
    pub title: String,
    pub form: Form,
    pub about: About,
    /// As said, its `at` a step's number.
    pub verdict: Option<Verdict>,
    pub unit: Option<String>,
    /// The Map its references are to, if it names one.
    pub map: Option<String>,
    pub steps: Vec<SheetStep>,
    pub bands: Vec<SheetBand>,
    pub messages: Vec<SheetMessage>,
    pub loops_to: Option<usize>,
    /// How it is checked against a contract, if it says: once for each
    /// asking party.
    pub binding: Option<Bindings>,
    /// The run as its pattern draws it, of a run of one.
    pub pattern: Option<pattern::Drawn>,
}

pub(super) struct SheetStep {
    pub id: Option<String>,
    pub label: String,
    pub by: Option<String>,
    pub time: Option<Interval>,
    pub args: Vec<Said>,
    pub note: Option<String>,
    pub see: Vec<Ref>,
}

/// A moment, as a number to compare and as written.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Instant {
    pub at: f64,
    pub text: String,
}

/// The time of a step: between two moments.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Interval {
    pub earliest: f64,
    pub latest: f64,
    pub text: String,
}

impl Instant {
    /// The moment `at`, counted in `unit`.
    pub fn number(at: f64, unit: &str) -> Self {
        Self {
            at,
            text: format!("{at} {unit}"),
        }
    }

    /// The moment `text` names as RFC 3339 does, in seconds, if it names
    /// one.
    pub fn date(text: &str) -> Option<Self> {
        let at: jiff::Timestamp = text.parse().ok()?;
        Some(Self {
            at: at.as_duration().as_secs_f64(),
            text: text.to_owned(),
        })
    }
}

impl Interval {
    /// From `earliest` to `latest`, counted in `unit`.
    pub fn numbers(earliest: f64, latest: f64, unit: &str) -> Self {
        let text = if earliest.total_cmp(&latest).is_eq() {
            format!("{earliest} {unit}")
        } else {
            format!("{earliest}–{latest} {unit}")
        };
        Self {
            earliest,
            latest,
            text,
        }
    }

    /// From one date to another.
    pub fn dates(earliest: &Instant, latest: &Instant) -> Self {
        let text = if earliest.text == latest.text {
            earliest.text.clone()
        } else {
            format!("{} – {}", earliest.text, latest.text)
        };
        Self {
            earliest: earliest.at,
            latest: latest.at,
            text,
        }
    }
}

pub(super) struct SheetBand {
    pub id: String,
    pub name: String,
    pub kind: BandKind,
    pub place: Option<String>,
    pub see: Vec<Ref>,
    pub rows: Vec<SheetRow>,
}

pub(super) struct SheetRow {
    pub id: String,
    pub name: String,
    pub effect: Option<Effect>,
    pub see: Vec<Ref>,
    pub held: Held,
}

/// A row's cells, one per step: values, of the truth or the state, or one
/// actor's beliefs. A row cannot mix them.
pub(super) enum Held {
    Values(Vec<Option<String>>),
    Beliefs(Vec<Belief>),
}

/// What an actor believes of a fact.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Belief {
    None,
    /// That it is this, in the truth's own words.
    Claims(String),
    Pending(Waiting),
    Unknown(Waiting),
}

/// What a pending or unknown belief waits for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Waiting {
    pub until: Option<Instant>,
    pub why: Option<String>,
}

pub(super) struct SheetMessage {
    pub id: String,
    pub from: String,
    pub to: String,
    pub says: String,
    pub sent: usize,
    pub delivered: Vec<usize>,
    pub lost: Option<usize>,
    pub retries: Option<String>,
}

impl SheetBand {
    /// The truth: a row of values for each fact.
    pub fn truth(rows: Vec<SheetRow>) -> Self {
        Self {
            id: "truth".to_owned(),
            name: "Truth".to_owned(),
            kind: BandKind::Truth,
            place: None,
            see: Vec::new(),
            rows,
        }
    }
}

impl SheetRow {
    /// The truth of a fact, or what an actor believes of it, as `held`
    /// has it: named after its id unless it has a name, with the state
    /// it is of on the Map, if it names one, before what else it points
    /// at.
    pub fn of_fact(
        id: &str,
        name: Option<&str>,
        effect: Option<Effect>,
        state: Option<&str>,
        see: &[Ref],
        held: Held,
    ) -> Self {
        Self {
            id: id.to_owned(),
            name: name.unwrap_or(id).to_owned(),
            effect,
            see: state
                .map(|state| Ref::State(state.to_owned()))
                .into_iter()
                .chain(see.iter().cloned())
                .collect(),
            held,
        }
    }
}

/// The truth of a fact at a step: its value, if it has one there.
type Truth<'t> = Option<&'t str>;

/// Draws `sheet`: what each cell is against the truth, what changed, what
/// is overdue, which steps' order is not known, the marks, which messages
/// cross from a place to another, and where each reference goes. Pure:
/// `atlas` is what it knows of the Map and the folders.
pub(super) fn finish(sheet: Sheet, atlas: &Atlas) -> Trace {
    let truth: BTreeMap<&str, &[Option<String>]> = sheet
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::Truth)
        .flat_map(|band| &band.rows)
        .filter_map(|row| match &row.held {
            Held::Values(values) => Some((row.id.as_str(), values.as_slice())),
            Held::Beliefs(_) => None,
        })
        .collect();
    let mut elsewhere: Vec<String> = Vec::new();
    for place in sheet.bands.iter().filter_map(|band| band.place.as_ref()) {
        if !atlas.has_place(place) && !elsewhere.contains(place) {
            elsewhere.push(place.clone());
        }
    }
    let bands: Vec<Band> = sheet
        .bands
        .iter()
        .map(|band| Band {
            id: band.id.clone(),
            name: band.name.clone(),
            kind: band.kind,
            place: band
                .place
                .as_ref()
                .map(|place| atlas.place(place, &elsewhere)),
            see: band.see.iter().map(|see| atlas.link(see)).collect(),
            rows: band
                .rows
                .iter()
                .map(|row| Row {
                    id: row.id.clone(),
                    name: row.name.clone(),
                    effect: row.effect,
                    see: row.see.iter().map(|see| atlas.link(see)).collect(),
                    cells: cells(&row.held, truth.get(row.id.as_str()), &sheet.steps),
                })
                .filter(|row| {
                    band.kind != BandKind::Lane || row.cells.iter().any(|cell| cell.is != Is::None)
                })
                .collect(),
        })
        .collect();
    let steps = steps(&sheet, &bands, atlas);
    let messages = messages(&sheet);
    Trace {
        title: sheet.title,
        form: sheet.form,
        about: sheet.about,
        verdict: sheet.verdict,
        unit: sheet.unit,
        steps,
        bands,
        messages,
        loops_to: sheet.loops_to,
        check: None,
        pattern: sheet.pattern,
    }
}

/// The steps of `sheet`, each with what `bands`, its bands as drawn,
/// mark it for.
fn steps(sheet: &Sheet, bands: &[Band], atlas: &Atlas) -> Vec<Step> {
    let unordered: Vec<bool> = (0..sheet.steps.len())
        .map(|n| unordered(sheet, n))
        .collect();
    sheet
        .steps
        .iter()
        .enumerate()
        .map(|(n, step)| {
            let after = unordered.get(n + 1).copied().unwrap_or(false);
            Step {
                id: step.id.clone(),
                label: step.label.clone(),
                by: step.by.clone(),
                time: step.time.as_ref().map(|time| Time {
                    earliest: time.earliest,
                    latest: time.latest,
                    text: time.text.clone(),
                }),
                uncertain: unordered[n] || after,
                uncertain_with: [(unordered[n], n.wrapping_sub(1)), (after, n + 1)]
                    .into_iter()
                    .filter_map(|(so, with)| so.then_some(with))
                    .collect(),
                marks: marks(n, bands, sheet),
                args: step.args.clone(),
                note: step.note.clone(),
                see: step.see.iter().map(|see| atlas.link(see)).collect(),
            }
        })
        .collect()
}

/// The messages of `sheet`, each with whether it crosses from a place to
/// another.
fn messages(sheet: &Sheet) -> Vec<Message> {
    let place_of = |lane: &str| {
        let band = sheet.bands.iter().find(|band| band.id == lane);
        band.and_then(|band| band.place.as_deref())
    };
    sheet
        .messages
        .iter()
        .map(|message| Message {
            id: message.id.clone(),
            from: message.from.clone(),
            to: message.to.clone(),
            says: message.says.clone(),
            sent: message.sent,
            delivered: message.delivered.clone(),
            lost: message.lost,
            // An actor that names no place is a place of its own.
            crosses: match (place_of(&message.from), place_of(&message.to)) {
                (Some(from), Some(to)) => from != to,
                _ => message.from != message.to,
            },
            retries: message.retries.clone(),
        })
        .collect()
}

/// The cells of a row that holds `held`, at `steps`: a belief against
/// `truth`, the truth's values of its fact, if the truth has the fact.
fn cells(held: &Held, truth: Option<&&[Option<String>]>, steps: &[SheetStep]) -> Vec<Cell> {
    match held {
        Held::Values(values) => values
            .iter()
            .enumerate()
            .map(|(n, value)| Cell {
                changed: n > 0 && values[n - 1] != *value,
                is: value.clone().map_or(Is::None, |text| Is::Value { text }),
            })
            .collect(),
        Held::Beliefs(beliefs) => {
            // A fact the truth never gives a value is not compared.
            let compared = truth.filter(|truth| truth.iter().any(Option::is_some));
            beliefs
                .iter()
                .enumerate()
                .map(|(n, belief)| Cell {
                    changed: n > 0 && beliefs[n - 1] != *belief,
                    is: believed(
                        belief,
                        compared.map(|truth| truth.get(n).and_then(Option::as_deref)),
                        steps.get(n).and_then(|step| step.time.as_ref()),
                    ),
                })
                .collect()
        }
    }
}

/// What a cell of `belief` is at a step taken at `time`: against
/// `truth`, the truth there of a fact that is compared, which has a
/// value there or none.
fn believed(belief: &Belief, truth: Option<Truth<'_>>, time: Option<&Interval>) -> Is {
    // Past only when the step's earliest moment is: a step that may be
    // past its deadline is not drawn as past it.
    let overdue = |waiting: &Waiting| {
        waiting
            .until
            .as_ref()
            .zip(time)
            .is_some_and(|(until, time)| time.earliest > until.at)
    };
    let until = |waiting: &Waiting| waiting.until.as_ref().map(|until| until.text.clone());
    match belief {
        Belief::None => Is::None,
        Belief::Claims(text) => match truth {
            None => Is::Value { text: text.clone() },
            Some(truth) if truth == Some(text) => Is::Agrees { text: text.clone() },
            Some(truth) => Is::Differs {
                text: text.clone(),
                truth: truth.map(str::to_owned),
            },
        },
        Belief::Pending(waiting) => Is::Pending {
            until: until(waiting),
            why: waiting.why.clone(),
            overdue: overdue(waiting),
        },
        Belief::Unknown(waiting) => Is::Unknown {
            until: until(waiting),
            why: waiting.why.clone(),
            overdue: overdue(waiting),
        },
    }
}

/// Whether which of the step `n` and the step before it came first is
/// not known: both have times, which overlap, and nothing else orders
/// them, as one actor taking both does, or a message one sends that the
/// other receives or loses. The start, step 0, is before every step,
/// whatever its time.
pub(super) fn unordered(sheet: &Sheet, n: usize) -> bool {
    if n < 2 {
        return false;
    }
    let (before, step) = (&sheet.steps[n - 1], &sheet.steps[n]);
    let (Some(earlier), Some(later)) = (&before.time, &step.time) else {
        return false;
    };
    let overlap = earlier.earliest <= later.latest && later.earliest <= earlier.latest;
    let one_actor = before.by.is_some() && before.by == step.by;
    let carries = |sent: usize, met: usize| {
        sheet.messages.iter().any(|message| {
            message.sent == sent && (message.delivered.contains(&met) || message.lost == Some(met))
        })
    };
    overlap && !one_actor && !carries(n - 1, n) && !carries(n, n - 1)
}

/// What the step `n` is marked for.
fn marks(n: usize, bands: &[Band], sheet: &Sheet) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut mark = |so: bool, mark: Mark| {
        if so && !marks.contains(&mark) {
            marks.push(mark);
        }
    };
    for row in bands
        .iter()
        .filter(|band| band.kind == BandKind::Truth)
        .flat_map(|band| &band.rows)
    {
        let changed = row.cells.get(n).is_some_and(|cell| cell.changed);
        mark(changed && row.effect == Some(Effect::Commit), Mark::Commit);
        mark(
            changed && row.effect == Some(Effect::Irreversible),
            Mark::Irreversible,
        );
    }
    let messages = &sheet.messages;
    mark(
        messages.iter().any(|message| message.lost == Some(n)),
        Mark::Lost,
    );
    mark(
        messages
            .iter()
            .any(|message| message.sent == n && message.retries.is_some()),
        Mark::Retry,
    );
    // Where a span begins, not every step of it.
    let begins = |is: fn(&Is) -> bool| {
        bands
            .iter()
            .filter(|band| band.kind == BandKind::Lane)
            .flat_map(|band| &band.rows)
            .any(|row| {
                row.cells.get(n).is_some_and(|cell| is(&cell.is))
                    && !(n > 0 && is(&row.cells[n - 1].is))
            })
    };
    mark(begins(|is| matches!(is, Is::Unknown { .. })), Mark::Unknown);
    mark(begins(|is| matches!(is, Is::Differs { .. })), Mark::Differs);
    mark(
        begins(|is| {
            matches!(
                is,
                Is::Pending { overdue: true, .. } | Is::Unknown { overdue: true, .. }
            )
        }),
        Mark::Overdue,
    );
    mark(
        sheet.verdict.as_ref().and_then(|verdict| verdict.at) == Some(n),
        Mark::Verdict,
    );
    marks
}
