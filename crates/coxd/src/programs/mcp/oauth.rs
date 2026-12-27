//! OAuth 2.1 as MCP asks it of a client: what is worked out is pure; what
//! is fetched goes through [`Web`], blocking, called from the hub's
//! blocking pool. Knows nothing of files, sockets or the hub.

use anyhow::{Context as _, bail};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SecureRandom as _;
use serde_json::Value;
use sha2::Digest as _;

use super::http::{Web, origin};
use super::listing::{Secret, kept_from_others};

/// What a server's metadata says of where to authorize.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// The resource the tokens are for (RFC 8707): the server's own name
    /// for itself, or else its URL.
    pub resource: String,
    /// Where the human's browser goes to consent.
    pub authorize: url::Url,
    /// Where a code, or a refresh token, is traded for tokens.
    pub token: url::Url,
    /// How the client proves itself at `token`, chosen from what the
    /// server takes and whether the client has a secret.
    pub proof: Proof,
    /// The scopes the server offers.
    pub scopes: Vec<String>,
}

/// How the client proves itself at the token endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Proof {
    /// `client_secret_post`, as Slack takes.
    Post,
    /// `client_secret_basic`.
    Basic,
    /// `none`: a public client, proven by PKCE alone.
    None,
}

/// What a server said with a 401: its `WWW-Authenticate`, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Challenge {
    /// Where its protected resource metadata is, when it says.
    pub resource_metadata: Option<url::Url>,
}

impl Challenge {
    /// What `header`, a `WWW-Authenticate`, says.
    #[must_use]
    pub fn parse(header: &str) -> Self {
        let resource_metadata = header
            .split_once("resource_metadata=")
            .map(|(_, rest)| rest.trim_start_matches('"'))
            .map(|rest| rest.split(['"', ',', ' ']).next().unwrap_or(rest))
            .and_then(|address| url::Url::parse(address).ok());
        Self { resource_metadata }
    }
}

/// Who Cox is to an authorization server: the client the human
/// registered there, or the one Cox registered itself as.
#[derive(Clone, Copy, Debug)]
pub struct Who<'a> {
    /// The client's id.
    pub id: &'a str,
    /// Its secret, when it is confidential.
    pub secret: Option<&'a Secret>,
}

/// What a server's metadata says of authorizing, before it is known who
/// asks: which client, proven how, is the caller's to say (see
/// [`Discovered::proven`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovered {
    resource: String,
    authorize: url::Url,
    token: url::Url,
    /// Where a client registers itself (RFC 7591), when the server lets
    /// one.
    pub registers: Option<url::Url>,
    /// The ways the token endpoint says a client proves itself.
    takes: Vec<String>,
    scopes: Vec<String>,
}

impl Discovered {
    /// How a client the human registered proves itself: with its secret
    /// as the server takes one, if it has one.
    #[must_use]
    pub fn proof(&self, has_secret: bool) -> Proof {
        let takes = |method: &str| self.takes.iter().any(|taken| taken == method);
        if !has_secret {
            Proof::None
        } else if takes("client_secret_post") {
            Proof::Post
        } else if self.takes.is_empty() || takes("client_secret_basic") {
            // What RFC 8414 says a server that names none takes.
            Proof::Basic
        } else {
            Proof::Post
        }
    }

    /// Where a client that proves itself as `proof` says authorizes.
    #[must_use]
    pub fn proven(self, proof: Proof) -> Endpoints {
        Endpoints {
            resource: self.resource,
            authorize: self.authorize,
            token: self.token,
            proof,
            scopes: self.scopes,
        }
    }
}

/// Finds where to authorize for the server at `url`: its protected
/// resource metadata (RFC 9728), at `challenge`'s address or the
/// well-known ones, then its first authorization server's metadata (RFC
/// 8414, then `OpenID`'s), refusing one that does not take S256. A server
/// with no protected resource metadata is taken to authorize at its own
/// origin, as MCP servers did before they had any.
///
/// What the server and its metadata name is not trusted: each address
/// taken from them, where the metadata is, the authorization server, and
/// where it authorizes and gives tokens, is `https`, or `http` to this
/// Mac (see [`named`]). It need not be the server's own host, nor need
/// the resource the metadata names be the server's address: Slack's
/// endpoints are on `slack.com`, and its resource is the origin of its
/// server. Where it registers clients is taken on the same terms, or
/// not at all: a server whose client the human wrote needs none.
///
/// # Errors
///
/// When no authorization server's metadata is found, it lacks what an
/// authorization needs, or it names an address a secret is not sent to,
/// in words that name the host asked, never the whole address.
pub fn discover(
    web: &Web,
    url: &url::Url,
    challenge: Option<&Challenge>,
) -> anyhow::Result<Discovered> {
    if let Some(metadata) = challenge.and_then(|challenge| challenge.resource_metadata.as_ref()) {
        named(metadata.clone(), "its metadata")?;
    }
    let resource = resource_candidates(url, challenge)
        .iter()
        .find_map(|candidate| metadata(web, candidate));
    let text = |metadata: &Value, key: &str| metadata.get(key)?.as_str().map(str::to_owned);
    let texts = |metadata: &Value, key: &str| -> Vec<String> {
        let listed = metadata.get(key).and_then(Value::as_array);
        listed
            .into_iter()
            .flatten()
            .filter_map(|text| text.as_str().map(str::to_owned))
            .collect()
    };
    let issuer = resource
        .as_ref()
        .and_then(|resource| texts(resource, "authorization_servers").into_iter().next())
        .and_then(|issuer| url::Url::parse(&issuer).ok());
    let issuer = match issuer {
        Some(issuer) => named(issuer, "its authorization server")?,
        None => url
            .join("/")
            .context("the server's address has no origin")?,
    };
    let at = origin(&issuer);
    let candidates = server_candidates(&issuer);
    let Some(server) = candidates
        .iter()
        .find_map(|candidate| metadata(web, candidate))
    else {
        bail!(
            "{at} does not say how to authorize: nothing at {}",
            candidates
                .iter()
                .map(url::Url::path)
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    let endpoint = |key: &str| {
        let address = text(&server, key)
            .and_then(|address| url::Url::parse(&address).ok())
            .with_context(|| format!("{at} names no {key}"))?;
        named(address, key)
    };
    if !texts(&server, "code_challenge_methods_supported").contains(&"S256".to_owned()) {
        bail!("{at} does not take PKCE with S256, which Cox proves each authorization with");
    }
    Ok(Discovered {
        resource: resource
            .as_ref()
            .and_then(|resource| text(resource, "resource"))
            .unwrap_or_else(|| url.to_string()),
        authorize: endpoint("authorization_endpoint")?,
        token: endpoint("token_endpoint")?,
        registers: endpoint("registration_endpoint").ok(),
        takes: texts(&server, "token_endpoint_auth_methods_supported"),
        scopes: resource.map_or_default(|resource| texts(&resource, "scopes_supported")),
    })
}

/// The client Cox was registered as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    /// The id the server gave it.
    pub id: String,
    /// The secret the server gave it, if it gave one.
    pub secret: Option<Secret>,
    /// How it proves itself at the token endpoint.
    pub proof: Proof,
}

/// Why a server registered no client. Which it is decides what the human
/// is told to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Unregistered {
    /// The server said no: the human registers a client there by hand.
    Refused(String),
    /// It could not be asked, or failed on its side: to be tried again.
    ForNow(String),
}

/// Registers Cox as a client of the authorization server `found` is of
/// (RFC 7591), at `at`, its registration endpoint, to be sent back to
/// `redirect`, for `scopes` when the entry names some. A public client,
/// proven by PKCE alone, where the server takes one; else one with a
/// secret, as the server takes it.
///
/// # Errors
///
/// When the server registers none: see [`Unregistered`].
pub fn register(
    web: &Web,
    found: &Discovered,
    at: &url::Url,
    redirect: &url::Url,
    scopes: Option<&[String]>,
) -> Result<Registered, Unregistered> {
    let takes = |method: &str| found.takes.iter().any(|taken| taken == method);
    let method = if found.takes.is_empty() || takes("none") {
        "none"
    } else if takes("client_secret_post") {
        "client_secret_post"
    } else {
        "client_secret_basic"
    };
    let mut asked = serde_json::json!({
        "client_name": "Cox",
        "redirect_uris": [redirect.as_str()],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": method,
    });
    if let Some(scopes) = scopes {
        asked["scope"] = scopes.join(" ").into();
    }
    let (status, body) = web
        .post_json(at, &asked)
        .map_err(|error| Unregistered::ForNow(format!("{error:#}")))?;
    read_registered(status, &body, found)
}

/// Reads the answer of the registration endpoint of the server `found`
/// is of. A secret given with no word of how it is sent is sent as the
/// server takes one: unsent, it would prove nothing. Pure.
fn read_registered(
    status: u16,
    body: &str,
    found: &Discovered,
) -> Result<Registered, Unregistered> {
    let answer = serde_json::from_str::<Value>(body).unwrap_or(Value::Null);
    let text = |key: &str| answer.get(key).and_then(Value::as_str);
    if !(200..300).contains(&status) {
        let said = match (text("error"), text("error_description")) {
            (Some(error), Some(description)) => format!("{error} ({description})"),
            (Some(error), None) => error.to_owned(),
            (None, _) => format!("{status} and no reason"),
        };
        // Too early, too many or too slow is no word on who may
        // register: the same client is welcome later.
        let for_good = (400..500).contains(&status) && ![408, 425, 429].contains(&status);
        return Err(if for_good {
            Unregistered::Refused(format!("the provider registers no client: {said}"))
        } else {
            Unregistered::ForNow(format!("the provider answered {said}"))
        });
    }
    let Some(id) = text("client_id").filter(|id| !id.is_empty()) else {
        return Err(Unregistered::ForNow(
            "the provider answered no client id".to_owned(),
        ));
    };
    let secret = text("client_secret").filter(|secret| !secret.is_empty());
    let proof = match (secret, text("token_endpoint_auth_method")) {
        (None, _) | (Some(_), Some("none")) => Proof::None,
        (Some(_), Some("client_secret_post")) => Proof::Post,
        (Some(_), Some(_)) => Proof::Basic,
        (Some(_), None) => found.proof(true),
    };
    Ok(Registered {
        id: id.to_owned(),
        secret: secret.map(Secret::new),
        proof,
    })
}

/// `address`, which a server or its metadata names as `what`, if what
/// Cox sends there, a client's secret, a code or a token, is kept from
/// others on the way.
///
/// # Errors
///
/// When it is neither `https` nor `http` to this Mac, naming its host.
fn named(address: url::Url, what: &str) -> anyhow::Result<url::Url> {
    if !kept_from_others(&address) {
        bail!(
            "the server names {} as {what}, which is neither `https` nor on this Mac",
            origin(&address)
        );
    }
    Ok(address)
}

/// The metadata at `url`, if it answers some.
fn metadata(web: &Web, url: &url::Url) -> Option<Value> {
    match web.get_json(url) {
        Ok((200, metadata)) if metadata.is_object() => Some(metadata),
        Ok((status, _)) => {
            tracing::debug!("{} answered {status} and no metadata", origin(url));
            None
        }
        Err(error) => {
            tracing::debug!("no metadata: {error:#}");
            None
        }
    }
}

/// Where the protected resource metadata of the server at `url` may be:
/// where `challenge` says, then the well-known address of its path, then
/// that of its origin (RFC 9728, 3.1).
fn resource_candidates(url: &url::Url, challenge: Option<&Challenge>) -> Vec<url::Url> {
    let path = url.path().trim_end_matches('/');
    let well_known = [
        format!("/.well-known/oauth-protected-resource{path}"),
        "/.well-known/oauth-protected-resource".to_owned(),
    ];
    let mut candidates: Vec<url::Url> = challenge
        .and_then(|challenge| challenge.resource_metadata.clone())
        .into_iter()
        .chain(well_known.iter().filter_map(|path| url.join(path).ok()))
        .collect();
    candidates.dedup();
    candidates
}

/// Where the metadata of the authorization server `issuer` may be: RFC
/// 8414's well-known address, then `OpenID`'s, each with the issuer's
/// path after it, then `OpenID`'s after the path.
fn server_candidates(issuer: &url::Url) -> Vec<url::Url> {
    let path = issuer.path().trim_end_matches('/');
    let mut paths = vec![
        format!("/.well-known/oauth-authorization-server{path}"),
        format!("/.well-known/openid-configuration{path}"),
    ];
    if !path.is_empty() {
        paths.push(format!("{path}/.well-known/openid-configuration"));
    }
    paths
        .iter()
        .filter_map(|path| issuer.join(path).ok())
        .collect()
}

/// The proof of one authorization (RFC 7636): 32 random bytes, and their
/// SHA-256, both base64url. The verifier never leaves coxd but for the
/// token endpoint.
#[derive(Debug)]
pub struct Pkce {
    verifier: Secret,
    /// What the authorization server is shown first.
    pub challenge: String,
}

impl Pkce {
    /// A new proof, of the system's randomness.
    ///
    /// # Errors
    ///
    /// When the system gives no random bytes.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self::of(&random(32)?))
    }

    /// The proof whose verifier is `verifier`.
    fn of(verifier: &str) -> Self {
        Self {
            challenge: URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes())),
            verifier: Secret::new(verifier),
        }
    }
}

/// `bytes` random bytes, as base64url: a verifier, or a `state`.
///
/// # Errors
///
/// When the system gives no random bytes.
pub fn random(bytes: usize) -> anyhow::Result<String> {
    let mut random = vec![0; bytes];
    ring::rand::SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| anyhow::anyhow!("the system gives no random bytes"))?;
    Ok(URL_SAFE_NO_PAD.encode(random))
}

/// The address the human's browser opens to authorize the client `id`,
/// which is sent back to `redirect` with `state`, for `scopes`. Pure.
#[must_use]
pub fn authorize_url(
    endpoints: &Endpoints,
    id: &str,
    redirect: &url::Url,
    pkce: &Pkce,
    state: &str,
    scopes: &[String],
) -> url::Url {
    let mut url = endpoints.authorize.clone();
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", id)
            .append_pair("redirect_uri", redirect.as_str())
            .append_pair("state", state)
            .append_pair("code_challenge", &pkce.challenge)
            .append_pair("code_challenge_method", "S256");
        if !scopes.is_empty() {
            query.append_pair("scope", &scopes.join(" "));
        }
        query.append_pair(RESOURCE, &endpoints.resource);
    }
    url
}

/// The parameter that names the server the tokens are for (RFC 8707),
/// which MCP asks a client to send wherever it asks for a token.
const RESOURCE: &str = "resource";

/// What came back to the redirect: read from the whole address, or from
/// its path and query alone, as the listener hears it. The one reader
/// for both the listener and the human's paste.
#[derive(Debug, PartialEq, Eq)]
pub enum Callback {
    /// The code, and the `state` that says which authorization it is for.
    Code {
        /// What is traded for tokens.
        code: Secret,
        /// The `state` the authorization was started with.
        state: String,
    },
    /// The provider, or the human there, said no.
    Denied {
        /// The provider's word for why.
        error: String,
        /// Its sentence for why, when it gave one.
        description: Option<String>,
        /// The `state` the authorization was started with, when it came
        /// back.
        state: Option<String>,
    },
}

impl Callback {
    /// What `redirected` carries.
    ///
    /// # Errors
    ///
    /// When `redirected` is no address, or carries neither a code with
    /// its `state` nor an error, in the human's words.
    pub fn parse(redirected: &str) -> Result<Self, String> {
        let redirected = redirected.trim();
        let url = if redirected.starts_with('/') {
            url::Url::parse("http://localhost").and_then(|base| base.join(redirected))
        } else {
            url::Url::parse(redirected)
        };
        let url = url.map_err(|_| "That is not an address.".to_owned())?;
        let of = |key: &str| {
            url.query_pairs()
                .find(|(name, value)| name == key && !value.is_empty())
                .map(|(_, value)| value.into_owned())
        };
        match (of("code"), of("state"), of("error")) {
            (_, state, Some(error)) => Ok(Self::Denied {
                error,
                description: of("error_description"),
                state,
            }),
            (Some(code), Some(state), None) => Ok(Self::Code {
                code: Secret::new(code),
                state,
            }),
            _ => Err("That address carries no code of an authorization.".to_owned()),
        }
    }
}

/// What the token endpoint gave.
#[derive(Debug, PartialEq, Eq)]
pub struct Tokens {
    /// What is sent to the server with each message.
    pub access: Secret,
    /// What renews `access`, when the provider gave one.
    pub refresh: Option<Secret>,
    /// How many seconds the access token lasts, if it ends.
    pub expires_in: Option<u64>,
    /// What the tokens are for, when the provider said.
    pub scopes: Vec<String>,
}

/// Why the token endpoint gave none. Which it is decides whether the
/// tokens kept are kept on.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The provider said, in one of the words of [`FOR_GOOD`], that it
    /// refuses the code or the refresh token: the authorization is over,
    /// and the human connects again.
    ForGood(String),
    /// The provider said, in one of the words of [`NO_CLIENT`], that it
    /// refuses the client itself: the authorization is over, and a
    /// client Cox registered itself as is no client any more.
    NoClient(String),
    /// Anything else: it could not be asked, failed on its side, or
    /// answered what Cox does not know for a refusal for good, as a
    /// proxy's page. What is kept stays, to be tried again.
    ForNow(String),
}

/// Exchanges `code` for tokens at the token endpoint of `endpoints`,
/// proving it with `pkce`, as the client `who`, sent back to `redirect`.
///
/// # Errors
///
/// When the provider gives none: see [`Refused`].
pub fn exchange(
    web: &Web,
    endpoints: &Endpoints,
    who: Who<'_>,
    code: &Secret,
    pkce: &Pkce,
    redirect: &url::Url,
) -> Result<Tokens, Refused> {
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.expose()),
        ("redirect_uri", redirect.as_str()),
        ("code_verifier", pkce.verifier.expose()),
        (RESOURCE, endpoints.resource.as_str()),
    ];
    ask_for_tokens(web, &endpoints.token, endpoints.proof, who, &form)
}

/// Trades `refresh` for new tokens for `resource` at `token`, as the
/// client `who`, proven as `proof` says. The caller holds the server's
/// one renewal: a provider that rotates revokes `refresh` as it answers.
///
/// # Errors
///
/// When the provider gives none: see [`Refused`].
pub fn refresh(
    web: &Web,
    token: &url::Url,
    proof: Proof,
    who: Who<'_>,
    refresh: &Secret,
    resource: &str,
) -> Result<Tokens, Refused> {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.expose()),
        (RESOURCE, resource),
    ];
    ask_for_tokens(web, token, proof, who, &form)
}

/// POSTs `form` to the token endpoint `token` as the client `who`,
/// proven as `proof` says, and reads its answer.
fn ask_for_tokens(
    web: &Web,
    token: &url::Url,
    proof: Proof,
    who: Who<'_>,
    form: &[(&str, &str)],
) -> Result<Tokens, Refused> {
    let mut form = form.to_vec();
    let mut basic = None;
    match (proof, who.secret) {
        (Proof::Basic, Some(secret)) => basic = Some((who.id, secret)),
        (Proof::Post, Some(secret)) => {
            form.push(("client_id", who.id));
            form.push(("client_secret", secret.expose()));
        }
        (Proof::None, _) | (_, None) => form.push(("client_id", who.id)),
    }
    let (status, body) = web
        .post_form(token, basic, &form)
        .map_err(|error| Refused::ForNow(format!("{error:#}")))?;
    read_tokens(status, &body)
}

/// The errors of a token endpoint that say the authorization itself is
/// over (RFC 6749's, and Slack's own): the only answers that end one.
/// Tokens that last for days are not thrown away on an answer Cox does
/// not know.
const FOR_GOOD: [&str; 4] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_revoked",
    "token_expired",
];

/// The errors of a token endpoint that say it does not know the client,
/// or takes no such proof of it (RFC 6749's, and Slack's own).
const NO_CLIENT: [&str; 4] = [
    "invalid_client",
    "invalid_client_id",
    "bad_client_secret",
    "unauthorized_client",
];

/// Reads a token endpoint's answer, whatever its status: Slack answers
/// 200 with `"ok": false`, and its older answers hold the tokens under
/// `authed_user`. Pure; the only place that knows a provider's quirks.
fn read_tokens(status: u16, body: &str) -> Result<Tokens, Refused> {
    let Ok(answer) = serde_json::from_str::<Value>(body) else {
        return Err(Refused::ForNow(format!(
            "the token endpoint answered {status} and no JSON"
        )));
    };
    let error = answer.get("error").and_then(Value::as_str);
    let refused = error.is_some()
        || answer.get("ok") == Some(&Value::Bool(false))
        || !(200..300).contains(&status);
    if refused {
        let as_what = match error {
            Some(error) if FOR_GOOD.contains(&error) => Refused::ForGood,
            Some(error) if NO_CLIENT.contains(&error) => Refused::NoClient,
            _ => Refused::ForNow,
        };
        let error = error.map_or_else(|| format!("{status} and no reason"), str::to_owned);
        let said = match answer.get("error_description").and_then(Value::as_str) {
            Some(description) => format!("the provider refused: {error} ({description})"),
            None => format!("the provider refused: {error}"),
        };
        return Err(as_what(said));
    }
    let held = match answer.get("authed_user") {
        Some(user) if answer.get("access_token").is_none() => user,
        _ => &answer,
    };
    let text = |key: &str| held.get(key).and_then(Value::as_str).map(Secret::new);
    let Some(access) = text("access_token") else {
        return Err(Refused::ForNow(
            "the provider answered no access token".to_owned(),
        ));
    };
    let scopes = held.get("scope").and_then(Value::as_str).unwrap_or("");
    Ok(Tokens {
        access,
        refresh: text("refresh_token"),
        expires_in: held
            .get("expires_in")
            .and_then(Value::as_u64)
            .filter(|&seconds| seconds > 0),
        scopes: scopes
            .split([' ', ','])
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::mcp::{Like, Provider, Refuses, Registers, Renews};

    fn url(address: &str) -> url::Url {
        url::Url::parse(address).unwrap()
    }

    fn addresses(urls: &[url::Url]) -> Vec<&str> {
        urls.iter().map(url::Url::as_str).collect()
    }

    fn endpoints() -> Endpoints {
        Endpoints {
            resource: "https://mcp.example.com/mcp".to_owned(),
            authorize: url("https://example.com/oauth/authorize?team=T1"),
            token: url("https://example.com/oauth/token"),
            proof: Proof::Post,
            scopes: Vec::new(),
        }
    }

    #[test]
    fn the_challenge_is_the_hash_of_the_verifier() {
        // The example of RFC 7636, appendix B.
        let pkce = Pkce::of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");

        assert_eq!(
            pkce.challenge,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn each_proof_is_new_and_long_enough() {
        let (one, other) = (Pkce::new().unwrap(), Pkce::new().unwrap());

        assert_eq!(one.verifier.expose().len(), 43);
        assert_ne!(one.verifier, other.verifier);
    }

    #[test]
    fn the_browser_is_sent_to_authorize_with_the_proof_the_state_and_the_resource() {
        let pkce = Pkce::of("verifier");
        let scopes = ["search:read".to_owned(), "chat:write".to_owned()];

        let authorize = authorize_url(
            &endpoints(),
            "1.2",
            &url("http://localhost:8271/callback"),
            &pkce,
            "st&te",
            &scopes,
        );

        assert_eq!(authorize.path(), "/oauth/authorize");
        let sent: Vec<(String, String)> = authorize.query_pairs().into_owned().collect();
        let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        assert_eq!(
            sent,
            [
                pair("team", "T1"),
                pair("response_type", "code"),
                pair("client_id", "1.2"),
                pair("redirect_uri", "http://localhost:8271/callback"),
                pair("state", "st&te"),
                pair("code_challenge", &pkce.challenge),
                pair("code_challenge_method", "S256"),
                pair("scope", "search:read chat:write"),
                pair("resource", "https://mcp.example.com/mcp"),
            ]
        );
    }

    #[test]
    fn a_callback_is_read_from_an_address_or_from_what_the_listener_hears() {
        let code = Callback::Code {
            code: Secret::new("c0de"),
            state: "s".to_owned(),
        };

        assert_eq!(
            Callback::parse(" https://example.com/back?code=c0de&state=s \n"),
            Ok(code)
        );
        assert!(matches!(
            Callback::parse("/callback?state=s&code=c0de"),
            Ok(Callback::Code { .. })
        ));
        assert_eq!(
            Callback::parse("/callback?error=access_denied&error_description=No+thanks&state=s"),
            Ok(Callback::Denied {
                error: "access_denied".to_owned(),
                description: Some("No thanks".to_owned()),
                state: Some("s".to_owned()),
            })
        );
        assert!(Callback::parse("/favicon.ico").is_err());
        assert!(Callback::parse("/callback?code=c0de").is_err(), "no state");
        assert!(Callback::parse("c0de").is_err());
    }

    #[test]
    fn tokens_are_read_as_the_standard_and_as_slack_give_them() {
        let standard = r#"{"access_token":"a","token_type":"Bearer","expires_in":43200,
            "refresh_token":"r","scope":"search:read chat:write"}"#;
        assert_eq!(
            read_tokens(200, standard),
            Ok(Tokens {
                access: Secret::new("a"),
                refresh: Some(Secret::new("r")),
                expires_in: Some(43200),
                scopes: vec!["search:read".to_owned(), "chat:write".to_owned()],
            })
        );

        let slack = r#"{"ok":true,"app_id":"A1","authed_user":{"id":"U1",
            "scope":"search:read,chat:write","access_token":"xoxe.xoxp-1","expires_in":43200,
            "refresh_token":"xoxe-1","token_type":"user"}}"#;
        assert_eq!(
            read_tokens(200, slack),
            Ok(Tokens {
                access: Secret::new("xoxe.xoxp-1"),
                refresh: Some(Secret::new("xoxe-1")),
                expires_in: Some(43200),
                scopes: vec!["search:read".to_owned(), "chat:write".to_owned()],
            })
        );

        let lasting = r#"{"ok":true,"access_token":"xoxp-1","scope":"search:read"}"#;
        let lasting = read_tokens(200, lasting).unwrap();
        assert_eq!((lasting.refresh, lasting.expires_in), (None, None));
    }

    #[test]
    fn a_refusal_says_whether_the_tokens_kept_are_over() {
        let for_good = |status, body| matches!(read_tokens(status, body), Err(Refused::ForGood(_)));
        let for_now = |status, body| matches!(read_tokens(status, body), Err(Refused::ForNow(_)));

        let no_client =
            |status, body| matches!(read_tokens(status, body), Err(Refused::NoClient(_)));

        assert!(for_good(400, r#"{"error":"invalid_grant"}"#));
        assert!(no_client(401, r#"{"error":"invalid_client"}"#));
        assert!(no_client(
            200,
            r#"{"ok":false,"error":"bad_client_secret"}"#
        ));
        assert!(for_good(
            200,
            r#"{"ok":false,"error":"invalid_refresh_token"}"#
        ));
        assert!(for_good(200, r#"{"ok":false,"error":"token_revoked"}"#));
        // Only what says the authorization is over ends it: anything else
        // may pass, and the tokens kept are tried again.
        assert!(for_now(200, r#"{"ok":true}"#), "no token at all");
        assert!(for_now(200, "<html>Sign in to the proxy</html>"));
        assert!(for_now(404, "Not found"));
        assert!(for_now(403, "{}"));
        assert!(for_now(400, r#"{"error":"invalid_request"}"#));
        assert!(for_now(200, r#"{"ok":false,"error":"fatal_error"}"#));
        assert!(for_now(503, "<html>Service Unavailable</html>"));
        assert!(for_now(500, r#"{"error":"server_error"}"#));
        assert!(for_now(429, r#"{"ok":false,"error":"ratelimited"}"#));
        assert!(for_now(200, r#"{"ok":false,"error":"ratelimited"}"#));
        assert_eq!(
            read_tokens(
                400,
                r#"{"error":"invalid_grant","error_description":"expired"}"#
            ),
            Err(Refused::ForGood(
                "the provider refused: invalid_grant (expired)".to_owned()
            ))
        );
    }

    #[test]
    fn metadata_is_looked_for_where_the_server_says_then_at_the_well_known_addresses() {
        let server = url("https://mcp.example.com/v1/mcp");
        let challenge = Challenge::parse(
            r#"Bearer error="invalid_token", resource_metadata="https://mcp.example.com/meta", scope="a""#,
        );

        assert_eq!(
            addresses(&resource_candidates(&server, Some(&challenge))),
            [
                "https://mcp.example.com/meta",
                "https://mcp.example.com/.well-known/oauth-protected-resource/v1/mcp",
                "https://mcp.example.com/.well-known/oauth-protected-resource",
            ]
        );
        assert_eq!(
            addresses(&resource_candidates(&url("https://mcp.example.com"), None)),
            ["https://mcp.example.com/.well-known/oauth-protected-resource"]
        );
        assert_eq!(
            addresses(&server_candidates(&url("https://auth.example.com"))),
            [
                "https://auth.example.com/.well-known/oauth-authorization-server",
                "https://auth.example.com/.well-known/openid-configuration",
            ]
        );
        assert_eq!(
            addresses(&server_candidates(&url("https://auth.example.com/tenant"))),
            [
                "https://auth.example.com/.well-known/oauth-authorization-server/tenant",
                "https://auth.example.com/.well-known/openid-configuration/tenant",
                "https://auth.example.com/tenant/.well-known/openid-configuration",
            ]
        );
    }

    #[test]
    fn a_challenge_with_no_metadata_address_says_none() {
        assert_eq!(Challenge::parse("Bearer"), Challenge::default());
        assert_eq!(
            Challenge::parse("Bearer resource_metadata=https://a.example/meta").resource_metadata,
            Some(url("https://a.example/meta"))
        );
    }

    /// Authorizes with `provider` as the client `id` with `secret`, as the
    /// human consenting would, and answers the tokens, with where they
    /// were found.
    fn authorized(provider: &Provider, secret: &str) -> (Endpoints, Result<Tokens, Refused>) {
        let web = Web::new();
        let secret = Secret::new(secret);
        let who = Who {
            id: "id",
            secret: Some(&secret),
        };
        let found = discover(&web, &provider.url, None).unwrap();
        let endpoints = found.clone().proven(found.proof(true));
        let pkce = Pkce::new().unwrap();
        let redirect = url("http://localhost:8271/callback");
        let authorize = authorize_url(&endpoints, who.id, &redirect, &pkce, "state", &[]);
        let redirected = provider.consent(authorize.as_str());
        let Ok(Callback::Code { code, state }) = Callback::parse(&redirected) else {
            panic!("no code came back: {redirected}");
        };
        assert_eq!(state, "state");
        let tokens = exchange(&web, &endpoints, who, &code, &pkce, &redirect);
        (endpoints, tokens)
    }

    #[test]
    fn a_server_is_found_authorized_and_its_tokens_renewed() {
        let provider = Provider::start(
            Like {
                renews: Renews::Rotating,
                expires_in: Some(3600),
                ..Like::default()
            },
            "id",
            "secret",
        );

        let (endpoints, tokens) = authorized(&provider, "secret");

        assert_eq!(endpoints.resource, provider.url.as_str());
        assert_eq!(endpoints.proof, Proof::Post);
        assert_eq!(endpoints.scopes, ["echo:read", "echo:write"]);
        let tokens = tokens.unwrap();
        assert_eq!(tokens.expires_in, Some(3600));
        assert_eq!(tokens.scopes, ["echo:read", "echo:write"]);
        let first = tokens.refresh.unwrap();

        let secret = Secret::new("secret");
        let who = Who {
            id: "id",
            secret: Some(&secret),
        };
        let renew = |with: &Secret| {
            refresh(
                &Web::new(),
                &endpoints.token,
                endpoints.proof,
                who,
                with,
                &endpoints.resource,
            )
        };
        let renewed = renew(&first).unwrap();

        assert_ne!(renewed.access, tokens.access);
        assert_ne!(renewed.refresh.as_ref(), Some(&first), "it rotates");
        assert_eq!(provider.renewals(), 1);
        // A refresh token used twice is what two owners would do.
        assert!(matches!(renew(&first), Err(Refused::ForGood(_))));
    }

    #[test]
    fn a_wrong_secret_is_refused_as_no_client_as_slack_says_it() {
        let provider = Provider::start(
            Like {
                refuses: Refuses::AsSlack,
                ..Like::default()
            },
            "id",
            "secret",
        );

        let (_, tokens) = authorized(&provider, "wrong");

        assert_eq!(
            tokens,
            Err(Refused::NoClient(
                "the provider refused: invalid_client".to_owned()
            ))
        );
    }

    #[test]
    fn a_provider_that_cannot_be_reached_is_refused_for_now() {
        let provider = Provider::start(Like::default(), "id", "secret");
        let (endpoints, tokens) = authorized(&provider, "secret");
        let refresh_token = tokens.unwrap().refresh.unwrap();
        drop(provider);
        let secret = Secret::new("secret");
        let who = Who {
            id: "id",
            secret: Some(&secret),
        };

        let renewed = refresh(
            &Web::new(),
            &endpoints.token,
            endpoints.proof,
            who,
            &refresh_token,
            &endpoints.resource,
        );

        assert!(matches!(renewed, Err(Refused::ForNow(_))), "{renewed:?}");
    }

    #[test]
    fn an_address_the_metadata_names_is_one_a_secret_can_be_sent_to() {
        let found = |like: Like, challenge: Option<&Challenge>| {
            let provider = Provider::start(like, "id", "secret");
            let found = discover(&Web::new(), &provider.url, challenge);
            found.map_err(|error| format!("{error:#}"))
        };
        let names = |authorize, token| Like {
            authorizes_at: authorize,
            gives_tokens_at: token,
            ..Like::default()
        };

        let script = found(names(Some("javascript:alert(1)"), None), None).unwrap_err();
        assert!(script.contains("authorization_endpoint"), "{script}");
        let plain = found(
            names(None, Some("http://example.com/token?key=s3cret")),
            None,
        )
        .unwrap_err();
        assert!(plain.contains("token_endpoint"), "{plain}");
        assert!(plain.contains("http://example.com"), "{plain}");
        assert!(!plain.contains("s3cret"), "only the host is said: {plain}");
        let elsewhere = Challenge::parse(r#"Bearer resource_metadata="http://example.com/meta""#);
        let challenged = found(Like::default(), Some(&elsewhere)).unwrap_err();
        assert!(challenged.contains("its metadata"), "{challenged}");

        // Another host is fine, as Slack's endpoints are on slack.com.
        let other = found(
            names(
                Some("https://example.com/authorize"),
                Some("https://example.com/token"),
            ),
            None,
        )
        .unwrap();
        assert_eq!(other.authorize.as_str(), "https://example.com/authorize");
    }

    #[test]
    fn a_server_that_says_nothing_of_authorizing_cannot_be_found() {
        let provider = Provider::start(
            Like {
                open: true,
                ..Like::default()
            },
            "id",
            "secret",
        );

        let found = discover(&Web::new(), &provider.url, None);

        let why = format!("{:#}", found.unwrap_err());
        assert!(
            why.contains("/.well-known/oauth-authorization-server"),
            "{why}"
        );
        assert!(
            !why.contains("/mcp"),
            "only the server's host is said: {why}"
        );
    }

    /// Registers with `provider` as a client sent back to this Mac.
    fn registered(provider: &Provider) -> Result<Registered, Unregistered> {
        let web = Web::new();
        let found = discover(&web, &provider.url, None).unwrap();
        let at = found.registers.clone().expect("it registers clients");
        register(
            &web,
            &found,
            &at,
            &url("http://localhost:8271/callback"),
            None,
        )
    }

    fn registering(registers: Registers) -> Provider {
        let like = Like {
            registers,
            ..Like::default()
        };
        Provider::start(like, "id", "secret")
    }

    #[test]
    fn a_client_is_registered_public_where_the_server_takes_one_and_with_a_secret_where_not() {
        let public = registered(&registering(Registers::Public)).unwrap();
        assert_eq!((public.secret, public.proof), (None, Proof::None));
        assert_ne!(public.id, "");

        let confidential = registered(&registering(Registers::WithSecret)).unwrap();
        assert!(confidential.secret.is_some());
        assert_eq!(confidential.proof, Proof::Post);
    }

    #[test]
    fn a_secret_given_with_no_word_of_how_it_is_sent_is_sent_as_the_server_takes_one() {
        let unsaid = registered(&registering(Registers::SecretUnsaid)).unwrap();
        assert!(unsaid.secret.is_some());
        assert_eq!(unsaid.proof, Proof::Post);
    }

    #[test]
    fn a_server_that_says_no_to_a_client_is_told_from_one_that_fails() {
        let refused = registered(&registering(Registers::Refusing));
        assert!(
            matches!(&refused, Err(Unregistered::Refused(why)) if why.contains("access_denied")),
            "{refused:?}"
        );
        let provider = registering(Registers::Public);
        let found = discover(&Web::new(), &provider.url, None).unwrap();
        let failed = read_registered(503, "<html>Service Unavailable</html>", &found);
        assert!(matches!(failed, Err(Unregistered::ForNow(_))), "{failed:?}");
        let busy = registered(&registering(Registers::Busy));
        assert!(
            matches!(&busy, Err(Unregistered::ForNow(why)) if why.contains("slow_down")),
            "{busy:?}"
        );
        let nothing = read_registered(201, "{}", &found);
        assert!(
            matches!(nothing, Err(Unregistered::ForNow(_))),
            "{nothing:?}"
        );
    }

    #[test]
    fn a_server_that_registers_no_client_names_no_place_to() {
        let provider = Provider::start(Like::default(), "id", "secret");

        let found = discover(&Web::new(), &provider.url, None).unwrap();

        assert_eq!(found.registers, None);
    }
}
