//! HTTP as the hub's parts ask it, with `ureq` (rustls, already Cox's),
//! blocking: run on the blocking pool. No `ureq` type leaves this module.
//!
//! [`Web`] asks an authorization server; [`post`] sends an MCP server one
//! message as Streamable HTTP does, and reads what comes back, a JSON
//! body or a stream of events ([`Events`]), into lines.

use std::time::Duration;

use anyhow::Context as _;
use base64::Engine as _;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::listing::Secret;
use super::oauth::Challenge;

/// How long an authorization server has to answer.
const ANSWERED_WITHIN: Duration = Duration::from_secs(30);

/// How long an MCP server has to start answering a message: a tool it
/// runs may take minutes before it says a word.
const STARTS_ANSWERING_WITHIN: Duration = Duration::from_mins(15);

/// How long an MCP server's answer to one message may go on, as a stream
/// does.
const ANSWERS_WITHIN: Duration = Duration::from_hours(1);

/// How much of what a server said in refusing is told on.
const SAID_AT_MOST: usize = 300;

/// How many bytes one event of a stream, or what is read of one not
/// ended yet, may be: a stream past it fails, so that a server cannot
/// fill coxd's memory.
const EVENT_AT_MOST: usize = 16 << 20;

/// The one HTTP client: its timeouts, the proxy of the environment, no
/// redirect followed, a status never an error.
#[derive(Clone)]
pub struct Web {
    /// For what is answered at once: metadata and tokens.
    quick: ureq::Agent,
    /// For the messages to an MCP server, whose answer may take long.
    patient: ureq::Agent,
}

impl Web {
    /// The client, with no connection yet.
    pub fn new() -> Self {
        let quick = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(ANSWERED_WITHIN))
            .user_agent(concat!("Cox/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let patient = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(ANSWERED_WITHIN))
            .timeout_recv_response(Some(STARTS_ANSWERING_WITHIN))
            .timeout_recv_body(Some(ANSWERS_WITHIN))
            .user_agent(concat!("Cox/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self { quick, patient }
    }

    /// GETs `url`, as the metadata is fetched, and answers the status and
    /// the body as JSON, `null` when it is none.
    ///
    /// # Errors
    ///
    /// When the server cannot be reached, or does not answer whole.
    pub fn get_json(&self, url: &url::Url) -> anyhow::Result<(u16, Value)> {
        let mut answer = self
            .quick
            .get(url.as_str())
            .header("Accept", "application/json")
            .call()
            .with_context(|| format!("asking {}", origin(url)))?;
        let status = answer.status().as_u16();
        let body = answer
            .body_mut()
            .read_to_string()
            .with_context(|| format!("reading what {} answered", origin(url)))?;
        Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
    }

    /// POSTs `form` to `url`, as the token endpoint takes it, proving the
    /// client with `basic`, its id and secret, when given; answers the
    /// status and the body, whatever they are.
    ///
    /// # Errors
    ///
    /// When the server cannot be reached, or does not answer whole.
    pub fn post_form(
        &self,
        url: &url::Url,
        basic: Option<(&str, &Secret)>,
        form: &[(&str, &str)],
    ) -> anyhow::Result<(u16, String)> {
        let mut request = self
            .quick
            .post(url.as_str())
            .header("Accept", "application/json");
        if let Some((id, secret)) = basic {
            request = request.header("Authorization", basic_proof(id, secret));
        }
        let mut answer = request
            .send_form(form.iter().copied())
            .with_context(|| format!("asking {}", origin(url)))?;
        let status = answer.status().as_u16();
        let body = answer
            .body_mut()
            .read_to_string()
            .with_context(|| format!("reading what {} answered", origin(url)))?;
        Ok((status, body))
    }

    /// POSTs `body` to `url` as JSON, as a client is registered (RFC
    /// 7591), and answers the status and the body, whatever they are.
    ///
    /// # Errors
    ///
    /// When the server cannot be reached, or does not answer whole.
    pub fn post_json(&self, url: &url::Url, body: &Value) -> anyhow::Result<(u16, String)> {
        let mut answer = self
            .quick
            .post(url.as_str())
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .with_context(|| format!("asking {}", origin(url)))?;
        let status = answer.status().as_u16();
        let body = answer
            .body_mut()
            .read_to_string()
            .with_context(|| format!("reading what {} answered", origin(url)))?;
        Ok((status, body))
    }
}

/// `url` as it is said in what a human or an agent reads, and in the
/// log: its scheme and its host, with its port if it names one. Its path
/// and its query may carry a secret, as a key some servers take there.
pub fn origin(url: &url::Url) -> String {
    let (scheme, host) = (url.scheme(), url.host_str().unwrap_or_default());
    match url.port() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    }
}

/// The `Authorization` that proves the client `id` with `secret` (RFC
/// 6749, 2.3.1): each written as a form writes it, then both as Basic.
fn basic_proof(id: &str, secret: &Secret) -> String {
    let written =
        |text: &str| url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
    let both = format!("{}:{}", written(id), written(secret.expose()));
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(both)
    )
}

/// What goes with each message to an MCP server.
#[derive(Clone, Copy, Debug, Default)]
pub struct With<'a> {
    /// The access token, when the server is sent one.
    pub bearer: Option<&'a Secret>,
    /// The `Mcp-Session-Id` the server gave at `initialize`.
    pub session: Option<&'a str>,
    /// The `MCP-Protocol-Version` agreed at `initialize`.
    pub version: Option<&'a str>,
}

/// How a server answered one message sent it.
#[derive(Debug)]
pub enum Reply {
    /// 202: a notification or a response, taken.
    Taken,
    /// Messages, each a line of JSON: one from a JSON body, or each as
    /// its event of a stream comes, until the stream ends.
    Messages {
        /// The session the server opened, if this answered `initialize`
        /// and the server gave one.
        session: Option<String>,
        /// The messages, as they come; or, last, why the stream failed.
        lines: tokio::sync::mpsc::UnboundedReceiver<Heard>,
    },
    /// 401, with what it asks.
    Unauthorized(Challenge),
    /// 404 to a session: the server forgot it.
    SessionGone,
    /// Anything else, as the agent is told.
    Failed {
        /// The status the server answered.
        status: u16,
        /// What it said with it, in brief.
        said: String,
    },
}

/// One message of a reply, a line of JSON; or why the stream it came on
/// failed, after which nothing more comes.
pub type Heard = Result<String, String>;

/// POSTs `line`, one JSON-RPC message, to the server at `url` (Streamable
/// HTTP), and reads what comes back into [`Reply`]. A stream's events go
/// to the reply's `lines` from a thread of the stream's own as they come;
/// it stops reading once the receiver is dropped and the next event, or
/// the end of the stream, comes.
///
/// # Errors
///
/// When the server cannot be reached, or does not answer whole.
pub fn post(web: &Web, url: &url::Url, line: &str, with: &With<'_>) -> anyhow::Result<Reply> {
    let request = web
        .patient
        .post(url.as_str())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    let answer = headed(request, with)
        .send(line)
        .with_context(|| format!("asking {}", origin(url)))?;
    let status = answer.status().as_u16();
    let header = |name: &str| {
        let value = answer.headers().get(name)?.to_str().ok()?;
        Some(value.to_owned())
    };
    match status {
        401 => {
            let challenge = header("www-authenticate").unwrap_or_default();
            return Ok(Reply::Unauthorized(Challenge::parse(&challenge)));
        }
        404 if with.session.is_some() => return Ok(Reply::SessionGone),
        _ => {}
    }
    let session = header("mcp-session-id");
    let streams = header("content-type").is_some_and(|kind| kind.starts_with("text/event-stream"));
    let (heard, lines) = tokio::sync::mpsc::unbounded_channel();
    if (200..300).contains(&status) && streams {
        let stream = answer.into_body().into_reader();
        std::thread::Builder::new()
            .name("an MCP server's stream".to_owned())
            .spawn(move || read_events(stream, &heard, EVENT_AT_MOST))
            .context("the thread that reads the stream does not start")?;
        return Ok(Reply::Messages { session, lines });
    }
    let body = answer
        .into_body()
        .read_to_string()
        .with_context(|| format!("reading what {} answered", origin(url)))?;
    if !(200..300).contains(&status) {
        let said = said(&body);
        return Ok(Reply::Failed { status, said });
    }
    if status == 202 || body.trim().is_empty() {
        return Ok(Reply::Taken);
    }
    let Some(line) = one_line(&body) else {
        return Ok(Reply::Failed {
            status,
            said: "what it answered is no JSON".to_owned(),
        });
    };
    let _ = heard.send(Ok(line));
    Ok(Reply::Messages { session, lines })
}

/// What a server said in refusing, in brief, from the `body` it answered
/// with: the message a JSON body names, as a JSON-RPC error's
/// `error.message`, an OAuth error's `error_description`, or a `message`
/// or an `error` that is text; else the body as it is. Either way one
/// line, of at most [`SAID_AT_MOST`] characters.
fn said(body: &str) -> String {
    let json = serde_json::from_str::<Value>(body).ok();
    let named = json.as_ref().and_then(|json| {
        let error = &json["error"];
        let names = [
            &error["message"],
            &json["error_description"],
            &json["message"],
            error,
        ];
        names.into_iter().find_map(Value::as_str)
    });
    let words: Vec<&str> = named
        .unwrap_or(body)
        .split(|letter: char| letter.is_whitespace() || letter.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ").chars().take(SAID_AT_MOST).collect()
}

/// Reads the events of `stream` onto `heard`, each as a line, until the
/// stream ends, an event is longer than `most` bytes, which is said on
/// `heard` last, or no one hears any more: that is looked at after each
/// read, so a stream that says only comments to keep itself alive is let
/// go of too.
fn read_events(mut stream: impl std::io::Read, heard: &UnboundedSender<Heard>, most: usize) {
    let mut events = Events::at_most(most);
    let mut read = [0; 8192];
    while let Ok(count @ 1..) = stream.read(&mut read) {
        if heard.is_closed() {
            return;
        }
        for event in events.feed(&read[..count]) {
            let Some(line) = one_line(&event) else {
                tracing::debug!("an event of the stream is no JSON");
                continue;
            };
            if heard.send(Ok(line)).is_err() {
                return;
            }
        }
        if let Some(why) = events.failed() {
            let _ = heard.send(Err(why));
            return;
        }
    }
}

/// Ends the session at `url`, as the agent hangs up: DELETE, best
/// effort.
pub fn end(web: &Web, url: &url::Url, with: &With<'_>) {
    if let Err(error) = headed(web.quick.delete(url.as_str()), with).call() {
        tracing::debug!("the session was not ended: {error}");
    }
}

/// `request` with the headers that say `with`.
fn headed<Body>(
    mut request: ureq::RequestBuilder<Body>,
    with: &With<'_>,
) -> ureq::RequestBuilder<Body> {
    if let Some(bearer) = with.bearer {
        request = request.header("Authorization", format!("Bearer {}", bearer.expose()));
    }
    if let Some(session) = with.session {
        request = request.header("Mcp-Session-Id", session);
    }
    if let Some(version) = with.version {
        request = request.header("MCP-Protocol-Version", version);
    }
    request
}

/// `json` as one line, as the agent's socket carries a message, or
/// `None` when it is no JSON.
fn one_line(json: &str) -> Option<String> {
    let message: Value = serde_json::from_str(json).ok()?;
    Some(message.to_string())
}

/// A stream of server-sent events read as its bytes come: pure, so it
/// is tested with events cut anywhere.
pub struct Events {
    /// The bytes of a line not ended yet.
    pending: Vec<u8>,
    /// The `data` of the event not ended yet.
    data: Option<String>,
    /// How many bytes an event, or a line not ended yet, may be.
    most: usize,
    /// Whether one was longer: nothing more is read then.
    too_long: bool,
}

impl Default for Events {
    fn default() -> Self {
        Self::at_most(EVENT_AT_MOST)
    }
}

impl Events {
    /// A stream none of whose events may be longer than `most` bytes.
    pub fn at_most(most: usize) -> Self {
        Self {
            pending: Vec::new(),
            data: None,
            most,
            too_long: false,
        }
    }

    /// The `data` of each event `bytes` completes, its lines joined. An
    /// event with none, as one that only names an id, is left out. Once
    /// an event, or what is read of one, is longer than it may be, those
    /// before it are answered and nothing more is read (see
    /// [`Events::failed`]).
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        if self.too_long {
            return Vec::new();
        }
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut read = 0;
        loop {
            let rest = &pending[read..];
            let Some(end) = rest.iter().position(|byte| matches!(byte, b'\n' | b'\r')) else {
                break;
            };
            let next = match (rest[end], rest.get(end + 1)) {
                (b'\r', Some(b'\n')) => end + 2,
                // Whether a line feed follows is not known yet.
                (b'\r', None) => break,
                _ => end + 1,
            };
            if let Some(event) = self.line(&rest[..end]) {
                events.push(event);
            }
            if self
                .data
                .as_ref()
                .is_some_and(|data| data.len() > self.most)
            {
                self.too_long = true;
                return events;
            }
            read += next;
        }
        pending.drain(..read);
        let held = self.data.as_ref().map_or(0, String::len);
        self.too_long = pending.len() + held > self.most;
        self.pending = pending;
        events
    }

    /// Why the stream is to be given up, once an event was longer than it
    /// may be.
    pub fn failed(&self) -> Option<String> {
        self.too_long
            .then(|| format!("the server sent an event of more than {} bytes", self.most))
    }

    /// Takes in one line of the stream, and answers the event it ends.
    fn line(&mut self, line: &[u8]) -> Option<String> {
        if line.is_empty() {
            return self.data.take().filter(|data| !data.is_empty());
        }
        let line = String::from_utf8_lossy(line);
        let (field, value) = line.split_once(':').unwrap_or((&line, ""));
        if field == "data" {
            let value = value.strip_prefix(' ').unwrap_or(value);
            match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::mcp::{Answers, Like, Provider};

    /// A provider that takes every message with no token, answering a
    /// call as `answers` says.
    fn open(answers: Answers) -> Provider {
        let like = Like {
            open: true,
            answers,
            ..Like::default()
        };
        Provider::start(like, "id", "secret")
    }

    /// Opens a session with `provider`, and answers what goes with each
    /// message of it.
    fn session(provider: &Provider) -> String {
        let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {} });
        let reply = post(
            &Web::new(),
            &provider.url,
            &hello.to_string(),
            &With::default(),
        );
        let Ok(Reply::Messages { session, mut lines }) = reply else {
            panic!("no session was opened: {reply:?}");
        };
        let answered: Value =
            serde_json::from_str(&lines.blocking_recv().unwrap().unwrap()).unwrap();
        assert_eq!(answered["result"]["protocolVersion"], "2025-06-18");
        session.expect("the provider names its sessions")
    }

    /// What `provider` answers `message` in the session `session`.
    fn asked(provider: &Provider, session: &str, message: &Value) -> Reply {
        let with = With {
            bearer: None,
            session: Some(session),
            version: Some("2025-06-18"),
        };
        post(&Web::new(), &provider.url, &message.to_string(), &with).unwrap()
    }

    /// Every message of `reply`, until its stream ends.
    fn messages(reply: Reply) -> Vec<Value> {
        let Reply::Messages { mut lines, .. } = reply else {
            panic!("no messages: {reply:?}");
        };
        std::iter::from_fn(|| lines.blocking_recv())
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect()
    }

    fn call(id: u64) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": "echo", "arguments": { "text": "hello" } },
        })
    }

    #[test]
    fn an_address_is_said_as_its_scheme_and_host_alone() {
        let said = |address: &str| origin(&url::Url::parse(address).unwrap());

        assert_eq!(
            said("https://user:pass@mcp.example.com/mcp/k3y?token=s3cret#x"),
            "https://mcp.example.com"
        );
        assert_eq!(said("http://127.0.0.1:9000/mcp"), "http://127.0.0.1:9000");
    }

    #[test]
    fn a_client_proves_itself_with_its_id_and_secret_as_basic() {
        // RFC 7617's example, whose name and password need no escaping.
        assert_eq!(
            basic_proof("Aladdin", &Secret::new("open sesame")),
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode("Aladdin:open+sesame")
            )
        );
    }

    #[test]
    fn a_request_is_answered_as_json_and_a_notification_is_taken() {
        let provider = open(Answers::AsJson);
        let session = session(&provider);

        let answered = messages(asked(&provider, &session, &call(7)));
        let notified = asked(
            &provider,
            &session,
            &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        );

        assert_eq!(answered.len(), 1);
        assert_eq!(answered[0]["id"], 7);
        assert_eq!(answered[0]["result"]["content"][0]["text"], "hello");
        assert!(matches!(notified, Reply::Taken), "{notified:?}");
    }

    #[test]
    fn a_request_answered_as_a_stream_is_read_event_by_event() {
        let provider = open(Answers::AsStream);
        let session = session(&provider);

        let answered = messages(asked(&provider, &session, &call(8)));

        assert_eq!(answered.len(), 2, "{answered:?}");
        assert_eq!(answered[0]["method"], "notifications/message");
        assert_eq!(answered[1]["id"], 8);
        assert_eq!(answered[1]["result"]["content"][0]["text"], "hello");
    }

    #[test]
    fn a_session_the_server_forgot_or_the_client_ended_is_gone() {
        let provider = open(Answers::AsJson);
        let forgotten = session(&provider);
        let ended = session(&provider);

        provider.forget_sessions();
        let with = With {
            session: Some(&ended),
            ..With::default()
        };
        end(&Web::new(), &provider.url, &with);

        assert!(matches!(
            asked(&provider, &forgotten, &call(1)),
            Reply::SessionGone
        ));
        assert!(matches!(
            asked(&provider, &ended, &call(1)),
            Reply::SessionGone
        ));
        assert_eq!(provider.sessions(), 2);
    }

    #[test]
    fn a_server_that_wants_a_token_says_where_its_metadata_is() {
        let provider = Provider::start(Like::default(), "id", "secret");
        let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize" });

        let reply = post(
            &Web::new(),
            &provider.url,
            &hello.to_string(),
            &With::default(),
        );

        let Ok(Reply::Unauthorized(challenge)) = reply else {
            panic!("it was not refused: {reply:?}");
        };
        let expected = provider
            .url
            .join("/.well-known/oauth-protected-resource")
            .unwrap();
        assert_eq!(challenge.resource_metadata, Some(expected));
    }

    #[test]
    fn what_a_server_refuses_otherwise_is_told_with_its_status() {
        let provider = open(Answers::AsJson);
        let elsewhere = provider.url.join("/nothing-here").unwrap();

        let reply = post(&Web::new(), &elsewhere, "{}", &With::default()).unwrap();

        let Reply::Failed { status, said } = reply else {
            panic!("it did not fail: {reply:?}");
        };
        assert_eq!(status, 404);
        assert!(said.contains("not_found"), "{said}");
    }

    #[test]
    fn what_a_server_said_in_refusing_is_the_message_its_json_names() {
        let slack = json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": {
                "code": -32600,
                "message": "App is not enabled for Slack MCP server access. \
                            Please enable it here: https://api.slack.com/apps/A0123",
            },
        });
        let oauth = json!({ "error": "invalid_request", "error_description": "No such app." });

        assert_eq!(
            said(&slack.to_string()),
            "App is not enabled for Slack MCP server access. Please enable it here: \
             https://api.slack.com/apps/A0123"
        );
        assert_eq!(said(&oauth.to_string()), "No such app.");
        assert_eq!(
            said(r#"{"message":"Too many requests"}"#),
            "Too many requests"
        );
        assert_eq!(said(r#"{"error":"not_found"}"#), "not_found");
        assert_eq!(said(r#"{"error":{"code":1}}"#), r#"{"error":{"code":1}}"#);
    }

    #[test]
    fn what_a_server_said_in_plain_text_is_told_as_one_line_and_no_longer_than_it_may_be() {
        let page = "  Bad Gateway\r\n\n\tthe upstream\u{7} is   down\n";
        let long = "x".repeat(SAID_AT_MOST + 50);

        assert_eq!(said(page), "Bad Gateway the upstream is down");
        assert_eq!(said(&long).chars().count(), SAID_AT_MOST);
        assert_eq!(said(""), "");
    }

    #[test]
    fn a_server_that_cannot_be_reached_is_an_error() {
        let provider = open(Answers::AsJson);
        let url = provider.url.clone();
        drop(provider);

        assert!(post(&Web::new(), &url, "{}", &With::default()).is_err());
    }

    #[test]
    fn events_are_read_the_same_wherever_the_stream_is_cut() {
        let stream = ": a comment\n\nevent: message\nid: 1\ndata: {\"a\":1}\n\n\
                      id: 2\ndata:\n\n\
                      data: {\"b\":\r\ndata: 2}\r\n\r\n\
                      data:{\"c\":3}\r\rdata: unfinished\n";
        let expected = ["{\"a\":1}", "{\"b\":\n2}", "{\"c\":3}"];

        let mut whole = Events::default();
        assert_eq!(whole.feed(stream.as_bytes()), expected);

        for cut in 0..=stream.len() {
            let mut events = Events::default();
            let mut read = events.feed(&stream.as_bytes()[..cut]);
            read.extend(events.feed(&stream.as_bytes()[cut..]));
            assert_eq!(read, expected, "cut at {cut}");
        }

        let mut bytewise = Events::default();
        let read: Vec<String> = stream
            .bytes()
            .flat_map(|byte| bytewise.feed(&[byte]))
            .collect();
        assert_eq!(read, expected);
    }

    #[test]
    fn an_event_too_long_fails_the_stream_however_it_comes() {
        let failed = |bytes: &[u8]| {
            let mut events = Events::at_most(10);
            events.feed(bytes);
            events.failed().is_some()
        };

        let mut fits = Events::at_most(10);
        assert_eq!(fits.feed(b"data: 0123456789\n\n"), ["0123456789"]);
        assert_eq!(fits.failed(), None);
        assert!(failed(b"data: 0123456789a\n\n"), "in one line");
        assert!(failed(b"data: 012345\ndata: 6789\n"), "in lines");
        assert!(failed(b": 0123456789abcdef"), "a line never ended");
        let mut events = Events::at_most(10);
        assert_eq!(events.feed(b"data: 01234\n"), [] as [String; 0]);
        events.feed(b"data: 56789\n");
        assert!(events.failed().is_some(), "in reads");
        let further = events.feed(b"\ndata: 1\n\n");
        assert_eq!(further, [] as [String; 0], "nothing more is read");
    }

    #[test]
    fn a_stream_too_long_is_said_to_fail_and_read_no_further() {
        let (heard, mut lines) = tokio::sync::mpsc::unbounded_channel();
        let stream = "data: {\"a\":1}\n\ndata: 0123456789abcdef\n\ndata: {\"b\":2}\n\n";

        read_events(stream.as_bytes(), &heard, 12);
        drop(heard);

        assert_eq!(lines.blocking_recv(), Some(Ok(r#"{"a":1}"#.to_owned())));
        assert!(
            matches!(lines.blocking_recv(), Some(Err(why)) if why.contains("more than 12 bytes"))
        );
        assert_eq!(lines.blocking_recv(), None);
    }

    /// A stream that says it is alive, with a comment, for as long as it
    /// is read.
    struct KeptAlive;

    impl std::io::Read for KeptAlive {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let alive = b": keep-alive\n\n";
            into[..alive.len()].copy_from_slice(alive);
            Ok(alive.len())
        }
    }

    #[test]
    fn a_stream_no_one_hears_is_let_go_of_though_it_says_only_comments() {
        let (heard, lines) = tokio::sync::mpsc::unbounded_channel();
        drop(lines);
        let (ended, done) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            read_events(KeptAlive, &heard, EVENT_AT_MOST);
            let _ = ended.send(());
        });

        assert!(
            done.recv_timeout(std::time::Duration::from_secs(5)).is_ok(),
            "the stream is read on"
        );
    }
}
