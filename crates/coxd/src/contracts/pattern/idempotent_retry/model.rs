//! The model of the pattern, in Quint: what Cox has a simulator try for
//! a contract, and a run it found read back as a run of the pattern.
//! The model is made from the contract alone, so what it finds is of the
//! contract, never of the code: that in this scenario, a server that does
//! what the contract says breaks a property, or that some of the ways the
//! two sides can go were tried, and none did.
//!
//! The specification says what the server does a second time, beside
//! [`super::rule`]. Each run that comes back is read through that too,
//! and one on which the two do not agree is refused.
//!
//! Nothing is run here: these are the texts of one, and what comes back.

mod told;

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::declared::{Declared, Fault, Keeps, MatchBy, Property, When};
use super::fields::word_of;
use super::run::Run;
use super::scenario::{Meets, Scenario};
use crate::contracts::japanese::Phrase;
use crate::contracts::trace::{Judged, Source, sha256};

pub use self::told::Modelled;

/// The specification every contract is an instance of.
pub(super) const LIBRARY: (&str, &str) =
    ("idempotent_retry.qnt", include_str!("idempotent_retry.qnt"));
/// The file of the instance, and its module.
pub(super) const INSTANCE: (&str, &str) = ("contract.qnt", "contract");

/// How many random runs are tried, and how long each may be.
const RUNS: u32 = 10_000;
pub(crate) const STEPS: usize = 20;
/// How many times one intent is sent again, at most.
const RESENDS: u32 = 2;
/// The fault of the specification that has a resend come after the
/// window: the contract says it of the person, not of the network.
const RESEND_LATE: &str = "resend_late";

/// What the tool of a run the model made is called, before what tells
/// which model.
const TOOL: &str = "Cox's model of idempotent-retry";

/// One question to the model: whether a property holds in a scenario,
/// or whatever goes wrong at once.
#[derive(Debug)]
pub(crate) struct Search<'d> {
    declared: &'d Declared,
    property: &'d Property,
    /// None for everything the contract lists together.
    scenario: Option<Scenario>,
    faults: Vec<&'static str>,
    /// Those of them that a run is looked for with, and how many of them
    /// one that shows no break is to show.
    seeks: Vec<&'static str>,
    seen: usize,
    /// When another intent is sent: a word of the specification.
    second: &'static str,
    same_tx: bool,
}

/// What a run of the model is looked for as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finds {
    /// The property is broken.
    Break,
    /// What is asked about happened, and the client was answered in the
    /// end: the run to show when there is no break.
    Witness,
}

/// What to ask of the model of `declared` first: each property in each
/// scenario it is tried with.
pub(crate) fn searches(declared: &Declared) -> Vec<Search<'_>> {
    let properties = declared.properties.iter();
    properties
        .flat_map(|property| {
            let scenarios = declared.scenarios(property).into_iter();
            scenarios.map(move |scenario| Search::of(declared, property, scenario))
        })
        .collect()
}

/// What to ask once a property broke in none of its scenarios: the same
/// with all that the contract lists at once. The numbers that match were
/// asked about so already.
pub(crate) fn together(declared: &Declared, broke: impl Fn(&str) -> bool) -> Vec<Search<'_>> {
    let scenarios: Vec<Scenario> = Scenario::of(&declared.world).collect();
    let mut faults = listed(declared);
    if scenarios.contains(&Scenario::ResendLate) && declared.world.resends_past_window() {
        faults.push(RESEND_LATE);
    }
    let second = if scenarios.contains(&Scenario::OtherTerminal) {
        "elsewhere"
    } else if scenarios.contains(&Scenario::SameAgain) {
        "after"
    } else {
        "never"
    };
    let properties = declared.properties.iter().filter(|property| {
        !matches!(property.keeps, Keeps::Matches { .. }) && !broke(&property.id)
    });
    properties
        .map(|property| Search {
            declared,
            property,
            scenario: None,
            faults: faults.clone(),
            seeks: faults.clone(),
            seen: faults.len().min(2),
            second,
            same_tx: declared.world.server.same_tx.is,
        })
        .collect()
}

/// Every fault a scenario of the contract is of, as the specification
/// names it.
fn listed(declared: &Declared) -> Vec<&'static str> {
    let faults = Fault::ALL.iter().filter(|(_, fault)| {
        Scenario::of(&declared.world).any(|scenario| scenario.fault() == Some(*fault))
    });
    faults.map(|(word, _)| *word).collect()
}

impl<'d> Search<'d> {
    fn of(declared: &'d Declared, property: &'d Property, scenario: Scenario) -> Self {
        let world = &declared.world;
        // What the first way to play it has go wrong.
        let plays = scenario.plays(world);
        let met = plays[0].sends.iter().filter_map(|send| match send.meets {
            Meets::Fault(fault) => Some(fault.word()),
            Meets::Nothing | Meets::Stop { .. } => None,
        });
        let mut faults: Vec<&'static str> = met.collect();
        let mut seeks = faults.clone();
        // How many there are of each does not go by what goes wrong, so
        // it is asked about with all of it.
        let all = matches!(property.keeps, Keeps::Matches { .. });
        if all {
            faults = listed(declared);
        }
        if scenario == Scenario::ResendLate && world.resends_past_window() {
            faults.push(RESEND_LATE);
            seeks = vec![RESEND_LATE];
        }
        Self {
            declared,
            property,
            scenario: Some(scenario),
            seen: seeks.len().min(1),
            faults,
            seeks,
            second: match scenario {
                Scenario::SameAgain => "after",
                Scenario::OtherTerminal => "elsewhere",
                _ => "never",
            },
            same_tx: !all || world.server.same_tx.is,
        }
    }

    /// The invariant of the specification that such a run breaks.
    pub fn invariant(&self, finds: Finds) -> &'static str {
        match (finds, self.property.keeps) {
            (Finds::Witness, _) => "noneSeen",
            (Finds::Break, Keeps::AtMostOnce) => "atMostOnce",
            (Finds::Break, Keeps::OnceAcknowledged) => "onceAcknowledged",
            (Finds::Break, Keeps::Matches { .. }) => "matches",
        }
    }

    /// What a run is looked for that breaks, by its name in the
    /// specification.
    pub fn sought(&self) -> &'static str {
        self.invariant(Finds::Break)
    }

    /// The property it asks about, by its id.
    pub fn property(&self) -> &str {
        &self.property.id
    }

    /// The scenario it asks about, if it is one alone.
    pub fn scenario(&self) -> Option<Scenario> {
        self.scenario
    }

    /// What it asks about, as a check names it: a property in a scenario,
    /// or a property alone. Its run is written as the trace of this name.
    pub fn target(&self) -> String {
        self.scenario.map_or_else(
            || self.property.id.clone(),
            |scenario| self.property.target(scenario),
        )
    }

    /// The scenario, in a sentence.
    pub fn says(&self) -> String {
        self.scenario.map_or_else(
            || "Everything the contract lists may happen at once".to_owned(),
            |scenario| scenario.name(self.declared),
        )
    }

    /// The contract's switches, as the specification takes them.
    fn switches(&self) -> String {
        let values = self.values();
        let switches = values[..5].iter();
        let switches = switches.map(|(name, value)| format!("{name}={value}"));
        switches.collect::<Vec<_>>().join(", ")
    }

    /// What each constant of the specification is in it, the contract's
    /// switches first.
    fn values(&self) -> [(&'static str, String); 10] {
        let world = &self.declared.world;
        let text = |word: &str| format!("\"{word}\"");
        let set = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| text(word)).collect();
            format!("Set({})", words.join(", "))
        };
        [
            ("TIMEOUT", world.client.timeout.is.millis.to_string()),
            ("WINDOW", world.server.window.is.millis.to_string()),
            (
                "MATCH_BY",
                text(word_of(&MatchBy::ALL, world.server.match_by.is)),
            ),
            ("WHEN", text(word_of(&When::ALL, world.server.when.is))),
            ("SAME_TX", self.same_tx.to_string()),
            ("RESENDS", self.resends().to_string()),
            ("SECOND", text(self.second)),
            ("FAULTS", set(&self.faults)),
            ("SEEKS", set(&self.seeks)),
            ("SEEN", self.seen.to_string()),
        ]
    }

    /// How many times one intent is sent again in it, at most.
    fn resends(&self) -> u32 {
        let world = &self.declared.world;
        if self.late_by_hand().is_some() {
            1
        } else if world.retries() {
            RESENDS
        } else {
            world.client.auto_retry.is.min(RESENDS)
        }
    }

    /// The files of the specification, each its name and its text, the
    /// one to run first.
    pub fn files(&self) -> [(&'static str, String); 2] {
        let values = self.values().map(|(name, value)| format!("{name}={value}"));
        let instance = format!(
            "module {} {{\n  import idempotent_retry({}).* from \"./idempotent_retry\"\n}}\n",
            INSTANCE.1,
            values.join(", "),
        );
        [(INSTANCE.0, instance), (LIBRARY.0, LIBRARY.1.to_owned())]
    }

    /// The tool a run of this very search says it was made with: another
    /// once what it asks, the contract's switches or the specification
    /// changed, so that a run made before is not taken for one of now.
    pub fn tool(&self) -> String {
        let [instance, library] = self.files().map(|(_, text)| text);
        let effects = self.declared.effects().iter();
        let ids: Vec<_> = effects.map(|effect| &effect.id).collect();
        let sum = json!([
            self.target(),
            instance,
            library,
            ids,
            self.declared.amounts(),
            self.property.stops_after(),
            self.late_by_hand(),
        ]);
        let sum = sha256(sum.to_string().as_bytes());
        format!("{TOOL} ({})", &sum[..8])
    }

    /// When the resend is to be sent, where the person never sends again
    /// so late that the server looks no more: the specification has every
    /// resend of those at once, and the time alone is ours to say.
    fn late_by_hand(&self) -> Option<u64> {
        let world = &self.declared.world;
        (self.scenario == Some(Scenario::ResendLate) && !world.resends_past_window())
            .then(|| world.latest_resend())
    }

    /// The run the simulator wrote as `itf`, as the text of a run of the
    /// contract `contract`.
    ///
    /// # Errors
    ///
    /// When `itf` is no run of the specification, or the contract's rules
    /// as Cox reads them do not agree with it.
    pub fn run(&self, contract: &str, finds: Finds, itf: &Itf) -> Result<String, String> {
        let events = self.events(itf)?;
        let tried = Tried::ASKED;
        let id = &self.property.id;
        let cause = match finds {
            Finds::Break => format!(
                "Found by trying up to {tried} of the contract's model: {id} does not hold."
            ),
            Finds::Witness => format!(
                "No run breaks {id} in {tried} of the contract's model. This run shows {}.",
                if self.scenario.is_some() {
                    "the scenario"
                } else {
                    "some of what may go wrong"
                }
            ),
        };
        let head = [
            ("title", text_of(&format!("{}, in the model", self.says()))),
            ("run_of", text_of(&contract)),
            (
                "about",
                text_of(&About {
                    source: Source::ModelCheck,
                    cause,
                    tool: self.tool(),
                }),
            ),
            ("time", text_of(&Time { unit: "ms" })),
        ];
        let head = head.map(|(key, said)| format!("  \"{key}\": {said},"));
        let events = events.iter().map(|event| format!("    {}", text_of(event)));
        let events: Vec<String> = events.collect();
        let text = format!(
            "{{\n{}\n  \"events\": [\n{}\n  ]\n}}\n",
            head.join("\n"),
            events.join(",\n")
        );
        self.agrees(finds, &text)?;
        Ok(text)
    }

    /// Reads the run `text` by the contract's rules and its property.
    fn agrees(&self, finds: Finds, text: &str) -> Result<(), String> {
        let run = Run::read(self.declared, text).map_err(|problems| problems.join("; "))?;
        let apart = |step: usize, why: &str| {
            Err(format!(
                "the specification and Cox's own rules of the pattern part at step {step} of a run \
                 for {}: {why}. This is a fault of Cox, and nothing of the contract",
                self.target()
            ))
        };
        for ruled in &run.ruled {
            if ruled.rule.is_none_or(|rule| rule.how != ruled.did) {
                return apart(
                    ruled.event + 1,
                    "one does the work, and the other gives the kept answer",
                );
            }
        }
        let broken = run
            .judged()
            .into_iter()
            .any(|(id, verdict)| id == self.property.id && verdict.is == Judged::NonConformant);
        if broken != (finds == Finds::Break) {
            return apart(run.events.len(), "they do not judge the property alike");
        }
        Ok(())
    }

    /// The steps of `itf` as the events of a run.
    fn events(&self, itf: &Itf) -> Result<Vec<Said>, String> {
        let mut events = Vec::new();
        let mut sent = 0;
        // How much later everything is than the specification has it.
        let mut later = 0;
        for (index, state) in itf.states.iter().enumerate() {
            let Int(clock) = variable(state, index, "clock")?;
            let is: Happened = variable(state, index, "event")?;
            let counts: Both = variable(state, index, "counts")?;
            let mut said = Said::default();
            let mut counted = false;
            (said.event, said.n) = match is {
                Happened::Start(_) => continue,
                Happened::Sent { n, intent } => {
                    sent += 1;
                    if sent == 2
                        && let Some(late) = self.late_by_hand()
                    {
                        later = late.saturating_sub(clock);
                    }
                    let other = (intent.0 != 1).then_some(intent);
                    said.intent = other;
                    said.from = other.filter(|_| self.second == "elsewhere");
                    ("sent", n)
                }
                Happened::RequestLost(n) => ("request_lost", n),
                Happened::RequestDoubled(n) => ("request_doubled", n),
                Happened::Handled { n, ran } => {
                    said.how = Some(if ran { "ran" } else { "kept" });
                    counted = true;
                    ("handled", n)
                }
                Happened::Stopped(n) => {
                    counted = true;
                    ("stopped", n)
                }
                Happened::AnswerLost { n, silent } => {
                    said.how = Some(if silent { "silent" } else { "closed" });
                    ("answer_lost", n)
                }
                Happened::AnswerRead(n) => ("answered", n),
                Happened::GaveUp(n) => ("gave_up", n),
            };
            said.at = Int(clock + later);
            if counted {
                let effects = self.declared.effects().iter().zip(self.declared.amounts());
                let effects = effects.enumerate().map(|(place, (effect, amount))| {
                    let Int(times) = if place < self.property.stops_after() {
                        counts.first
                    } else {
                        counts.rest
                    };
                    (effect.id.clone(), times * u64::from(amount))
                });
                said.counts = Some(effects.collect());
            }
            events.push(said);
        }
        Ok(events)
    }
}

/// The instance that `search` runs, written for a person to read.
pub(super) fn instance(search: &Search<'_>) -> String {
    let values = search.values();
    let values = values.map(|(name, value)| format!("    {name} = {value}"));
    format!(
        "module {} {{\n  import idempotent_retry(\n{}\n  ).* from \"./idempotent_retry\"\n}}\n",
        INSTANCE.1,
        values.join(",\n"),
    )
}

/// How many ways a model can go were tried: a search that finds nothing
/// says this much, and no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Tried {
    pub runs: u32,
    pub steps: usize,
}

impl Tried {
    /// What [`asks`] has Quint try.
    pub const ASKED: Self = Self {
        runs: RUNS,
        steps: STEPS,
    };

    pub fn says(&self) -> Phrase {
        Phrase::new(
            self.to_string(),
            format!(
                "{} 回試行・最大 {} 手順",
                told::grouped(self.runs),
                self.steps
            ),
        )
    }
}

impl Tried {
    /// Of a search of every state, which tries no number of runs: what
    /// is kept in its place, beside how many states there were.
    pub const EVERY_STATE: Self = Self { runs: 0, steps: 0 };

    /// What a search of all `states` states the model comes to says.
    pub fn every(states: u64) -> Phrase {
        Phrase::new(
            format!("all {states} distinct states"),
            format!("{} 状態を全探索", told::grouped(states)),
        )
    }
}

impl fmt::Display for Tried {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { runs, steps } = self;
        write!(f, "{runs} random runs of up to {steps} steps")
    }
}

/// A module to run, and the file it is in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Runs<'r> {
    pub file: &'r str,
    pub main: &'r str,
}

impl Runs<'static> {
    /// The instance of a contract of the pattern.
    pub const INSTANCE: Self = Self {
        file: INSTANCE.0,
        main: INSTANCE.1,
    };
}

/// How the simulator is asked: the arguments after its name, to look for
/// a run of up to `steps` steps of `of` that breaks one of `invariants`,
/// and to write what it found to `out`. Of several it stops at the first
/// that breaks, and prints which that is.
pub(crate) fn asks(of: Runs<'_>, invariants: &[&str], steps: usize, out: &str) -> Vec<String> {
    // Quint 0.35.0 takes `--invariants` once for each, and no list with
    // commas.
    let invariants: Vec<String> = match invariants {
        [one] => vec![format!("--invariant={one}")],
        several => (several.iter())
            .map(|one| format!("--invariants={one}"))
            .collect(),
    };
    let before = [
        "run".to_owned(),
        of.file.to_owned(),
        format!("--main={}", of.main),
    ];
    let after = [
        "--seed=1".to_owned(),
        format!("--max-samples={RUNS}"),
        format!("--max-steps={steps}"),
        // The other backend is a program Quint downloads.
        "--backend=typescript".to_owned(),
        "--verbosity=1".to_owned(),
        // The action of each step, and what it picked, beside the state.
        "--mbt".to_owned(),
        format!("--out-itf={out}"),
    ];
    before.into_iter().chain(invariants).chain(after).collect()
}

/// Whether `tool`, as a run says it, is the model.
pub(crate) fn made(tool: &str) -> bool {
    tool.starts_with(TOOL)
}

/// What Quint's own variables of a run start with, which `--mbt` adds:
/// they are no variables of the specification.
const OF_QUINT: &str = "mbt::";
/// The variable Quint writes the action taken into.
const ACTION: &str = "mbt::actionTaken";
/// The variable Quint writes what an action picked into, each by its
/// name: `Some` of what one picked, and `None` of one it did not reach.
const PICKS: &str = "mbt::nondetPicks";
/// What of `#meta` says when a run was written, and nothing of the run:
/// the same run written again differs in these alone.
const WHEN: [&str; 2] = ["description", "timestamp"];

/// A run as the simulator writes it.
#[derive(Debug)]
pub(crate) struct Itf {
    meta: Meta,
    states: Vec<Map<String, Value>>,
    /// All it says, to keep as it is.
    whole: Value,
}

/// What of a run is read.
#[derive(Deserialize)]
struct Read {
    #[serde(rename = "#meta")]
    meta: Meta,
    states: Vec<Map<String, Value>>,
}

/// A step of a run: the action taken, and what it changed. The first is
/// of the first state, which Quint's `init` makes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// As the specification names it. Empty where Quint names none, as
    /// of an action that is an `any { … }` itself.
    pub action: String,
    /// What the action picked, each by its name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub picks: BTreeMap<String, String>,
    /// The variables it gave another value, as the specification writes
    /// them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changes: BTreeMap<String, String>,
    /// Every variable after it, where what found the run keeps them all:
    /// a run of a search of every state, which a page opens in full.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub state: BTreeMap<String, String>,
}

impl Step {
    /// Whether the simulator named the action, so that a replay of the
    /// run can tell what to do in the code.
    pub fn is_named(&self) -> bool {
        !self.action.is_empty()
    }
}

/// The action as it is called: `seat(t = 2)`, and `(unnamed)` in the
/// place of a name Quint did not give.
impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_named() {
            &self.action
        } else {
            "(unnamed)"
        })?;
        if self.picks.is_empty() {
            return Ok(());
        }
        let picks = self.picks.iter();
        let picks: Vec<String> = picks.map(|(name, is)| format!("{name} = {is}")).collect();
        write!(f, "({})", picks.join(", "))
    }
}

#[derive(Debug, Deserialize)]
struct Meta {
    status: Status,
}

/// What the simulator says of the run it wrote.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    /// The run breaks the invariant.
    Violation,
    /// It found none that does, and wrote another.
    Ok,
}

/// What happened in a step, as the specification's `event` says it.
#[derive(Debug, Deserialize)]
#[serde(tag = "tag", content = "value")]
enum Happened {
    Start(IgnoredAny),
    Sent { n: Int, intent: Int },
    RequestLost(Int),
    RequestDoubled(Int),
    Handled { n: Int, ran: bool },
    Stopped(Int),
    AnswerLost { n: Int, silent: bool },
    AnswerRead(Int),
    GaveUp(Int),
}

/// What the specification counts: the first of what a request makes,
/// which a server that stops in between wrote, and the rest, which it did
/// not.
#[derive(Clone, Copy, Debug, Deserialize)]
struct Both {
    first: Int,
    rest: Int,
}

/// An integer, as ITF writes one: `{"#bigint": "10"}`, or a number.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(try_from = "Value")]
struct Int(u64);

impl TryFrom<Value> for Int {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        let int = value
            .get("#bigint")
            .map_or_else(|| value.as_u64(), |digits| digits.as_str()?.parse().ok());
        int.map(Self).ok_or_else(|| format!("{value} is no count"))
    }
}

/// What a run's file says before its events.
#[derive(Serialize)]
struct About {
    source: Source,
    cause: String,
    tool: String,
}

#[derive(Serialize)]
struct Time {
    unit: &'static str,
}

/// `said` as its file says it, its keys in the order they are declared.
fn text_of(said: &impl Serialize) -> String {
    serde_json::to_string(said).unwrap_or_default()
}

/// An event of a run, as its file says it.
#[derive(Default, Serialize)]
struct Said {
    at: Int,
    event: &'static str,
    n: Int,
    #[serde(skip_serializing_if = "Option::is_none")]
    intent: Option<Int>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Int>,
    #[serde(skip_serializing_if = "Option::is_none")]
    how: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts: Option<BTreeMap<String, u64>>,
}

impl Itf {
    /// Reads what the simulator wrote.
    ///
    /// # Errors
    ///
    /// When it is no ITF with a status.
    pub fn read(text: &str) -> Result<Self, String> {
        let whole: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let Read { meta, states } = Read::deserialize(&whole).map_err(|error| error.to_string())?;
        Ok(Self {
            meta,
            states,
            whole,
        })
    }

    /// The run as a file keeps it: all the simulator wrote but when it
    /// did, so that the same run found again is the same text.
    pub fn kept(&self) -> String {
        let mut whole = self.whole.clone();
        if let Some(meta) = whole.get_mut("#meta").and_then(Value::as_object_mut) {
            for when in WHEN {
                meta.remove(when);
            }
        }
        format!("{whole:#}\n")
    }

    /// Whether it is a run that breaks the invariant.
    pub fn breaks(&self) -> bool {
        self.meta.status == Status::Violation
    }

    /// The steps of the run: of each state, the action that made it, and
    /// the variables it gives another value than the state before it.
    pub fn walk(&self) -> Vec<Step> {
        let mut before: BTreeMap<String, String> = BTreeMap::new();
        let states = self.states.iter().map(|state| {
            let vars = state.iter();
            let vars =
                vars.filter(|(name, _)| !name.starts_with('#') && !name.starts_with(OF_QUINT));
            let now: BTreeMap<String, String> = vars
                .map(|(name, value)| {
                    let name = name.rsplit("::").next().unwrap_or(name);
                    (name.to_owned(), quint(value))
                })
                .collect();
            let changes = now
                .iter()
                .filter(|(name, value)| before.get(*name) != Some(value));
            let changes = changes.map(|(name, value)| (name.clone(), value.clone()));
            let changes = changes.collect();
            before = now;
            Step {
                action: (state.get(ACTION).and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned(),
                picks: picked(state),
                changes,
                state: BTreeMap::new(),
            }
        });
        states.collect()
    }

    /// How many steps it has after the first state.
    pub fn steps(&self) -> usize {
        self.states.len().saturating_sub(1)
    }
}

/// What the action that made `state` picked, each by its name.
fn picked(state: &Map<String, Value>) -> BTreeMap<String, String> {
    let picks = state.get(PICKS).and_then(Value::as_object);
    let picks = picks.into_iter().flatten().filter_map(|(name, pick)| {
        let picked = match pick.get("tag").and_then(Value::as_str) {
            Some("None") => return None,
            Some("Some") => pick.get("value")?,
            _ => pick,
        };
        Some((name.clone(), quint(picked)))
    });
    picks.collect()
}

/// `value`, as ITF writes it, in Quint.
fn quint(value: &Value) -> String {
    let all = |values: &[Value]| values.iter().map(quint).collect::<Vec<_>>().join(", ");
    match value {
        Value::Array(values) => format!("[{}]", all(values)),
        Value::Object(fields) => {
            let only = |key: &str| fields.get(key).filter(|_| fields.len() == 1);
            if let Some(Value::String(digits)) = only("#bigint") {
                return digits.clone();
            }
            if let Some(Value::Array(values)) = only("#set") {
                return format!("Set({})", all(values));
            }
            if let Some(Value::Array(values)) = only("#tup") {
                return format!("({})", all(values));
            }
            if let Some(Value::Array(pairs)) = only("#map") {
                let pairs = pairs
                    .iter()
                    .map(|pair| match pair.as_array().map(Vec::as_slice) {
                        Some([key, value]) => format!("{} -> {}", quint(key), quint(value)),
                        _ => quint(pair),
                    });
                return format!("Map({})", pairs.collect::<Vec<_>>().join(", "));
            }
            if let (2, Some(Value::String(tag)), Some(value)) =
                (fields.len(), fields.get("tag"), fields.get("value"))
            {
                let empty = value
                    .get("#tup")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty);
                return if empty {
                    tag.clone()
                } else {
                    format!("{tag}({})", quint(value))
                };
            }
            let fields = fields
                .iter()
                .map(|(name, value)| format!("{name}: {}", quint(value)));
            format!("{{ {} }}", fields.collect::<Vec<_>>().join(", "))
        }
        other => other.to_string(),
    }
}

/// The variable `name` of the specification in `state`, the state
/// `index`: an instance's variables are named after it.
fn variable<T: DeserializeOwned>(
    state: &Map<String, Value>,
    index: usize,
    name: &str,
) -> Result<T, String> {
    let ends = format!("::{name}");
    let value = state.iter().find(|(var, _)| var.ends_with(&ends));
    let (_, value) = value.ok_or_else(|| format!("states[{index}] has no `{name}`"))?;
    T::deserialize(value).map_err(|error| format!("states[{index}].{name}: {error}"))
}
