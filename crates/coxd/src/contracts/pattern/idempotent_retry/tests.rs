//! What a contract of the pattern has follows from its switches: its
//! scenarios, what is sent in each, and what its own rules come to. The
//! runs of the real Quint are held to the same rules.

use std::fmt::Write as _;

use serde_json::{Value, json};

use super::declared::{Declared, read};
use super::model::{Finds, Itf, searches, together};
use super::run::figure::{Card, Figure, Part, Row};
use super::run::{Cut, How, Is, Run};
use super::scenario::Scenario;
use crate::contracts::trace::Judged;

const PLACE_ORDER: &str = include_str!("../fixtures/place-order.json");

/// The contract with the switches `turned` in its `world`, each by its
/// path, as `/server/same_tx`.
fn with(turned: &[(&str, Value)]) -> Declared {
    let mut said: Value = serde_json::from_str(PLACE_ORDER).unwrap();
    said["grounding"]["real"] = json!([]);
    for (path, value) in turned {
        let (within, key) = path.rsplit_once('/').unwrap();
        let within = said["world"].pointer_mut(within).unwrap();
        within[key] = value.clone();
    }
    read(&said.to_string()).unwrap()
}

/// A run of each way to run each scenario of `contract`, by a server that
/// does what the contract `behaves` says: the name of its trace, and its
/// text.
pub(crate) fn of_code(contract: &str, behaves: &str) -> Vec<(String, String)> {
    let (contract, behaves) = (read(contract).unwrap(), read(behaves).unwrap());
    let plays = Scenario::of(&contract.world).flat_map(|one| one.plays(&contract.world));
    plays
        .map(|play| {
            let run = Run::by_rules(&behaves, &play);
            (play.id(), text_of(&run, &json!({ "source": "test" })))
        })
        .collect()
}

/// A run of each property in each scenario of `contract`, as its model
/// makes it.
pub(crate) fn of_model(contract: &str) -> Vec<(String, String)> {
    let contract = read(contract).unwrap();
    let searches = searches(&contract).into_iter();
    searches
        .map(|search| {
            let target = search.target();
            let (_, scenario) = target.split_once('.').unwrap();
            let scenario = Scenario::named(scenario).unwrap();
            let run = Run::by_rules(&contract, &scenario.plays(&contract.world)[0]);
            let about = json!({ "source": "model_check", "tool": search.tool() });
            (target, text_of(&run, &about))
        })
        .collect()
}

fn text_of(run: &Run<'_>, about: &Value) -> String {
    let ids: Vec<&String> = run.declared.effects().iter().map(|one| &one.id).collect();
    let events = run.events.iter().map(|event| {
        let mut said = json!({ "at": event.millis.unwrap().0, "event": event.is.word() });
        if let Some(n) = event.is.of() {
            said["n"] = json!(n);
        }
        if let Some(counts) = event.is.counts() {
            said["counts"] = ids
                .iter()
                .map(|id| id.as_str())
                .zip(counts.iter().copied())
                .collect();
        }
        match &event.is {
            Is::Sent { intent, from, .. } => {
                said["intent"] = json!(intent);
                said["from"] = json!(from);
            }
            Is::Handled { how: How::Ran, .. } => said["how"] = json!("ran"),
            Is::Handled { how: How::Kept, .. } => said["how"] = json!("kept"),
            Is::AnswerLost {
                how: Cut::Closed, ..
            } => said["how"] = json!("closed"),
            Is::AnswerLost {
                how: Cut::Silent, ..
            } => said["how"] = json!("silent"),
            _ => {}
        }
        said
    });
    json!({
        "title": run.title, "run_of": "place-order", "about": about,
        "events": events.collect::<Vec<_>>(),
    })
    .to_string()
}

/// Each property, and the ways it is to be run.
fn table(declared: &Declared) -> Vec<(String, Vec<String>)> {
    let properties = declared.properties.iter();
    properties
        .map(|property| {
            let scenarios = declared.scenarios(property).into_iter();
            let plays = scenarios.flat_map(|scenario| scenario.plays(&declared.world));
            (property.id.clone(), plays.map(|play| play.id()).collect())
        })
        .collect()
}

fn rows(told: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    let row = |(id, plays): &(&str, &[&str])| {
        let plays = plays.iter().map(|play| (*play).to_owned()).collect();
        ((*id).to_owned(), plays)
    };
    told.iter().map(row).collect()
}

const EVERY_FAULT: [&str; 5] = [
    "request_lost",
    "answer_lost_closed",
    "answer_lost_silent",
    "request_late",
    "request_twice",
];

#[test]
fn a_contract_with_every_switch_has_every_scenario() {
    let declared = with(&[("/network/faults", json!(EVERY_FAULT))]);
    assert_eq!(
        table(&declared),
        rows(&[
            (
                "no-duplicate-order",
                &[
                    "normal",
                    "request-lost",
                    "request-lost-twice",
                    "answer-lost-closed",
                    "answer-lost-closed-twice",
                    "answer-lost-silent",
                    "request-late",
                    "request-twice",
                    "resend-late",
                ]
            ),
            (
                "no-dropped-order",
                &["normal", "same-again", "other-terminal"]
            ),
            ("order-and-receipt-match", &["normal"]),
        ])
    );
}

#[test]
fn a_contract_whose_client_never_sends_again_has_few_scenarios() {
    let declared = with(&[
        ("/network/faults", json!(EVERY_FAULT)),
        ("/person/retry_on_error", json!("never")),
        ("/person/new_intent_same_body", json!(false)),
        ("/person/same_body_elsewhere", json!(false)),
    ]);
    // Nothing that is lost or late matters with nothing sent again.
    assert_eq!(
        table(&declared),
        rows(&[
            ("no-duplicate-order", &["normal", "request-twice"]),
            ("no-dropped-order", &["normal"]),
            ("order-and-receipt-match", &["normal"]),
        ])
    );
}

#[test]
fn a_scenario_is_there_only_while_what_it_needs_is() {
    let has = |turned: &[(&str, Value)], id: &str| {
        let declared = with(turned);
        let scenarios: Vec<Scenario> = Scenario::of(&declared.world).collect();
        let ways = scenarios.iter().find(|scenario| scenario.id() == id);
        ways.map(|scenario| scenario.plays(&declared.world).len())
    };
    let never = || ("/person/retry_on_error", json!("never"));
    // A client that sends again by itself makes a loss matter too, once
    // for each time it does, and no person sends late.
    let once = [never(), ("/client/auto_retry", json!(1))];
    assert_eq!(has(&once, "request-lost"), Some(1));
    assert_eq!(has(&once, "resend-late"), None);
    let twice = [never(), ("/client/auto_retry", json!(2))];
    assert_eq!(has(&twice, "request-lost"), Some(2));
    // With no guard against a second tap, two of a request come with no
    // fault of the network.
    assert_eq!(has(&[], "request-twice"), None);
    let unguarded = [("/client/double_tap_guard", json!(false))];
    assert_eq!(has(&unguarded, "request-twice"), Some(1));
    // A third send past the window is the late one.
    let short = [("/server/dedup/window", json!("15s"))];
    assert_eq!(has(&short, "answer-lost-closed"), Some(1));
    assert_eq!(has(&[], "answer-lost-closed"), Some(2));
    // A person who stops trying before the second give-up sends no third.
    let soon = [(
        "/person/retry_on_error",
        json!({ "is": "manual", "within": "12s" }),
    )];
    assert_eq!(has(&soon, "request-lost"), Some(1));
    assert_eq!(
        has(
            &[("/network/faults", json!(["request_lost"]))],
            "resend-late"
        ),
        None
    );
}

/// What each property comes to by the contract's own rules, in each way
/// to run each of its scenarios: what breaks, with what it made.
fn breaks(declared: &Declared) -> Vec<String> {
    let mut broken = Vec::new();
    for (place, property) in declared.properties.iter().enumerate() {
        for scenario in declared.scenarios(property) {
            for play in scenario.plays(&declared.world) {
                let run = Run::by_rules(declared, &play);
                assert_eq!(
                    run.scenario_for(property.keeps),
                    Some(scenario),
                    "a run is of the scenario it is played for"
                );
                assert_eq!(run.twice(), play.twice, "{}", play.id());
                let verdict = run.verdicts().swap_remove(place);
                match verdict.is {
                    Judged::Conformant => {}
                    Judged::NonConformant => {
                        broken.push(format!(
                            "{} {}: {}",
                            property.id,
                            play.id(),
                            verdict.reason.en
                        ));
                    }
                    Judged::Inconclusive => panic!("{}: {}", play.id(), verdict.reason.en),
                }
            }
        }
    }
    broken
}

#[test]
fn a_server_that_goes_by_the_body_and_the_closed_connection_breaks_three_ways() {
    assert_eq!(
        breaks(&with(&[])),
        [
            "no-duplicate-order answer-lost-silent: 2 orders for one intent.",
            "no-duplicate-order resend-late: 2 orders for one intent.",
            "no-dropped-order other-terminal: Intent 2 has an answer, and nothing was made for \
             it: 0 orders.",
        ]
    );
}

#[test]
fn a_server_that_gives_any_answer_again_takes_a_new_wish_for_a_resend() {
    let any = [("/server/dedup/when", json!("any"))];
    assert_eq!(
        breaks(&with(&any)),
        [
            "no-duplicate-order resend-late: 2 orders for one intent.",
            "no-dropped-order same-again: Intent 2 has an answer, and nothing was made for it: 0 orders.",
            "no-dropped-order other-terminal: Intent 2 has an answer, and nothing was made for \
             it: 0 orders.",
        ]
    );
}

/// The contract with a key for each intent, whose answers are kept for
/// longer than the person tries.
fn keyed() -> Declared {
    with(&[
        ("/client/identifies_intent", json!("key_per_intent")),
        (
            "/person/retry_on_error",
            json!({ "is": "manual", "within": "1d" }),
        ),
        (
            "/server/dedup",
            json!({ "match_by": "key", "window": "2d", "when": "any" }),
        ),
        ("/network/faults", json!(EVERY_FAULT)),
    ])
}

#[test]
fn a_key_for_each_intent_and_a_window_past_the_last_resend_break_nothing() {
    assert_eq!(breaks(&keyed()), Vec::<String>::new());
    // The late resend is sent as late as the person still sends again.
    let declared = keyed();
    let [late] = &Scenario::ResendLate.plays(&declared.world)[..] else {
        panic!("one way to send late");
    };
    assert_eq!(late.sends[1].at, Some(24 * 60 * 60 * 1000));
}

#[test]
fn a_server_that_gives_nothing_again_does_every_resend() {
    let never = [("/server/dedup/when", json!("never"))];
    let broken = breaks(&with(&never));
    assert!(
        broken.contains(&"no-duplicate-order answer-lost-closed: 2 orders for one intent.".into()),
        "{broken:?}"
    );
    assert!(broken.iter().all(|one| !one.starts_with("no-dropped")));
}

const SILENT: &str = include_str!("../fixtures/silent.itf.json");
const OTHER: &str = include_str!("../fixtures/elsewhere.itf.json");
const CLOSED: &str = include_str!("../fixtures/closed.itf.json");

fn read_back(declared: &Declared, target: &str, finds: Finds, itf: &str) -> Result<String, String> {
    let searches = searches(declared);
    let search = searches.iter().find(|search| search.target() == target);
    search
        .unwrap()
        .run("place-order", finds, &Itf::read(itf).unwrap())
}

#[test]
fn a_run_quint_wrote_is_read_back_as_a_run_of_the_scenario_it_was_looked_for_in() {
    let declared = with(&[]);
    for (target, finds, itf, broken) in [
        (
            "no-duplicate-order.answer-lost-silent",
            Finds::Break,
            SILENT,
            true,
        ),
        ("no-dropped-order.other-terminal", Finds::Break, OTHER, true),
        (
            "no-duplicate-order.answer-lost-closed",
            Finds::Witness,
            CLOSED,
            false,
        ),
    ] {
        let text = read_back(&declared, target, finds, itf).unwrap();
        let run = Run::read(&declared, &text).unwrap();
        let of = run.judged().into_iter().find(|(id, _)| id == target);
        let is = of.map(|(_, verdict)| verdict.is);
        let expected = if broken {
            Judged::NonConformant
        } else {
            Judged::Conformant
        };
        assert_eq!(is, Some(expected), "{target}");
        assert!(run.ruled.iter().all(|ruled| !ruled.parts()), "{target}");
    }
}

/// With `--mbt`, Quint writes what it did among the variables of each
/// state: a run is read by the specification's own.
#[test]
fn what_quint_did_in_each_step_changes_nothing_of_the_run_read_back() {
    let declared = with(&[]);
    let target = "no-duplicate-order.answer-lost-silent";
    let mut with_actions: Value = serde_json::from_str(SILENT).unwrap();
    let picks = json!({ "n": { "tag": "Some", "value": { "#bigint": "1" } } });
    for state in with_actions["states"].as_array_mut().unwrap() {
        state["mbt::actionTaken"] = json!("send");
        state["mbt::nondetPicks"] = picks.clone();
    }
    let read = |itf: &str| read_back(&declared, target, Finds::Break, itf).unwrap();
    assert_eq!(read(&with_actions.to_string()), read(SILENT));
    let asked = super::model::asks(
        super::model::Runs::INSTANCE,
        &["atMostOnce"],
        20,
        "out.itf.json",
    );
    assert!(asked.contains(&"--mbt".to_owned()), "{asked:?}");
}

#[test]
fn a_run_the_contracts_rules_do_not_make_is_refused() {
    let target = "no-duplicate-order.answer-lost-silent";
    // The specification was asked of a server that gives again what it
    // saw was not delivered; this one gives any.
    let any = with(&[("/server/dedup/when", json!("any"))]);
    let refused = read_back(&any, target, Finds::Break, SILENT).unwrap_err();
    assert!(
        refused.contains("one does the work, and the other gives the kept answer")
            && refused.contains(target)
            && refused.contains("This is a fault of Cox"),
        "{refused}"
    );
    // And a run that breaks nothing is no break.
    let target = "no-duplicate-order.answer-lost-closed";
    let refused = read_back(&with(&[]), target, Finds::Break, CLOSED).unwrap_err();
    assert!(
        refused.contains("they do not judge the property alike"),
        "{refused}"
    );
}

#[test]
fn a_property_that_broke_in_no_scenario_is_asked_about_with_everything_at_once() {
    let declared = with(&[]);
    let asked = |broke: &[&str]| -> Vec<String> {
        let searches = together(&declared, |property| broke.contains(&property));
        searches.iter().map(super::model::Search::target).collect()
    };
    assert_eq!(asked(&[]), ["no-duplicate-order", "no-dropped-order"]);
    assert_eq!(asked(&["no-duplicate-order"]), ["no-dropped-order"]);
}

/// Every answer of a search is of the contract as it was when it was
/// asked: the tool of its run tells.
#[test]
fn a_run_of_the_model_is_of_the_switches_it_was_made_by() {
    let tools = |declared: &Declared| -> Vec<String> {
        searches(declared)
            .iter()
            .map(super::model::Search::tool)
            .collect()
    };
    let before = tools(&with(&[]));
    let mut distinct = before.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), before.len());
    assert_eq!(tools(&with(&[])), before);
    let turned = tools(&with(&[("/server/dedup/window", json!("40s"))]));
    assert!(turned.iter().all(|tool| !before.contains(tool)));
}

/// `figure` as its page writes it, a line for each row: the step, the
/// time and what happened, with the switches told after it, why, and the
/// counts, of which `!` says what is wrong.
pub(crate) fn lines(figure: &Figure) -> Vec<String> {
    fn parts(all: &[Part]) -> String {
        let part = |part: &Part| match part.vars.as_slice() {
            [] => part.text.clone(),
            vars => format!("{} [{}]", part.text, vars.join(", ")),
        };
        all.iter().map(part).collect()
    }
    fn card(card: &Card) -> String {
        let wrong = |over: bool| if over { "!" } else { "" };
        let counts = card.counts.iter();
        let counts = counts.map(|count| format!("{}{}", wrong(count.over), count.text));
        let mut says = format!("{}{}", wrong(card.over), parts(&card.says));
        if !card.why.is_empty() {
            let label = card.label.as_deref().unwrap_or("why");
            let _ = write!(says, " ({label}: {})", parts(&card.why));
        }
        if !card.counts.is_empty() {
            let _ = write!(says, " = {}", counts.collect::<Vec<_>>().join(", "));
        }
        says
    }
    let rows = figure.rows.iter().map(|row| match row {
        Row::Intent { n, says } => format!("intent {n}: {}", parts(says)),
        Row::Gap { says } => format!("... {says}"),
        Row::Event(event) => {
            let since = event.since.map(|since| format!("{since}-"));
            let expected = event.expected.as_ref();
            let expected = expected.map(|one| format!("; by the contract: {}", card(one)));
            format!(
                "{}{} {}: {}{}",
                since.unwrap_or_default(),
                event.step,
                event.at,
                card(&event.card),
                expected.unwrap_or_default()
            )
        }
    });
    let ended = figure.ended.iter().map(|ended| {
        let wrong = if ended.over { "!" } else { "" };
        let note = ended.note.iter().map(|note| format!(" {note}"));
        format!(
            "{}: {wrong}{}{}",
            ended.who,
            ended.says,
            note.collect::<String>()
        )
    });
    rows.chain(ended).collect()
}
