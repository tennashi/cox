//! Runs of a pattern's contract from a check's door: what each way a
//! retried request can go is judged to be, and what the page is told.

use serde_json::{Value, json};

use super::*;
use crate::trace::Verdict;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

/// When the client gives up, and sends again.
const B: u64 = 10_000;

fn sent(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "sent", "n": n })
}

/// Request `n` handled, with as many receipts as orders afterwards.
fn ran(at: u64, n: u32, made: u32) -> Value {
    json!({ "at": at, "event": "handled", "n": n, "how": "ran",
            "counts": { "order": made, "receipt": made }, "answer": "201 order o1" })
}

fn kept(at: u64, n: u32, made: u32) -> Value {
    json!({ "at": at, "event": "handled", "n": n, "how": "kept",
            "counts": { "order": made, "receipt": made }, "answer": "201 order o1" })
}

/// `handled` with nobody there to take its answer.
fn untaken(mut handled: Value) -> Value {
    handled.as_object_mut().unwrap().remove("answer");
    handled
}

fn lost(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "request_lost", "n": n })
}

fn doubled(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "request_doubled", "n": n })
}

fn cut(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "answer_lost", "n": n, "how": "closed" })
}

fn silent(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "answer_lost", "n": n, "how": "silent" })
}

fn gave_up(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "gave_up", "n": n })
}

fn answered(at: u64, n: u32) -> Value {
    json!({ "at": at, "event": "answered", "n": n })
}

fn counted(at: u64, order: u32, receipt: u32) -> Value {
    json!({ "at": at, "event": "counted", "counts": { "order": order, "receipt": receipt } })
}

/// Sends the request at `at`, and reads the answer of one handled so.
fn well(at: u64, n: u32, handled: Value) -> [Value; 3] {
    [sent(at, n), handled, answered(at + 6, n)]
}

fn run_text(title: &str, events: &[Value]) -> String {
    json!({
        "title": title,
        "run_of": "place-order",
        "about": { "source": "fault_injection" },
        "time": { "unit": "ms" },
        "events": events,
    })
    .to_string()
}

/// A project with the pattern's contract, listing `faults` beside its
/// own, and one run of it, `run`.
fn project(faults: &[&str], events: &[Value]) -> Project {
    let mut contract: Value = serde_json::from_str(PLACE_ORDER).unwrap();
    let listed = contract["faults"].as_array_mut().unwrap();
    listed.extend(faults.iter().map(|fault| json!(fault)));
    Project::with(&[
        ("contracts/place-order.json", &contract.to_string()),
        ("traces/run.json", &run_text("A run", events)),
    ])
}

/// What became of a run: its own verdict and the step of it, the
/// check's, the cells it was, and the assumptions that broke.
#[derive(Debug, PartialEq)]
struct Came {
    own: Option<(Judged, Option<usize>)>,
    check: Judged,
    cells: Vec<String>,
    broken: Vec<&'static str>,
}

fn came(project: &Project) -> Came {
    let check = project.checked(&of("run")).verdict;
    let trace = project.drawn("run");
    let pattern = trace.pattern.expect("a run of a pattern is drawn as one");
    let broken = (pattern.assumed.iter())
        .filter(|taken| serde_json::to_value(taken.stands).unwrap() == "broken");
    let mut cells = Vec::new();
    for exercise in project.check_file("run").exercises {
        cells.push(format!("{} {}", exercise.cell, exercise.rule));
    }
    Came {
        own: trace.verdict.map(|Verdict { is, at, .. }| (is, at)),
        check,
        cells,
        broken: broken.map(|taken| taken.id).collect(),
    }
}

/// Holds a run to its verdict, and the check of it to the same one.
fn judged(faults: &[&str], events: &[Value], is: Judged, at: Option<usize>, cells: &[&str]) {
    assert_eq!(
        came(&project(faults, events)),
        Came {
            own: Some((is, at)),
            check: is,
            cells: cells.iter().map(|&cell| cell.to_owned()).collect(),
            broken: Vec::new(),
        }
    );
}

const NEW: &str = "absent/none/send send-new";
const LOST_AFTER: &str = "absent/none/lost-answer lost-after-run";
const LOST_BEFORE: &str = "absent/none/lost-request lost-before-run";
const AGAIN: &str = "once/unknown/resend resend-after-run";

#[test]
fn a_request_answered_the_first_time_keeps_the_contract() {
    let events = well(0, 1, ran(3, 1, 1));
    judged(&[], &events, Judged::Conformant, None, &[NEW]);
}

#[test]
fn a_resend_given_the_kept_answer_keeps_the_contract() {
    let [again, gets, reads] = well(B, 2, kept(B + 3, 2, 1));
    let events = [
        sent(0, 1),
        ran(3, 1, 1),
        cut(5, 1),
        gave_up(B, 1),
        again,
        gets,
        reads,
    ];
    judged(&[], &events, Judged::Conformant, None, &[LOST_AFTER, AGAIN]);
    // As where nobody was there to take the first answer.
    let events = events.map(|event| {
        if event["n"] == 1 {
            untaken(event)
        } else {
            event
        }
    });
    judged(&[], &events, Judged::Conformant, None, &[LOST_AFTER, AGAIN]);
}

#[test]
fn a_resend_run_again_breaks_the_contract_at_the_step_it_is_run() {
    let [again, runs, reads] = well(B, 2, ran(B + 3, 2, 2));
    let events = [
        sent(0, 1),
        ran(3, 1, 1),
        silent(5, 1),
        gave_up(B, 1),
        again,
        runs,
        reads,
    ];
    judged(
        &[],
        &events,
        Judged::NonConformant,
        Some(6),
        &[LOST_AFTER, AGAIN],
    );
}

#[test]
fn a_request_lost_and_done_by_the_resend_keeps_the_contract() {
    let first = [sent(0, 1), lost(1, 1), gave_up(B, 1)];
    let soon = well(B, 2, ran(B + 3, 2, 1));
    // Nothing is kept of a request that never came: the resend is not
    // late, whenever it comes.
    let after_a_while = well(35_000, 2, ran(35_003, 2, 1));
    for resend in [soon, after_a_while] {
        let events: Vec<Value> = first.iter().cloned().chain(resend).collect();
        let cells = [LOST_BEFORE, "absent/unknown/resend resend-before-run"];
        judged(&[], &events, Judged::Conformant, None, &cells);
    }
}

#[test]
fn four_sends_are_each_the_cell_they_are() {
    let [again, gets, reads] = well(3 * B, 4, kept(3 * B + 3, 4, 1));
    let events = [
        sent(0, 1),
        lost(1, 1),
        gave_up(B, 1),
        sent(B, 2),
        lost(B + 1, 2),
        gave_up(2 * B, 2),
        sent(2 * B, 3),
        ran(2 * B + 3, 3, 1),
        cut(2 * B + 5, 3),
        gave_up(3 * B, 3),
        again,
        gets,
        reads,
    ];
    let cells = [
        LOST_BEFORE,
        "absent/unknown/lost-request resend-lost",
        "absent/unknown/lost-answer resend-answer-lost",
        AGAIN,
    ];
    judged(&[], &events, Judged::Conformant, None, &cells);
}

#[test]
fn an_effect_beside_the_first_is_judged_too() {
    let [again, mut gets, reads] = well(B, 2, kept(B + 3, 2, 1));
    gets["counts"]["receipt"] = json!(2);
    let events = [
        sent(0, 1),
        ran(3, 1, 1),
        cut(5, 1),
        gave_up(B, 1),
        again,
        gets,
        reads,
    ];
    judged(&[], &events, Judged::NonConformant, Some(6), &[]);

    // One that did not come is no effect too many, and not what one
    // request makes: it may come yet, which a last reading tells.
    let mut none_yet = well(0, 1, ran(3, 1, 1)).to_vec();
    none_yet[1]["counts"]["receipt"] = json!(0);
    let came_of = |events: &[Value]| came(&project(&[], events));
    assert_eq!(
        came_of(&none_yet).own,
        Some((Judged::Inconclusive, None)),
        "a receipt not sent"
    );
    assert_ne!(came_of(&none_yet).check, Judged::Conformant);
    none_yet.push(counted(5_000, 1, 1));
    judged(&[], &none_yet, Judged::Conformant, None, &[NEW]);
}

/// A request handled only after its give-up, or twice, is no cell of
/// the table: what it made is judged, and none of the sends.
#[test]
fn a_request_that_comes_late_is_judged_by_its_counts_alone() {
    let late = ["request_late"];
    let first = [sent(0, 1), gave_up(B, 1), sent(B, 2)];
    let with = |rest: &[Value]| -> Vec<Value> { first.iter().chain(rest).cloned().collect() };
    let before_the_resend = with(&[
        untaken(ran(B + 2, 1, 1)),
        kept(B + 3, 2, 1),
        answered(B + 6, 2),
    ]);
    let after_it = with(&[
        ran(B + 3, 2, 1),
        answered(B + 6, 2),
        untaken(kept(B + 500, 1, 1)),
    ]);
    let the_resend_lost = with(&[
        lost(B + 1, 2),
        untaken(ran(B + 500, 1, 1)),
        gave_up(2 * B, 2),
        sent(2 * B, 3),
        kept(2 * B + 3, 3, 1),
        answered(2 * B + 6, 3),
    ]);
    for right in [before_the_resend, after_it, the_resend_lost] {
        judged(&late, &right, Judged::Conformant, None, &[]);
    }
    let ran_twice = with(&[
        ran(B + 3, 2, 1),
        answered(B + 6, 2),
        untaken(ran(B + 500, 1, 2)),
    ]);
    judged(&late, &ran_twice, Judged::NonConformant, Some(6), &[]);
    // Not listed, it is the contract's assumption that broke, and not
    // the code.
    assert_eq!(
        came(&project(&[], &ran_twice)),
        Came {
            own: None,
            check: Judged::Inconclusive,
            cells: Vec::new(),
            broken: vec!["request_late"],
        }
    );
}

#[test]
fn a_request_delivered_twice_is_judged_by_its_counts_alone() {
    let twice = ["request_twice"];
    let with = |second: Value| {
        [
            sent(0, 1),
            doubled(1, 1),
            ran(3, 1, 1),
            second,
            answered(6, 1),
        ]
    };
    for second in [kept(4, 1, 1), untaken(kept(4, 1, 1)), lost(4, 1)] {
        judged(&twice, &with(second), Judged::Conformant, None, &[]);
    }
    let ran_twice = with(ran(4, 1, 2));
    judged(&twice, &ran_twice, Judged::NonConformant, Some(4), &[]);
    assert_eq!(
        came(&project(&[], &ran_twice)).broken,
        ["request_twice"],
        "not listed, the assumption broke"
    );
    assert_eq!(came(&project(&[], &ran_twice)).own, None);
}

/// Late is when the resend is handled, and not when it is sent.
#[test]
fn a_resend_is_late_once_the_answer_is_no_longer_to_be_kept() {
    let resent = |at: u64, handled: Value| -> Vec<Value> {
        let first = [sent(0, 1), ran(3, 1, 1), cut(5, 1), gave_up(B, 1)];
        first.into_iter().chain(well(at, 2, handled)).collect()
    };
    let inside = resent(29_998, kept(30_003, 2, 1));
    judged(&[], &inside, Judged::Conformant, None, &[LOST_AFTER, AGAIN]);
    let inside_ran = resent(29_998, ran(30_003, 2, 2));
    let cells = [LOST_AFTER, AGAIN];
    judged(&[], &inside_ran, Judged::NonConformant, Some(6), &cells);

    let outside = resent(30_001, ran(30_004, 2, 2));
    assert_eq!(
        came(&project(&[], &outside)),
        Came {
            own: None,
            check: Judged::Inconclusive,
            cells: Vec::new(),
            broken: vec!["resend_late"],
        }
    );
    let cells = [LOST_AFTER, "once/unknown/late-resend resend-after-run"];
    let late = ["resend_late"];
    judged(&late, &outside, Judged::NonConformant, Some(6), &cells);
    let right = resent(30_001, kept(30_004, 2, 1));
    judged(&late, &right, Judged::Conformant, None, &cells);
}

/// With no times, a resend that ran again may have come when the answer
/// was no longer to be kept.
#[test]
fn a_run_with_no_times_accuses_the_code_of_nothing_a_late_resend_explains() {
    let untimed = |events: Vec<Value>| -> Vec<Value> {
        let mut events = events;
        for event in &mut events {
            event.as_object_mut().unwrap().remove("at");
        }
        events
    };
    let first = [sent(0, 1), ran(3, 1, 1), cut(5, 1), gave_up(B, 1)];
    let with = |handled: Value| {
        let resend = well(B, 2, handled);
        untimed(first.iter().cloned().chain(resend).collect())
    };
    let again = with(ran(B + 3, 2, 2));
    assert_eq!(
        came(&project(&[], &again)),
        Came {
            own: Some((Judged::Inconclusive, Some(6))),
            check: Judged::Inconclusive,
            cells: Vec::new(),
            broken: Vec::new(),
        }
    );
    let cells = [LOST_AFTER, AGAIN];
    let listed = ["resend_late"];
    judged(&listed, &again, Judged::NonConformant, Some(6), &cells);
    let kept_once = with(kept(B + 3, 2, 1));
    judged(&[], &kept_once, Judged::Conformant, None, &cells);
}

#[test]
fn a_run_that_breaks_an_assumption_says_nothing_of_the_code() {
    let unasked = [
        sent(0, 1),
        ran(3, 1, 1),
        silent(5, 1),
        sent(2_000, 2),
        ran(2_003, 2, 2),
        answered(2_006, 2),
    ];
    let mut other_body = [
        sent(0, 1),
        ran(3, 1, 1),
        cut(5, 1),
        gave_up(B, 1),
        sent(B, 2),
        ran(B + 3, 2, 2),
        answered(B + 6, 2),
    ];
    other_body[0]["body"] = json!("one book");
    other_body[4]["body"] = json!("two books");
    let answered_already = [
        sent(0, 1),
        ran(3, 1, 1),
        answered(6, 1),
        sent(B, 2),
        kept(B + 3, 2, 1),
        answered(B + 6, 2),
    ];
    for (events, broken) in [
        (&unasked[..], "one_at_a_time"),
        (&other_body, "same_body"),
        (&answered_already, "one_at_a_time"),
    ] {
        assert_eq!(
            came(&project(&[], events)),
            Came {
                own: None,
                check: Judged::Inconclusive,
                cells: Vec::new(),
                broken: vec![broken],
            }
        );
    }
    let project = project(&[], &unasked);
    let why = "Taken for granted, and not so at step 4: Shop sends one request at a time, and \
               sends again only once it gave up. The run says nothing of the code.";
    let summary = project.checked(&of("run")).to_string();
    assert_eq!(project.check_file("run").verdict.reason, why);
    assert!(
        summary.contains(&format!("\n  step 4  {why}\n")),
        "{summary}"
    );
    assert_eq!(summary.matches(why).count(), 1, "{summary}");
    // The counts are shown as what they are all the same.
    let pattern = project.drawn("run").pattern.unwrap();
    assert!(pattern.effects.iter().all(|effect| effect.over));
}

/// The invariants a check of `run` has evidence of, as conformant.
fn proved(project: &Project) -> Vec<String> {
    let evidence = project.text("contracts/place-order.evidence.json");
    let evidence: Value = serde_json::from_str(&evidence).unwrap();
    let records = evidence["records"].as_array().unwrap();
    records
        .iter()
        .filter(|record| record["verdict"] == "conformant")
        .map(|record| record["for"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_fault_is_survived_in_a_run_it_happened_in_alone() {
    let survived = |fault: Value| {
        let first = [sent(0, 1), ran(3, 1, 1), fault, gave_up(B, 1)];
        let again = well(B, 2, kept(B + 3, 2, 1));
        let events: Vec<Value> = first.into_iter().chain(again).collect();
        let project = project(&[], &events);
        project.checked(&of("run"));
        let mut proved = proved(&project);
        proved.retain(|item| item.starts_with("survives-"));
        proved
    };
    assert_eq!(survived(cut(5, 1)), ["survives-answer-lost-closed"]);
    assert_eq!(survived(silent(5, 1)), ["survives-answer-lost-silent"]);
}

/// The state of the table is told from the first effect alone, and the
/// rule says more: that the resend is given the answer, and no work done.
#[test]
fn a_resend_that_goes_wrong_where_the_first_effect_does_not_show_it_proves_no_rule() {
    let with = |handled: Value| {
        let first = [sent(0, 1), ran(3, 1, 1), cut(5, 1), gave_up(B, 1)];
        let events: Vec<Value> = first.into_iter().chain(well(B, 2, handled)).collect();
        let project = project(&[], &events);
        project.checked(&of("run"));
        proved(&project)
    };
    let rule = "resend-after-run".to_owned();
    assert!(with(kept(B + 3, 2, 1)).contains(&rule));
    let mut conflict = kept(B + 3, 2, 1);
    conflict["answer"] = json!("409 duplicate key");
    let mut receipt = kept(B + 3, 2, 1);
    receipt["counts"]["receipt"] = json!(2);
    for wrong in [conflict, receipt, ran(B + 3, 2, 1)] {
        assert!(!with(wrong.clone()).contains(&rule), "{wrong}");
    }
}

#[test]
fn a_run_that_ends_before_all_is_settled_is_inconclusive() {
    let late = [sent(0, 1), gave_up(B, 1), ran(B + 3, 1, 1)];
    let copy_on_its_way = [sent(0, 1), doubled(1, 1), ran(3, 1, 1), answered(6, 1)];
    for (fault, events) in [
        ("request_late", &late[..]),
        ("request_twice", &copy_on_its_way),
    ] {
        judged(&[fault], events, Judged::Inconclusive, None, &[]);
    }
}

/// No one sees an answer lost on a connection that looks open, so that a
/// run of a real client may say only that it gave up.
#[test]
fn a_give_up_no_loss_explains_accuses_the_code_only_of_what_the_contract_lists() {
    let twice = |faults: Value| {
        let first = [sent(0, 1), ran(3, 1, 1), gave_up(B, 1)];
        let events: Vec<Value> = first
            .into_iter()
            .chain(well(B, 2, ran(B + 3, 2, 2)))
            .collect();
        let project = project(&[], &events);
        let mut contract: Value = serde_json::from_str(PLACE_ORDER).unwrap();
        contract["faults"] = faults;
        project.write("contracts/place-order.json", &contract.to_string());
        came(&project).own
    };
    assert_eq!(
        twice(json!(["request_lost"])),
        Some((Judged::Inconclusive, Some(3)))
    );
    assert_eq!(
        twice(json!(["answer_lost_closed", "answer_lost_silent"])),
        Some((Judged::NonConformant, Some(5)))
    );
}

#[test]
fn a_request_no_one_handled_says_nothing_of_the_code() {
    let events = [sent(0, 1), lost(1, 1), gave_up(B, 1)];
    let came = came(&project(&[], &events));
    assert_eq!(came.own, Some((Judged::Inconclusive, None)));
    assert_ne!(came.check, Judged::Conformant);
}

#[test]
fn what_the_configuration_documents_of_a_pattern_is_as_it_says() {
    let document = include_str!("../../../../../docs/configuration.md");
    let (_, patterns) = document
        .split_once("\n### Verification patterns\n")
        .unwrap();
    let (patterns, _) = patterns.split_once("\n### ").unwrap();
    let examples: Vec<&str> = patterns
        .split("```json\n")
        .skip(1)
        .filter_map(|block| block.split("```").next())
        .collect();
    let [contract, run] = examples.as_slice() else {
        panic!("the document has a contract and a run of it: {examples:?}");
    };
    let project = Project::with(&[
        ("contracts/place-order.json", contract),
        ("traces/run.json", run),
    ]);
    assert_eq!(
        came(&project),
        Came {
            own: Some((Judged::Conformant, None)),
            check: Judged::Conformant,
            cells: vec![LOST_AFTER.to_owned(), AGAIN.to_owned()],
            broken: Vec::new(),
        }
    );
    // The ids a mutation protects, and each fault there is.
    let mut all: Value = serde_json::from_str(contract).unwrap();
    all["mutations"] = json!([{ "id": "m", "breaks": "b", "fail": ["t"],
                                "protects": ["resend-after-run", "effects-once", "resend-in-time"] }]);
    let faults = all["faults"].as_array_mut().unwrap();
    faults.extend(["request_late", "request_twice", "resend_late"].map(Value::from));
    project.write("contracts/place-order.json", &all.to_string());
    let covered = project.drawn("run").pattern.unwrap().covered;
    assert_eq!(covered.len(), 6);
    for fault in covered {
        assert!(
            patterns.contains(&format!("| `{}` | ", fault.fault)),
            "{}",
            fault.fault
        );
    }
}
