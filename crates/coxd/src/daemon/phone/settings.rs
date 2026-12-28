//! What `settings.json` says of the phone's page, and where a phone opens
//! it: whether the page is on, how it is served, and the link that pairs a
//! phone.

use cox_core::storage::{self, Kept};

use super::{phones, tailnet};

/// The port the page is served on unless `settings.json` names another:
/// what `tailscale serve` hands to the tailnet, and nothing the human
/// has to choose.
pub const PORT: u16 = 7421;

/// What `settings.json` says of the phone, when it turns the page on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The port the page is served on.
    pub port: u16,
    /// Whether coxd has the tailnet hand the page to the phone.
    pub tailscale: bool,
}

/// What `settings.json` says of the phone: whether it turns the page on,
/// and how the page is served while it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub on: bool,
    pub config: Config,
}

/// How the page is served, or none when `settings.json` does not turn it
/// on, or cannot be read: a file with a mistake in it never turns the
/// page on.
#[must_use]
pub fn config() -> Option<Config> {
    match said() {
        Ok(said) => said.on.then_some(said.config),
        Err(why) => {
            tracing::error!("the phone's page is off: {why}");
            None
        }
    }
}

/// What this Cox's `settings.json` says of the phone, which is nothing
/// when there is no such file.
///
/// # Errors
///
/// Why the file cannot be read, for the human to read: the page is off
/// then.
pub fn said() -> Result<Said, String> {
    let installed = storage::installed();
    let Some(file) = storage::path(Kept::Settings) else {
        return Ok(unsaid(installed));
    };
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(unsaid(installed));
        }
        Err(error) => return Err(format!("cannot read {}: {error}", file.display())),
    };
    said_in(&bytes, installed)
        .map_err(|why| format!("\"phone\" in {} cannot be read: {why}", file.display()))
}

/// What settings that say nothing of the phone say of it, for a Cox that
/// is `installed` or not: off, and how it is served once on.
pub(super) fn unsaid(installed: bool) -> Said {
    Said {
        on: false,
        config: Config {
            port: PORT,
            tailscale: installed,
        },
    }
}

/// How the page is served, or why it is not.
fn served() -> anyhow::Result<Config> {
    match said().map_err(anyhow::Error::msg)? {
        Said { on: true, config } => Ok(config),
        Said { on: false, .. } => anyhow::bail!(
            "the phone's page is off: turn it on in Cox's settings, under Phone, or with \
             {{\"phone\": true}} in settings.json"
        ),
    }
}

/// What the settings `bytes` say of the phone, for a Cox that is
/// `installed` or not. The page is on only when they say so: with
/// `{"phone": true}`, or with an object that does not say `"on": false`,
/// as `{"phone": {"port": 7422}}`. An installed coxd has the tailnet hand
/// the page to the phone unless they say not, as `{"phone": {"tailscale":
/// false}}`, and any other only when they say so, so that a Cox being
/// built does not take the installed one's place in the tailnet.
pub(super) fn said_in(bytes: &[u8], installed: bool) -> Result<Said, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let phone = match value.get("phone") {
        None | Some(serde_json::Value::Null | serde_json::Value::Bool(false)) => {
            return Ok(unsaid(installed));
        }
        Some(serde_json::Value::Bool(true)) => {
            return Ok(Said {
                on: true,
                ..unsaid(installed)
            });
        }
        Some(serde_json::Value::Object(phone)) => phone,
        Some(other) => return Err(format!("{other} is neither true, false nor an object")),
    };
    let switch = |key: &str, unsaid: bool| match phone.get(key) {
        None => Ok(unsaid),
        Some(serde_json::Value::Bool(said)) => Ok(*said),
        Some(other) => Err(format!("\"{key}\": {other} is neither true nor false")),
    };
    let port = match phone.get("port") {
        None => PORT,
        Some(port) => port
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .ok_or_else(|| format!("{port} is no port"))?,
    };
    Ok(Said {
        on: switch("on", true)?,
        config: Config {
            port,
            tailscale: switch("tailscale", installed)?,
        },
    })
}

/// Keeps in this Cox's `settings.json` whether the page is on, leaving
/// the port and the tailnet as an object there says them, so that the
/// page turned off and on again is served as before.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings, which leaves it as it is, or written.
pub fn keep_on(on: bool) -> anyhow::Result<()> {
    use serde_json::Value;
    let kept = match crate::settings::kept("phone") {
        Some(Value::Object(mut phone)) => {
            if on {
                phone.remove("on");
            } else {
                phone.insert("on".to_owned(), Value::Bool(false));
            }
            Some(Value::Object(phone))
        }
        _ => on.then_some(Value::Bool(true)),
    };
    crate::settings::keep("phone", kept)
}

/// Keeps in this Cox's `settings.json` how the page is served: `value`
/// as `key` of `phone`, its `port` or `tailscale`, or without `key`,
/// leaving on or off whether the page is.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings, which leaves it as it is, or written.
pub fn keep_how(key: &str, value: Option<serde_json::Value>) -> anyhow::Result<()> {
    crate::settings::keep("phone", how(crate::settings::kept("phone"), key, value))
}

/// `kept`, what the settings hold as `phone`, with `value` as `key` of
/// it, or without `key`: a page that is off stays off, and one that is on
/// on.
pub(super) fn how(
    kept: Option<serde_json::Value>,
    key: &str,
    value: Option<serde_json::Value>,
) -> Option<serde_json::Value> {
    use serde_json::{Map, Value};
    let mut phone = match kept {
        Some(Value::Object(phone)) => phone,
        Some(Value::Bool(true)) => Map::new(),
        other => {
            if value.is_none() {
                return other;
            }
            Map::from_iter([("on".to_owned(), Value::Bool(false))])
        }
    };
    match value {
        Some(value) => {
            phone.insert(key.to_owned(), value);
        }
        None => {
            phone.remove(key);
        }
    }
    Some(Value::Object(phone))
}

/// How many phones are paired, as coxd keeps them.
#[must_use]
pub fn paired() -> usize {
    phones::paired()
}

/// The secret of the link that pairs a phone, made and kept the first
/// time.
///
/// # Errors
///
/// When there is no place to keep it, or it cannot be read or kept.
pub fn token() -> anyhow::Result<String> {
    Ok(cox_core::secret::kept(Kept::PhoneToken)?.told().to_owned())
}

/// Unpairs every phone where coxd keeps them, whether it serves the
/// page or not: forgets the phones that paired, and makes the secret of
/// the link that pairs one again, which it answers. A page that serves
/// the phones takes both up as it is told (see
/// [`super::Phones::unpaired`]), or else as it reads them again.
///
/// # Errors
///
/// When there is no place to keep them, or they cannot be made or kept.
pub fn new_token() -> anyhow::Result<String> {
    phones::forget_all()?;
    Ok(cox_core::secret::renewed(Kept::PhoneToken)?
        .told()
        .to_owned())
}

/// Where a phone opens the page, and the link that pairs it, as the
/// settings show them: through the tailnet when `tailscale` tells the
/// Mac's name there, or else on the Mac itself. It has no `Debug`, so
/// that the secret is not logged by mistake.
#[derive(Clone, PartialEq, Eq)]
pub struct Pairing {
    /// The page, as a paired phone opens it.
    pub page: String,
    /// The link that pairs a phone, with the secret in it.
    pub pair: String,
    /// The Mac's login in the tailnet; none when `tailscale` does not say
    /// the Mac's name there.
    pub login: Option<String>,
    /// Whether the tailnet's devices find each other by name, which the
    /// phone needs to find the Mac by its name.
    pub magic_dns: bool,
}

/// Where a phone opens the page, and the link that pairs it, without
/// having the tailnet serve it, which coxd does as it starts.
///
/// # Errors
///
/// When the settings do not turn the page on, or the secret cannot be
/// had.
pub fn pairing() -> anyhow::Result<Pairing> {
    let Config { port, tailscale } = served()?;
    let token = token()?;
    let status = tailscale.then(tailnet::status).flatten();
    Ok(match status {
        Some((
            _,
            tailnet::Status {
                owner: Some(owner),
                magic_dns,
            },
        )) => Pairing {
            page: format!("https://{}/", owner.host),
            pair: format!("https://{}/pair/{token}", owner.host),
            login: Some(owner.login),
            magic_dns,
        },
        _ => Pairing {
            page: format!("http://127.0.0.1:{port}/"),
            pair: format!("http://127.0.0.1:{port}/pair/{token}"),
            login: None,
            magic_dns: false,
        },
    })
}

/// The Mac's name in the tailnet, which the phone opens what the relay
/// passes on at, when coxd leaves the tailnet to `tailscale` and it
/// tells the name. Slow, as it runs `tailscale`.
#[must_use]
pub fn tailnet_name() -> Option<String> {
    let (_, status) = config()?.tailscale.then(tailnet::status).flatten()?;
    Some(status.owner?.host)
}

/// What `cox --phone-link` prints: the link that pairs a phone, and
/// where it opens the page then, through the tailnet when `tailscale`
/// tells the Mac's name there, with what the tailnet lacks for it.
///
/// # Errors
///
/// When the settings do not turn the page on, or the secret cannot be
/// had.
pub fn link() -> anyhow::Result<String> {
    use std::fmt::Write as _;

    let Config { port, tailscale } = served()?;
    let token = token()?;
    let status = tailscale.then(tailnet::status).flatten();
    let Some((
        program,
        tailnet::Status {
            owner: Some(owner),
            magic_dns,
        },
    )) = status
    else {
        return Ok(format!(
            "tailscale does not say the Mac's name in a tailnet. On this machine, open:\n\n  \
             http://127.0.0.1:{port}/pair/{token}\n"
        ));
    };
    let mut told = String::new();
    if let Err(why) = tailnet::serve(program, port, 443) {
        let _ = write!(told, "The tailnet does not serve the page yet: {why}\n\n");
    }
    if !magic_dns {
        told += "Turn MagicDNS on for the phone to find the Mac by its name: \
                 https://login.tailscale.com/admin/dns\n\n";
    }
    let _ = write!(
        told,
        "On a phone logged in to Tailscale as {login}, pair once with:\n\n  \
         https://{host}/pair/{token}\n\n\
         and add the page it opens, https://{host}/, to the Home Screen to be told of \
         the chats there.\n",
        login = owner.login,
        host = owner.host,
    );
    Ok(told)
}
