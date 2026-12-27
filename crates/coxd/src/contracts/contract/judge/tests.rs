use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::contracts::contract::table;
use crate::contracts::trace::{Judges, Seen, Verdict, ViewWords, Words};

const ORDER: &str = include_str!("../fixtures/order.json");

/// A run built step by step, as a trace read through its binding gives
/// it: each step keeps the truth and the belief of the one before unless
/// it says another, and is taken a second after it unless it says when.
struct Run {
    seen: Observed,
}

/// The binding of the order example: the fact `order` is the state, the
/// client's belief of it the view.
fn binding() -> Binding {
    let does = |labels: &[&str]| Telling::Does(labels.iter().map(|&l| l.to_owned()).collect());
    Binding {
        place: "contract".to_owned(),
        contract: "order".to_owned(),
        viewed: Some(Viewed {
            fact: "order".to_owned(),
            party: "client".to_owned(),
            state: Words::default(),
            view: ViewWords {
                none: Some("none".to_owned()),
                unknown: Some("unknown".to_owned()),
                ..ViewWords::default()
            },
        }),
        events: vec![
            ("place".to_owned(), does(&["clientSend", "POST /orders"])),
            ("retry".to_owned(), does(&["clientRetry", "retry *"])),
            ("query".to_owned(), does(&["GET /orders*"])),
            ("cancel".to_owned(), does(&["DELETE /orders/*"])),
            ("lost-answer".to_owned(), Telling::Loses(Lost::Answer)),
            ("lost-request".to_owned(), Telling::Loses(Lost::Request)),
        ],
        verdict_for: Vec::new(),
    }
}

impl Run {
    /// A run that starts with the truth `truth`, the client believing
    /// nothing, at 0 ms.
    fn start(truth: &str) -> Self {
        Self {
            seen: Observed {
                name: "run".to_owned(),
                stem: "run".to_owned(),
                files: Vec::new(),
                binding: binding(),
                several: false,
                elsewhere: Vec::new(),
                fellows: Vec::new(),
                steps: vec![Seen {
                    label: "start".to_owned(),
                    by: None,
                    time: Some((0.0, 0.0)),
                    unordered: false,
                    truth: Some(truth.to_owned()),
                    belief: Believed::Nothing,
                    waiting: Vec::new(),
                }],
                messages: Vec::new(),
                clock: Clock::Millis,
                verdict: None,
                commit: None,
                of_the_model: false,
                judges: Judges::Requests,
                status: None,
                shelf: crate::contracts::shelf::Shelf {
                    within: PathBuf::new(),
                    repository: None,
                    holds: crate::contracts::shelf::Holds::Single,
                    by: crate::contracts::shelf::By::File,
                },
            },
        }
    }

    fn last(&mut self) -> &mut Seen {
        self.seen.steps.last_mut().unwrap()
    }

    fn at(&self) -> usize {
        self.seen.steps.len() - 1
    }

    /// A step of `by`, or of the world for `""`.
    fn step(&mut self, by: &str, label: &str) -> &mut Self {
        let before = self.last().clone();
        self.seen.steps.push(Seen {
            label: label.to_owned(),
            by: (!by.is_empty()).then(|| by.to_owned()),
            time: before
                .time
                .map(|(_, latest)| (latest + 1000.0, latest + 1000.0)),
            unordered: false,
            waiting: Vec::new(),
            ..before
        });
        self
    }

    /// `count` steps of the world at which nothing changes.
    fn ticks(&mut self, count: usize) -> &mut Self {
        for _ in 0..count {
            self.step("", "tick");
        }
        self
    }

    fn truth(&mut self, truth: &str) -> &mut Self {
        self.last().truth = Some(truth.to_owned());
        self
    }

    fn believes(&mut self, belief: Believed) -> &mut Self {
        self.last().belief = belief;
        self
    }

    fn claims(&mut self, claim: &str) -> &mut Self {
        self.believes(Believed::Claims(claim.to_owned()))
    }

    /// When the last step was taken, in milliseconds.
    fn time(&mut self, earliest: f64, latest: f64) -> &mut Self {
        self.last().time = Some((earliest, latest));
        self
    }

    fn untimed(&mut self) -> &mut Self {
        self.last().time = None;
        self
    }

    /// The last step's order with the one before is not known.
    fn unordered(&mut self) -> &mut Self {
        self.last().unordered = true;
        self
    }

    fn waiting(&mut self, other: &str) -> &mut Self {
        self.last().waiting.push(other.to_owned());
        self
    }

    /// The last step's actor sends `id` to `to`.
    fn sends(&mut self, id: &str, to: &str) -> &mut Self {
        let (sent, from) = (self.at(), self.last().by.clone().unwrap());
        self.seen.messages.push(Carried {
            id: id.to_owned(),
            from,
            to: to.to_owned(),
            sent,
            delivered: Vec::new(),
            lost: None,
        });
        self
    }

    fn message(&mut self, id: &str) -> &mut Carried {
        let messages = self.seen.messages.iter_mut();
        messages.rev().find(|message| message.id == id).unwrap()
    }

    fn receives(&mut self, id: &str) -> &mut Self {
        let at = self.at();
        self.message(id).delivered.push(at);
        self
    }

    fn loses(&mut self, id: &str) -> &mut Self {
        let at = self.at();
        self.message(id).lost = Some(at);
        self
    }

    /// The client places an order that the API commits, whose answer is
    /// lost, and times out: steps 1 to 4, left in placed/unknown.
    fn lost_answer() -> Self {
        let mut run = Self::start("absent");
        run.step("client", "POST /orders")
            .sends("req1", "api")
            .believes(Believed::Pending);
        run.step("api", "COMMIT")
            .receives("req1")
            .truth("placed")
            .sends("res1", "client");
        run.step("", "drop").loses("res1");
        run.step("client", "time out").believes(Believed::Unknown);
        run
    }

    /// The client retries, the API answers, the client receives: three
    /// steps, left in placed/placed.
    fn retry_answered(&mut self) -> &mut Self {
        self.step("client", "retry POST /orders")
            .sends("req2", "api")
            .believes(Believed::Pending);
        self.step("api", "replay")
            .receives("req2")
            .sends("res2", "client");
        self.step("client", "show")
            .receives("res2")
            .claims("placed")
    }

    fn judged_with(&self, given: &[Given]) -> Result<Walk, Unfit> {
        judge(&table::read(ORDER).unwrap(), &self.seen, given)
    }

    fn judged(&self) -> Walk {
        self.judged_with(&[]).unwrap()
    }
}

fn word(of: impl serde::Serialize) -> String {
    let value = serde_json::to_value(of).unwrap();
    value.as_str().unwrap().to_owned()
}

/// Each exercise of `walk`: its steps, cell, rule, why and the step it
/// is judged at.
fn exercises(walk: &Walk) -> Vec<String> {
    let line = |exercise: &Exercise| {
        format!(
            "{}-{} {} {} {}{}",
            exercise.steps[0],
            exercise.steps[1],
            exercise.cell,
            exercise.rule,
            word(exercise.why),
            exercise.at.map_or_else(String::new, |at| format!(" @{at}"))
        )
    };
    walk.exercises.iter().map(line).collect()
}

fn ways(walk: &Walk) -> Vec<String> {
    let line = |way: &WayJudged| {
        format!(
            "{}-{} {} {}{}",
            way.steps[0],
            way.steps[1],
            way.way,
            word(way.why),
            way.at.map_or_else(String::new, |at| format!(" @{at}"))
        )
    };
    walk.ways.iter().map(line).collect()
}

fn findings(walk: &Walk) -> Vec<String> {
    let line = |finding: &Finding| {
        format!(
            "{}{}",
            word(finding.is),
            finding.at.map_or_else(String::new, |at| format!(" @{at}"))
        )
    };
    walk.findings.iter().map(line).collect()
}

fn targets(walk: &Walk) -> Vec<String> {
    let line = |target: &Target| format!("{} {}", target.id, word(target.is));
    walk.targets.iter().map(line).collect()
}

fn verdict(walk: &Walk) -> String {
    format!(
        "{}{}",
        word(walk.verdict.is),
        walk.verdict
            .at
            .map_or_else(String::new, |at| format!(" @{at}"))
    )
}

/// The order contract with `edit` made to it.
fn table_with(edit: impl FnOnce(&mut Value)) -> Table {
    let mut contract: Value = serde_json::from_str(ORDER).unwrap();
    edit(&mut contract);
    table::read(&contract.to_string()).unwrap()
}

/// The Quint run whose first answer the network drops, and whose retry
/// is answered: the steps of the real `order-retry.itf.json`, as its
/// lens gives them.
fn quint_retry() -> Run {
    let mut run = Run::start("absent");
    run.ticks(3);
    run.step("client", "clientSend")
        .sends("m1", "api")
        .believes(Believed::Pending);
    run.step("api", "apiHandle")
        .receives("m1")
        .truth("placed")
        .sends("m2", "client");
    run.step("", "dropMessage").loses("m2");
    run.ticks(3);
    run.step("client", "clientTimeout")
        .believes(Believed::Unknown);
    run.ticks(1);
    run.step("client", "clientRetry")
        .sends("m3", "api")
        .believes(Believed::Pending);
    run.ticks(1);
    run.step("api", "apiHandle")
        .receives("m3")
        .sends("m4", "client");
    run.ticks(3);
    run.step("client", "clientReceive")
        .receives("m4")
        .claims("placed");
    run
}

/// The Quint run in which the invariant held: the first answer and the
/// retry are lost, and the run ends while the client waits on its second
/// retry, as the real `order-held.itf.json` has it.
fn quint_held() -> Run {
    let mut run = Run::start("absent");
    run.ticks(1);
    run.step("client", "clientSend")
        .sends("m1", "api")
        .believes(Believed::Pending);
    run.step("api", "apiHandle")
        .receives("m1")
        .truth("placed")
        .sends("m2", "client");
    run.step("", "dropMessage").loses("m2");
    run.ticks(2);
    run.step("client", "clientTimeout")
        .believes(Believed::Unknown);
    run.step("client", "clientRetry")
        .sends("m3", "api")
        .believes(Believed::Pending);
    run.step("", "dropMessage").loses("m3");
    run.ticks(4);
    run.step("client", "clientTimeout")
        .believes(Believed::Unknown);
    run.step("client", "clientRetry")
        .sends("m4", "api")
        .believes(Believed::Pending);
    run.ticks(1);
    run.step("", "dropMessage").loses("m4");
    run.ticks(3);
    run.seen.status = Some("ok".to_owned());
    run
}

#[test]
fn the_quint_run_that_retries_is_conformant_rule_by_rule() {
    let walk = quint_retry().judged();

    assert_eq!(
        exercises(&walk),
        [
            "4-10 absent/none/lost-answer lost-after-commit as_expected",
            "12-18 placed/unknown/retry retry-after-commit as_expected",
        ]
    );
    assert_eq!(ways(&walk), ["10-18 retry-same-key in_time"]);
    assert_eq!(walk.ways[0].took.as_deref(), Some("8 s"));
    assert_eq!(walk.ways[0].within.as_deref(), Some("24h"));
    assert_eq!(findings(&walk), [] as [&str; 0]);
    assert_eq!(
        targets(&walk),
        [
            "lost-after-commit conformant",
            "retry-after-commit conformant",
            "retry-same-key conformant",
        ]
    );
    assert_eq!(verdict(&walk), "conformant");
    assert_eq!(
        walk.verdict.reason,
        "3 items of the contract were exercised, each as it says."
    );
    assert_eq!(
        walk.exercises[0].says,
        "clientSend at step 4 in absent/none; its answer lost at step 6; client learns at step \
         10: placed/unknown, as the rule expects."
    );
    assert_eq!(
        walk.ways[0].says,
        "client is out of unknown at step 18, 8 s after step 10, by retry, within 24h."
    );
}

#[test]
fn the_quint_run_that_held_is_inconclusive_where_it_ends_waiting() {
    let held = Given {
        invariant: "one-order-per-key".to_owned(),
        holds: true,
    };
    let walk = quint_held().judged_with(&[held]).unwrap();

    assert_eq!(
        exercises(&walk),
        [
            "2-7 absent/none/lost-answer lost-after-commit as_expected",
            "8-14 placed/unknown/lost-request lost-again as_expected",
        ]
    );
    assert_eq!(ways(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["open_at_end @15", "ends_unknown @20"]);
    assert_eq!(
        walk.findings[0].says,
        "the run ends while client waits on its clientRetry of step 15"
    );
    assert_eq!(
        walk.findings[1].says,
        "the run ends with client in unknown, 13 s after step 7: the deadlines of its ways out \
         are not all certainly past"
    );
    assert_eq!(walk.given.len(), 1);
    assert_eq!(walk.given[0].says, "Holds, as given (#meta.status: ok).");
    assert_eq!(
        targets(&walk),
        [
            "lost-after-commit conformant",
            "lost-again conformant",
            "one-order-per-key conformant",
        ]
    );
    assert_eq!(verdict(&walk), "inconclusive @15");
}

#[test]
fn the_history_whose_answer_is_lost_is_conformant_with_its_times_as_intervals() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .time(997.0, 1003.0)
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT order o1")
        .time(1008.0, 1010.0)
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("", "drop the answer (injected)")
        .time(1013.0, 1016.0)
        .loses("res1");
    run.step("client", "time out")
        .time(5997.0, 6003.0)
        .believes(Believed::Unknown);
    run.step("client", "retry POST /orders")
        .time(6997.0, 7003.0)
        .sends("req2", "api")
        .believes(Believed::Pending);
    run.step("api", "replay the stored answer")
        .time(7004.0, 7008.0)
        .receives("req2")
        .sends("res2", "client");
    run.step("client", "show order o1")
        .time(7009.0, 7015.0)
        .receives("res2")
        .claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        [
            "1-4 absent/none/lost-answer lost-after-commit as_expected",
            "5-7 placed/unknown/retry retry-after-commit as_expected",
        ]
    );
    assert_eq!(ways(&walk), ["4-7 retry-same-key in_time"]);
    assert_eq!(walk.ways[0].took.as_deref(), Some("1006–1018 ms"));
    assert_eq!(verdict(&walk), "conformant");
}

#[test]
fn the_history_whose_retry_is_late_breaks_the_way_out_and_keeps_the_rule() {
    const DAY: f64 = 86_400_000.0;
    let mut run = Run::lost_answer();
    run.time(5100.0, 5100.0);
    run.retry_answered();
    let last = run.at();
    run.seen.steps[last - 2].time = Some((DAY + 1_200_000.0, DAY + 1_200_000.0));
    run.seen.steps[last - 1].time = Some((DAY + 1_200_010.0, DAY + 1_200_010.0));
    run.seen.steps[last].time = Some((DAY + 1_200_020.0, DAY + 1_200_020.0));
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        [
            "1-4 absent/none/lost-answer lost-after-commit as_expected",
            "5-7 placed/unknown/retry retry-after-commit as_expected",
        ]
    );
    assert_eq!(ways(&walk), ["4-7 retry-same-key late @7"]);
    assert_eq!(
        walk.ways[0].says,
        "client is out of unknown at step 7, 1d 19m 55s after step 4, by retry: the way says \
         within 24h."
    );
    assert_eq!(
        targets(&walk),
        [
            "lost-after-commit conformant",
            "retry-after-commit conformant",
            "retry-same-key non_conformant",
        ]
    );
    assert_eq!(verdict(&walk), "non_conformant @7");
}

// The cell a request is.

#[test]
fn a_request_with_no_fault_is_its_own_events_cell() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new as_expected"]
    );
    assert_eq!(verdict(&walk), "conformant");
    assert_eq!(
        walk.verdict.reason,
        "1 item of the contract was exercised, as it says."
    );
}

#[test]
fn a_request_whose_every_message_is_lost_is_the_lost_requests_cell() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("client", "time out").believes(Believed::Unknown);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/lost-request lost-before-commit as_expected"]
    );
    assert_eq!(
        walk.exercises[0].says,
        "POST /orders at step 1 in absent/none; its request lost at step 2; client learns at \
         step 3: absent/unknown, as the rule expects."
    );
}

#[test]
fn a_lost_duplicate_of_an_answer_that_came_is_no_fault() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client")
        .sends("res1b", "client");
    run.step("", "drop").loses("res1b");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-4 absent/none/place place-new as_expected"]
    );
}

#[test]
fn a_fault_a_step_tells_gives_the_cell_its_event() {
    let mut run = Run::start("absent");
    run.seen
        .binding
        .events
        .retain(|(id, _)| id != "lost-request");
    run.seen.binding.events.push((
        "lost-request".to_owned(),
        Telling::Does(vec!["proxy refuses*".to_owned()]),
    ));
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "proxy refuses the connection");
    run.step("client", "time out").believes(Believed::Unknown);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/lost-request lost-before-commit in_flight @3"]
    );
    assert!(
        walk.exercises[0]
            .says
            .contains("; lost-request (proxy refuses the connection) at step 2; "),
        "{}",
        walk.exercises[0].says
    );
}

#[test]
fn a_fault_gives_a_request_its_cell_whatever_its_step_is_called() {
    let mut run = Run::start("absent");
    run.step("client", "send the form")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("client", "time out").believes(Believed::Unknown);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/lost-request lost-before-commit as_expected"]
    );
    assert_eq!(findings(&walk), ["ends_unknown @3"]);
}

// What has no cell.

#[test]
fn a_truth_the_binding_has_no_word_for_is_unmapped() {
    let mut run = Run::start("draft");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["unmapped @1"]);
    assert_eq!(
        walk.findings[0].says,
        "client sends at step 1 (POST /orders), where the truth `draft` of order is no state: \
         the situation is not one of the contract's"
    );
    assert_eq!(verdict(&walk), "inconclusive @1");
}

#[test]
fn the_bindings_words_map_truths_and_beliefs_to_states_and_views() {
    let mut run = Run::start("absent");
    let words = run.seen.binding.viewed.as_mut().unwrap();
    words.state.none = Some("absent".to_owned());
    let state = ("o1 stored".to_owned(), "placed".to_owned());
    words.state.values.extend([state]);
    let view = ("shown".to_owned(), "placed".to_owned());
    words.view.values.extend([view]);
    run.seen.steps[0].truth = None;
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("o1 stored")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("shown");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new as_expected"]
    );
}

#[test]
fn a_send_of_uncertain_order_with_a_change_of_the_truth_has_no_before() {
    let mut run = Run::start("absent");
    run.step("api", "import an order").truth("placed");
    run.step("client", "POST /orders")
        .unordered()
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["unexplained @1", "before_uncertain @2"]);
}

#[test]
fn a_send_the_binding_names_no_event_for_is_unbound() {
    let mut run = Run::start("absent");
    run.step("client", "PUT /orders/o1")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show")
        .receives("res1")
        .believes(Believed::Nothing);
    let walk = run.judged();

    assert_eq!(findings(&walk), ["unbound @1"]);
    assert_eq!(verdict(&walk), "inconclusive @1");
}

#[test]
fn a_send_the_binding_names_two_events_for_is_ambiguous() {
    let mut run = Run::start("absent");
    run.seen.binding.events[1].1 = Telling::Does(vec!["* /orders".to_owned()]);
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show")
        .receives("res1")
        .believes(Believed::Nothing);
    let walk = run.judged();

    assert_eq!(findings(&walk), ["ambiguous @1"]);
}

#[test]
fn a_send_while_a_request_is_open_makes_both_no_cell() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("client", "retry POST /orders")
        .sends("req2", "api");
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["overlap @2", "overlap @1"]);
    assert_eq!(verdict(&walk), "inconclusive @1");
}

#[test]
fn two_faults_on_one_request_are_no_cell() {
    let mut run = Run::start("absent");
    run.seen.binding.events.push((
        "crash".to_owned(),
        Telling::Does(vec!["api crashes".to_owned()]),
    ));
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("", "api crashes");
    run.step("client", "time out").believes(Believed::Unknown);
    let table = table_with(|contract| {
        let events = contract["events"].as_array_mut().unwrap();
        events.push(json!({ "id": "crash", "kind": "fault" }));
    });
    let walk = judge(&table, &run.seen, &[]).unwrap();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["two_faults @4", "ends_unknown @4"]);
    assert_eq!(
        walk.findings[0].says,
        "the request of step 1 (POST /orders) broke twice, by lost-request at step 2 and by \
         crash at step 3: a cell has one event"
    );
}

#[test]
fn a_timeout_with_no_fault_seen_is_no_cell() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "time out").believes(Believed::Unknown);
    run.step("client", "show late")
        .receives("res1")
        .claims("placed");
    let walk = run.judged();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(
        findings(&walk),
        ["timeout_without_fault @3", "unexplained @4"]
    );
    assert_eq!(verdict(&walk), "inconclusive @3");
}

#[test]
fn a_cell_no_rule_decides_is_undecided() {
    let mut run = Run::start("absent");
    run.step("client", "GET /orders?key=k1")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show")
        .receives("res1")
        .believes(Believed::Nothing);
    let walk = run.judged();

    assert_eq!(exercises(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["undecided @3"]);
    assert_eq!(
        walk.findings[0].says,
        "the request of step 1 (GET /orders?key=k1) is absent/none on query, which no rule of \
         the contract decides"
    );
}

#[test]
fn a_change_with_no_request_open_is_unexplained() {
    let mut run = Run::start("absent");
    run.step("api", "import an order").truth("placed");
    run.step("client", "guess").believes(Believed::Pending);
    let walk = run.judged();

    assert_eq!(
        findings(&walk),
        ["unexplained @1", "unexplained @2", "nothing"]
    );
    assert_eq!(
        walk.findings[0].says,
        "the truth of order changes from absent to placed at step 1 (import an order) while \
         client has no request open: the contract explains no such change"
    );
    assert_eq!(
        walk.findings[1].says,
        "what client believes of order changes from nothing to pending at step 2 (guess) while \
         client has no request open: the contract explains no such change"
    );
}

#[test]
fn a_run_in_which_nothing_of_the_contract_happens_is_inconclusive() {
    let mut run = Run::start("absent");
    run.ticks(2);
    let walk = run.judged();

    assert_eq!(findings(&walk), ["nothing"]);
    assert_eq!(targets(&walk), [] as [&str; 0]);
    assert_eq!(verdict(&walk), "inconclusive");
}

#[test]
fn a_request_stays_open_until_the_party_receives_or_its_belief_changes() {
    // The harness wrote no `pending` on the send: the step after it, at
    // which nothing changed for the client, closes nothing.
    let mut run = Run::start("absent");
    run.step("client", "POST /orders").sends("req1", "api");
    run.step("client", "log");
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-4 absent/none/place place-new as_expected"]
    );
    assert_eq!(findings(&walk), [] as [&str; 0]);
}

// Judging an exercise.

#[test]
fn a_request_the_rule_calls_impossible_is_a_breach_as_it_is_taken() {
    let mut run = Run::start("absent");
    run.step("client", "retry POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-1 absent/none/retry retry-needs-a-first impossible @1"]
    );
    assert_eq!(findings(&walk), ["open_at_end @1"]);
    assert_eq!(targets(&walk), ["retry-needs-a-first non_conformant"]);
    assert_eq!(verdict(&walk), "non_conformant @1");
    assert_eq!(
        walk.exercises[0].says,
        "retry POST /orders at step 1 in absent/none, which the rule says cannot happen: A \
         retry resends a request the client already sent."
    );
}

#[test]
fn an_impossible_request_that_is_answered_is_judged_once() {
    let mut run = Run::start("absent");
    run.step("client", "retry POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show")
        .receives("res1")
        .believes(Believed::Nothing);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-1 absent/none/retry retry-needs-a-first impossible @1"]
    );
    assert_eq!(findings(&walk), [] as [&str; 0]);
}

#[test]
fn a_fault_the_rule_calls_impossible_is_a_breach_where_it_happened() {
    let mut run = Run::start("placed");
    run.seen.steps[0].belief = Believed::Claims("placed".to_owned());
    run.step("client", "retry POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("client", "time out").believes(Believed::Unknown);
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 placed/placed/lost-request nothing-in-flight impossible_fault @2"]
    );
    assert_eq!(verdict(&walk), "non_conformant @2");
}

#[test]
fn a_message_still_on_its_way_when_the_party_learns_is_a_doubt() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client")
        .sends("res1b", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new in_flight @3"]
    );
    assert_eq!(targets(&walk), ["place-new inconclusive"]);
    assert_eq!(verdict(&walk), "inconclusive @3");
    assert!(
        walk.exercises[0]
            .says
            .ends_with("; client learns at step 3 while res1b is still on its way: what it does later is no part of the cell."),
        "{}",
        walk.exercises[0].says
    );
}

#[test]
fn a_close_of_uncertain_order_with_a_change_of_the_truth_is_a_doubt() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("client", "time out").believes(Believed::Unknown);
    run.step("api", "import an order")
        .unordered()
        .truth("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/lost-request lost-before-commit close_uncertain @3"]
    );
}

#[test]
fn another_actor_waiting_on_the_fact_is_a_doubt() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client")
        .waiting("worker");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new other_waits @3"]
    );
    assert!(
        walk.exercises[0]
            .says
            .ends_with("; worker waits on order too, at step 2: the outcome may be its doing."),
        "{}",
        walk.exercises[0].says
    );
}

#[test]
fn an_after_the_binding_has_no_word_for_is_inconclusive() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("client", "show")
        .receives("res1")
        .claims("o1 shown");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new after_unmapped @3"]
    );
    assert_eq!(walk.exercises[0].observed, None);
    assert_eq!(walk.exercises[0].expected.as_deref(), Some("placed/placed"));
}

#[test]
fn an_after_that_is_not_where_the_rule_leads_is_a_breach() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "answer without a commit")
        .receives("req1")
        .sends("res1", "client");
    run.step("client", "show").receives("res1").claims("placed");
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new differs @3"]
    );
    assert_eq!(walk.exercises[0].observed.as_deref(), Some("absent/placed"));
    assert_eq!(verdict(&walk), "non_conformant @3");
    assert_eq!(
        walk.exercises[0].says,
        "POST /orders at step 1 in absent/none; client learns at step 3: absent/placed, where \
         the rule expects placed/placed."
    );
}

#[test]
fn the_exercises_of_one_rule_fold_strictly_into_one_target() {
    let mut run = Run::lost_answer();
    for other in [false, true] {
        run.step("client", "retry POST /orders")
            .sends("req2", "api")
            .believes(Believed::Pending);
        run.step("", "drop").loses("req2");
        if other {
            run.waiting("worker");
        }
        run.step("client", "time out").believes(Believed::Unknown);
    }
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        [
            "1-4 absent/none/lost-answer lost-after-commit as_expected",
            "5-7 placed/unknown/lost-request lost-again as_expected",
            "8-10 placed/unknown/lost-request lost-again other_waits @10",
        ]
    );
    assert_eq!(
        targets(&walk),
        ["lost-after-commit conformant", "lost-again inconclusive"]
    );
}

// Judging a way out.

#[test]
fn a_stay_past_every_deadline_breaks_every_way_out() {
    const DAY: f64 = 86_400_000.0;
    let mut run = Run::lost_answer();
    run.step("", "the next day").time(DAY, DAY);
    run.step("", "three days on").time(3.0 * DAY, 3.0 * DAY);
    run.retry_answered();
    let walk = run.judged();

    assert_eq!(
        ways(&walk),
        [
            "4-6 query-status past_every @6",
            "4-6 retry-same-key past_every @6",
            "4-6 hand-to-support past_every @6",
        ]
    );
    assert_eq!(
        walk.ways[0].says,
        "client is still in unknown at step 6, 2d 23h 59m 56s after step 4: past the deadline \
         of every way out, the latest 2d."
    );
    assert_eq!(findings(&walk), [] as [&str; 0]);
    assert_eq!(verdict(&walk), "non_conformant @6");
}

#[test]
fn a_run_that_ends_past_every_deadline_breaks_every_way_out() {
    const DAY: f64 = 86_400_000.0;
    let mut run = Run::lost_answer();
    run.step("", "three days on").time(3.0 * DAY, 3.0 * DAY);
    let walk = run.judged();

    assert_eq!(walk.ways.len(), 3);
    assert_eq!(findings(&walk), [] as [&str; 0]);
    assert_eq!(verdict(&walk), "non_conformant @5");
}

#[test]
fn a_way_out_with_no_deadline_that_led_out_is_conformant() {
    let mut run = Run::lost_answer();
    run.untimed();
    run.retry_answered();
    let table = table_with(|contract| {
        contract["recovery"][1]
            .as_object_mut()
            .unwrap()
            .remove("within");
    });
    let walk = judge(&table, &run.seen, &[]).unwrap();

    assert_eq!(ways(&walk), ["4-7 retry-same-key no_deadline"]);
    assert_eq!(
        walk.ways[0].says,
        "client is out of unknown at step 7, by retry: the way says no deadline."
    );
    assert_eq!(verdict(&walk), "conformant");
}

#[test]
fn a_deadline_between_the_shortest_and_the_longest_the_stay_may_be_is_inconclusive() {
    const DAY: f64 = 86_400_000.0;
    let mut run = Run::lost_answer();
    run.retry_answered();
    let last = run.at();
    run.seen.steps[last].time = Some((DAY - 60_000.0, DAY + 60_000.0));
    let walk = run.judged();

    assert_eq!(ways(&walk), ["4-7 retry-same-key straddles @7"]);
    assert_eq!(targets(&walk)[2], "retry-same-key inconclusive");
    assert_eq!(verdict(&walk), "inconclusive @7");
}

#[test]
fn a_stay_between_steps_with_no_time_is_inconclusive() {
    let mut run = Run::lost_answer();
    run.untimed();
    run.retry_answered();
    let walk = run.judged();

    assert_eq!(ways(&walk), ["4-7 retry-same-key no_time @7"]);
    assert_eq!(walk.ways[0].took, None);
}

#[test]
fn a_trace_that_counts_ticks_measures_no_deadline() {
    let mut run = Run::lost_answer();
    run.retry_answered();
    run.seen.clock = Clock::Ticks;
    for step in &mut run.seen.steps {
        step.time = None;
    }
    let walk = run.judged();

    assert_eq!(ways(&walk), ["4-7 retry-same-key ticks @7"]);
    assert_eq!(
        walk.ways[0].says,
        "client is out of unknown at step 7, by retry: the trace counts ticks, which cannot be \
         measured against 24h."
    );
}

#[test]
fn a_stay_left_by_an_event_that_is_no_way_out_gets_no_record() {
    let mut run = Run::lost_answer();
    run.retry_answered();
    let table = table_with(|contract| {
        contract["recovery"].as_array_mut().unwrap().remove(1);
    });
    let walk = judge(&table, &run.seen, &[]).unwrap();

    assert_eq!(ways(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), [] as [&str; 0]);
    assert_eq!(
        targets(&walk),
        [
            "lost-after-commit conformant",
            "retry-after-commit conformant"
        ]
    );
}

#[test]
fn a_stay_left_by_an_unexplained_change_gets_no_record() {
    let mut run = Run::lost_answer();
    run.step("client", "read the mail").claims("placed");
    let walk = run.judged();

    assert_eq!(ways(&walk), [] as [&str; 0]);
    assert_eq!(findings(&walk), ["unexplained @5"]);
}

#[test]
fn a_retry_that_breaks_again_leaves_the_stay_open_and_its_deadlines_running() {
    let mut run = Run::lost_answer();
    run.step("client", "retry POST /orders")
        .sends("req2", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req2");
    run.step("client", "time out").believes(Believed::Unknown);
    run.retry_answered();
    let walk = run.judged();

    assert_eq!(
        exercises(&walk),
        [
            "1-4 absent/none/lost-answer lost-after-commit as_expected",
            "5-7 placed/unknown/lost-request lost-again as_expected",
            "8-10 placed/unknown/retry retry-after-commit as_expected",
        ]
    );
    assert_eq!(ways(&walk), ["4-10 retry-same-key in_time"]);
}

#[test]
fn a_run_that_ends_in_an_unknown_view_within_its_deadlines_is_inconclusive() {
    let walk = Run::lost_answer().judged();

    assert_eq!(findings(&walk), ["ends_unknown @4"]);
    assert_eq!(targets(&walk), ["lost-after-commit conformant"]);
    assert_eq!(verdict(&walk), "inconclusive @4");
}

// Invariants.

#[test]
fn an_invariant_is_recorded_as_it_is_given() {
    let given = |invariant: &str, holds| Given {
        invariant: invariant.to_owned(),
        holds,
    };
    let walk = Run::start("absent")
        .judged_with(&[
            given("retry-answers-the-first", false),
            given("one-order-per-key", true),
        ])
        .unwrap();

    let said: Vec<String> = walk
        .given
        .iter()
        .map(|given| format!("{} {} {}", given.invariant, word(given.from), given.says))
        .collect();
    assert_eq!(
        said,
        [
            "one-order-per-key holds Holds, as given.",
            "retry-answers-the-first violates Violated, as given.",
        ]
    );
    assert_eq!(
        targets(&walk),
        [
            "one-order-per-key conformant",
            "retry-answers-the-first non_conformant",
        ]
    );
    assert_eq!(findings(&walk), [] as [&str; 0]);
    assert_eq!(verdict(&walk), "non_conformant");
}

#[test]
fn the_traces_own_verdict_is_the_verdict_of_the_invariants_it_is_for() {
    let mut run = Run::start("absent");
    run.seen.binding.verdict_for = vec!["one-order-per-key".to_owned()];
    assert_eq!(targets(&run.judged()), [] as [&str; 0]);

    run.ticks(2);
    run.seen.verdict = Some(Verdict {
        is: Judged::NonConformant,
        reason: "Key k1 holds more than one order.".to_owned(),
        at: Some(2),
        by: None,
    });
    let walk = run.judged();
    assert_eq!(targets(&walk), ["one-order-per-key non_conformant"]);
    assert_eq!(word(walk.given[0].from), "verdict");
    assert_eq!(
        walk.given[0].says,
        "The trace's own verdict: Key k1 holds more than one order."
    );
    assert_eq!(verdict(&walk), "non_conformant @2");
}

#[test]
fn what_is_given_that_does_not_fit_the_contract_is_refused() {
    let given = |invariant: &str, holds| Given {
        invariant: invariant.to_owned(),
        holds,
    };
    let mut run = Run::start("absent");
    run.seen.binding.verdict_for = vec!["retry-answers-the-first".to_owned()];
    let unfit = run
        .judged_with(&[
            given("no-such", true),
            given("one-order-per-key", true),
            given("one-order-per-key", true),
            given("one-order-per-key", false),
            given("retry-answers-the-first", true),
            given("place-new", true),
        ])
        .unwrap_err();

    assert_eq!(unfit.binding, [] as [&str; 0]);
    assert_eq!(
        unfit.asked,
        [
            "`no-such` is no invariant of the contract; it has: one-order-per-key, \
             retry-answers-the-first",
            "`one-order-per-key` is given twice",
            "`one-order-per-key` is given as held and as violated",
            "`retry-answers-the-first` is given, and the trace's own verdict is of it too \
             (`contract.verdict_for`): an invariant has one source in a check",
            "`place-new` is no invariant of the contract; it has: one-order-per-key, \
             retry-answers-the-first",
        ]
    );
}

#[test]
fn a_binding_whose_words_are_not_the_contracts_is_refused_with_where_each_is() {
    let mut run = Run::start("absent");
    let words = run.seen.binding.viewed.as_mut().unwrap();
    words.state.none = Some("gone".to_owned());
    words
        .state
        .values
        .insert("o1".to_owned(), "stored".to_owned());
    words.view.none = Some("blank".to_owned());
    words.view.unknown = Some("placed".to_owned());
    words
        .view
        .values
        .insert("shown".to_owned(), "seen".to_owned());
    run.seen.binding.events = vec![
        ("place".to_owned(), Telling::Loses(Lost::Request)),
        ("ship".to_owned(), Telling::Does(vec!["ship".to_owned()])),
        ("lost-answer".to_owned(), Telling::Loses(Lost::Answer)),
        ("lost-request".to_owned(), Telling::Loses(Lost::Answer)),
    ];
    run.seen.binding.verdict_for = vec!["place-new".to_owned(), "one-order-per-key".to_owned()];
    run.seen
        .binding
        .verdict_for
        .push("one-order-per-key".to_owned());
    let unfit = run.judged_with(&[]).unwrap_err();

    assert_eq!(unfit.asked, [] as [&str; 0]);
    assert_eq!(
        unfit.binding,
        [
            "contract.state.none: `gone` is no state of the contract; it has: absent, placed, \
             cancelled",
            "contract.state.values.o1: `stored` is no state of the contract; it has: absent, \
             placed, cancelled",
            "contract.view.none: `blank` is no view of the contract; it has: none, unknown, \
             placed, cancelled",
            "contract.view.values.shown: `seen` is no view of the contract; it has: none, \
             unknown, placed, cancelled",
            "contract.view.unknown: `placed` is not marked `unknown` in the contract",
            "contract.events.place: `loses` is for an event of kind `fault`; `place` is of kind \
             `operation`: say the step that takes it, with `does`",
            "contract.events.ship: the contract has no event `ship`; it has: place, query, \
             retry, cancel, lost-request, lost-answer",
            "contract.events.lost-request: `lost-answer` loses the answer too: one event for a \
             lost answer",
            "contract.verdict_for[0]: `place-new` is no invariant of the contract; it has: \
             one-order-per-key, retry-answers-the-first",
            "contract.verdict_for[2]: `one-order-per-key` is named twice",
        ]
    );
}

#[test]
fn lengths_of_time_read_as_a_person_writes_them() {
    assert_eq!(span(850.0), "850 ms");
    assert_eq!(span(1006.0), "1006 ms");
    assert_eq!(span(8000.0), "8 s");
    assert_eq!(span(90_000.0), "1m 30s");
    assert_eq!(span(87_294_900.0), "1d 14m 55s");
    assert_eq!(between((1006.0, 1018.0)), "1006–1018 ms");
    assert_eq!(between((8000.0, 9000.0)), "8–9 s");
    assert_eq!(between((59_000.0, 61_000.0)), "59 s to 1m 1s");
}

/// A run with no word in the binding for the loss it shows.
fn binding_without(id: &str) -> Binding {
    let mut binding = binding();
    binding.events.retain(|(event, _)| event != id);
    binding
}

#[test]
fn a_loss_the_binding_shows_no_fault_for_leaves_the_request_inconclusive() {
    // Every message of the request lost, with no `lost-request`.
    let mut run = Run::start("absent");
    run.seen.binding = binding_without("lost-request");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("", "drop").loses("req1");
    run.step("client", "give up").believes(Believed::Nothing);
    let walk = run.judged();
    assert_eq!(
        exercises(&walk),
        ["1-3 absent/none/place place-new lost_unbound @3"]
    );
    assert_eq!(targets(&walk), ["place-new inconclusive"]);
    assert!(
        walk.exercises[0]
            .says
            .ends_with("req1 is lost at step 2, and the binding's `events` show no fault for it: the request is not the cell of its own event."),
        "{}",
        walk.exercises[0].says
    );

    // The answer lost, with no `lost-answer`.
    let mut run = Run::start("absent");
    run.seen.binding = binding_without("lost-answer");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("", "drop").loses("res1");
    run.step("client", "give up").believes(Believed::Nothing);
    let walk = run.judged();
    assert_eq!(
        exercises(&walk),
        ["1-4 absent/none/place place-new lost_unbound @4"]
    );
    assert_eq!(targets(&walk), ["place-new inconclusive"]);

    // Given up on as unknown, it is a finding that names the loss.
    let mut run = Run::lost_answer();
    run.seen.binding = binding_without("lost-answer");
    let walk = run.judged();
    assert_eq!(
        findings(&walk),
        ["timeout_without_fault @4", "ends_unknown @4"]
    );
    assert!(
        walk.findings[0].says.contains("res1 is lost"),
        "{}",
        walk.findings[0].says
    );
    assert_eq!(targets(&walk), Vec::<String>::new());
}

#[test]
fn what_another_actor_sends_in_place_of_a_lost_answer_is_no_answer() {
    // A proxy loses the answer and answers 504 itself.
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending);
    run.step("api", "COMMIT")
        .receives("req1")
        .truth("placed")
        .sends("res1", "client");
    run.step("proxy", "drop the answer, answer 504")
        .loses("res1")
        .sends("gw1", "client");
    run.step("client", "504: cannot tell")
        .receives("gw1")
        .believes(Believed::Unknown);
    let walk = run.judged();
    assert_eq!(
        exercises(&walk),
        ["1-4 absent/none/lost-answer lost-after-commit as_expected"]
    );
    assert_eq!(targets(&walk), ["lost-after-commit conformant"]);
}

#[test]
fn a_change_of_the_truth_of_unknown_order_just_after_the_send_leaves_it_unknown() {
    let mut run = Run::start("absent");
    run.step("client", "POST /orders")
        .sends("req1", "api")
        .believes(Believed::Pending)
        .time(1000.0, 3000.0);
    run.step("admin", "insert the order by hand")
        .truth("placed")
        .time(1500.0, 1600.0)
        .unordered();
    run.step("api", "handle")
        .receives("req1")
        .sends("res1", "client")
        .time(4000.0, 4000.0);
    run.step("client", "show")
        .receives("res1")
        .claims("placed")
        .time(5000.0, 5000.0);
    let walk = run.judged();
    assert_eq!(findings(&walk), ["before_uncertain @1"]);
    assert!(
        walk.findings[0]
            .says
            .starts_with("which of step 1 (POST /orders) and step 2 (insert the order by hand) came first is not known, and step 2 changes"),
        "{}",
        walk.findings[0].says
    );
    assert_eq!(verdict(&walk), "inconclusive @1");
}
