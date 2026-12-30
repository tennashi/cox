//! How the human reads the wiki, and what they select, in a language of
//! their own (see [`Translation`]).

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::reading::translate::dialect::Dialect;
use crate::reading::translate::engines::Engine;

/// How the human reads the wiki, which the agents write in English, and
/// what they select, in a language of their own, as `settings.json` says
/// it: `{"language": "Japanese", "agent": "Codex"}`, or `{"language":
/// "Japanese", "engine": "llama.cpp"}` (see [`crate::reading::translate`]).
/// `"off": true` turns translating off, and keeps the rest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Translation {
    /// The language, as the human names it, which English goes into, and
    /// the rest into English, as what translates is told it.
    pub language: String,
    /// What translates.
    pub by: By,
}

/// What translates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum By {
    /// An agent, by the name the human knows it by among the agents Cox
    /// knows; or `None` for the one a new chat talks to.
    Agent(Option<String>),
    /// A server that speaks `OpenAI`'s chat completions API, as the
    /// settings named one before they named engines.
    Server(Server),
    /// An inference engine, of which the translator finds what
    /// translates as it takes a text (see
    /// [`crate::reading::translate::engines::resolve`]).
    Engine(Engine),
}

/// A server that translates, as `settings.json` says it under
/// `translation`: one that runs already, as `{"url":
/// "http://127.0.0.1:1234", "model": "plamo-3-translate"}`, or one Cox
/// starts when there is something to translate, as `{"start":
/// ["llama-server", "-m", "~/models/x.gguf", "--port", "{port}"]}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Server {
    /// Its address, with or without the `/v1` its API is under, as the
    /// human wrote it: [`PORT`] in it stands for the port Cox finds for
    /// the server it starts.
    pub url: String,
    /// How Cox starts it; or `None` for a server someone else runs.
    pub start: Option<Start>,
    /// The model it is asked for, if the human names one.
    pub model: Option<String>,
    /// How its model is asked.
    pub dialect: Dialect,
}

/// How Cox starts a server that translates, and how long it keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Start {
    /// The program and its arguments, [`PORT`] in them standing for the
    /// port Cox finds, and a leading `~/` already the home directory.
    pub command: Vec<String>,
    /// How long the server stays with nothing to translate before Cox
    /// stops it.
    pub idle: Duration,
}

/// What stands for the port Cox finds for a server it starts, in the
/// server's address and in the words of its start command.
pub const PORT: &str = "{port}";

/// How long a server Cox started stays with nothing to translate, unless
/// the human says.
pub const IDLE: Duration = Duration::from_mins(5);

/// Why the words of a command are not read.
pub(crate) enum NoWords {
    /// They are not a list of words.
    NotWords,
    /// One starts with `~`, and there is no home directory for it to
    /// stand for.
    NoHome,
}

/// `word` with a leading `~/` as the home directory `user`, or nothing
/// when it starts so and there is none.
pub(crate) fn expanded_word(word: &str, user: Option<&Path>) -> Option<String> {
    let path = cox_core::home::expanded_in(word, user)?;
    Some(path.to_string_lossy().into_owned())
}

/// The words `value` lists, as those of a command, a leading `~/` of
/// each already the home directory `user`; or none when there is no
/// `value`.
pub(crate) fn words_of(
    value: Option<&Value>,
    user: Option<&Path>,
) -> Result<Option<Vec<String>>, NoWords> {
    let words = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(words)) => words,
        Some(_) => return Err(NoWords::NotWords),
    };
    let words: Option<Vec<&str>> = words.iter().map(Value::as_str).collect();
    let words = words.ok_or(NoWords::NotWords)?;
    let words: Option<Vec<String>> = words
        .into_iter()
        .map(|word| expanded_word(word, user))
        .collect();
    words.map(Some).ok_or(NoWords::NoHome)
}

/// How long a server Cox starts stays with nothing to translate, as
/// `value` says it in seconds, or as Cox has it with no `value`; or
/// nothing when `value` is no number of seconds.
pub(crate) fn idle_of(value: Option<&Value>) -> Option<Duration> {
    match value {
        None | Some(Value::Null) => Some(IDLE),
        Some(idle) => idle
            .as_u64()
            .filter(|seconds| *seconds > 0)
            .map(Duration::from_secs),
    }
}

/// The address `value` says, without the `/` it may end in, or none when
/// there is no `value`.
///
/// # Errors
///
/// When `value` is no address from `http://` or `https://`.
pub(crate) fn url_of(value: Option<&Value>) -> Result<Option<String>, ()> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(url)) => {
            let url = url.trim().trim_end_matches('/');
            let whole = url.starts_with("http://") || url.starts_with("https://");
            whole.then(|| Some(url.to_owned())).ok_or(())
        }
        Some(_) => Err(()),
    }
}

impl Translation {
    /// The translation `value`, as `settings.json` holds it, for a human
    /// whose home directory is `user`; or none where it names no
    /// language, or the human turned it off.
    ///
    /// # Errors
    ///
    /// What is wrong with `value`, for the human to read.
    pub(crate) fn read_for(
        value: &Value,
        user: Option<&Path>,
    ) -> Result<Option<Self>, &'static str> {
        if !value.is_object() {
            return Err("it is not as {\"language\": \"Japanese\"}");
        }
        if value
            .get("command")
            .is_some_and(|command| !command.is_null())
        {
            return Err(
                "its \"command\" is no longer read: name an \"engine\", or an \"agent\", instead",
            );
        }
        let name = |key: &str, wrong: &'static str| match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(name)) if !name.trim().is_empty() => Ok(Some(name.trim())),
            Some(_) => Err(wrong),
        };
        let agent = name("agent", "its \"agent\" is not the name of an agent")?;
        let engine = name("engine", "its \"engine\" is not the name of an engine")?;
        let server = value.get("server").filter(|server| !server.is_null());
        let by = match (engine, agent, server) {
            (Some(_), Some(_), _) => {
                return Err("it names both an \"agent\" and an \"engine\"");
            }
            (None, Some(_), Some(_)) => {
                return Err("it names both an \"agent\" and a \"server\"");
            }
            // The engine named goes ahead of a server still in the file.
            (Some(engine), None, _) => {
                let entry = value.get("engines").and_then(|engines| engines.get(engine));
                By::Engine(Engine::of(engine, entry, user)?)
            }
            (None, None, Some(server)) => By::Server(Server::of(server, user)?),
            (None, agent, None) => By::Agent(agent.map(str::to_owned)),
        };
        let off = match value.get("off") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(off)) => *off,
            Some(_) => return Err("its \"off\" is neither true nor false"),
        };
        let language = match value.get("language") {
            None | Some(Value::Null) => None,
            Some(Value::String(language)) => Some(language.trim()),
            Some(_) => return Err("its \"language\" is not the name of a language"),
        };
        let language = language.filter(|language| !language.is_empty() && !off);
        Ok(language.map(|language| Self {
            language: language.to_owned(),
            by,
        }))
    }
}

impl Server {
    /// The server `value`, as `settings.json` holds it, for a human whose
    /// home directory is `user`.
    ///
    /// # Errors
    ///
    /// What is wrong with `value`, for the human to read.
    pub(crate) fn of(value: &Value, user: Option<&Path>) -> Result<Self, &'static str> {
        if !value.is_object() {
            return Err("its \"server\" is not as {\"url\": \"http://127.0.0.1:1234\"}");
        }
        let command = match words_of(value.get("start"), user) {
            Ok(None) => None,
            Ok(Some(words)) if !words.is_empty() => Some(words),
            Ok(Some(_)) | Err(NoWords::NotWords) => {
                return Err("its \"server.start\" is not a list of words");
            }
            Err(NoWords::NoHome) => {
                return Err(
                    "there is no home directory for the ~ in its \"server.start\" to stand for",
                );
            }
        };
        let idle =
            idle_of(value.get("idle")).ok_or("its \"server.idle\" is not a number of seconds")?;
        let start = command.map(|command| Start { command, idle });
        let url = url_of(value.get("url"))
            .map_err(|()| "its \"server.url\" is not an address from http:// or https://")?;
        let url = match (url, &start) {
            (Some(url), None) if url.contains(PORT) => {
                return Err("its \"server.url\" has a {port}, and no \"start\" to find one for");
            }
            (Some(url), _) => url,
            (None, Some(_)) => format!("http://127.0.0.1:{PORT}"),
            (None, None) => return Err("its \"server\" has neither a \"url\" nor a \"start\""),
        };
        let model = match value.get("model") {
            None | Some(Value::Null) => None,
            Some(Value::String(model)) if !model.trim().is_empty() => Some(model.trim().to_owned()),
            Some(_) => return Err("its \"server.model\" is not the name of a model"),
        };
        // What said the dialect before the engines: a model chats unless
        // the settings say that it is a PLaMo Translate one.
        let dialect = match value.get("style") {
            None | Some(Value::Null) => Dialect::Chat,
            Some(Value::String(style)) if style == "plamo" => Dialect::Plamo,
            Some(_) => return Err("its \"server.style\" is not \"plamo\""),
        };
        Ok(Self {
            url,
            start,
            model,
            dialect,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{By, IDLE, Server, Start, Translation};
    use crate::reading::translate::dialect::Dialect;
    use crate::reading::translate::engines::{Engine, How, Kind};
    use crate::settings::Saved;

    #[test]
    fn the_wiki_is_read_by_an_engine_named_unless_translating_is_off() {
        let read = |translation: &str| {
            let settings = format!(r#"{{"translation": {translation}}}"#);
            let saved = Saved::parse_for(settings.as_bytes(), Some(Path::new("/home/me"))).unwrap();
            saved.translation
        };
        let by = |translation: &str| read(translation).map(|translation| translation.by);
        // An engine is named among those Cox knows, or those of "engines",
        // and goes ahead of a server still in the file.
        assert_eq!(
            by(r#"{"language": "ja", "engine": "Ollama"}"#),
            Some(By::Engine(Engine::of("Ollama", None, None).unwrap()))
        );
        let named = by(r#"{"language": "ja", "engine": "llama.cpp",
            "server": {"url": "http://127.0.0.1:1234"},
            "engines": {"llama.cpp": {"model": "~/models/a.gguf", "dialect": "plamo"},
                "broken": {}}}"#);
        assert_eq!(
            named,
            Some(By::Engine(Engine {
                name: "llama.cpp".to_owned(),
                how: How::Program {
                    kind: Kind::LlamaCpp,
                    binary: None,
                    args: Vec::new(),
                    idle: IDLE,
                },
                model: Some("/home/me/models/a.gguf".to_owned()),
                dialect: Some(Dialect::Plamo),
            }))
        );
        let own = by(r#"{"language": "ja", "engine": "vLLM",
            "engines": {"vLLM": {"url": "http://pon-home:8000/v1"}}}"#);
        let Some(By::Engine(own)) = own else {
            panic!("{own:?}");
        };
        assert_eq!(own.serves_at(), Some("http://pon-home:8000/v1"));
        // Turned off, or with no language, nothing is translated.
        for off in [
            r#"{"language": "ja", "off": true, "engine": "Ollama"}"#,
            r#"{"off": false, "engines": {"Ollama": {"model": "qwen3:8b"}}}"#,
        ] {
            assert_eq!(read(off), None, "{off}");
        }
        assert!(read(r#"{"language": "ja", "off": false}"#).is_some());
        for wrong in [
            r#"{"language": 3}"#,
            r#"{"language": "ja", "off": "yes"}"#,
            r#"{"language": "ja", "engine": 1}"#,
            r#"{"language": "ja", "engine": "gone"}"#,
            r#"{"language": "ja", "engine": "broken", "engines": {"broken": {}}}"#,
            r#"{"language": "ja", "engine": "Ollama", "agent": "Codex"}"#,
            r#"{"language": "ja", "engine": "Ollama", "engines": {"Ollama": {"url": "h"}}}"#,
        ] {
            let value: serde_json::Value = serde_json::from_str(wrong).unwrap();
            let read = Translation::read_for(&value, Some(Path::new("/home/me")));
            assert!(read.is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_wiki_is_read_in_a_language_by_an_agent_or_a_server() {
        let read = |translation: &str| {
            let settings = format!(r#"{{"home": "/work", "translation": {translation}}}"#);
            let saved = Saved::parse_for(settings.as_bytes(), Some(Path::new("/home/me"))).unwrap();
            // What is wrong with it is said, and the rest of the file counts.
            assert_eq!(saved.home, Some(PathBuf::from("/work")));
            saved.translation
        };
        let by = |translation: &str| read(translation).map(|translation| translation.by);
        assert_eq!(
            read(r#"{"language": " Japanese "}"#),
            Some(Translation {
                language: "Japanese".to_owned(),
                by: By::Agent(None),
            })
        );
        assert_eq!(
            by(r#"{"language": "Japanese", "agent": "Codex"}"#),
            Some(By::Agent(Some("Codex".to_owned())))
        );
        assert_eq!(
            by(r#"{"language": "ja", "server": {"url": "http://127.0.0.1:1234/v1/"}}"#),
            Some(By::Server(Server {
                url: "http://127.0.0.1:1234/v1".to_owned(),
                start: None,
                model: None,
                dialect: Dialect::Chat,
            }))
        );
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        assert_eq!(
            by(r#"{"language": "ja", "server": {
                "start": ["llama-server", "-m", "~/models/x.gguf", "--port", "{port}"],
                "idle": 60, "model": "plamo-3-translate", "style": "plamo"}}"#),
            Some(By::Server(Server {
                url: "http://127.0.0.1:{port}".to_owned(),
                start: Some(Start {
                    command: words(&[
                        "llama-server",
                        "-m",
                        "/home/me/models/x.gguf",
                        "--port",
                        "{port}"
                    ]),
                    idle: Duration::from_mins(1),
                }),
                model: Some("plamo-3-translate".to_owned()),
                dialect: Dialect::Plamo,
            }))
        );
        let started = by(r#"{"language": "ja", "server": {
                "start": ["serve"], "url": "http://localhost:{port}/v1"}}"#);
        assert_eq!(
            started,
            Some(By::Server(Server {
                url: "http://localhost:{port}/v1".to_owned(),
                start: Some(Start {
                    command: words(&["serve"]),
                    idle: IDLE,
                }),
                model: None,
                dialect: Dialect::Chat,
            }))
        );
        for wrong in [
            r"{}",
            r#"{"language": " "}"#,
            r#""Japanese""#,
            r#"{"language": "ja", "agent": 1}"#,
            r#"{"language": "ja", "command": ["plamo-translate"]}"#,
            r#"{"language": "ja", "agent": "Codex", "server": {"url": "http://h"}}"#,
            r#"{"language": "ja", "server": "http://h"}"#,
            r#"{"language": "ja", "server": {}}"#,
            r#"{"language": "ja", "server": {"url": "h:1234"}}"#,
            r#"{"language": "ja", "server": {"url": "http://h:{port}"}}"#,
            r#"{"language": "ja", "server": {"start": []}}"#,
            r#"{"language": "ja", "server": {"start": "llama-server"}}"#,
            r#"{"language": "ja", "server": {"start": ["serve", 1]}}"#,
            r#"{"language": "ja", "server": {"start": ["serve"], "idle": 0}}"#,
            r#"{"language": "ja", "server": {"start": ["serve"], "idle": "5m"}}"#,
            r#"{"language": "ja", "server": {"url": "http://h", "model": 1}}"#,
            r#"{"language": "ja", "server": {"url": "http://h", "style": "gemma"}}"#,
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        // With no home directory, a path from it names nothing.
        let homeless = Saved::parse_for(
            br#"{"translation": {"language": "ja", "server": {"start": ["~/bin/serve"]}}}"#,
            None,
        );
        assert_eq!(homeless.unwrap().translation, None);
    }
}
