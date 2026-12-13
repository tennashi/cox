//! Translating by a server that speaks `OpenAI`'s chat completions API, as
//! `llama-server` does (see [`crate::settings::Server`]): Cox asks
//! `/v1/chat/completions` for each text, reading the translation as the
//! server streams it.
//!
//! A server the settings give a start command, Cox starts when a text is
//! first to translate, on a port it finds free, which `{port}` stands for,
//! and waits until `/v1/models` answers, as it does once the model is
//! loaded. The server then stays, the model loaded, for the texts that
//! follow, and Cox stops it once none came for as long as the settings
//! say, or as Cox ends (see [`Kept`]). Without a start command the server
//! is someone else's to run, and Cox only asks it.

use std::io::{self, BufRead as _, BufReader, Read as _};
use std::net::TcpListener;
use std::process::Command;
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Way, gave_up, instructions, unfenced};
use crate::process::Kept;
use crate::settings::{Server, Start, Style};

/// What stands for the port Cox found free, in the server's address and
/// in the words of its start command.
const PORT: &str = "{port}";

/// How long Cox waits between two looks at whether the server it started
/// answers yet.
const LOOKS_AGAIN_AFTER: Duration = Duration::from_millis(100);

/// How long one such look may take.
const LOOKS_FOR: Duration = Duration::from_secs(2);

/// How much of what a server that refused said is read, and told.
const READ_AT_MOST: u64 = 64 << 10;
const SAID_AT_MOST: usize = 300;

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

/// The one HTTP client: a status is never an error, and each request
/// says how long it may take.
static WEB: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(concat!("Cox/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
});

/// A server Cox started, and keeps running until it goes.
pub(super) struct Started {
    /// The settings it was started for.
    server: Server,
    program: Kept,
    /// Its address, with the port Cox found for it.
    base: String,
    /// How long it stays with nothing to translate.
    idle: Duration,
    /// When it translated last.
    used: Instant,
}

impl Started {
    /// When the server has had nothing to translate for too long.
    pub(super) fn idle_at(&self) -> Instant {
        self.used + self.idle
    }
}

/// Stops the server Cox started, if one runs, saying `why`.
pub(super) fn stop(started: &mut Option<Started>, why: &str) {
    if let Some(started) = started.take() {
        tracing::info!("stops the translation server at {}: {why}", started.base);
    }
}

/// What `server` says `text` is, the way `way` says, starting it first
/// when the settings say how and `started` is not it, telling `so_far`
/// what it has said as it says it; given up once it takes longer than
/// `gives_up_after`, the start of the server included.
pub(super) fn translate(
    started: &mut Option<Started>,
    server: &Server,
    way: &Way,
    text: &str,
    gives_up_after: Duration,
    so_far: impl FnMut(&str),
) -> Result<String, String> {
    let until = Instant::now() + gives_up_after;
    if started.as_ref().is_some_and(|runs| runs.server != *server) {
        stop(started, "the settings name another");
    }
    let base = match &server.start {
        None => server.url.clone(),
        Some(start) => ready(started, server, start, until, gives_up_after)?,
    };
    let translated = ask(&base, server, way, text, until, gives_up_after, so_far);
    if let Some(started) = started {
        started.used = Instant::now();
    }
    translated
}

/// The address of the server `start` starts, once it answers: the one
/// that runs, or one started now.
fn ready(
    started: &mut Option<Started>,
    server: &Server,
    start: &Start,
    until: Instant,
    gives_up_after: Duration,
) -> Result<String, String> {
    if let Some(runs) = started {
        if runs.program.ended().is_none() {
            return Ok(runs.base.clone());
        }
        stop(started, "it ended by itself");
    }
    let asks_port =
        server.url.contains(PORT) || start.command.iter().any(|word| word.contains(PORT));
    let (words, base) = if asks_port {
        let port = free_port().map_err(|error| format!("cannot find a free port: {error}"))?;
        let words = start.command.iter().map(|word| with_port(word, port));
        (words.collect(), with_port(&server.url, port))
    } else {
        (start.command.clone(), server.url.clone())
    };
    let (program, arguments) = words.split_first().ok_or("the start command is empty")?;
    let mut kept = Kept::start(Command::new(program).args(arguments))
        .map_err(|error| format!("{program} does not start: {error}"))?;
    tracing::info!("starts the translation server at {base}: {program}");
    let models = endpoint(&base, "models");
    loop {
        if let Some(status) = kept.ended() {
            let said = kept.said().pop().unwrap_or_default();
            return Err(format!("{program} ended ({status}): {said}"));
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(gave_up(
                gives_up_after,
                &format!("{program} did not get ready"),
            ));
        }
        // A server that loads its model refuses the connection, or
        // answers 503, until it has.
        let answer = WEB
            .get(&models)
            .config()
            .timeout_global(Some(left.min(LOOKS_FOR)))
            .build()
            .call();
        if answer.is_ok_and(|answer| answer.status() == 200) {
            break;
        }
        thread::sleep(LOOKS_AGAIN_AFTER.min(left));
    }
    *started = Some(Started {
        server: server.clone(),
        program: kept,
        base: base.clone(),
        idle: start.idle,
        used: Instant::now(),
    });
    Ok(base)
}

/// A port of this machine's own address nothing listens on now.
fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

/// `text` with `port` where it says `{port}`.
fn with_port(text: &str, port: u16) -> String {
    text.replace(PORT, &port.to_string())
}

/// Where the server at `base` answers `path` of `OpenAI`'s API, as
/// `chat/completions`: under `/v1`, which `base` may end in already.
fn endpoint(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/{path}")
    } else {
        format!("{base}/v1/{path}")
    }
}

/// What the server is sent to translate `text` the way `way` says.
fn request(server: &Server, way: &Way, text: &str) -> Value {
    let mut request = match server.style {
        Style::Prompted => json!({
            "messages": [
                {"role": "system", "content": instructions(way)},
                {"role": "user", "content": text},
            ],
        }),
        // The model's template makes the prompt, from the text alone and
        // the language it goes into.
        Style::Plamo => json!({
            "messages": [{"role": "user", "content": text}],
            "chat_template_kwargs": {"target_lang": code(&way.to)},
            "temperature": 0,
            "stop": PLAMO_STOPS,
        }),
    };
    request["stream"] = Value::Bool(true);
    if let Some(model) = &server.model {
        request["model"] = Value::String(model.clone());
    }
    request
}

/// The code of `language`, as the human names it, or the name itself, in
/// small letters, when Cox knows no code for it.
fn code(language: &str) -> String {
    let name = language.trim().to_lowercase();
    let code = CODES.iter().find(|(known, _)| *known == name);
    code.map_or(name, |(_, code)| (*code).to_owned())
}

/// What the server at `base` answers for `text`, as it streams it.
fn ask(
    base: &str,
    server: &Server,
    way: &Way,
    text: &str,
    until: Instant,
    gives_up_after: Duration,
    mut so_far: impl FnMut(&str),
) -> Result<String, String> {
    let url = endpoint(base, "chat/completions");
    let late = || gave_up(gives_up_after, "the server did not answer");
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(late());
    }
    let answer = WEB
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .config()
        .timeout_global(Some(left))
        .build()
        .send(request(server, way, text).to_string())
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => late(),
            error => format!("cannot ask {url}: {error}"),
        })?;
    let status = answer.status();
    let mut body = BufReader::new(answer.into_body().into_reader());
    if !status.is_success() {
        let mut said = String::new();
        let _ = body.take(READ_AT_MOST).read_to_string(&mut said);
        return Err(format!("the server answered {status}: {}", why(&said)));
    }
    let mut translated = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        match body.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if timed_out(&error) => return Err(late()),
            Err(error) => return Err(format!("cannot read what {url} answers: {error}")),
        }
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(error) = event.get("error") {
            return Err(format!("the server failed: {}", message(error)));
        }
        let delta = event.pointer("/choices/0/delta/content");
        if let Some(delta) = delta.and_then(Value::as_str)
            && !delta.is_empty()
        {
            translated.push_str(delta);
            so_far(translated.trim());
        }
    }
    let translated = match server.style {
        Style::Prompted => unfenced(&translated, text),
        Style::Plamo => translated.trim().to_owned(),
    };
    if translated.is_empty() {
        return Err("the server wrote nothing".to_owned());
    }
    Ok(translated)
}

/// Whether reading an answer failed because it took too long.
fn timed_out(error: &io::Error) -> bool {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
    error.kind() == io::ErrorKind::TimedOut || matches!(inner, Some(ureq::Error::Timeout(_)))
}

/// Why a server refused, from the `body` of its answer: the message of
/// its error, as `OpenAI`'s API tells one, or else the body's first line.
fn why(body: &str) -> String {
    let said = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| body.get("error").map(message))
        .unwrap_or_else(|| {
            let line = body.lines().find(|line| !line.trim().is_empty());
            line.unwrap_or_default().trim().to_owned()
        });
    said.chars().take(SAID_AT_MOST).collect()
}

/// What `error` says, as a server tells one: its message, or itself.
fn message(error: &Value) -> String {
    let message = error.get("message").unwrap_or(error);
    message
        .as_str()
        .map_or_else(|| message.to_string(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_goes_where_the_settings_say() {
        assert_eq!(
            with_port("http://127.0.0.1:{port}", 4321),
            "http://127.0.0.1:4321"
        );
        assert_eq!(with_port("--port={port}", 80), "--port=80");
        assert_eq!(with_port("llama-server", 80), "llama-server");
    }

    #[test]
    fn the_api_is_under_v1_whether_the_address_says_so_or_not() {
        let chat = "chat/completions";
        for base in [
            "http://h:1",
            "http://h:1/",
            "http://h:1/v1",
            "http://h:1/v1/",
        ] {
            assert_eq!(endpoint(base, chat), "http://h:1/v1/chat/completions");
        }
        assert_eq!(
            endpoint("https://h/api", "models"),
            "https://h/api/v1/models"
        );
    }

    #[test]
    fn a_language_goes_by_its_code_or_else_its_name() {
        assert_eq!(code("Japanese"), "ja");
        assert_eq!(code(" english "), "en");
        assert_eq!(code("Klingon"), "klingon");
    }

    #[test]
    fn a_server_that_refuses_says_why() {
        assert_eq!(
            why(r#"{"error": {"message": "no such model"}}"#),
            "no such model"
        );
        assert_eq!(why(r#"{"error": "loading"}"#), "loading");
        assert_eq!(why("\nBad Gateway\nmore"), "Bad Gateway");
        assert_eq!(why(""), "");
    }
}
