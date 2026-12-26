//! How a model is asked to translate: what Cox knows of the models
//! themselves, which no setting has to say.
//!
//! Most models chat, and are told what to do in words. A `PLaMo`
//! Translate model translates whatever it is given, so it is given the
//! text alone, and the language it goes into by its code, as its template
//! takes them. Which of the two a model is, its name tells
//! ([`Dialect::told_by`]), unless the settings say, as `"dialect":
//! "chat"`.

use serde_json::{Value, json};

use super::engines::Kind;
use super::{Way, instructions, unfenced};

/// What ends a translation of a `PLaMo` Translate model, should the model
/// go on past it.
const PLAMO_STOPS: [&str; 2] = ["<|plamo:tag|>", "<|plamo:bos|>"];

/// The languages by the codes a `PLaMo` Translate model's template takes
/// them by.
const CODES: &[(&str, &str)] = &[
    ("english", "en"),
    ("japanese", "ja"),
    ("chinese", "zh"),
    ("korean", "ko"),
    ("french", "fr"),
    ("german", "de"),
    ("spanish", "es"),
    ("italian", "it"),
    ("portuguese", "pt"),
    ("russian", "ru"),
    ("arabic", "ar"),
    ("dutch", "nl"),
    ("indonesian", "id"),
    ("thai", "th"),
    ("vietnamese", "vi"),
    ("turkish", "tr"),
    ("polish", "pl"),
    ("hindi", "hi"),
];

/// How a model is asked to translate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialect {
    /// Told what to do in words, as any model that chats is.
    Chat,
    /// Given the text alone, and the language it goes into by its code,
    /// as the template of a `PLaMo` Translate model takes them.
    Plamo,
}

impl Dialect {
    /// Every dialect, in the order the settings screen offers them.
    pub const ALL: [Self; 2] = [Self::Chat, Self::Plamo];

    /// The dialect of the model called `model`, by its id or its file: a
    /// `PLaMo` Translate model says both words in its name, in letters of
    /// either case, and any other chats.
    #[must_use]
    pub fn told_by(model: &str) -> Self {
        let name = model.to_lowercase();
        if name.contains("plamo") && name.contains("translate") {
            Self::Plamo
        } else {
            Self::Chat
        }
    }

    /// What `settings.json` says it as.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Plamo => "plamo",
        }
    }

    /// The dialect `settings.json` says as `key`.
    #[must_use]
    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|dialect| dialect.key() == key)
    }

    /// What the settings screen calls it.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Plamo => "PLaMo",
        }
    }

    /// What an engine of `kind` is started with for a model of this
    /// dialect, beside what starts it for any.
    #[must_use]
    pub const fn starts(self, kind: Kind) -> &'static [&'static str] {
        match (self, kind) {
            // The model's template ends in the assistant's turn, which
            // llama-server would otherwise go on from as if it were text.
            (Self::Plamo, Kind::LlamaCpp) => &["--no-prefill-assistant"],
            _ => &[],
        }
    }

    /// What a server is sent to translate `text` the way `way` says,
    /// before the model it is asked for.
    pub(super) fn request(self, way: &Way, text: &str) -> Value {
        match self {
            Self::Chat => json!({
                "messages": [
                    {"role": "system", "content": instructions(way)},
                    {"role": "user", "content": text},
                ],
            }),
            // The model's template makes the prompt, from the text alone
            // and the language it goes into.
            Self::Plamo => json!({
                "messages": [{"role": "user", "content": text}],
                "chat_template_kwargs": {"target_lang": code(&way.to)},
                "temperature": 0,
                "stop": PLAMO_STOPS,
            }),
        }
    }

    /// `written`, what a model wrote as the translation of `text`, as the
    /// translation it is.
    pub(super) fn cleaned(self, written: &str, text: &str) -> String {
        match self {
            Self::Chat => unfenced(written, text),
            Self::Plamo => written.trim().to_owned(),
        }
    }
}

/// The code of `language`, as the human names it, or the name itself, in
/// small letters, when Cox knows no code for it.
fn code(language: &str) -> String {
    let name = language.trim().to_lowercase();
    let code = CODES.iter().find(|(known, _)| *known == name);
    code.map_or(name, |(_, code)| (*code).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plamo_translate_model_is_told_by_its_name() {
        for plamo in [
            "plamo-3-translate-8b-Q4_K_M.gguf",
            "/Users/me/models/PLaMo-3-Translate-8b.gguf",
            "mmnga/plamo-2-translate-gguf:Q4_K_M",
            "pfnet/plamo-3-translate-8b",
        ] {
            assert_eq!(Dialect::told_by(plamo), Dialect::Plamo, "{plamo}");
        }
        for chats in ["qwen3:8b", "plamo-100b", "translategemma:4b", ""] {
            assert_eq!(Dialect::told_by(chats), Dialect::Chat, "{chats}");
        }
    }

    #[test]
    fn a_dialect_is_said_in_the_settings_by_its_key() {
        for dialect in Dialect::ALL {
            assert_eq!(Dialect::named(dialect.key()), Some(dialect));
        }
        assert_eq!(Dialect::named("gemma"), None);
        assert_eq!(Dialect::named("Plamo"), None);
    }

    #[test]
    fn only_llama_cpp_is_started_another_way_for_a_plamo_model() {
        assert_eq!(
            Dialect::Plamo.starts(Kind::LlamaCpp),
            ["--no-prefill-assistant"]
        );
        assert_eq!(Dialect::Chat.starts(Kind::LlamaCpp), [] as [&str; 0]);
        assert_eq!(Dialect::Plamo.starts(Kind::Mlx), [] as [&str; 0]);
    }

    #[test]
    fn a_language_goes_by_its_code_or_else_its_name() {
        assert_eq!(code("Japanese"), "ja");
        assert_eq!(code(" english "), "en");
        assert_eq!(code("Klingon"), "klingon");
    }
}
