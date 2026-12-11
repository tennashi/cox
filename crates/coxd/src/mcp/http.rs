//! HTTP as the hub's parts ask it, with `ureq` (rustls, already Cox's),
//! blocking: run on the blocking pool. No `ureq` type leaves this module.

use std::time::Duration;

use anyhow::Context as _;
use base64::Engine as _;
use serde_json::Value;

use super::listing::Secret;

/// How long an authorization server has to answer.
const ANSWERED_WITHIN: Duration = Duration::from_secs(30);

/// The one HTTP client: its timeouts, the proxy of the environment, no
/// redirect followed, a status never an error.
#[derive(Clone)]
pub struct Web {
    /// For what is answered at once: metadata and tokens.
    quick: ureq::Agent,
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
        Self { quick }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
