//! The model of the pattern, in Quint: what Cox has a simulator try for
//! a contract, and a run it found read back as a run of the pattern.
//! The model is made from the contract alone, so what it finds is of the
//! contract, never of the code: that with this fault, a server that does
//! what the contract says does the work twice, or that some of the ways
//! the two sides can go were tried, and none did.
//!
//! Nothing is run here: these are the texts of one, and what comes back.

use std::collections::BTreeMap;

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::declared::{Declared, Fault};
use super::drawn::Words;
use super::run::Wrong;
use crate::trace::{Source, sha256};

/// The specification every contract is an instance of.
pub(super) const LIBRARY: (&str, &str) =
    ("idempotent_retry.qnt", include_str!("idempotent_retry.qnt"));
/// The file of the instance, and its module.
const INSTANCE: (&str, &str) = ("contract.qnt", "contract");

/// How many random runs are tried, and how long each may be.
const RUNS: u32 = 10_000;
pub(crate) const STEPS: usize = 20;
/// How many times the client sends again, at most.
const RESENDS: u32 = 2;

/// What every fault of a contract together is called, where one is named.
pub(crate) const ALL: &str = "all";

/// What comes between a contract's name and a fault's in the name of a
/// trace the model made.
pub(crate) const MODEL: &str = "-model-";

/// What the tool of a run the model made is called, before what tells
/// which model.
const TOOL: &str = "Cox's model of idempotent-retry";

/// One question to the model: which faults may happen, and which of them
/// a run that shows no break is to show.
#[derive(Debug)]
pub(crate) struct Search<'d> {
    declared: &'d Declared,
    /// The fault it is about; none for every fault of the contract
    /// together.
    about: Option<Fault>,
    faults: Vec<Fault>,
    seeks: Vec<Fault>,
    /// How many of `seeks` one run is to show.
    seen: usize,
}

/// What a run of the model is looked for as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finds {
    /// The server did the work more than once.
    Break,
    /// The fault happened, and the client was answered in the end: the
    /// run to show when there is no break.
    Witness,
}

impl Finds {
    /// The invariant of the specification that such a run breaks.
    pub fn invariant(self) -> &'static str {
        match self {
            Self::Break => "ranOnce",
            Self::Witness => "noneSeen",
        }
    }
}

/// What to ask of the model of `declared`: each fault it lists, alone.
pub(crate) fn searches(declared: &Declared) -> Vec<Search<'_>> {
    let alone = |fault: &Fault| {
        let mut faults = vec![*fault];
        // Nothing is handled late unless the client missed an answer
        // before: the least that makes it do so comes along.
        if *fault == Fault::ResendLate {
            let missed = [
                Fault::AnswerLostClosed,
                Fault::AnswerLostSilent,
                Fault::RequestLate,
            ];
            faults.extend(missed.into_iter().find(|missed| declared.lists(*missed)));
        }
        Search {
            declared,
            about: Some(*fault),
            faults,
            seeks: vec![*fault],
            seen: 1,
        }
    };
    declared.faults.iter().map(alone).collect()
}

/// What to ask once no fault broke alone: every one together, if there
/// are several.
pub(crate) fn together(declared: &Declared) -> Option<Search<'_>> {
    (declared.faults.len() > 1).then(|| Search {
        declared,
        about: None,
        faults: declared.faults.clone(),
        seeks: declared.faults.clone(),
        seen: 2,
    })
}

impl Search<'_> {
    /// What the search is called, as a contract lists the fault.
    pub fn word(&self) -> &'static str {
        self.about.map_or(ALL, Fault::word)
    }

    /// What went wrong in a run in which all it lets happen did.
    pub fn wrong(&self) -> Wrong {
        let mut faults = self.faults.clone();
        faults.sort_unstable();
        Wrong {
            faults,
            untold: Vec::new(),
        }
    }

    /// Whether what it lets happen is what went `wrong` in a run.
    pub fn allows(&self, wrong: &Wrong) -> bool {
        self.wrong() == *wrong
    }

    /// The invariant that the code survives the fault it is about; none
    /// of every fault together.
    pub fn survived(&self) -> Option<String> {
        self.about.map(Fault::survived)
    }

    /// The trace its run is written as, of the contract `contract`.
    pub fn trace(&self, contract: &str) -> String {
        format!("{contract}{MODEL}{}", self.word().replace('_', "-"))
    }

    /// The files of the specification, each its name and its text, the
    /// one to run first.
    pub fn files(&self) -> [(&'static str, String); 2] {
        let declared = self.declared;
        let set = |faults: &[Fault]| {
            let words: Vec<String> = faults.iter().map(|f| format!("\"{}\"", f.word())).collect();
            format!("Set({})", words.join(", "))
        };
        let instance = format!(
            "module {} {{\n  import idempotent_retry(GIVES_UP={}, KEEPS={}, REPLAYS=\"{}\", \
             RESENDS={RESENDS}, FAULTS={}, SEEKS={}, SEEN={}).* from \"./idempotent_retry\"\n}}\n",
            INSTANCE.1,
            declared.client.gives_up.millis,
            declared.server.keeps.millis,
            declared.server.replays.word(),
            set(&self.faults),
            set(&self.seeks),
            self.seen,
        );
        [(INSTANCE.0, instance), (LIBRARY.0, LIBRARY.1.to_owned())]
    }

    /// The tool a run of this very search says it was made with: another
    /// once the contract's numbers, its faults or the specification
    /// changed, so that a run made before is not taken for one of now.
    pub fn tool(&self) -> String {
        let [instance, library] = self.files().map(|(_, text)| text);
        let effects = self.declared.effects.all();
        let times: Vec<_> = effects.map(|effect| (&effect.id, effect.times)).collect();
        let sum = sha256(json!([instance, library, times]).to_string().as_bytes());
        format!("{TOOL} ({})", &sum[..8])
    }

    /// The run the simulator wrote as `itf`, as the text of a run of the
    /// contract `contract`.
    ///
    /// # Errors
    ///
    /// When `itf` is no run of the specification.
    pub fn run(&self, contract: &str, finds: Finds, itf: &Itf) -> Result<String, String> {
        let events = itf.events(self.declared)?;
        let words = Words::of(self.declared);
        let happens = self.about.map_or_else(
            || "Every fault of the contract may happen".to_owned(),
            |fault| words.happens(fault).trim_end_matches('.').to_owned(),
        );
        let tried = tried();
        let mut cause = match finds {
            Finds::Break => format!("Found by trying up to {tried} of the contract's model."),
            Finds::Witness => format!(
                "No run does the work more than once in {tried} of the contract's model. This \
                 run shows {}.",
                if self.about.is_some() {
                    "the fault"
                } else {
                    "two of the faults"
                }
            ),
        };
        if finds == Finds::Witness
            && let Some(granted) = leaves_out(self.declared)
        {
            cause.push_str(" In the model: ");
            cause.push_str(&granted);
        }
        let head = [
            ("title", text_of(&format!("{happens}, in the model"))),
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
        Ok(format!(
            "{{\n{}\n  \"events\": [\n{}\n  ]\n}}\n",
            head.join("\n"),
            events.join(",\n")
        ))
    }
}

/// What the model of `declared` leaves out of every run, if the contract
/// does not have it tried: a search for another fault finds no break
/// that needs it.
pub(crate) fn leaves_out(declared: &Declared) -> Option<String> {
    let late = Fault::ResendLate;
    (!declared.lists(late)).then(|| Words::of(declared).never_happens(late, declared.sends_kept()))
}

/// How many ways the two sides can go were tried, in words: a search
/// that finds nothing says this much, and no more.
pub(crate) fn tried() -> String {
    format!("{RUNS} random runs of up to {STEPS} steps")
}

/// How the simulator is asked: the arguments after its name, to look for
/// `finds` in runs of up to `steps` steps, and to write what it found to
/// `out`.
pub(crate) fn asks(finds: Finds, steps: usize, out: &str) -> Vec<String> {
    [
        "run".to_owned(),
        INSTANCE.0.to_owned(),
        format!("--main={}", INSTANCE.1),
        format!("--invariant={}", finds.invariant()),
        "--seed=1".to_owned(),
        format!("--max-samples={RUNS}"),
        format!("--max-steps={steps}"),
        // The other backend is a program Quint downloads.
        "--backend=typescript".to_owned(),
        "--verbosity=1".to_owned(),
        format!("--out-itf={out}"),
    ]
    .into()
}

/// Whether `tool`, as a run says it, is the model.
pub(crate) fn made(tool: &str) -> bool {
    tool.starts_with(TOOL)
}

/// A run as the simulator writes it.
#[derive(Debug, Deserialize)]
pub(crate) struct Itf {
    #[serde(rename = "#meta")]
    meta: Meta,
    states: Vec<Map<String, Value>>,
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
    Sent(Int),
    RequestLost(Int),
    RequestDoubled(Int),
    Handled { n: Int, ran: bool },
    AnswerLost { n: Int, silent: bool },
    AnswerRead(Int),
    GaveUp(Int),
}

/// An integer, as ITF writes one: `{"#bigint": "10"}`, or a number.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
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
#[derive(Serialize)]
struct Said {
    at: Int,
    event: &'static str,
    n: Int,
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
        serde_json::from_str(text).map_err(|error| error.to_string())
    }

    /// Whether it is a run that breaks the invariant.
    pub fn breaks(&self) -> bool {
        self.meta.status == Status::Violation
    }

    /// How many steps it has after the first state.
    pub fn steps(&self) -> usize {
        self.states.len().saturating_sub(1)
    }

    /// Its steps as the events of a run of `declared`.
    fn events(&self, declared: &Declared) -> Result<Vec<Said>, String> {
        let mut events = Vec::new();
        for (index, state) in self.states.iter().enumerate() {
            let (event, n, how) = match variable(state, index, "event")? {
                Happened::Start(_) => continue,
                Happened::Sent(n) => ("sent", n, None),
                Happened::RequestLost(n) => ("request_lost", n, None),
                Happened::RequestDoubled(n) => ("request_doubled", n, None),
                Happened::Handled { n, ran } => {
                    ("handled", n, Some(if ran { "ran" } else { "kept" }))
                }
                Happened::AnswerLost { n, silent } => {
                    let how = if silent { "silent" } else { "closed" };
                    ("answer_lost", n, Some(how))
                }
                Happened::AnswerRead(n) => ("answered", n, None),
                Happened::GaveUp(n) => ("gave_up", n, None),
            };
            let Int(runs) = variable(state, index, "runs")?;
            let made = |times: u32| runs * u64::from(times);
            let effects = declared.effects.all();
            events.push(Said {
                at: variable(state, index, "clock")?,
                event,
                n,
                how,
                counts: (event == "handled").then(|| {
                    effects
                        .map(|effect| (effect.id.clone(), made(effect.times)))
                        .collect()
                }),
            });
        }
        Ok(events)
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

#[cfg(test)]
mod tests {
    use super::super::declared::read;
    use super::super::run::Run;
    use super::*;
    use crate::trace::Judged;

    const PLACE_ORDER: &str = include_str!("../fixtures/place-order.json");
    /// Runs Quint 0.35.0 wrote of the specification: one that breaks
    /// `ranOnce` with the silent loss of an answer, and one that breaks
    /// `noneSeen` with a request lost and delivered twice, and an answer
    /// lost, for a server that replays any answer it keeps.
    const BROKEN: &str = include_str!("../fixtures/broken.itf.json");
    const ANSWERED: &str = include_str!("../fixtures/answered.itf.json");

    /// The contract, with another server's rule and other faults.
    fn declared(replays: &str, faults: &[&str]) -> Declared {
        let mut said: Value = serde_json::from_str(PLACE_ORDER).unwrap();
        said["server"]["replays"] = json!(replays);
        said["faults"] = json!(faults);
        read(&said.to_string()).unwrap()
    }

    fn all() -> Vec<&'static str> {
        Fault::ALL.iter().map(|(word, _)| *word).collect()
    }

    /// The moments of the run `text`, each its time and its event, with
    /// how it went.
    fn events(text: &str) -> Vec<String> {
        let run: Value = serde_json::from_str(text).unwrap();
        let events = run["events"].as_array().unwrap().iter();
        events
            .map(|event| {
                let how = event["how"].as_str().unwrap_or("-");
                let (at, word) = (&event["at"], event["event"].as_str().unwrap());
                format!("{at} {word} {} {how} {}", event["n"], event["counts"])
            })
            .collect()
    }

    #[test]
    fn each_fault_is_asked_of_alone_and_then_all_of_them() {
        let declared = declared("any", &all());
        let asked: Vec<(&str, Vec<&str>)> = searches(&declared)
            .iter()
            .chain(&together(&declared))
            .map(|search| {
                let words = search.faults.iter().map(|fault| fault.word());
                (search.word(), words.collect())
            })
            .collect();
        assert_eq!(
            asked,
            [
                ("request_lost", vec!["request_lost"]),
                ("answer_lost_closed", vec!["answer_lost_closed"]),
                ("answer_lost_silent", vec!["answer_lost_silent"]),
                ("request_late", vec!["request_late"]),
                ("request_twice", vec!["request_twice"]),
                // A client that misses nothing sends nothing again.
                ("resend_late", vec!["resend_late", "answer_lost_closed"]),
                ("all", all()),
            ]
        );
        let one = self::declared("any", &["request_lost"]);
        assert!(together(&one).is_none(), "all of one fault is that fault");
    }

    #[test]
    fn the_specification_is_given_the_numbers_of_the_contract() {
        let declared = declared("undelivered", &["request_lost", "answer_lost_silent"]);
        let search = &searches(&declared)[1];
        let [(name, instance), (library, text)] = search.files();
        assert_eq!((name, library), ("contract.qnt", "idempotent_retry.qnt"));
        assert_eq!(
            instance,
            "module contract {\n  import idempotent_retry(GIVES_UP=10000, KEEPS=30000, \
             REPLAYS=\"undelivered\", RESENDS=2, FAULTS=Set(\"answer_lost_silent\"), \
             SEEKS=Set(\"answer_lost_silent\"), SEEN=1).* from \"./idempotent_retry\"\n}\n"
        );
        // The names the two files share.
        for name in [
            "module idempotent_retry {",
            "val ranOnce =",
            "val noneSeen =",
        ] {
            assert!(text.contains(name), "{name}");
        }
        for fault in all() {
            assert!(text.contains(&format!("\"{fault}\"")), "{fault}");
        }
    }

    #[test]
    fn a_run_of_the_model_reads_as_a_run_of_the_pattern() {
        let declared = declared("undelivered", &["answer_lost_silent"]);
        let search = &searches(&declared)[0];
        let itf = Itf::read(BROKEN).unwrap();
        assert!(itf.breaks());
        let text = search.run("place-order", Finds::Break, &itf).unwrap();
        assert_eq!(
            events(&text),
            [
                "0 sent 1 - null",
                r#"1 handled 1 ran {"order":1,"receipt":1}"#,
                "2 answer_lost 1 silent null",
                "10000 gave_up 1 - null",
                "10000 sent 2 - null",
                r#"10001 handled 2 ran {"order":2,"receipt":2}"#,
            ]
        );
        let run = Run::read(&declared, &text).unwrap();
        assert_eq!(
            run.verdict().map(|verdict| verdict.is),
            Some(Judged::NonConformant)
        );

        let declared = self::declared(
            "any",
            &["request_lost", "answer_lost_closed", "request_twice"],
        );
        let search = together(&declared).unwrap();
        let itf = Itf::read(ANSWERED).unwrap();
        let text = search.run("place-order", Finds::Witness, &itf).unwrap();
        assert_eq!(
            events(&text),
            [
                "0 sent 1 - null",
                "1 request_doubled 1 - null",
                "2 request_lost 1 - null",
                "3 request_lost 1 - null",
                "10000 gave_up 1 - null",
                "10000 sent 2 - null",
                r#"10001 handled 2 ran {"order":1,"receipt":1}"#,
                "10002 answer_lost 2 closed null",
                "20000 gave_up 2 - null",
                "20000 sent 3 - null",
                r#"20001 handled 3 kept {"order":1,"receipt":1}"#,
                "20002 answered 3 - null",
            ]
        );
        let run = Run::read(&declared, &text).unwrap();
        assert_eq!(
            run.verdict().map(|verdict| verdict.is),
            Some(Judged::Conformant)
        );
    }

    #[test]
    fn a_run_says_what_was_tried_and_never_that_it_is_proved() {
        let declared = declared("undelivered", &["answer_lost_silent"]);
        let search = &searches(&declared)[0];
        let itf = Itf::read(BROKEN).unwrap();
        let about = |finds| -> Value {
            let text = search.run("place-order", finds, &itf).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()["about"].clone()
        };
        assert_eq!(
            about(Finds::Break)["cause"],
            "Found by trying up to 10000 random runs of up to 20 steps of the contract's model."
        );
        assert_eq!(
            about(Finds::Witness)["cause"],
            "No run does the work more than once in 10000 random runs of up to 20 steps of the \
             contract's model. This run shows the fault. In the model: Every resend, and every \
             request that comes late or twice, is handled within 30 s of the first run: with a \
             give-up of 10 s, that is the first 3 sends."
        );
        let tool = about(Finds::Break)["tool"].as_str().unwrap().to_owned();
        assert!(made(&tool) && tool == search.tool(), "{tool}");
    }

    #[test]
    fn a_run_is_of_the_contract_as_it_was_when_it_was_made() {
        let tool = |replays, faults: &[&str]| searches(&declared(replays, faults))[0].tool();
        let before = tool("undelivered", &["answer_lost_silent"]);
        assert_ne!(tool("any", &["answer_lost_silent"]), before);
        // What another fault is listed beside it changes nothing of it.
        assert_eq!(
            tool("undelivered", &["answer_lost_silent", "request_lost"]),
            before
        );
        let mut twice: Value = serde_json::from_str(PLACE_ORDER).unwrap();
        twice["faults"] = json!(["answer_lost_silent"]);
        twice["effects"][1]["times"] = json!(2);
        let twice = read(&twice.to_string()).unwrap();
        assert_ne!(searches(&twice)[0].tool(), before);
    }

    #[test]
    fn what_is_no_run_of_the_specification_is_refused_with_its_place() {
        let declared = declared("any", &["request_lost"]);
        let search = &searches(&declared)[0];
        let run = |itf: &str| {
            let itf = Itf::read(itf)?;
            search.run("place-order", Finds::Break, &itf)
        };
        assert!(run("{}").unwrap_err().contains("#meta"));
        assert_eq!(
            run(&BROKEN.replace("::clock", "::time")).unwrap_err(),
            "states[1] has no `clock`"
        );
        assert!(
            run(&BROKEN.replace("\"AnswerLost\"", "\"Vanished\""))
                .unwrap_err()
                .starts_with("states[3].event: unknown variant `Vanished`")
        );
    }
}
