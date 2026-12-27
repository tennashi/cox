//! How the page of a contract of a pattern says what Cox says of it: in
//! Japanese, whatever language the contract itself is written in. What an
//! agent is told, and what Cox writes to a file, is English: where both
//! are told the same, it is a [`Phrase`].

use serde::{Serialize, Serializer};

/// What is told to an agent and on the page of a contract of a pattern,
/// each in its own language.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Phrase {
    /// For an agent, and for what Cox writes.
    pub en: String,
    /// For the page.
    pub ja: String,
}

impl Phrase {
    pub(crate) fn new(en: impl Into<String>, ja: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            ja: ja.into(),
        }
    }

    /// What Cox did not word, as what Git answers.
    pub(crate) fn as_said(text: impl Into<String>) -> Self {
        let text = text.into();
        Self::new(text.clone(), text)
    }

    /// Writes it as an agent is told it, where it is a part of some JSON.
    pub(crate) fn for_agents<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.en)
    }

    /// Writes it as the page is told it.
    pub(crate) fn for_the_page<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.ja)
    }

    /// The same of one that may not be there.
    #[expect(clippy::ref_option, reason = "serde gives the field as it is")]
    pub(crate) fn any_for_the_page<S: Serializer>(
        phrase: &Option<Self>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        phrase.as_ref().map(|phrase| &phrase.ja).serialize(to)
    }

    /// The same of several.
    pub(crate) fn all_for_the_page<S: Serializer>(all: &[Self], to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(all.iter().map(|phrase| &phrase.ja))
    }
}

/// `text` as a sentence of its own, in whatever language it is written.
pub(crate) fn sentence(text: &str) -> String {
    let text = text.trim();
    let end = if text.ends_with(['.', '!', '?', '。', '！', '？', '”', '"']) {
        ""
    } else if text.is_ascii() {
        "."
    } else {
        "。"
    };
    format!("{text}{end}")
}

/// `all`, each a sentence, one after the other: only those in Japanese
/// need no space after them.
pub(crate) fn sentences(all: impl IntoIterator<Item = String>) -> String {
    let mut told = String::new();
    for one in all {
        if told.ends_with(|last: char| last.is_ascii()) {
            told.push(' ');
        }
        told.push_str(&one);
    }
    told
}

/// `name` before a word in Japanese, which a name in Latin letters stands
/// apart from: `店員` and `orders-api `.
pub(crate) fn named(name: &str) -> String {
    let apart = if name.ends_with(|last: char| last.is_ascii()) {
        " "
    } else {
        ""
    };
    format!("{name}{apart}")
}

/// `name` between two words in Japanese.
pub(crate) fn amid(name: &str) -> String {
    let apart = if name.starts_with(|first: char| first.is_ascii()) {
        " "
    } else {
        ""
    };
    format!("{apart}{}", named(name))
}

/// `count` of `name`, as `注文 2 件`.
pub(crate) fn counted(name: &str, count: impl std::fmt::Display) -> String {
    format!("{name} {count} 件")
}

/// A length of time in milliseconds, as `3 ms`, `10.003 秒` or
/// `1 分 15 秒`.
pub(crate) fn length(millis: f64) -> String {
    let millis = millis.max(0.0);
    if millis < 1000.0 {
        return format!("{} ms", (millis * 1000.0).round() / 1000.0);
    }
    if millis < 60_000.0 {
        return format!("{} 秒", millis.round() / 1000.0);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "not negative, and whole seconds of a run fit"
    )]
    let seconds = (millis / 1000.0).round() as u64;
    let parts = [
        (seconds / 86_400, "日"),
        (seconds / 3600 % 24, "時間"),
        (seconds / 60 % 60, "分"),
        (seconds % 60, "秒"),
    ];
    let parts = parts.into_iter().filter(|(count, _)| *count > 0);
    let parts: Vec<String> = parts
        .map(|(count, unit)| format!("{count} {unit}"))
        .collect();
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_latin_letters_stands_apart_from_the_words_around_it() {
        for (name, before, between) in [
            ("店員", "店員", "店員"),
            ("Handy アプリ", "Handy アプリ", " Handy アプリ"),
            ("orders-api", "orders-api ", " orders-api "),
            ("`POST /orders`", "`POST /orders` ", " `POST /orders` "),
        ] {
            assert_eq!([named(name), amid(name)], [before, between]);
        }
    }

    #[test]
    fn sentences_of_two_languages_stand_apart() {
        let all = ["記録がない", "no such file", "確認が必要。"].map(sentence);
        assert_eq!(sentences(all), "記録がない。no such file. 確認が必要。");
        assert_eq!(sentences([]), "");
    }

    #[test]
    fn a_length_of_time_is_told_to_the_millisecond_up_to_a_minute() {
        let all = [3.0, 1000.0, 10_003.0, 75_000.0, 86_400_000.0, 90_061_000.0].map(length);
        assert_eq!(
            all.join(", "),
            "3 ms, 1 秒, 10.003 秒, 1 分 15 秒, 1 日, 1 日 1 時間 1 分 1 秒"
        );
    }
}
