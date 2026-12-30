//! How the pattern's sentences say a count, a list and which send it
//! is, and how good what they say is.

use serde::Serialize;

use super::declared::{Declared, Effect};
use crate::contracts::contract::{millis, span};

/// How good what is said is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Ok,
    Bad,
    Look,
    Stale,
    /// The code does something else than the contract says.
    Parts,
    None,
}

/// What the pattern's sentences say of one contract.
pub(super) struct Words<'d> {
    pub client: &'d str,
    pub server: &'d str,
    /// How long the server looks back, as `30 s`.
    pub window: String,
}

impl<'d> Words<'d> {
    pub fn of(declared: &'d Declared) -> Self {
        let world = &declared.world;
        let window = millis(world.server.window.is.millis);
        Self {
            client: &world.client.party.name,
            server: &world.server.party.name,
            window: span(window),
        }
    }
}

impl Effect {
    /// `count` of it, as `1 order` or `2 kitchen slips`.
    pub fn counted(&self, count: u32) -> String {
        let name = self.named();
        if count == 1 {
            format!("1 {name}")
        } else {
            format!("{count} {}", plural(&name))
        }
    }

    /// Its name within a sentence, as `order`.
    pub fn named(&self) -> String {
        in_a_sentence(&self.name)
    }
}

/// `name` as it is written within a sentence: `Order` is `order`, and
/// `SMS` stays.
fn in_a_sentence(name: &str) -> String {
    let mut letters = name.chars();
    match (letters.next(), letters.next()) {
        (Some(first), Some(second)) if second.is_uppercase() => {
            [first, second].into_iter().chain(letters).collect()
        }
        (Some(first), second) => first.to_lowercase().chain(second).chain(letters).collect(),
        (None, _) => String::new(),
    }
}

/// More than one of `name`, if it ends as an English word does, else
/// `name`.
pub(super) fn plural(name: &str) -> String {
    let ends = |with: &[&str]| with.iter().any(|end| name.ends_with(end));
    if !name.ends_with(|last: char| last.is_ascii_lowercase()) {
        name.to_owned()
    } else if ends(&["s", "x", "z", "ch", "sh"]) {
        format!("{name}es")
    } else if ends(&["y"]) && !ends(&["ay", "ey", "oy", "uy"]) {
        format!("{}ies", &name[..name.len() - 1])
    } else {
        format!("{name}s")
    }
}

/// `items` as `a`, `a and b` or `a, b and c`.
pub(crate) fn listed(items: impl IntoIterator<Item = String>) -> String {
    let mut items: Vec<String> = items.into_iter().collect();
    let last = items.pop().unwrap_or_default();
    if items.is_empty() {
        last
    } else {
        format!("{} and {last}", items.join(", "))
    }
}

/// `nth` as `1st`, `2nd`, `3rd`, `4th`, …
pub(super) fn ordinal(nth: u32) -> String {
    let ends = match (nth % 10, nth % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{nth}{ends}")
}

/// `text` as a sentence begins.
pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_reads_as_english() {
        for (name, one, many) in [
            ("Order", "1 order", "2 orders"),
            ("Kitchen slip", "1 kitchen slip", "2 kitchen slips"),
            ("Entry", "1 entry", "2 entries"),
            ("Key", "1 key", "2 keys"),
            ("Push", "1 push", "2 pushes"),
            ("SMS", "1 SMS", "2 SMS"),
            (
                "\u{6ce8}\u{6587}",
                "1 \u{6ce8}\u{6587}",
                "2 \u{6ce8}\u{6587}",
            ),
        ] {
            assert_eq!(format!("1 {}", in_a_sentence(name)), one);
            assert_eq!(format!("2 {}", plural(&in_a_sentence(name))), many);
        }
    }

    #[test]
    fn a_list_and_an_ordinal_read_as_english() {
        let list = |items: &[&str]| listed(items.iter().map(|&item| item.to_owned()));
        assert_eq!(list(&["a"]), "a");
        assert_eq!(list(&["a", "b"]), "a and b");
        assert_eq!(list(&["a", "b", "c"]), "a, b and c");
        let all: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22].map(ordinal).into();
        assert_eq!(all.join(" "), "1st 2nd 3rd 4th 11th 12th 13th 21st 22nd");
    }
}
