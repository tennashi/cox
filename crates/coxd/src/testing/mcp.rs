//! The fake provider the tests run in-process: an OAuth authorization
//! server on a port of this Mac (hyper, plain HTTP), as strict as the
//! real ones where it matters.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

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
    /// Says nothing of authorizing: an open server.
    pub open: bool,
    /// Where its metadata says the browser authorizes, in place of its
    /// own `/authorize`.
    pub authorizes_at: Option<&'static str>,
    /// Where its metadata says tokens are given, in place of its own
    /// `/token`.
    pub gives_tokens_at: Option<&'static str>,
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
    /// The codes given and not yet exchanged.
    codes: HashMap<String, Consented>,
    /// The access tokens that still work.
    access: HashSet<String>,
    /// The refresh tokens that still work.
    refresh: HashSet<String>,
    /// How many tokens it made, which numbers them.
    made: usize,
    renewals: usize,
}

/// What a code was given for, which its exchange must match.
struct Consented {
    challenge: String,
    redirect: String,
}

/// What the provider answers: a status, and JSON.
type Answer = (StatusCode, Value);

impl Provider {
    /// Starts one that knows the client `id` with `secret`, serving the
    /// metadata and `/token`, which checks the PKCE verifier, the
    /// redirect and the secret.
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
            codes: HashMap::new(),
            access: HashSet::new(),
            refresh: HashSet::new(),
            made: 0,
            renewals: 0,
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
        assert_eq!(asked["client_id"], state.id);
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

    /// How often the token endpoint renewed.
    #[must_use]
    pub fn renewals(&self) -> usize {
        self.state().renewals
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

/// Answers one request.
async fn answer(state: &Mutex<State>, request: Request<Incoming>) -> Response<Full<Bytes>> {
    let (parts, body) = request.into_parts();
    let body = body
        .collect()
        .await
        .map_or_default(http_body_util::Collected::to_bytes);
    let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
    let (status, said) = match (&parts.method, parts.uri.path()) {
        (&Method::GET, path) if path.starts_with("/.well-known/") => state.metadata(path),
        (&Method::POST, "/token") => state.token(&parts.headers, &body),
        _ => (StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
    };
    let mut response = Response::new(Full::new(Bytes::from(said.to_string())));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json"),
    );
    response
}

impl State {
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
            Some(json!({
                "issuer": origin,
                "authorization_endpoint": authorize
                    .map_or_else(|| format!("{origin}/authorize"), str::to_owned),
                "token_endpoint": token.map_or_else(|| format!("{origin}/token"), str::to_owned),
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "token_endpoint_auth_methods_supported": ["client_secret_post"],
                "code_challenge_methods_supported": ["S256"],
            }))
        } else {
            None
        };
        found.map_or_else(
            || (StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
            |metadata| (StatusCode::OK, metadata),
        )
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
        if of("client_id") != Some(&self.id) || of("client_secret") != Some(&self.secret) {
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
