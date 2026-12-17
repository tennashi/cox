//! A trace as a check sees it, and a check's file as the page is told it.

use super::checked::{Against, CheckFile};
use super::*;

const RETRY: &str = include_str!("../fixtures/order-retry.itf.json");
const HELD: &str = include_str!("../fixtures/order-held.itf.json");
const CONTRACT: &str = include_str!("../../contract/fixtures/order.json");

impl Project {
    fn tag(&self, name: &str) -> String {
        match told(&self.0, name, None) {
            Told::Drawn { tag, .. } | Told::Invalid { tag, .. } => tag,
            other => panic!("{name} has no tag: {other:?}"),
        }
    }
}

/// The order trace, its contract, and a check of the one against the
/// other that found a breach at step 9 and could not tell at step 6.
fn checked_project() -> Project {
    let project = Project::with(&[
        ("contracts/order/runs/lost.json", ORDER),
        ("contracts/order/contract.json", CONTRACT),
    ]);
    project.write(
        "contracts/order/runs/lost.check.json",
        &checked::text(&Written::One(a_check())),
    );
    project
}

fn a_check() -> CheckFile {
    CheckFile {
        contract: Against {
            name: "order".to_owned(),
            file: "contracts/order/contract.json".to_owned(),
            sha256: checked::sha256(CONTRACT.as_bytes()),
        },
        trace: vec![Hashed {
            file: "contracts/order/runs/lost.json".to_owned(),
            sha256: checked::sha256(ORDER.as_bytes()),
        }],
        by_hand: false,
        verdict: CheckSaid {
            is: Judged::NonConformant,
            at: Some(9),
            reason: "The retry led elsewhere than `retry-after-commit` says.".to_owned(),
        },
        exercises: vec![
            Exercise {
                steps: [1, 6],
                cell: "absent/none/lost-answer".to_owned(),
                rule: "lost-after-commit".to_owned(),
                is: Judged::Conformant,
                why: Ruled::AsExpected,
                at: None,
                expected: Some("placed/unknown".to_owned()),
                observed: Some("placed/unknown".to_owned()),
                says: "As the rule says.".to_owned(),
            },
            Exercise {
                steps: [7, 9],
                cell: "placed/unknown/retry".to_owned(),
                rule: "retry-after-commit".to_owned(),
                is: Judged::NonConformant,
                why: Ruled::Differs,
                at: Some(9),
                expected: Some("placed/placed".to_owned()),
                observed: Some("placed/none".to_owned()),
                says: "The rule leads to placed/placed: the run stood at placed/none.".to_owned(),
            },
        ],
        ways: vec![WayJudged {
            steps: [6, 9],
            way: "retry-same-key".to_owned(),
            is: Judged::Conformant,
            why: Timed::InTime,
            at: None,
            took: Some("1006–1018 ms".to_owned()),
            within: Some("24h".to_owned()),
            says: "Out in time.".to_owned(),
        }],
        given: vec![GivenJudged {
            invariant: "one-order-per-key".to_owned(),
            is: Judged::Conformant,
            from: GivenFrom::Verdict,
            at: Some(9),
            says: "Key k1 holds one order.".to_owned(),
            of: None,
        }],
        findings: vec![
            Finding {
                at: Some(6),
                is: FindingIs::TimeoutWithoutFault,
                cell: None,
                says: "The client gave up with no fault seen.".to_owned(),
            },
            Finding {
                at: None,
                is: FindingIs::Nothing,
                cell: None,
                says: "Of the whole run.".to_owned(),
            },
        ],
        evidence: Vec::new(),
    }
}

/// The marks the check of [`a_check`] leaves on the order trace.
const CHECKED: [(usize, Mark); 4] = [
    (6, Mark::Kept),
    (6, Mark::Doubt),
    (9, Mark::Breach),
    (9, Mark::Kept),
];

fn marks(trace: &Trace) -> Vec<(usize, Mark)> {
    trace
        .steps
        .iter()
        .enumerate()
        .flat_map(|(n, step)| step.marks.iter().map(move |mark| (n, *mark)))
        .filter(|(_, mark)| matches!(mark, Mark::Kept | Mark::Breach | Mark::Doubt))
        .collect()
}

#[test]
fn a_checks_file_is_no_trace() {
    let project = checked_project();
    let names: Vec<String> = project
        .listing()
        .traces
        .into_iter()
        .map(|trace| trace.name)
        .collect();
    assert_eq!(names, ["order/lost"]);
    assert_eq!(names, super::names(&project.0));

    // Alone, it is no trace of the project either.
    let alone = Project::new();
    alone.write(
        "contracts/order/runs/lost.check.json",
        &checked::text(&Written::One(a_check())),
    );
    assert!(!any(&alone.0));
    assert_eq!(alone.listing().traces, []);
    assert!(matches!(
        told(&alone.0, "order.check", None),
        Told::Missing { .. }
    ));
}

#[test]
fn a_check_that_stands_is_told_as_its_file_says_with_its_steps_marked() {
    let project = checked_project();
    let trace = project.drawn("order/lost");
    assert_eq!(
        trace.check,
        Some(Check {
            file: "contracts/order/runs/lost.check.json".to_owned(),
            stands: Stands::Current,
            contract: Some("order".to_owned()),
            contract_href: Some("cox://contract/#order".to_owned()),
            is: Some(Judged::NonConformant),
            at: Some(9),
            reason: Some("The retry led elsewhere than `retry-after-commit` says.".to_owned()),
            // What it found conformant is at the step that showed it:
            // where the party learned, or left the unknown situation.
            steps: [
                (
                    6,
                    Judged::Conformant,
                    Some("lost-after-commit"),
                    "As the rule says."
                ),
                (
                    6,
                    Judged::Inconclusive,
                    None,
                    "The client gave up with no fault seen."
                ),
                (
                    9,
                    Judged::NonConformant,
                    Some("retry-after-commit"),
                    "The rule leads to placed/placed: the run stood at placed/none."
                ),
                (
                    9,
                    Judged::Conformant,
                    Some("retry-same-key"),
                    "Out in time."
                ),
                (
                    9,
                    Judged::Conformant,
                    Some("one-order-per-key"),
                    "Key k1 holds one order."
                ),
            ]
            .map(|(at, is, of, says)| Noted {
                at,
                is,
                of: of.map(str::to_owned),
                says: says.to_owned(),
                who: None,
            })
            .to_vec(),
            bindings: Vec::new(),
        })
    );
    assert_eq!(marks(&trace), CHECKED);
    // The trace's own verdict is its own still.
    assert_eq!(
        trace.verdict.map(|verdict| verdict.is),
        Some(Judged::Conformant)
    );

    let value = serde_json::to_value(project.drawn("order/lost").check).unwrap();
    assert_eq!(value["stands"], json!({ "is": "current" }));
    assert_eq!(value["is"], "non_conformant");
    assert_eq!(
        value["steps"][0],
        json!({ "at": 6, "is": "conformant", "of": "lost-after-commit", "says": "As the rule says." })
    );
}

#[test]
fn a_trace_with_no_check_is_told_none() {
    let project = Project::with(&[("traces/order.json", ORDER)]);
    let trace = project.drawn("order");
    assert_eq!(trace.check, None);
    assert_eq!(marks(&trace), []);
    let value = serde_json::to_value(&trace).unwrap();
    assert_eq!(value["check"], Value::Null);
}

#[test]
fn a_check_is_stale_once_its_trace_or_its_contract_changed() {
    let stands = |project: &Project| project.drawn("order/lost").check.unwrap().stands;

    // The trace changed: its steps' numbers are another trace's, so none
    // is marked and the verdict names no step.
    let project = checked_project();
    project.write(
        "contracts/order/runs/lost.json",
        &edited(ORDER, |trace| trace["title"] = json!("Another title")),
    );
    let trace = project.drawn("order/lost");
    let check = trace.check.clone().unwrap();
    assert_eq!(
        check.stands,
        Stands::Stale {
            trace: true,
            contract: false,
            contracts: Vec::new(),
        }
    );
    assert_eq!(check.is, Some(Judged::NonConformant));
    assert_eq!(check.at, None);
    assert_eq!(check.steps, []);
    assert_eq!(marks(&trace), []);
    assert_eq!(
        serde_json::to_value(&check.stands).unwrap(),
        json!({ "is": "stale", "trace": true, "contract": false })
    );

    // The contract changed: the steps are the trace's still.
    let project = checked_project();
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    let trace = project.drawn("order/lost");
    assert_eq!(
        trace.check.as_ref().unwrap().stands,
        Stands::Stale {
            trace: false,
            contract: true,
            contracts: Vec::new(),
        }
    );
    assert_eq!(marks(&trace), CHECKED);

    // Both.
    project.write("contracts/order/runs/lost.json", &format!("{ORDER}\n"));
    assert_eq!(
        stands(&project),
        Stands::Stale {
            trace: true,
            contract: true,
            contracts: Vec::new(),
        }
    );
}

#[test]
fn a_check_seen_through_a_lens_is_stale_once_the_lens_changed() {
    let mut check = a_check();
    check.trace = vec![
        Hashed {
            file: "contracts/order/runs/order-retry.itf.json".to_owned(),
            sha256: checked::sha256(RETRY.as_bytes()),
        },
        Hashed {
            file: "contracts/order/runs/order.lens.json".to_owned(),
            sha256: checked::sha256(LENS.as_bytes()),
        },
    ];
    let project = Project::with(&[
        ("contracts/order/runs/order-retry.itf.json", RETRY),
        ("contracts/order/runs/order.lens.json", LENS),
        ("contracts/order/contract.json", CONTRACT),
        (
            "contracts/order/runs/order-retry.check.json",
            &checked::text(&Written::One(check.clone())),
        ),
    ]);
    assert_eq!(
        project.drawn("order/order-retry").check.unwrap().stands,
        Stands::Current
    );
    project.write(
        "contracts/order/runs/order.lens.json",
        &edited(LENS, |lens| lens["title"] = json!("Another title")),
    );
    assert_eq!(
        project.drawn("order/order-retry").check.unwrap().stands,
        Stands::Stale {
            trace: true,
            contract: false,
            contracts: Vec::new(),
        }
    );
}

#[test]
fn a_check_whose_contract_is_gone_or_that_does_not_read_cannot_be_told() {
    let project = checked_project();
    std::fs::remove_file(project.0.join("contracts/order/contract.json")).unwrap();
    let trace = project.drawn("order/lost");
    let check = trace.check.clone().unwrap();
    assert_eq!(
        check.stands,
        Stands::Unknown {
            why: "the contract order is gone, or does not read".to_owned()
        }
    );
    // What it found is told, with no step marked, and the contract it
    // names leads nowhere.
    assert_eq!(check.is, Some(Judged::NonConformant));
    assert_eq!(
        (check.contract.as_deref(), check.contract_href),
        (Some("order"), None)
    );
    assert_eq!((check.at, check.steps.len()), (None, 0));
    assert_eq!(marks(&trace), []);

    // A file of another form, as an older Cox's or a hand's, is no
    // verdict at all: the trace draws all the same.
    for text in [
        "{",
        r#"{ "verdict": { "is": "conformant", "reason": "by hand" } }"#,
    ] {
        let project = checked_project();
        project.write("contracts/order/runs/lost.check.json", text);
        let trace = project.drawn("order/lost");
        let check = trace.check.clone().unwrap();
        assert!(
            matches!(&check.stands, Stands::Unknown { why }
                if why.starts_with("the check's file does not read: ")),
            "{check:?}"
        );
        assert_eq!(
            (check.contract, check.is, check.reason, check.steps.len()),
            (None, None, None, 0)
        );
        assert_eq!(marks(&trace), []);
        assert_eq!(
            trace.verdict.map(|verdict| verdict.is),
            Some(Judged::Conformant)
        );
    }
}

#[test]
fn a_page_that_has_a_trace_is_told_it_again_once_its_check_or_a_contract_changed() {
    let project = Project::with(&[
        ("contracts/order/runs/lost.json", ORDER),
        ("contracts/order/contract.json", CONTRACT),
    ]);
    let unchecked = project.tag("order/lost");
    assert_eq!(
        told(&project.0, "order/lost", Some(&unchecked)),
        Told::Same {
            tag: unchecked.clone()
        }
    );
    project.write(
        "contracts/order/runs/lost.check.json",
        &checked::text(&Written::One(a_check())),
    );
    let checked = project.tag("order/lost");
    assert_ne!(checked, unchecked);
    // Another trace's check is not this one's.
    project.write(
        "contracts/order/runs/other.check.json",
        &checked::text(&Written::One(a_check())),
    );
    assert_eq!(project.tag("order/lost"), checked);
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    let stale = project.tag("order/lost");
    assert_ne!(stale, checked);
    std::fs::remove_file(project.0.join("contracts/order/runs/lost.check.json")).unwrap();
    assert_ne!(project.tag("order/lost"), stale);
}

#[test]
fn a_check_is_written_as_it_reads_and_the_same_each_time() {
    let check = a_check();
    let text = checked::text(&Written::One(check.clone()));
    assert!(text.ends_with("}\n"));
    assert_eq!(text, checked::text(&Written::One(check.clone())));
    let project = Project::new();
    project.write("contracts/order/runs/lost.check.json", &text);
    let file = checked::file_of(&project.0.join("contracts/order/runs"), "lost");
    assert_eq!(checked::before(&file), Some(Written::One(check)));
    // What is not there is left out, not null.
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value["exercises"][0],
        json!({
            "steps": [1, 6], "cell": "absent/none/lost-answer", "rule": "lost-after-commit",
            "is": "conformant", "why": "as_expected",
            "expected": "placed/unknown", "observed": "placed/unknown", "says": "As the rule says."
        })
    );
    assert_eq!(
        value["findings"][1],
        json!({ "is": "nothing", "says": "Of the whole run." })
    );
    project.write("contracts/order/runs/lost.check.json", "{");
    assert_eq!(checked::before(&file), None);
    assert_eq!(
        checked::before(&checked::file_of(
            &project.0.join("contracts/order/runs"),
            "none"
        )),
        None
    );
}

#[test]
fn a_binding_names_a_fact_and_an_actor_of_its_trace_and_tells_each_event_one_way() {
    assert_eq!(
        problems_with(|trace| {
            let contract = &mut trace["contract"];
            contract["name"] = json!(" ");
            contract["state"]["fact"] = json!("stock");
            contract["view"]["of"] = json!("courier");
            contract["events"]["place"]["loses"] = json!("answer");
            contract["events"]["retry"] = json!({});
            contract["events"]["cancel"] = json!({ "does": [] });
        }),
        [
            "contract.name: a binding names its contract",
            "contract.state.fact: no fact `stock`",
            "contract.view.of: no actor `courier`",
            "contract.events.cancel.does: say what the step that takes it is called, `*` for any \
             run of characters",
            "contract.events.place: an event is told by `does` or by `loses`, one of them: it \
             says both",
            "contract.events.retry: an event is told by `does` or by `loses`, one of them: it \
             says neither",
        ]
    );
    let unknown = problems_with(|trace| trace["contract"]["extra"] = json!(1));
    assert!(
        unknown[0].starts_with("unknown field `extra`"),
        "{unknown:?}"
    );
    let lost =
        problems_with(|trace| trace["contract"]["events"]["place"] = json!({ "loses": "all" }));
    assert!(lost[0].starts_with("unknown variant `all`"), "{lost:?}");
}

#[test]
fn a_lenss_binding_names_an_actor_whose_belief_of_the_fact_it_reads() {
    assert_eq!(
        lens_problems_with(|lens| lens["contract"]["view"]["of"] = json!("api")),
        [
            "order.lens.json: contract.view.of: the lens reads no belief of `api` about `order`: \
          give the actor `believes.order`"
        ]
    );
    assert_eq!(
        lens_problems_with(|lens| {
            lens["contract"]["state"]["fact"] = json!("stock");
            lens["contract"]["events"]["place"] = json!({});
        }),
        [
            "order.lens.json: contract.state.fact: no fact `stock`",
            "order.lens.json: contract.events.place: an event is told by `does` or by `loses`, \
             one of them: it says neither",
        ]
    );
}

#[test]
fn a_cox_trace_is_seen_through_its_binding() {
    let project = Project::with(&[("traces/order.json", ORDER)]);
    let seen = project.observed("order").unwrap();
    assert_eq!((seen.name.as_str(), seen.stem.as_str()), ("order", "order"));
    assert_eq!(
        seen.files,
        [Hashed {
            file: "traces/order.json".to_owned(),
            sha256: checked::sha256(ORDER.as_bytes()),
        }]
    );
    assert_eq!(seen.carrier(), "traces/order.json");
    assert_eq!(
        (seen.shelf.within.as_path(), &seen.shelf.repository),
        (&*project.0, &None)
    );
    assert_eq!(seen.commit.as_deref(), Some("3a4fe4ef"));
    assert_eq!(seen.status, None);
    assert_eq!(seen.clock, Clock::Millis);
    assert_eq!(
        seen.verdict
            .as_ref()
            .map(|verdict| (verdict.is, verdict.at)),
        Some((Judged::Conformant, Some(9)))
    );

    let binding = &seen.binding;
    assert_eq!(
        (
            binding.contract.as_str(),
            binding.fact.as_str(),
            binding.party.as_str()
        ),
        ("order", "order", "client")
    );
    assert_eq!(binding.view.none.as_deref(), Some("none"));
    assert_eq!(binding.view.unknown.as_deref(), Some("unknown"));
    assert_eq!(binding.verdict_for, ["one-order-per-key"]);
    let event = |id: &str| {
        &binding
            .events
            .iter()
            .find(|(event, _)| event == id)
            .unwrap()
            .1
    };
    assert!(event("retry").does("retry with the same key"));
    assert!(!event("place").does("retry with the same key"));
    assert_eq!(event("lost-answer"), &Telling::Loses(Lost::Answer));

    let step = |n: usize| &seen.steps[n];
    assert_eq!(seen.steps.len(), 10);
    assert_eq!(
        step(0),
        &Seen {
            label: "start".to_owned(),
            by: None,
            time: Some((0.0, 0.0)),
            unordered: false,
            truth: Some("absent".to_owned()),
            belief: Believed::Nothing,
            waiting: Vec::new(),
        }
    );
    assert_eq!(
        step(1),
        &Seen {
            label: "POST /orders".to_owned(),
            by: Some("client".to_owned()),
            time: Some((997.0, 1003.0)),
            unordered: false,
            truth: Some("absent".to_owned()),
            belief: Believed::Pending,
            waiting: Vec::new(),
        }
    );
    let believed: Vec<&Believed> = seen.steps.iter().map(|step| &step.belief).collect();
    assert_eq!(believed[5..7], [&Believed::Pending, &Believed::Unknown]);
    assert_eq!(believed[9], &Believed::Claims("placed".to_owned()));
    assert_eq!(step(2).truth.as_deref(), Some("absent"));
    assert_eq!(step(3).truth.as_deref(), Some("placed"));

    assert_eq!(
        seen.messages,
        [
            ("req1", "client", "api", 1, vec![2], None),
            ("res1", "api", "client", 4, vec![], Some(5)),
            ("req2", "client", "api", 7, vec![8], None),
            ("res2", "api", "client", 8, vec![9], None),
        ]
        .map(|(id, from, to, sent, delivered, lost)| Carried {
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            sent,
            delivered,
            lost,
        })
    );
}

#[test]
fn a_quint_run_is_seen_through_its_lenss_binding() {
    let project = Project::with(&[
        ("traces/order-retry.itf.json", RETRY),
        ("traces/order-held.itf.json", HELD),
        ("traces/order.lens.json", LENS),
    ]);
    let seen = project.observed("order-retry").unwrap();
    assert_eq!(
        seen.files,
        [
            Hashed {
                file: "traces/order-retry.itf.json".to_owned(),
                sha256: checked::sha256(RETRY.as_bytes()),
            },
            Hashed {
                file: "traces/order.lens.json".to_owned(),
                sha256: checked::sha256(LENS.as_bytes()),
            },
        ]
    );
    assert_eq!(seen.carrier(), "traces/order.lens.json");
    // Quint says the invariant it was asked for was violated: what a
    // check makes of that is the check's.
    assert_eq!(seen.status.as_deref(), Some("violation"));
    assert_eq!(seen.commit, None);
    assert_eq!(seen.clock, Clock::Millis);
    assert_eq!(seen.binding.verdict_for, Vec::<String>::new());

    let line = |n: usize| {
        let step = &seen.steps[n];
        (
            step.label.as_str(),
            step.by.as_deref(),
            step.time,
            step.truth.as_deref(),
            &step.belief,
        )
    };
    assert_eq!(seen.steps.len(), 19);
    let (pending, unknown) = (Believed::Pending, Believed::Unknown);
    // The model's clock counts seconds.
    assert_eq!(
        line(4),
        (
            "clientSend",
            Some("client"),
            Some((4000.0, 4000.0)),
            Some("absent"),
            &pending
        )
    );
    assert_eq!(
        line(5),
        (
            "apiHandle",
            Some("api"),
            Some((5000.0, 5000.0)),
            Some("placed"),
            &pending
        )
    );
    assert_eq!(
        line(10),
        (
            "clientTimeout",
            Some("client"),
            Some((10000.0, 10000.0)),
            Some("placed"),
            &unknown
        )
    );
    assert_eq!(
        line(18),
        (
            "clientReceive",
            Some("client"),
            Some((18000.0, 18000.0)),
            Some("placed"),
            &Believed::Claims("placed".to_owned())
        )
    );
    let carried: Vec<_> = seen
        .messages
        .iter()
        .map(|message| {
            (
                message.from.as_str(),
                message.sent,
                message.delivered.as_slice(),
                message.lost,
            )
        })
        .collect();
    assert_eq!(
        carried,
        [
            ("client", 4, &[5][..], None),
            ("api", 5, &[], Some(6)),
            ("client", 12, &[14], None),
            ("api", 14, &[18], None),
        ]
    );
}

#[test]
fn a_quint_run_that_ends_while_the_party_waits_is_seen_so() {
    let project = Project::with(&[
        ("traces/order-held.itf.json", HELD),
        ("traces/order.lens.json", LENS),
    ]);
    // Every retry is lost, and the client waits at the end.
    let held = project.observed("order-held").unwrap();
    assert_eq!(held.status.as_deref(), Some("ok"));
    assert_eq!(held.steps.len(), 21);
    assert_eq!(held.steps[20].belief, Believed::Pending);
    let lost: Vec<_> = held
        .messages
        .iter()
        .map(|message| (message.sent, message.lost))
        .collect();
    assert_eq!(
        lost,
        [(2, None), (3, Some(4)), (8, Some(9)), (15, Some(17))]
    );
}

#[test]
fn another_actor_that_waits_on_the_fact_is_seen_waiting() {
    let project = Project::with(&[(
        "traces/order.json",
        &edited(ORDER, |trace| {
            trace["steps"][1]["believes"] = json!({ "order": { "pending": { "until": 2000 } } });
            trace["steps"][2]["believes"] = json!({ "order": "placed" });
        }),
    )]);
    let seen = project.observed("order").unwrap();
    let waiting: Vec<&[String]> = seen.steps.iter().map(|step| &step.waiting[..]).collect();
    assert_eq!(waiting[1], [] as [&str; 0]);
    assert_eq!(waiting[2], ["api"]);
    assert_eq!(waiting[3], [] as [&str; 0]);
}

#[test]
fn a_traces_times_are_seen_in_milliseconds_whatever_it_counts_in() {
    let times = |edit: &dyn Fn(&mut Value)| {
        let project = Project::with(&[("traces/order.json", &edited(ORDER, edit))]);
        let seen = project.observed("order").unwrap();
        (seen.clock, seen.steps[1].time, seen.steps[6].time)
    };
    let untimed = |trace: &mut Value| {
        trace["start"].as_object_mut().unwrap().remove("at");
        for step in trace["steps"].as_array_mut().unwrap() {
            step.as_object_mut().unwrap().remove("at");
            if let Some(order) = step
                .pointer_mut("/believes/order")
                .filter(|order| order.is_object())
            {
                for waits in order.as_object_mut().unwrap().values_mut() {
                    waits.as_object_mut().unwrap().remove("until");
                }
            }
        }
    };
    assert_eq!(
        times(&|trace| trace["time"] = json!({ "unit": "us" })),
        (Clock::Millis, Some((0.997, 1.003)), Some((5.997, 6.003)))
    );
    assert_eq!(
        times(&|trace| trace["time"] = json!({ "unit": "s" })),
        (
            Clock::Millis,
            Some((997_000.0, 1_003_000.0)),
            Some((5_997_000.0, 6_003_000.0))
        )
    );
    assert_eq!(
        times(&|trace| trace["time"] = json!({ "unit": "tick" })),
        (Clock::Ticks, None, None)
    );
    assert_eq!(times(&untimed), (Clock::Untimed, None, None));
    // Dates count from 1970: what is measured is between two of them.
    let (clock, sent, timed_out) = times(&|trace| {
        untimed(trace);
        trace["start"]["at"] = json!("2026-12-15T05:33:00Z");
        trace["steps"][0]["at"] = json!("2026-12-15T05:33:01.250Z");
        trace["steps"][5]["at"] = json!(["2026-12-15T05:33:06Z", "2026-12-15T05:33:06.500Z"]);
    });
    let (sent, timed_out) = (sent.unwrap(), timed_out.unwrap());
    assert_eq!(clock, Clock::Millis);
    assert_eq!(sent.0, sent.1);
    assert_eq!(
        (timed_out.0 - sent.0, timed_out.1 - sent.0),
        (4750.0, 5250.0)
    );
}

#[test]
fn a_trace_that_cannot_be_checked_says_why() {
    let project = Project::with(&[
        ("traces/order.json", ORDER),
        ("traces/lease.json", LEASE),
        ("traces/model.itf.json", ITF),
        ("traces/order-retry.itf.json", RETRY),
        (
            "traces/order.lens.json",
            &edited(LENS, |lens| {
                lens.as_object_mut().unwrap().remove("contract");
            }),
        ),
        ("traces/broken.json", "{"),
    ]);
    assert_eq!(
        project.observed("orders").unwrap_err(),
        Unobserved::Missing {
            names: ["broken", "lease", "model", "order", "order-retry"]
                .map(str::to_owned)
                .to_vec()
        }
    );
    // A trace of its own form says where its binding goes: in itself.
    assert_eq!(
        project.observed("lease").unwrap_err(),
        Unobserved::Unbound {
            file: "traces/lease.json".to_owned(),
            lens: None
        }
    );
    // ITF through a lens: in the lens. With none: there is nowhere yet.
    assert_eq!(
        project.observed("order-retry").unwrap_err(),
        Unobserved::Unbound {
            file: "traces/order-retry.itf.json".to_owned(),
            lens: Some("traces/order.lens.json".to_owned())
        }
    );
    assert_eq!(
        project.observed("model").unwrap_err(),
        Unobserved::Unbound {
            file: "traces/model.itf.json".to_owned(),
            lens: None
        }
    );
    let Unobserved::Unreadable { file, problems } = project.observed("broken").unwrap_err() else {
        panic!("broken reads");
    };
    assert_eq!((file.as_str(), problems.len()), ("traces/broken.json", 1));
}

/// What the list says of the check of `name`.
#[test]
fn how_a_binding_is_written_says_both_ways_a_fault_is_told() {
    let events = BINDING
        .lines()
        .find(|line| line.starts_with("- `events`"))
        .unwrap();
    assert!(
        events.contains("A fault the trace shows as a step")
            && events.contains("is told this way")
            && events.contains("`loses` tells a fault by a lost message instead"),
        "{events}"
    );
}

fn glimpsed(project: &Project, name: &str) -> Option<Glimpse> {
    let listing = project.listing();
    let listed = listing.traces.into_iter().find(|one| one.name == name);
    match listed.expect("the trace is listed").glance {
        Glance::Reads { check, .. } => check,
        Glance::Invalid { .. } => panic!("{name} does not read"),
    }
}

#[test]
fn the_list_says_each_traces_check_beside_its_own_verdict() {
    let project = checked_project();
    project.write("traces/lease.json", LEASE);
    assert_eq!(
        glimpsed(&project, "order/lost"),
        Some(Glimpse {
            is: Some(Judged::NonConformant),
            stands: Stands::Current,
        })
    );
    assert_eq!(glimpsed(&project, "lease"), None);
    let listing = serde_json::to_value(project.listing()).unwrap();
    let order = &listing["traces"][1];
    // The trace's own verdict stays its own.
    assert_eq!(order["verdict"], "conformant");
    assert_eq!(
        order["check"],
        json!({ "is": "non_conformant", "stands": { "is": "current" } })
    );
    assert_eq!(listing["traces"][0]["check"], Value::Null);

    // A page that has the list is told it again once the contract
    // changed, and the check is out of date.
    let tag = project.listing().tag;
    assert_eq!(
        listed(&project.0, Some(&tag)),
        Traces::Same { tag: tag.clone() }
    );
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace("Place an order", "Order"),
    );
    assert_ne!(project.listing().tag, tag);
    assert_eq!(
        glimpsed(&project, "order/lost"),
        Some(Glimpse {
            is: Some(Judged::NonConformant),
            stands: Stands::Stale {
                trace: false,
                contract: true,
                contracts: Vec::new(),
            },
        })
    );

    project.write("contracts/order/runs/lost.check.json", "{");
    let unread = glimpsed(&project, "order/lost").unwrap();
    assert_eq!(unread.is, None);
    assert!(matches!(unread.stands, Stands::Unknown { .. }));
}
