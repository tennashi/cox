//! The fake provider the tests run in-process: an OAuth authorization
//! server and an MCP server over Streamable HTTP, on a port of this Mac
//! (hyper, plain HTTP), as strict as the real ones where it matters.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper::header::{self, HeaderMap};
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{Value, json};
use sha2::Digest as _;

/// The scopes the provider offers, and gives with every token.
const SCOPES: [&str; 2] = ["echo:read", "echo:write"];

/// One fake provider. Dropped, it stops.
pub struct Provider {
    /// Its MCP endpoint, for a test's `mcp.json`.
    pub url: url::Url,
    state: Arc<Mutex<State>>,
    /// Stops the provider's thread when dropped.
    _stop: tokio::sync::oneshot::Sender<()>,
}

/// How a provider behaves, each as a real one was seen to.
#[derive(Clone, Copy, Debug, Default)]
pub struct Like {
    /// How the token endpoint says no.
    pub refuses: Refuses,
    /// What renews an access token.
    pub renews: Renews,
    /// How long an access token lasts, in seconds, as the provider says.
    pub expires_in: Option<u64>,
    /// Says nothing of authorizing, and takes every message with no
    /// token: an open server.
    pub open: bool,
    /// How it answers `tools/call`.
    pub answers: Answers,
    /// Answers `notifications/roots/list_changed` with 200 and an error
    /// of no id, as Slack.
    pub answers_roots_changed: bool,
    /// Where its metadata says the browser authorizes, in place of its
    /// own `/authorize`.
    pub authorizes_at: Option<&'static str>,
    /// Where its metadata says tokens are given, in place of its own
    /// `/token`.
    pub gives_tokens_at: Option<&'static str>,
    /// Whether a client may register itself.
    pub registers: Registers,
}

/// Whether a provider lets a client register itself (RFC 7591), and as
/// what.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Registers {
    /// Its metadata names no place to register: the human registers a
    /// client by hand, as with Slack.
    #[default]
    Nowhere,
    /// A public client, proven by PKCE alone.
    Public,
    /// Only a client with a secret, sent with the form.
    WithSecret,
    /// Its metadata names a place, which says no.
    Refusing,
    /// Its metadata names a place, which is busy for now, with a 429.
    Busy,
    /// A client with a secret, whose answer does not say how the secret
    /// is sent, where the metadata takes a public client too.
    SecretUnsaid,
}

/// How a provider answers a call of its tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Answers {
    /// With one JSON body.
    #[default]
    AsJson,
    /// As a stream of events, with a notification before the result.
    AsStream,
    /// As a stream of events that has the result twice.
    Twice,
}

/// How a provider's token endpoint says no.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refuses {
    /// With a 4xx and `error`, as RFC 6749 says.
    #[default]
    AsTheStandard,
    /// With 200 and `"ok": false`, as Slack.
    AsSlack,
}

/// What a provider gives to renew an access token with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renews {
    /// A refresh token that works again and again.
    #[default]
    WithOneToken,
    /// A refresh token revoked once used, a new one given with each
    /// renewal, so a second renewal with the same one fails for good:
    /// what catches two owners.
    Rotating,
    /// None, as a Slack app without token rotation.
    Never,
}

/// What the provider holds, which its thread and the test both reach.
struct State {
    like: Like,
    /// The provider's own address, with no path.
    origin: String,
    /// The client it knows.
    id: String,
    secret: String,
    /// The clients that registered themselves, by their ids.
    registered: HashMap<String, Client>,
    /// How many clients it registered, which numbers them.
    registrations: usize,
    /// How many registrations were asked for, whatever they were
    /// answered.
    registrations_asked: usize,
    /// How long the next registration takes to be answered.
    registration_takes: Duration,
    /// The codes given and not yet exchanged.
    codes: HashMap<String, Consented>,
    /// The access tokens that still work.
    access: HashSet<String>,
    /// The refresh tokens that still work.
    refresh: HashSet<String>,
    /// How many tokens it made, which numbers them.
    made: usize,
    renewals: usize,
    /// How many renewals were asked for, whatever they were answered.
    renewals_asked: usize,
    /// How long the token endpoint takes to answer a renewal.
    renewal_takes: Duration,
    /// Whether it answers a renewal that it is busy, for now.
    renewals_busy: bool,
    /// How many `initialize` it is still to answer that it is down.
    sessions_refused: usize,
    /// What it says as it answers every `initialize` a 400, if it does.
    sessions_barred: Option<String>,
    /// How long it takes to answer an `initialize`.
    sessions_take: Duration,
    /// How many `initialize` it was asked, answered yet or not.
    sessions_asked: usize,
    /// How often it was told that a session is open.
    told_open: usize,
    /// The MCP sessions it has not forgotten.
    sessions: HashSet<String>,
    /// How many sessions it opened, which numbers them.
    opened: usize,
}

/// A client that registered itself.
struct Client {
    /// Its secret, unless it is public.
    secret: Option<String>,
    /// Where it said it is sent back.
    redirects: Vec<String>,
}

/// What a code was given for, which its exchange must match.
struct Consented {
    /// The client the human consented to.
    client: String,
    challenge: String,
    redirect: String,
}

/// What the provider answers: a status, and JSON.
type Answer = (StatusCode, Value);

impl Provider {
    /// Starts one that knows the client `id` with `secret`, serving the
    /// metadata, `/token`, which checks the PKCE verifier, the redirect
    /// and the secret, and `/mcp`, which wants a token that works and the
    /// id of its session, and has one tool, `echo`.
    ///
    /// # Panics
    ///
    /// If it cannot listen, which fails the test.
    #[must_use]
    pub fn start(like: Like, id: &str, secret: &str) -> Self {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let state = Arc::new(Mutex::new(State {
            like,
            origin: origin.clone(),
            id: id.to_owned(),
            secret: secret.to_owned(),
            registered: HashMap::new(),
            registrations: 0,
            registrations_asked: 0,
            registration_takes: Duration::ZERO,
            codes: HashMap::new(),
            access: HashSet::new(),
            refresh: HashSet::new(),
            made: 0,
            renewals: 0,
            renewals_asked: 0,
            renewal_takes: Duration::ZERO,
            renewals_busy: false,
            sessions_refused: 0,
            sessions_barred: None,
            sessions_take: Duration::ZERO,
            sessions_asked: 0,
            told_open: 0,
            sessions: HashSet::new(),
            opened: 0,
        }));
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let served = Arc::clone(&state);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                tokio::select! {
                    () = serve(listener, served) => {}
                    _ = stopped => {}
                }
            });
        });
        Self {
            url: url::Url::parse(&format!("{origin}/mcp")).unwrap(),
            state,
            _stop: stop,
        }
    }

    /// Plays the human's browser: opens `authorize`, consents, and
    /// answers the address it was redirected to, for the test to GET (the
    /// listener's road) or to paste (the other).
    ///
    /// # Panics
    ///
    /// If `authorize` is not what a client is to ask, which fails the
    /// test.
    #[must_use]
    pub fn consent(&self, authorize: &str) -> String {
        let (mut redirect, asked) = self.asked(authorize);
        let mut state = self.state();
        state.made += 1;
        let code = format!("code-{}", state.made);
        state.codes.insert(
            code.clone(),
            Consented {
                client: asked["client_id"].clone(),
                challenge: asked["code_challenge"].clone(),
                redirect: asked["redirect_uri"].clone(),
            },
        );
        redirect
            .query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("state", &asked["state"]);
        redirect.into()
    }

    /// Plays the human's browser as [`Provider::consent`] does, the human
    /// saying no.
    ///
    /// # Panics
    ///
    /// If `authorize` is not what a client is to ask, which fails the
    /// test.
    #[must_use]
    pub fn deny(&self, authorize: &str) -> String {
        let (mut redirect, asked) = self.asked(authorize);
        redirect
            .query_pairs_mut()
            .append_pair("error", "access_denied")
            .append_pair("state", &asked["state"]);
        redirect.into()
    }

    /// What `authorize` asks, checked as a provider checks it, and where
    /// it asks to be sent back.
    fn asked(&self, authorize: &str) -> (url::Url, HashMap<String, String>) {
        let authorize = url::Url::parse(authorize).unwrap();
        let asked: HashMap<String, String> = authorize.query_pairs().into_owned().collect();
        let state = self.state();
        assert_eq!(authorize.path(), "/authorize");
        assert_eq!(asked["response_type"], "code");
        match state.registered.get(&asked["client_id"]) {
            Some(client) => assert!(
                client.redirects.contains(&asked["redirect_uri"]),
                "the client registered no such redirect"
            ),
            None => assert_eq!(asked["client_id"], state.id),
        }
        assert_eq!(asked["code_challenge_method"], "S256");
        assert_eq!(asked["resource"], format!("{}/mcp", state.origin));
        assert_ne!(asked["state"], "");
        assert_ne!(asked["code_challenge"], "");
        (url::Url::parse(&asked["redirect_uri"]).unwrap(), asked)
    }

    /// Ends every access token now, so the next message is refused.
    pub fn expire_access(&self) {
        self.state().access.clear();
    }

    /// Ends every token now, the refresh tokens too, so the next renewal
    /// is refused for good.
    pub fn revoke(&self) {
        let mut state = self.state();
        state.access.clear();
        state.refresh.clear();
    }

    /// Forgets every session, so the next message is answered 404.
    pub fn forget_sessions(&self) {
        self.state().sessions.clear();
    }

    /// Has the token endpoint take `takes` to answer each renewal.
    pub fn slow_renewals(&self, takes: Duration) {
        self.state().renewal_takes = takes;
    }

    /// Has the token endpoint answer each renewal that it is busy, as a
    /// 503, or answer them again.
    pub fn busy_renewals(&self, busy: bool) {
        self.state().renewals_busy = busy;
    }

    /// Has the MCP server answer the next `count` `initialize` with a
    /// 503, as a server that is down.
    pub fn refuse_sessions(&self, count: usize) {
        self.state().sessions_refused = count;
    }

    /// Has the MCP server answer every `initialize` with a 400 whose
    /// JSON-RPC error says `why`, as a server the app is not enabled
    /// for; or, with `None`, open sessions again.
    pub fn bar_sessions(&self, why: Option<&str>) {
        self.state().sessions_barred = why.map(str::to_owned);
    }

    /// Has the MCP server take `take` to answer each `initialize`.
    pub fn slow_sessions(&self, take: Duration) {
        self.state().sessions_take = take;
    }

    /// How many `initialize` the MCP server was asked, as each comes,
    /// before it answers.
    #[must_use]
    pub fn sessions_asked(&self) -> usize {
        self.state().sessions_asked
    }

    /// How often the MCP server was sent `notifications/initialized`,
    /// whatever it answered.
    #[must_use]
    pub fn told_open(&self) -> usize {
        self.state().told_open
    }

    /// How many renewals the token endpoint was asked for, as each comes,
    /// before it answers.
    #[must_use]
    pub fn renewals_asked(&self) -> usize {
        self.state().renewals_asked
    }

    /// How often the token endpoint renewed.
    #[must_use]
    pub fn renewals(&self) -> usize {
        self.state().renewals
    }

    /// How many clients registered themselves.
    #[must_use]
    pub fn registrations(&self) -> usize {
        self.state().registrations
    }

    /// How many registrations were asked for, answered yet or not.
    #[must_use]
    pub fn registrations_asked(&self) -> usize {
        self.state().registrations_asked
    }

    /// Has the next registration take `takes` to be answered; those
    /// after it are answered at once.
    pub fn register_next_in(&self, takes: Duration) {
        self.state().registration_takes = takes;
    }

    /// Registers clients as `registers` says from now on, in its
    /// metadata too.
    pub fn register_as(&self, registers: Registers) {
        self.state().like.registers = registers;
    }

    /// Forgets every client that registered itself, as a provider that
    /// lost them: each is refused as no client from now on.
    pub fn forget_clients(&self) {
        self.state().registered.clear();
    }

    /// How many sessions were opened.
    #[must_use]
    pub fn sessions(&self) -> usize {
        self.state().opened
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers each connection of `listener` from `state`.
async fn serve(listener: tokio::net::TcpListener, state: Arc<Mutex<State>>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let state = Arc::clone(&state);
                async move { Ok::<_, Infallible>(answer(&state, request).await) }
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await;
        });
    }
}

/// The version of MCP the provider speaks.
const VERSION: &str = "2025-06-18";

/// What the provider answers: the body is whole when it is sent.
type Answered = Response<Full<Bytes>>;

/// Answers one request.
async fn answer(state: &Mutex<State>, request: Request<Incoming>) -> Answered {
    let (parts, body) = request.into_parts();
    let body = body
        .collect()
        .await
        .map_or_default(http_body_util::Collected::to_bytes);
    let renews = parts.uri.path() == "/token"
        && url::form_urlencoded::parse(&body)
            .any(|(key, value)| key == "grant_type" && value == "refresh_token");
    if renews {
        let takes = {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            state.renewals_asked += 1;
            state.renewal_takes
        };
        tokio::time::sleep(takes).await;
    }
    let message = serde_json::from_slice::<Value>(&body).unwrap_or_default();
    match message["method"].as_str() {
        Some("initialize") => {
            let take = {
                let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
                state.sessions_asked += 1;
                state.sessions_take
            };
            tokio::time::sleep(take).await;
        }
        Some("notifications/initialized") => {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            state.told_open += 1;
        }
        _ => {}
    }
    if parts.uri.path() == "/register" {
        let takes = {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            state.registrations_asked += 1;
            std::mem::take(&mut state.registration_takes)
        };
        tokio::time::sleep(takes).await;
    }
    let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
    let (status, said) = match (&parts.method, parts.uri.path()) {
        (&Method::GET, path) if path.starts_with("/.well-known/") => state.metadata(path),
        (&Method::POST, "/token") => state.token(&parts.headers, &body),
        (&Method::POST, "/register") => state.register(&parts.headers, &body),
        (&Method::POST, "/mcp") => return state.mcp(&parts.headers, &body),
        (&Method::DELETE, "/mcp") => {
            if let Some(session) = text(&parts.headers, "mcp-session-id") {
                state.sessions.remove(session);
            }
            (StatusCode::OK, json!({}))
        }
        _ => (StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
    };
    said_as(status, "application/json", said.to_string())
}

/// The answer `status` with `body`, of the type `kind`.
fn said_as(status: StatusCode, kind: &'static str, body: String) -> Answered {
    let mut response = Response::new(Full::new(Bytes::from(body)));
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, header::HeaderValue::from_static(kind));
    response
}

/// The header `name` of `headers`, as text.
fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// The JSON-RPC error `message` for the request `id`, with `status`.
fn failed(status: StatusCode, id: &Value, code: i64, message: &str) -> Answered {
    let error =
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
    said_as(status, "application/json", error.to_string())
}

/// How Slack answers a notification it does not take: 200, and an
/// error of no id.
fn unasked() -> Answered {
    let why = "Request ID must not be null";
    failed(StatusCode::OK, &Value::Null, -32600, why)
}

/// The answer of `messages` as a stream, each as its event.
fn streamed(messages: &[&Value]) -> Answered {
    let events = messages
        .iter()
        .map(|message| format!("event: message\ndata: {message}\n\n"));
    let stream = format!(": the stream opens\n\n{}", events.collect::<String>());
    said_as(StatusCode::OK, "text/event-stream", stream)
}

/// The answer to `batch` of a server that answers its first request
/// alone, and hangs up on the rest.
fn first_answered(batch: &[Value]) -> Answered {
    let id = batch.iter().find_map(|message| message.get("id"));
    let first = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
    said_as(StatusCode::OK, "application/json", first.to_string())
}

impl State {
    /// The MCP server's answer to the message `body`, sent with
    /// `headers`.
    fn mcp(&mut self, headers: &HeaderMap, body: &[u8]) -> Answered {
        let bearer = text(headers, "authorization").and_then(|sent| sent.strip_prefix("Bearer "));
        if !self.like.open && !bearer.is_some_and(|bearer| self.access.contains(bearer)) {
            let mut refused = failed(
                StatusCode::UNAUTHORIZED,
                &Value::Null,
                -32001,
                "missing_authorization_header",
            );
            let challenge = format!(
                "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\"",
                self.origin
            );
            if let Ok(challenge) = header::HeaderValue::from_str(&challenge) {
                refused
                    .headers_mut()
                    .insert(header::WWW_AUTHENTICATE, challenge);
            }
            return refused;
        }
        let accepts = text(headers, "accept").unwrap_or_default();
        if !(accepts.contains("application/json") && accepts.contains("text/event-stream")) {
            return failed(
                StatusCode::NOT_ACCEPTABLE,
                &Value::Null,
                -32600,
                "accept both",
            );
        }
        let Ok(message) = serde_json::from_slice::<Value>(body) else {
            return failed(StatusCode::BAD_REQUEST, &Value::Null, -32700, "no JSON");
        };
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let method = message.get("method").and_then(Value::as_str);
        let result = |result: Value| json!({ "jsonrpc": "2.0", "id": id, "result": result });
        if method == Some("initialize") {
            if let Some(refused) = self.session_refused(&id) {
                return refused;
            }
            self.opened += 1;
            let session = format!("session-{}", self.opened);
            let hello = result(json!({
                "protocolVersion": VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "fake", "version": "1" },
            }));
            let mut answered = said_as(StatusCode::OK, "application/json", hello.to_string());
            if let Ok(session) = header::HeaderValue::from_str(&session) {
                answered.headers_mut().insert("mcp-session-id", session);
            }
            self.sessions.insert(session);
            return answered;
        }
        let session = text(headers, "mcp-session-id");
        if !session.is_some_and(|session| self.sessions.contains(session)) {
            return failed(StatusCode::NOT_FOUND, &id, -32001, "Session not found");
        }
        if text(headers, "mcp-protocol-version") != Some(VERSION) {
            return failed(
                StatusCode::BAD_REQUEST,
                &id,
                -32600,
                "Unsupported protocol version",
            );
        }
        if self.like.answers_roots_changed && method == Some("notifications/roots/list_changed") {
            return unasked();
        }
        if let Some(batch) = message.as_array() {
            return first_answered(batch);
        }
        let (Some(method), false) = (method, id.is_null()) else {
            // A notification, or the client's response.
            return said_as(StatusCode::ACCEPTED, "application/json", String::new());
        };
        let said = match method {
            "ping" => result(json!({})),
            // A request taken and answered nothing, as a server may.
            "taken" => return said_as(StatusCode::ACCEPTED, "application/json", String::new()),
            "tools/list" => result(json!({ "tools": [{
                "name": "echo",
                "description": "Says what it is told.",
                "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } },
            }] })),
            "tools/call" => return self.echoes(&id, &message["params"]["arguments"]["text"]),
            _ => return failed(StatusCode::OK, &id, -32601, "Method not found"),
        };
        said_as(StatusCode::OK, "application/json", said.to_string())
    }

    /// The answer to the call `id` of the tool `echo` with `text`.
    fn echoes(&self, id: &Value, text: &Value) -> Answered {
        let echoed = json!({ "jsonrpc": "2.0", "id": id, "result": {
            "content": [{ "type": "text", "text": text }],
            "isError": false,
        } });
        match self.like.answers {
            Answers::AsJson => said_as(StatusCode::OK, "application/json", echoed.to_string()),
            Answers::AsStream => {
                let heard = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/message",
                    "params": { "level": "info", "data": "heard" },
                });
                streamed(&[&heard, &echoed])
            }
            Answers::Twice => streamed(&[&echoed, &echoed]),
        }
    }

    /// How the `initialize` of the request `id` is refused, if the
    /// provider opens no session now.
    fn session_refused(&mut self, id: &Value) -> Option<Answered> {
        if let Some(why) = &self.sessions_barred {
            return Some(failed(StatusCode::BAD_REQUEST, &Value::Null, -32600, why));
        }
        if self.sessions_refused > 0 {
            self.sessions_refused -= 1;
            return Some(failed(StatusCode::SERVICE_UNAVAILABLE, id, -32603, "down"));
        }
        None
    }

    /// The metadata at `path`, of the resource or of the authorization
    /// server, unless the provider says nothing of authorizing.
    fn metadata(&self, path: &str) -> Answer {
        let origin = &self.origin;
        let found = if self.like.open {
            None
        } else if path.starts_with("/.well-known/oauth-protected-resource") {
            Some(json!({
                "resource": format!("{origin}/mcp"),
                "authorization_servers": [origin],
                "scopes_supported": SCOPES,
            }))
        } else if path == "/.well-known/oauth-authorization-server" {
            let (authorize, token) = (self.like.authorizes_at, self.like.gives_tokens_at);
            let takes: &[&str] = match self.like.registers {
                Registers::Public | Registers::SecretUnsaid => &["none", "client_secret_post"],
                _ => &["client_secret_post"],
            };
            let mut metadata = json!({
                "issuer": origin,
                "authorization_endpoint": authorize
                    .map_or_else(|| format!("{origin}/authorize"), str::to_owned),
                "token_endpoint": token.map_or_else(|| format!("{origin}/token"), str::to_owned),
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "token_endpoint_auth_methods_supported": takes,
                "code_challenge_methods_supported": ["S256"],
            });
            if self.like.registers != Registers::Nowhere {
                metadata["registration_endpoint"] = json!(format!("{origin}/register"));
            }
            Some(metadata)
        } else {
            None
        };
        found.map_or_else(
            || (StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
            |metadata| (StatusCode::OK, metadata),
        )
    }

    /// The registration endpoint's answer to `asked`, a client's
    /// metadata, sent with `headers`.
    fn register(&mut self, headers: &HeaderMap, asked: &[u8]) -> Answer {
        let json = headers
            .get(header::CONTENT_TYPE)
            .is_some_and(|kind| kind.as_bytes().starts_with(b"application/json"));
        let asked = serde_json::from_slice::<Value>(asked).unwrap_or(Value::Null);
        let redirects: Vec<String> = asked["redirect_uris"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|redirect| redirect.as_str().map(str::to_owned))
            .collect();
        if !json || redirects.is_empty() {
            let error = json!({ "error": "invalid_client_metadata" });
            return (StatusCode::BAD_REQUEST, error);
        }
        let method = match (
            self.like.registers,
            asked["token_endpoint_auth_method"].as_str(),
        ) {
            (Registers::Public, Some("none")) => "none",
            (Registers::Public | Registers::WithSecret, Some("client_secret_post")) => {
                "client_secret_post"
            }
            (Registers::SecretUnsaid, Some(_)) => "unsaid",
            (Registers::Nowhere, _) => return (StatusCode::NOT_FOUND, json!({})),
            (Registers::Busy, _) => {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    json!({ "error": "slow_down" }),
                );
            }
            _ => {
                let error = json!({
                    "error": "access_denied",
                    "error_description": "Only clients we know may register.",
                });
                return (StatusCode::FORBIDDEN, error);
            }
        };
        self.registrations += 1;
        let id = format!("registered-{}", self.registrations);
        let secret = (method != "none").then(|| format!("secret-of-{id}"));
        let mut answered = json!({ "client_id": id, "redirect_uris": redirects });
        if method != "unsaid" {
            answered["token_endpoint_auth_method"] = json!(method);
        }
        if let Some(secret) = &secret {
            answered["client_secret"] = json!(secret);
        }
        self.registered.insert(id, Client { secret, redirects });
        (StatusCode::CREATED, answered)
    }

    /// The token endpoint's answer to `form`, sent with `headers`.
    fn token(&mut self, headers: &HeaderMap, form: &[u8]) -> Answer {
        let form: HashMap<String, String> =
            url::form_urlencoded::parse(form).into_owned().collect();
        let of = |key: &str| form.get(key).map(String::as_str);
        if !headers.get(header::CONTENT_TYPE).is_some_and(|kind| {
            kind.as_bytes()
                .starts_with(b"application/x-www-form-urlencoded")
        }) {
            return self.refused(StatusCode::BAD_REQUEST, "invalid_request");
        }
        let known = match of("client_id").and_then(|id| self.registered.get(id)) {
            Some(client) => of("client_secret") == client.secret.as_deref(),
            None => of("client_id") == Some(&self.id) && of("client_secret") == Some(&self.secret),
        };
        if !known {
            return self.refused(StatusCode::UNAUTHORIZED, "invalid_client");
        }
        if of("resource") != Some(&format!("{}/mcp", self.origin)) {
            return self.refused(StatusCode::BAD_REQUEST, "invalid_target");
        }
        match of("grant_type") {
            Some("authorization_code") => {
                let consented = of("code").and_then(|code| self.codes.remove(code));
                let proven = consented.is_some_and(|consented| {
                    let verifier = of("code_verifier").unwrap_or_default();
                    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
                        .encode(sha2::Sha256::digest(verifier.as_bytes()));
                    challenge == consented.challenge
                        && of("client_id") == Some(&consented.client)
                        && of("redirect_uri") == Some(&consented.redirect)
                });
                if !proven {
                    return self.refused(StatusCode::BAD_REQUEST, "invalid_grant");
                }
                self.made += 1;
                let refresh = format!("refresh-{}", self.made);
                self.give(refresh)
            }
            Some("refresh_token") => {
                if self.renewals_busy {
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        json!({ "error": "temporarily_unavailable" }),
                    );
                }
                let refresh = of("refresh_token").unwrap_or_default().to_owned();
                if !self.refresh.contains(&refresh) {
                    return self.refused(StatusCode::BAD_REQUEST, "invalid_grant");
                }
                self.renewals += 1;
                if self.like.renews == Renews::Rotating {
                    self.refresh.remove(&refresh);
                    self.made += 1;
                    self.give(format!("refresh-{}", self.made))
                } else {
                    self.give(refresh)
                }
            }
            _ => self.refused(StatusCode::BAD_REQUEST, "unsupported_grant_type"),
        }
    }

    /// The answer that gives a new access token, with `refresh` to renew
    /// it, unless the provider's tokens last.
    fn give(&mut self, refresh: String) -> Answer {
        self.made += 1;
        let access = format!("access-{}", self.made);
        self.access.insert(access.clone());
        let mut tokens = json!({
            "access_token": access,
            "token_type": "Bearer",
            "scope": SCOPES.join(" "),
        });
        if self.like.renews != Renews::Never {
            tokens["refresh_token"] = json!(refresh);
            self.refresh.insert(refresh);
        }
        if let Some(seconds) = self.like.expires_in {
            tokens["expires_in"] = json!(seconds);
        }
        if self.like.refuses == Refuses::AsSlack {
            tokens["ok"] = json!(true);
        }
        (StatusCode::OK, tokens)
    }

    /// The token endpoint's refusal, as the standard says it, with
    /// `status`, or as Slack does.
    fn refused(&self, status: StatusCode, error: &str) -> Answer {
        if self.like.refuses == Refuses::AsSlack {
            (StatusCode::OK, json!({ "ok": false, "error": error }))
        } else {
            (status, json!({ "error": error }))
        }
    }
}
