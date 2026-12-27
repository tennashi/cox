//! A JSON Lines history taken in as a Cox trace.

use super::*;

const LOST: &str = include_str!("../fixtures/lost-answer.jsonl");
const LATE: &str = include_str!("../fixtures/late-retry.jsonl");

/// The lines of the lost-answer history: the header, then each step by
/// what it does.
fn lines() -> Vec<&'static str> {
    LOST.lines().collect()
}

fn files(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

impl Project {
    pub(super) fn taken(&self, name: &str, history: &[(&str, &str)]) -> Taken {
        match take_in(&self.of(), name, &files(history)) {
            Ok(taken) => taken,
            Err(why) => panic!("{name} is not taken in: {why:?}"),
        }
    }

    /// Why the history is not taken in as `name`: the file the problems
    /// are of, and the problems.
    fn refused(&self, name: &str, history: &[(&str, &str)]) -> (String, Vec<String>) {
        match take_in(&self.of(), name, &files(history)) {
            Err(Unobserved::Unreadable { file, problems }) => (file, problems),
            Err(other) => panic!("{name} is refused otherwise: {other:?}"),
            Ok(taken) => panic!("{name} is taken in as {}", taken.shown),
        }
    }
}

/// What each step of the trace in `text` does, in its order.
fn does(text: &str) -> Vec<String> {
    let trace: Value = serde_json::from_str(text).unwrap();
    let steps = trace["steps"].as_array().unwrap().iter();
    steps
        .map(|step| step["does"].as_str().unwrap().to_owned())
        .collect()
}

/// The problems of a history of one file, `h.jsonl`, with `text`.
fn problems_of(text: &str) -> Vec<String> {
    Project::new().refused("order", &[("h.jsonl", text)]).1
}

const IN_ORDER: [&str; 7] = [
    "POST /orders",
    "COMMIT order o1",
    "drop the answer (injected)",
    "time out",
    "retry POST /orders",
    "replay the stored answer",
    "show order o1",
];

#[test]
fn a_history_is_taken_in_as_a_trace_with_its_lines_as_they_were_written() {
    let project = Project::new();
    let taken = project.taken(
        "order-lost-answer",
        &[("target/histories/lost-answer.jsonl", LOST)],
    );
    assert_eq!(taken.shown, "traces/order-lost-answer.json");
    assert_eq!(
        taken.file(),
        project.0.join("traces/order-lost-answer.json")
    );
    assert_eq!(taken.from(), ["target/histories/lost-answer.jsonl"]);
    assert_eq!((taken.steps(), taken.notes().len()), (7, 0));

    let (text, seen) = taken.observed(&project.of(), Some("9c1e5a0d")).unwrap();
    let seen = seen.first().clone();
    let lines = lines();
    // The API's commit landed in the file before the client's send.
    let steps = [3, 2, 4, 5, 6, 7, 8].map(|line| format!("    {}", lines[line - 1]));
    let expected = format!(
        r#"{{
  "title": "Order placed, its answer lost, the client retries",
  "about": {{"source":"fault_injection","cause":"orders::lost_answer_then_retry drops the first answer after COMMIT.","tool":"cargo test -p shop -- lost_answer_then_retry","commit":"9c1e5a0d","history":"target/histories/lost-answer.jsonl"}},
  "time": {{"unit":"ms"}},
  "actors": [{{"id":"client","place":"browser"}},{{"id":"api","place":"server"}}],
  "facts": [{{"id":"order","effect":"commit","state":"orders"}}],
  "start": {{"at":0,"truth":{{"order":"absent"}}}},
  "contract": {{"name":"order","state":{{"fact":"order"}},"view":{{"of":"client","none":"none","unknown":"unknown"}},"events":{{"place":{{"does":"POST /orders"}},"retry":{{"does":"retry POST /orders"}},"lost-answer":{{"loses":"answer"}},"lost-request":{{"loses":"request"}}}}}},
  "steps": [
{}
  ]
}}
"#,
        steps.join(",\n")
    );
    assert_eq!(text, expected);
    assert_eq!(does(&text), IN_ORDER);

    // What a check sees is of that text, as its file will read.
    assert_eq!(
        seen.files,
        [Hashed {
            file: "traces/order-lost-answer.json".to_owned(),
            sha256: checked::sha256(text.as_bytes()),
        }]
    );
    assert_eq!(
        (
            seen.name.as_str(),
            seen.stem.as_str(),
            seen.commit.as_deref()
        ),
        ("order-lost-answer", "order-lost-answer", Some("9c1e5a0d"))
    );
    assert_eq!(seen.binding.contract, "order");
    assert_eq!(seen.steps[1].label, "POST /orders");
    assert_eq!(seen.steps[7].belief, Believed::Claims("placed".to_owned()));
    assert!(!project.0.join("traces").exists(), "nothing is written yet");
    project.write("traces/order-lost-answer.json", &text);
    let read = project.observed("order-lost-answer").unwrap();
    assert_eq!((read.files, read.steps), (seen.files, seen.steps));
    // The page tells where it is from.
    assert_eq!(
        project.drawn("order-lost-answer").about.history,
        ["target/histories/lost-answer.jsonl"]
    );
}

#[test]
fn the_same_lines_give_the_same_trace_at_the_commit_the_history_says_or_the_one_given() {
    let project = Project::new();
    let text = |history: &str, commit: Option<&str>| {
        let taken = project.taken("order", &[("h.jsonl", history)]);
        taken.observed(&project.of(), commit).unwrap().0
    };
    assert_eq!(text(LOST, Some("9c1e5a0d")), text(LOST, Some("9c1e5a0d")));
    let about = |text: &str| serde_json::from_str::<Value>(text).unwrap()["about"].clone();
    // Given none, as where no commit can be told, it says none.
    assert_eq!(about(&text(LOST, None))["commit"], Value::Null);
    // The commit a history says is the one it was made at.
    let said = LOST.replacen(r#""about":{"#, r#""about":{"commit":"3a4fe4ef","#, 1);
    assert_eq!(about(&text(&said, Some("9c1e5a0d")))["commit"], "3a4fe4ef");
}

#[test]
fn dates_order_a_history_as_numbers_do() {
    let project = Project::new();
    let taken = project.taken("order-late-retry", &[("late-retry.jsonl", LATE)]);
    let (text, seen) = taken.observed(&project.of(), None).unwrap();
    let seen = seen.first().clone();
    assert_eq!(does(&text), IN_ORDER);
    let at = |step: usize| seen.steps[step].time.unwrap().0;
    // From the timeout to the answer: a day, 14 minutes and 55 seconds.
    assert_eq!(at(7) - at(4), 87_295_000.0);
}

#[test]
fn each_process_may_write_a_file_of_its_own() {
    let lines = lines();
    let of = |numbers: &[usize]| {
        let lines: Vec<&str> = numbers.iter().map(|line| lines[line - 1]).collect();
        format!("{}\n", lines.join("\n"))
    };
    let project = Project::new();
    let history = [
        ("h/api.jsonl", of(&[2, 7])),
        ("h/client.jsonl", of(&[1, 3, 5, 6, 8])),
        ("h/proxy.jsonl", of(&[4])),
    ];
    let history: Vec<(&str, &str)> = history
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let taken = project.taken("order", &history);
    let (text, _) = taken.observed(&project.of(), None).unwrap();
    assert_eq!(does(&text), IN_ORDER);
    let trace: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        trace["about"]["history"],
        json!(["h/api.jsonl", "h/client.jsonl", "h/proxy.jsonl"])
    );
    assert_eq!(
        project.refused("order", &[history[0], history[2]]),
        (
            "h/api.jsonl, h/proxy.jsonl".to_owned(),
            vec![
                "no line is the header: a Cox trace's head, with `actors` and no `steps`, or a \
                 run's, with `run_of` and no `events`, as the history's first line"
                    .to_owned()
            ]
        )
    );
}

#[test]
fn a_clock_that_runs_behind_does_not_put_a_receipt_before_its_send() {
    // The API's clock is a second behind the client's.
    let skewed = LOST
        .replace(r#""at":[1008,1010]"#, r#""at":[8,10]"#)
        .replace(r#""at":[7004,7008]"#, r#""at":[6004,6008]"#);
    let project = Project::new();
    let taken = project.taken("order", &[("h.jsonl", &skewed)]);
    let (text, seen) = taken.observed(&project.of(), None).unwrap();
    let seen = seen.first().clone();
    assert_eq!(does(&text), IN_ORDER);
    // Its times stay as it wrote them.
    assert_eq!(seen.steps[2].time, Some((8.0, 10.0)));
    assert_eq!(seen.steps[6].time, Some((6004.0, 6008.0)));
}

#[test]
fn a_history_that_says_no_time_is_ordered_by_its_lines_and_its_messages() {
    let untimed: Vec<String> = LOST
        .lines()
        .map(|line| {
            let mut said: Value = serde_json::from_str(line).unwrap();
            let step = said.as_object_mut().unwrap();
            step.remove("at");
            if step.contains_key("actors") {
                step["start"].as_object_mut().unwrap().remove("at");
            } else if let Some(order) = step.get_mut("believes").map(|said| &mut said["order"])
                && order.is_object()
            {
                for waits in order.as_object_mut().unwrap().values_mut() {
                    waits.as_object_mut().unwrap().remove("until");
                }
            }
            said.to_string()
        })
        .collect();
    let untimed = untimed.join("\n");
    let project = Project::new();
    let taken = project.taken("order", &[("h.jsonl", &untimed)]);
    let (text, seen) = taken.observed(&project.of(), None).unwrap();
    let seen = seen.first().clone();
    // The commit, line 2, waits for the send it receives, line 3.
    assert_eq!(does(&text), IN_ORDER);
    assert_eq!(seen.clock, Clock::Untimed);

    // Some lines with a time and some with none have no order.
    let mixed = LOST.replace(r#","at":[1013,1016]"#, "");
    assert_eq!(
        problems_of(&mixed),
        ["every step says `at`, or none does, for the lines to be ordered: h.jsonl:4 say none"]
    );
}

#[test]
fn a_last_line_cut_short_is_left_out_and_said() {
    let lines = lines();
    let torn = format!("{}\n{}", lines[..7].join("\n"), &lines[7][..40]);
    let project = Project::new();
    let taken = project.taken("order", &[("h.jsonl", &torn)]);
    assert_eq!(taken.steps(), 6);
    assert_eq!(
        taken.notes(),
        ["h.jsonl:8: the last line is cut short, and was left out"]
    );
    // A last line that is whole needs no newline.
    let whole = LOST.trim_end();
    let taken = project.taken("order", &[("h.jsonl", whole)]);
    assert_eq!((taken.steps(), taken.notes().len()), (7, 0));
    // Blank lines are no steps.
    let taken = project.taken("order", &[("h.jsonl", &LOST.replace('\n', "\n\n"))]);
    assert_eq!((taken.steps(), taken.notes().len()), (7, 0));

    // A line cut short anywhere else is a problem: nothing is taken in.
    let broken = format!(
        "{}\n{}\n{}\n",
        lines[..3].join("\n"),
        &lines[3][..20],
        lines[4]
    );
    let problems = problems_of(&broken);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("h.jsonl:4: a line is a JSON object, a step: "),
        "{problems:?}"
    );
    // So is the last line of a file that ends in a newline.
    let ended = format!("{}\n{}\n", lines[..7].join("\n"), &lines[7][..40]);
    assert!(problems_of(&ended)[0].starts_with("h.jsonl:8: a line is a JSON object"));
}

#[test]
fn a_history_has_one_header_and_lines_some_order_allows() {
    let lines = lines();
    assert_eq!(
        problems_of(&format!("{LOST}{}\n", lines[0])),
        [
            "a history has one header, the line with `actors` or `run_of`: h.jsonl:1 and \
             h.jsonl:9 have"
        ]
    );
    let with_steps = LOST.replacen(r#"{"title""#, r#"{"steps":[],"title""#, 1);
    assert_eq!(
        problems_of(&with_steps),
        ["h.jsonl:1: the header has no `steps`: each step is a line of its own"]
    );
    assert_eq!(
        problems_of(&LOST.replace(r#""at":[1013,1016]"#, r#""at":"noon""#)),
        ["h.jsonl:4: at: `noon` is no RFC 3339 time"]
    );
    // The client shows the order, line 2, before it retries, line 3: but
    // what it shows is the answer to that retry.
    let looped = [lines[0], lines[7], lines[5], lines[6]].join("\n");
    assert_eq!(
        problems_of(&looped),
        [
            "no order has an actor's lines as it wrote them and each message sent before it is \
             received or lost: h.jsonl:2, h.jsonl:3, h.jsonl:4"
        ]
    );
    // What the lines say that no trace says is the trace's reader's to
    // tell, once they are a trace.
    let project = Project::new();
    let unknown = LOST.replace(r#""does":"time out""#, r#""does":"time out","mood":"low""#);
    let taken = project.taken("order", &[("h.jsonl", &unknown)]);
    let Err(Unobserved::Unreadable { file, problems }) = taken.observed(&project.of(), None) else {
        panic!("a step with a key no step has reads");
    };
    assert_eq!(file, "traces/order.json");
    assert!(
        problems[0].starts_with("unknown field `mood`"),
        "{problems:?}"
    );
}

#[test]
fn a_history_is_taken_in_over_no_trace_cox_did_not_take_in() {
    let history = [("h.jsonl", LOST)];
    let project = Project::with(&[
        ("traces/order.json", ORDER),
        ("traces/model.itf.json", ITF),
        ("traces/order.lens.json", LENS),
    ]);
    let (file, problems) = project.refused("order", &history);
    assert_eq!(file, "traces/order.json");
    assert!(
        problems[0].starts_with("the trace was not taken in from a history"),
        "{problems:?}"
    );
    let (file, problems) = project.refused("model", &history);
    assert_eq!(file, "traces/model.itf.json");
    assert!(problems[0].starts_with("the trace is ITF"), "{problems:?}");
    for name in ["order.lens", "order.check", "model.itf", "runs/order"] {
        let (file, problems) = project.refused(name, &history);
        assert_eq!((file.as_str(), problems.len()), (name, 1), "{problems:?}");
    }
    // A name no file can have is told in quotes, as it may be none.
    let (file, problems) = project.refused("", &history);
    assert_eq!((file.as_str(), problems.len()), ("``", 1), "{problems:?}");

    // One it took in is its own to take in again.
    let taken = project.taken("order-lost-answer", &history);
    let (text, _) = taken.observed(&project.of(), None).unwrap();
    project.write("traces/order-lost-answer.json", &text);
    let again = project.taken("order-lost-answer", &history);
    assert_eq!(again.observed(&project.of(), None).unwrap().0, text);
}

#[test]
fn a_history_is_taken_in_where_its_name_says() {
    let project = Project::new();
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write("worktrees/shop/fix-retry/src/orders/service.ts", "");
    let history = [("h.jsonl", LOST)];
    let taken = project.taken("shop/order", &history);
    assert_eq!(taken.shown, "directories/shop/traces/order.json");
    let (_, seen) = taken.observed(&project.of(), None).unwrap();
    let seen = seen.first().clone();
    assert_eq!(
        (
            seen.name.as_str(),
            seen.stem.as_str(),
            seen.shelf.repository.as_deref()
        ),
        ("shop/order", "order", Some("shop"))
    );
    assert_eq!(seen.shelf.within, project.0.join("directories/shop"));
    assert_eq!(project.taken("order", &history).shown, "traces/order.json");

    // A chat in a worktree takes it in on its branch, named either way.
    let worktree =
        crate::contracts::named::Project::of(&project.0.join("worktrees/shop/fix-retry"));
    for name in ["order", "shop/order"] {
        let taken = take_in(&worktree, name, &files(&history)).unwrap();
        assert_eq!(taken.shown, "worktrees/shop/fix-retry/traces/order.json");
    }
}
