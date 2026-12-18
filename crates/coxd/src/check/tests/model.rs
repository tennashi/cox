//! The model of a pattern's contract and its test helper, from their
//! doors: what they write, what they leave, and what they answer. The
//! simulator is played here by the runs Quint wrote, but for the last
//! test, which runs Quint.

use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::check::model::{Quint, Simulates, Start, named, tried_by, vals_by};
use crate::contract::ValRan;
use crate::testing::{TempDir, program};

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");
/// Runs Quint wrote: of 6 steps, the work done twice; of 7, the answer
/// lost, and the kept one given again and read.
const SILENT: &str = include_str!("../../pattern/fixtures/silent.itf.json");
const CLOSED: &str = include_str!("../../pattern/fixtures/closed.itf.json");

const BREAKS: &str = "contracts/place-order/model/no-duplicate-order.answer-lost-silent.json";
const HOLDS: &str = "contracts/place-order/model/no-duplicate-order.answer-lost-closed.json";

/// The trace of [`BREAKS`], as `show_trace` takes it.
const NAMED: &str = "place-order/model/no-duplicate-order.answer-lost-silent";

/// The contract with one property, tried in the two scenarios of
/// `faults` that Quint's runs are of, and in the one with none.
fn contract(faults: &[&str]) -> String {
    let mut said: Value = serde_json::from_str(PLACE_ORDER).unwrap();
    let invariants = said["invariants"].as_array_mut().unwrap();
    invariants.truncate(1);
    said["world"]["network"]["faults"] = json!(faults);
    // Nobody sends again so late that the answer is looked for no more.
    let manual = json!({ "is": "manual", "within": "15s" });
    said["world"]["person"]["retry_on_error"] = manual;
    said["grounding"]["real"] = json!([]);
    said.to_string()
}

const BOTH: [&str; 2] = ["answer_lost_closed", "answer_lost_silent"];

fn project(faults: &[&str]) -> Project {
    Project::with(&[("contracts/place-order/contract.json", &contract(faults))])
}

/// A simulator that finds the break of the silent loss, and a run to show
/// of the closed one, in as few steps as the run Quint wrote has. Of any
/// other scenario it finds neither.
fn plays(within: &Path, args: &[String]) -> std::io::Result<String> {
    let told = |option: &str| {
        let told = args.iter().find_map(|arg| arg.strip_prefix(option));
        told.unwrap().to_owned()
    };
    let target = within.file_name().unwrap().to_str().unwrap();
    let (run, steps) = match (told("--invariant=").as_str(), target) {
        ("atMostOnce", "no-duplicate-order.answer-lost-silent") => (SILENT, 6),
        ("noneSeen", "no-duplicate-order.answer-lost-closed") => (CLOSED, 7),
        _ => (CLOSED, usize::MAX),
    };
    let run = if told("--max-steps=").parse::<usize>().unwrap() < steps {
        CLOSED.replace("\"violation\"", "\"ok\"")
    } else {
        run.to_owned()
    };
    std::fs::write(within.join(told("--out-itf=")), run)?;
    Ok(String::new())
}

impl Project {
    fn modelled(&self, simulates: &Simulates<'_>) -> Result<Modelled, Refused> {
        let project = crate::named::Project::of(&self.0);
        tried_by(&project, &named(&project, "place-order")?, simulates)
    }

    /// The files that are not as they were `before`.
    fn since(&self, before: &[(String, Vec<u8>, std::time::SystemTime)]) -> Vec<String> {
        let now = self.files().into_iter();
        now.filter(|file| !before.contains(file))
            .map(|(name, ..)| name)
            .collect()
    }
}

#[test]
fn a_run_of_each_property_in_each_scenario_is_written_as_a_trace_and_nothing_else() {
    let project = project(&BOTH);
    let before = project.files();
    let modelled = project.modelled(&plays).unwrap();

    assert_eq!(modelled.shows(), Some(NAMED));
    assert_eq!(
        modelled.to_string(),
        "\
the model of the contract place-order:
  no-duplicate-order.normal              no break found in 10000 random runs of up to 20 steps, and no run in which it happened and was answered
  no-duplicate-order.answer-lost-closed  no break found in 10000 random runs of up to 20 steps: place-order/model/no-duplicate-order.answer-lost-closed
  no-duplicate-order.answer-lost-silent  breaks: place-order/model/no-duplicate-order.answer-lost-silent
  no-duplicate-order.resend-late         no break found in 10000 random runs of up to 20 steps, and no run in which it happened and was answered
wrote contracts/place-order/model/no-duplicate-order.answer-lost-closed.json
wrote contracts/place-order/model/no-duplicate-order.answer-lost-silent.json
The model is made from the contract alone and shows nothing of the code, so no evidence was written.
"
    );
    assert_eq!(project.since(&before), [HOLDS, BREAKS]);

    let again = project.modelled(&plays).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
}

#[test]
fn everything_at_once_is_tried_of_a_property_that_broke_in_no_scenario() {
    let asked = |project: &Project| {
        let asked = Mutex::new(Vec::new());
        let modelled = project
            .modelled(&|within, args| {
                let target = within.file_name().unwrap().to_str().unwrap().to_owned();
                asked.lock().unwrap().push(target);
                plays(within, args)
            })
            .unwrap();
        let asked = asked.into_inner().unwrap();
        (
            asked.iter().any(|target| target == "no-duplicate-order"),
            modelled,
        )
    };
    let project = project(&["answer_lost_closed"]);
    let (together, modelled) = asked(&project);
    assert!(together);
    assert_eq!(modelled.shows(), None);
    assert!(
        modelled
            .to_string()
            .contains("\n  no-duplicate-order                     no break found in "),
        "{modelled}"
    );

    project.write("contracts/place-order/contract.json", &contract(&BOTH));
    assert!(!asked(&project).0, "one scenario alone broke it");

    // What an earlier contract left, and its check, are taken away; what
    // Cox did not write is not.
    project.checked(&of(NAMED));
    let check = BREAKS.replace(".json", ".check.json");
    assert!(project.0.join(&check).is_file());
    project.write("contracts/place-order/model/mine.json", TRACE);
    project.write(
        "contracts/place-order/contract.json",
        &contract(&["answer_lost_closed"]),
    );
    let (_, modelled) = asked(&project);
    for gone in [BREAKS, &check] {
        assert!(
            modelled.to_string().contains(&format!(
                "\ndeleted {gone}: an earlier run of the model made it, and this one did not\n"
            )),
            "{modelled}"
        );
        assert!(!project.0.join(gone).exists());
    }
    assert_eq!(project.text("contracts/place-order/model/mine.json"), TRACE);
}

#[test]
fn a_trace_the_model_did_not_write_is_not_written_over() {
    let project = project(&BOTH);
    for (file, text) in [
        (BREAKS, TRACE),
        (
            "contracts/place-order/model/no-duplicate-order.itf.json",
            RETRY,
        ),
    ] {
        project.write(file, text);
        let before = project.files();
        let asked = Mutex::new(0);
        let refused = project
            .modelled(&|_, _| {
                *asked.lock().unwrap() += 1;
                Ok(String::new())
            })
            .unwrap_err();
        assert!(
            matches!(&refused, Refused::InTheWay { file: in_the_way, .. } if in_the_way == file),
            "{refused}"
        );
        assert_eq!(*asked.lock().unwrap(), 0, "it is told before Quint is run");
        assert_eq!(
            (project.files(), project.text(file).as_str()),
            (before, text)
        );
        std::fs::remove_file(project.0.join(file)).unwrap();
    }
}

#[test]
fn a_simulator_that_fails_writes_nothing_and_says_what_it_printed() {
    let project = project(&BOTH);
    let before = project.files();
    let refused = project.modelled(&|within, args| {
        if within.ends_with("no-duplicate-order.normal") {
            Ok("quint ended with exit status: 1:\nerror: parsing failed".to_owned())
        } else {
            plays(within, args)
        }
    });
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the model was not tried: quint ended with exit status: 1:\nerror: parsing failed"
    );
    assert_eq!(project.files(), before);
}

/// The specification and Cox's own rules of the pattern say the same
/// twice: a run on which they part is shown to nobody as the contract's.
#[test]
fn a_run_that_the_contracts_rules_do_not_make_is_refused_and_not_written() {
    let mut any: Value = serde_json::from_str(&contract(&BOTH)).unwrap();
    any["world"]["server"]["dedup"]["when"] = json!("any");
    let project = Project::with(&[("contracts/place-order/contract.json", &any.to_string())]);
    let before = project.files();
    let refused = project.modelled(&plays).unwrap_err().to_string();
    assert!(
        refused.contains("the specification and Cox's own rules of the pattern part at step 6"),
        "{refused}"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn checking_a_run_of_the_model_leaves_no_evidence() {
    let project = project(&BOTH);
    project.modelled(&plays).unwrap();
    // Nor does it make another record stale, whatever a contract watches.
    assert!(crate::trace::written_by_a_check(&project.0.join(BREAKS)));
    let before = project.files();
    let checked = project.checked(&of(NAMED));
    assert_eq!(checked.verdict, Judged::NonConformant);
    assert!(
        checked.to_string().contains(
            "\n  It is a run of the contract's own model, which shows nothing of the code: no \
             record of it is kept.\n"
        ),
        "{checked}"
    );
    let new = project.since(&before);
    assert_eq!(new, [BREAKS.replace(".json", ".check.json")]);
}

#[test]
fn a_test_helper_is_written_with_the_contracts_runs_over_one_before() {
    let project = project(&["answer_lost_closed"]);
    let helper = |file: &str| test_helper(&project.0, "place-order", Path::new(file));
    let wrote = helper("test/retry.ts").unwrap();
    assert_eq!(wrote.to_string(), "wrote test/retry.ts");
    let first = project.text("test/retry.ts");
    let runs = |text: &str| -> Value {
        let line = text.lines().find_map(|line| {
            let line = line.strip_prefix("const CONTRACT = /* cox:contract */ ")?;
            line.strip_suffix(';')
        });
        serde_json::from_str(line.unwrap()).unwrap()
    };
    let ids = |said: &Value| -> Vec<String> {
        let runs = said["runs"].as_array().unwrap().iter();
        runs.map(|run| run["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let said = runs(&first);
    assert_eq!(
        (&said["contract"], &said["timeoutMs"], &said["counts"]),
        (
            &json!("place-order"),
            &json!(10_000),
            &json!(["order", "receipt"])
        )
    );
    // What the contract has is what is run, whatever property it is for.
    assert_eq!(
        ids(&said),
        [
            "normal",
            "answer-lost-closed",
            "resend-late",
            "same-again",
            "other-terminal"
        ]
    );
    assert_eq!(
        said["runs"][4]["sends"],
        json!([
            { "intent": 1, "from": 1, "meets": "answer_lost_closed" },
            { "intent": 2, "from": 2, "at": 5000, "meets": "nothing" },
        ])
    );
    assert_eq!(
        helper("test/../test/retry.ts").unwrap().to_string(),
        "test/retry.ts is as it was"
    );

    project.write("contracts/place-order/contract.json", &contract(&BOTH));
    assert!(helper("test/retry.ts").unwrap().changed);
    let after = ids(&runs(&project.text("test/retry.ts")));
    assert!(
        after.contains(&"answer-lost-silent".to_owned()),
        "{after:?}"
    );

    let mine = "const CONTRACT = \"place-order\";\n";
    project.write("test/mine.ts", mine);
    assert!(matches!(
        helper("test/mine.ts"),
        Err(Refused::InTheWay { file, .. }) if file == "test/mine.ts"
    ));
    assert_eq!(project.text("test/mine.ts"), mine);
}

/// A run as Quint writes it with `--mbt`, stamped at `second`: the first
/// state, then a table seated, an action Quint names none of, and time
/// passing.
fn mbt_run(second: u32) -> String {
    let int = |n: u32| json!({ "#bigint": n.to_string() });
    let none = || json!({ "tag": "None", "value": { "#tup": [] } });
    let state = |nth: u32, action: &str, t: Value, seated: Value, clock: u32| {
        json!({
            "#meta": { "index": nth },
            "mbt::actionTaken": action,
            "mbt::nondetPicks": { "t": t, "who": none() },
            "now::orders::seated": { "#set": seated },
            "now::orders::clock": int(clock),
        })
    };
    let picked = json!({ "tag": "Some", "value": int(2) });
    json!({
        "#meta": {
            "format": "ITF",
            "source": "orders.qnt",
            "status": "violation",
            "description": format!("Created by Quint on Sat Dec 19 2026 01:55:{second}"),
            "timestamp": 1_797_612_930_000_u64 + u64::from(second),
        },
        "vars": ["now::orders::seated", "now::orders::clock", "mbt::actionTaken", "mbt::nondetPicks"],
        "states": [
            state(0, "init", none(), json!([]), 0),
            state(1, "seat", picked, json!([int(2)]), 0),
            state(2, "", none(), json!([int(2)]), 1),
            state(3, "tick", none(), json!([int(2)]), 2),
        ],
    })
    .to_string()
}

/// A contract with a specification of its own, which names a `val` for
/// each of its two properties.
fn of_its_own() -> Project {
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "one", "says": "One" }, { "id": "told", "says": "Told" }],
        "model": { "file": "orders.qnt", "main": "now",
                   "properties": { "one": "atMostOnce", "told": "onceTold" } },
    });
    Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", "module now { }\n"),
    ])
}

/// A simulator that finds [`mbt_run`] to break each of `broken`, in no
/// fewer steps than it has, and stamps each run it writes later than the
/// one before.
fn finds(broken: &[&str]) -> impl Fn(&Path, &[String]) -> std::io::Result<String> + Sync {
    let second = std::sync::atomic::AtomicU32::new(10);
    move |within: &Path, args: &[String]| {
        let told = |option: &str| {
            args.iter()
                .find_map(|arg| arg.strip_prefix(option))
                .unwrap()
        };
        let steps: usize = told("--max-steps=").parse().unwrap();
        let run = mbt_run(second.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let run = if broken.contains(&told("--invariant=")) && steps >= 3 {
            run
        } else {
            run.replace("\"violation\"", "\"ok\"")
        };
        std::fs::write(within.join(told("--out-itf=")), run)?;
        Ok(String::new())
    }
}

impl Project {
    /// [`model`] of the contract of [`of_its_own`], with `simulates`.
    fn own_modelled(&self, simulates: &Simulates<'_>) -> Result<Modelled, Refused> {
        let named = crate::named::Project::of(&self.0);
        let own = crate::contract::of_model(&named, "orders", None).unwrap();
        let vals = vals_by(&own, simulates)?;
        Modelled::of(&own.name).with_vals(&named, &own, vals)
    }
}

const VALS: &str = "contracts/orders/model/vals.jsonl";
const RUN: &str = "contracts/orders/model/itf/now.atMostOnce.itf.json";

/// Each `val` a contract names a property by is tried in the
/// specification it has of its own, and what was found is kept once:
/// the actions of the run that breaks one, and the run as Quint wrote it.
#[test]
fn a_specification_of_its_own_is_tried_by_the_vals_it_names() {
    let project = of_its_own();
    let asked = Mutex::new(Vec::new());
    let found = finds(&["atMostOnce"]);
    let simulates = |within: &Path, args: &[String]| {
        assert_eq!(args[..3], ["run", "orders.qnt", "--main=now"]);
        assert!(within.join("orders.qnt").exists());
        asked
            .lock()
            .unwrap()
            .push(args.contains(&"--mbt".to_owned()));
        found(within, args)
    };
    let modelled = project.own_modelled(&simulates).unwrap();
    assert!(asked.lock().unwrap().iter().all(|mbt| *mbt));
    assert!(modelled.breaks());
    let wrote: Vec<_> = modelled
        .wrote
        .iter()
        .map(|wrote| (wrote.file.as_str(), wrote.changed))
        .collect();
    assert_eq!(wrote, [(VALS, true), (RUN, true)]);

    let kept: Vec<Value> = (project.text(VALS).lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        kept[0],
        json!({
            "val": "atMostOnce",
            "of": kept[0]["of"],
            "breaks": true,
            "tried": { "runs": 10000, "steps": 20 },
            "steps": [
                { "action": "init", "changes": { "clock": "0", "seated": "Set()" } },
                { "action": "seat", "picks": { "t": "2" }, "changes": { "seated": "Set(2)" } },
                { "action": "", "changes": { "clock": "1" } },
                { "action": "tick", "changes": { "clock": "2" } },
            ],
            "itf": "now.atMostOnce",
        })
    );
    assert_eq!(kept[1]["val"], "onceTold");
    assert_eq!(kept[1].get("steps"), None);
    assert_eq!(kept[1].get("itf"), None);

    let run: Value = serde_json::from_str(&project.text(RUN)).unwrap();
    assert_eq!(
        run["#meta"],
        json!({ "format": "ITF", "source": "orders.qnt", "status": "violation" })
    );
    assert_eq!(run["states"][1]["mbt::actionTaken"], "seat");
    assert_eq!(run["states"].as_array().unwrap().len(), 4);

    let told = modelled.to_string();
    assert!(
        told.contains("one (atMostOnce)  breaks, in 3 steps\n    1. seat(t = 2)\n    2. (unnamed)\n    3. tick\n"),
        "{told}"
    );
}

/// Quint stamps each run with when it wrote it, which is not kept.
#[test]
fn the_same_runs_found_again_change_no_file() {
    let project = of_its_own();
    let simulates = finds(&["atMostOnce"]);
    project.own_modelled(&simulates).unwrap();
    let before = project.files();
    let again = project.own_modelled(&simulates).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);
}

/// A run kept of a `val` that breaks no more, or of a module that is
/// the main one no more, is deleted; a file of another's is left.
#[test]
fn the_runs_kept_before_that_are_found_no_more_are_deleted() {
    let project = of_its_own();
    let other = "contracts/orders/model/itf/before.atMostOnce.itf.json";
    let notes = "contracts/orders/model/itf/notes.md";
    project.write(other, "{}");
    project.write(notes, "mine");
    let modelled = project.own_modelled(&finds(&["atMostOnce"])).unwrap();
    let told = modelled.to_string();
    assert!(told.contains(&format!("deleted {other}: ")), "{told}");
    assert!(!project.0.join(other).exists());
    assert_eq!(project.text(notes), "mine");
    assert!(project.0.join(RUN).exists());

    let modelled = project.own_modelled(&finds(&[])).unwrap();
    assert!(!modelled.breaks());
    assert!(modelled.to_string().contains(&format!("deleted {RUN}: ")));
    assert!(!project.0.join(RUN).exists());
    assert_eq!(project.text(notes), "mine");
    std::fs::remove_file(project.0.join(notes)).unwrap();

    project.own_modelled(&finds(&["atMostOnce"])).unwrap();
    project.own_modelled(&finds(&[])).unwrap();
    assert!(!project.0.join("contracts/orders/model/itf").exists());
    assert!(project.0.join(VALS).exists());
}

/// What is in the way of the folder of the runs is not written over.
#[test]
fn a_file_where_the_runs_are_kept_is_in_the_way() {
    let project = of_its_own();
    project.write("contracts/orders/model/itf", "mine");
    let before = project.files();
    let refused = project.own_modelled(&finds(&["atMostOnce"]));
    let Err(Refused::InTheWay { file, .. }) = refused else {
        panic!("written over: {refused:?}");
    };
    assert_eq!(file, "contracts/orders/model/itf");
    assert_eq!(project.since(&before), [] as [&str; 0]);
}

/// A step Quint names no action of cannot be played in the code: it is
/// told, and is no failure.
#[test]
fn a_step_of_no_action_name_is_warned_of() {
    let project = of_its_own();
    let told = project
        .own_modelled(&finds(&["atMostOnce"]))
        .unwrap()
        .to_string();
    let warned: Vec<&str> = told
        .lines()
        .filter(|line| line.starts_with("warning: "))
        .collect();
    let [warned] = warned[..] else {
        panic!("{told}");
    };
    assert!(
        warned.starts_with("warning: one (atMostOnce): step 2 has no action name"),
        "{warned}"
    );
    assert!(
        warned.contains("make each of its branches an action of its own name"),
        "{warned}"
    );

    let mut named = mbt_run(10);
    named = named.replace(
        "\"mbt::actionTaken\":\"\"",
        "\"mbt::actionTaken\":\"serve\"",
    );
    let simulates = |within: &Path, args: &[String]| {
        let out = args.iter().find_map(|arg| arg.strip_prefix("--out-itf="));
        let steps = args.iter().find_map(|arg| arg.strip_prefix("--max-steps="));
        let run = if steps.unwrap().parse::<usize>().unwrap() >= 3 {
            named.clone()
        } else {
            named.replace("\"violation\"", "\"ok\"")
        };
        std::fs::write(within.join(out.unwrap()), run)?;
        Ok(String::new())
    };
    let told = project.own_modelled(&simulates).unwrap().to_string();
    assert!(told.contains("2. serve\n"), "{told}");
    assert!(!told.contains("warning: "), "{told}");
}

const ORDERS: &str = "\
module orders {
  import types.* from \"./lib/types\"
  import retry(MOST = 1).* from \"../shared/retry\"
  var sent: Sent
  action init = sent' = { times: 0 }
  action step = all { mayRetry(sent.times), sent' = { times: sent.times + 1 } }
  val atMostTwice = sent.times <= 2
  val neverAgain = sent.times <= 1
}
";
const TYPES: &str = "module types {\n  type Sent = { times: int }\n}\n";
const RETRY: &str = "\
module retry {
  const MOST: int
  pure def mayRetry(times: int): bool = times <= MOST
}
";

/// A contract whose specification imports a file of its folder and one
/// beside it.
fn of_several() -> Project {
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "twice", "says": "Twice" }, { "id": "once", "says": "Once" }],
        "model": { "file": "orders.qnt", "main": "orders",
                   "properties": { "twice": "atMostTwice", "once": "neverAgain" } },
    });
    Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", ORDERS),
        ("contracts/orders/lib/types.qnt", TYPES),
        ("contracts/shared/retry.qnt", RETRY),
    ])
}

/// The simulator is given each file where the others import it from.
#[test]
fn the_files_a_specification_imports_are_tried_with_it() {
    let project = of_several();
    let named = crate::named::Project::of(&project.0);
    let own = crate::contract::of_model(&named, "orders", None).unwrap();
    let simulates = |within: &Path, args: &[String]| {
        assert_eq!(args[..3], ["run", "orders.qnt", "--main=orders"]);
        let text = |file: &str| std::fs::read_to_string(within.join(file)).ok();
        assert_eq!(text("orders.qnt").as_deref(), Some(ORDERS));
        assert_eq!(text("lib/types.qnt").as_deref(), Some(TYPES));
        assert_eq!(text("../shared/retry.qnt").as_deref(), Some(RETRY));
        let out = args.iter().find_map(|arg| arg.strip_prefix("--out-itf="));
        let run = SILENT.replace("\"violation\"", "\"ok\"");
        std::fs::write(within.join(out.unwrap()), run)?;
        Ok(String::new())
    };
    let vals = vals_by(&own, &simulates).unwrap();
    assert!(vals.iter().all(|(_, looked)| !looked.ran.breaks));
    let before = vals[0].1.ran.of.clone();

    project.write("contracts/shared/retry.qnt", &RETRY.replace("<=", "<"));
    let own = crate::contract::of_model(&named, "orders", None).unwrap();
    let files = own.files.as_ref().unwrap();
    assert_ne!(ValRan::sum(&files.all, "orders"), before);
}

/// What is not read is told before the simulator is asked.
#[test]
fn a_specification_whose_imports_do_not_read_is_not_tried() {
    let project = of_several();
    let circle = TYPES.replace("{\n", "{\n  import orders.* from \"../orders\"\n");
    project.write("contracts/orders/lib/types.qnt", &circle);
    let named = crate::named::Project::of(&project.0);
    let own = crate::contract::of_model(&named, "orders", None).unwrap();
    let never = |_: &Path, _: &[String]| panic!("the simulator is asked");
    let before = project.files();
    let Err(Refused::Model { problem }) = vals_by(&own, &never) else {
        panic!("a circle is tried");
    };
    assert_eq!(
        problem,
        "the files of the model import each other in a circle: orders.qnt → lib/types.qnt → \
         orders.qnt"
    );
    assert_eq!(project.files(), before);
}

/// That Quint itself reads a specification of several files as Cox gives
/// them to it, and refuses nothing Cox takes.
///
/// ```sh
/// cargo test -p coxd --lib check::tests::model::quint -- --ignored
/// ```
#[test]
#[ignore = "runs Quint, which npm fetches when it is not on the PATH"]
fn quint_tries_a_specification_with_the_files_it_imports() {
    let project = of_several();
    let told = model(&project.0, "orders").unwrap().to_string();
    assert!(
        told.contains("twice (atMostTwice)  no break found"),
        "{told}"
    );
    assert!(
        told.contains("once (neverAgain)    breaks, in 2 steps"),
        "{told}"
    );
    assert!(told.contains("    1. step\n    2. step\n"), "{told}");
    assert!(!told.contains("warning: "), "{told}");
    let kept = project.text("contracts/orders/model/vals.jsonl");
    assert_eq!(kept.lines().count(), 2);
    let run = "contracts/orders/model/itf/orders.neverAgain.itf.json";
    let itf: Value = serde_json::from_str(&project.text(run)).unwrap();
    let actions: Vec<&Value> = (itf["states"].as_array().unwrap().iter())
        .map(|state| &state["mbt::actionTaken"])
        .collect();
    assert_eq!(actions, ["init", "step", "step"]);
    assert_eq!(itf["#meta"].get("timestamp"), None);
    // Quint stamps the run it writes again with another time.
    let before = project.files();
    model(&project.0, "orders").unwrap();
    assert_eq!(project.since(&before), [] as [&str; 0]);

    // Another module of the file that is imported: what Quint found is
    // of all the files.
    project.write("contracts/shared/retry.qnt", &RETRY.replace("<=", "<"));
    let told = model(&project.0, "orders").unwrap().to_string();
    assert!(
        told.contains("once (neverAgain)    no break found"),
        "{told}"
    );
    assert_ne!(project.text("contracts/orders/model/vals.jsonl"), kept);
    assert!(told.contains(&format!("deleted {run}: ")), "{told}");
    assert!(!project.0.join(run).exists());
}

/// The simulator is asked no more once a run of no step breaks it, and
/// once alone for a `val` that says two properties.
#[test]
fn a_val_that_the_first_state_breaks_ends_the_search() {
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "one", "says": "One" }, { "id": "same", "says": "Same" }],
        "model": { "file": "orders.qnt", "main": "now",
                   "properties": { "one": "atMostOnce", "same": "atMostOnce" } },
    });
    let project = Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", "module now { }\n"),
    ]);
    let named = crate::named::Project::of(&project.0);
    let own = crate::contract::of_model(&named, "orders", None).unwrap();
    let mut run: Value = serde_json::from_str(SILENT).unwrap();
    run["states"].as_array_mut().unwrap().truncate(1);
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let simulates = |within: &Path, args: &[String]| {
        let before = asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(before, 0, "asked again");
        let out = args.iter().find_map(|arg| arg.strip_prefix("--out-itf="));
        std::fs::write(within.join(out.unwrap()), run.to_string())?;
        Ok(String::new())
    };
    let vals = vals_by(&own, &simulates).unwrap();
    assert!(vals.iter().all(|(_, looked)| looked.ran.breaks));
    assert_eq!(vals.len(), 2);
}

#[test]
fn only_a_contract_of_a_pattern_has_a_model_and_a_test_helper() {
    let project = Project::order();
    let before = project.files();
    let asked = "what is asked does not fit the contract:\n- contracts/order/contract.json";
    let file = Path::new("retry.ts");
    assert_eq!(
        model(&project.0, "order").unwrap_err().to_string(),
        format!(
            "{asked} has no model: it names no `pattern`, and no specification of its own in \
             `model`"
        )
    );
    assert_eq!(
        test_helper(&project.0, "order", file)
            .unwrap_err()
            .to_string(),
        format!("{asked} names no `pattern`: only a contract of one has a test helper")
    );
    assert!(matches!(
        model(&project.0, "nothing"),
        Err(Refused::Missing {
            what: Kind::Contract,
            ..
        })
    ));
    assert_eq!(project.files(), before);
}

/// An `npx` in `folder` that may not write npm's own cache, as `code`
/// says, and that answers once it is given one.
fn npx(folder: &Path, code: &str) -> String {
    let npx = folder.join("npx");
    program(&npx);
    let text = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = --cache ]; then echo \"$@\" >> \"$2/asked\"; exit 0; fi\n\
         echo 'npm error code {code}' >&2\n\
         echo 'npm error   sudo chown -R 501:20 \"/home/.npm\"' >&2\n\
         exit 1\n"
    );
    std::fs::write(&npx, text).unwrap();
    npx.to_str().unwrap().to_owned()
}

fn cache_of(temp: &Path) -> Option<PathBuf> {
    let mut entries = std::fs::read_dir(temp).unwrap().map(|entry| entry.unwrap());
    entries
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("cox-quint@1.2.3-")
        })
        .map(|entry| entry.path())
}

#[test]
fn where_npm_may_not_write_its_cache_it_is_given_one_that_is_kept() {
    use std::os::unix::fs::PermissionsExt as _;

    for code in ["EPERM", "EACCES", "EROFS"] {
        let temp = TempDir::new();
        let npx = npx(&temp, code);
        let starts = [Start {
            program: &npx,
            before: &["-y", "@example/quint@1.2.3"],
        }];
        for _ in 0..2 {
            let quint = Quint::found(&starts, &temp).unwrap();
            let ran = quint.run(&temp, &["run".to_owned()]).unwrap();
            assert!(ran.success());
        }

        let cache = cache_of(&temp).unwrap();
        let mode = std::fs::metadata(&cache).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let asked = std::fs::read_to_string(cache.join("asked")).unwrap();
        let line = |last: &str| {
            let cache = cache.display();
            format!("--cache {cache} --prefer-offline -y @example/quint@1.2.3 {last}\n")
        };
        assert_eq!(asked, [line("--version"), line("run")].concat().repeat(2));

        // With no network, npm fails before it may not write.
        self::npx(&temp, "ENOTFOUND");
        assert!(Quint::found(&starts, &temp).is_ok());

        // What it holds is run, so one others may write is not used.
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o777)).unwrap();
        let refused = Quint::found(&starts, &temp).unwrap_err();
        assert!(refused.contains("take it away"), "{refused}");
    }
}

#[test]
fn another_failure_of_npm_is_told_as_it_is() {
    let temp = TempDir::new();
    let npx = npx(&temp, "ENOTFOUND");
    let starts = [Start {
        program: &npx,
        before: &["-y", "@example/quint@1.2.3"],
    }];
    let failed = Quint::found(&starts, &temp).unwrap_err();
    assert!(failed.contains("npm error code ENOTFOUND"), "{failed}");
    assert_eq!(cache_of(&temp), None);
}

/// The specification against Quint itself: which properties each world
/// breaks, and that every run it writes is, read back, what Cox's own
/// rules say and of the scenario it was looked for in.
///
/// ```sh
/// cargo test -p coxd --lib check::tests::model::quint -- --ignored
/// ```
#[test]
#[ignore = "runs Quint for minutes, which npm fetches when it is not on the PATH"]
fn quint_breaks_in_each_world_what_the_contracts_rules_do() {
    let every = json!([
        "request_lost",
        "answer_lost_closed",
        "answer_lost_silent",
        "request_late",
        "request_twice",
    ]);
    let with = |dedup: Value, identifies: &str, within: Option<&str>, same_tx: bool| {
        let mut said: Value = serde_json::from_str(PLACE_ORDER).unwrap();
        let world = &mut said["world"];
        world["network"]["faults"] = every.clone();
        world["server"]["dedup"] = dedup;
        world["server"]["same_tx"] = json!(same_tx);
        world["client"]["identifies_intent"] = json!(identifies);
        if let Some(within) = within {
            world["person"]["retry_on_error"] = json!({ "is": "manual", "within": within });
        }
        said.to_string()
    };
    let body = |when: &str| json!({ "match_by": "body", "window": "30s", "when": when });
    let key = json!({ "match_by": "key", "window": "2d", "when": "any" });
    let mut wrong = Vec::new();
    for (world, contract, broken) in [
        (
            "undelivered_only",
            with(body("undelivered_only"), "none", None, true),
            &[
                "no-duplicate-order.answer-lost-silent",
                "no-duplicate-order.request-late",
                "no-duplicate-order.request-twice",
                "no-duplicate-order.resend-late",
                "no-dropped-order.other-terminal",
            ][..],
        ),
        (
            "any",
            with(body("any"), "none", None, true),
            &[
                "no-duplicate-order.resend-late",
                "no-dropped-order.same-again",
                "no-dropped-order.other-terminal",
            ],
        ),
        (
            "a key",
            with(key.clone(), "key_per_intent", Some("1d"), true),
            &[],
        ),
        (
            "two transactions",
            with(key, "key_per_intent", Some("1d"), false),
            // A server that stopped once the order was written kept no
            // answer, and makes another for the resend.
            &["order-and-receipt-match.normal", "no-duplicate-order"],
        ),
    ] {
        let project = Project::with(&[("contracts/place-order/contract.json", &contract)]);
        let modelled = model(&project.0, "place-order").unwrap();
        let told = modelled.to_string();
        let lines = told.lines().filter_map(|line| line.strip_prefix("  "));
        for (target, found) in lines.filter_map(|line| line.split_once(' ')) {
            let breaks = found.trim_start().starts_with("breaks: ");
            if breaks != broken.contains(&target) {
                wrong.push(format!("{world}: {target} {found}"));
            }
            // What breaks is to be looked at, and so is what holds.
            if found.contains("no run in which") {
                wrong.push(format!("{world}: {target} has no run"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
