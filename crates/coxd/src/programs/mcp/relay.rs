//! One agent's connection, relayed to one MCP session of a remote
//! server.
//!
//! Unlike `agent::mcp`'s server, which answers, the relay passes messages
//! both ways, the server's requests and notifications too: it shares
//! only the wire (lines of JSON-RPC over the socket) and its log target.
//!
//! What to do with each message is worked out by two pure functions:
//! [`route`], for what the agent said, and [`next`], for how the server
//! answered. The rest carries them out.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;

use super::grant::{Bearer, NoBearer, Server};
use super::http::{self, Reply, Web, With};
use crate::agent::mcp::{INTERNAL_ERROR, WIRE, brief};

/// The JSON-RPC error of a server the human is to connect, or that
/// cannot be reached: the server's own to define.
const NOT_REACHED: i64 = -32001;

/// The JSON-RPC error of a line that is no JSON.
const PARSE_ERROR: i64 = -32700;

/// What tells the agent that the server's tools changed.
const TOOLS_CHANGED: &str = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;

/// How long a stub whose server passes waits before it tries again to
/// open a session that could not be opened, at first; it waits twice as
/// long after each try that fails, up to [`RETRY_AT_MOST`].
const RETRY_FIRST: Duration = Duration::from_secs(2);

/// The longest a stub waits between two tries to open a session.
const RETRY_AT_MOST: Duration = Duration::from_mins(1);

/// What tells the server that the session's `initialize` was answered,
/// when the relay opens a session the agent does not know of.
const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

/// Where one connection stands: the state machine of a relay.
///
/// ```text
///   Stub ──(the server passes; the kept `initialize` replayed upstream)──▶ Through
///   Through ──(the human is to connect it)──▶ Stub
///   Through ──(404: session gone; `initialize` replayed)──▶ Through
/// ```
///
/// A change between the two tells the agent
/// `notifications/tools/list_changed`; a session opened again does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// No session upstream: Cox answers itself. `initialize` succeeds,
    /// with instructions that say why; `tools/list` is empty; any other
    /// request is an error that says the same. So an agent started
    /// before the human connected keeps the server, and gets its tools
    /// when they do.
    Stub,
    /// A session upstream: every message passes.
    Through {
        /// The `Mcp-Session-Id`, if the server gave one.
        session: Option<String>,
        /// The protocol version the server answered.
        version: String,
    },
}

/// What the agent said, as far as the relay reads it. Parsed once, at
/// the socket; the line itself passes on untouched.
#[derive(Debug, PartialEq, Eq)]
pub enum Said<'a> {
    /// `initialize`: kept, to replay when a session must be opened
    /// without the agent knowing.
    Hello {
        id: &'a Value,
        /// The protocol version the agent asks for.
        version: Option<&'a str>,
    },
    /// Another request.
    Request { id: &'a Value, method: &'a str },
    /// A batch: an array of messages, with the ids of the requests in it.
    Batch { ids: Vec<&'a Value> },
    /// A notification, or the agent's response to the server.
    Other,
}

impl<'a> Said<'a> {
    /// What `message` is.
    #[must_use]
    pub fn read(message: &'a Value) -> Self {
        if let Some(batch) = message.as_array() {
            let ids = batch
                .iter()
                .filter(|message| message.get("method").is_some())
                .filter_map(|message| message.get("id"))
                .collect();
            return Self::Batch { ids };
        }
        let method = message.get("method").and_then(Value::as_str);
        match (message.get("id"), method) {
            (Some(id), Some("initialize")) => Self::Hello {
                id,
                version: message["params"]["protocolVersion"].as_str(),
            },
            (Some(id), Some(method)) => Self::Request { id, method },
            _ => Self::Other,
        }
    }
}

/// What to do with what the agent said.
#[derive(Debug, PartialEq)]
pub enum Route {
    /// POST it upstream.
    Pass,
    /// Answer it here, with this message.
    Answer(Value),
    /// Nothing: a notification to a stub.
    Drop,
}

/// What to do with what the agent `said`, given the `link`. A stub
/// answers as the server named `server`, saying `why` there is no
/// session. Pure.
#[must_use]
pub fn route(said: &Said<'_>, link: &Link, server: &str, why: &str) -> Route {
    if matches!(link, Link::Through { .. }) {
        return Route::Pass;
    }
    let result = |id: &Value, result: Value| {
        Route::Answer(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    };
    match said {
        Said::Hello { id, version } => result(
            id,
            json!({
                "protocolVersion": crate::agent::mcp::speaks(*version),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": server, "version": env!("CARGO_PKG_VERSION") },
                "instructions": why,
            }),
        ),
        Said::Request { id, method } => match *method {
            "ping" => result(id, json!({})),
            "tools/list" => result(id, json!({ "tools": [] })),
            _ => Route::Answer(failure(id, NOT_REACHED, why)),
        },
        Said::Batch { ids } if ids.is_empty() => Route::Drop,
        Said::Batch { ids } => Route::Answer(Value::Array(
            ids.iter().map(|id| failure(id, NOT_REACHED, why)).collect(),
        )),
        Said::Other => Route::Drop,
    }
}

/// What to do once the server answered a POST.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Pass the lines to the agent.
    Deliver,
    /// Renew the token the server refused, and POST again.
    Renew,
    /// Open a session again, and POST again.
    Reopen,
    /// Tell the agent this error, if it asked a request.
    Fail { code: i64, message: String },
}

/// Which cures were tried for one message.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tried {
    /// A token was renewed.
    pub renewed: bool,
    /// A session was opened again.
    pub reopened: bool,
}

/// What to do once the server answered a POST with `reply`. Pure: the
/// retries are bounded here, by `tried`, and nowhere else.
#[must_use]
pub fn next(reply: &Reply, tried: Tried) -> Next {
    match reply {
        Reply::Taken | Reply::Messages { .. } => Next::Deliver,
        Reply::Unauthorized(_) if !tried.renewed => Next::Renew,
        Reply::Unauthorized(_) => Next::Fail {
            code: NOT_REACHED,
            message: "The server refused the token again, once renewed.".to_owned(),
        },
        Reply::SessionGone if !tried.reopened => Next::Reopen,
        Reply::SessionGone => Next::Fail {
            code: INTERNAL_ERROR,
            message: "The server forgot the session again, once opened anew.".to_owned(),
        },
        Reply::Failed { status, said } => Next::Fail {
            code: INTERNAL_ERROR,
            message: format!("The server answered {status}: {said}"),
        },
    }
}

/// The JSON-RPC error `message` for the request `id`.
fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Whether `line`, a message of the server's, answers the request `id`.
fn answers(line: &str, id: &Value) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|message| answer_to(&message, id))
}

/// Whether `message` is the answer to the request `id`.
fn answer_to(message: &Value, id: &Value) -> bool {
    message.get("id") == Some(id) && message.get("method").is_none()
}

/// What a message of the server's is to the requests that wait, the
/// most wanted first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Came {
    /// The answer to one of them.
    Answer,
    /// A request or a notification of the server's own, or a line that
    /// is no JSON, which passes as it is.
    Own,
    /// An answer to none of them, as Slack answers a notification with
    /// an error of no id. It stops at the relay: an agent hangs up on an
    /// answer to nothing it asked.
    Unasked,
}

/// The requests of one message of the agent's that wait for an answer.
#[derive(Clone, Debug, PartialEq)]
enum Waits {
    /// None: a notification, or a response.
    Nothing,
    /// The request of this id.
    One(Value),
    /// The requests of a batch, by their ids.
    Batch(Vec<Value>),
}

impl Waits {
    /// What waits of what the agent `said`.
    fn of(said: &Said<'_>) -> Self {
        match said {
            Said::Hello { id, .. } | Said::Request { id, .. } => Self::One((*id).clone()),
            Said::Batch { ids } => Self::Batch(ids.iter().map(|&id| id.clone()).collect()),
            Said::Other => Self::Nothing,
        }
    }

    /// What `line`, a message of the server's, is to them: what it answers
    /// waits no more, so a second answer is to nothing asked. A batch is
    /// what the most wanted of its messages is.
    fn came(&mut self, line: &str) -> Came {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Came::Own;
        };
        let mut one = |message: &Value| match (self.answered(message), message.get("method")) {
            (true, _) => Came::Answer,
            (false, Some(_)) => Came::Own,
            (false, None) => Came::Unasked,
        };
        match message.as_array() {
            Some(batch) => batch.iter().map(one).min().unwrap_or(Came::Unasked),
            None => one(&message),
        }
    }

    /// Takes off the one that `message` answers, and answers whether it
    /// answers any.
    fn answered(&mut self, message: &Value) -> bool {
        match self {
            Self::Nothing => false,
            Self::One(id) => {
                let answered = answer_to(message, id);
                if answered {
                    *self = Self::Nothing;
                }
                answered
            }
            Self::Batch(ids) => {
                let waited = ids.len();
                ids.retain(|id| !answer_to(message, id));
                ids.len() < waited
            }
        }
    }

    /// The error `message` for each of them, as one message, if any
    /// waits.
    fn failed(&self, code: i64, message: &str) -> Option<Value> {
        match self {
            Self::Nothing => None,
            Self::One(id) => Some(failure(id, code, message)),
            Self::Batch(ids) if ids.is_empty() => None,
            Self::Batch(ids) => Some(Value::Array(
                ids.iter().map(|id| failure(id, code, message)).collect(),
            )),
        }
    }
}

/// How the server answered where a session was to open, said after who
/// answered: "it" in a warning, "the server" to the agent and on the
/// row. A refusal is told with what the server said, in brief, in the
/// warning too: nothing under `coxd::programs::mcp` is sent with the telemetry.
fn told(reply: &Reply) -> String {
    match reply {
        Reply::Taken => "took the message and answered nothing".to_owned(),
        Reply::Messages { .. } => "did not answer `initialize`".to_owned(),
        Reply::Unauthorized(_) => "refused the token".to_owned(),
        Reply::SessionGone => "forgot the session".to_owned(),
        Reply::Failed { status, said } if said.is_empty() => format!("answered {status}"),
        Reply::Failed { status, said } => format!("answered {status}: {said}"),
    }
}

/// One connection being relayed: what its tasks share, on the hub's
/// thread.
struct Relay {
    server: Rc<Server>,
    web: Web,
    link: RefCell<Link>,
    /// The agent's `initialize`, kept to open a session with.
    hello: RefCell<Option<String>>,
    /// Held while a session is opened: the other messages that want one
    /// wait, then find it open.
    opening: tokio::sync::Mutex<()>,
    /// Counts the sessions opened, so that the messages one lost session
    /// refused open one more, not one each.
    opened: Cell<u64>,
    /// What goes to the agent, a line each.
    to_agent: UnboundedSender<String>,
}

/// Relays one connection until the agent hangs up: reads its lines,
/// POSTs each on a task of its own, so a call that runs long holds up no
/// other, and writes what comes back as it comes. Opening a session
/// holds the other messages back until it is open. A stub whose server
/// passes, but whose session could not be opened, tries again, waiting
/// longer after each try (see [`RETRY_FIRST`]). On hang-up it stops what
/// it awaits and ends the session; a renewal of the token it began runs
/// on to its end (see [`Server::renewed`]).
///
/// # Errors
///
/// When the socket fails.
pub async fn relay(stream: UnixStream, server: Rc<Server>, web: Web) -> anyhow::Result<()> {
    let (heard, mut said) = stream.into_split();
    let (to_agent, mut ready) = unbounded_channel::<String>();
    let sending = tokio::task::spawn_local(async move {
        while let Some(mut line) = ready.recv().await {
            tracing::debug!(target: WIRE, from = "cox", bytes = line.len(), "{}", brief(&line));
            tracing::trace!(target: WIRE, from = "cox", "{line}");
            line.push('\n');
            if said.write_all(line.as_bytes()).await.is_err() {
                return;
            }
        }
    });
    let mut changed = server.watch();
    let relay = Rc::new(Relay {
        server,
        web,
        link: RefCell::new(Link::Stub),
        hello: RefCell::new(None),
        opening: tokio::sync::Mutex::new(()),
        opened: Cell::new(0),
        to_agent,
    });
    // Dropped as the agent hangs up, which stops each.
    let mut passing = JoinSet::new();
    let mut lines = BufReader::new(heard).lines();
    let mut waits = RETRY_FIRST;
    let mut retry: Option<tokio::time::Instant> = None;
    let ended = loop {
        if relay.stuck() {
            retry.get_or_insert_with(|| tokio::time::Instant::now() + waits);
        } else {
            (retry, waits) = (None, RETRY_FIRST);
        }
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => relay.heard(line, &mut passing).await,
                Ok(None) => break Ok(()),
                Err(error) => break Err(error.into()),
            },
            Ok(()) = changed.changed() => relay.follow().await,
            Some(_) = passing.join_next(), if !passing.is_empty() => {}
            () = tokio::time::sleep_until(retry.unwrap_or_else(tokio::time::Instant::now)), if retry.is_some() => {
                retry = None;
                if relay.open(false).await {
                    relay.tell(TOOLS_CHANGED);
                } else {
                    waits = (waits * 2).min(RETRY_AT_MOST);
                }
            }
        }
    };
    drop(passing);
    sending.abort();
    relay.hang_up();
    ended
}

impl Relay {
    /// Takes in one line of the agent's.
    async fn heard(self: &Rc<Self>, line: String, passing: &mut JoinSet<()>) {
        if line.trim().is_empty() {
            return;
        }
        tracing::debug!(target: WIRE, from = "agent", bytes = line.len(), "{}", brief(&line));
        tracing::trace!(target: WIRE, from = "agent", "{line}");
        let message = match serde_json::from_str::<Value>(&line) {
            Ok(message) => message,
            Err(error) => {
                self.say(&failure(&Value::Null, PARSE_ERROR, &error.to_string()));
                return;
            }
        };
        let said = Said::read(&message);
        if let Said::Hello { .. } = said {
            *self.hello.borrow_mut() = Some(line.clone());
        }
        // A request to a stub of a server that passes is a session to open:
        // the agent's first, or one that could not be opened before.
        let stub = *self.link.borrow() == Link::Stub;
        let waits = Waits::of(&said);
        if stub && waits != Waits::Nothing && self.server.passes() {
            let hello = matches!(said, Said::Hello { .. });
            match (self.open(hello).await, hello) {
                (true, true) => return,
                (true, false) => self.tell(TOOLS_CHANGED),
                (false, _) => {}
            }
        }
        let routed = route(
            &said,
            &self.link.borrow(),
            self.server.name.as_str(),
            &self.why(),
        );
        match routed {
            Route::Pass => {
                let relay = Rc::clone(self);
                passing.spawn_local(async move { relay.pass(line, waits).await });
            }
            Route::Answer(answer) => self.say(&answer),
            Route::Drop => {}
        }
    }

    /// Whether it is a stub whose server passes, which an agent greeted,
    /// and so is to try again to open a session.
    fn stuck(&self) -> bool {
        *self.link.borrow() == Link::Stub && self.hello.borrow().is_some() && self.server.passes()
    }

    /// Why there is no session upstream, as the agent is told: with why
    /// the last one could not be opened, when the server passes.
    fn why(&self) -> String {
        let name = &self.server.name;
        match (self.server.passes(), self.server.unopened()) {
            (true, Some(why)) => format!("{name} cannot be reached just now: {why}"),
            (true, None) => format!("{name} cannot be reached just now."),
            (false, _) => self.server.unconnected(),
        }
    }

    /// Keeps `why` no session was opened, for the agents and the
    /// server's row, and answers that none is open.
    fn unopened(&self, why: String) -> bool {
        self.server.opens(Some(why));
        false
    }

    /// Follows the server's standing as it changes: a stub goes through
    /// once the server passes, and a session stops once the human is to
    /// connect the server. Either way the agent is told its tools
    /// changed.
    async fn follow(&self) {
        let stub = *self.link.borrow() == Link::Stub;
        if !stub && self.server.needs_connecting() {
            *self.link.borrow_mut() = Link::Stub;
            self.tell(TOOLS_CHANGED);
        } else if stub && self.server.passes() && self.open(false).await {
            self.tell(TOOLS_CHANGED);
        }
    }

    /// Opens a session upstream with the agent's `initialize`, and
    /// answers whether one is open. The server's answer goes to the
    /// agent when `answers` says so, as its first `initialize` does;
    /// otherwise the agent knows nothing of it, and the relay says
    /// `notifications/initialized` in its place.
    async fn open(&self, answers: bool) -> bool {
        let _one = self.opening.lock().await;
        self.open_one(answers).await
    }

    /// Opens a session again after the server forgot the one counted
    /// `lost`, unless another message did already.
    async fn reopen(&self, lost: u64) -> bool {
        let _one = self.opening.lock().await;
        self.opened.get() != lost || self.open_one(false).await
    }

    /// Opens a session, as [`Relay::open`] says, with `opening` held.
    async fn open_one(&self, answers: bool) -> bool {
        let Some(hello) = self.hello.borrow().clone() else {
            return false;
        };
        let Some(id) = serde_json::from_str::<Value>(&hello)
            .ok()
            .and_then(|hello| hello.get("id").cloned())
        else {
            return false;
        };
        let mut renewed = false;
        let (session, version) = loop {
            let bearer = match self.server.bearer(&self.web).await {
                Ok(bearer) => Some(bearer),
                Err(NoBearer::Open) => None,
                Err(NoBearer::Unconnected(_) | NoBearer::ForNow(_)) => return false,
            };
            match self.post(&hello, bearer.as_ref(), &Link::Stub).await {
                Ok(Reply::Messages { session, mut lines }) => {
                    let mut version = None;
                    while let Some(heard) = lines.recv().await {
                        let line = match heard {
                            Ok(line) => line,
                            Err(why) => {
                                tracing::warn!(server = %self.server.name, "no session was opened: {why}");
                                return self.unopened(why);
                            }
                        };
                        let answered = self::answers(&line, &id);
                        if answered {
                            version = serde_json::from_str::<Value>(&line).ok().and_then(|hello| {
                                Some(hello["result"]["protocolVersion"].as_str()?.to_owned())
                            });
                        }
                        if answers && (!answered || version.is_some()) {
                            self.tell(&line);
                        }
                        if answered {
                            break;
                        }
                    }
                    let Some(version) = version else {
                        return self.unopened("the server did not answer `initialize`".to_owned());
                    };
                    break (session, version);
                }
                Ok(Reply::Unauthorized(challenge)) => match &bearer {
                    Some(refused) if !renewed => {
                        renewed = true;
                        if self.server.renewed(&self.web, refused).await.is_err() {
                            return false;
                        }
                    }
                    Some(_) => {
                        let why = "the server refused the token again, once renewed";
                        return self.unopened(why.to_owned());
                    }
                    None => {
                        self.server.asked_for_one(&challenge);
                        return false;
                    }
                },
                Ok(reply) => {
                    let told = told(&reply);
                    tracing::warn!(server = %self.server.name, "no session was opened: it {told}");
                    return self.unopened(format!("the server {told}"));
                }
                Err(error) => {
                    tracing::warn!(server = %self.server.name, "no session was opened: {error:#}");
                    return self.unopened(format!("{error:#}"));
                }
            }
        };
        let link = Link::Through { session, version };
        if !answers {
            // The human may have taken back the token it was opened with.
            let bearer = match self.server.current() {
                Ok(bearer) => Some(bearer),
                Err(NoBearer::Open) => None,
                Err(NoBearer::Unconnected(_) | NoBearer::ForNow(_)) => return false,
            };
            if let Err(error) = self.post(INITIALIZED, bearer.as_ref(), &link).await {
                tracing::warn!(server = %self.server.name, "the session is not told it is open: {error:#}");
            }
        }
        *self.link.borrow_mut() = link;
        self.opened.set(self.opened.get() + 1);
        self.server.opens(None);
        true
    }

    /// Passes `message`, a line of the agent's, to the server, and what the server
    /// answers to the agent: renewing the token it refuses, and opening
    /// again the session it forgot, once each. `waits` are the requests
    /// `message` is, or holds: each gets one answer, an error when all
    /// fails, or when the server leaves it without one.
    async fn pass(&self, message: String, mut waits: Waits) {
        let mut tried = Tried::default();
        loop {
            let through = self.link.borrow().clone();
            if through == Link::Stub {
                return self.fail(&waits, NOT_REACHED, &self.why());
            }
            let session = self.opened.get();
            let bearer = match self.server.bearer(&self.web).await {
                Ok(bearer) => Some(bearer),
                Err(NoBearer::Open) => None,
                Err(NoBearer::Unconnected(why) | NoBearer::ForNow(why)) => {
                    return self.fail(&waits, NOT_REACHED, &why);
                }
            };
            let reply = match self.post(&message, bearer.as_ref(), &through).await {
                Ok(reply) => reply,
                Err(error) => {
                    let why = format!("{} could not be reached: {error:#}", self.server.name);
                    return self.fail(&waits, INTERNAL_ERROR, &why);
                }
            };
            match (next(&reply, tried), reply) {
                (Next::Deliver, Reply::Messages { mut lines, .. }) => {
                    while let Some(heard) = lines.recv().await {
                        let line = match heard {
                            Ok(line) => line,
                            Err(why) => {
                                let why = format!("{}'s answer failed: {why}", self.server.name);
                                return self.fail(&waits, INTERNAL_ERROR, &why);
                            }
                        };
                        if waits.came(&line) == Came::Unasked {
                            tracing::debug!(
                                server = %self.server.name,
                                "an answer to nothing the agent asked is dropped: {}",
                                brief(&line)
                            );
                            continue;
                        }
                        self.tell(&line);
                    }
                    return self.fail(
                        &waits,
                        INTERNAL_ERROR,
                        "The server hung up before it answered.",
                    );
                }
                (Next::Deliver, _) => {
                    return self.fail(
                        &waits,
                        INTERNAL_ERROR,
                        "The server took the request and answered nothing.",
                    );
                }
                (Next::Renew, Reply::Unauthorized(challenge)) => {
                    tried.renewed = true;
                    let renewed = if let Some(refused) = &bearer {
                        self.server.renewed(&self.web, refused).await.map(|_| ())
                    } else {
                        self.server.asked_for_one(&challenge);
                        Err(NoBearer::Unconnected(self.server.unconnected()))
                    };
                    match renewed {
                        Ok(()) | Err(NoBearer::Open) => {}
                        Err(NoBearer::Unconnected(why) | NoBearer::ForNow(why)) => {
                            return self.fail(&waits, NOT_REACHED, &why);
                        }
                    }
                }
                (Next::Reopen, _) => {
                    tried.reopened = true;
                    if !self.reopen(session).await {
                        let why = match self.server.unopened() {
                            Some(why) => format!(
                                "The server forgot the session, and no other could be opened: \
                                 {why}"
                            ),
                            None => "The server forgot the session, and no other could be opened."
                                .to_owned(),
                        };
                        return self.fail(&waits, INTERNAL_ERROR, &why);
                    }
                }
                (Next::Renew, _) => tried.renewed = true,
                (Next::Fail { code, message }, _) => return self.fail(&waits, code, &message),
            }
        }
    }

    /// POSTs `message`, one line, to the server on the blocking pool,
    /// with `bearer` and what `link` says of the session.
    async fn post(
        &self,
        message: &str,
        bearer: Option<&Bearer>,
        link: &Link,
    ) -> anyhow::Result<Reply> {
        let (web, url) = (self.web.clone(), self.server.entry().url);
        let (message, link) = (message.to_owned(), link.clone());
        let bearer = bearer.map(|bearer| bearer.token.clone());
        tokio::task::spawn_blocking(move || {
            let (session, version) = match &link {
                Link::Stub => (None, None),
                Link::Through { session, version } => (session.as_deref(), Some(version.as_str())),
            };
            let with = With {
                bearer: bearer.as_ref(),
                session,
                version,
            };
            http::post(&web, &url, &message, &with)
        })
        .await?
    }

    /// Ends the session upstream, as the agent hung up: best effort, on
    /// the blocking pool, waited for by no one.
    fn hang_up(&self) {
        let Link::Through {
            session: Some(session),
            version,
        } = self.link.borrow().clone()
        else {
            return;
        };
        let (web, url) = (self.web.clone(), self.server.entry().url);
        let bearer = self.server.current().ok().map(|bearer| bearer.token);
        tokio::task::spawn_blocking(move || {
            let with = With {
                bearer: bearer.as_ref(),
                session: Some(&session),
                version: Some(&version),
            };
            http::end(&web, &url, &with);
        });
    }

    /// Answers each of `waits` the error `message`, if any waits.
    fn fail(&self, waits: &Waits, code: i64, message: &str) {
        if let Some(failed) = waits.failed(code, message) {
            self.say(&failed);
        }
    }

    /// Says `message` to the agent.
    fn say(&self, message: &Value) {
        self.tell(&message.to_string());
    }

    /// Says `line`, one message, to the agent.
    fn tell(&self, line: &str) {
        let _ = self.to_agent.send(line.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::mcp::oauth::Challenge;

    const WHY: &str = "slack is not connected.";

    fn through() -> Link {
        Link::Through {
            session: Some("s".to_owned()),
            version: "2025-06-18".to_owned(),
        }
    }

    fn routed(message: &Value, link: &Link) -> Route {
        route(&Said::read(message), link, "slack", WHY)
    }

    #[test]
    fn what_the_agent_said_is_read_once() {
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18" } });
        let call = json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/call" });
        let notified = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let response = json!({ "jsonrpc": "2.0", "id": 4, "result": {} });

        assert_eq!(
            Said::read(&hello),
            Said::Hello {
                id: &json!(1),
                version: Some("2025-06-18"),
            }
        );
        assert_eq!(
            Said::read(&call),
            Said::Request {
                id: &json!("a"),
                method: "tools/call",
            }
        );
        assert_eq!(Said::read(&notified), Said::Other);
        assert_eq!(Said::read(&response), Said::Other);
    }

    #[test]
    fn every_message_passes_through_a_session() {
        for message in [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            json!({ "jsonrpc": "2.0", "method": "notifications/cancelled" }),
            json!({ "jsonrpc": "2.0", "id": 4, "result": {} }),
        ] {
            assert_eq!(routed(&message, &through()), Route::Pass);
        }
    }

    #[test]
    fn a_stub_answers_in_the_servers_place_and_says_why() {
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18" } });
        let Route::Answer(hello) = routed(&hello, &Link::Stub) else {
            panic!("the stub does not answer initialize");
        };
        assert_eq!(hello["id"], 1);
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            hello["result"]["capabilities"]["tools"]["listChanged"],
            true
        );
        assert_eq!(hello["result"]["serverInfo"]["name"], "slack");
        assert_eq!(hello["result"]["instructions"], WHY);

        let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        assert_eq!(
            routed(&list, &Link::Stub),
            Route::Answer(json!({ "jsonrpc": "2.0", "id": 2, "result": { "tools": [] } }))
        );

        let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call" });
        let Route::Answer(refused) = routed(&call, &Link::Stub) else {
            panic!("the stub does not answer a call");
        };
        assert_eq!(refused["error"]["message"], WHY);

        let notified = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(routed(&notified, &Link::Stub), Route::Drop);
    }

    #[test]
    fn a_stub_answers_each_request_of_a_batch() {
        let batch = json!([
            { "jsonrpc": "2.0", "id": 1, "method": "tools/list" },
            { "jsonrpc": "2.0", "method": "notifications/cancelled" },
            { "jsonrpc": "2.0", "id": "b", "method": "tools/call" },
            { "jsonrpc": "2.0", "id": 9, "result": {} },
        ]);
        let notified = json!([{ "jsonrpc": "2.0", "method": "notifications/cancelled" }]);

        assert_eq!(
            Said::read(&batch),
            Said::Batch {
                ids: vec![&json!(1), &json!("b")]
            }
        );
        let Route::Answer(Value::Array(answers)) = routed(&batch, &Link::Stub) else {
            panic!("the stub does not answer the batch");
        };
        assert_eq!(answers.len(), 2);
        assert_eq!(
            (&answers[0]["id"], &answers[1]["id"]),
            (&json!(1), &json!("b"))
        );
        assert!(
            answers
                .iter()
                .all(|answer| answer["error"]["message"] == WHY)
        );
        assert_eq!(routed(&notified, &Link::Stub), Route::Drop);
        assert_eq!(routed(&batch, &through()), Route::Pass);
    }

    #[test]
    fn what_waits_on_a_batch_is_answered_by_any_of_its_answers() {
        let mut waits = Waits::Batch(vec![json!(1), json!(2)]);

        assert_eq!(
            waits.came(r#"[{"jsonrpc":"2.0","id":2,"result":{}}]"#),
            Came::Answer
        );
        assert_eq!(
            waits.came(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#),
            Came::Answer
        );
        assert_eq!(
            waits.came(r#"{"jsonrpc":"2.0","id":3,"result":{}}"#),
            Came::Unasked
        );
        assert_eq!(Waits::Batch(Vec::new()).failed(INTERNAL_ERROR, "x"), None);
        assert_eq!(Waits::Nothing.failed(INTERNAL_ERROR, "x"), None);
    }

    #[test]
    fn only_an_answer_to_what_waits_and_the_servers_own_messages_are_for_the_agent() {
        let unasked = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"no"}}"#;
        let notified = r#"{"jsonrpc":"2.0","method":"notifications/message","params":{}}"#;
        let asked = r#"{"jsonrpc":"2.0","id":1,"method":"roots/list"}"#;
        let mut one = Waits::One(json!(1));

        assert_eq!(Waits::Nothing.came(unasked), Came::Unasked);
        assert_eq!(one.came(unasked), Came::Unasked);
        assert_eq!(Waits::Nothing.came(notified), Came::Own);
        assert_eq!(one.came(asked), Came::Own);
        assert_eq!(
            one.came(&format!("[{unasked},{notified}]")),
            Came::Own,
            "a batch passes for the message in it that does"
        );
        assert_eq!(one.came("no JSON"), Came::Own);
    }

    #[test]
    fn how_a_server_refused_is_told_with_what_it_said() {
        let failed = |said: &str| Reply::Failed {
            status: 400,
            said: said.to_owned(),
        };

        assert_eq!(
            told(&failed("App is not enabled.")),
            "answered 400: App is not enabled."
        );
        assert_eq!(told(&failed("")), "answered 400");
    }

    #[test]
    fn each_cure_is_tried_once_for_a_message() {
        let fresh = Tried::default();
        let refused = Reply::Unauthorized(Challenge::default());

        assert_eq!(next(&Reply::Taken, fresh), Next::Deliver);
        assert_eq!(next(&refused, fresh), Next::Renew);
        assert_eq!(next(&Reply::SessionGone, fresh), Next::Reopen);
        let renewed = Tried {
            renewed: true,
            ..fresh
        };
        assert!(matches!(next(&refused, renewed), Next::Fail { .. }));
        assert_eq!(next(&Reply::SessionGone, renewed), Next::Reopen);
        let reopened = Tried {
            reopened: true,
            ..fresh
        };
        assert!(matches!(
            next(&Reply::SessionGone, reopened),
            Next::Fail { .. }
        ));
        assert_eq!(next(&refused, reopened), Next::Renew);
        let failed = Reply::Failed {
            status: 500,
            said: "boom".to_owned(),
        };
        assert_eq!(
            next(&failed, fresh),
            Next::Fail {
                code: INTERNAL_ERROR,
                message: "The server answered 500: boom".to_owned(),
            }
        );
    }
}
