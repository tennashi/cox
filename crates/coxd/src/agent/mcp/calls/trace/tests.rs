//! `show_trace`, on the traces of a project in a folder of the test's
//! own: the fixtures of [`crate::trace`].

use serde_json::json;
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::testing::TempDir;

const ORDER: &str = include_str!("../../../../trace/fixtures/order-commit-lost.json");
const LEASE: &str = include_str!("../../../../trace/fixtures/lease-takeover.json");
const ITF: &str = include_str!("../../../../trace/fixtures/order.itf.json");
const PLACE_ORDER: &str = include_str!("../../../../pattern/fixtures/place-order.json");

/// A project whose `traces` holds `files`.
fn project(files: &[(&str, &str)]) -> TempDir {
    let project = TempDir::new();
    std::fs::create_dir_all(project.join("traces")).unwrap();
    for (file, text) in files {
        std::fs::write(project.join("traces").join(file), text).unwrap();
    }
    project
}

/// What `show_trace` answers when called with `arguments` in `project`,
/// with each trace and step the stage was asked to show.
async fn shown(
    project: &TempDir,
    arguments: Value,
) -> (Result<String, String>, Vec<(String, Option<usize>)>) {
    let (requests, mut asked) = unbounded_channel();
    let answered = show_trace(&arguments, project, &requests).await;
    let mut all = Vec::new();
    while let Ok(request) = asked.try_recv() {
        match request {
            ToolRequest::ShowTrace { trace, step } => all.push((trace, step)),
            other => panic!("the stage is asked to {}", other.said()),
        }
    }
    (answered, all)
}

#[tokio::test]
async fn a_trace_is_shown_at_the_step_named_and_the_agent_told_what_is_there() {
    let project = project(&[("order.json", ORDER)]);

    let (answered, asked) = shown(&project, json!({ "trace": "order", "step": "lost" })).await;

    assert_eq!(asked, [("order".to_owned(), Some(5))]);
    let told = answered.unwrap();
    for said in [
        "Shown the trace `order` (traces/order.json, a Cox trace) at step 5, of steps 0 to 9.",
        "Source: a fault-injection test, at commit 3a4fe4ef.",
        "Verdict: conformant, at step 9: ",
        "Lanes: client (Shop page, place browser), api (Orders API, place server).",
        "(commit)",
        "\n- 3 COMMIT order o1 (api): commit of order: absent → placed",
        "res1 api → client lost, sent at step 4, crossing server → browser",
        "client unknown about order, until 36000 ms",
        "req2 retries req1",
        ": the verdict's step",
        "\nAt step 5, the proxy drops the answer",
        "the truth is placed",
        "\n  - Shop page: pending until 6000 ms",
        "\n  - Orders API: believes placed (agrees)",
    ] {
        assert!(told.contains(said), "{said:?} is not in:\n{told}");
    }
    assert!(
        !told.contains("Order uncertain"),
        "a message's sending and its loss are in a known order:\n{told}"
    );
}

#[tokio::test]
async fn a_trace_opens_at_its_verdicts_step_or_else_at_its_start() {
    let mut unjudged: Value = serde_json::from_str(ORDER).unwrap();
    unjudged.as_object_mut().unwrap().remove("verdict");
    let unjudged = unjudged.to_string();
    let project = project(&[("order.json", ORDER), ("unjudged.json", &unjudged)]);

    let (judged, at_verdict) = shown(&project, json!({ "trace": "order" })).await;
    let (unjudged, at_start) = shown(&project, json!({ "trace": "unjudged" })).await;
    let (_, at_number) = shown(&project, json!({ "trace": "order", "step": 3 })).await;

    assert_eq!(at_verdict, [("order".to_owned(), Some(9))]);
    assert!(judged.unwrap().contains("at step 9, of steps 0 to 9"));
    assert_eq!(at_start, [("unjudged".to_owned(), Some(0))]);
    let unjudged = unjudged.unwrap();
    assert!(unjudged.contains("No verdict is said"), "{unjudged}");
    assert!(!unjudged.contains("Verdict: "), "{unjudged}");
    assert_eq!(at_number, [("order".to_owned(), Some(3))]);
}

#[tokio::test]
async fn a_belief_that_differs_from_the_truth_is_told_with_the_truth() {
    let project = project(&[("lease.json", LEASE)]);

    let (answered, _) = shown(&project, json!({ "trace": "lease" })).await;

    let told = answered.unwrap();
    assert!(told.contains("; the truth is "), "{told}");
    assert!(told.contains("Verdict: non-conformant"), "{told}");
}

#[tokio::test]
async fn an_itf_trace_with_no_lens_is_told_as_its_variables() {
    let project = project(&[("run.itf.json", ITF)]);

    let (answered, asked) = shown(&project, json!({ "trace": "run", "step": 1 })).await;

    assert_eq!(asked, [("run".to_owned(), Some(1))]);
    let told = answered.unwrap();
    assert!(
        told.contains("(traces/run.itf.json, ITF with no lens, drawn as its variables)"),
        "{told}"
    );
    assert!(told.contains("Variables: "), "{told}");
    assert!(told.contains("No verdict is said"), "{told}");
    assert!(told.contains("(changed)"), "{told}");
    assert!(!told.contains("Lanes: "), "{told}");
}

#[tokio::test]
async fn a_trace_that_does_not_read_is_shown_with_its_problems_and_how_one_is_written() {
    let project = project(&[(
        "broken.json",
        r#"{ "steps": [{ "by": "nobody", "does": "x" }] }"#,
    )]);

    let (answered, asked) = shown(&project, json!({ "trace": "broken", "step": 2 })).await;

    assert_eq!(asked, [("broken".to_owned(), None)]);
    let told = answered.unwrap();
    assert!(
        told.starts_with("The trace `broken` (traces/broken.json) does not read."),
        "{told}"
    );
    assert!(told.contains("\n- "), "{told}");
    assert!(told.ends_with(FORMAT), "{told}");
}

#[tokio::test]
async fn a_name_the_project_has_no_trace_of_shows_nothing_and_names_those_it_has() {
    let project = project(&[("order.json", ORDER), ("lease.json", LEASE)]);

    let (answered, asked) = shown(&project, json!({ "trace": "ordr" })).await;

    assert_eq!(asked, []);
    assert_eq!(
        answered.unwrap_err(),
        "the project has no trace ordr; its traces are: lease, order"
    );
}

#[tokio::test]
async fn a_project_with_no_traces_is_told_how_one_is_written() {
    let project = TempDir::new();

    let (answered, asked) = shown(&project, json!({ "trace": "order" })).await;

    assert_eq!(asked, []);
    let why = answered.unwrap_err();
    assert!(why.starts_with("the project has no traces yet"), "{why}");
    assert!(why.ends_with(FORMAT), "{why}");
}

#[tokio::test]
async fn a_step_the_trace_does_not_have_shows_nothing_and_names_its_steps() {
    let project = project(&[("order.json", ORDER)]);

    let (named, asked_named) = shown(&project, json!({ "trace": "order", "step": "lost2" })).await;
    let (numbered, asked_numbered) = shown(&project, json!({ "trace": "order", "step": 12 })).await;
    let (other, _) = shown(&project, json!({ "trace": "order", "step": [1] })).await;

    assert_eq!(asked_named, []);
    assert_eq!(asked_numbered, []);
    let named = named.unwrap_err();
    assert!(
        named.starts_with("the trace order has no step named lost2; its steps are 0 to 9, named "),
        "{named}"
    );
    assert!(named.contains("lost"), "{named}");
    assert!(
        numbered
            .unwrap_err()
            .starts_with("the trace order has no step 12; its steps are 0 to 9"),
    );
    assert_eq!(
        other.unwrap_err(),
        "step is to be a step's number, or its id as a string"
    );
}

#[tokio::test]
async fn only_the_first_marked_steps_are_told_with_how_many_more_the_page_marks() {
    let mut trace: Value = serde_json::from_str(ORDER).unwrap();
    let steps = trace["steps"].as_array_mut().unwrap();
    for at in 0..MARKS_TOLD {
        steps.push(json!({
            "by": "api",
            "does": format!("flip {at}"),
            "at": 8000 + at,
            "truth": { "order": if at % 2 == 0 { "absent" } else { "placed" } },
        }));
    }
    let project = project(&[("long.json", &trace.to_string())]);

    let (answered, _) = shown(&project, json!({ "trace": "long", "step": 0 })).await;

    let told = answered.unwrap();
    let listed = told.lines().filter(|line| line.starts_with("- ")).count();
    assert!(told.contains("\n- and "), "{told}");
    assert!(told.contains(" more, which the page marks"), "{told}");
    assert!(listed > MARKS_TOLD, "{told}");
}

#[tokio::test]
async fn a_first_step_at_the_starts_time_is_in_a_known_order() {
    let trace = r#"{
      "title": "t",
      "time": { "unit": "ms" },
      "actors": [{ "id": "a", "name": "A" }],
      "facts": [{ "id": "f", "name": "F" }],
      "start": { "at": 0, "truth": { "f": "x" } },
      "steps": [{ "by": "a", "does": "first", "at": 0 }]
    }"#;
    let project = project(&[("same.json", trace)]);
    let (answered, _) = shown(&project, json!({ "trace": "same" })).await;
    let told = answered.unwrap();
    assert!(
        !told.contains("Order uncertain"),
        "the start is before every step:\n{told}"
    );
}

#[tokio::test]
async fn a_run_of_a_pattern_is_told_as_its_page_tells_it() {
    let project = TempDir::new();
    let run = |broken: bool| {
        let resent = if broken { 9000 } else { 10_000 };
        let mut events = vec![
            json!({ "at": 0, "event": "sent", "n": 1 }),
            json!({ "at": 3, "event": "handled", "n": 1, "how": "ran",
                    "counts": { "order": 1, "receipt": 1 } }),
            json!({ "at": 5, "event": "answer_lost", "n": 1, "how": "silent" }),
        ];
        if !broken {
            events.push(json!({ "at": 10_000, "event": "gave_up", "n": 1 }));
        }
        events.extend([
            json!({ "at": resent, "event": "sent", "n": 2 }),
            json!({ "at": resent + 3, "event": "handled", "n": 2, "how": "ran",
                    "counts": { "order": 2, "receipt": 2 } }),
        ]);
        json!({ "title": "Run", "run_of": "place-order", "about": { "source": "test" },
                "events": events })
        .to_string()
    };
    for (file, text) in [
        ("contracts/place-order.json", PLACE_ORDER),
        ("traces/again.json", &run(false)),
        ("traces/unasked.json", &run(true)),
    ] {
        std::fs::create_dir_all(project.join(file).parent().unwrap()).unwrap();
        std::fs::write(project.join(file), text).unwrap();
    }

    let (again, _) = shown(&project, json!({ "trace": "again" })).await;
    let again = again.unwrap();
    for said in [
        "\nA run of the pattern Idempotent retry, of the contract place-order: The answer was \
         lost on the way, and the resend did the work again: 2 orders and 2 receipt emails.\n\
         - Order: 2 made, where one request makes 1\n\
         - Receipt email: 2 made, where one request makes 1, and it cannot be taken back\n\
         Taken for granted, and not shown by this run:\n\
         - Shop sends one request at a time, and sends again only once it gave up.\n",
        "\n- The network never delivers one request twice.",
    ] {
        assert!(again.contains(said), "{said:?} is not in:\n{again}");
    }
    assert!(!again.contains("not so in this run"), "{again}");
    let others = "\nThis is a run of the code. The page switches between the runs in which the same \
                  went wrong (The answer is lost on a connection that still looks open to \
                  orders-api.):\n\
                  - Model: not run\n\
                  - Code: non-conformant (`again`, shown), inconclusive (`unasked`)";
    assert!(again.ends_with(others), "{again}");

    // Two invariants broken at one step, in the same words, are told
    // apart by their ids.
    let asked = crate::check::TraceAsked {
        trace: "again".to_owned(),
        history: Vec::new(),
        given: Vec::new(),
    };
    crate::check::trace(&project, &asked).unwrap();
    let (checked, _) = shown(&project, json!({ "trace": "again" })).await;
    let checked = checked.unwrap();
    for id in ["effects-once", "survives-answer-lost-silent"] {
        let said = format!("breaks the contract at {id}: The trace's own verdict: 2 orders");
        assert!(checked.contains(&said), "{said:?} is not in:\n{checked}");
    }

    let (unasked, _) = shown(&project, json!({ "trace": "unasked" })).await;
    let unasked = unasked.unwrap();
    let said = "\nTaken for granted, and not so in this run:\n- Shop sends one request at a time, \
                and sends again only once it gave up. It was broken at step 4.\nTaken for";
    assert!(unasked.contains(said), "{said:?} is not in:\n{unasked}");
}
