//! A trace as a file of any form is read, before it is drawn: whole
//! columns, with nothing worked out of them yet. Each reader fills a
//! [`Sheet`], and [`super::finish`] draws it.

use super::{About, BandKind, Effect, Form, Said, Verdict};
use crate::contracts::pattern;
use crate::contracts::refs::Ref;
use crate::contracts::trace::binding::Bindings;

/// What step 0 is labelled in every form: what holds before any step.
pub(in crate::contracts::trace) const START: &str = "start";

/// A trace read, before it is drawn: whole columns, nothing worked out
/// yet. `cox` folds its changes into one; `lens` and `itf::alone` read
/// whole states into one.
pub(in crate::contracts::trace) struct Sheet {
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

pub(in crate::contracts::trace) struct SheetStep {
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
pub(in crate::contracts::trace) struct Instant {
    pub at: f64,
    pub text: String,
}

/// The time of a step: between two moments.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::contracts::trace) struct Interval {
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

pub(in crate::contracts::trace) struct SheetBand {
    pub id: String,
    pub name: String,
    pub kind: BandKind,
    pub place: Option<String>,
    pub see: Vec<Ref>,
    pub rows: Vec<SheetRow>,
}

pub(in crate::contracts::trace) struct SheetRow {
    pub id: String,
    pub name: String,
    pub effect: Option<Effect>,
    pub see: Vec<Ref>,
    pub held: Held,
}

/// A row's cells, one per step: values, of the truth or the state, or one
/// actor's beliefs. A row cannot mix them.
pub(in crate::contracts::trace) enum Held {
    Values(Vec<Option<String>>),
    Beliefs(Vec<Belief>),
}

/// What an actor believes of a fact.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::contracts::trace) enum Belief {
    None,
    /// That it is this, in the truth's own words.
    Claims(String),
    Pending(Waiting),
    Unknown(Waiting),
}

/// What a pending or unknown belief waits for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::contracts::trace) struct Waiting {
    pub until: Option<Instant>,
    pub why: Option<String>,
}

pub(in crate::contracts::trace) struct SheetMessage {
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
