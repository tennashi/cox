//! How the pattern's sentences say a count, a list and which send it
//! is. The page and the agent are told plain English.

use super::declared::{Declared, Effect};
use crate::contract::{millis, span};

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
        Self {
            client: &world.client.party.name,
            server: &world.server.party.name,
            window: span(millis(world.server.window.is.millis)),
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
fn plural(name: &str) -> String {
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

/// A length of time in milliseconds, as `3 ms`, `10.003 s` or `1m 15s`:
/// what happens within a second of each other stays apart.
pub(super) fn length(millis: f64) -> String {
    if (1000.0..60_000.0).contains(&millis) {
        format!("{} s", millis.round() / 1000.0)
    } else {
        span(millis)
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
            ("注文", "1 注文", "2 注文"),
        ] {
            assert_eq!(format!("1 {}", in_a_sentence(name)), one);
            assert_eq!(format!("2 {}", plural(&in_a_sentence(name))), many);
        }
    }

    #[test]
    fn a_length_of_time_keeps_its_milliseconds_up_to_a_minute() {
        let all = [3.0, 1000.0, 10_003.0, 31_000.0, 75_000.0].map(length);
        assert_eq!(all.join(", "), "3 ms, 1 s, 10.003 s, 31 s, 1m 15s");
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
