//! The model of a pattern's contract and its test helper, from their
//! doors: what they write, what they leave, and what they answer. The
//! simulator is played here by the runs Quint wrote, but for the last
//! test, which runs Quint.

use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::contracts::check::model::{
    AT_ONCE, Done, Quint, Simulates, Start, named, pooled, tried_by, vals_by,
};
use crate::contracts::contract::ValRan;
use crate::programs::tools::{NPX, QUINT_OF_NPM};
use crate::testing::{TempDir, program};

/// The ways to start Quint where the human chose none: their own, or the
/// one npm has.
const QUINTS: [Start<'_>; 2] = [
    Start {
        program: "quint",
        before: &[],
    },
    Start {
        program: NPX,
        before: QUINT_OF_NPM,
    },
];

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
        let project = crate::contracts::named::Project::of(&self.0);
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
    assert!(crate::contracts::trace::written_by_a_check(
        &project.0.join(BREAKS)
    ));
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

/// The invariants `args` ask Quint for: one, or several at once.
fn invariants(args: &[String]) -> Vec<&str> {
    let named = args.iter().filter_map(|arg| {
        let one = arg.strip_prefix("--invariant=");
        one.or_else(|| arg.strip_prefix("--invariants="))
    });
    named.collect()
}

/// A simulator that finds [`mbt_run`] to break each of `broken`, in no
/// fewer steps than it has, and stamps each run it writes later than the
/// one before. One of `broken` is a `val`, which breaks in every module,
/// or `<module>.<val>`. Asked for several, it stops at the first that
/// breaks and prints it, as Quint does.
fn finds(broken: &[&str]) -> impl Fn(&Path, &[String]) -> std::io::Result<String> + Sync {
    let second = std::sync::atomic::AtomicU32::new(10);
    move |within: &Path, args: &[String]| {
        let told = |option: &str| {
            args.iter()
                .find_map(|arg| arg.strip_prefix(option))
                .unwrap()
        };
        let steps: usize = told("--max-steps=").parse().unwrap();
        let main = told("--main=");
        let breaks =
            |val: &&str| broken.contains(val) || broken.contains(&format!("{main}.{val}").as_str());
        let broke = invariants(args).into_iter().find(breaks);
        let broke = broke.filter(|_| steps >= 3);
        let run = mbt_run(second.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let run = if broke.is_some() {
            run
        } else {
            run.replace("\"violation\"", "\"ok\"")
        };
        std::fs::write(within.join(told("--out-itf=")), run)?;
        Ok(broke.map_or_else(String::new, |val| {
            format!("quint ended with exit status: 1:\n[violation] Found an issue.\n  ❌ {val}")
        }))
    }
}

impl Project {
    /// [`model`] of the contract of [`of_its_own`], with `simulates`.
    fn own_modelled(&self, simulates: &Simulates<'_>) -> Result<Modelled, Refused> {
        let named = crate::contracts::named::Project::of(&self.0);
        let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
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

/// [`of_its_own`], with three scenes beside its main module.
fn of_scenes() -> Project {
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "one", "says": "One" }, { "id": "told", "says": "Told" }],
        "model": { "file": "orders.qnt", "main": "now",
                   "scenes": [{ "module": "calm", "says": "A calm day" },
                              { "module": "lost", "says": "The answer is lost" },
                              { "module": "late" }],
                   "properties": { "one": "atMostOnce", "told": "onceTold" } },
    });
    let spec = "module now { }\nmodule calm { }\nmodule lost { }\nmodule late { }\n";
    Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", spec),
    ])
}

const IN_LOST: &str = "contracts/orders/model/itf/lost.atMostOnce.itf.json";
const IN_LATE: &str = "contracts/orders/model/itf/late.atMostOnce.itf.json";

/// What breaks a `val` in one scene is kept beside what breaks it in
/// another, each by its scene, and the main module's lines are as those
/// of a contract with no scenes.
#[test]
fn a_val_is_tried_in_each_scene_and_what_breaks_it_in_two_is_kept_of_each() {
    let project = of_scenes();
    let broken = ["lost.atMostOnce", "late.atMostOnce"];
    let modelled = project.own_modelled(&finds(&broken)).unwrap();
    assert!(modelled.breaks(), "it breaks in a scene alone");

    let kept: Vec<Value> = (project.text(VALS).lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let of: Vec<(Option<&str>, &str, bool)> = (kept.iter())
        .map(|line| {
            let val = line["val"].as_str().unwrap();
            (line["scene"].as_str(), val, line["breaks"] == true)
        })
        .collect();
    assert_eq!(
        of,
        [
            (None, "atMostOnce", false),
            (None, "onceTold", false),
            (Some("calm"), "atMostOnce", false),
            (Some("calm"), "onceTold", false),
            (Some("lost"), "atMostOnce", true),
            (Some("lost"), "onceTold", false),
            (Some("late"), "atMostOnce", true),
            (Some("late"), "onceTold", false),
        ]
    );
    let files = [(
        "orders.qnt".to_owned(),
        project.text("contracts/orders/orders.qnt"),
    )];
    assert_eq!(kept[0]["of"], ValRan::sum(&files, "now"));
    assert_eq!(kept[0].get("scene"), None);
    assert_eq!(kept[4]["of"], ValRan::sum(&files, "lost"));
    assert_eq!(kept[4]["itf"], "lost.atMostOnce");
    assert_eq!(kept[4]["steps"].as_array().unwrap().len(), 4);
    assert_eq!(kept[6]["itf"], "late.atMostOnce");
    let runs = |project: &Project| -> Vec<String> {
        let names = project.names().into_iter();
        names.filter(|name| name.contains("/itf/")).collect()
    };
    assert_eq!(runs(&project), [IN_LATE, IN_LOST]);

    let told = modelled.to_string();
    for line in [
        "  one (atMostOnce)  breaks in 2 of 4: lost, late\n",
        "  told (onceTold)   no break found in 4 modules, each 10000 random runs of up to 20 \
         steps\n",
        "  in lost: The answer is lost\n    one (atMostOnce)  breaks, in 3 steps\n      1. \
         seat(t = 2)\n",
        "  in late:\n    one (atMostOnce)  breaks, in 3 steps\n",
        "warning: one (atMostOnce) in lost: step 2 has no action name",
        "warning: one (atMostOnce) in late: step 2 has no action name",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    assert!(!told.contains("in calm"), "{told}");

    let before = project.files();
    let again = project.own_modelled(&finds(&broken)).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);

    let modelled = project.own_modelled(&finds(&["late.atMostOnce"])).unwrap();
    let told = modelled.to_string();
    assert!(told.contains(&format!("deleted {IN_LOST}: ")), "{told}");
    assert_eq!(runs(&project), [IN_LATE]);
}

/// The lines kept of what was found, each read.
fn kept_of(project: &Project) -> Vec<Value> {
    let text = project.text(VALS);
    let lines = text.lines().map(|line| serde_json::from_str(line).unwrap());
    lines.collect()
}

/// The runs kept beside them, by their files.
fn runs_of(project: &Project) -> Vec<String> {
    let names = project.names().into_iter();
    names.filter(|name| name.contains("/itf/")).collect()
}

/// Where a property holds, a run is looked for that comes to each state
/// the contract lists for it, and is kept as Quint wrote it. A state
/// that no run comes to is warned of and breaks nothing, so the check
/// does not fail for it.
#[test]
fn a_state_a_property_speaks_of_is_looked_for_where_it_holds() {
    let project = of_its_own();
    let mut contract: Value =
        serde_json::from_str(&project.text("contracts/orders/contract.json")).unwrap();
    contract["model"]["reaches"] = json!({ "one": ["seated"], "told": ["seated", "never"] });
    project.write("contracts/orders/contract.json", &contract.to_string());
    let seated = "contracts/orders/model/itf/now.seated.itf.json";

    let modelled = project.own_modelled(&finds(&["not(seated)"])).unwrap();
    assert!(!modelled.breaks(), "a state no run reaches is no break");
    let kept = kept_of(&project);
    assert_eq!(
        kept.len(),
        4,
        "a state two properties speak of is kept once"
    );
    assert_eq!(
        (kept[0].get("seeks"), kept[1].get("seeks")),
        (None, None),
        "a line of what breaks is as it was"
    );
    assert_eq!(
        kept[2],
        json!({
            "val": "seated", "seeks": "reach", "of": kept[0]["of"], "breaks": false,
            "reached": true, "tried": { "runs": 10000, "steps": 20 },
            "steps": kept[2]["steps"], "itf": "now.seated",
        })
    );
    assert_eq!(kept[2]["steps"][1]["action"], "seat");
    assert_eq!(
        kept[3],
        json!({ "val": "never", "seeks": "reach", "of": kept[0]["of"], "breaks": false,
                "tried": { "runs": 10000, "steps": 20 } })
    );
    assert_eq!(runs_of(&project), [seated]);
    let run: Value = serde_json::from_str(&project.text(seated)).unwrap();
    assert_eq!(
        run["#meta"],
        json!({ "format": "ITF", "source": "orders.qnt", "status": "violation" })
    );
    assert_eq!(run["states"][1]["mbt::actionTaken"], "seat");

    let told = modelled.to_string();
    for line in [
        "  one (atMostOnce)  no break found in 10000 random runs of up to 20 steps\n    \
         reaches seated, in 3 steps: seat(t = 2) → (unnamed) → tick\n",
        "  told (onceTold)   no break found in 10000 random runs of up to 20 steps\n    \
         reaches seated, in 3 steps: seat(t = 2) → (unnamed) → tick\n    does not reach never\n",
        "warning: told (onceTold) holds, but no run reaches never, in 10000 random runs of up to \
         20 steps: it may hold only because what it speaks of never happens. It is a warning, \
         and no break.\n",
        // What plays the run in the code is given this one too.
        "warning: the run that reaches seated: step 2 has no action name, so what plays the run \
         in the code cannot tell what to do there.",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    assert_eq!(
        told.matches("warning: ").count(),
        2,
        "the state two properties speak of is warned of once: {told}"
    );

    let before = project.files();
    let again = project.own_modelled(&finds(&["not(seated)"])).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);

    // Where the property breaks, what it speaks of happened.
    let modelled = project
        .own_modelled(&finds(&["onceTold", "not(seated)"]))
        .unwrap();
    assert!(modelled.breaks());
    let kept = kept_of(&project);
    let sought = kept.iter().filter(|line| line["seeks"] == "reach");
    let sought: Vec<&str> = sought.map(|line| line["val"].as_str().unwrap()).collect();
    assert_eq!(sought, ["seated"]);
    assert!(!modelled.to_string().contains("never"));

    let modelled = project.own_modelled(&finds(&[])).unwrap();
    assert!(!modelled.breaks());
    let told = modelled.to_string();
    assert!(told.contains(&format!("deleted {seated}: ")), "{told}");
    assert_eq!(runs_of(&project), [] as [&str; 0]);
    assert_eq!(told.matches("warning: ").count(), 3, "{told}");
}

/// A state is looked for in each module the property holds in, once for
/// all the properties that speak of it, and told with the modules a run
/// comes to it in.
#[test]
fn a_state_is_looked_for_in_each_scene_the_property_holds_in() {
    let project = of_scenes();
    let mut contract: Value =
        serde_json::from_str(&project.text("contracts/orders/contract.json")).unwrap();
    contract["model"]["reaches"] = json!({ "one": ["seated", "served"], "told": ["seated"] });
    project.write("contracts/orders/contract.json", &contract.to_string());
    let asked = Mutex::new(Vec::new());
    let found = finds(&["lost.atMostOnce", "not(seated)", "calm.not(served)"]);
    let heard = |within: &Path, args: &[String]| {
        let main = args.iter().find_map(|arg| arg.strip_prefix("--main="));
        let steps = args.iter().find_map(|arg| arg.strip_prefix("--max-steps="));
        if let ([never], Some("20")) = (&invariants(args)[..], steps) {
            let asked = &mut asked.lock().unwrap();
            asked.push(format!("{}.{never}", main.unwrap()));
        }
        found(within, args)
    };
    let modelled = project.own_modelled(&heard).unwrap();
    let mut asked = asked.into_inner().unwrap();
    asked.retain(|one| one.contains(".not("));
    asked.sort();
    assert_eq!(
        asked,
        [
            "calm.not(seated)",
            "calm.not(served)",
            "late.not(seated)",
            "late.not(served)",
            "lost.not(seated)",
            "now.not(seated)",
            "now.not(served)",
        ]
    );

    let kept = kept_of(&project);
    let reaches: Vec<(Option<&str>, &str, bool)> = (kept.iter())
        .filter(|line| line["seeks"] == "reach")
        .map(|line| {
            let val = line["val"].as_str().unwrap();
            (line["scene"].as_str(), val, line["reached"] == true)
        })
        .collect();
    assert_eq!(
        reaches,
        [
            (None, "seated", true),
            (None, "served", false),
            (Some("calm"), "seated", true),
            (Some("calm"), "served", true),
            (Some("lost"), "seated", true),
            (Some("late"), "seated", true),
            (Some("late"), "served", false),
        ]
    );
    assert_eq!(kept.len(), 8 + reaches.len());
    let itf = |name: &str| format!("contracts/orders/model/itf/{name}.itf.json");
    assert_eq!(
        runs_of(&project),
        [
            "calm.seated",
            "calm.served",
            "late.seated",
            "lost.atMostOnce",
            "lost.seated",
            "now.seated"
        ]
        .map(itf)
    );

    let told = modelled.to_string();
    for line in [
        "  one (atMostOnce)  breaks in 1 of 4: lost\n    reaches seated in now (3 steps), calm (3 \
         steps), late (3 steps)\n    reaches served in calm (3 steps), and not in now, late\n",
        "    reaches seated in now (3 steps), calm (3 steps), lost (3 steps), late (3 steps)\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    assert!(!told.contains("but no run reaches"), "{told}");
    for within in ["now", "calm", "lost", "late"] {
        let warned = format!("warning: the run that reaches seated in {within}: step 2 has no");
        assert_eq!(told.matches(&warned).count(), 1, "{warned}\n{told}");
    }

    let nowhere = finds(&["lost.atMostOnce", "not(seated)"]);
    let told = project.own_modelled(&nowhere).unwrap().to_string();
    assert!(
        told.contains("    does not reach served in now, calm, late\n"),
        "{told}"
    );
    assert!(
        told.contains(
            "warning: one (atMostOnce) holds, but no run reaches served in any of the 3 modules \
             it holds in, in 10000 random runs"
        ),
        "{told}"
    );
    assert!(
        told.contains(&format!("deleted {}: ", itf("calm.served"))),
        "{told}"
    );
}

/// A state listed for a scene is looked for in that module alone, and
/// there though the property breaks in it: the run that comes to what a
/// property speaks of is kept beside the one that breaks it. One that
/// no run comes to there is warned of, and breaks nothing.
#[test]
fn a_state_listed_for_a_scene_is_looked_for_there_alone_though_the_property_breaks() {
    let project = of_scenes();
    let mut contract: Value =
        serde_json::from_str(&project.text("contracts/orders/contract.json")).unwrap();
    contract["model"]["reaches"] = json!({
        "one": ["seated", { "val": "paid", "scene": "lost" }],
        "told": [{ "val": "served", "scene": "calm" }, { "val": "paid", "scene": "now" }],
    });
    project.write("contracts/orders/contract.json", &contract.to_string());
    let asked = Mutex::new(Vec::new());
    let found = finds(&["lost.atMostOnce", "not(seated)", "lost.not(paid)"]);
    let heard = |within: &Path, args: &[String]| {
        let main = args.iter().find_map(|arg| arg.strip_prefix("--main="));
        let steps = args.iter().find_map(|arg| arg.strip_prefix("--max-steps="));
        if let ([never], Some("20")) = (&invariants(args)[..], steps) {
            let asked = &mut asked.lock().unwrap();
            asked.push(format!("{}.{never}", main.unwrap()));
        }
        found(within, args)
    };
    let modelled = project.own_modelled(&heard).unwrap();
    let mut asked = asked.into_inner().unwrap();
    asked.retain(|one| one.contains(".not("));
    asked.sort();
    assert_eq!(
        asked,
        [
            "calm.not(seated)",
            "calm.not(served)",
            "late.not(seated)",
            "lost.not(paid)",
            "now.not(paid)",
            "now.not(seated)",
        ],
        "`seated` is not looked for in lost, where `one` breaks, and `paid` and `served` in \
         their scenes alone"
    );

    let kept = kept_of(&project);
    let reaches: Vec<(Option<&str>, &str, bool)> = (kept.iter())
        .filter(|line| line["seeks"] == "reach")
        .map(|line| {
            let val = line["val"].as_str().unwrap();
            (line["scene"].as_str(), val, line["reached"] == true)
        })
        .collect();
    assert_eq!(
        reaches,
        [
            (None, "seated", true),
            (None, "paid", false),
            (Some("calm"), "seated", true),
            (Some("calm"), "served", false),
            (Some("lost"), "paid", true),
            (Some("late"), "seated", true),
        ]
    );
    let itf = |name: &str| format!("contracts/orders/model/itf/{name}.itf.json");
    assert_eq!(
        runs_of(&project),
        [
            "calm.seated",
            "late.seated",
            "lost.atMostOnce",
            "lost.paid",
            "now.seated"
        ]
        .map(itf)
    );

    let told = modelled.to_string();
    for line in [
        "  one (atMostOnce)  breaks in 1 of 4: lost\n    reaches seated in now (3 steps), calm (3 \
         steps), late (3 steps)\n    reaches paid in lost (3 steps)\n",
        "    does not reach served in calm\n    does not reach paid in now\n",
        "warning: no run reaches served in calm, which told (onceTold) lists it for, in 10000 \
         random runs of up to 20 steps: nothing shows there what the property speaks of. It is \
         a warning, and no break.\n",
        "warning: no run reaches paid in now, which told (onceTold) lists it for, in 10000",
        "warning: the run that reaches paid in lost: step 2 has no action name",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    assert!(!told.contains("but no run reaches"), "{told}");

    let before = project.files();
    let again = project.own_modelled(&found).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);
}

/// The runs that are as they were are told in one line, where each has
/// a line of its own once two are; what is written or deleted is told
/// by itself.
#[test]
fn the_runs_that_are_as_they_were_are_told_in_one_line() {
    let project = of_scenes();
    let both = ["lost.atMostOnce", "late.atMostOnce"];
    let told = project.own_modelled(&finds(&both)).unwrap().to_string();
    for line in [
        format!("wrote {VALS}\n"),
        format!("wrote {IN_LOST}\n"),
        format!("wrote {IN_LATE}\n"),
    ] {
        assert!(told.contains(&line), "{line}\n{told}");
    }
    assert!(!told.contains("as they were"), "{told}");

    let told = project.own_modelled(&finds(&both)).unwrap().to_string();
    assert!(
        told.contains(&format!(
            "{VALS} is as it was\ncontracts/orders/model/itf/: 2 files as they were\n"
        )),
        "{told}"
    );
    assert!(!told.contains(".itf.json"), "{told}");

    let told = project
        .own_modelled(&finds(&both[..1]))
        .unwrap()
        .to_string();
    for line in [
        format!("wrote {VALS}\n"),
        format!("{IN_LOST} is as it was\n"),
        format!("deleted {IN_LATE}: "),
    ] {
        assert!(told.contains(&line), "{line}\n{told}");
    }
    assert!(
        !told.contains("as they were"),
        "one alone is told as it is: {told}"
    );

    let all = ["lost.atMostOnce", "late.atMostOnce", "calm.atMostOnce"];
    let told = project.own_modelled(&finds(&all)).unwrap().to_string();
    for line in [
        "wrote contracts/orders/model/itf/calm.atMostOnce.itf.json\n".to_owned(),
        format!("wrote {IN_LATE}\n"),
        format!("{IN_LOST} is as it was\n"),
    ] {
        assert!(told.contains(&line), "{line}\n{told}");
    }
}

const SWITCHED: &str = "\
module orders {
  const DEDUP: bool
  const NOOP: bool
  const FAULTS: Set[str]
  var seated: Set[int]
  action seat = all { DEDUP implies seated == Set(), NOOP implies true, seated' = Set(2) }
  val atMostOnce = seated.size() <= 1
  val onceTold = true
}
// As the code is.
module now { import orders(DEDUP = true, NOOP = true, FAULTS = Set()).* }
module lost { import orders(DEDUP = true, NOOP = false, FAULTS = Set(\"lost\")).* }
module bare { import orders(DEDUP = false, NOOP = false, FAULTS = Set()).* }
";

/// [`of_its_own`], with a specification of two switches and the scenes
/// `scenes`: `now` gives both `true`, `lost` one, and `bare` none.
fn of_switches(scenes: &[&str]) -> Project {
    let scenes: Vec<Value> = (scenes.iter())
        .map(|module| json!({ "module": module }))
        .collect();
    let mut contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "one", "says": "One" }, { "id": "told", "says": "Told" }],
        "model": { "file": "orders.qnt", "main": "now",
                   "properties": { "one": "atMostOnce", "told": "onceTold" } },
    });
    if !scenes.is_empty() {
        contract["model"]["scenes"] = scenes.into();
    }
    Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", SWITCHED),
    ])
}

/// The modules `simulates` is asked to run with a switch off, each with
/// the `val`s it is first asked for there, as the contract of `project`
/// is tried; each is in the copy of the specification by then.
fn offs_asked(project: &Project, simulates: &Simulates<'_>) -> (Vec<String>, Modelled) {
    let asked = Mutex::new(Vec::new());
    let heard = |within: &Path, args: &[String]| {
        let main = args.iter().find_map(|arg| arg.strip_prefix("--main="));
        let steps = args.iter().find_map(|arg| arg.strip_prefix("--max-steps="));
        let main = main.unwrap();
        if main.starts_with("__cox_off_") {
            let copy = std::fs::read_to_string(within.join("orders.qnt")).unwrap();
            assert!(copy.contains(&format!("\nmodule {main} {{ import orders(")));
            if steps == Some("20") {
                let asked = &mut asked.lock().unwrap();
                asked.push(format!("{main}: {}", invariants(args).join(" ")));
            }
        }
        simulates(within, args)
    };
    let modelled = project.own_modelled(&heard).unwrap();
    let mut asked = asked.into_inner().unwrap();
    asked.sort();
    (asked, modelled)
}

/// Each module is run once more for each switch it gives `true`, with
/// that switch off, for what holds in it. A property that breaks so
/// holds: the switch guards it, and the run is kept. A switch that
/// nothing breaks without is warned of, and is no failure.
#[test]
fn a_switch_is_turned_off_alone_where_a_property_holds() {
    let project = of_switches(&[]);
    let spec = project.text("contracts/orders/orders.qnt");
    let broken = ["__cox_off_now_DEDUP.atMostOnce"];
    let (asked, modelled) = offs_asked(&project, &finds(&broken));
    assert_eq!(
        asked,
        [
            "__cox_off_now_DEDUP: atMostOnce onceTold",
            "__cox_off_now_DEDUP: onceTold",
            "__cox_off_now_NOOP: atMostOnce onceTold",
        ]
    );
    assert!(
        !modelled.breaks(),
        "what breaks with a switch off alone is no break of the contract"
    );
    assert_eq!(project.text("contracts/orders/orders.qnt"), spec);

    let kept = kept_of(&project);
    let off: Vec<(&str, &str, bool)> = (kept.iter().skip(2))
        .map(|line| {
            let of = |key: &str| line[key].as_str().unwrap();
            (of("off"), of("val"), line["breaks"] == true)
        })
        .collect();
    assert_eq!(
        off,
        [
            ("DEDUP", "atMostOnce", true),
            ("DEDUP", "onceTold", false),
            ("NOOP", "atMostOnce", false),
            ("NOOP", "onceTold", false),
        ]
    );
    assert_eq!(
        (kept[0].get("off"), kept[0]["breaks"] == false, kept.len()),
        (None, true, 6)
    );
    assert_eq!(
        kept[2],
        json!({
            "val": "atMostOnce", "off": "DEDUP", "of": kept[0]["of"], "breaks": true,
            "tried": { "runs": 10000, "steps": 20 }, "steps": kept[2]["steps"],
            "itf": "now.off-DEDUP.atMostOnce",
        })
    );
    assert_eq!(kept[2]["steps"][1]["action"], "seat");
    let run = "contracts/orders/model/itf/now.off-DEDUP.atMostOnce.itf.json";
    assert_eq!(runs_of(&project), [run]);
    let itf: Value = serde_json::from_str(&project.text(run)).unwrap();
    assert_eq!(itf["#meta"]["source"], "orders.qnt");

    let told = modelled.to_string();
    for line in [
        "  one (atMostOnce)  no break found in 10000 random runs of up to 20 steps\n",
        "  with one switch off, in each module that gives it `true`, of what holds there:\n    \
         DEDUP  guards one (atMostOnce): breaks, in 3 steps\n    NOOP   no property breaks \
         without it\n",
        "warning: no property breaks with NOOP off, in 10000 random runs of up to 20 steps: it \
         may guard nothing that a property says. It is a warning, and no break.\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    assert_eq!(
        told.matches("warning: no property breaks").count(),
        1,
        "{told}"
    );

    let before = project.files();
    let again = project.own_modelled(&finds(&broken)).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);

    let modelled = project.own_modelled(&finds(&[])).unwrap();
    let told = modelled.to_string();
    assert!(told.contains(&format!("deleted {run}: ")), "{told}");
    assert_eq!(runs_of(&project), [] as [&str; 0]);
    assert_eq!(
        told.matches("warning: no property breaks").count(),
        2,
        "{told}"
    );
}

/// A switch is turned off in each scene that gives it `true`, for what
/// holds there alone: where everything breaks with it on, nothing tells
/// what it guards, which is said and is no warning.
#[test]
fn a_switch_is_turned_off_in_each_module_that_gives_it_true() {
    let project = of_switches(&["lost", "bare"]);
    let broken = [
        "lost.atMostOnce",
        "__cox_off_now_DEDUP.atMostOnce",
        "__cox_off_lost_DEDUP.onceTold",
        "__cox_off_now_DEDUP.onceTold",
    ];
    let (mut asked, modelled) = offs_asked(&project, &finds(&broken));
    // Looked for in lost too where that search began before the one of
    // now ended: what it finds there is not kept.
    asked.retain(|one| one != "__cox_off_lost_DEDUP: onceTold");
    assert_eq!(
        asked,
        [
            "__cox_off_now_DEDUP: atMostOnce onceTold",
            "__cox_off_now_DEDUP: onceTold",
            "__cox_off_now_NOOP: atMostOnce onceTold",
        ]
    );
    assert!(modelled.breaks(), "it breaks in lost, with every switch on");
    let kept = kept_of(&project);
    let off: Vec<(Option<&str>, &str, &str, bool)> = (kept.iter())
        .filter(|line| line.get("off").is_some())
        .map(|line| {
            let of = |key: &str| line[key].as_str().unwrap();
            (
                line["scene"].as_str(),
                of("off"),
                of("val"),
                line["breaks"] == true,
            )
        })
        .collect();
    assert_eq!(
        off,
        [
            (None, "DEDUP", "atMostOnce", true),
            (None, "DEDUP", "onceTold", true),
            (None, "NOOP", "atMostOnce", false),
            (None, "NOOP", "onceTold", false),
        ]
    );
    let itf = |name: &str| format!("contracts/orders/model/itf/{name}.itf.json");
    assert_eq!(
        runs_of(&project),
        [
            "lost.atMostOnce",
            "now.off-DEDUP.atMostOnce",
            "now.off-DEDUP.onceTold",
        ]
        .map(itf)
    );
    let told = modelled.to_string();
    for line in [
        "    DEDUP  guards one (atMostOnce): breaks in now (3 steps)\n    DEDUP  guards told \
         (onceTold): breaks in now (3 steps)\n    NOOP   no property breaks without it\n",
        "warning: no property breaks with NOOP off in the 1 module that gives it `true`, in \
         10000 random runs",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }

    let before = project.files();
    let again = project.own_modelled(&finds(&broken)).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed));
    assert_eq!(project.since(&before), [] as [&str; 0]);

    let all = ["atMostOnce", "onceTold"];
    let (asked, modelled) = offs_asked(&project, &finds(&all));
    assert_eq!(asked, [] as [&str; 0]);
    let told = modelled.to_string();
    assert!(
        told.contains(
            "    DEDUP  not decided: no property holds with it on\n    NOOP   not decided: no \
             property holds with it on\n"
        ),
        "{told}"
    );
    assert!(!told.contains("warning: no property breaks"), "{told}");
    assert!(
        kept_of(&project)
            .iter()
            .all(|line| line.get("off").is_none())
    );
    assert_eq!(
        runs_of(&project).len(),
        6,
        "the runs kept with a switch off are deleted: {:?}",
        runs_of(&project)
    );
}

/// What holds without a switch in the main module is tried without it
/// in a scene too, and what holds without it in every module is tried
/// in each: only a break ends the search of the modules after.
#[test]
fn a_switch_is_tried_in_each_module_until_a_val_breaks_without_it() {
    let project = of_switches(&["lost", "bare"]);
    // What does not break without the switch in the main module is
    // still tried without it in the scene, and what holds without it in
    // every module is tried in each.
    let later = ["lost.atMostOnce", "__cox_off_lost_DEDUP.onceTold"];
    let (asked, modelled) = offs_asked(&project, &finds(&later));
    assert_eq!(
        asked,
        [
            "__cox_off_lost_DEDUP: onceTold",
            "__cox_off_now_DEDUP: atMostOnce onceTold",
            "__cox_off_now_NOOP: atMostOnce onceTold",
        ]
    );
    let kept = kept_of(&project);
    let in_lost = kept
        .iter()
        .find(|line| line["scene"] == "lost" && line.get("off").is_some());
    let files = [(
        "orders.qnt".to_owned(),
        project.text("contracts/orders/orders.qnt"),
    )];
    assert_eq!(
        in_lost.unwrap(),
        &json!({
            "val": "onceTold", "scene": "lost", "off": "DEDUP",
            "of": ValRan::sum(&files, "lost"), "breaks": true,
            "tried": { "runs": 10000, "steps": 20 }, "steps": in_lost.unwrap()["steps"],
            "itf": "lost.off-DEDUP.onceTold",
        })
    );
    let told = modelled.to_string();
    assert!(
        told.contains("    DEDUP  guards told (onceTold): breaks in lost (3 steps)\n"),
        "{told}"
    );
    let (asked, modelled) = offs_asked(&project, &finds(&["lost.atMostOnce"]));
    assert_eq!(
        asked,
        [
            "__cox_off_lost_DEDUP: onceTold",
            "__cox_off_now_DEDUP: atMostOnce onceTold",
            "__cox_off_now_NOOP: atMostOnce onceTold",
        ]
    );
    assert!(
        modelled.to_string().contains(
            "warning: no property breaks with DEDUP off in the 2 modules that give it `true`"
        ),
        "{modelled}"
    );
}

/// Once a run breaks a `val` without a switch in a module, no shortest
/// run is looked for that breaks it without that switch in a module
/// after: the search of the later module that names it goes on with the
/// rest alone.
#[test]
fn what_breaks_without_a_switch_is_not_searched_again_in_a_module_after() {
    let project = of_switches(&["lost"]);
    let broken = [
        "__cox_off_now_DEDUP.onceTold",
        "__cox_off_lost_DEDUP.onceTold",
    ];
    let found = finds(&broken);
    let asked = Mutex::new(Vec::new());
    // Whether lost is being searched, and whether now was searched alone.
    let (known, told) = (Mutex::new((false, false)), std::sync::Condvar::new());
    let within = std::time::Duration::from_secs(30);
    let waits = |until: &dyn Fn(&(bool, bool)) -> bool, why: &str| {
        let known = known.lock().unwrap();
        let (_known, waited) = told
            .wait_timeout_while(known, within, |known| !until(known))
            .unwrap();
        assert!(!waited.timed_out(), "{why}");
    };
    let heard = |within: &Path, args: &[String]| {
        let main = args.iter().find_map(|arg| arg.strip_prefix("--main="));
        let (main, vals) = (main.unwrap(), invariants(args).join(" "));
        match (main, vals.as_str()) {
            // Not before lost is asked of both, so that lost names both.
            ("__cox_off_now_DEDUP", "atMostOnce onceTold") => {
                waits(&|known| known.0, "lost is searched too");
            }
            // Searched alone, so the search of both named it.
            ("__cox_off_now_DEDUP", "onceTold") => {
                known.lock().unwrap().1 = true;
                told.notify_all();
            }
            ("__cox_off_lost_DEDUP", _) => {
                known.lock().unwrap().0 = true;
                told.notify_all();
                waits(&|known| known.1, "now is searched too");
            }
            _ => {}
        }
        asked.lock().unwrap().push(format!("{main}: {vals}"));
        found(within, args)
    };
    let modelled = project.own_modelled(&heard).unwrap();
    let asked = asked.into_inner().unwrap();
    let in_lost = asked
        .iter()
        .filter(|one| one.starts_with("__cox_off_lost_DEDUP: "));
    let in_lost: Vec<&str> = in_lost.map(String::as_str).collect();
    assert_eq!(
        in_lost,
        [
            "__cox_off_lost_DEDUP: atMostOnce onceTold",
            "__cox_off_lost_DEDUP: atMostOnce",
        ],
        "`onceTold` is searched alone in now, and not in lost"
    );
    let kept = kept_of(&project);
    let off: Vec<(Option<&str>, &str, bool)> = (kept.iter())
        .filter(|line| line["off"] == "DEDUP")
        .map(|line| {
            let val = line["val"].as_str().unwrap();
            (line["scene"].as_str(), val, line["breaks"] == true)
        })
        .collect();
    assert_eq!(
        off,
        [
            (None, "atMostOnce", false),
            (None, "onceTold", true),
            (Some("lost"), "atMostOnce", false),
        ]
    );
    assert_eq!(
        runs_of(&project),
        ["contracts/orders/model/itf/now.off-DEDUP.onceTold.itf.json"]
    );
    assert!(
        (modelled.to_string())
            .contains("    DEDUP  guards told (onceTold): breaks in now (3 steps)\n"),
        "{modelled}"
    );
}

/// A `bool` constant that is `true` and used before no `implies` is no
/// switch: it is said in a note, which is no warning and no failure.
#[test]
fn a_bool_constant_that_is_no_switch_is_noted_and_breaks_nothing() {
    let checked = SWITCHED
        .replace(
            "  const NOOP: bool\n",
            "  const NOOP: bool\n  const CHECKED: bool\n",
        )
        .replace(
            "NOOP implies true,",
            "NOOP implies true, if (CHECKED and true) true else true,",
        )
        .replace("NOOP = true,", "NOOP = true, CHECKED = true,")
        .replace(
            "NOOP = false, FAULTS = Set(\"lost\")",
            "NOOP = false, CHECKED = true, FAULTS = Set(\"lost\")",
        )
        .replace(
            "NOOP = false, FAULTS = Set())",
            "NOOP = false, CHECKED = false, FAULTS = Set())",
        );
    let noted = |scenes: &[&str]| {
        let project = of_switches(scenes);
        project.write("contracts/orders/orders.qnt", &checked);
        let modelled = project.own_modelled(&finds(&[])).unwrap();
        assert!(!modelled.breaks(), "a note is no break");
        let told = modelled.to_string();
        let notes = told.lines().filter(|line| line.starts_with("note: "));
        notes.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(
        noted(&[]),
        [
            "note: CHECKED is `true` and the model uses it, but before no `implies`: it is no \
          switch, so no run turns it off alone, and nothing tells what it guards. Write what \
          holds only with it as `CHECKED implies …`, or leave it if it is no check."
        ]
    );
    let [note] = &noted(&["lost", "bare"])[..] else {
        panic!("one note");
    };
    assert!(
        note.starts_with("note: CHECKED is `true` in now, lost and the model uses it"),
        "{note}"
    );

    let told = (of_switches(&["lost", "bare"]).own_modelled(&finds(&[])))
        .unwrap()
        .to_string();
    assert!(
        !told.contains("note: "),
        "DEDUP and NOOP are switches: {told}"
    );
}

/// A contract whose specification has no switch is tried and told as
/// before one was turned off.
#[test]
fn a_specification_with_no_switch_has_nothing_turned_off() {
    let project = of_scenes();
    let (asked, modelled) = offs_asked(&project, &finds(&[]));
    assert_eq!(asked, [] as [&str; 0]);
    assert!(!modelled.to_string().contains("switch"));
    assert!(
        kept_of(&project)
            .iter()
            .all(|line| line.get("off").is_none())
    );
}

/// What the simulator was asked: the module, the invariants, and in how
/// many steps.
type Asked = Vec<(String, Vec<String>, usize)>;

/// What `simulates` is asked as the contract of [`of_scenes`] is tried,
/// in an order that is the same each time, and what it finds.
fn asked_of(simulates: &Simulates<'_>) -> (Asked, Modelled) {
    let asked = Mutex::new(Vec::new());
    let heard = |within: &Path, args: &[String]| {
        let told = |option: &str| args.iter().find_map(|arg| arg.strip_prefix(option));
        let invariants = invariants(args).into_iter().map(str::to_owned);
        asked.lock().unwrap().push((
            told("--main=").unwrap().to_owned(),
            invariants.collect(),
            told("--max-steps=").unwrap().parse().unwrap(),
        ));
        simulates(within, args)
    };
    let modelled = of_scenes().own_modelled(&heard).unwrap();
    let mut asked = asked.into_inner().unwrap();
    asked.sort();
    (asked, modelled)
}

/// A module in which nothing breaks is one run of Quint for all its
/// `val`s. Where one breaks, Quint names it: it is searched on from that
/// run, and not from the start again, and the rest are tried without it.
#[test]
fn the_vals_of_a_module_are_asked_for_at_once() {
    let both = || vec!["atMostOnce".to_owned(), "onceTold".to_owned()];
    let one = |val: &str| vec![val.to_owned()];
    let of = |module: &str, invariants: Vec<String>, steps| (module.to_owned(), invariants, steps);

    let (asked, modelled) = asked_of(&finds(&[]));
    assert!(!modelled.breaks());
    let modules = ["calm", "late", "lost", "now"];
    assert_eq!(asked, modules.map(|module| of(module, both(), 20)));

    let (asked, modelled) = asked_of(&finds(&["lost.atMostOnce"]));
    assert!(modelled.breaks());
    let in_lost: Asked = (asked.into_iter())
        .filter(|(module, ..)| module == "lost")
        .collect();
    assert_eq!(
        in_lost,
        [
            of("lost", one("atMostOnce"), 2),
            of("lost", both(), 20),
            of("lost", one("onceTold"), 20),
        ]
    );
}

/// Quint may print the name of what broke in another way one day: each
/// `val` of the module is then asked for alone, and the same is found.
#[test]
fn a_break_that_names_no_val_has_each_asked_for_alone() {
    let found = finds(&["lost.atMostOnce"]);
    let silent = |within: &Path, args: &[String]| found(within, args).map(|_| String::new());
    let (asked, modelled) = asked_of(&silent);
    let in_lost: Vec<(Vec<String>, usize)> = (asked.into_iter())
        .filter(|(module, ..)| module == "lost")
        .map(|(_, invariants, steps)| (invariants, steps))
        .collect();
    let one = |val: &str| vec![val.to_owned()];
    assert_eq!(
        in_lost,
        [
            (one("atMostOnce"), 2),
            (one("atMostOnce"), 20),
            (vec!["atMostOnce".to_owned(), "onceTold".to_owned()], 20),
            (one("onceTold"), 20),
        ]
    );
    let (_, named) = asked_of(&finds(&["lost.atMostOnce"]));
    let lines = |modelled: &Modelled| -> Vec<String> {
        let told = modelled.to_string();
        let lines = told.lines().filter(|line| !line.contains("vals.jsonl"));
        lines.map(str::to_owned).collect()
    };
    assert_eq!(lines(&modelled), lines(&named));
}

/// Eight jobs are done at once and no more, with those each asks for
/// once it is done; one that fails ends it with what it says.
#[test]
fn jobs_are_done_eight_at_once_with_those_they_ask_for() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let together = std::sync::Barrier::new(AT_ONCE);
    let (doing, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let work = |job: usize| {
        most.fetch_max(doing.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        // The first eight end only once all eight are being done.
        if job < AT_ONCE {
            together.wait();
        }
        doing.fetch_sub(1, Ordering::SeqCst);
        Ok(Done {
            next: if job < 24 {
                vec![job + 100]
            } else {
                Vec::new()
            },
            found: vec![job],
        })
    };
    let mut found = pooled((0..24).collect(), AT_ONCE, &work).unwrap();
    found.sort_unstable();
    let all: Vec<usize> = (0..24).chain(100..124).collect();
    assert_eq!(found, all);
    assert_eq!(most.load(Ordering::SeqCst), AT_ONCE);

    let fails = |job: usize| {
        if job == 3 {
            return Err("the third does not start".to_owned());
        }
        Ok(Done::found(job))
    };
    assert_eq!(
        pooled((0..24).collect(), AT_ONCE, &fails).unwrap_err(),
        "the third does not start"
    );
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
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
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
    assert!(vals.iter().all(|looked| !looked.ran.breaks));
    let before = vals[0].ran.of.clone();

    project.write("contracts/shared/retry.qnt", &RETRY.replace("<=", "<"));
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
    let files = own.files.as_ref().unwrap();
    assert_ne!(ValRan::sum(&files.all, "orders"), before);
}

/// What is not read is told before the simulator is asked.
#[test]
fn a_specification_whose_imports_do_not_read_is_not_tried() {
    let project = of_several();
    let circle = TYPES.replace("{\n", "{\n  import orders.* from \"../orders\"\n");
    project.write("contracts/orders/lib/types.qnt", &circle);
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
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

/// Quint itself, asked for the `val`s of a module at once: it names
/// each that the run it found breaks, so that only what broke nowhere is
/// asked for again in as many steps.
#[test]
#[ignore = "runs Quint, which npm fetches when it is not on the PATH"]
fn quint_names_each_val_that_a_run_of_several_breaks() {
    let spec = "\
module orders {
  const DEDUP: bool
  var sent: int
  var kept: int
  action init = all { sent' = 0, kept' = 0 }
  action send = all { sent' = sent + 1, kept' = if (DEDUP and kept > 0) kept else kept + 1 }
  action step = send
  val atMostOnce = kept <= 1
  val neverTwo = kept != 2
  val sentSome = sent >= 0
}
module now { import orders(DEDUP = false).* }
module guarded { import orders(DEDUP = true).* }
";
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "one", "says": "One" }, { "id": "some", "says": "Some" },
                       { "id": "two", "says": "Two" }],
        "model": { "file": "orders.qnt", "main": "now", "scenes": [{ "module": "guarded" }],
                   "properties": { "one": "atMostOnce", "some": "sentSome", "two": "neverTwo" } },
    });
    let project = Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", spec),
    ]);
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
    let temp = TempDir::new();
    let quint = Quint::found(&QUINTS, &temp).unwrap();
    let asked = Mutex::new(Vec::new());
    let simulates = |within: &Path, args: &[String]| {
        let steps = args.iter().find_map(|arg| arg.strip_prefix("--max-steps="));
        let asked_for = (invariants(args).len(), steps.unwrap().to_owned());
        asked.lock().unwrap().push(asked_for);
        quint.run(within, args).map(|output| quint.ended(&output))
    };
    let vals = vals_by(&own, &simulates).unwrap();
    let broke: Vec<(Option<&str>, &str, usize)> = (vals.iter())
        .filter(|looked| looked.ran.breaks)
        .map(|looked| {
            let ran = &looked.ran;
            (ran.scene.as_deref(), ran.val.as_str(), ran.steps.len() - 1)
        })
        .collect();
    assert_eq!(broke, [(None, "atMostOnce", 2), (None, "neverTwo", 2)]);
    assert_eq!(vals.len(), 6);
    let mut asked = asked.into_inner().unwrap();
    asked.sort();
    let of = |several: usize, steps: &str| (several, steps.to_owned());
    // Of each module once for all three; of the two that the main one's
    // run breaks, for a shorter run alone; and of the third alone.
    assert_eq!(
        asked,
        [
            of(1, "1"),
            of(1, "1"),
            of(1, "20"),
            of(3, "20"),
            of(3, "20")
        ]
    );
}

/// Quint itself, asked for a run that reaches a state: it takes
/// `not(<val>)` for an invariant, with `--mbt` and `--out-itf`, and the
/// run that breaks it is the shortest that comes to the state.
#[test]
#[ignore = "runs Quint, which npm fetches when it is not on the PATH"]
fn quint_finds_the_run_that_reaches_a_state() {
    let spec = "\
module orders {
  var sent: int
  action init = sent' = 0
  action send = sent' = sent + 1
  action step = send
  val sentSome = sent >= 0
  val sentTwice = sent == 2
  val sentBack = sent < 0
}
module now { import orders.* }
";
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "some", "says": "Some" }],
        "model": { "file": "orders.qnt", "main": "now", "properties": { "some": "sentSome" },
                   "reaches": { "some": ["sentTwice", "sentBack"] } },
    });
    let project = Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", spec),
    ]);
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
    let temp = TempDir::new();
    let quint = Quint::found(&QUINTS, &temp).unwrap();
    let simulates =
        |within: &Path, args: &[String]| quint.run(within, args).map(|output| quint.ended(&output));
    let vals = vals_by(&own, &simulates).unwrap();
    let modelled = Modelled::of(&own.name)
        .with_vals(&named, &own, vals)
        .unwrap();
    assert!(!modelled.breaks());
    let told = modelled.to_string();
    assert!(
        told.contains(
            "    reaches sentTwice, in 2 steps: step → step\n    does not reach sentBack\n"
        ),
        "{told}"
    );
    let run = project.text("contracts/orders/model/itf/now.sentTwice.itf.json");
    let run: Value = serde_json::from_str(&run).unwrap();
    let taken: Vec<&str> = (run["states"].as_array().unwrap().iter())
        .map(|state| state["mbt::actionTaken"].as_str().unwrap())
        .collect();
    // Quint names the action that `step` is, where it is one alone.
    assert_eq!(taken, ["init", "step", "step"]);
    assert!(
        !project
            .0
            .join("contracts/orders/model/itf/now.sentBack.itf.json")
            .exists()
    );
}

/// Quint itself, asked for a module made of another with a switch off:
/// it runs the module the copy of the specification ends with, and the
/// run that breaks a `val` there is kept by the module it was made of.
#[test]
#[ignore = "runs Quint, which npm fetches when it is not on the PATH"]
fn quint_runs_a_module_with_one_switch_off() {
    let spec = "\
module orders {
  const DEDUP: bool
  const NOOP: bool
  var sent: int
  action init = sent' = 0
  action send = all { DEDUP implies sent < 1, NOOP implies true, sent' = sent + 1 }
  action stay = sent' = sent
  action step = any { send, stay }
  val sentOnce = sent <= 1
}
module now {
  // As the code is.
  import orders(DEDUP = true, NOOP = true).*
}
";
    let contract = json!({
        "title": "Orders",
        "invariants": [{ "id": "once", "says": "Once" }],
        "model": { "file": "orders.qnt", "main": "now", "properties": { "once": "sentOnce" } },
    });
    let project = Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", spec),
    ]);
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
    let temp = TempDir::new();
    let quint = Quint::found(&QUINTS, &temp).unwrap();
    let simulates =
        |within: &Path, args: &[String]| quint.run(within, args).map(|output| quint.ended(&output));
    let vals = vals_by(&own, &simulates).unwrap();
    let modelled = Modelled::of(&own.name)
        .with_vals(&named, &own, vals)
        .unwrap();
    assert!(!modelled.breaks());
    let told = modelled.to_string();
    assert!(
        told.contains(
            "    DEDUP  guards once (sentOnce): breaks, in 2 steps\n    NOOP   no property \
             breaks without it\n"
        ),
        "{told}"
    );
    assert!(
        told.contains("warning: no property breaks with NOOP off, in "),
        "{told}"
    );
    let run = project.text("contracts/orders/model/itf/now.off-DEDUP.sentOnce.itf.json");
    let run: Value = serde_json::from_str(&run).unwrap();
    assert_eq!(run["#meta"]["source"], "orders.qnt");
    assert_eq!(run["states"].as_array().unwrap().len(), 3);
    assert_eq!(project.text("contracts/orders/orders.qnt"), spec);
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
    let named = crate::contracts::named::Project::of(&project.0);
    let own = crate::contracts::contract::of_model(&named, "orders", None).unwrap();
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
    assert!(vals.iter().all(|looked| looked.ran.breaks));
    assert_eq!(vals.len(), 1);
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

#[test]
fn the_runs_of_a_model_the_project_keeps_the_specification_of_are_kept_beside_it() {
    let shop = crate::map::ael::tests::Shop::apart();
    for checkout in [shop.repository(), shop.worktree("feature")] {
        let modelled = crate::testing::untouched(&checkout, || {
            let named = crate::contracts::named::Project::of(&checkout);
            let own = crate::contracts::contract::of_model(&named, "order", Some("shop")).unwrap();
            let vals = vals_by(&own, &finds(&["noDuplicateOrderHolds"])).unwrap();
            Modelled::of(&own.name)
                .with_vals(&named, &own, vals)
                .unwrap()
        });
        assert!(modelled.breaks());
        let vals = "ael/shop/specs/quint/order/model/vals.jsonl";
        assert!(
            modelled.wrote.iter().any(|wrote| wrote.file == vals),
            "{:?}",
            modelled.wrote
        );
        for wrote in &modelled.wrote {
            let kept = "ael/shop/specs/quint/order/model/";
            assert!(wrote.file.starts_with(kept), "{}", wrote.file);
            assert!(shop.root().join(&wrote.file).is_file(), "{}", wrote.file);
        }
    }
}
