//! The test helper of the pattern: a file of TypeScript for the project's
//! own tests, with the numbers of a contract written into it. It plays
//! the client and the network against the real server, one fault at a
//! time, and writes each run as a history for a check to take in.

use serde_json::json;

use super::declared::Declared;

const HELPER: &str = include_str!("../helper.ts");
/// The line the contract's numbers take the place of, and how that line
/// begins before and after: no file but a helper has the mark in it.
const CONTRACT: &str = "const CONTRACT = /* cox:contract */ null;";
const BEGINS: &str = "const CONTRACT = /* cox:contract */ ";

/// The helper with the numbers of `declared`, the contract `contract`.
pub(crate) fn filled(declared: &Declared, contract: &str) -> String {
    let effects = declared.effects.all();
    let effects: Vec<_> = effects
        .map(|effect| json!({ "id": effect.id, "times": effect.times }))
        .collect();
    let faults: Vec<_> = declared.faults.iter().map(|fault| fault.word()).collect();
    let numbers = json!({
        "contract": contract,
        "givesUpMs": declared.client.gives_up.millis,
        "keepsMs": declared.server.keeps.millis,
        "effects": effects,
        "faults": faults,
    });
    HELPER.replacen(CONTRACT, &format!("{BEGINS}{numbers};"), 1)
}

/// Whether `text` is of a helper written before, of whatever contract.
pub(crate) fn is_helper(text: &str) -> bool {
    text.lines().any(|line| line.starts_with(BEGINS))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::pattern::idempotent_retry::read;

    #[test]
    fn fills_the_numbers_of_the_contract_in() {
        assert_eq!(HELPER.matches(CONTRACT).count(), 1);
        let declared = read(include_str!("../fixtures/place-order.json")).unwrap();
        let text = filled(&declared, "place-order");
        let line = text.lines().find(|line| line.starts_with(BEGINS)).unwrap();
        let numbers = line
            .strip_prefix(BEGINS)
            .unwrap()
            .strip_suffix(';')
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(numbers).unwrap(),
            json!({
                "contract": "place-order",
                "givesUpMs": 10_000,
                "keepsMs": 30_000,
                "effects": [{ "id": "order", "times": 1 }, { "id": "receipt", "times": 1 }],
                "faults": ["request_lost", "answer_lost_closed", "answer_lost_silent"],
            })
        );
        assert_eq!(text.replace(line, CONTRACT), HELPER);
        assert!(is_helper(&text) && is_helper(HELPER));
        assert!(!is_helper("const CONTRACT = \"place-order\";\n"));
    }
}
