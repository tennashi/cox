//! A contract whose model is searched in every state, from its doors:
//! which contract is, what is asked of TLC, and what is kept and said of
//! what it found. TLC is played here by the runs it wrote.

use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::contracts::check::model::{every_state, vals_by, vals_by_tlc};
use crate::contracts::check::tlc::tests::{FIRST, LOOP, SPEC, STUTTERING, VIOLATION, run_of};
use crate::contracts::check::tlc::{Ask, Checked};

/// The contract of [`SPEC`]: a property of every state and one of a
/// whole run, in the module as it is and in three scenes that break it.
fn contract() -> Value {
    json!({
        "title": "Print a slip",
        "invariants": [{ "id": "once", "says": "No slip is printed twice" },
                       { "id": "lands", "says": "Every slip lands" }],
        "model": {
            "file": "print.qnt", "main": "System",
            "scenes": [{ "module": "NoTimeout" }, { "module": "RetryOnTimeout" },
                       { "module": "RetryForever" }],
            "properties": { "once": "noDoublePrint", "lands": "livenessA" },
            "reaches": { "once": ["allAccounted"] },
        },
    })
}

fn project_of(contract: &Value) -> Project {
    Project::with(&[
        ("contracts/print/contract.json", &contract.to_string()),
        ("contracts/print/print.qnt", SPEC),
    ])
}

fn own(project: &Project) -> crate::contracts::contract::OfModel {
    let named = crate::contracts::named::Project::of(&project.0);
    crate::contracts::contract::of_model(&named, "print", None).unwrap()
}

/// TLC, as it found the scenes of [`SPEC`], which notes what it is asked.
fn tlc(asked: &Mutex<Vec<String>>) -> impl Fn(&Path, &Ask<'_>) -> Result<Checked, String> + '_ {
    |within: &Path, ask: &Ask<'_>| {
        assert!(within.join(ask.file).is_file());
        let kind = if ask.temporal {
            "temporal"
        } else {
            "invariant"
        };
        asked
            .lock()
            .unwrap()
            .push(format!("{} {kind} {}", ask.main, ask.holds));
        let (distinct, trace) = match (ask.main, ask.holds) {
            ("NoTimeout", "livenessA") => (1845, Some(STUTTERING)),
            ("RetryOnTimeout", "noDoublePrint") => (564, Some(VIOLATION)),
            ("RetryForever", "livenessA") => (257, Some(LOOP)),
            ("System", "not(allAccounted)") => (1, Some(FIRST)),
            ("System", _) => (5403, None),
            (_, _) => (1845, None),
        };
        Ok(Checked {
            distinct,
            run: trace.map(|trace| run_of(trace, ask.main)),
        })
    }
}

const VALS: &str = "contracts/print/model/vals.jsonl";

#[test]
fn a_model_with_a_temporal_property_is_searched_in_every_state() {
    let project = project_of(&contract());
    assert!(every_state(&own(&project)));

    let mut safe = contract();
    safe["invariants"].as_array_mut().unwrap().truncate(1);
    safe["model"]["properties"] = json!({ "once": "noDoublePrint" });
    let by_default = project_of(&safe);
    assert!(!every_state(&own(&by_default)), "the simulator, as before");
    safe["model"]["checker"] = json!("tlc");
    assert!(
        every_state(&own(&project_of(&safe))),
        "when the contract says so"
    );
}

#[test]
fn each_val_is_asked_of_tlc_in_each_module_and_what_it_found_is_kept() {
    let project = project_of(&contract());
    let named = crate::contracts::named::Project::of(&project.0);
    let own = own(&project);
    let asked = Mutex::new(Vec::new());
    let vals = vals_by_tlc(&own, &tlc(&asked)).unwrap();
    assert_eq!(
        *asked.lock().unwrap(),
        [
            "System temporal livenessA",
            "System invariant noDoublePrint",
            "NoTimeout temporal livenessA",
            "NoTimeout invariant noDoublePrint",
            "RetryOnTimeout temporal livenessA",
            "RetryOnTimeout invariant noDoublePrint",
            "RetryForever temporal livenessA",
            "RetryForever invariant noDoublePrint",
            // Where the property holds, the state it speaks of.
            "System invariant not(allAccounted)",
            "NoTimeout invariant not(allAccounted)",
            "RetryForever invariant not(allAccounted)",
        ]
    );
    let modelled = Modelled::of(&own.name)
        .with_vals(&named, &own, vals)
        .unwrap();
    assert!(modelled.breaks());
    let said = modelled.to_string();
    for line in [
        "  lands (livenessA)     breaks in 2 of 4: NoTimeout, RetryForever",
        "  once (noDoublePrint)  breaks in 1 of 4: RetryOnTimeout",
        "    lands (livenessA)     breaks, in 5 steps, after which nothing more happens",
        "    once (noDoublePrint)  breaks, in 6 steps",
        "    lands (livenessA)     breaks, in 9 steps, the last of which leads back to the state \
         after step 6, forever",
        "      9. reject",
    ] {
        assert!(
            said.contains(&format!("{line}\n")),
            "{line}\nis not in\n{said}"
        );
    }

    let kept = project.text(VALS);
    let lines: Vec<Value> = (kept.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let of = |scene: Option<&str>, val: &str| {
        let scene = scene.map_or(Value::Null, Value::from);
        let mut lines = lines.iter();
        lines
            .find(|line| line["val"] == val && *line.get("scene").unwrap_or(&Value::Null) == scene)
            .unwrap()
    };
    let holds = of(None, "livenessA");
    assert_eq!(
        (
            &holds["breaks"],
            &holds["distinct_states"],
            &holds["checker"]
        ),
        (&json!(false), &json!(5403), &json!("tlc"))
    );
    assert_eq!(holds.get("ending"), None);
    assert_eq!(holds.get("steps"), None);
    assert_eq!(
        of(Some("RetryOnTimeout"), "noDoublePrint")["ending"],
        "violation"
    );
    let stops = of(Some("NoTimeout"), "livenessA");
    assert_eq!(stops["ending"], "stuttering");
    assert_eq!(stops["steps"].as_array().unwrap().len(), 6);
    assert_eq!(stops["steps"][2]["action"], "requestPrint");
    assert_eq!(
        stops["steps"][2]["state"]["Oes::slips"],
        "Map(1 -> { state: Printing, retriesLeft: 0, attempt: 1 })"
    );
    assert_eq!(
        of(Some("RetryForever"), "livenessA")["ending"],
        json!({ "loop_to": 6 })
    );
    // No run as Quint's simulator writes one is kept of TLC's.
    assert!(lines.iter().all(|line| line.get("itf").is_none()));
    let reached = lines.iter().find(|line| line["seeks"] == "reach").unwrap();
    assert_eq!(
        (&reached["val"], &reached["reached"], reached.get("ending")),
        (&json!("allAccounted"), &json!(true), None)
    );

    // The same again changes no file.
    let before = project.files();
    let vals = vals_by_tlc(&own, &tlc(&Mutex::new(Vec::new()))).unwrap();
    Modelled::of(&own.name)
        .with_vals(&named, &own, vals)
        .unwrap();
    assert_eq!(project.files(), before);
}

#[test]
fn a_temporal_property_left_to_the_simulator_is_refused_before_anything_is_asked() {
    let mut said = contract();
    said["model"]["checker"] = json!("sim");
    let project = project_of(&said);
    let own = own(&project);
    assert!(!every_state(&own));
    let never = |_: &Path, _: &[String]| panic!("the simulator is asked");
    let Err(Refused::Asked { problems }) = vals_by(&own, &never) else {
        panic!("it is tried");
    };
    assert_eq!(
        problems,
        [
            "model.checker is `sim`, and livenessA is a `temporal`, which the simulator cannot \
          break: leave `checker` out, or say `tlc`"
        ]
    );
}
