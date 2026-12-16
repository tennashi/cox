//! A run of a pattern, read as the trace it stands for.

use super::*;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");
const CLIENT: &str = include_str!("../../pattern/fixtures/client.jsonl");
const API: &str = include_str!("../../pattern/fixtures/api.jsonl");

/// The run of an answer lost, done again by the resend.
const DONE_AGAIN: &str = r#"{
  "title": "The answer is lost, and the resend is done again",
  "run_of": "place-order",
  "about": { "source": "fault_injection" },
  "events": [
    { "at": 0, "event": "sent", "n": 1 },
    { "at": 3, "event": "handled", "n": 1, "how": "ran", "counts": { "order": 1, "receipt": 1 }, "answer": "201 order o1" },
    { "at": 5, "event": "answer_lost", "n": 1, "how": "silent", "note": "the Wi-Fi dropped" },
    { "at": 10000, "event": "gave_up", "n": 1 },
    { "at": 10000, "event": "sent", "n": 2 },
    { "at": 10003, "event": "handled", "n": 2, "how": "ran", "counts": { "order": 2, "receipt": 2 }, "answer": "201 order o2" },
    { "at": 10006, "event": "answered", "n": 2 }
  ]
}"#;

fn with(run: &str) -> Project {
    Project::with(&[
        ("contracts/place-order.json", PLACE_ORDER),
        ("traces/run.json", run),
    ])
}

fn drawn(run: &str) -> Trace {
    match told(&with(run).0, "run", None) {
        Told::Drawn { trace, .. } => *trace,
        other => panic!("{other:?}"),
    }
}

fn problems(project: &Project) -> Vec<String> {
    match told(&project.0, "run", None) {
        Told::Invalid { problems, .. } => problems,
        other => panic!("it reads: {other:?}"),
    }
}

#[test]
fn a_run_is_drawn_on_the_timeline_with_a_step_for_each_event() {
    let trace = drawn(DONE_AGAIN);
    assert_eq!(
        grid(&trace),
        "\
by: - | client | api | - | client | client | api | client
marks: - | - | commit,irreversible | lost | unknown | retry | commit,irreversible,verdict | differs
uncertain: - | - | - | - | - | - | - | -
truth.order: absent | absent | *once | once | once | once | *more | more
truth.receipt: 0 | 0 | *1 | 1 | 1 | 1 | *2 | 2
client.order: · | *pend<10000 ms | pend<10000 ms | pend<10000 ms | *unkn< | *pend<20000 ms | pend<20000 ms | *≠once
request 1: client -> api 'POST /orders' sent 1, delivered [2], crosses
answer 1: api -> client '201 order o1' sent 2, lost 3, crosses
request 2: client -> api 'POST /orders' sent 5, delivered [6], crosses, retries request 1
answer 2: api -> client '201 order o2' sent 6, delivered [7], crosses
verdict: non_conformant at Some(6)"
    );
}

#[test]
fn the_page_is_told_a_run_in_plain_sentences() {
    let trace = drawn(DONE_AGAIN);
    let pattern = trace.pattern.as_ref().unwrap();
    assert_eq!(
        pattern.headline,
        "The answer was lost on the way, and the resend did the work again: 2 orders and 2 \
         receipt emails."
    );
    let told: Vec<String> = pattern
        .blocks
        .iter()
        .flat_map(|block| {
            let moments = block.moments.iter().map(|moment| {
                let time = moment.time.as_deref().unwrap_or_default();
                let waited = moment.waited.as_deref().unwrap_or("-");
                format!("{} {time} ({waited}) {}", moment.step, moment.says)
            });
            std::iter::once(format!("{}: {}", block.title, block.ended)).chain(moments)
        })
        .collect();
    assert_eq!(
        told,
        [
            "1st send: No answer; gave up after 10 s",
            "1 0 ms (-) Sends the request",
            "2 3 ms (-) Does the work",
            "3 5 ms (-) The answer is lost on the way, and orders-api does not see it",
            "4 10000 ms (10 s) Gives up after 10 s with no answer",
            "2nd send: Answered after 6 ms",
            "5 10000 ms (-) Sends the same request again",
            "6 10003 ms (-) Does the work again",
            "7 10006 ms (-) Reads the answer",
        ]
    );
    let last = pattern.blocks[1].moments[2].knows.as_ref().unwrap();
    assert_eq!(
        (last.client.as_str(), last.truth.as_str(), last.differs),
        ("It was done once", "2 orders and 2 receipt emails", true)
    );
    // Each step of the pattern's page is the timeline's of that number.
    assert_eq!(trace.steps[3].note.as_deref(), Some("the Wi-Fi dropped"));
}

/// Only a run of the real client shows what the client does: a test
/// plays it.
#[test]
fn what_the_client_does_is_seen_in_a_history_of_it_alone() {
    let project = with(DONE_AGAIN);
    let taken = project.taken("real", &[("client.jsonl", CLIENT), ("api.jsonl", API)]);
    let (text, _) = taken.observed(&project.of(), None).unwrap();
    let sources = [
        (
            "history",
            "Seen",
            "Every resend of this run came after Shop gave up.",
        ),
        ("fault_injection", "Assumed", "The test sends it so."),
        ("model_check", "Assumed", "The model sends it so."),
    ];
    for (source, stands, why) in sources {
        let trace = drawn(&edited(&text, |run| run["about"]["source"] = json!(source)));
        let assumed = trace.pattern.unwrap().assumed;
        let [one_at_a_time, same_body, together, no_overlap, ..] = assumed.as_slice() else {
            panic!("{assumed:?}");
        };
        assert_eq!(
            (
                format!("{:?}", one_at_a_time.stands),
                one_at_a_time.why.as_str()
            ),
            (stands.to_owned(), why)
        );
        assert_eq!(format!("{:?}", same_body.stands), stands);
        for never_seen in [together, no_overlap] {
            assert_eq!(format!("{:?}", never_seen.stands), "Assumed");
        }
    }
    let bodiless = edited(&text, |run| {
        for event in run["events"].as_array_mut().unwrap() {
            event.as_object_mut().unwrap().remove("body");
        }
    });
    let same_body = &drawn(&bodiless).pattern.unwrap().assumed[1];
    assert_eq!(format!("{:?}", same_body.stands), "Assumed");
}

#[test]
fn a_history_of_a_run_is_taken_in_as_its_events() {
    let project = with(DONE_AGAIN);
    // Each side writes its own file, whichever is read first.
    for history in [
        [("client.jsonl", CLIENT), ("api.jsonl", API)],
        [("api.jsonl", API), ("client.jsonl", CLIENT)],
    ] {
        let taken = project.taken("real", &history);
        let (text, seen) = taken.observed(&project.of(), Some("9c1e5a0d")).unwrap();
        let run: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(run["run_of"], "place-order");
        assert_eq!(run["about"]["commit"], "9c1e5a0d");
        assert!(run.get("steps").is_none());
        let events = run["events"].as_array().unwrap().iter();
        let events: Vec<String> = events
            .map(|event| format!("{} {}", event["event"].as_str().unwrap(), event["n"]))
            .collect();
        assert_eq!(
            events,
            [
                "sent 1",
                "handled 1",
                "answer_lost 1",
                "gave_up 1",
                "sent 2",
                "handled 2",
                "answered 2",
            ]
        );
        assert_eq!(seen.first().binding.contract, "place-order");
    }

    // With no times, what is sent still comes before it is handled.
    let untimed = |text: &str| -> String {
        let lines = text.lines().map(|line| {
            let mut line: Value = serde_json::from_str(line).unwrap();
            line.as_object_mut().unwrap().remove("at");
            format!("{line}\n")
        });
        lines.collect()
    };
    let (client, api) = (untimed(CLIENT), untimed(API));
    let taken = project.taken("real", &[("api.jsonl", &api), ("client.jsonl", &client)]);
    let (text, _) = taken.observed(&project.of(), None).unwrap();
    let run: Value = serde_json::from_str(&text).unwrap();
    let place = |event: &str, n: u32| {
        let events = run["events"].as_array().unwrap();
        let found = |said: &Value| said["event"] == event && said["n"] == n;
        events.iter().position(found).unwrap()
    };
    assert!(place("sent", 1) < place("handled", 1));
    assert!(place("sent", 2) < place("handled", 2));
    assert!(place("handled", 2) < place("answered", 2));
}

#[test]
fn every_problem_of_a_run_is_told_at_once_with_its_place() {
    let wrong = edited(DONE_AGAIN, |run| {
        let events = run["events"].as_array_mut().unwrap();
        events[1]["how"] = json!("walked");
        events[1]["counts"] = json!({ "order": 1, "invoice": 1 });
        events[3].as_object_mut().unwrap().remove("n");
        events[4]["answer"] = json!("201");
        events[6]["event"] = json!("read");
    });
    assert_eq!(
        problems(&with(&wrong)),
        [
            "events[1] (handled): how is `walked`: one of `ran`, `kept`",
            "events[1] (handled): counts has no `receipt`",
            "events[1] (handled): counts has `invoice`, which is no effect of the contract",
            "events[3] (gave_up): no `n`: say which send it is about, from 1",
            "events[4] (sent): it has no `answer`",
            "events[6] (read): it is no event of a run: one of `sent`, `request_lost`, \
             `request_doubled`, `handled`, `answer_lost`, `answered`, `gave_up`, `counted`",
        ]
    );
}

#[test]
fn an_event_that_cannot_have_happened_after_those_before_it_is_a_problem() {
    let problem_with = |edit: &dyn Fn(&mut Vec<Value>)| {
        let run = edited(DONE_AGAIN, |run| {
            edit(run["events"].as_array_mut().unwrap());
        });
        problems(&with(&run))
    };
    let counts = json!({ "order": 1, "receipt": 1 });
    for (edit, problem) in [
        (
            &(|events: &mut Vec<Value>| events[4]["n"] = json!(3)) as &dyn Fn(&mut Vec<Value>),
            "events[4] (sent): n is 3: the sends are counted from 1, and this is 2",
        ),
        (
            &|events| events[2]["n"] = json!(4),
            "events[2] (answer_lost): n is 4: no `sent` before it has that n",
        ),
        (
            &|events| {
                let again = events[1].clone();
                events.insert(2, again);
            },
            "events[2] (handled): request 1 was handled or lost already: `request_doubled` says \
             that the network made a copy",
        ),
        (
            &|events| events.insert(4, json!({ "at": 10_000, "event": "answered", "n": 1 })),
            "events[4] (answered): request 1 has no answer on its way",
        ),
        (
            &|events| {
                events.remove(2);
                events.insert(3, json!({ "at": 10_000, "event": "answered", "n": 1 }));
            },
            "events[3] (answered): the client gave request 1 up before: an answer that comes \
             later is `answer_lost`",
        ),
        (
            &|events| events.push(json!({ "at": 20_000, "event": "gave_up", "n": 2 })),
            "events[7] (gave_up): the client has the answer to request 2",
        ),
        (
            &|events| events.push(json!({ "at": 10_007, "event": "counted", "counts": counts })),
            "events[7] (counted): counts went down: count what was made so far, one that is \
             gone since too",
        ),
        (
            &|events| events.clear(),
            "events is empty: a run begins with `sent`",
        ),
        // The trace it stands for reads its times: the place is the
        // run's all the same.
        (
            &|events| events[1]["at"] = json!("2026-12-16T09:00:00Z"),
            "events[1] (do the work).at: the trace's other times are numbers, and this is a date",
        ),
    ] {
        assert_eq!(problem_with(edit), [problem]);
    }
}

#[test]
fn a_run_needs_its_contract_to_be_one_of_a_pattern_that_reads() {
    let project = with(&edited(DONE_AGAIN, |run| {
        run["run_of"] = json!("take-order");
    }));
    assert_eq!(
        problems(&project),
        ["run_of: the project has no contract `take-order`: it has place-order"]
    );
    let plain = include_str!("../../contract/fixtures/order.json");
    project.write("contracts/take-order.json", plain);
    assert!(
        problems(&project)[0].starts_with("run_of: contracts/take-order.json names no `pattern`"),
    );
    let broken = edited(PLACE_ORDER, |contract| {
        contract["client"]["gives_up"] = json!("soon");
        contract["faults"] = json!(["fire"]);
    });
    project.write("contracts/take-order.json", &broken);
    let problems = problems(&project);
    assert_eq!(problems.len(), 2);
    assert!(
        problems[0].starts_with(
            "run_of: contracts/take-order.json does not read: client.gives_up is `soon`"
        ),
        "{problems:?}"
    );
}

/// A run of the events `faults` makes, which the server answers with the
/// answer it kept, or with the work done `again`.
fn run_with(source: &str, tool: &str, faults: &[Value], again: bool) -> String {
    let counts = |count: u32| json!({ "order": count, "receipt": count });
    let mut events = Vec::new();
    for (n, fault) in (1..).zip(faults) {
        let at = 10_000 * (n - 1);
        events.push(json!({ "at": at, "event": "sent", "n": n }));
        if fault["event"] == "answer_lost" {
            let how = if n == 1 { "ran" } else { "kept" };
            events.push(
                json!({ "at": at + 1, "event": "handled", "n": n, "how": how, "counts": counts(1) }),
            );
        }
        let mut fault = fault.clone();
        (fault["at"], fault["n"]) = (json!(at + 2), json!(n));
        events.push(fault);
        events.push(json!({ "at": at + 10_000, "event": "gave_up", "n": n }));
    }
    let (n, at) = (faults.len() + 1, 10_000 * faults.len());
    let ran = events.iter().any(|event| event["event"] == "handled");
    let (how, count) = match (ran, again) {
        (true, true) => ("ran", 2),
        (true, false) => ("kept", 1),
        (false, _) => ("ran", 1),
    };
    events.extend([
        json!({ "at": at, "event": "sent", "n": n }),
        json!({ "at": at + 1, "event": "handled", "n": n, "how": how, "counts": counts(count) }),
        json!({ "at": at + 2, "event": "answered", "n": n }),
    ]);
    json!({
        "title": "A run", "run_of": "place-order",
        "about": { "source": source, "tool": tool }, "events": events,
    })
    .to_string()
}

fn lost(how: &str) -> Value {
    json!({ "event": "answer_lost", "how": how })
}

/// What the model of the contract as it is now calls itself when it is
/// asked of the fault `word`.
fn tool_of(project: &Project, word: &str) -> String {
    let of = crate::contract::of_pattern(&project.of(), "place-order", None);
    let Ok(of) = of else {
        panic!("no contract of a pattern");
    };
    let searches = of.pattern.searches();
    let search = searches.iter().find(|search| search.word() == word);
    search.unwrap().tool()
}

/// A side as `what: the runs`, each with why it is doubted.
fn side(side: &Side) -> String {
    let with = |what: String, doubt: Option<Doubt>| match doubt {
        Some(doubt) => format!("{what} ({doubt:?})"),
        None => what,
    };
    match side {
        Side::NotRun => "not run".to_owned(),
        Side::NotAsked => "not asked".to_owned(),
        Side::Ran { is, doubt, runs } => {
            let each = runs.iter().map(|run| with(run.trace.clone(), run.doubt));
            let each: Vec<String> = each.collect();
            format!("{}: {}", with(format!("{is:?}"), *doubt), each.join(", "))
        }
    }
}

fn rows(project: &Project) -> Vec<[String; 3]> {
    let listing = project.listing();
    let [of] = listing.contracts.as_slice() else {
        panic!("{:?}", listing.contracts);
    };
    assert_eq!(of.name, "place-order");
    let faults = of.faults.iter();
    faults
        .map(|row| [row.says.clone(), side(&row.model), side(&row.code)])
        .collect()
}

/// What happened in a run tells what it is told beside, whatever its file
/// is called and however often it happened.
#[test]
fn runs_in_which_the_same_went_wrong_are_one_row_of_the_list() {
    let project = with(DONE_AGAIN);
    let closed = tool_of(&project, "answer_lost_closed");
    let late = edited(
        &run_with("fault_injection", "", &[lost("closed")], true),
        |run| {
            for event in run["events"].as_array_mut().unwrap().iter_mut().skip(4) {
                event["at"] = json!(event["at"].as_u64().unwrap() + 30_000);
            }
        },
    );
    for (name, run) in [
        (
            "designed",
            run_with("model_check", &closed, &[lost("closed")], false),
        ),
        ("once", run_with("test", "", &[lost("closed")], false)),
        (
            "twice",
            run_with("history", "", &[lost("closed"), lost("closed")], false),
        ),
        ("unkept", run_with("test", "", &[lost("closed")], true)),
        ("well", run_with("test", "", &[], false)),
        ("late", late),
    ] {
        project.write(&format!("traces/{name}.json"), &run);
    }
    project.write("traces/order.json", ORDER);
    project.write("traces/broken.json", r#"{ "run_of": "place-order" }"#);

    let says = |row: &str, model: &str, code: &str| [row, model, code].map(str::to_owned);
    assert_eq!(
        rows(&project),
        [
            says(
                "The answer is lost, and orders-api sees that Shop is gone.",
                "Conformant: designed",
                "NonConformant: unkept, once, twice",
            ),
            says(
                "The answer is lost on a connection that still looks open to orders-api.",
                "not run",
                "NonConformant: run",
            ),
            says("No fault happens.", "not asked", "Conformant: well"),
            says(
                "The answer is lost, and orders-api sees that Shop is gone. The request is \
                 handled again more than 30 s after orders-api did the work, when the answer is \
                 no longer kept.",
                "not asked",
                "Inconclusive: late",
            ),
        ]
    );
    // What is no run of a pattern, or does not read, stays a row alone.
    let traces = project.listing().traces;
    let names: Vec<&str> = traces.iter().map(|trace| trace.name.as_str()).collect();
    assert_eq!(names, ["broken", "order"]);
}

#[test]
fn a_run_that_leaves_open_what_went_wrong_is_no_run_without_a_fault() {
    let project = with(&edited(DONE_AGAIN, |run| {
        run["events"].as_array_mut().unwrap().remove(2);
    }));
    let [[says, model, _]] = rows(&project).try_into().unwrap();
    assert_eq!(
        (says.as_str(), model.as_str()),
        (
            "The run does not say whether this happened: The answer is lost, and orders-api sees \
             that Shop is gone. The answer is lost on a connection that still looks open to \
             orders-api.",
            "not asked"
        )
    );
    // One that leaves another thing open is of another row.
    let silent = edited(
        &run_with("test", "", &[json!({ "event": "request_lost" })], false),
        |run| {
            run["events"].as_array_mut().unwrap().remove(1);
        },
    );
    project.write("traces/silent.json", &silent);
    assert_eq!(rows(&project).len(), 2);
}

#[test]
fn a_run_by_hand_counts_for_the_code_only_beside_no_other() {
    let project = with(&run_with("hand", "", &[lost("closed")], true));
    let unsaid = edited(&run_with("hand", "", &[lost("closed")], false), |run| {
        run.as_object_mut().unwrap().remove("about");
    });
    project.write("traces/unsaid.json", &unsaid);
    assert_eq!(
        rows(&project)[0][2],
        "NonConformant (Hand): run (Hand), unsaid (Hand)"
    );
    project.write(
        "traces/tested.json",
        &run_with("test", "", &[lost("closed")], false),
    );
    assert_eq!(
        rows(&project)[0][2],
        "Conformant: tested, run (Hand), unsaid (Hand)"
    );
}

/// The model cannot have a resend late without an answer lost before it,
/// so it is asked of the two together.
#[test]
fn the_models_run_of_a_late_resend_is_told_beside_the_codes() {
    let project = with(DONE_AGAIN);
    project.write(
        "contracts/place-order.json",
        &edited(PLACE_ORDER, |contract| {
            contract["faults"] = json!(["answer_lost_closed", "resend_late"]);
        }),
    );
    std::fs::remove_file(project.0.join("traces/run.json")).unwrap();
    let late = |source: &str, tool: &str| {
        edited(&run_with(source, tool, &[lost("closed")], true), |run| {
            for event in run["events"].as_array_mut().unwrap().iter_mut().skip(4) {
                event["at"] = json!(event["at"].as_u64().unwrap() + 30_000);
            }
        })
    };
    project.write("traces/built.json", &late("test", ""));
    let row = |project: &Project| rows(project).remove(0);
    assert_eq!(row(&project)[1], "not run");
    let tool = tool_of(&project, "resend_late");
    project.write("traces/designed.json", &late("model_check", &tool));
    assert_eq!(rows(&project).len(), 1);
    assert_eq!(
        row(&project)[1..],
        ["NonConformant: designed", "NonConformant: built"]
    );
}

#[test]
fn the_models_run_of_every_fault_together_is_one_of_now() {
    let project = with(DONE_AGAIN);
    let of = crate::contract::of_pattern(&project.of(), "place-order", None);
    let Ok(of) = of else {
        panic!("no contract of a pattern");
    };
    let tool = of.pattern.together().unwrap().tool();
    let faults = [lost("closed"), lost("silent")];
    project.write(
        "traces/all.json",
        &run_with("model_check", &tool, &faults, false),
    );
    let rows = rows(&project);
    let all = rows.iter().find(|[_, model, _]| model.ends_with("all"));
    assert_eq!(all.unwrap()[1..], ["Conformant: all", "not run"]);
}

/// Two contracts of one name, the project's and a repository's, have
/// runs of their own.
#[test]
fn a_run_is_told_beside_those_of_its_own_contract_alone() {
    let project = with(&run_with("test", "", &[lost("closed")], false));
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let within = |file: &str| format!("directories/shop/{file}");
    project.write(&within("contracts/place-order.json"), PLACE_ORDER);
    project.write(
        &within("traces/run.json"),
        &run_with("test", "", &[lost("closed")], true),
    );
    let listing = project.listing();
    let contracts = listing.contracts.iter();
    let told: Vec<(&str, String)> = contracts
        .map(|of| (of.name.as_str(), side(&of.faults[0].code)))
        .collect();
    assert_eq!(
        told,
        [
            ("place-order", "Conformant: run".to_owned()),
            ("shop/place-order", "NonConformant: shop/run".to_owned()),
        ]
    );
    let beside = |name: &str, seen: Option<&str>| match told_of(&project, name, seen) {
        Told::Drawn { beside, tag, .. } => (side(&beside.unwrap().paired.code), tag),
        other => panic!("{other:?}"),
    };
    assert_eq!(beside("run", None).0, "Conformant: run");
    let (of_shop, _) = beside("shop/run", None);
    assert_eq!(of_shop, "NonConformant: shop/run");

    // A repository's run of the project's contract is told beside it, and
    // the page that has the project's is told once it is there.
    std::fs::remove_file(project.0.join(within("contracts/place-order.json"))).unwrap();
    let (both, tag) = beside("run", None);
    assert_eq!(both, "NonConformant: shop/run, run");
    project.write(
        &within("traces/run.json"),
        &run_with("history", "", &[lost("closed")], false),
    );
    assert_eq!(beside("run", Some(&tag)).0, "Conformant: run, shop/run");
}

fn told_of(project: &Project, name: &str, seen: Option<&str>) -> Told {
    told(&project.0, name, seen)
}

#[test]
fn a_side_goes_by_the_runs_that_still_stand() {
    let project = with(&run_with("test", "", &[lost("closed")], false));
    let closed = tool_of(&project, "answer_lost_closed");
    let model = |tool: &str, again| run_with("model_check", tool, &[lost("closed")], again);
    // Of another model, as one of the contract before its numbers changed.
    project.write("traces/before.json", &model("another", true));
    assert_eq!(rows(&project)[0][1], "NonConformant (Old): before (Old)");
    project.write("traces/now.json", &model(&closed, false));
    assert_eq!(rows(&project)[0][1], "Conformant: now, before (Old)");

    // A check counts while it stands, and is said to be old after.
    let asked = crate::check::TraceAsked {
        trace: "run".to_owned(),
        history: Vec::new(),
        given: Vec::new(),
    };
    crate::check::trace(&project.0, &asked).unwrap();
    assert_eq!(rows(&project)[0][2], "Conformant: run");
    let check = project.0.join("traces/run.check.json");
    let found = std::fs::read_to_string(&check).unwrap();
    let doubted = edited(&found, |check| {
        check["verdict"]["is"] = json!("inconclusive");
    });
    project.write("traces/run.check.json", &doubted);
    assert_eq!(rows(&project)[0][2], "Inconclusive: run");
    project.write(
        "traces/run.json",
        &run_with("history", "", &[lost("closed")], false),
    );
    assert_eq!(rows(&project)[0][2], "Conformant (Check): run (Check)");
    // Beside a run that stands, the old check is told still.
    project.write(
        "traces/other.json",
        &run_with("test", "", &[lost("closed")], false),
    );
    assert_eq!(
        rows(&project)[0][2],
        "Conformant (Check): other, run (Check)"
    );
}

#[test]
fn a_run_is_told_with_both_sides_of_its_fault() {
    let project = with(&run_with("test", "", &[lost("closed")], false));
    let beside = |name: &str, seen: Option<&str>| match told(&project.0, name, seen) {
        Told::Drawn { beside, tag, .. } => (beside, tag),
        other => panic!("{other:?}"),
    };
    let (alone, tag) = beside("run", None);
    let alone = alone.unwrap();
    assert_eq!(
        (alone.on, side(&alone.paired.model)),
        (Which::Code, "not run".to_owned())
    );

    // The page that has the run is told of one made since.
    let closed = tool_of(&project, "answer_lost_closed");
    project.write(
        "traces/designed.json",
        &run_with("model_check", &closed, &[lost("closed")], false),
    );
    let (both, _) = beside("run", Some(&tag));
    let both = both.unwrap();
    assert_eq!(side(&both.paired.model), "Conformant: designed");
    let (model, _) = beside("designed", None);
    let model = model.unwrap();
    assert_eq!((model.on, &model.paired), (Which::Model, &both.paired));

    project.write("traces/order.json", ORDER);
    assert_eq!(beside("order", None).0, None);
}
