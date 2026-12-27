//! Runs of a pattern's contract from a check's door: what each says of
//! each property of the contract, and what evidence it leaves.

use serde_json::{Value, json};

use super::*;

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

/// A project with the pattern's contract, which `edit` changes, and one
/// run of it, `run`.
fn project_of(edit: impl FnOnce(&mut Value), events: &[Value]) -> Project {
    let mut contract: Value = serde_json::from_str(PLACE_ORDER).unwrap();
    edit(&mut contract);
    Project::with(&[
        ("contracts/place-order/contract.json", &contract.to_string()),
        (
            "contracts/place-order/runs/run.json",
            &run_text("A run", events),
        ),
    ])
}

/// The same, listing `faults` beside its own.
fn project(faults: &[&str], events: &[Value]) -> Project {
    project_of(
        |contract| {
            let listed = contract["world"]["network"]["faults"].as_array_mut();
            listed
                .unwrap()
                .extend(faults.iter().map(|fault| json!(fault)));
        },
        events,
    )
}

/// What the run says of each property, with the scenario it is of for it
/// and the step that shows it, once its check says the same.
fn says(project: &Project) -> Vec<String> {
    let checked = project.checked(&of("place-order/run"));
    let trace = project.drawn("place-order/run");
    let pattern = trace.pattern.expect("a run of a pattern is drawn as one");
    let worst = Judged::strictest(pattern.properties.iter().map(|property| property.is));
    assert_eq!(Some(checked.verdict), worst, "the check says the worst");
    assert_eq!(trace.verdict.map(|verdict| verdict.is), worst);
    let given = project.check_file("place-order/run").given;
    let properties = pattern.properties.into_iter().map(|property| {
        let mut targets = vec![property.id.clone()];
        targets.extend((property.scenario).map(|scenario| format!("{}.{scenario}", property.id)));
        for target in &targets {
            let judged = given.iter().find(|given| given.invariant == *target);
            assert_eq!(
                judged.map(|judged| judged.is),
                Some(property.is),
                "{target}"
            );
        }
        let step = property.step;
        format!(
            "{} {:?}{}",
            targets.pop().unwrap(),
            property.is,
            step.map_or_else(String::new, |step| format!(" at {step}"))
        )
    });
    properties.collect()
}

/// The invariants a check of `run` has evidence of, as conformant.
fn proved(project: &Project) -> Vec<String> {
    let found = project.found("place-order/run").remove(0);
    let records = found.records.into_iter();
    records
        .filter(|record| record.verdict == Judged::Conformant)
        .map(|record| record.target)
        .collect()
}

/// A first send handled, its answer lost as `lost` says, and given up.
fn first(lost: Value) -> Vec<Value> {
    vec![sent(0, 1), ran(3, 1, 1), lost, gave_up(B, 1)]
}

fn then(first: Vec<Value>, rest: impl IntoIterator<Item = Value>) -> Vec<Value> {
    first.into_iter().chain(rest).collect()
}

/// Sent by another intent, from the terminal `from`.
fn by_another(mut sent: Value, from: u32) -> Value {
    sent["intent"] = json!(2);
    if from > 1 {
        sent["from"] = json!(from);
    }
    sent
}

#[test]
fn a_run_says_of_each_property_what_it_shows_in_its_scenario() {
    let events = well(0, 1, ran(3, 1, 1));
    let normal = project(&[], &events);
    assert_eq!(
        says(&normal),
        [
            "no-duplicate-order.normal Conformant",
            "no-dropped-order.normal Conformant",
            "order-and-receipt-match.normal Conformant",
        ]
    );
    assert_eq!(
        proved(&normal),
        [
            "no-duplicate-order",
            "no-duplicate-order.normal",
            "no-dropped-order",
            "no-dropped-order.normal",
            "order-and-receipt-match",
            "order-and-receipt-match.normal",
        ]
    );

    // A property that the scenario does not try is judged all the same,
    // and that is no evidence of any scenario of it.
    let resent = then(first(cut(5, 1)), well(B, 2, kept(B + 3, 2, 1)));
    let resent = project(&[], &resent);
    assert_eq!(
        says(&resent),
        [
            "no-duplicate-order.answer-lost-closed Conformant",
            "no-dropped-order Conformant",
            "order-and-receipt-match Conformant",
        ]
    );
    assert_eq!(
        proved(&resent),
        [
            "no-duplicate-order",
            "no-duplicate-order.answer-lost-closed",
            "no-dropped-order",
            "order-and-receipt-match",
        ]
    );
}

#[test]
fn a_run_that_breaks_one_property_is_evidence_of_the_others() {
    let events = then(first(silent(5, 1)), well(B, 2, ran(B + 3, 2, 2)));
    let project = project(&[], &events);
    assert_eq!(
        says(&project),
        [
            "no-duplicate-order.answer-lost-silent NonConformant at 6",
            "no-dropped-order Conformant",
            "order-and-receipt-match Conformant",
        ]
    );
    assert_eq!(
        proved(&project),
        ["no-dropped-order", "order-and-receipt-match"]
    );
    let trace = project.drawn("place-order/run");
    assert_eq!(
        trace.verdict.unwrap().reason,
        "no-duplicate-order: 2 orders for one intent."
    );
    assert_eq!(
        trace.pattern.unwrap().headline.en,
        "The answer was lost on the way, and the resend did the work again: 2 orders and 2 \
         receipt emails."
    );
}

#[test]
fn each_fault_alone_is_a_scenario_of_its_own_and_so_is_one_that_comes_twice() {
    let lost_twice = [
        sent(0, 1),
        lost(3, 1),
        gave_up(B, 1),
        sent(B, 2),
        lost(B + 3, 2),
        gave_up(2 * B, 2),
    ];
    let doubled_once = [
        sent(0, 1),
        doubled(1, 1),
        ran(3, 1, 1),
        kept(4, 1, 1),
        answered(6, 1),
    ];
    let late = [
        sent(0, 1),
        gave_up(B, 1),
        sent(B, 2),
        untaken(ran(B + 1, 1, 1)),
    ];
    for (events, of) in [
        (
            then(
                vec![sent(0, 1), lost(3, 1), gave_up(B, 1)],
                well(B, 2, ran(B + 3, 2, 1)),
            ),
            "request-lost",
        ),
        (
            then(lost_twice.to_vec(), well(2 * B, 3, ran(2 * B + 3, 3, 1))),
            "request-lost",
        ),
        (doubled_once.to_vec(), "request-twice"),
        (
            then(late.to_vec(), [kept(B + 3, 2, 1), answered(B + 6, 2)]),
            "request-late",
        ),
    ] {
        let project = project(&["request_late", "request_twice"], &events);
        assert_eq!(
            says(&project)[0],
            format!("no-duplicate-order.{of} Conformant")
        );
    }
}

/// The server looks for the answer it kept when the resend is handled,
/// and not when it is sent.
#[test]
fn a_resend_is_late_once_the_server_looks_for_the_answer_no_more() {
    let at = |at: u64, handled: Value| {
        let events = then(first(cut(5, 1)), well(at, 2, handled));
        says(&project(&[], &events)).swap_remove(0)
    };
    assert_eq!(
        at(29_998, kept(30_003, 2, 1)),
        "no-duplicate-order.answer-lost-closed Conformant"
    );
    assert_eq!(
        at(30_001, ran(30_004, 2, 2)),
        "no-duplicate-order.resend-late NonConformant at 6"
    );
    assert_eq!(
        at(30_001, kept(30_004, 2, 1)),
        "no-duplicate-order.resend-late Conformant"
    );
}

#[test]
fn another_intent_is_no_duplicate_and_is_not_to_be_given_the_first_ones_answer() {
    let again = |handled: Value| {
        let [sends, handled, reads] = well(15_000, 2, handled);
        let first = well(0, 1, ran(3, 1, 1)).to_vec();
        says(&project(
            &[],
            &then(first, [by_another(sends, 1), handled, reads]),
        ))
    };
    assert_eq!(
        again(ran(15_003, 2, 2)),
        [
            "no-duplicate-order Conformant",
            "no-dropped-order.same-again Conformant",
            "order-and-receipt-match Conformant",
        ]
    );
    assert_eq!(
        again(kept(15_003, 2, 1))[1],
        "no-dropped-order.same-again NonConformant at 6"
    );

    // Another terminal asks while the first still waits.
    let [sends, handled, reads] = well(5_000, 2, kept(5_003, 2, 1));
    let events = [
        sent(0, 1),
        ran(3, 1, 1),
        cut(5, 1),
        by_another(sends, 2),
        handled,
        reads,
    ];
    assert_eq!(
        says(&project(&[], &events))[1],
        "no-dropped-order.other-terminal NonConformant at 6"
    );
}

/// A server that answers with success and has nothing written: the first
/// commit was rolled back, and its answer was kept.
#[test]
fn a_kept_answer_of_work_that_was_rolled_back_is_a_dropped_intent() {
    let mut rolled_back = ran(3, 1, 0);
    rolled_back["answer"] = json!("201 order o1");
    let events = [
        vec![sent(0, 1), rolled_back, cut(5, 1), gave_up(B, 1)],
        well(B, 2, kept(B + 3, 2, 0)).to_vec(),
    ]
    .concat();
    let project = project(&[], &events);
    assert_eq!(
        says(&project),
        [
            "no-duplicate-order.answer-lost-closed Conformant",
            "no-dropped-order NonConformant at 7",
            "order-and-receipt-match Conformant",
        ]
    );
}

#[test]
fn orders_and_receipts_that_do_not_match_break_their_own_property() {
    let mut events = then(first(silent(5, 1)), well(B, 2, ran(B + 3, 2, 2)));
    events[5]["counts"]["receipt"] = json!(1);
    let one_receipt = project(&[], &events);
    assert_eq!(
        says(&one_receipt),
        [
            "no-duplicate-order.answer-lost-silent NonConformant at 6",
            "no-dropped-order Conformant",
            "order-and-receipt-match NonConformant at 6",
        ]
    );

    // One that comes after the answer is seen by a last reading.
    let mut events = well(0, 1, ran(3, 1, 1)).to_vec();
    events[1]["counts"]["receipt"] = json!(0);
    assert_eq!(
        says(&project(&[], &events))[2],
        "order-and-receipt-match.normal NonConformant at 2"
    );
    events.push(counted(5_000, 1, 1));
    assert_eq!(
        says(&project(&[], &events))[2],
        "order-and-receipt-match.normal Conformant"
    );
}

#[test]
fn a_run_that_ends_early_verifies_nothing_and_says_why() {
    let why = |events: &[Value]| {
        let project = project(&["request_late", "request_twice"], events);
        let says = says(&project);
        assert!(
            says.iter().all(|one| one.ends_with(" Inconclusive")),
            "{says:?}"
        );
        let trace = project.drawn("place-order/run");
        trace.verdict.unwrap().reason
    };
    assert_eq!(
        why(&first(cut(5, 1))),
        "no-duplicate-order: The run ends before Shop has an answer."
    );
    assert_eq!(
        why(&[sent(0, 1), doubled(1, 1), ran(3, 1, 1), answered(6, 1)]),
        "no-duplicate-order: The run ends while a request is on its way to orders-api still."
    );
    assert_eq!(
        why(&[sent(0, 1), lost(1, 1), gave_up(B, 1)]),
        "no-duplicate-order: orders-api handled no request in this run."
    );
}

/// What is broken already is broken, however the run goes on.
#[test]
fn a_run_that_ends_early_still_shows_what_it_broke() {
    let events = then(first(silent(5, 1)), [sent(B, 2), ran(B + 3, 2, 2)]);
    assert_eq!(
        says(&project(&[], &events))[0],
        "no-duplicate-order.answer-lost-silent NonConformant at 6"
    );
}

#[test]
fn what_is_made_after_the_last_request_is_of_no_intent_that_can_be_told() {
    let two = |last: Value| {
        let [sends, handled, reads] = well(15_000, 2, ran(15_003, 2, 2));
        let first = well(0, 1, ran(3, 1, 1)).to_vec();
        says(&project(
            &[],
            &then(first, [by_another(sends, 1), handled, reads, last]),
        ))
    };
    assert_eq!(
        two(counted(20_000, 3, 3)),
        [
            "no-duplicate-order Inconclusive at 7",
            "no-dropped-order.same-again Conformant",
            "order-and-receipt-match Conformant",
        ]
    );
    // Of one intent, there is no other it can be of.
    let mut one = well(0, 1, ran(3, 1, 1)).to_vec();
    one.push(counted(20_000, 2, 2));
    assert_eq!(
        says(&project(&[], &one))[0],
        "no-duplicate-order.normal NonConformant at 4"
    );
}

/// What went wrong in several ways at once tells of no scenario, and is
/// judged by the property alone, so that a break is not lost.
#[test]
fn a_run_of_two_scenarios_at_once_is_evidence_of_neither() {
    let events = [
        vec![
            sent(0, 1),
            lost(3, 1),
            gave_up(B, 1),
            sent(B, 2),
            ran(B + 3, 2, 1),
            silent(B + 5, 2),
            gave_up(2 * B, 2),
        ],
        well(2 * B, 3, ran(2 * B + 3, 3, 2)).to_vec(),
    ]
    .concat();
    assert_eq!(
        says(&project(&[], &events))[0],
        "no-duplicate-order NonConformant at 9"
    );
    // Nor does a fault that the contract does not list.
    let twice = [
        sent(0, 1),
        doubled(1, 1),
        ran(3, 1, 1),
        kept(4, 1, 1),
        answered(6, 1),
    ];
    assert_eq!(
        says(&project(&[], &twice))[0],
        "no-duplicate-order Conformant"
    );
}

/// With no times, whether a resend was late is not known, and neither is
/// the scenario; what was made twice was made twice.
#[test]
fn a_run_with_no_times_is_judged_by_its_counts_and_is_of_no_scenario() {
    let with = |handled: Value| {
        let mut events = then(first(cut(5, 1)), well(B, 2, handled));
        for event in &mut events {
            event.as_object_mut().unwrap().remove("at");
        }
        says(&project(&[], &events)).swap_remove(0)
    };
    assert_eq!(
        with(ran(B + 3, 2, 2)),
        "no-duplicate-order NonConformant at 6"
    );
    assert_eq!(with(kept(B + 3, 2, 1)), "no-duplicate-order Conformant");
}

/// No one sees an answer lost on a connection that looks open, so that a
/// run of a real client may say only that it gave up.
#[test]
fn a_give_up_that_no_loss_explains_is_of_no_scenario() {
    let first = vec![sent(0, 1), ran(3, 1, 1), gave_up(B, 1)];
    let events = then(first, well(B, 2, kept(B + 3, 2, 1)));
    assert_eq!(
        says(&project(&[], &events))[0],
        "no-duplicate-order Conformant"
    );
}

#[test]
fn what_the_configuration_documents_of_a_pattern_is_as_it_says() {
    let document = include_str!("../../../../../../docs/configuration.md");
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
        ("contracts/place-order/contract.json", contract),
        ("contracts/place-order/runs/run.json", run),
    ]);
    assert_eq!(
        says(&project)[0],
        "no-duplicate-order.answer-lost-silent Conformant"
    );
    // Each scenario there is, and each fault that a contract lists.
    let mut all: Value = serde_json::from_str(contract).unwrap();
    let every = [
        "request_lost",
        "answer_lost_closed",
        "answer_lost_silent",
        "request_late",
        "request_twice",
    ];
    all["world"]["network"]["faults"] = json!(every);
    all["world"]["person"]["same_body_elsewhere"] = json!(true);
    all["world"]["person"]["new_intent_same_body"] = json!(true);
    project.write("contracts/place-order/contract.json", &all.to_string());
    let of = crate::contracts::contract::of_pattern(
        &crate::contracts::named::Project::of(&project.0),
        "place-order",
        None,
    );
    let Ok(of) = of else { panic!("it reads") };
    let scenarios: std::collections::BTreeSet<String> = (of.pattern.searches().iter())
        .filter_map(|search| Some(search.target().split_once('.')?.1.to_owned()))
        .collect();
    assert_eq!(scenarios.len(), 9);
    for id in scenarios.iter().map(String::as_str).chain(every) {
        assert!(patterns.contains(&format!("| `{id}` | ")), "{id}");
    }
}
