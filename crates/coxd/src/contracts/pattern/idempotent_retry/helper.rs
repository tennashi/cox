//! The test helper of the pattern: a file of TypeScript for the project's
//! own tests, with the runs of a contract written into it. It plays the
//! client and the network against the real server, as the table of
//! scenarios has it ([`super::scenario`]), and writes each run as a
//! history for a check to take in.

use serde_json::{Value, json};

use super::declared::Declared;
use super::scenario::{Meets, Play, Scenario};

const HELPER: &str = include_str!("../helper.ts");
/// The line the contract's runs take the place of, and how that line
/// begins before and after: no file but a helper has the mark in it.
const CONTRACT: &str = "const CONTRACT = /* cox:contract */ null;";
const BEGINS: &str = "const CONTRACT = /* cox:contract */ ";

/// The helper with the runs of `declared`, the contract `contract`.
pub(crate) fn filled(declared: &Declared, contract: &str) -> String {
    let counts: Vec<&str> = (declared.effects().iter())
        .map(|effect| effect.id.as_str())
        .collect();
    let plays = Scenario::of(&declared.world).flat_map(|one| one.plays(&declared.world));
    let runs: Vec<Value> = plays.map(|play| run(&play, declared)).collect();
    let numbers = json!({
        "contract": contract,
        "timeoutMs": declared.world.client.timeout.is.millis,
        "counts": counts,
        "runs": runs,
    });
    HELPER.replacen(CONTRACT, &format!("{BEGINS}{numbers};"), 1)
}

fn run(play: &Play, declared: &Declared) -> Value {
    let sends = play.sends.iter().map(|send| {
        let mut said = json!({
            "intent": send.intent,
            "from": send.from,
            "meets": match send.meets {
                Meets::Fault(fault) => fault.word(),
                Meets::Nothing | Meets::Stop { .. } => "nothing",
            },
        });
        if let Some(at) = send.at {
            said["at"] = json!(at);
        }
        said
    });
    json!({
        "id": play.id(),
        "title": play.title(declared),
        "cause": play.cause(),
        "sends": sends.collect::<Vec<Value>>(),
    })
}

/// Whether `text` is of a helper written before, of whatever contract.
pub(crate) fn is_helper(text: &str) -> bool {
    text.lines().any(|line| line.starts_with(BEGINS))
}
