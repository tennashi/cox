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
        ("contracts/place-order/contract.json", PLACE_ORDER),
        ("contracts/place-order/runs/run.json", run),
    ])
}

fn drawn(run: &str) -> Trace {
    match told(&with(run).0, "place-order/run", None) {
        Told::Drawn { trace, .. } => *trace,
        other => panic!("{other:?}"),
    }
}

fn problems(project: &Project) -> Vec<String> {
    match told(&project.0, "place-order/run", None) {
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
truth.order: 0 | 0 | *1 | 1 | 1 | 1 | *2 | 2
truth.receipt: 0 | 0 | *1 | 1 | 1 | 1 | *2 | 2
client.order: · | *pend<10000 ms | pend<10000 ms | pend<10000 ms | *unkn< | *pend<20000 ms | pend<20000 ms | *≠1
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
    assert_eq!(
        crate::pattern::lines(&pattern.figure),
        [
            "1 0 ms: Sends the request",
            "2 3 ms: Runs `POST /orders` = 1 order, 1 receipt email",
            "3 5 ms: The answer is lost on the way (orders-api: Sees no disconnect, and takes \
             the answer for delivered [server.dedup.when])",
            "... 10 s later",
            "4-5 10 s: Times out.  [client.timeout]Sends it again by hand, with the same body \
             [person.retry_on_error]",
            "6 10.003 s: !Runs `POST /orders` again (why: orders-api takes the answer of step 2 \
             for delivered, and gives again only one that it saw was not. [server.dedup.when]) = \
             !2 orders, !2 receipt emails",
            "7 10.006 s: Reads the answer",
            "What Shop sees: An answer: it was done, once",
            "What orders-api holds: !2 orders, 2 receipt emails (1 too many)",
        ]
    );
    // Each step of the figure is the timeline's of that number.
    assert_eq!(trace.steps[3].note.as_deref(), Some("the Wi-Fi dropped"));
}

/// The second request of a new wish is called no resend.
#[test]
fn a_run_of_two_intents_is_told_by_what_each_got() {
    let headline = |how: &str, orders: u32| {
        let run = json!({
            "title": "The same again",
            "run_of": "place-order",
            "about": { "source": "test" },
            "events": [
                { "at": 0, "event": "sent", "n": 1 },
                { "at": 3, "event": "handled", "n": 1, "how": "ran", "counts": { "order": 1, "receipt": 1 } },
                { "at": 6, "event": "answered", "n": 1 },
                { "at": 9000, "event": "sent", "n": 2, "intent": 2 },
                { "at": 9003, "event": "handled", "n": 2, "how": how, "counts": { "order": orders, "receipt": orders } },
                { "at": 9006, "event": "answered", "n": 2 },
            ],
        });
        drawn(&run.to_string()).pattern.unwrap().headline
    };
    assert_eq!(
        headline("kept", 1),
        "An intent got the answer kept for another: 1 order and 1 receipt email."
    );
    assert_eq!(
        headline("ran", 2),
        "Each of the 2 intents had its work done: 2 orders and 2 receipt emails."
    );
}

/// What the run says of each property, and where the code did something
/// else than the contract's rules, what those have it do.
#[test]
fn the_page_is_told_what_a_run_breaks_and_where_the_code_parts_from_the_rules() {
    let pattern = drawn(DONE_AGAIN).pattern.unwrap();
    let properties = pattern.properties.iter().map(|property| {
        let scenario = property.scenario.unwrap_or("-");
        (property.id.as_str(), scenario, property.is, property.step)
    });
    assert_eq!(
        properties.collect::<Vec<_>>(),
        [
            (
                "no-duplicate-order",
                "answer-lost-silent",
                Judged::NonConformant,
                Some(6)
            ),
            ("no-dropped-order", "-", Judged::Conformant, None),
            ("order-and-receipt-match", "-", Judged::Conformant, None),
        ]
    );

    assert_eq!(pattern.parted, []);

    // A server that saw the client gone, and does the work again.
    let parts = edited(DONE_AGAIN, |run| {
        run["events"][2]["how"] = json!("closed");
    });
    let pattern = drawn(&parts).pattern.unwrap();
    let parted = pattern.parted.iter();
    let parted: Vec<(usize, &str)> = parted.map(|one| (one.step, one.says.as_str())).collect();
    assert_eq!(
        parted,
        [(
            6,
            "By the contract, orders-api gives the answer it kept here. The answer of step 2 has \
             the same body, and was not delivered."
        )]
    );
    let lines = crate::pattern::lines(&pattern.figure);
    assert_eq!(
        lines[5],
        "6 10.003 s: !Runs `POST /orders` again = !2 orders, !2 receipt emails; by the contract: \
         Gives the answer it kept, and runs nothing (why: The answer of step 2 has the same body, \
         and was not delivered. [server.dedup.match_by]) = 1 order, 1 receipt email"
    );
}

#[test]
fn a_history_of_a_run_is_taken_in_as_its_events() {
    let project = with(DONE_AGAIN);
    // Each side writes its own file, whichever is read first.
    for history in [
        [("client.jsonl", CLIENT), ("api.jsonl", API)],
        [("api.jsonl", API), ("client.jsonl", CLIENT)],
    ] {
        let taken = project.taken("place-order/real", &history);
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
    let taken = project.taken(
        "place-order/real",
        &[("api.jsonl", &api), ("client.jsonl", &client)],
    );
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
             `request_doubled`, `handled`, `stopped`, `answer_lost`, `answered`, `gave_up`, \
             `counted`",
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
    project.write("contracts/place-order/contract.json", plain);
    project.write("contracts/place-order/runs/run.json", DONE_AGAIN);
    assert!(
        problems(&project)[0]
            .starts_with("run_of: contracts/place-order/contract.json names no `pattern`"),
    );
    let broken = edited(PLACE_ORDER, |contract| {
        contract["world"]["client"]["timeout"] = json!("soon");
        contract["world"]["network"]["faults"] = json!(["fire"]);
    });
    project.write("contracts/place-order/contract.json", &broken);
    let problems = problems(&project);
    assert_eq!(problems.len(), 2);
    assert!(
        problems[0].starts_with(
            "run_of: contracts/place-order/contract.json does not read: world.client.timeout is `soon`"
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
/// asked whether one intent makes no second order in `scenario`.
fn tool_of(project: &Project, scenario: &str) -> String {
    let of = crate::contract::of_pattern(&project.of(), "place-order", None);
    let Ok(of) = of else {
        panic!("no contract of a pattern");
    };
    let searches = of.pattern.searches();
    let target = format!("no-duplicate-order.{scenario}");
    let search = searches.iter().find(|search| search.target() == target);
    search.unwrap().tool()
}

/// A side as `what: the runs`, each with why it is doubted and by its
/// name in its contract.
fn side(side: &Side) -> String {
    let with = |what: String, doubt: Option<Doubt>| match doubt {
        Some(doubt) => format!("{what} ({doubt:?})"),
        None => what,
    };
    match side {
        Side::NotRun => "not run".to_owned(),
        Side::NotAsked => "not asked".to_owned(),
        Side::Ran { is, doubt, runs } => {
            let each = runs.iter().map(|run| {
                let name = run.trace.replace("place-order/", "").replace("model/", "");
                with(name, run.doubt)
            });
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
    let scenarios = of.scenarios.iter();
    scenarios
        .map(|row| [row.says.clone(), side(&row.model), side(&row.code)])
        .collect()
}

/// What happened in a run tells what it is told beside, whatever its file
/// is called and however often it happened.
#[test]
fn runs_in_which_the_same_went_wrong_are_one_row_of_the_list() {
    let project = with(DONE_AGAIN);
    let closed = tool_of(&project, "answer-lost-closed");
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
        let folder = if name == "designed" { "model" } else { "runs" };
        project.write(&format!("contracts/place-order/{folder}/{name}.json"), &run);
    }
    project.write("traces/order.json", ORDER);
    project.write(
        "contracts/place-order/runs/broken.json",
        r#"{ "run_of": "place-order" }"#,
    );

    let says = |row: &str, model: &str, code: &str| [row, model, code].map(str::to_owned);
    assert_eq!(
        rows(&project),
        [
            says("Nothing goes wrong", "not run", "Conformant: well"),
            says(
                "The answer is lost, and orders-api sees that Shop is gone",
                "Conformant: designed",
                "NonConformant: unkept, once, twice",
            ),
            says(
                "The answer is lost on a connection that still looks open to orders-api",
                "not run",
                "NonConformant: run",
            ),
            says(
                "The answer is lost, and the request is sent again 31 s after the first",
                "not run",
                "NonConformant: late",
            ),
        ]
    );
    // What is no run of a pattern, or does not read, stays a row alone.
    let traces = project.listing().traces;
    let names: Vec<&str> = traces.iter().map(|trace| trace.name.as_str()).collect();
    assert_eq!(names, ["order", "place-order/broken"]);
}

#[test]
fn what_is_no_scenario_of_the_contract_is_a_row_the_model_is_not_asked_of() {
    // A give-up that nothing lost explains leaves open what went wrong.
    let project = with(&edited(DONE_AGAIN, |run| {
        run["events"].as_array_mut().unwrap().remove(2);
    }));
    let [[says, model, _]] = rows(&project).try_into().unwrap();
    assert_eq!(
        (says.as_str(), model.as_str()),
        ("The run does not say all that went wrong", "not asked")
    );
    // Two things at once are no scenario either.
    let both = run_with("test", "", &[lost("closed"), lost("silent")], false);
    project.write("contracts/place-order/runs/both.json", &both);
    assert_eq!(
        rows(&project)[1],
        [
            "The answer is lost, and orders-api sees that Shop is gone. The answer is lost on a \
             connection that still looks open to orders-api",
            "not asked",
            "Conformant: both"
        ]
    );
}

#[test]
fn a_run_by_hand_counts_for_the_code_only_beside_no_other() {
    let project = with(&run_with("hand", "", &[lost("closed")], true));
    let unsaid = edited(&run_with("hand", "", &[lost("closed")], false), |run| {
        run.as_object_mut().unwrap().remove("about");
    });
    project.write("contracts/place-order/runs/unsaid.json", &unsaid);
    assert_eq!(
        rows(&project)[0][2],
        "NonConformant (Hand): run (Hand), unsaid (Hand)"
    );
    project.write(
        "contracts/place-order/runs/tested.json",
        &run_with("test", "", &[lost("closed")], false),
    );
    assert_eq!(
        rows(&project)[0][2],
        "Conformant: tested, run (Hand), unsaid (Hand)"
    );
}

#[test]
fn the_models_run_of_everything_together_is_one_of_now() {
    let project = with(DONE_AGAIN);
    let of = crate::contract::of_pattern(&project.of(), "place-order", None);
    let Ok(of) = of else {
        panic!("no contract of a pattern");
    };
    let tool = of.pattern.together(|_| false)[0].tool();
    let faults = [lost("closed"), lost("silent")];
    project.write(
        "contracts/place-order/model/all.json",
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
    project.write(&within("contracts/place-order/contract.json"), PLACE_ORDER);
    project.write(
        &within("contracts/place-order/runs/run.json"),
        &run_with("test", "", &[lost("closed")], true),
    );
    let listing = project.listing();
    let contracts = listing.contracts.iter();
    let told: Vec<(&str, String)> = contracts
        .map(|of| (of.name.as_str(), side(&of.scenarios[0].code)))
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
    assert_eq!(beside("place-order/run", None).0, "Conformant: run");
    let (of_shop, _) = beside("shop/place-order/run", None);
    assert_eq!(of_shop, "NonConformant: shop/run");

    // The page that has a run is told it again once another is beside it.
    let (_, tag) = beside("place-order/run", None);
    project.write(
        "contracts/place-order/runs/another.json",
        &run_with("history", "", &[lost("closed")], true),
    );
    assert_eq!(
        beside("place-order/run", Some(&tag)).0,
        "NonConformant: another, run"
    );
}

fn told_of(project: &Project, name: &str, seen: Option<&str>) -> Told {
    told(&project.0, name, seen)
}

#[test]
fn a_side_goes_by_the_runs_that_still_stand() {
    let project = with(&run_with("test", "", &[lost("closed")], false));
    let closed = tool_of(&project, "answer-lost-closed");
    let model = |tool: &str, again| run_with("model_check", tool, &[lost("closed")], again);
    // Of another model, as one of the contract before its numbers changed.
    project.write(
        "contracts/place-order/model/before.json",
        &model("another", true),
    );
    assert_eq!(rows(&project)[0][1], "NonConformant (Old): before (Old)");
    project.write(
        "contracts/place-order/model/now.json",
        &model(&closed, false),
    );
    assert_eq!(rows(&project)[0][1], "Conformant: now, before (Old)");

    // A check counts while it stands, and is said to be old after.
    let asked = crate::check::TraceAsked {
        trace: "place-order/run".to_owned(),
        history: Vec::new(),
        given: Vec::new(),
    };
    crate::check::trace(&project.0, &asked).unwrap();
    assert_eq!(rows(&project)[0][2], "Conformant: run");
    let check = project.0.join("contracts/place-order/runs/run.check.json");
    let found = std::fs::read_to_string(&check).unwrap();
    let doubted = edited(&found, |check| {
        check["verdict"]["is"] = json!("inconclusive");
    });
    project.write("contracts/place-order/runs/run.check.json", &doubted);
    assert_eq!(rows(&project)[0][2], "Inconclusive: run");
    project.write(
        "contracts/place-order/runs/run.json",
        &run_with("history", "", &[lost("closed")], false),
    );
    assert_eq!(rows(&project)[0][2], "Conformant (Check): run (Check)");
    // Beside a run that stands, the old check is told still.
    project.write(
        "contracts/place-order/runs/other.json",
        &run_with("test", "", &[lost("closed")], false),
    );
    assert_eq!(
        rows(&project)[0][2],
        "Conformant (Check): other, run (Check)"
    );
}

#[test]
fn a_run_is_told_with_both_sides_of_its_scenario() {
    let project = with(&run_with("test", "", &[lost("closed")], false));
    let beside = |name: &str, seen: Option<&str>| match told(&project.0, name, seen) {
        Told::Drawn { beside, tag, .. } => (beside, tag),
        other => panic!("{other:?}"),
    };
    let (alone, tag) = beside("place-order/run", None);
    let alone = alone.unwrap();
    assert_eq!(
        (alone.on, side(&alone.paired.model)),
        (Which::Code, "not run".to_owned())
    );

    // The page that has the run is told of one made since.
    let closed = tool_of(&project, "answer-lost-closed");
    project.write(
        "contracts/place-order/model/designed.json",
        &run_with("model_check", &closed, &[lost("closed")], false),
    );
    let (both, _) = beside("place-order/run", Some(&tag));
    let both = both.unwrap();
    assert_eq!(side(&both.paired.model), "Conformant: designed");
    let (model, _) = beside("place-order/model/designed", None);
    let model = model.unwrap();
    assert_eq!((model.on, &model.paired), (Which::Model, &both.paired));

    project.write("traces/order.json", ORDER);
    assert_eq!(beside("order", None).0, None);
}

/// A run leads back to where its contract's page shows it: by what it
/// breaks, or the question that the model answered with it, and else by
/// the first property that is tried with what happened.
#[test]
fn a_run_leads_back_to_its_property_and_scenario() {
    let project = with(DONE_AGAIN);
    let beside = |run: &str| {
        project.write("contracts/place-order/runs/run.json", run);
        let told = serde_json::to_value(told(&project.0, "place-order/run", None)).unwrap();
        assert_eq!(told["trace"]["pattern"]["name"], "Idempotent retry");
        told["beside"].clone()
    };
    assert_eq!(
        beside(DONE_AGAIN),
        json!({
            "contract": "place-order",
            "property": "no-duplicate-order",
            "scenario": "answer-lost-silent",
            "href": "cox://contract/#place-order:no-duplicate-order.answer-lost-silent",
        })
    );
    let at = |run: &str| beside(run)["href"].clone();
    let runs: BTreeMap<String, String> = crate::pattern::of_code(PLACE_ORDER, PLACE_ORDER)
        .into_iter()
        .chain(crate::pattern::of_model(PLACE_ORDER))
        .collect();
    for (run, href) in [
        ("other-terminal", "no-dropped-order.other-terminal"),
        ("request-lost", "no-duplicate-order.request-lost"),
        (
            "order-and-receipt-match.normal",
            "order-and-receipt-match.normal",
        ),
    ] {
        assert_eq!(
            at(&runs[run]),
            format!("cox://contract/#place-order:{href}")
        );
    }
    // One that the model made of another contract is shown nowhere on it.
    let old = edited(&runs["no-dropped-order.normal"], |run| {
        run["about"]["tool"] = json!("Cox's model of idempotent-retry, of another contract");
    });
    assert_eq!(
        beside(&old),
        json!({ "contract": "place-order", "href": "cox://contract/#place-order" })
    );
}
