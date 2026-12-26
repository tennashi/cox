//! The page coxd serves the human's phone, for them to follow and answer
//! the chats away from the Mac: what goes on in them, which is its top,
//! the projects and chats, and a chat's conversation, as they change.
//!
//! coxd serves it only when `settings.json` turns it on, as `{"phone":
//! true}`: a coxd no one asked opens no port, and one whose
//! `settings.json` cannot be read opens none either (see [`config`]). It
//! serves it on [`PORT`], and only on the Mac's own `127.0.0.1`: the phone
//! reaches it through `tailscale serve`, which hands the page to the
//! human's tailnet over HTTPS, and which an installed coxd sets up as it
//! serves the page (see [`tailnet`]); any other, as a test's or `cargo
//! xtask run`'s, only when told to, so that a Cox being built does not
//! take the installed one's place in the tailnet. coxd makes the page as
//! the settings say as it starts, and again as the window tells it they
//! changed (see [`remake`]): a page turned off closes its ports, ends what
//! the phones follow the chats on, and has the tailnet hand it to the
//! phone no more. Since any page in any browser on the Mac,
//! and anything else there, can reach `127.0.0.1` too, every answer but
//! the pairing is for the human alone: a phone that holds, in a cookie,
//! a secret of its own, which it is handed by opening, once,
//! `/pair/<secret>`, the link with the secret coxd keeps in
//! `state/phone-token`, until the human unpairs every phone. The link's
//! secret is not the cookie's, and coxd makes it again once the link
//! paired a phone (see [`Phones`]).
//!
//! The page is the files of [`cox_phone_page`], built into Cox. It follows the
//! chats on `/events`, a stream of server-sent events, each a
//! [`FromDaemon`] as JSON: the [`FromDaemon::Listing`] of the projects
//! and chats, of which it is told what it reads, whenever that changes,
//! and not what it holds already, which it names by its tag,
//! `&listed=<tag>` (see [`listed`]), the [`FromDaemon::Patch`]es of the
//! chat named by `?kept=<number>`, or of the standing thread, which
//! coxd makes if there was none, for a page that asks for it with
//! `?standing`, all of it first, and the
//! [`FromDaemon::News`] of the chats that come to wait for the human;
//! but for what the conversation's tool calls show, which it asks for on
//! `/content` as the human opens one (see [`for_the_phone`]), and, of a
//! long conversation, for the entries before its last [`TAIL`], which it
//! asks for on `/entries` as the human reads back to them (see
//! [`opened`]), and which a page that holds them already, as it follows
//! the chat again, names on `/events` by the first it holds, `&from=<n>`,
//! to be told from there. The conversation told first has a tag too, and
//! a page that follows the chat again holding just that names it,
//! `&held=<tag>`, to be told, in a word, that it holds it as it is (see
//! [`first_told`]).
//! What the human does on it, as sending a line or answering what the
//! agent asks, it posts to `/act?kept=<number>`, a [`ToDaemon`] as JSON,
//! as the window says it, which coxd does as the window's (see
//! [`done_on_the_page`] for which). A picture the human picks for a line
//! it posts to `/picture?name=<its file's name>`, as the bytes it holds,
//! which coxd keeps as one an agent takes and answers as what hands it,
//! an [`Attachment`] as JSON, for the page to send with the line as it
//! is: the page names no file itself (see [`handed_on_the_page`]).
//!
//! The top of the page is what goes on in every project, as the window's
//! Activity page of the home tells it, beside the list of chats: the page
//! reads it on `/activity`, as JSON, which coxd puts together from the
//! chats as it lists them itself, with the code the window's page is told
//! by (see [`crate::activity`]), so that it is there while no window is
//! open; and a chat's story, what it did when, on
//! `/activity/timeline?kept=<number>`, as the human opens it. It posts to
//! `/activity/resume?kept=<number>` to have a chat whose turn was cut off
//! go on, and to `/activity/fix?kept=<number>`, with the pull request, as
//! `{"repo": ..., "number": ...}`, to have the chat that opened it fix its
//! CI, each a line coxd sends the chat as the human's, as the window's
//! page has it sent, and refused where that page's is (see
//! [`crate::activity::resume`] and [`crate::activity::fix`]).
//!
//! The page names a chat by the number it is kept by, `kept`, never by
//! its key: its address, and the notices pushed to it, outlast coxd,
//! which numbers the keys anew each time it starts, and a key the page
//! held could name another chat then.
//!
//! The standing thread's queue, the chats the list names with the thread
//! (see [`listed`]), the page opens in a sheet over the thread's
//! conversation, which it follows meanwhile. What a chat in the queue
//! asks, it reads on `/entries`, at the place the list gives, and answers
//! on `/act` by that chat's number, not by the thread's.
//!
//! The page lists, too, the pages a chat has for the human to try, on
//! `/pages`: the pages of its stage served on the Mac's own address, as
//! the web app the agent makes is, and shows one in a frame over the chat, as the relay passes it on
//! at the same port of the Mac's name (see [`relay`]). An HTML file of
//! the Mac that a stage shows opens so too, from the stage's tabs, while
//! an agent has it served (see [`mocks`]).
//!
//! The page lists, too, the tabs the Mac's stage has where a chat works,
//! or in a project's own folder, on `/stage`, and reads those coxd can
//! read itself, as a file or what changed, on `/stage/read`, whether a
//! window runs or not (see [`stage`]). A page that lists them reads them
//! again as `/events` says a stage changed, [`FromDaemon::Staged`].
//!
//! The page shows, too, a map of the project the agent showed on the
//! stage, where it showed it, in a frame over the chat: the window's own
//! Map page, whose files coxd serves at `/map/` (see [`crate::map::PAGE`]),
//! with the window's colors beside them, and which reads the map of the
//! project where the chat its query names works, `?kept=<number>`, beside
//! itself, at `/map/api/map`, as the window's stage tells it at
//! `cox://api/map` (see [`map_asked`]). The human opens the same page
//! whenever they will, at the project's first map: from the head of a
//! chat of a project, and from a project's shelf on the list of chats,
//! which asks by the project, `?project=<number>`, for the map of the
//! project's own folder, not of a worktree one of its chats works in.
//!
//! A contract the agent showed opens the same way, at the place of it the
//! agent showed, on the same page, which reads the contracts of what its
//! query names at `/map/api/contract`, and one of them at
//! `/map/api/contract/<name>`, as the window's stage tells them at
//! `cox://api/contract` (see [`named_asked`]). So does a trace the agent
//! showed, at its step, which the page reads at `/map/api/trace/<name>`.
//! What opens the Contracts page coxd had, at `/contract/`, is sent to the
//! Map page (see [`moved`]). coxd reads them itself, so the page opens
//! with no window there. A contract whose freshness needs who writes a
//! state of a map coxd has not kept has coxd draw the map, which the
//! page is not made to wait for: it is told the freshness as it asks
//! again.
//!
//! What coxd answers the phone as text, as the page's files and the map,
//! megabytes of JSON, it packs with gzip for a browser that reads it so
//! (see [`packed`]): over the tailnet, the phone waits for each byte. The
//! stream of events it packs too, event by event, each sent whole as it
//! is told. The page's files it tags by what they hold, so that a phone
//! that holds one as it is, is answered that and no more (see
//! [`tagged`]). The page names its own files by the tag of them all, as
//! `/v/<tag>/main/start.js` (see [`versioned`]), and a file asked for by the tag
//! the page has is the phone's to keep without asking again: a start of
//! the page then asks coxd for the page alone, and not once more for each
//! file. A script names the scripts it imports from where it is, so by
//! the same tag. By another tag, a phone is sent on to the file by the
//! tag the page has now (see [`by_tag`]).
//!
//! A page outlives the coxd that served it, as one on a phone's home
//! screen, which has no button to load it again: it would go on as the
//! page of a coxd that tells it otherwise now. So the page says the tag
//! of all its files, and every stream of events tells first, in a word,
//! `{"Page":"<tag>"}`, the tag of the page coxd serves (see
//! [`page_tag`]); a page with another loads itself again, once for a
//! tag, with the line the human was writing.
//!
//! The page asks, too, to be told of the chats that need the human while
//! they are away from the Mac, with Web Push (see [`super::push`]): it
//! reads coxd's key on `/push`, and posts where to push to it there, or
//! to `/push/end` to be told no more, its service worker, `/sw.js`,
//! showing what is pushed.
//!
//! When `settings.json` names where coxd sends what it measures of
//! itself (see [`crate::telemetry`]), the page measures itself too, as
//! how long a cold start and the opening of a chat take on the phone,
//! which coxd cannot see, and posts it to `/telemetry` every few
//! seconds, for coxd to send with its own. coxd tells the page to, in the
//! page's own file, as `data-telemetry` on its `<html>`; a page not told
//! measures and posts nothing, and coxd takes no report.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use bytes::Bytes;
use cox_core::entry::Attachment;
use cox_core::store::{ChatId, ProjectId};
use cox_core::tabs::KeptTab;
use cox_phone_page::{page_tag, tag_of, versioned};
use http_body::Frame;
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::{JoinHandle, JoinSet};

mod home_icon;
mod listed;
pub mod mocks;
mod phones;
pub mod relay;
mod stage;
pub(crate) mod tailnet;

pub use self::phones::Phones;
use super::push::{self, Notice, Pushed, Pushes, Subscription};
use super::wire::{FromDaemon, ToDaemon};
use super::{Internal, Staged, WhoseFolder};
use crate::activity;
use crate::chat::conversation::{Content, Entry};
use crate::media::Unfit;
use crate::storage::{self, Kept};
use crate::telemetry::{Counter, Histogram, Telemetry, instruments};
use crate::theme;

/// The cookie that holds the secret, once the phone is paired.
const COOKIE: &str = "cox_phone";

/// How often the stream of events says something, even with nothing to
/// tell, so that what carries it, as `tailscale serve`, keeps it open.
const BEAT: Duration = Duration::from_secs(20);

/// What a phone that is not the human's is told.
///
/// A page put on the home screen of an iPhone keeps cookies of its own,
/// apart from Safari's, so the page there pairs by the link pasted in.
///
/// It says what the page itself says of putting it on a home screen (see
/// [`ON_A_HOME_SCREEN`]), so that a phone that adds it from here, before
/// it is paired, adds the same app with the same icon.
const NOT_PAIRED: &str = "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" \
    content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\
    <meta name=\"color-scheme\" content=\"dark\">\
    <meta name=\"theme-color\" content=\"#151517\">\
    <meta name=\"apple-mobile-web-app-capable\" content=\"yes\"><title>Cox</title>\
    <link rel=\"manifest\" href=\"/manifest.webmanifest\">\
    <link rel=\"icon\" href=\"/icon.svg\" type=\"image/svg+xml\">\
    <link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\">\
    <link rel=\"stylesheet\" href=\"/theme.css\"><link rel=\"stylesheet\" href=\"/base.css\">\
    <link rel=\"stylesheet\" href=\"/pair.css\">\
    <main class=\"pair\"><h1>Cox</h1>\
    <p>Cox does not know this phone. On the Mac, scan the pairing code in Cox's settings, or \
    run <code>cox --phone-link</code> and open the pairing link it prints here, or paste \
    it:</p><form action=\"/pair\">\
    <input name=\"link\" autocomplete=\"off\" placeholder=\"https://…/pair/…\">\
    <button>Pair</button></form></main>";

/// What a page says in its head for a phone to put it on its home screen
/// as an app of its own, with Cox's icon: the page says it, and so does
/// [`NOT_PAIRED`].
///
/// Not among them is `apple-mobile-web-app-status-bar-style`: with
/// `black-translucent`, iOS 26 blurs the top of the page.
#[cfg(test)]
const ON_A_HOME_SCREEN: &[&str] = &[
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">",
    "<meta name=\"theme-color\" content=\"#151517\">",
    "<meta name=\"apple-mobile-web-app-capable\" content=\"yes\">",
    "<link rel=\"manifest\" href=\"/manifest.webmanifest\">",
    "<link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\">",
];

/// The files a phone gets before it is paired: the look of the page that
/// pairs it (see [`cox_phone_page::PAIRING`]), what puts the page on its
/// home screen, and the service worker, which the browser asks for
/// without the cookie.
const PUBLIC: &[&str] = &[
    "/base.css",
    "/pair.css",
    "/theme.css",
    "/manifest.webmanifest",
    "/icon.svg",
    "/sw.js",
];

/// Whether a phone gets what is at `path` before it is paired: the
/// [`PUBLIC`] files, by their paths or by a tag of the page, as the page
/// names its manifest, and the icons of its home screen, which it asks
/// for without the cookie as it adds the page there.
fn public(path: &str) -> bool {
    let file = cox_phone_page::tagged(path).map_or(path, |(_, file)| file);
    PUBLIC.contains(&file) || home_icon::png(path).is_some()
}

/// How long a phone keeps a file it asked for by the tag the file has: a
/// year, without asking again, since another file has another tag.
const KEPT_BY_ITS_TAG: &str = "private, max-age=31536000, immutable";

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
fn unsaid(installed: bool) -> Said {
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
fn said_in(bytes: &[u8], installed: bool) -> Result<Said, String> {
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
fn how(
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
    Ok(crate::secret::kept(Kept::PhoneToken)?.told().to_owned())
}

/// Unpairs every phone where coxd keeps them, whether it serves the
/// page or not: forgets the phones that paired, and makes the secret of
/// the link that pairs one again, which it answers. A page that serves
/// the phones takes both up as it is told (see [`Phones::unpaired`]), or
/// else as it reads them again.
///
/// # Errors
///
/// When there is no place to keep them, or they cannot be made or kept.
pub fn new_token() -> anyhow::Result<String> {
    phones::forget_all()?;
    Ok(crate::secret::renewed(Kept::PhoneToken)?.told().to_owned())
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

/// Has the tailnet hand the page on `port` to the phone, at the Mac's
/// name there, and each port the relay passes on to, as `ports` wants
/// them, at that port of it, to the relay, asking Tailscale again every
/// few minutes.
pub async fn follow_tailnet(port: u16, ports: Option<Rc<relay::Ports>>) {
    let mut page = (false, None);
    // What the tailnet hands to the relay, once read, as an earlier coxd
    // may have left it, and why it does not hand each port it does not.
    let mut relayed: Option<BTreeSet<u16>> = None;
    let mut why_not: BTreeMap<u16, String> = BTreeMap::new();
    let mut changes = ports.as_ref().map(|ports| ports.changes());
    let mut told_dns = false;
    loop {
        let status = tokio::task::spawn_blocking(tailnet::status)
            .await
            .ok()
            .flatten();
        if let Some((program, status)) = status {
            if !status.magic_dns && !told_dns {
                told_dns = true;
                tracing::warn!(
                    "MagicDNS is off in the tailnet: a phone finds the Mac by its name only with it on"
                );
            }
            // Again until it does, as once Serve is on in the
            // tailnet, saying why not only when that changes.
            if !page.0 {
                match serve_in_the_tailnet(program, port, 443).await {
                    Ok(done) => {
                        page.0 = true;
                        tracing::info!("{done}");
                    }
                    Err(why) => {
                        if page.1.as_ref() != Some(&why) {
                            tracing::warn!("the tailnet does not serve the phone: {why}");
                        }
                        page.1 = Some(why);
                    }
                }
            }
            if let Some(ports) = &ports {
                let relay = ports.relay();
                if relayed.is_none() {
                    relayed = tokio::task::spawn_blocking(move || tailnet::relayed(program, relay))
                        .await
                        .ok();
                }
                if let Some(relayed) = &mut relayed {
                    relay_in_the_tailnet(program, ports, relayed, &mut why_not).await;
                }
            }
        }
        match &mut changes {
            Some(changes) => {
                tokio::select! {
                    () = tokio::time::sleep(LOOKS_AT_THE_TAILNET) => {}
                    told = changes.changed() => if told.is_err() {
                        tokio::time::sleep(LOOKS_AT_THE_TAILNET).await;
                    },
                }
            }
            None => tokio::time::sleep(LOOKS_AT_THE_TAILNET).await,
        }
    }
}

/// Has `tailscale serve`, through `program`, hand what coxd serves on
/// `port` to the tailnet, at its port `https`.
async fn serve_in_the_tailnet(
    program: &'static str,
    port: u16,
    https: u16,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || tailnet::serve(program, port, https))
        .await
        .map_err(|error| format!("cannot ask tailscale: {error}"))?
}

/// Has the tailnet, through `program`, hand to the relay each port
/// `ports` wants, and no other, where `relayed` are those it does: saying
/// why it does not hand a port only when that changes, in `why_not`.
async fn relay_in_the_tailnet(
    program: &'static str,
    ports: &relay::Ports,
    relayed: &mut BTreeSet<u16>,
    why_not: &mut BTreeMap<u16, String>,
) {
    let wanted = ports.wanted();
    for &port in wanted.difference(&relayed.clone()) {
        match serve_in_the_tailnet(program, ports.relay(), port).await {
            Ok(done) => {
                relayed.insert(port);
                why_not.remove(&port);
                tracing::info!(port, "{done}, to the relay");
            }
            Err(why) => {
                if why_not.get(&port) != Some(&why) {
                    tracing::warn!(
                        port,
                        "the tailnet does not hand the port to the phone: {why}"
                    );
                }
                why_not.insert(port, why);
            }
        }
    }
    for &port in relayed.clone().difference(&wanted) {
        match tokio::task::spawn_blocking(move || tailnet::unserve(program, port)).await {
            Ok(Ok(())) => {
                relayed.remove(&port);
                tracing::info!(port, "the tailnet hands the port to the phone no more");
            }
            Ok(Err(why)) => {
                tracing::warn!(port, "the tailnet still hands the port to the phone: {why}");
            }
            Err(error) => tracing::error!("cannot ask tailscale: {error}"),
        }
    }
    why_not.retain(|port, _| wanted.contains(port));
    ports.served(relayed.clone());
}

/// How often coxd asks Tailscale again of the tailnet.
const LOOKS_AT_THE_TAILNET: Duration = Duration::from_mins(5);

/// Listens for the phone on `port` of the Mac's own address.
///
/// # Errors
///
/// When the port cannot be listened on.
pub async fn listen(port: u16) -> anyhow::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
        .await
        .with_context(|| format!("cannot listen for the phone on port {port}"))
}

/// The page as coxd serves it now: the phones it lets in, the mocks it
/// serves beside it, and what serves them, until it is stopped.
pub struct Serving {
    /// How it is served, as the settings said when it started.
    pub config: Config,
    pub phones: Rc<Phones>,
    /// Where the folders agents have served are served, unless their port is
    /// taken.
    pub mocks: Option<mocks::Mocks>,
    /// What accepts on the page's port, the relay's and the mocks', and
    /// what follows the tailnet.
    tasks: Vec<JoinHandle<()>>,
}

impl Serving {
    /// A page that serves `mocks`, on the two ports before theirs, with
    /// nothing that listens.
    #[cfg(test)]
    pub(super) fn of_mocks(mocks: mocks::Mocks) -> Self {
        Self {
            config: Config {
                port: mocks.port - 2,
                tailscale: false,
            },
            phones: Rc::new(Phones::holding("secret", None)),
            mocks: Some(mocks),
            tasks: Vec::new(),
        }
    }

    /// Stops serving: nothing listens on the ports once what this
    /// answers ended, and the connections that came through them end
    /// with it, so that no phone follows the chats on a page turned off.
    #[must_use]
    pub fn stop(self) -> Stopped {
        for task in &self.tasks {
            task.abort();
        }
        Stopped {
            ended: self.tasks,
            handed: if self.config.tailscale {
                local(self.config.port)
            } else {
                Vec::new()
            },
        }
    }
}

/// What a page that was served leaves: what ends as its ports close, and
/// the ports of the Mac's own address that the tailnet may still hand to
/// the phone, for coxd to have it hand them no more.
pub struct Stopped {
    ended: Vec<JoinHandle<()>>,
    handed: Vec<u16>,
}

/// The ports of the Mac's own address that the tailnet hands to the phone
/// for a page served on `page`: the page's, and the relay's.
fn local(page: u16) -> Vec<u16> {
    [Some(page), relay::port(page)]
        .into_iter()
        .flatten()
        .collect()
}

/// What an earlier coxd of this Cox may have left the tailnet handing to
/// the phone, for a coxd that starts with the page off: a page turned off
/// while no coxd ran is still served to the tailnet. Only for an installed
/// Cox, which has the tailnet serve its page unless told not to: any other
/// would take away what the installed one serves.
#[must_use]
pub fn left() -> Option<Stopped> {
    if !storage::installed() {
        return None;
    }
    let before = said().map_or(unsaid(true).config, |said| said.config);
    before.tailscale.then(|| Stopped {
        ended: Vec::new(),
        handed: local(before.port),
    })
}

/// What became of the page, once coxd made it as the settings say.
pub struct Made {
    /// The page, when the settings turn it on and it could be served.
    pub serving: Option<Serving>,
    /// The ports of the tailnet that hand the page it served before to
    /// the phone no more.
    pub unserved: Vec<u16>,
    /// Why the page is not as the settings say, if it is not.
    pub failed: Option<String>,
}

/// Makes the page as the settings say, `wanted`, after the one `before`:
/// once that one's ports are closed, has the tailnet hand them to the
/// phone no more, and serves the page anew when the settings turn it on.
/// Answers what became of it. It runs apart from the daemon's loop, as
/// `tailscale` may take seconds to answer, telling the daemon of the
/// phones that come on `internal`.
pub async fn remake(
    before: Option<Stopped>,
    wanted: Option<Config>,
    internal: UnboundedSender<Internal>,
    telemetry: Telemetry,
) -> Made {
    let mut made = Made {
        serving: None,
        unserved: Vec::new(),
        failed: None,
    };
    if let Some(Stopped { ended, handed }) = before {
        for task in ended {
            let _ = task.await;
        }
        if !handed.is_empty() {
            match tokio::task::spawn_blocking(move || tailnet::unserve_all(&handed)).await {
                Ok((unserved, failed)) => {
                    for port in &unserved {
                        tracing::info!(port, "the tailnet hands the port to the phone no more");
                    }
                    made.unserved = unserved;
                    made.failed = failed;
                }
                Err(error) => made.failed = Some(format!("cannot ask tailscale: {error}")),
            }
        }
    }
    if let Some(why) = &made.failed {
        tracing::warn!("the tailnet still serves the phone: {why}");
    }
    if let Some(config) = wanted {
        match start(config, internal, telemetry).await {
            Ok(serving) => made.serving = Some(serving),
            // As when another Cox, run from elsewhere, serves its phone
            // there.
            Err(error) => {
                tracing::warn!("the phone is not served: {error:#}");
                let why = format!("{error:#}");
                made.failed = Some(match made.failed.take() {
                    Some(before) => format!("{why}; {before}"),
                    None => why,
                });
            }
        }
    }
    made
}

/// Serves the page as `config` says: listens for the phone, passes on to
/// it what is served on the Mac's own address, serves the folders agents
/// have served, and, when `config` leaves the tailnet to coxd, has it hand them
/// to the phone.
///
/// # Errors
///
/// When the secret cannot be had, or the page's port cannot be listened
/// on.
async fn start(
    config: Config,
    internal: UnboundedSender<Internal>,
    telemetry: Telemetry,
) -> anyhow::Result<Serving> {
    let Config { port, tailscale } = config;
    let link = crate::secret::kept(Kept::PhoneToken)?;
    let listener = listen(port).await?;
    tracing::info!(port, "coxd serves the phone");
    let pushes = Pushes::open()
        .inspect_err(|error| tracing::error!("nothing is pushed to the phones: {error:#}"))
        .ok();
    let phones = Rc::new(Phones::open(link, pushes));
    let mut tasks = Vec::new();
    let relayed = relay(port, &phones, tailscale, &mut tasks).await;
    let mocks = relayed.as_ref().and_then(|relayed| relayed.mocks.clone());
    if tailscale {
        tasks.push(tokio::task::spawn_local(follow_tailnet(
            port,
            relayed.as_ref().map(|relayed| Rc::clone(&relayed.ports)),
        )));
    }
    tasks.push(tokio::task::spawn_local(serve(
        listener,
        Rc::clone(&phones),
        relayed,
        internal,
        telemetry,
    )));
    Ok(Serving {
        config,
        phones,
        mocks,
        tasks,
    })
}

/// Starts the relay, which passes what is served on the Mac's own
/// address on to the phone, on the port after the page's `port`, to the
/// page's `phones`, and serves the folders an agent has served, on the
/// port after it, for it to pass them on too:
/// what it passes on, unless it cannot listen, with what serves them
/// added to `tasks`. With `tailscale`, the phone waits for the tailnet to
/// hand a port to the relay before it is told of it.
async fn relay(
    port: u16,
    phones: &Rc<Phones>,
    tailscale: bool,
    tasks: &mut Vec<JoinHandle<()>>,
) -> Option<Relayed> {
    let at = relay::port(port)?;
    let listener = listen(at)
        .await
        .inspect_err(|error| tracing::warn!("nothing is passed on to the phone: {error:#}"))
        .ok()?;
    let ports = Rc::new(relay::Ports::new(port, at, tailscale));
    tasks.push(tokio::task::spawn_local(relay::serve(
        listener,
        relay::Relay::new(Rc::clone(phones), port, Rc::clone(&ports)),
    )));
    let mocks = match mocks::port(port) {
        Some(mocks) => match listen(mocks).await {
            Ok(listener) => {
                let mocks = mocks::Mocks {
                    port: mocks,
                    served: Rc::default(),
                };
                tasks.push(tokio::task::spawn_local(mocks::serve(
                    listener,
                    mocks.clone(),
                )));
                ports.want(relay::Wanting::Mocks, [mocks.port].into());
                Some(mocks)
            }
            Err(error) => {
                tracing::warn!("the folders agents have served are not served: {error:#}");
                None
            }
        },
        None => None,
    };
    Some(Relayed { mocks, ports })
}

/// Serves the page on `listener` to the `phones`, telling the daemon, on
/// `internal`, of the phones that follow the chats, and pushing to them
/// what it says of the chats; the pages it frames being passed on by the
/// relay, as `relayed` has it, if they are (see [`relay`]). How long
/// each answer took, and how large it is, is recorded on `telemetry`,
/// under the pattern of what was asked for (see
/// [`instruments::route`]).
pub async fn serve(
    listener: TcpListener,
    phones: Rc<Phones>,
    relayed: Option<Relayed>,
    internal: UnboundedSender<Internal>,
    telemetry: Telemetry,
) {
    // What it started ends with it, the connections too: a page that
    // stopped answers no phone that came before.
    let mut connections = JoinSet::new();
    if let Some(pushes) = &phones.pushes {
        let (to, notices) = unbounded_channel();
        if internal.send(Internal::Push { to }).is_ok() {
            connections.spawn_local(push_all(Rc::clone(pushes), notices, telemetry.clone()));
        }
    }
    let page = Rc::new(Page {
        phones,
        internal,
        relayed,
        telemetry,
    });
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::error!("a phone could not come: {error}");
                continue;
            }
        };
        while connections.try_join_next().is_some() {}
        let page = Rc::clone(&page);
        connections.spawn_local(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let page = Rc::clone(&page);
                async move {
                    let since = Instant::now();
                    // A file asked for by a tag is counted as the file.
                    let path = request.uri().path();
                    let file = cox_phone_page::tagged(path).map_or(path, |(_, file)| file);
                    let route = instruments::route(file);
                    let packs = accepts_gzip(request.headers());
                    let answer = if request.method() == Method::POST {
                        page.posted(request).await
                    } else if request.uri().path() == "/content" {
                        page.content(&request).await
                    } else if request.uri().path() == "/entries" {
                        page.entries(&request).await
                    } else if request.uri().path() == "/pulse" {
                        page.pulse(&request).await
                    } else if request.uri().path() == "/changes" {
                        page.changes(&request).await
                    } else if request.uri().path() == "/pages" {
                        page.pages(&request).await
                    } else if request.uri().path() == "/stage" {
                        page.stage(&request).await
                    } else if request.uri().path() == "/stage/read" {
                        page.stage_read(&request).await
                    } else if request.uri().path() == "/stage/look" {
                        page.stage_look(&request).await
                    } else if request.uri().path() == "/diagram" {
                        page.diagram(&request).await
                    } else if map_asked(request.uri().path()).is_some() {
                        page.map(&request).await
                    } else if named_asked(request.uri().path(), TRACE_API).is_some() {
                        page.trace(&request).await
                    } else if named_asked(request.uri().path(), CONTRACT_API).is_some() {
                        page.contract(&request).await
                    } else if matches!(request.uri().path(), "/activity" | "/activity/timeline") {
                        page.activity(&request).await
                    } else if request.uri().path() == "/events" {
                        page.events(&request).await
                    } else {
                        page.answer(&request)
                    };
                    let answer = if packs { packed(answer).await } else { answer };
                    page.answered(route, since, &answer);
                    Ok::<_, Infallible>(answer)
                }
            });
            if let Err(error) = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
            {
                tracing::debug!("a phone's connection ended: {error}");
            }
        });
    }
}

/// The number of the last phone that followed the chats: one for every
/// page coxd serves, so that a phone of a page that stopped, as it goes,
/// is not taken for one of the page served after.
static LAST_PHONE: AtomicU64 = AtomicU64::new(0);

/// What a request that cannot be answered is answered instead: the
/// status, and why, as text.
type Refused = (StatusCode, &'static str);

/// What answers the phones.
struct Page {
    phones: Rc<Phones>,
    internal: UnboundedSender<Internal>,
    /// What the relay passes on to the phone, if it does.
    relayed: Option<Relayed>,
    /// Where what the page's answers took goes, if anywhere.
    telemetry: Telemetry,
}

/// What the relay passes on to the phone: the folders agents have served,
/// on a port of the Mac's own, if they are,
/// and the ports it passes on to.
pub struct Relayed {
    pub mocks: Option<mocks::Mocks>,
    pub ports: Rc<relay::Ports>,
}

impl Page {
    /// Records that the request counted under `route`, which came at
    /// `since`, has its answer, `answer`, and how large that is, unless
    /// it is the stream of events.
    fn answered(&self, route: &str, since: Instant, answer: &Response<Body>) {
        if !self.telemetry.on() {
            return;
        }
        let status = answer.status().as_u16().to_string();
        self.telemetry
            .seconds(Histogram::HttpDuration, since, &[route, &status]);
        if let Body::Whole(Some(bytes)) = answer.body() {
            self.telemetry
                .amount(Histogram::HttpResponseSize, bytes.len(), &[route, &status]);
        }
    }

    fn answer(&self, request: &Request<Incoming>) -> Response<Body> {
        let path = request.uri().path();
        if let Some(token) = path.strip_prefix("/pair/") {
            return self.pair(token);
        }
        if path == "/pair" {
            let link = request.uri().query().unwrap_or_default();
            return self.pair(pasted(link));
        }
        if !public(path) && !self.paired(request) {
            return answer(
                StatusCode::UNAUTHORIZED,
                "text/html; charset=utf-8",
                NOT_PAIRED,
            );
        }
        if path == "/push" {
            return match &self.phones.pushes {
                Some(pushes) => answer(
                    StatusCode::OK,
                    "application/json",
                    serde_json::json!({ "key": pushes.borrow().public_key() }).to_string(),
                ),
                None => answer(StatusCode::NOT_FOUND, TEXT, "coxd pushes nothing"),
            };
        }
        let version = text_asked(request, "v");
        let version = version.as_deref();
        if path == "/theme.css" {
            let look = answer(StatusCode::OK, "text/css; charset=utf-8", theme::css());
            return tagged(request.headers(), version, look);
        }
        if let Some(file) = path.strip_prefix("/media/") {
            return media(file, request.headers().get(header::RANGE));
        }
        if let Some(project) = path.strip_prefix("/project-icon/") {
            return project_icon(project);
        }
        if let Some(png) = home_icon::png(path) {
            let icon = answer(StatusCode::OK, "image/png", Bytes::from_static(png));
            return tagged(request.headers(), None, icon);
        }
        if path == CONTRACTS {
            return moved(request.uri().query());
        }
        if let Some(file) = path.strip_prefix("/map/") {
            return tagged(request.headers(), None, framed_page(crate::map::PAGE, file));
        }
        if let Some((tag, file)) = cox_phone_page::tagged(path) {
            return by_tag(request.headers(), tag, file);
        }
        if path == cox_phone_page::PAGE {
            let page = cox_phone_page::file(path).unwrap_or_default();
            let mut page = versioned(page, &tag_of(theme::css().as_bytes()));
            if self.telemetry.on() {
                page = page.replacen(UNTOLD, TOLD_TO_REPORT, 1);
            }
            let page = answer(StatusCode::OK, "text/html; charset=utf-8", page);
            let mut response = tagged(request.headers(), None, page);
            self.frame_relayed(request.headers(), &mut response);
            return response;
        }
        // By its path alone a phone gets what it asks for before it has
        // the page: what the page that pairs it names, and the service
        // worker. The rest it asks for by the page's tag.
        let by_path = path == cox_phone_page::WORKER || PUBLIC.contains(&path);
        match cox_phone_page::FILES
            .iter()
            .find(|(at, _, _)| *at == path && by_path)
        {
            Some((_, kind, text)) => {
                tagged(request.headers(), None, answer(StatusCode::OK, kind, *text))
            }
            None => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
        }
    }

    /// Lets the page frame what the relay passes on, at the Mac's name
    /// the page came for, with `headers`, on any port of it.
    fn frame_relayed(&self, headers: &hyper::HeaderMap, response: &mut Response<Body>) {
        let (Some(_), Some(name)) = (&self.relayed, relay::host_name(headers)) else {
            return;
        };
        let policy = format!("{PAGE_POLICY}; frame-src https://{name}:* http://{name}:*");
        if let Ok(policy) = HeaderValue::from_str(&policy) {
            response
                .headers_mut()
                .insert(header::CONTENT_SECURITY_POLICY, policy);
        }
    }

    /// The pages the chat `request` names, `?kept=<number>`, has for the
    /// human to try, as JSON, each its name, the port of the Mac's own
    /// address it is served on, which the relay passes on at the same
    /// port of the Mac's name, and its path there: the pages of its
    /// stage served on the Mac's own address, as a web app being made
    /// is. Told once the tailnet hands their ports to the relay, or after
    /// a while, if it does not.
    async fn pages(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let Some(relayed) = &self.relayed else {
            return answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "pages": [] }).to_string(),
            );
        };
        let staged = match self.staged(WhoseFolder::Chat(key)).await {
            Ok(staged) => staged,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let folder = staged.folder;
        let mut pages = Vec::new();
        let mut ports = BTreeSet::new();
        let mut stage = BTreeSet::new();
        for tab in staged.tabs.tabs {
            let KeptTab::Page {
                url: address,
                title,
            } = tab
            else {
                continue;
            };
            let Some((port, path)) = relay::on_the_mac(&address) else {
                continue;
            };
            stage.insert(port);
            let name = if title.is_empty() { address } else { title };
            pages.push(serde_json::json!({ "name": name, "port": port, "path": path }));
        }
        relayed
            .ports
            .want(relay::Wanting::Stage(folder), stage.clone());
        ports.extend(stage);
        ports.retain(|port| relayed.ports.passes(*port));
        pages.retain(|page| {
            page["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .is_some_and(|port| ports.contains(&port))
        });
        relayed.ports.until_served(&ports).await;
        answer(
            StatusCode::OK,
            "application/json",
            serde_json::json!({ "pages": pages }).to_string(),
        )
    }

    /// The stage of the folder `of` names, as coxd keeps it, or the
    /// answer to a request that names a chat or a project there is none
    /// of.
    async fn staged(&self, of: WhoseFolder) -> Result<Staged, Refused> {
        let (asked, staged) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Tabs { of, answer: asked })
            .is_err()
        {
            return Err((StatusCode::SERVICE_UNAVAILABLE, "coxd is stopping"));
        }
        match self.telemetry.waited("tabs", staged).await {
            Ok(Some(staged)) => Ok(staged),
            _ => Err((StatusCode::NOT_FOUND, "No such chat or project")),
        }
    }

    /// Whose folder `request` asks about: the project it names,
    /// `?project=<number>`, or else where the chat it names works,
    /// `?kept=<number>`; or the answer to a request that names neither,
    /// or a chat there is none of.
    async fn whose(&self, request: &Request<Incoming>) -> Result<WhoseFolder, Refused> {
        match project_asked(request) {
            Some(project) => Ok(WhoseFolder::Project(project)),
            None => self.chat_named(request).await.map(WhoseFolder::Chat),
        }
    }

    /// What the tool call, or the permission request, `request` names
    /// shows, `?kept=<number>&at=<place>`, as JSON, `{"content": [...]}`,
    /// which the stream of events leaves out (see [`for_the_phone`]).
    async fn content(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(at) = place_asked(request) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No place");
        };
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let (asked, content) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Content {
                key,
                at,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(content)) = self.telemetry.waited("content", content).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Nothing there");
        };
        answer(
            StatusCode::OK,
            "application/json",
            serde_json::json!({ "content": content }).to_string(),
        )
    }

    /// The entries before `before=<n>` of the conversation of the chat
    /// `request` names, `?kept=<number>`, as JSON, the last [`TAIL`] of them
    /// at most, as the phone reads back through a long one: where they
    /// start, `from`, and each with its place, as [`for_the_phone`] tells
    /// them, and, as `times`, when each was first said, with its place, of
    /// those that is known of.
    async fn entries(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(before) = number_asked(request, "before") else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No place");
        };
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let from = before.saturating_sub(TAIL);
        let (asked, entries) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Entries {
                key,
                from,
                to: before,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(entries)) = self.telemetry.waited("entries", entries).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        let times: Vec<(usize, i64)> = entries
            .iter()
            .zip(from..)
            .filter_map(|((_, said), at)| Some((at, (*said)?)))
            .collect();
        let told = entries
            .into_iter()
            .zip(from..)
            .map(|((entry, _), at)| Ok(serde_json::json!([at, told_entry(entry)?])))
            .collect::<serde_json::Result<Vec<_>>>();
        match told {
            Ok(told) => answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "from": from, "entries": told, "times": times }).to_string(),
            ),
            Err(error) => answer(
                StatusCode::INTERNAL_SERVER_ERROR,
                TEXT,
                format!("The entries cannot be told: {error}"),
            ),
        }
    }

    /// The wakes of the standing thread in the span of time `request`
    /// names, `?from=<ms>&to=<ms>`, in milliseconds since the epoch, as
    /// JSON, as the window's float is told them for its ruler (see
    /// [`super::wire::Pulse`]).
    async fn pulse(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let time = |name| text_asked(request, name).and_then(|at| at.parse::<i64>().ok());
        let (Some(from), Some(to)) = (time("from"), time("to")) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No span");
        };
        let (asked, pulse) = tokio::sync::oneshot::channel();
        let sent = self.internal.send(Internal::Pulse {
            from,
            to,
            answer: asked,
        });
        if sent.is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(pulse) = self.telemetry.waited("pulse", pulse).await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        match serde_json::to_string(&pulse) {
            Ok(told) => answer(StatusCode::OK, "application/json", told),
            Err(error) => answer(
                StatusCode::INTERNAL_SERVER_ERROR,
                TEXT,
                format!("The wakes cannot be told: {error}"),
            ),
        }
    }

    /// What changed where the chat `request` names works, `?kept=<number>`,
    /// as JSON, as the window's "Changes" tab shows it (see
    /// [`told_changes`]).
    async fn changes(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let (asked, folder) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Folder {
                of: WhoseFolder::Chat(key),
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(folder)) = self.telemetry.waited("folder", folder).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        match tokio::task::spawn_blocking(move || cox_git::changes::read(&folder)).await {
            Ok(Ok(diff)) => answer(
                StatusCode::OK,
                "application/json",
                told_changes(&diff).to_string(),
            ),
            Ok(Err(error)) => answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "error": error }).to_string(),
            ),
            Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        }
    }

    /// The Mermaid diagram `request` holds, `?source=<source>`, as an SVG
    /// in the window's colors, as the window draws it (see
    /// [`crate::diagram`]).
    async fn diagram(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let query = request.uri().query().unwrap_or_default();
        let Some(source) = url::form_urlencoded::parse(query.as_bytes())
            .find_map(|(name, value)| (name == "source").then(|| value.into_owned()))
        else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No diagram");
        };
        let mut response = drawn(source).await;
        if response.status() == StatusCode::OK {
            // The same source draws the same diagram.
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=86400"),
            );
        }
        response
    }

    /// The map of the project `request` names, `?project=<number>`, or
    /// of where the chat it names works, `?kept=<number>`, as JSON, as
    /// the window's Map page is told it:
    /// the project's first, or the one the path names after `api/map/`,
    /// drawn again after a failed index when the path says `again/`
    /// before the name (see [`map_asked`]); without the map when the
    /// query gives the tag of the map the page has, `seen=<tag>`, and it
    /// is the same; or the detail of the type the query names,
    /// `detail=<id>` (see [`crate::map::Part`]).
    async fn map(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some((name, again)) = map_asked(request.uri().path()) else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        };
        let of = match self.whose(request).await {
            Ok(of) => of,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let part = match text_asked(request, "detail") {
            Some(id) => crate::map::Part::Type(id),
            None => crate::map::Part::Outline {
                seen: text_asked(request, "seen"),
            },
        };
        let (asked, drawn) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Map {
                of,
                name,
                again,
                part,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(told)) = self.telemetry.waited("map", drawn).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat or project");
        };
        answer(StatusCode::OK, "application/json", told)
    }

    /// The trace the path names after `api/trace/`, of the project
    /// `request` names (see [`Self::whose`]), read and drawn as JSON (see [`crate::trace::told`]); without the trace when the query
    /// gives the tag of what the page has, `seen=<tag>`, and it is the
    /// same.
    async fn trace(&self, request: &Request<Incoming>) -> Response<Body> {
        let (asked_for, _, folder) = match self.named(request, TRACE_API).await {
            Ok(named) => named,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let Asked::Named(name) = asked_for else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        };
        let seen = text_asked(request, "seen");
        told_as_json(move || {
            serde_json::to_string(&crate::trace::told(&folder, &name, seen.as_deref()))
        })
        .await
    }

    /// The contracts of the project `request` names (see
    /// [`Self::whose`]), as JSON, as the window's Map page is told them (see [`crate::contract::listed`]); or the one the
    /// path names after `api/contract/`, with its evidence (see
    /// [`crate::contract::told`]), without either when the query's
    /// `seen=<tag>` is the tag still. A contract that wants a map drawn
    /// has coxd draw it, and is answered at once, without it.
    async fn contract(&self, request: &Request<Incoming>) -> Response<Body> {
        let (asked_for, of, folder) = match self.named(request, CONTRACT_API).await {
            Ok(named) => named,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let seen = text_asked(request, "seen");
        let internal = self.internal.clone();
        told_as_json(move || match asked_for {
            Asked::Listed => {
                serde_json::to_string(&crate::contract::listed(&folder, seen.as_deref()))
            }
            Asked::Named(name) => {
                let told = crate::contract::told(&folder, &name, seen.as_deref());
                if let Some(map) = &told.map_wanted
                    && crate::contract::map_due(&folder, map)
                {
                    // Dropped: the page asks again, and is told from what
                    // the drawing kept.
                    let (answer, _) = tokio::sync::oneshot::channel();
                    let _ = internal.send(Internal::Map {
                        of,
                        name: Some(map.clone()),
                        again: false,
                        part: crate::map::Part::Nothing,
                        answer,
                    });
                }
                serde_json::to_string(&told)
            }
        })
        .await
    }

    /// What a page asks for under `api` at `request`'s path, whose folder
    /// its query names (see [`Self::whose`]), and that folder; or the
    /// answer to a phone that is not paired, to a path that asks for
    /// nothing of `api`, or to a chat or a project there is none of.
    async fn named(
        &self,
        request: &Request<Incoming>,
        api: &str,
    ) -> Result<(Asked, WhoseFolder, PathBuf), Refused> {
        if !self.paired(request) {
            return Err((StatusCode::UNAUTHORIZED, "Not paired"));
        }
        let Some(asked_for) = named_asked(request.uri().path(), api) else {
            return Err((StatusCode::NOT_FOUND, "Not found"));
        };
        let of = self.whose(request).await?;
        let (asked, folder) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Folder { of, answer: asked })
            .is_err()
        {
            return Err((StatusCode::SERVICE_UNAVAILABLE, "coxd is stopping"));
        }
        let Ok(Some(folder)) = self.telemetry.waited("folder", folder).await else {
            return Err((StatusCode::NOT_FOUND, "No such chat or project"));
        };
        Ok((asked_for, of, folder))
    }

    /// How the chats stand, as coxd lists them, and what the agent of
    /// each at work, or asking, does now and asks, by its key, or nothing
    /// while coxd stops.
    async fn standing(&self) -> Option<(activity::Told, Vec<(u64, crate::commands::Now)>)> {
        let (asked, standing) = tokio::sync::oneshot::channel();
        self.internal
            .send(Internal::Activity { answer: asked })
            .ok()?;
        self.telemetry.waited("activity", standing).await.ok()
    }

    /// What goes on in every project, as JSON, as the window's Activity
    /// page of the home is told it (see [`activity::told`]), from the
    /// chats as coxd lists them, whether a window is open or not; or, at
    /// `/activity/timeline`, the story of the chat `request` names,
    /// `?kept=<number>` (see [`activity::timeline`]), null when coxd
    /// keeps nothing of it.
    async fn activity(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let of = if request.uri().path() == "/activity/timeline" {
            match self.chat_named(request).await {
                Ok(key) => Some(key),
                Err((status, why)) => return answer(status, TEXT, why),
            }
        } else {
            None
        };
        let Some((told, now)) = self.standing().await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        let read = move || match of {
            None => activity::told(&told, &told.home, &|key| {
                now.iter()
                    .find(|(chat, _)| *chat == key)
                    .map(|(_, now)| now.clone())
            }),
            Some(key) => told
                .chats
                .iter()
                .find(|chat| chat.key == key)
                .and_then(|chat| chat.kept)
                .map_or(serde_json::Value::Null, |chat| {
                    activity::timeline(&told, &activity::Of { chat })
                }),
        };
        match blocking(read).await {
            Ok(told) => answer(StatusCode::OK, "application/json", told.to_string()),
            Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        }
    }

    /// Has the chat kept as `kept` go on from where its turn was cut off,
    /// or, with a pull request in `body`, as `{"repo": ..., "number":
    /// ...}`, fix the CI of that pull request, which its agent opened: by
    /// the line the window's Activity page would have it sent, as the
    /// human's, unless that page would send none (see
    /// [`activity::resume`] and [`activity::fix`]).
    async fn say(&self, kept: Option<i64>, body: Option<&[u8]>) -> Response<Body> {
        #[derive(serde::Deserialize)]
        struct Pull {
            repo: String,
            number: u64,
        }
        let pull = match body.map(serde_json::from_slice::<Pull>) {
            None => None,
            Some(Ok(pull)) => Some(pull),
            Some(Err(_)) => return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood"),
        };
        let Some(kept) = kept else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No chat");
        };
        let Some(key) = self.key_of(kept).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        let Some((told, _)) = self.standing().await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        let (say, refused) = match pull {
            Some(Pull { repo, number }) => (
                activity::fix(&told, &activity::Fix { key, repo, number }),
                "Its CI did not fail, or another chat opened it",
            ),
            None => (
                activity::resume(&told, &activity::Resume { key }),
                "Its turn was not cut off, or it is at work, or asks you something",
            ),
        };
        let Some(say) = say else {
            return answer(StatusCode::CONFLICT, TEXT, refused);
        };
        let message = ToDaemon::Submit {
            key: say.key,
            text: say.text,
            attached: Vec::new(),
            step: say.step,
        };
        if self.internal.send(Internal::Act { message }).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }

    /// Does what the page posted, as `request` says it, from the page
    /// itself: at `/act`, what the human did on it, in the chat the query
    /// names, if it is done in one; at `/activity/resume` and
    /// `/activity/fix`, what its Activity has a chat do (see
    /// [`Self::say`]); at `/push`, where to
    /// push to the phone; at `/push/end`, where to push no more; at
    /// `/picture`, a picture to keep for a line (see [`picture`]); and at
    /// `/telemetry`, what the page measured of itself, which coxd takes
    /// only while it sends its own (see [`Telemetry::report`]).
    async fn posted(&self, request: Request<Incoming>) -> Response<Body> {
        if !self.paired(&request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        if !from_the_page(&request) {
            return answer(StatusCode::FORBIDDEN, TEXT, "Not from the page");
        }
        let path = request.uri().path().to_owned();
        let kept = chat_asked(&request);
        let reports = path == "/telemetry";
        if reports && !self.telemetry.on() {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        }
        let client = client_of(request.headers());
        let named = text_asked(&request, "name");
        let (most, too_long) = match path.as_str() {
            "/telemetry" => (MOST_REPORT, "Too long".to_owned()),
            "/picture" => (MOST_PICTURE, Unfit::TooBig.to_string()),
            _ => (MOST, "Too long".to_owned()),
        };
        let body = http_body_util::Limited::new(request.into_body(), most);
        let Ok(body) = http_body_util::BodyExt::collect(body).await else {
            return answer(StatusCode::PAYLOAD_TOO_LARGE, TEXT, too_long);
        };
        let body = body.to_bytes();
        match path.as_str() {
            "/act" => self.act(kept, &body).await,
            "/picture" => picture(named, body).await,
            "/activity/resume" => self.say(kept, None).await,
            "/activity/fix" => self.say(kept, Some(&body)).await,
            "/push" => self.subscribe(&body),
            "/push/end" => self.unsubscribe(&body),
            "/telemetry" => {
                self.telemetry.report(&body, client);
                answer(StatusCode::NO_CONTENT, TEXT, "")
            }
            _ => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
        }
    }

    /// Pushes to the phone where `body` says, a `PushSubscription` as
    /// JSON, from now on.
    fn subscribe(&self, body: &[u8]) -> Response<Body> {
        let Some(pushes) = &self.phones.pushes else {
            return answer(StatusCode::NOT_FOUND, TEXT, "coxd pushes nothing");
        };
        let Ok(subscription) = serde_json::from_slice::<Subscription>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        let service = push::service(&subscription.endpoint);
        match pushes.borrow_mut().subscribe(subscription) {
            Ok(()) => {
                tracing::info!(service, "a phone asked to be told of the chats");
                answer(StatusCode::NO_CONTENT, TEXT, "")
            }
            Err(why) => answer(StatusCode::BAD_REQUEST, TEXT, why),
        }
    }

    /// Pushes no more where `body` says, `{"endpoint": ...}`.
    fn unsubscribe(&self, body: &[u8]) -> Response<Body> {
        #[derive(serde::Deserialize)]
        struct Ended {
            endpoint: String,
        }
        let Some(pushes) = &self.phones.pushes else {
            return answer(StatusCode::NOT_FOUND, TEXT, "coxd pushes nothing");
        };
        let Ok(ended) = serde_json::from_slice::<Ended>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        pushes.borrow_mut().unsubscribe(&ended.endpoint);
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }

    /// Does what the human did on the page, as `body` says it, a
    /// [`ToDaemon`] as JSON, as the window would: only what the page
    /// does, and what it does in a chat, in the chat kept as `kept`,
    /// whichever key the page says.
    async fn act(&self, kept: Option<i64>, body: &[u8]) -> Response<Body> {
        let Ok(mut message) = serde_json::from_slice::<ToDaemon>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        match done_on_the_page(&mut message) {
            None => return answer(StatusCode::FORBIDDEN, TEXT, "Not done from the phone"),
            Some(Done::Apart) => {}
            Some(Done::In(key)) => {
                let Some(kept) = kept else {
                    return answer(StatusCode::BAD_REQUEST, TEXT, "No chat");
                };
                let Some(found) = self.key_of(kept).await else {
                    return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
                };
                *key = found;
            }
        }
        if self.internal.send(Internal::Act { message }).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }

    /// Pairs the phone that opened `/pair/<token>`, when the link with
    /// `token` pairs phones: hands it a secret of its own, in a cookie it
    /// keeps as long as it stays paired.
    fn pair(&self, token: &str) -> Response<Body> {
        let Some(secret) = self.phones.pair(token) else {
            return answer(
                StatusCode::FORBIDDEN,
                "text/html; charset=utf-8",
                NOT_PAIRED,
            );
        };
        let mut response = answer(StatusCode::SEE_OTHER, TEXT, "Paired");
        let headers = response.headers_mut();
        headers.insert(header::LOCATION, HeaderValue::from_static("/"));
        let cookie = format!(
            "{COOKIE}={}; Path=/; Max-Age={}; HttpOnly; Secure; SameSite=Strict",
            secret.told(),
            phones::PAIRED_FOR,
        );
        if let Ok(cookie) = HeaderValue::from_str(&cookie) {
            headers.insert(header::SET_COOKIE, cookie);
        }
        response
    }

    /// Whether `request` is the human's (see [`Phones::paired`]).
    fn paired(&self, request: &Request<Incoming>) -> bool {
        self.phones.paired(request.headers())
    }

    /// The key of the chat named, in the query of `request`, by the number
    /// it is kept by, or the answer to a request that names none, or a
    /// chat there is none of.
    async fn chat_named(&self, request: &Request<Incoming>) -> Result<u64, Refused> {
        let Some(kept) = chat_asked(request) else {
            return Err((StatusCode::BAD_REQUEST, "No chat"));
        };
        self.key_of(kept)
            .await
            .ok_or((StatusCode::NOT_FOUND, "No such chat"))
    }

    /// The key of the chat kept as `kept`, as coxd says it, or nothing of
    /// a chat there is none of.
    async fn key_of(&self, kept: i64) -> Option<u64> {
        let (asked, key) = tokio::sync::oneshot::channel();
        self.internal
            .send(Internal::Key {
                number: kept,
                answer: asked,
            })
            .ok()?;
        self.telemetry.waited("key", key).await.ok().flatten()
    }

    /// The key of the standing thread, which coxd makes if there was
    /// none, or nothing when it cannot.
    async fn standing_key(&self) -> Option<u64> {
        let (asked, key) = tokio::sync::oneshot::channel();
        self.internal
            .send(Internal::Standing { answer: asked })
            .ok()?;
        self.telemetry.waited("standing", key).await.ok().flatten()
    }

    /// The stream of events of a phone that follows the chats, watching
    /// the conversation of the chat `request` names, `?kept=<number>`, if
    /// it names one there is, or that of the standing thread, made if
    /// there was none, when it asks for it, `?standing`.
    async fn events(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(
                StatusCode::UNAUTHORIZED,
                "text/html; charset=utf-8",
                NOT_PAIRED,
            );
        }
        let chat = match chat_asked(request) {
            Some(kept) => self.key_of(kept).await,
            None if text_asked(request, "standing").is_some() => self.standing_key().await,
            None => None,
        };
        let holds = number_asked(request, "from").unwrap_or(usize::MAX);
        let listed = text_asked(request, "listed");
        let held = text_asked(request, "held");
        let id = LAST_PHONE.fetch_add(1, Ordering::Relaxed) + 1;
        let (phone, told) = unbounded_channel();
        let came = self.internal.send(Internal::View { id, phone }).is_ok()
            && self
                .internal
                .send(Internal::ViewChat { id, key: chat })
                .is_ok();
        if !came {
            return answer(
                StatusCode::SERVICE_UNAVAILABLE,
                "text/plain; charset=utf-8",
                "coxd is stopping",
            );
        }
        let events = Events {
            told,
            opened: false,
            holds,
            held,
            listed,
            page: Some(page_tag()),
            gzip: None,
            beat: tokio::time::interval(BEAT),
            id,
            internal: self.internal.clone(),
            telemetry: self.telemetry.clone(),
        };
        let mut response = Response::new(Body::Events(Box::new(events)));
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        );
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

/// Runs `read`, which reads what coxd keeps, on a thread that may wait
/// for it, keeping what lasts where this thread was told to, if it was
/// (see [`storage::keep_on_this_thread`]).
async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let data = storage::kept_on_this_thread();
    tokio::task::spawn_blocking(move || {
        if data.is_none() {
            return read();
        }
        storage::keep_on_this_thread(data);
        let read = read();
        storage::keep_on_this_thread(None);
        read
    })
    .await
}

/// The Mermaid diagram `source`, as an SVG in the window's colors, or why
/// it cannot be drawn.
async fn drawn(source: String) -> Response<Body> {
    // Drawing it reads the system's fonts the first time.
    match tokio::task::spawn_blocking(move || crate::diagram::svg(&source)).await {
        Ok(Ok(svg)) => answer(StatusCode::OK, "image/svg+xml", svg),
        Ok(Err(error)) => answer(StatusCode::UNPROCESSABLE_ENTITY, TEXT, format!("{error:#}")),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// The most lines of what changed the phone is told, in all: the files
/// past them are told by their paths and counts alone, as the window's
/// tab would scroll to them.
const MOST_LINES: usize = 4000;

/// What changed, as `diff` says it, as the page is told it: what the
/// files changed since, and each file, with how it changed, the lines it
/// gained and lost, and its lines, but past [`MOST_LINES`], where a file
/// is `cut` instead.
fn told_changes(diff: &cox_git::changes::Diff) -> serde_json::Value {
    use cox_git::changes::Kind;
    let mut left = MOST_LINES;
    let files: Vec<_> = diff
        .files
        .iter()
        .map(|file| {
            let cut = file.lines.len() > left;
            let lines: Vec<_> = if cut {
                Vec::new()
            } else {
                left -= file.lines.len();
                file.lines
                    .iter()
                    .map(|line| {
                        let kind = match line.kind {
                            Kind::Stretch => "stretch",
                            Kind::Same => "same",
                            Kind::Added => "added",
                            Kind::Removed => "removed",
                        };
                        serde_json::json!({
                            "kind": kind,
                            "old": line.old,
                            "new": line.new,
                            "text": line.text,
                        })
                    })
                    .collect()
            };
            serde_json::json!({
                "path": file.path,
                "was": file.was,
                "how": file.how.letter().to_string(),
                "binary": file.binary,
                "added": file.added,
                "removed": file.removed,
                "cut": cut,
                "lines": lines,
            })
        })
        .collect();
    serde_json::json!({ "since": diff.since.said(), "files": files })
}

/// How long what the page does may be, as a line sent, at most.
const MOST: usize = 256 * 1024;

/// How long a picture the page uploads may be, at most: a photo as a
/// phone's camera writes it, which is some 3 MB at 12 megapixels and
/// some 20 MB at 48 or 50, with room to spare.
/// [`crate::media::keep_picture`] then makes it as small as an agent
/// takes.
const MOST_PICTURE: usize = 32 * 1024 * 1024;

/// How long a report of what the page measured may be, at most: a page
/// reports a few hundred measurements at most, of some thirty bytes each.
const MOST_REPORT: usize = 32 * 1024;

/// The `<html>` tag of the page's file, as it is kept.
const UNTOLD: &str = "<html lang=\"en\">";

/// That tag when coxd tells the page to report what it measures of
/// itself.
const TOLD_TO_REPORT: &str = "<html lang=\"en\" data-telemetry>";

/// The kind of phone that sent `headers`, as its browser names itself: a
/// value of [`instruments::CLIENT`], or [`instruments::OTHER`].
fn client_of(headers: &hyper::HeaderMap) -> &'static str {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        .unwrap_or_default();
    if agent.contains("iPhone") || agent.contains("iPad") {
        "ios"
    } else if agent.contains("Android") {
        "android"
    } else {
        instruments::OTHER
    }
}

/// The type of the answers in words.
const TEXT: &str = "text/plain; charset=utf-8";

/// Pushes each of the `notices` to the phones that asked, forgetting a
/// phone whose push service says it is gone.
async fn push_all(
    pushes: Rc<RefCell<Pushes>>,
    mut notices: UnboundedReceiver<Notice>,
    telemetry: Telemetry,
) {
    while let Some(notice) = notices.recv().await {
        let ready = pushes.borrow().pushes(&notice);
        let chat = notice.kept.map(ChatId::number);
        for ready in ready {
            let pushes = Rc::clone(&pushes);
            let telemetry = telemetry.clone();
            tokio::task::spawn_local(async move {
                let endpoint = ready.endpoint.clone();
                let service = push::service(&endpoint);
                let went = tokio::task::spawn_blocking(move || push::send(&ready)).await;
                let result = match &went {
                    Ok(Pushed::Done) => "done",
                    Ok(Pushed::Gone) => "gone",
                    Ok(Pushed::Failed(_)) | Err(_) => "failed",
                };
                telemetry.count(Counter::PushSends, &[result]);
                match went {
                    Ok(Pushed::Done) => tracing::info!(service, chat, "pushed"),
                    Ok(Pushed::Gone) => {
                        tracing::info!(service, "a phone takes pushes no more");
                        pushes.borrow_mut().unsubscribe(&endpoint);
                    }
                    Ok(Pushed::Failed(why)) => tracing::error!(service, "cannot push: {why}"),
                    Err(error) => tracing::error!(service, "cannot push: {error}"),
                }
            });
        }
    }
}

/// Whether `request` comes from the page itself, and not from another
/// page that the phone's browser, or the Mac's, has open: the page says
/// so in a header of its own, which another page could send only after
/// asking, as browsers have it, and which nothing here answers; and
/// where the browser says which page it comes from, it is this one.
fn from_the_page(request: &Request<Incoming>) -> bool {
    let headers = request.headers();
    let said = headers.get("x-cox").is_some_and(|said| said == "phone");
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok());
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let same_origin = match origin {
        None => true,
        Some(origin) => origin
            .split_once("://")
            .is_some_and(|(_, at)| Some(at) == host),
    };
    said && same_origin
}

/// Keeps the picture `body` holds for the human's next line, and answers
/// what hands it to an agent, an [`Attachment`] as JSON, labelled `name`,
/// as the file the human picked is named, or by its size; or why it is
/// not kept, in words for the human.
async fn picture(name: Option<String>, body: Bytes) -> Response<Body> {
    let kept = match blocking(move || crate::media::keep_picture(&body)).await {
        Ok(kept) => kept,
        Err(error) => Err(Unfit::NotKept(error.to_string())),
    };
    let picture = match kept {
        Ok(picture) => picture,
        Err(unfit) => {
            let status = match unfit {
                Unfit::NoPicture => StatusCode::BAD_REQUEST,
                Unfit::TooBig => StatusCode::PAYLOAD_TOO_LARGE,
                Unfit::NotRead(_) | Unfit::NotKept(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            return answer(status, TEXT, unfit.to_string());
        }
    };
    let label = name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            let (width, height) = picture.size();
            format!("Picture {width}×{height}")
        });
    match serde_json::to_string(&Attachment::picture(label, picture)) {
        Ok(handed) => answer(StatusCode::OK, "application/json", handed),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// Whether the page may hand `attachment` with a line: only a picture
/// alone that Cox keeps a copy of, as coxd answers the page one it
/// uploaded (see [`picture`]). What the window hands besides, as the
/// lines of a file, coxd would take from the page unchecked.
fn handed_on_the_page(attachment: &Attachment) -> bool {
    attachment.picture.as_ref().is_some_and(|picture| {
        *attachment == Attachment::picture(attachment.label.clone(), picture.clone())
            && crate::media::block_of(picture).is_some_and(|(copy, _)| copy.is_file())
    })
}

/// What the phone does, as its page does it.
enum Done<'a> {
    /// In the chat whose key it holds.
    In(&'a mut u64),
    /// In no chat, as opening one.
    Apart,
}

/// What the phone does in `message`, if it may: what its page does, and
/// nothing of the window's own, as what the stage carried out, or a line
/// with anything handed but what the page hands (see
/// [`handed_on_the_page`]).
fn done_on_the_page(message: &mut ToDaemon) -> Option<Done<'_>> {
    match message {
        ToDaemon::Submit { key, attached, .. } => attached
            .iter()
            .all(handed_on_the_page)
            .then_some(Done::In(key)),
        ToDaemon::Choose { key, .. }
        | ToDaemon::AnswerQuestion { key, .. }
        | ToDaemon::TakeBack { key, .. }
        | ToDaemon::Stop { key }
        | ToDaemon::SetGoal { key, .. }
        | ToDaemon::AnswerProposal { key, .. }
        | ToDaemon::ChangeProposal { key, .. }
        | ToDaemon::AnswerKeep { key, .. }
        | ToDaemon::Set { key, .. }
        | ToDaemon::SwitchAgent { key, .. }
        | ToDaemon::Resolve { key, .. }
        | ToDaemon::Archive { key, .. } => Some(Done::In(key)),
        ToDaemon::NewChat { .. }
        | ToDaemon::NewProjectAside
        | ToDaemon::Unbook { .. }
        | ToDaemon::Habit(_) => Some(Done::Apart),
        _ => None,
    }
}

/// The path of `parts`, each as a URL has it, as `/a%20b/c.html`.
fn path_of<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut url = url::Url::parse("http://mac/").expect("an address");
    if let Ok(mut path) = url.path_segments_mut() {
        path.clear().extend(parts);
    }
    url.path().to_owned()
}

/// The chat the query of `request` names by the number it is kept by,
/// `kept=<number>`.
fn chat_asked(request: &Request<Incoming>) -> Option<i64> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find_map(|(name, value)| (name == "kept").then(|| value.parse::<i64>().ok()))
        .flatten()
}

/// The project the query of `request` names, `project=<number>`, by the
/// number it is kept by, as the page lists it.
fn project_asked(request: &Request<Incoming>) -> Option<ProjectId> {
    serde_json::from_str(&text_asked(request, "project")?).ok()
}

/// The place in a conversation the query of `request` names, `at=<n>`.
fn place_asked(request: &Request<Incoming>) -> Option<usize> {
    number_asked(request, "at")
}

/// The number the query of `request` gives `name`, as `before=<n>`.
fn number_asked(request: &Request<Incoming>, name: &str) -> Option<usize> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find_map(|(one, value)| (one == name).then(|| value.parse::<usize>().ok()))
        .flatten()
}

/// The text the query of `request` gives `name`, as `seen=<tag>`.
fn text_asked(request: &Request<Incoming>, name: &str) -> Option<String> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find_map(|(one, value)| (one == name).then(|| value.into_owned()))
}

/// The secret in the query `link=<link>` of the form a phone pastes the
/// link in: its last 64 characters, as they end the link.
fn pasted(query: &str) -> &str {
    let link = query
        .strip_prefix("link=")
        .unwrap_or(query)
        .trim_end_matches(['+', '/']);
    link.get(link.len().saturating_sub(64)..)
        .unwrap_or_default()
}

/// The map the phone's Map page asks for at `path`, under [`MAP_API`]:
/// the map's name, if the path names one, and whether to draw it again
/// after a failed index, as the window's stage has them at
/// `cox://api/map[/again]/<name>`; or nothing of a path that is not of
/// a map.
fn map_asked(path: &str) -> Option<(Option<String>, bool)> {
    let rest = path.strip_prefix(MAP_API)?;
    if rest.is_empty() {
        return Some((None, false));
    }
    let rest = rest.strip_prefix('/')?;
    let (again, name) = match rest.strip_prefix("again/") {
        Some(name) => (true, name),
        None => (false, rest),
    };
    if name.contains('/') {
        return None;
    }
    let name = (!name.is_empty()).then(|| cox_core::address::percent_decoded(name));
    Some((name, again))
}

/// Where the Map page reads its map, beside itself, at `/map/`.
const MAP_API: &str = "/map/api/map";

/// Where it reads the contracts, and a trace.
const CONTRACT_API: &str = "/map/api/contract";
const TRACE_API: &str = "/map/api/trace";

/// Where the Contracts page was, which a phone's page open since before
/// the Map page had the contracts still opens.
const CONTRACTS: &str = "/contract/";

/// The files of a page of the window's stage, each by its name.
type Files = &'static [(&'static str, &'static [u8])];

/// What the Map page asks for of the contracts or the traces.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// All of them, each glanced at.
    Listed,
    /// The one of this name, drawn.
    Named(String),
}

/// What a page asks for at `path` under `api`, as the window's stage has
/// it at `cox://api/contract[/<name>]` and `cox://api/trace/<name>`;
/// or nothing of a path that is not of `api`.
fn named_asked(path: &str, api: &str) -> Option<Asked> {
    let rest = path.strip_prefix(api)?;
    let name = if rest.is_empty() {
        rest
    } else {
        rest.strip_prefix('/')?
    };
    if name.contains('/') {
        return None;
    }
    Some(if name.is_empty() {
        Asked::Listed
    } else {
        Asked::Named(cox_core::address::percent_decoded(name))
    })
}

/// What `read` tells, read off the server's thread, as the JSON a page
/// asked for.
async fn told_as_json(
    read: impl FnOnce() -> serde_json::Result<String> + Send + 'static,
) -> Response<Body> {
    match blocking(read).await {
        Ok(Ok(told)) => answer(StatusCode::OK, "application/json", told),
        Ok(Err(error)) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// The file `file` of the page whose files are `page`, as the window's
/// stage serves it at the page's `cox:` address, and the window's colors beside it, as `theme.css`; the page itself for
/// none. The phone's page shows it in a frame, over the chat.
fn framed_page(page: Files, file: &str) -> Response<Body> {
    let file = if file.is_empty() { "index.html" } else { file };
    let mut response = if file == "theme.css" {
        answer(StatusCode::OK, "text/css; charset=utf-8", theme::css())
    } else {
        match page.iter().find(|(at, _)| *at == file) {
            Some((at, bytes)) => answer(StatusCode::OK, kind_of(at), Bytes::from_static(bytes)),
            None => return answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
        }
    };
    frameable(&mut response);
    response
}

/// Sends what opens the Contracts page with `query` to the Map page. The
/// browser keeps the hash, which says the contract as that page had it and
/// is not sent to coxd, so the query says whose it is.
fn moved(query: Option<&str>) -> Response<Body> {
    let mut response = answer(StatusCode::SEE_OTHER, TEXT, "Moved");
    let to = format!("/map/?{}&was=contract", query.unwrap_or_default());
    if let Ok(to) = HeaderValue::from_str(&to) {
        response.headers_mut().insert(header::LOCATION, to);
    }
    response
}

/// The type of a file of a page, by the end of its name.
fn kind_of(file: &str) -> &'static str {
    match file.rsplit_once('.').map(|(_, end)| end) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// Lets the phone's own page frame `response`, as it shows the Map page
/// over the chat; still no other page.
fn frameable(response: &mut Response<Body>) {
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(FRAMED_POLICY),
    );
}

/// The icon the human gave the project kept by the number `project`, as
/// the rail draws it, if it has one.
fn project_icon(project: &str) -> Response<Body> {
    match crate::project_icon::named(project).and_then(|path| std::fs::read(path).ok()) {
        Some(bytes) => answer(StatusCode::OK, "image/png", bytes),
        None => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
    }
}

/// An answer of `status`, holding `text` of the type `kind`.
/// The picture or the video shown in a conversation kept as `file`, or
/// the part of it `range` asks for, as a phone's browser asks to play a
/// video.
fn media(file: &str, range: Option<&HeaderValue>) -> Response<Body> {
    let Some((path, kind)) = crate::media::kept(file) else {
        return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
    };
    let Ok(bytes) = std::fs::read(path) else {
        return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
    };
    let length = bytes.len();
    let asked = range
        .and_then(|range| range.to_str().ok())
        .and_then(|range| ranged(range, length));
    let mut response = match asked {
        Some((start, end)) => {
            let mut response = answer(
                StatusCode::PARTIAL_CONTENT,
                kind,
                Bytes::from(bytes).slice(start..=end),
            );
            if let Ok(range) = HeaderValue::from_str(&format!("bytes {start}-{end}/{length}")) {
                response.headers_mut().insert(header::CONTENT_RANGE, range);
            }
            response
        }
        None => answer(StatusCode::OK, kind, bytes),
    };
    let headers = response.headers_mut();
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    // What a copy holds never changes: its name is what it holds.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(KEPT_BY_ITS_TAG),
    );
    response
}

/// The first and last byte a `Range` header asks for, of a file of
/// `length` bytes, if it asks for one range Cox serves.
fn ranged(range: &str, length: usize) -> Option<(usize, usize)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix: usize = suffix.parse().ok()?;
            (length.checked_sub(suffix.min(length))?, last)
        }
        (start, "") => (start.parse().ok()?, last),
        (start, end) => (start.parse().ok()?, end.parse::<usize>().ok()?.min(last)),
    };
    (start <= end).then_some((start, end))
}

/// Answers a phone that asks for the file at `file` by `tag`, with
/// `asked`, the headers of what it asked: by the tag of the page coxd
/// serves, the file, to keep and not ask for again, since another page
/// has another tag. By any other tag, as a page of a coxd before this
/// one names its files, it is sent on to the file by the tag the page
/// has now, and keeps nothing of that: the scripts of one page then all
/// come from this coxd, and the page loads itself again once it is told
/// the tag (see [`page_tag`]).
fn by_tag(asked: &header::HeaderMap, tag: &str, file: &str) -> Response<Body> {
    let Some((kind, holds)) = cox_phone_page::named_by_tag(file) else {
        return kept_nowhere(answer(StatusCode::NOT_FOUND, TEXT, "Not found"));
    };
    if tag != page_tag() {
        let mut response = answer(StatusCode::TEMPORARY_REDIRECT, TEXT, "");
        if let Ok(to) = HeaderValue::from_str(&cox_phone_page::by_tag(file)) {
            response.headers_mut().insert(header::LOCATION, to);
        }
        return kept_nowhere(response);
    }
    let mut response = tagged(asked, None, answer(StatusCode::OK, kind, holds));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(KEPT_BY_ITS_TAG),
    );
    response
}

/// `response`, which a phone is to keep nowhere: what it is answered at a
/// path another coxd answers otherwise.
fn kept_nowhere(mut response: Response<Body>) -> Response<Body> {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn answer(status: StatusCode, kind: &'static str, text: impl Into<Bytes>) -> Response<Body> {
    let mut response = Response::new(Body::Whole(Some(text.into())));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(PAGE_POLICY),
    );
    response
}

/// `response` with a tag of what it holds, when it is a file whole; or,
/// for a phone that `asked` for it holding what has that tag, the word
/// that what it holds is as it is, with nothing else. A file the phone
/// asked for by its path alone is asked for each time the page starts,
/// since coxd may be another by then. One it asked for by the tag the
/// file has, `version`, as the page names the window's colors (see
/// [`versioned`]), it is told to keep and not ask for again; by a tag the
/// file has no more, as a page before the human changed the colors names
/// it, it is answered as by the path alone, so that it keeps nothing
/// under a name that is not the file's.
///
/// The tag is a weak one: the same file packed with gzip goes by it too.
fn tagged(
    asked: &header::HeaderMap,
    version: Option<&str>,
    mut response: Response<Body>,
) -> Response<Body> {
    let Body::Whole(Some(holds)) = response.body() else {
        return response;
    };
    if response.status() != StatusCode::OK {
        return response;
    }
    let sum = tag_of(holds);
    let tag = format!("\"{sum}\"");
    let held = asked
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|tags| tags.to_str().ok())
        .flat_map(|tags| tags.split(','))
        .map(str::trim)
        .any(|one| one == "*" || one.strip_prefix("W/").unwrap_or(one) == tag);
    if let Ok(tag) = HeaderValue::from_str(&format!("W/{tag}")) {
        response.headers_mut().insert(header::ETAG, tag);
    }
    if version == Some(sum.as_str()) {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(KEPT_BY_ITS_TAG),
        );
    }
    if held {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        *response.body_mut() = Body::Whole(None);
    }
    response
}

/// Whether the phone that sent `headers` reads an answer packed with
/// gzip, as every browser does.
fn accepts_gzip(headers: &header::HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|codings| codings.to_str().ok())
        .flat_map(|codings| codings.split(','))
        .any(|coding| {
            let (name, weight) = coding.split_once(';').unwrap_or((coding, ""));
            let refused = weight
                .trim()
                .strip_prefix("q=")
                .and_then(|weight| weight.trim().parse::<f32>().ok())
                == Some(0.0);
            name.trim().eq_ignore_ascii_case("gzip") && !refused
        })
}

/// The fewest bytes of an answer worth packing.
const PACKED_FROM: usize = 1024;

/// `response` packed with gzip, for a phone that reads it so (see
/// [`accepts_gzip`]), when it is text whole, as a page's file or JSON:
/// a map of megabytes, as Cox's own, is a tenth of itself packed, and
/// the phone waits for each byte of it. A picture or a video, packed
/// already, and a part of one go as they are. The stream of events is
/// packed as it is told (see [`Events::sent`]): the list of chats and a
/// conversation's first patch, hundreds of kilobytes each time a chat
/// opens, are a fifth of themselves packed.
async fn packed(mut response: Response<Body>) -> Response<Body> {
    if response.status() == StatusCode::OK
        && let Body::Events(events) = response.body_mut()
    {
        events.gzip = Some(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
        return response;
    }
    let text = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| {
            kind.starts_with("text/") || kind.contains("json") || kind == "image/svg+xml"
        });
    if !text
        || response.status() != StatusCode::OK
        || response.headers().contains_key(header::CONTENT_ENCODING)
    {
        return response;
    }
    let Body::Whole(Some(plain)) = response.body() else {
        return response;
    };
    if plain.len() < PACKED_FROM {
        return response;
    }
    let plain = plain.clone();
    // Off the thread coxd answers every phone and window on: megabytes
    // take a tenth of a second.
    let gzip = tokio::task::spawn_blocking(move || {
        use std::io::Write as _;
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&plain)?;
        gzip.finish()
    });
    let Ok(Ok(gzip)) = gzip.await else {
        return response;
    };
    *response.body_mut() = Body::Whole(Some(gzip.into()));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    response
}

/// What the page may do: what the agents write shows as text, so the
/// page runs only its own script, and no page frames it, a page an agent
/// has served included. It draws pictures it holds itself, `blob:`, as those of a
/// tab of the stage it looks at.
const PAGE_POLICY: &str = "default-src 'self'; img-src 'self' data: blob:; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'none'";

/// What a page the phone's page frames, as the Map page, may do: as
/// [`PAGE_POLICY`], but framed by the phone's page.
const FRAMED_POLICY: &str = "default-src 'self'; img-src 'self' data:; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'self'";

/// What an answer holds: a file whole, or the stream of events.
enum Body {
    Whole(Option<Bytes>),
    Events(Box<Events>),
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            Self::Whole(bytes) => Poll::Ready(bytes.take().map(|bytes| Ok(Frame::data(bytes)))),
            Self::Events(events) => events
                .poll(context)
                .map(|bytes| bytes.map(|bytes| Ok(Frame::data(bytes)))),
        }
    }

    fn size_hint(&self) -> http_body::SizeHint {
        match self {
            Self::Whole(bytes) => http_body::SizeHint::with_exact(
                bytes.as_ref().map_or(0, |bytes| bytes.len() as u64),
            ),
            Self::Events(_) => http_body::SizeHint::default(),
        }
    }
}

/// The stream of events a phone follows the chats on, until it goes.
struct Events {
    told: UnboundedReceiver<FromDaemon>,
    /// Whether the phone was told the conversation it watches, which the
    /// first patch it is told is of, whole (see [`opened`]).
    opened: bool,
    /// The first place of that conversation the page holds already, as
    /// it follows the chat again, from which it is told it, or
    /// `usize::MAX` when it holds none.
    holds: usize,
    /// The tag of that conversation as the page holds it, when it holds
    /// it as it was first told and no otherwise (see [`first_told`]).
    held: Option<String>,
    /// The tag of the list of projects and chats the page holds, as it
    /// said as it came, or as it was last told here (see [`listed`]).
    listed: Option<String>,
    /// The tag of the page coxd serves, until the phone was told it,
    /// which it is first (see [`page_tag`]).
    page: Option<&'static str>,
    /// What packs the stream with gzip, for a phone that reads it so.
    gzip: Option<flate2::write::GzEncoder<Vec<u8>>>,
    beat: tokio::time::Interval,
    id: u64,
    internal: UnboundedSender<Internal>,
    /// Where how large each event is, how long it took to write, and how
    /// many waited behind it goes, if anywhere.
    telemetry: Telemetry,
}

impl Events {
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Option<Bytes>> {
        if let Some(tag) = self.page.take() {
            let event = format!("data: {{\"Page\":\"{tag}\"}}\n\n");
            return Poll::Ready(Some(self.sent(event.as_bytes())));
        }
        while let Poll::Ready(told) = self.told.poll_recv(context) {
            let Some(told) = told else {
                return Poll::Ready(self.ended());
            };
            if let Some(event) = self.told(told) {
                return Poll::Ready(Some(event));
            }
        }
        if self.beat.poll_tick(context).is_ready() {
            return Poll::Ready(Some(self.sent(b": beat\n\n")));
        }
        Poll::Pending
    }

    /// `event` as it goes to the phone: as it is, or packed with gzip, up
    /// to its end, so that a phone that reads the stream so reads the
    /// event whole as it comes, without waiting for the next.
    fn sent(&mut self, event: &[u8]) -> Bytes {
        use std::io::Write as _;
        let Some(gzip) = &mut self.gzip else {
            return Bytes::copy_from_slice(event);
        };
        // What it writes to holds whatever is written.
        let _ = gzip.write_all(event).and_then(|()| gzip.flush());
        Bytes::from(std::mem::take(gzip.get_mut()))
    }

    /// What ends the stream, once: the end of what gzip packed, if it
    /// packed it.
    fn ended(&mut self) -> Option<Bytes> {
        let end = self.gzip.take()?.finish().ok()?;
        Some(Bytes::from(end))
    }

    /// `told` as a server-sent event, a line of JSON, recording what
    /// telling it took; or nothing for a list of the projects and chats
    /// the page holds already, as it reads it (see [`listed`]): most of
    /// the times the window's list changes, as with each thing an agent
    /// spends, the page's does not.
    fn told(&mut self, told: FromDaemon) -> Option<Bytes> {
        let since = Instant::now();
        let waiting = self.told.len();
        let (kind, json) = match told {
            FromDaemon::Listing(listing) => match listed::listed(&listing) {
                Ok((_, tag)) if self.listed.as_ref() == Some(&tag) => return None,
                Ok((json, tag)) => {
                    self.listed = Some(tag);
                    ("listing", Ok(format!(r#"{{"Listing":{json}}}"#)))
                }
                Err(error) => ("listing", Err(error)),
            },
            told => {
                let opens = matches!(told, FromDaemon::Patch { .. }) && !self.opened;
                self.opened |= opens;
                let kind = match &told {
                    FromDaemon::Patch { .. } if opens => "patch_first",
                    FromDaemon::Patch { .. } => "patch",
                    FromDaemon::News { .. } => "news",
                    FromDaemon::Staged {} => "stage",
                    _ => instruments::OTHER,
                };
                let json = for_the_phone(told, opens.then_some(self.holds))
                    .and_then(|told| serde_json::to_string(&told));
                match json {
                    Ok(json) if opens => {
                        let (kind, json) = first_told(&json, self.held.take().as_deref());
                        (kind, Ok(json))
                    }
                    json => (kind, json),
                }
            }
        };
        let json = json.unwrap_or_else(|error| {
            tracing::error!("the phone cannot be told: {error}");
            "null".to_owned()
        });
        let event = format!("data: {json}\n\n");
        self.telemetry.amount(Histogram::SseQueue, waiting, &[]);
        self.telemetry
            .seconds(Histogram::SseEncodeDuration, since, &[kind]);
        let bytes = self.sent(event.as_bytes());
        self.telemetry
            .amount(Histogram::SseEventSize, bytes.len(), &[kind]);
        Some(bytes)
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let _ = self.internal.send(Internal::Unview { id: self.id });
    }
}

/// The conversation a phone opens, written as `json`, as the phone is
/// told it, and the kind of event that is: with a tag of what it says,
/// beside the patch; or, for a page that says it holds what has that tag,
/// `held`, the word that it holds the conversation as it is, and no more.
///
/// A page names the tag only while it holds the conversation as this
/// told it: it lets go of the tag with the next patch, which has none,
/// and as it reads back before what it was told. So what a page that
/// names the tag holds is what coxd would tell it now, when the tags
/// are the same, and what coxd tells it after goes on from there.
fn first_told(json: &str, held: Option<&str>) -> (&'static str, String) {
    let tag = tag_of(json.as_bytes());
    if held == Some(tag.as_str()) {
        return ("patch_held", r#"{"Held":{}}"#.to_owned());
    }
    // `json` is an object, which the tag goes into last.
    let patch = json.strip_suffix('}').unwrap_or(json);
    ("patch_first", format!(r#"{patch},"tag":"{tag}"}}"#))
}

/// `told` as the phone is told it: as the window is, but for what the
/// tool calls of a conversation show, and the permission requests
/// answered, of which it is told only how many things they show, as
/// `shows`, and asks for them on `/content` as the human opens one. In a
/// long chat, what they show, as the files the agent read and what its
/// commands printed, is the most of the conversation, which a phone
/// would wait for, and the human opens few of them.
///
/// The conversation the phone `opens`, of which it is told the whole
/// first, it is told the last of, as [`opened`] says, and where they
/// start, as `from`: `opens` is the first place of it the page holds
/// already, from which it is told it all, or `usize::MAX`. It is told
/// when those entries were said, and of no other.
fn for_the_phone(told: FromDaemon, opens: Option<usize>) -> serde_json::Result<serde_json::Value> {
    let FromDaemon::Patch { key, mut patch } = told else {
        return serde_json::to_value(&told);
    };
    let mut entries = std::mem::take(&mut patch.entries);
    let from = opens.map(|holds| {
        let (from, last) = opened(std::mem::take(&mut entries), patch.len, holds);
        entries = last;
        from
    });
    if from.is_some() {
        let told: BTreeSet<usize> = entries.iter().map(|(at, _)| *at).collect();
        patch.times.retain(|(at, _)| told.contains(at));
    }
    let mut value = serde_json::to_value(FromDaemon::Patch { key, patch })?;
    let entries = entries
        .into_iter()
        .map(|(at, entry)| Ok(serde_json::json!([at, told_entry(entry)?])))
        .collect::<serde_json::Result<Vec<_>>>()?;
    value["Patch"]["patch"]["entries"] = entries.into();
    if let Some(from) = from {
        value["Patch"]["patch"]["from"] = from.into();
    }
    Ok(value)
}

/// The most entries of a conversation a phone is told as it opens it,
/// the last: about what it draws first, the last 40 places of it, as
/// many tool calls in a row fold into one. A long chat's thousands of
/// entries, told whole, the phone would wait seconds for, and draw few.
const TAIL: usize = 200;

/// Of the `entries` of a conversation that holds `len`, those a phone is
/// told as it opens it, and where the last of them start: the last
/// [`TAIL`], or all from `holds`, the first the page holds already, as
/// it follows the chat again after it read back to there, so that what
/// it holds is told afresh, as it may have changed meanwhile; and,
/// before them, those the page reads all the conversation for, which it
/// would miss: the last line of the human's, the work they close after
/// it, as what the agent showed, and the last of what the agent asked;
/// and the agents the chat switched between.
fn opened(entries: Vec<(usize, Entry)>, len: usize, holds: usize) -> (usize, Vec<(usize, Entry)>) {
    let from = len.saturating_sub(TAIL).min(holds);
    if from == 0 {
        return (0, entries);
    }
    let last = |kind: fn(&Entry) -> bool| entries.iter().rposition(|(_, entry)| kind(entry));
    let human = last(|entry| matches!(entry, Entry::Human(_)));
    let mut read: BTreeSet<usize> = [
        human,
        last(|entry| matches!(entry, Entry::Plan(_))),
        last(|entry| matches!(entry, Entry::Permission { .. })),
        last(|entry| matches!(entry, Entry::Question { .. })),
    ]
    .into_iter()
    .flatten()
    .collect();
    for (place, (_, entry)) in entries.iter().enumerate() {
        let closed = human.is_some_and(|human| place > human)
            && matches!(
                entry,
                Entry::Media { .. }
                    | Entry::Shown { .. }
                    | Entry::MapShown { .. }
                    | Entry::TraceShown { .. }
                    | Entry::ContractShown { .. }
                    | Entry::PlanChanged { .. }
                    | Entry::Checks(_)
                    | Entry::Event { .. }
            );
        if closed || matches!(entry, Entry::Switched { .. }) {
            read.insert(place);
        }
    }
    let entries = entries
        .into_iter()
        .enumerate()
        .filter(|(place, (at, _))| *at >= from || read.contains(place))
        .map(|(_, entry)| entry)
        .collect();
    (from, entries)
}

/// `entry` as the phone is told it (see [`for_the_phone`]).
fn told_entry(mut entry: Entry) -> serde_json::Result<serde_json::Value> {
    let content = match &mut entry {
        Entry::ToolCall { content, .. }
        | Entry::Permission {
            content,
            chosen: Some(_),
            ..
        } => Some(std::mem::take(content)),
        _ => None,
    };
    let mut value = serde_json::to_value(&entry)?;
    let fields = value
        .as_object_mut()
        .and_then(|value| value.values_mut().next())
        .and_then(serde_json::Value::as_object_mut);
    if let (Some(content), Some(fields)) = (content, fields) {
        let shows = content.iter().filter(|one| shows(one)).count();
        fields.remove("content");
        fields.insert("shows".to_owned(), shows.into());
    }
    Ok(value)
}

/// Whether the page shows `content`: what is not blank.
fn shows(content: &Content) -> bool {
    match content {
        Content::Text(text) => !text.trim().is_empty(),
        Content::Diff { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::path::Path;

    use super::*;
    use crate::testing::TempDir;

    /// The path the page names the file at `at` by: by the page's tag.
    fn named(at: &str) -> String {
        cox_phone_page::by_tag(at)
    }

    /// Whether `page`, as a phone is served it, starts with its script
    /// and loads the script at `at`, which that one imports, ahead.
    fn loads(page: &str, at: &str) -> bool {
        let starts = format!(
            r#"<script type="module" src="{}">"#,
            named(cox_phone_page::START)
        );
        let ahead = format!(r#"<link rel="modulepreload" href="{}">"#, named(at));
        page.contains(&starts) && page.contains(&ahead)
    }

    #[test]
    fn serves_the_part_of_a_video_a_browser_asks_for() {
        assert_eq!(ranged("bytes=0-1", 10), Some((0, 1)));
        assert_eq!(ranged("bytes=4-", 10), Some((4, 9)));
        assert_eq!(ranged("bytes=-3", 10), Some((7, 9)));
        assert_eq!(ranged("bytes=2-99", 10), Some((2, 9)));
        assert_eq!(ranged("bytes=9-2", 10), None);
        assert_eq!(ranged("bytes=0-1,4-5", 10), None);
        assert_eq!(ranged("bytes=0-", 0), None);
    }

    /// What `settings` turn on, for a Cox that is `installed` or not.
    #[test]
    fn how_the_page_is_served_is_kept_leaving_it_on_or_off() {
        use serde_json::json;
        let port = Some(json!(7422));
        assert_eq!(
            how(Some(json!({"tailscale": false})), "port", port.clone()),
            Some(json!({"tailscale": false, "port": 7422}))
        );
        assert_eq!(
            how(Some(json!(true)), "port", port.clone()),
            Some(json!({"port": 7422})),
            "a page that is on stays on"
        );
        for off in [None, Some(json!(false))] {
            assert_eq!(
                how(off.clone(), "port", port.clone()),
                Some(json!({"on": false, "port": 7422})),
                "a page that is off stays off"
            );
            assert_eq!(how(off.clone(), "port", None), off);
        }
        assert_eq!(
            how(Some(json!({"on": false, "port": 7422})), "port", None),
            Some(json!({"on": false}))
        );
        for kept in [
            json!({"port": 7422}),
            json!({"on": false, "port": 7422}),
            json!(true),
        ] {
            let on = |kept: &serde_json::Value| {
                let settings = json!({ "phone": kept }).to_string();
                said_in(settings.as_bytes(), true).unwrap().on
            };
            let after = how(Some(kept.clone()), "tailscale", Some(json!(false))).unwrap();
            assert_eq!(on(&after), on(&kept), "{kept}");
        }
    }

    fn turned_on(settings: &str, installed: bool) -> Result<Option<Config>, String> {
        said_in(settings.as_bytes(), installed).map(|said| said.on.then_some(said.config))
    }

    #[test]
    fn serves_the_phone_only_when_the_settings_say_so() {
        for installed in [true, false] {
            let unsaid = Config {
                port: PORT,
                tailscale: installed,
            };
            assert_eq!(turned_on(r#"{"home": "~/cox"}"#, installed), Ok(None));
            assert_eq!(turned_on(r#"{"phone": null}"#, installed), Ok(None));
            assert_eq!(turned_on(r#"{"phone": false}"#, installed), Ok(None));
            assert_eq!(turned_on(r#"{"phone": true}"#, installed), Ok(Some(unsaid)));
            assert_eq!(turned_on(r#"{"phone": {}}"#, installed), Ok(Some(unsaid)));
            assert_eq!(
                turned_on(r#"{"phone": {"port": 7422}}"#, installed),
                Ok(Some(Config {
                    port: 7422,
                    ..unsaid
                }))
            );
            assert_eq!(
                turned_on(r#"{"phone": {"port": 7422, "on": false}}"#, installed),
                Ok(None)
            );
            assert_eq!(
                turned_on(r#"{"phone": {"on": true}}"#, installed),
                Ok(Some(unsaid))
            );
        }
    }

    #[test]
    fn settings_that_do_not_read_never_turn_the_phone_on() {
        for installed in [true, false] {
            for broken in [
                "",
                r#"{"phone": true"#,
                r#"{"phone": true,}"#,
                r#"{"phone": "yes"}"#,
                r#"{"phone": 1}"#,
                r#"{"phone": [7421]}"#,
                r#"{"phone": {"on": "false"}}"#,
                r#"{"phone": {"on": 0}}"#,
                r#"{"phone": {"tailscale": "no"}}"#,
                r#"{"phone": {"port": 70000}}"#,
                r#"{"phone": {"port": "7421"}}"#,
                r#"{"phone": {"port": -1}}"#,
            ] {
                assert!(
                    turned_on(broken, installed).is_err(),
                    "{broken} read as {:?}",
                    turned_on(broken, installed)
                );
            }
        }
    }

    #[test]
    fn only_an_installed_cox_has_the_tailnet_serve_the_phone_unless_told() {
        let tailscale = |settings: &str, installed| {
            turned_on(settings, installed)
                .unwrap()
                .map(|config| config.tailscale)
        };
        assert_eq!(tailscale(r#"{"phone": true}"#, true), Some(true));
        assert_eq!(tailscale(r#"{"phone": {"port": 7422}}"#, true), Some(true));
        assert_eq!(
            tailscale(r#"{"phone": {"tailscale": false}}"#, true),
            Some(false)
        );
        assert_eq!(tailscale(r#"{"phone": true}"#, false), Some(false));
        assert_eq!(
            tailscale(r#"{"phone": {"port": 7422}}"#, false),
            Some(false)
        );
        assert_eq!(
            tailscale(r#"{"phone": {"tailscale": true}}"#, false),
            Some(true)
        );
    }

    /// What `does` answers with `settings` as the `settings.json` of a
    /// Cox of this thread, and what the file holds after.
    fn with_settings<T>(settings: Option<&str>, does: impl FnOnce() -> T) -> (T, Option<String>) {
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.to_path_buf()));
        let file = storage::path(Kept::Settings).unwrap();
        if let Some(settings) = settings {
            std::fs::write(&file, settings).unwrap();
        }
        let done = does();
        storage::keep_on_this_thread(None);
        (done, std::fs::read_to_string(file).ok())
    }

    #[test]
    fn a_coxd_with_no_settings_or_broken_ones_serves_no_phone() {
        assert_eq!(with_settings(None, config).0, None);
        assert_eq!(with_settings(Some(r#"{"phone": tru"#), config).0, None);
        assert_eq!(
            with_settings(Some(r#"{"phone": {"port": 7999}}"#), config).0,
            Some(Config {
                port: 7999,
                tailscale: false
            })
        );
    }

    #[test]
    fn the_switch_turned_off_and_on_again_keeps_the_port_and_the_tailnet() {
        let object = r#"{"home": "~/cox", "phone": {"port": 7999, "tailscale": true}}"#;
        let ((off, on), _) = with_settings(Some(object), || {
            keep_on(false).unwrap();
            let off = said().unwrap();
            keep_on(true).unwrap();
            (off, config())
        });
        let served = Config {
            port: 7999,
            tailscale: true,
        };
        assert_eq!(
            off,
            Said {
                on: false,
                config: served
            }
        );
        assert_eq!(on, Some(served));
    }

    #[test]
    fn the_switch_keeps_the_page_on_or_takes_the_key_out() {
        let ((on, off), kept) = with_settings(Some(r#"{"home": "~/cox"}"#), || {
            keep_on(true).unwrap();
            let on = config();
            keep_on(false).unwrap();
            (on, config())
        });
        assert_eq!(
            on,
            Some(Config {
                port: PORT,
                tailscale: false
            })
        );
        assert_eq!(off, None);
        let kept: serde_json::Value = serde_json::from_str(&kept.unwrap()).unwrap();
        assert_eq!(kept, serde_json::json!({"home": "~/cox"}));
    }

    #[test]
    fn the_switch_leaves_settings_that_do_not_read_as_they_are() {
        let broken = r#"{"phone": true,"#;
        let (kept, left) = with_settings(Some(broken), || keep_on(true));
        assert!(kept.is_err());
        assert_eq!(left.as_deref(), Some(broken));
    }

    /// A port for the page that nothing listens on, nor on the two after
    /// it, below those the system hands a test that asks for any: one of
    /// those, let go, may be handed to another test before the page is
    /// served on it again.
    fn unused_port() -> u16 {
        let start = 20_000 + u16::try_from(std::process::id() % 2_000).unwrap() * 10;
        (start..40_000)
            .step_by(3)
            .find(|&port| {
                (port..port + 3)
                    .all(|port| std::net::TcpStream::connect(("127.0.0.1", port)).is_err())
            })
            .expect("a free port")
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_page_turned_off_closes_its_port_and_ends_what_the_phones_follow() {
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.to_path_buf()));
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let port = unused_port();
            let config = Config {
                port,
                tailscale: false,
            };
            let (internal, mut heard) = unbounded_channel();
            let on = remake(None, Some(config), internal.clone(), Telemetry::off()).await;
            assert_eq!(on.failed, None);
            let serving = on.serving.expect("the page is served");
            assert_eq!(serving.config, config);
            let opens_the_link = format!(
                "GET /pair/{} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                token().unwrap()
            );
            let follows = format!(
                "GET /events HTTP/1.1\r\nHost: x\r\nCookie: cox_phone={}\r\n\r\n",
                cookie_of(&ask(port, &opens_the_link, "").await)
            );
            let followed = tokio::task::spawn_local(async move { ask(port, &follows, "").await });
            while !matches!(heard.recv().await, Some(Internal::View { .. })) {}

            let off = remake(
                Some(serving.stop()),
                None,
                internal.clone(),
                Telemetry::off(),
            )
            .await;

            assert!(off.serving.is_none());
            assert_eq!((off.unserved, off.failed), (Vec::new(), None));
            tokio::time::timeout(Duration::from_secs(5), followed)
                .await
                .expect("what the phone followed the chats on ended")
                .ok();
            // Until it does: a program another test starts just then holds
            // the socket too, until it is the program it was started as.
            let closed = async {
                while tokio::net::TcpStream::connect(("127.0.0.1", port))
                    .await
                    .is_ok()
                {
                    tokio::task::yield_now().await;
                }
            };
            tokio::time::timeout(Duration::from_secs(5), closed)
                .await
                .expect("nothing listens on the page's port");

            let again = remake(None, Some(config), internal, Telemetry::off()).await;
            assert_eq!(again.failed, None);
            assert!(
                again.serving.is_some(),
                "the port is free to serve on again"
            );
            let unpaired = ask(
                port,
                "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                "",
            )
            .await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
        });
        test.await;
        storage::keep_on_this_thread(None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_page_whose_port_is_taken_says_why_it_is_not_served() {
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.to_path_buf()));
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let taken = listen(0).await.unwrap();
            let config = Config {
                port: taken.local_addr().unwrap().port(),
                tailscale: false,
            };
            let (internal, _heard) = unbounded_channel();
            let made = remake(None, Some(config), internal, Telemetry::off()).await;
            assert!(made.serving.is_none());
            let why = made.failed.expect("why");
            assert!(why.contains("cannot listen for the phone on port"), "{why}");
        });
        test.await;
        storage::keep_on_this_thread(None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lets_in_no_phone_paired_before_the_human_unpairs_them() {
        let folder = TempDir::new();
        let file = folder.join("phone-token");
        let mut pushes =
            Pushes::open_at(&folder.join("push-key"), folder.join("pushes.json")).unwrap();
        pushes
            .subscribe(Subscription {
                endpoint: "https://web.push.apple.com/QAbc".to_owned(),
                keys: push::Keys {
                    p256dh: format!("BA{}", "A".repeat(85)),
                    auth: "AAAAAAAAAAAAAAAAAAAAAA".to_owned(),
                },
            })
            .unwrap();
        let before = crate::secret::kept_at(&file).unwrap();
        let phones = Rc::new(Phones::kept_in(
            before.clone(),
            Some(file.clone()),
            Some(&folder.join("phone-sessions.json")),
            Some(pushes),
        ));
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, _heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::clone(&phones),
                None,
                internal,
                Telemetry::off(),
            ));
            let get = |path: &str, secret: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone={secret}\r\n\
                     Connection: close\r\n\r\n"
                )
            };

            let phone =
                cookie_of(&ask(port, &get(&format!("/pair/{}", before.told()), ""), "").await);
            let paired = ask(port, &get("/", &phone), "").await;
            assert!(paired.starts_with("HTTP/1.1 200"), "{paired}");

            let after = crate::secret::renewed_at(&file).unwrap();
            phones.unpaired(after.told().to_owned());

            let lost = ask(port, &get("/", &phone), "").await;
            assert!(lost.starts_with("HTTP/1.1 401"), "{lost}");
            let leaked = ask(port, &get(&format!("/pair/{}", before.told()), ""), "").await;
            assert!(leaked.starts_with("HTTP/1.1 403"), "{leaked}");
            let paired_again = ask(port, &get(&format!("/pair/{}", after.told()), ""), "").await;
            assert!(paired_again.starts_with("HTTP/1.1 303"), "{paired_again}");
            let new = ask(port, &get("/", &cookie_of(&paired_again)), "").await;
            assert!(new.starts_with("HTTP/1.1 200"), "{new}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");

        let kept = std::fs::read_to_string(folder.join("pushes.json")).unwrap();
        assert_eq!(
            kept.trim(),
            "[]",
            "nothing is pushed to a phone paired before"
        );
        let reopened =
            Pushes::open_at(&folder.join("push-key"), folder.join("pushes.json")).unwrap();
        assert!(!reopened.any());
        for kept in ["phone-token", "phone-sessions.json", "pushes.json"] {
            let mode = std::fs::metadata(folder.join(kept)).unwrap().permissions();
            assert_eq!(
                std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
                0o600,
                "{kept} is the human's alone"
            );
        }
    }

    /// The secret in the cookie that `answer`, what the page answered a
    /// phone that opened the link, hands the phone.
    fn cookie_of(answer: &str) -> String {
        let (_, cookie) = answer
            .split_once("set-cookie: cox_phone=")
            .unwrap_or_else(|| panic!("the phone is handed a cookie: {answer}"));
        let (secret, kept) = cookie.split_once(';').unwrap();
        assert!(
            kept.starts_with(" Path=/; Max-Age=34560000; HttpOnly; Secure; SameSite=Strict"),
            "{answer}"
        );
        secret.to_owned()
    }

    /// Serves the page to the phones paired with "secret", with nothing
    /// relayed, recording on `telemetry`: its port, and what coxd's main
    /// loop hears of it.
    pub(super) async fn served(telemetry: Telemetry) -> (u16, UnboundedReceiver<Internal>) {
        served_relaying(None, telemetry).await
    }

    /// As [`served`], with what the relay passes on to the phone being
    /// `relayed`.
    pub(super) async fn served_relaying(
        relayed: Option<Relayed>,
        telemetry: Telemetry,
    ) -> (u16, UnboundedReceiver<Internal>) {
        let listener = listen(0).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (internal, heard) = unbounded_channel();
        let phones = Rc::new(Phones::holding("secret", None));
        tokio::task::spawn_local(serve(listener, phones, relayed, internal, telemetry));
        (port, heard)
    }

    /// What the page answers `request`, written whole on a connection
    /// of its own to `port`, up to `until` in what it answers, or all of
    /// it when `until` is empty.
    pub(super) async fn ask(port: u16, request: impl AsRef<[u8]>, until: &str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(request.as_ref()).await.unwrap();
        let mut answer = Vec::new();
        let mut chunk = [0_u8; 4096];
        while until.is_empty() || !String::from_utf8_lossy(&answer).contains(until) {
            let read = stream.read(&mut chunk).await.unwrap();
            if read == 0 {
                break;
            }
            answer.extend_from_slice(&chunk[..read]);
        }
        String::from_utf8_lossy(&answer).into_owned()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn answers_only_a_paired_phone_and_tells_it_the_chats() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
                let listener = listen(0).await.unwrap();
                let port = listener.local_addr().unwrap().port();
                let (internal, mut heard) = unbounded_channel();
                tokio::task::spawn_local(serve(listener, Rc::new(Phones::holding("secret", None)), None, internal, Telemetry::off()));

                let unpaired = ask(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
                let look = ask(
                    port,
                    "GET /base.css HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                    "",
                )
                .await;
                assert!(look.starts_with("HTTP/1.1 200"), "{look}");
                let wrong = ask(port, "GET /pair/guess HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", "").await;
                assert!(wrong.starts_with("HTTP/1.1 403"), "{wrong}");
                let by_a_cookie = ask(port, "GET /pair/secret HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", "").await;
                assert!(by_a_cookie.starts_with("HTTP/1.1 403"), "{by_a_cookie}");
                let paired = ask(
                    port,
                    "GET /pair/the-link HTTP/1.1\r\nHost: x\r\n\r\n",
                    "Paired",
                )
                .await;
                assert!(paired.starts_with("HTTP/1.1 303"), "{paired}");
                let handed = cookie_of(&paired);
                assert_eq!(handed.len(), 64, "a secret of the phone's own: {paired}");
                let with_it = ask(
                    port,
                    format!("GET / HTTP/1.1\r\nHost: x\r\nCookie: cox_phone={handed}\r\nConnection: close\r\n\r\n"),
                    "",
                )
                .await;
                assert!(with_it.starts_with("HTTP/1.1 200"), "{with_it}");
                let with_the_link = ask(
                    port,
                    "GET / HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=the-link\r\nConnection: close\r\n\r\n",
                    "",
                )
                .await;
                assert!(with_the_link.starts_with("HTTP/1.1 401"), "{with_the_link}");
                let page = ask(
                    port,
                    "GET / HTTP/1.1\r\nHost: x\r\nCookie: a=b; cox_phone=secret\r\nConnection: close\r\n\r\n",
                    "",
                )
                .await;
                assert!(page.starts_with("HTTP/1.1 200"), "{page}");

                let events = tokio::task::spawn_local(ask(
                    port,
                    "GET /events?kept=12 HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\r\n",
                    "}}\n\n",
                ));
                let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 12");
                };
                answer.send(Some(7)).unwrap();
                let Some(Internal::View { id, phone }) = heard.recv().await else {
                    panic!("the phone did not come");
                };
                assert!(matches!(
                    heard.recv().await,
                    Some(Internal::ViewChat { id: chat_of, key: Some(7) }) if chat_of == id
                ));
                phone
                    .send(FromDaemon::Listing(super::super::wire::Listing::default()))
                    .unwrap();
                let told = events.await.unwrap();
                assert!(told.contains("text/event-stream"), "{told}");
                assert!(
                    told.contains(r#"data: {"Listing":{"projects":[],"chats":[],"archived":[],"agents":[],"tag":""#),
                    "{told}"
                );
                assert!(
                    matches!(heard.recv().await, Some(Internal::Unview { id: gone }) if gone == id),
                    "the phone that went is not said to have gone"
                );

                let line = r#"{"Submit":{"key":7,"text":"go on"}}"#;
                let posted = |headers: &str| {
                    format!(
                        "POST /act?kept=12 HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n{headers}\
                         Content-Type: application/json\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n{line}",
                        line.len()
                    )
                };
                let elsewhere = ask(port, &posted("Origin: https://evil\r\nX-Cox: phone\r\n"), "").await;
                assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
                let unsaid = ask(port, &posted(""), "").await;
                assert!(unsaid.starts_with("HTTP/1.1 403"), "{unsaid}");
            });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn serves_how_a_conversation_reads_as_messages_before_the_page_that_draws_it() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n"
                )
            };
            let served = ask(port, &get(&named("/readings/bubbles.js")), "").await;
            assert!(served.starts_with("HTTP/1.1 200"), "{served}");
            assert!(
                served.contains("content-type: text/javascript; charset=utf-8"),
                "{served}"
            );
            assert!(served.ends_with(cox_phone_page::file("/readings/bubbles.js").unwrap()));

            let page = ask(port, &get("/"), "").await;
            assert!(loads(&page, "/readings/bubbles.js"), "{page}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn serves_how_the_thread_s_queue_reads_before_the_page_that_draws_it() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n"
                )
            };
            let served = ask(port, &get(&named("/readings/queue.js")), "").await;
            assert!(served.starts_with("HTTP/1.1 200"), "{served}");
            assert!(
                served.contains("content-type: text/javascript; charset=utf-8"),
                "{served}"
            );
            assert!(served.ends_with(cox_phone_page::file("/readings/queue.js").unwrap()));

            let page = ask(port, &get("/"), "").await;
            assert!(loads(&page, "/readings/queue.js"), "{page}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn serves_how_the_ruler_reads_the_stretches_chats_worked_in_before_the_page_that_draws_it()
     {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n"
                )
            };
            let served = ask(port, &get(&named("/readings/pulse.js")), "").await;
            assert!(served.starts_with("HTTP/1.1 200"), "{served}");
            assert!(
                served.contains("content-type: text/javascript; charset=utf-8"),
                "{served}"
            );
            assert!(served.ends_with(cox_phone_page::file("/readings/pulse.js").unwrap()));

            let page = ask(port, &get("/"), "").await;
            assert!(loads(&page, "/readings/pulse.js"), "{page}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn answers_what_a_chat_in_the_queue_asks_in_that_chat_and_not_in_the_thread_shown() {
        use cox_core::entry::{Picked, QuestionAnswer};
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let posted = |path: &str, said: &str| {
                format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     Origin: http://x\r\nX-Cox: phone\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{said}",
                    said.len()
                )
            };
            // The page shows the thread, which coxd knows by the key 30,
            // and answers a card of the chat kept as 9, which coxd knows
            // by the key 4, whichever key the card says.
            for (said, does) in [
                (
                    r#"{"Choose":{"key":30,"index":1}}"#,
                    ToDaemon::Choose { key: 4, index: 1 },
                ),
                (
                    r#"{"AnswerQuestion":{"key":30,"answer":{"given":[{"chosen":[0],"other":"both"}]}}}"#,
                    ToDaemon::AnswerQuestion {
                        key: 4,
                        answer: QuestionAnswer::Given(vec![Picked {
                            chosen: vec![0],
                            other: Some("both".to_owned()),
                        }]),
                    },
                ),
                (
                    r#"{"AnswerQuestion":{"key":30,"answer":"declined"}}"#,
                    ToDaemon::AnswerQuestion {
                        key: 4,
                        answer: QuestionAnswer::Declined,
                    },
                ),
            ] {
                let request = posted("/act?kept=9", said);
                let done = tokio::task::spawn_local(async move { ask(port, &request, "").await });
                let Some(Internal::Key { number: 9, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 9");
                };
                answer.send(Some(4)).unwrap();
                let done = done.await.unwrap();
                assert!(done.starts_with("HTTP/1.1 204"), "{done}");
                let Some(Internal::Act { message }) = heard.recv().await else {
                    panic!("coxd is not told what the page did");
                };
                assert_eq!(message, does, "in the chat kept as 9, not in the thread");
            }
        });
        tokio::time::timeout(Duration::from_secs(10), test)
            .await
            .expect("the page answers");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn serves_the_list_of_habits_to_a_paired_phone_and_takes_what_it_posts() {
        use super::super::wire::HabitEdit;
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            for (path, kind, holds) in [
                (
                    "/viewers/habits.js",
                    "content-type: text/javascript; charset=utf-8",
                    cox_phone_page::file("/viewers/habits.js").unwrap(),
                ),
                (
                    "/viewers/habits.css",
                    "content-type: text/css; charset=utf-8",
                    cox_phone_page::file("/viewers/habits.css").unwrap(),
                ),
            ] {
                let path = &named(path);
                let unpaired = ask(port, &get(path, ""), "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{path}: {unpaired}");
                let served = ask(port, &get(path, cookie), "").await;
                assert!(served.starts_with("HTTP/1.1 200"), "{path}: {served}");
                assert!(served.contains(kind), "{path}: {served}");
                assert!(served.ends_with(holds), "{path} is served as it is");
            }

            let page = ask(port, &get("/", cookie), "").await;
            assert!(
                page.contains(&format!(
                    r#"<link rel="stylesheet" href="{}""#,
                    named("/viewers/habits.css")
                )),
                "{page}"
            );
            assert!(loads(&page, "/viewers/habits.js"), "{page}");

            for (said, does) in [
                (
                    r#"{"Habit":{"Keep":{"text":"報告は日本語で書く。"}}}"#,
                    HabitEdit::Keep {
                        text: "報告は日本語で書く。".to_owned(),
                    },
                ),
                (
                    r#"{"Habit":{"Change":{"habit":3,"text":"Confirm before a merge."}}}"#,
                    HabitEdit::Change {
                        habit: 3,
                        text: "Confirm before a merge.".to_owned(),
                    },
                ),
                (
                    r#"{"Habit":{"Remove":{"habit":3}}}"#,
                    HabitEdit::Remove { habit: 3 },
                ),
            ] {
                let request = format!(
                    "POST /act?kept=9 HTTP/1.1\r\nHost: x\r\n{cookie}X-Cox: phone\r\n\
                     Content-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{said}",
                    said.len()
                );
                let done = ask(port, &request, "").await;
                assert!(done.starts_with("HTTP/1.1 204"), "{said}: {done}");
                let Some(Internal::Act { message }) = heard.recv().await else {
                    panic!("coxd is not told what the page did: {said}");
                };
                assert_eq!(message, ToDaemon::Habit(does));
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_phone_that_asks_for_the_standing_thread_watches_the_one_coxd_makes() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let events = tokio::task::spawn_local(ask(
                port,
                "GET /events?standing=1 HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\r\n",
                "}}\n\n",
            ));

            let Some(Internal::Standing { answer }) = heard.recv().await else {
                panic!("coxd is not asked for the standing thread");
            };
            answer.send(Some(9)).unwrap();
            let Some(Internal::View { id, phone }) = heard.recv().await else {
                panic!("the phone did not come");
            };
            assert!(matches!(
                heard.recv().await,
                Some(Internal::ViewChat { id: chat_of, key: Some(9) }) if chat_of == id
            ));
            phone
                .send(FromDaemon::Listing(super::super::wire::Listing::default()))
                .unwrap();
            events.await.unwrap();
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the phone is told in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_phone_the_chats_when_what_its_page_reads_of_them_changed() {
        use super::super::wire::Listing;
        let list = |name: &str, spent: bool| -> FromDaemon {
            let mut row = serde_json::json!({
                "key": 7, "project": 0, "kept": 12, "name": name, "named": "Human",
                "open": true, "again": true, "state": "Busy", "unread": false, "goal": null,
                "parent": null, "setup": { "context": "Keep to this." }, "ending": false,
                "agent": "claude",
            });
            if spent {
                row["spent"] = serde_json::json!({});
                row["active"] = 1_800_000_000_000_i64.into();
            }
            let listing: Listing = serde_json::from_value(
                serde_json::json!({ "projects": [], "chats": [row], "archived": [] }),
            )
            .unwrap();
            FromDaemon::Listing(listing)
        };
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let came = async |heard: &mut UnboundedReceiver<Internal>| {
                // The phone that followed before may be heard to go first.
                let phone = loop {
                    match heard.recv().await {
                        Some(Internal::View { phone, .. }) => break phone,
                        Some(Internal::Unview { .. }) => {}
                        _ => panic!("the phone did not come"),
                    }
                };
                assert!(matches!(
                    heard.recv().await,
                    Some(Internal::ViewChat { key: None, .. })
                ));
                phone
            };
            let lists = |told: &str| told.matches(r#"data: {"Listing":"#).count();
            // What the phone is told on `/events` with `query`, up to `until`.
            let follow = |query: String, until: &'static str| {
                tokio::task::spawn_local(async move {
                    let request = format!(
                        "GET /events{query} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\r\n"
                    );
                    ask(port, &request, until).await
                })
            };

            let events = follow(String::new(), r#""name":"second""#);
            let phone = came(&mut heard).await;
            phone.send(list("first", false)).unwrap();
            // What its agent spent is not on the page.
            phone.send(list("first", true)).unwrap();
            phone.send(list("second", true)).unwrap();
            let told = events.await.unwrap();
            assert_eq!(lists(&told), 2, "{told}");
            assert!(!told.contains("Keep to this."), "{told}");
            let tag = told.rsplit_once(r#""tag":""#).unwrap().1;
            let tag = &tag[..tag.find('"').unwrap()];

            // That a stage changed is told as it is.
            let events = follow(format!("?listed={tag}"), r#"data: {"Staged":{}}"#);
            let phone = came(&mut heard).await;
            phone.send(FromDaemon::Staged {}).unwrap();
            let told = events.await.unwrap();
            assert!(told.contains("data: {\"Staged\":{}}\n\n"), "{told}");

            // The page follows the chats again, as when it opens one.
            let events = follow(format!("?listed={tag}"), r#""name":"third""#);
            let phone = came(&mut heard).await;
            phone.send(list("second", false)).unwrap();
            phone.send(list("third", false)).unwrap();
            let told = events.await.unwrap();
            assert_eq!(lists(&told), 1, "{told}");
            assert!(!told.contains(r#""name":"second""#), "{told}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the phone is told in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn counts_a_phones_request_under_the_pattern_of_what_it_asked_for() {
        use crate::telemetry::testing::{Collector, labels};
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(telemetry.clone()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";
            for path in ["/media/12/shot.png", "/media/13/clip.mp4"] {
                let missing = ask(port, &get(path, cookie), "").await;
                assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");
            }
            let guessed = ask(port, &get("/pair/a-guess", ""), "").await;
            assert!(guessed.starts_with("HTTP/1.1 403"), "{guessed}");
            let page = ask(port, &get("/", cookie), "").await;
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            let unknown = ask(port, &get("/wp-login.php", cookie), "").await;
            assert!(unknown.starts_with("HTTP/1.1 404"), "{unknown}");
            let script = ask(port, &get(&named("/viewers/habits.js"), cookie), "").await;
            assert!(script.starts_with("HTTP/1.1 200"), "{script}");
            let held = format!("{cookie}If-None-Match: *\r\n");
            for path in ["/viewers/habits.js", "/viewers/habits.css"] {
                let same = ask(port, &get(&named(path), &held), "").await;
                assert!(same.starts_with("HTTP/1.1 304"), "{same}");
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");

        let mut counted: Vec<_> = collector
            .sent_by(&telemetry)
            .into_iter()
            .filter(|series| series.name == "cox.phone.http.duration")
            .map(|series| (series.count(), series))
            .map(|(count, series)| (series.labels, count))
            .collect();
        counted.sort();
        assert_eq!(
            counted,
            [
                (labels(&[("route", "/"), ("status", "200")]), 1),
                (labels(&[("route", "/media/*"), ("status", "404")]), 2),
                (labels(&[("route", "/pair/*"), ("status", "403")]), 1),
                (labels(&[("route", "/viewers/*"), ("status", "200")]), 1),
                (labels(&[("route", "/viewers/*"), ("status", "304")]), 2),
                (labels(&[("route", "other"), ("status", "404")]), 1),
            ]
        );
    }

    /// A report of the page's, `body`, posted to `/telemetry` with
    /// `headers`.
    fn reported(headers: &str, body: &str) -> String {
        format!(
            "POST /telemetry HTTP/1.1\r\nHost: x\r\n{headers}Content-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// What the page's own headers are, from a paired iPhone.
    const FROM_THE_PAGE: &str = "Cookie: cox_phone=secret\r\nX-Cox: phone\r\n\
        User-Agent: Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X)\r\n";

    #[tokio::test(flavor = "current_thread")]
    async fn takes_what_the_page_measured_from_a_paired_phone_while_it_sends_its_own() {
        use crate::telemetry::testing::{Collector, labels};
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(telemetry.clone()).await;
            let page = ask(
                port,
                "GET / HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n",
                "",
            )
            .await;
            assert!(page.contains("<html lang=\"en\" data-telemetry>"), "{page}");

            let report = r#"{"m": [["open", 0.4, "drawn"], ["open", 0.5, "made-up"], ["nothing", 1, ""]]}"#;
            let taken = ask(port, &reported(FROM_THE_PAGE, report), "").await;
            assert!(taken.starts_with("HTTP/1.1 204"), "{taken}");

            let unpaired = ask(port, &reported("X-Cox: phone\r\n", report), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let elsewhere = "Cookie: cox_phone=secret\r\n";
            let elsewhere = ask(port, &reported(elsewhere, report), "").await;
            assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
            let long = format!(r#"{{"m": [["open", 0.4, "{}"]]}}"#, "x".repeat(MOST_REPORT));
            let long = ask(port, &reported(FROM_THE_PAGE, &long), "").await;
            assert!(long.starts_with("HTTP/1.1 413"), "{long}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");

        let mut opened: Vec<_> = collector
            .sent_by(&telemetry)
            .into_iter()
            .filter(|series| series.name.starts_with("cox.phone.page."))
            .map(|series| (series.count(), series))
            .map(|(count, series)| (series.name, series.labels, count))
            .collect();
        opened.sort();
        assert_eq!(
            opened,
            [
                (
                    "cox.phone.page.chat_open".to_owned(),
                    labels(&[("client", "ios"), ("phase", "drawn")]),
                    1
                ),
                (
                    "cox.phone.page.chat_open".to_owned(),
                    labels(&[("client", "ios"), ("phase", "other")]),
                    1
                ),
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn takes_how_the_page_started_came_back_and_fit_the_screen() {
        use crate::telemetry::testing::Collector;
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(telemetry.clone()).await;
            let report = r#"{"m": [
                ["cold", 1.2, "patch"], ["cold", 1.3, "conversation"],
                ["resource", 0.1, "script"], ["resource", 0.1, "style"],
                ["source", 0.001, "cache"], ["source", 0.2, "revalidated"],
                ["source", 0.4, "network"], ["source", 0.4, "elsewhere"],
                ["resume", 0.3, "open"], ["resume", 0.5, "listing"],
                ["resume", 0.6, "patch"], ["resume", 0.7, "drawn"],
                ["sse_parse", 0.001, "held"],
                ["overflow", 24, "chat"], ["overflow", -3, "chat"],
                ["scale", 0.82, "home"], ["scale", 1.4, "home"]
            ]}"#;
            let taken = ask(port, &reported(FROM_THE_PAGE, report), "").await;
            assert!(taken.starts_with("HTTP/1.1 204"), "{taken}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");

        let mut told: Vec<_> = collector
            .sent_by(&telemetry)
            .into_iter()
            .filter(|series| series.name.starts_with("cox.phone.page."))
            .map(|series| (series.count(), series))
            .map(|(count, mut series)| {
                assert_eq!(series.labels.remove("client").as_deref(), Some("ios"));
                let (key, value) = series.labels.pop_first().unwrap();
                (series.name, series.unit, format!("{key}={value}"), count)
            })
            .collect();
        told.sort();
        let series = |name: &str, unit: &str, label: &str| {
            (
                format!("cox.phone.page.{name}"),
                unit.to_owned(),
                label.to_owned(),
                1,
            )
        };
        assert_eq!(
            told,
            [
                series("cold_start", "s", "phase=conversation"),
                series("cold_start", "s", "phase=patch"),
                // A page is no narrower than the screen by a number
                // under zero, nor shown larger than its own size.
                series("overflow", "1", "view=chat"),
                series("resource.duration", "s", "file=script"),
                series("resource.duration", "s", "file=style"),
                series("resource.source", "s", "from=cache"),
                series("resource.source", "s", "from=network"),
                series("resource.source", "s", "from=other"),
                series("resource.source", "s", "from=revalidated"),
                series("resume", "s", "phase=drawn"),
                series("resume", "s", "phase=listing"),
                series("resume", "s", "phase=open"),
                series("resume", "s", "phase=patch"),
                series("scale", "1", "view=home"),
                series("sse.parse.duration", "s", "kind=held"),
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_phone_that_holds_a_conversation_as_it_is_so_and_not_the_conversation() {
        use crate::chat::conversation::{Patch, State};
        let patch = |said: &str| FromDaemon::Patch {
            key: 9,
            patch: Patch {
                len: 1,
                entries: vec![(0, Entry::Reply(said.into()))],
                state: State::Idle,
                title: None,
                goal: None,
                settings: Vec::new(),
                commands: Vec::new(),
                before_asking: State::Idle,
                keeps: true,
                steers: false,
                unread: Vec::new(),
                times: Vec::new(),
            },
        };
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let came = async |heard: &mut UnboundedReceiver<Internal>| {
                loop {
                    match heard.recv().await {
                        Some(Internal::Standing { answer }) => answer.send(Some(9)).unwrap(),
                        Some(Internal::View { phone, .. }) => break phone,
                        Some(Internal::ViewChat { .. } | Internal::Unview { .. }) => {}
                        _ => panic!("the phone did not come"),
                    }
                }
            };
            let follow = |held: &str, until: &'static str| {
                let request = format!(
                    "GET /events?standing=1{held} HTTP/1.1\r\nHost: x\r\n\
                     Cookie: cox_phone=secret\r\n\r\n"
                );
                tokio::task::spawn_local(async move { ask(port, &request, until).await })
            };
            let tag_of = |told: &str| {
                let (_, tag) = told
                    .rsplit_once(r#","tag":""#)
                    .expect("the patch has a tag");
                tag[..tag.find('"').unwrap()].to_owned()
            };

            // The patch's own end is the end of the page's tag too, which
            // the stream tells first: what is staged ends what is read.
            let events = follow("", "Staged");
            let phone = came(&mut heard).await;
            phone.send(patch("as it was")).unwrap();
            phone.send(FromDaemon::Staged {}).unwrap();
            let told = events.await.unwrap();
            assert!(told.contains("as it was"), "{told}");
            let tag = tag_of(&told);

            // The page comes back holding that: it is told so, and what
            // changes after as it is told any change.
            let events = follow(&format!("&held={tag}"), "and more");
            let phone = came(&mut heard).await;
            phone.send(patch("as it was")).unwrap();
            phone.send(patch("and more")).unwrap();
            let told = events.await.unwrap();
            assert!(told.contains("data: {\"Held\":{}}\n\n"), "{told}");
            assert!(!told.contains("as it was"), "{told}");
            assert!(!told.contains("\"tag\""), "{told}");

            // The conversation changed while the page was away.
            let events = follow(&format!("&held={tag}"), "Staged");
            let phone = came(&mut heard).await;
            phone.send(patch("another")).unwrap();
            phone.send(FromDaemon::Staged {}).unwrap();
            let told = events.await.unwrap();
            assert!(told.contains("another"), "{told}");
            assert!(!told.contains("Held"), "{told}");
            assert_ne!(tag_of(&told), tag);
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the phone is told in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn has_the_page_report_nothing_and_takes_no_report_while_it_sends_nothing() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let page = ask(
                port,
                "GET / HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n",
                "",
            )
            .await;
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            assert!(page.contains(UNTOLD), "{page}");
            assert!(!page.contains("data-telemetry"), "{page}");

            let report = r#"{"m": [["open", 0.4, "drawn"]]}"#;
            let refused = ask(port, &reported(FROM_THE_PAGE, report), "").await;
            assert!(refused.starts_with("HTTP/1.1 404"), "{refused}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn takes_no_process_on_the_mac_for_the_human_by_what_tailscale_would_say() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let as_tailscale_says =
                "Host: mac.tail1234.ts.net\r\nTailscale-User-Login: me@github\r\n";

            let line = r#"{"Submit":{"key":7,"text":"go on"}}"#;
            let posted = |cookie: &str| {
                format!(
                    "POST /act?kept=12 HTTP/1.1\r\n{as_tailscale_says}{cookie}X-Cox: phone\r\n\
                     Origin: https://mac.tail1234.ts.net\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{line}",
                    line.len()
                )
            };
            let page = ask(
                port,
                &format!("GET / HTTP/1.1\r\n{as_tailscale_says}Connection: close\r\n\r\n"),
                "",
            )
            .await;
            let act = ask(port, &posted(""), "").await;
            let sent = heard.try_recv().is_ok();
            let first = |answer: &str| answer.lines().next().unwrap_or_default().to_owned();
            assert_eq!(
                (first(&page), first(&act), sent),
                (
                    "HTTP/1.1 401 Unauthorized".to_owned(),
                    "HTTP/1.1 401 Unauthorized".to_owned(),
                    false
                ),
                "the page, what it posts, and whether a line was sent as the human's"
            );

            let with_the_secret = posted("Cookie: cox_phone=secret\r\n");
            let paired =
                tokio::task::spawn_local(async move { ask(port, &with_the_secret, "").await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat");
            };
            answer.send(Some(7)).unwrap();
            let paired = paired.await.unwrap();
            assert!(paired.starts_with("HTTP/1.1 204"), "{paired}");
            assert!(matches!(
                heard.recv().await,
                Some(Internal::Act {
                    message: ToDaemon::Submit { key: 7, .. }
                })
            ));
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[test]
    fn tells_the_phone_how_many_things_a_call_shows_but_not_them() {
        use crate::chat::conversation::{Patch, State};
        let call = Entry::ToolCall {
            id: "1".into(),
            title: "Read a.rs".into(),
            command: false,
            about: None,
            content: vec![
                Content::Text("fn a() {}".into()),
                Content::Text(" \n".into()),
                Content::Diff {
                    path: "/work/a.rs".into(),
                    lines: Vec::new(),
                },
            ],
            result: None,
        };
        let asked = |chosen| Entry::Permission {
            id: "2".into(),
            title: "Edit a.rs".into(),
            content: vec![Content::Text("fn b() {}".into())],
            options: vec!["Allow".into()],
            chosen,
            by_setup: false,
            gathered: Vec::new(),
        };
        let patch = Patch {
            len: 4,
            entries: vec![
                (0, Entry::Reply("Done.".into())),
                (1, call),
                (2, asked(Some(0))),
                (3, asked(None)),
            ],
            state: State::Asking,
            title: None,
            goal: None,
            settings: Vec::new(),
            commands: Vec::new(),
            before_asking: State::Idle,
            keeps: true,
            steers: false,
            unread: Vec::new(),
            times: Vec::new(),
        };
        let told = for_the_phone(FromDaemon::Patch { key: 7, patch }, None).unwrap();
        let told = &told["Patch"];
        assert_eq!(told["key"], 7);
        assert_eq!(told["patch"]["len"], 4);
        assert_eq!(told["patch"]["state"], "Asking");
        let entries = &told["patch"]["entries"];
        assert_eq!(entries[0], serde_json::json!([0, {"reply": "Done."}]));
        assert_eq!(
            entries[1],
            serde_json::json!([1, {"tool_call": {"id": "1", "title": "Read a.rs", "result": null, "shows": 2}}])
        );
        // An answered request is a line, which opens to what it showed;
        // the one the human is asked shows it all.
        assert_eq!(entries[2][1]["permission"]["shows"], 1);
        assert!(entries[2][1]["permission"].get("content").is_none());
        assert_eq!(
            entries[3][1]["permission"]["content"],
            serde_json::json!([{"text": "fn b() {}"}])
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_what_a_call_shows_as_it_asks() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            let unpaired = ask(port, &get("/content?kept=12&at=3", ""), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let nowhere = ask(port, &get("/content?kept=12", cookie), "").await;
            assert!(nowhere.starts_with("HTTP/1.1 400"), "{nowhere}");

            let request = get("/content?kept=12&at=3", cookie);
            let asked = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 12");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Content {
                key: 7,
                at: 3,
                answer,
            }) = heard.recv().await
            else {
                panic!("coxd is not asked what the call shows");
            };
            answer
                .send(Some(vec![Content::Text("printed".into())]))
                .unwrap();
            let told = asked.await.unwrap();
            assert!(told.starts_with("HTTP/1.1 200"), "{told}");
            assert!(
                told.ends_with(r#"{"content":[{"text":"printed"}]}"#),
                "{told}"
            );

            let request = get("/content?kept=12&at=4", cookie);
            let asked = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Content { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked what the call shows");
            };
            answer.send(None).unwrap();
            let none = asked.await.unwrap();
            assert!(none.starts_with("HTTP/1.1 404"), "{none}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[test]
    fn tells_a_phone_opening_a_long_chat_its_last_entries_and_what_the_page_reads_before() {
        use crate::chat::conversation::{Patch, State};
        let len = TAIL + 10;
        let mut entries = vec![
            (0, Entry::Human("first".into())),
            (
                1,
                Entry::Switched {
                    from: "Claude".into(),
                    to: "Codex".into(),
                },
            ),
            (2, Entry::Thought("why".into())),
            (3, Entry::Human("last".into())),
            (4, Entry::Checks(Vec::new())),
            (
                5,
                Entry::MapShown {
                    map: None,
                    at: vec!["shop".into()],
                },
            ),
        ];
        entries.extend((6..len).map(|at| (at, Entry::Reply(format!("{at}")))));
        // Each entry was said a second after the one before it.
        let patch = |entries: Vec<(usize, Entry)>| Patch {
            len,
            times: entries
                .iter()
                .map(|(at, _)| (*at, 1_000 * i64::try_from(*at).unwrap()))
                .collect(),
            entries,
            state: State::Idle,
            title: None,
            goal: None,
            settings: Vec::new(),
            commands: Vec::new(),
            before_asking: State::Idle,
            keeps: true,
            steers: false,
            unread: Vec::new(),
        };
        let places_of = |told: &serde_json::Value, of: &str| -> Vec<u64> {
            told["Patch"]["patch"][of]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry[0].as_u64().unwrap())
                .collect()
        };
        let places = |told: &serde_json::Value| places_of(told, "entries");
        let timed = |told: &serde_json::Value| places_of(told, "times");

        let opened = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: patch(entries.clone()),
            },
            Some(usize::MAX),
        )
        .unwrap();
        assert_eq!(opened["Patch"]["patch"]["len"], len);
        assert_eq!(opened["Patch"]["patch"]["from"], 10);
        let told = places(&opened);
        assert_eq!(told[..4], [1, 3, 4, 5], "{told:?}");
        assert_eq!(told[4..], (10..len as u64).collect::<Vec<_>>()[..]);
        assert_eq!(timed(&opened), told, "the times of what it is told, alone");
        assert_eq!(
            opened["Patch"]["patch"]["times"][0],
            serde_json::json!([1, 1_000])
        );

        // A page that read back to 6 is told all from there as it follows
        // the chat again, and what it reads before.
        let again = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: patch(entries.clone()),
            },
            Some(6),
        )
        .unwrap();
        assert_eq!(again["Patch"]["patch"]["from"], 6);
        let told = places(&again);
        assert_eq!(told[..4], [1, 3, 4, 5], "{told:?}");
        assert_eq!(told[4..], (6..len as u64).collect::<Vec<_>>()[..]);

        // And a page that holds more than the conversation does, as it
        // was cut short meanwhile, is told its last.
        let shorter = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: patch(entries.clone()),
            },
            Some(len + 50),
        )
        .unwrap();
        assert_eq!(shorter["Patch"]["patch"]["from"], 10);

        // A patch after it, as the conversation goes on, is told whole.
        let after = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: patch(entries),
            },
            None,
        )
        .unwrap();
        assert!(after["Patch"]["patch"].get("from").is_none());
        assert_eq!(places(&after).len(), len);
        assert_eq!(timed(&after).len(), len);
    }

    #[test]
    fn tells_a_phone_opening_a_long_chat_the_trace_shown_since_the_human_spoke() {
        use crate::chat::conversation::{Patch, State};
        let len = TAIL + 10;
        let mut entries = vec![
            (0, Entry::Human("why did the order vanish?".into())),
            (
                1,
                Entry::TraceShown {
                    trace: "order".into(),
                    step: Some(5),
                },
            ),
        ];
        entries.extend((2..len).map(|at| (at, Entry::Reply(format!("{at}")))));

        let opened = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: Patch {
                    len,
                    entries,
                    state: State::Idle,
                    title: None,
                    goal: None,
                    settings: Vec::new(),
                    commands: Vec::new(),
                    before_asking: State::Idle,
                    keeps: true,
                    steers: false,
                    unread: Vec::new(),
                    times: Vec::new(),
                },
            },
            Some(usize::MAX),
        )
        .unwrap();

        let told = opened["Patch"]["patch"]["entries"].as_array().unwrap();
        assert_eq!(opened["Patch"]["patch"]["from"], 10);
        assert_eq!(told[0][0], 0);
        assert_eq!(
            told[1],
            serde_json::json!([1, { "trace_shown": { "trace": "order", "step": 5 } }])
        );
        assert_eq!(told[2][0], 10);
    }

    #[test]
    fn tells_a_phone_opening_a_long_chat_the_contract_shown_since_the_human_spoke() {
        use crate::chat::conversation::{Patch, State};
        let len = TAIL + 10;
        let mut entries = vec![
            (0, Entry::Human("what happens to a retry?".into())),
            (
                1,
                Entry::ContractShown {
                    contract: "shop/order".into(),
                    at: Some("placed/unknown/retry".into()),
                },
            ),
        ];
        entries.extend((2..len).map(|at| (at, Entry::Reply(format!("{at}")))));

        let opened = for_the_phone(
            FromDaemon::Patch {
                key: 7,
                patch: Patch {
                    len,
                    entries,
                    state: State::Idle,
                    title: None,
                    goal: None,
                    settings: Vec::new(),
                    commands: Vec::new(),
                    before_asking: State::Idle,
                    keeps: true,
                    steers: false,
                    unread: Vec::new(),
                    times: Vec::new(),
                },
            },
            Some(usize::MAX),
        )
        .unwrap();

        let told = opened["Patch"]["patch"]["entries"].as_array().unwrap();
        assert_eq!(opened["Patch"]["patch"]["from"], 10);
        assert_eq!(told[0][0], 0);
        assert_eq!(
            told[1],
            serde_json::json!([
                1,
                { "contract_shown": { "contract": "shop/order", "at": "placed/unknown/retry" } }
            ])
        );
        assert_eq!(told[2][0], 10);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_the_entries_before_those_it_was_told() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            let unpaired = ask(port, &get("/entries?kept=12&before=250", ""), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");

            let request = get("/entries?kept=12&before=250", cookie);
            let asked = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 12");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Entries {
                key: 7,
                from: 50,
                to: 250,
                answer,
            }) = heard.recv().await
            else {
                panic!("coxd is not asked the entries before those told");
            };
            let call = Entry::ToolCall {
                id: "1".into(),
                title: "Read a.rs".into(),
                command: false,
                about: None,
                content: vec![Content::Text("fn a() {}".into())],
                result: None,
            };
            // The call was said by a daemon that told no time of it.
            answer
                .send(Some(vec![
                    (Entry::Reply("Done.".into()), Some(1_700_000_000_000)),
                    (call, None),
                ]))
                .unwrap();
            let told = asked.await.unwrap();
            assert!(told.starts_with("HTTP/1.1 200"), "{told}");
            let body: serde_json::Value =
                serde_json::from_str(told.split("\r\n\r\n").nth(1).unwrap()).unwrap();
            assert_eq!(
                body,
                serde_json::json!({
                    "from": 50,
                    "entries": [
                        [50, {"reply": "Done."}],
                        [51, {"tool_call": {"id": "1", "title": "Read a.rs", "result": null, "shows": 1}}],
                    ],
                    "times": [[50, 1_700_000_000_000_i64]],
                })
            );
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// A chat as coxd's Activity is told of it, kept as `kept`, in the
    /// project of `project`, standing by with nothing to say.
    fn standing_by(key: u64, kept: ChatId, project: &Path) -> activity::Chat {
        activity::Chat {
            key,
            name: format!("chat {key}"),
            cwd: project.to_owned(),
            project: project.to_owned(),
            asking: false,
            unread: false,
            goal: None,
            working: false,
            background: Vec::new(),
            parent: None,
            kept: Some(kept),
            pulls: Vec::new(),
            spent: None,
            resolved: false,
            reported: false,
            archived: false,
            steers: false,
            on_steps: Vec::new(),
            active: 0,
            cut_off: None,
        }
    }

    /// Answers the page as coxd would, with no window: the key of each
    /// chat of `told`, by the number it is kept by, and how the chats
    /// stand, with what each does `now`; and keeps what the page has it
    /// do in `done`.
    async fn play_coxd(
        mut heard: UnboundedReceiver<Internal>,
        told: activity::Told,
        now: Vec<(u64, crate::commands::Now)>,
        done: Rc<RefCell<Vec<ToDaemon>>>,
    ) {
        while let Some(asked) = heard.recv().await {
            match asked {
                Internal::Key { number, answer } => {
                    let key = told
                        .chats
                        .iter()
                        .find(|chat| chat.kept.is_some_and(|kept| kept.number() == number))
                        .map(|chat| chat.key);
                    answer.send(key).ok();
                }
                Internal::Activity { answer } => {
                    answer.send((told.clone(), now.clone())).ok();
                }
                Internal::Act { message } => done.borrow_mut().push(message),
                _ => {}
            }
        }
    }

    /// What `answer`, of the page, holds after its head, as JSON.
    fn json_of(answer: &str) -> serde_json::Value {
        let (_, body) = answer
            .split_once("\r\n\r\n")
            .expect("an answer with a head");
        serde_json::from_str(body).unwrap_or_else(|error| panic!("{error}: {answer}"))
    }

    /// A chat that asks the human something, and one at work on a plan
    /// coxd keeps, half done, in a project of `folder`, as coxd tells its
    /// Activity of them, with what each does now, and the chats.
    fn asking_and_at_work(
        folder: &Path,
    ) -> (
        activity::Told,
        Vec<(u64, crate::commands::Now)>,
        [ChatId; 2],
    ) {
        use cox_core::entry::{Step, StepState};
        let kept = cox_core::store::Store::open(&storage::path(Kept::Chats).unwrap()).unwrap();
        let asking = kept.add_chat(None, "asks").unwrap();
        let working = kept.add_chat(None, "works").unwrap();
        let step = |text: &str, state| Step {
            text: text.to_owned(),
            state,
            since: None,
            started: None,
            id: None,
        };
        kept.keep_entry(working, 0, &Entry::Human("fix it".to_owned()))
            .unwrap();
        let plan = vec![
            step("Read", StepState::Completed),
            step("Fix", StepState::InProgress),
        ];
        kept.keep_entry(working, 1, &Entry::Plan(plan)).unwrap();
        let (home, work) = (folder.join("home"), folder.join("work"));
        let told = activity::Told {
            chats: vec![
                activity::Chat {
                    asking: true,
                    ..standing_by(1, asking, &work)
                },
                activity::Chat {
                    working: true,
                    ..standing_by(2, working, &work)
                },
            ],
            projects: vec![(home.clone(), "Cox".to_owned()), (work, "work".to_owned())],
            home,
            ..activity::Told::default()
        };
        let now = vec![
            (
                1,
                crate::commands::Now {
                    asks: Some("Which way?".to_owned()),
                    ..Default::default()
                },
            ),
            (
                2,
                crate::commands::Now {
                    said: Some("Fixing it.".to_owned()),
                    running: Some(("Runs the tests".to_owned(), "cargo test".to_owned())),
                    asks: None,
                },
            ),
        ];
        (told, now, [asking, working])
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_what_goes_on_with_no_window_open() {
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.join("data")));
        let (told, now, [asking, working]) = asking_and_at_work(&folder);
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            // No window: only the page, and coxd behind it.
            let (internal, heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            tokio::task::spawn_local(play_coxd(heard, told, now, Rc::default()));
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";
            let timeline = format!("/activity/timeline?kept={}", working.number());

            for path in ["/activity", timeline.as_str()] {
                let unpaired = ask(port, &get(path, ""), "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{path}: {unpaired}");
                assert!(!unpaired.contains("Which way?"), "{unpaired}");
            }

            let answered = ask(port, &get("/activity", cookie), "").await;
            assert!(answered.starts_with("HTTP/1.1 200"), "{answered}");
            assert!(answered.contains("application/json"), "{answered}");
            let told = json_of(&answered);
            // Of every project, as the home's page, no window showing a chat.
            assert_eq!(told["home"], true, "{told}");
            assert_eq!(told["shown"], serde_json::Value::Null, "{told}");
            assert_eq!(told["busy"], 1, "{told}");
            let waiting = &told["waiting"][0];
            assert_eq!(waiting["chat"], asking.number(), "{told}");
            assert_eq!(waiting["needs"], "asks", "{told}");
            assert_eq!(waiting["asks"], "Which way?", "{told}");
            assert_eq!(waiting["where"], "work", "{told}");
            // The plan is read from what coxd keeps, and what the chat
            // does now from its conversation.
            let planned = &told["plans"][0];
            assert_eq!(planned["chat"], working.number(), "{told}");
            assert_eq!(planned["working"], true, "{told}");
            assert_eq!(planned["said"], "Fixing it.", "{told}");
            assert_eq!(planned["running"]["called"], "Runs the tests", "{told}");
            assert_eq!(planned["plan"][1]["text"], "Fix", "{told}");
            assert_eq!(
                planned["progress"],
                serde_json::json!({ "done": 1, "of": 2 }),
                "{told}"
            );
            assert_eq!(
                told["summaries"].as_array().map(Vec::len),
                Some(3),
                "{told}"
            );

            let answered = ask(port, &get(&timeline, cookie), "").await;
            assert!(answered.starts_with("HTTP/1.1 200"), "{answered}");
            let did = json_of(&answered);
            assert_eq!(did["chat"], working.number(), "{did}");
            let events = did["events"].as_array().expect("what it did when");
            assert!(
                events
                    .iter()
                    .any(|event| event["kind"] == "start" && event["text"] == "fix it"),
                "{did}"
            );

            let unnamed = ask(port, &get("/activity/timeline", cookie), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
            let none = ask(port, &get("/activity/timeline?kept=999", cookie), "").await;
            assert!(none.starts_with("HTTP/1.1 404"), "{none}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
        storage::keep_on_this_thread(None);
    }

    /// The chats kept as 11, cut off, 12, which opened the pull request
    /// #8, whose CI failed, and 13, cut off, but at work again, as coxd
    /// tells its Activity of them.
    fn cut_off_and_failed() -> activity::Told {
        use crate::github::{Check, CheckState, Mergeable, Pull, PullState, Status, Times};
        use cox_core::store::{Ended, TurnEnd};
        let kept =
            |number: i64| serde_json::from_value::<ChatId>(serde_json::json!(number)).unwrap();
        let work = Path::new("/work");
        let cut_off = Some(TurnEnd {
            at: 5,
            how: Ended::Limited,
            why: Some("resets 3pm".to_owned()),
        });
        activity::Told {
            chats: vec![
                activity::Chat {
                    cut_off: cut_off.clone(),
                    ..standing_by(1, kept(11), work)
                },
                standing_by(2, kept(12), work),
                activity::Chat {
                    cut_off,
                    working: true,
                    ..standing_by(3, kept(13), work)
                },
            ],
            projects: vec![(work.to_owned(), "work".to_owned())],
            home: "/home".into(),
            pulls: vec![activity::Pull {
                project: work.to_owned(),
                pull: Pull {
                    repo: "tennashi/cox".to_owned(),
                    number: 8,
                },
                status: Some(Status {
                    title: "pull 8".to_owned(),
                    state: PullState::Open,
                    head: "a".to_owned(),
                    checks: vec![Check {
                        name: "ci".to_owned(),
                        state: CheckState::Failed,
                        link: None,
                        ended: None,
                    }],
                    times: Times::default(),
                    review: None,
                    mergeable: Mergeable::Unknown,
                    size: None,
                }),
                author: Some(2),
            }],
            ..activity::Told::default()
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn has_a_chat_go_on_or_fix_its_ci_only_where_the_windows_activity_would() {
        let told = cut_off_and_failed();
        let done = Rc::new(RefCell::new(Vec::new()));
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            tokio::task::spawn_local(play_coxd(heard, told, Vec::new(), Rc::clone(&done)));
            let posted = |path: &str, head: &str, body: &str| {
                format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\n{head}Content-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let ours = "Cookie: cox_phone=secret\r\nX-Cox: phone\r\n";

            let unpaired = ask(
                port,
                &posted("/activity/resume?kept=11", "X-Cox: phone\r\n", "{}"),
                "",
            )
            .await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let elsewhere = ask(
                port,
                &posted(
                    "/activity/resume?kept=11",
                    "Cookie: cox_phone=secret\r\n",
                    "{}",
                ),
                "",
            )
            .await;
            assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
            assert!(done.borrow().is_empty(), "nothing is sent for them");

            // A chat cut off goes on, by the line the human would send.
            let resumed = ask(port, &posted("/activity/resume?kept=11", ours, "{}"), "").await;
            assert!(resumed.starts_with("HTTP/1.1 204"), "{resumed}");
            // Not one that was not cut off, nor one at work again, nor
            // one there is none of.
            for (path, status) in [
                ("/activity/resume?kept=12", "409"),
                ("/activity/resume?kept=13", "409"),
                ("/activity/resume?kept=99", "404"),
                ("/activity/resume", "400"),
            ] {
                let refused = ask(port, &posted(path, ours, "{}"), "").await;
                assert!(
                    refused.starts_with(&format!("HTTP/1.1 {status}")),
                    "{path}: {refused}"
                );
            }

            // The chat that opened a pull request whose CI failed is
            // asked to fix it; not another chat, nor for another pull
            // request.
            let pull = r#"{"repo":"tennashi/cox","number":8}"#;
            let fixed = ask(port, &posted("/activity/fix?kept=12", ours, pull), "").await;
            assert!(fixed.starts_with("HTTP/1.1 204"), "{fixed}");
            for (path, body, status) in [
                ("/activity/fix?kept=11", pull, "409"),
                (
                    "/activity/fix?kept=12",
                    r#"{"repo":"tennashi/cox","number":9}"#,
                    "409",
                ),
                ("/activity/fix?kept=12", "{}", "400"),
            ] {
                let refused = ask(port, &posted(path, ours, body), "").await;
                assert!(
                    refused.starts_with(&format!("HTTP/1.1 {status}")),
                    "{path} {body}: {refused}"
                );
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");

        assert_eq!(
            *done.borrow(),
            [
                ToDaemon::Submit {
                    key: 1,
                    text: activity::RESUME.to_owned(),
                    attached: Vec::new(),
                    step: None,
                },
                ToDaemon::Submit {
                    key: 2,
                    text: "CI failed on #8 (https://github.com/tennashi/cox/pull/8): ci. Fix it."
                        .to_owned(),
                    attached: Vec::new(),
                    step: None,
                },
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn does_what_the_menu_of_a_chat_does_in_the_chat_kept_as_named() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let posted = |path: &str, said: &str| {
                format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     Origin: http://x\r\nX-Cox: phone\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{said}",
                    said.len()
                )
            };
            for (said, does) in [
                (
                    r#"{"Resolve":{"key":7,"resolved":true}}"#,
                    ToDaemon::Resolve {
                        key: 3,
                        resolved: true,
                    },
                ),
                (
                    r#"{"Archive":{"key":7,"archived":false}}"#,
                    ToDaemon::Archive {
                        key: 3,
                        archived: false,
                    },
                ),
            ] {
                let unnamed = ask(port, &posted("/act", said), "").await;
                assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
                let request = posted("/act?kept=12", said);
                let done = tokio::task::spawn_local(async move { ask(port, &request, "").await });
                let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 12");
                };
                answer.send(Some(3)).unwrap();
                let done = done.await.unwrap();
                assert!(done.starts_with("HTTP/1.1 204"), "{done}");
                let Some(Internal::Act { message }) = heard.recv().await else {
                    panic!("coxd is not told what the page did");
                };
                assert_eq!(message, does, "in the chat kept as 12, not the page's key");
            }
        });
        tokio::time::timeout(Duration::from_secs(10), test)
            .await
            .expect("the page answers");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reaches_a_chat_by_the_number_it_is_kept_by_alone() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let posted = |path: &str, line: &str| {
                format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     Origin: http://x\r\nX-Cox: phone\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{line}",
                    line.len()
                )
            };
            let line = r#"{"Submit":{"key":7,"text":"go on"}}"#;

            let unpaired = ask(
                port,
                "GET /events?kept=12 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                "",
            )
            .await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let by_key = ask(port, &posted("/act", line), "").await;
            assert!(by_key.starts_with("HTTP/1.1 400"), "{by_key}");
            let old = ask(port, &posted("/act?chat=7", line), "").await;
            assert!(old.starts_with("HTTP/1.1 400"), "{old}");

            let request = posted("/act?kept=13", line);
            let gone = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 13, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 13");
            };
            answer.send(None).unwrap();
            let gone = gone.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");

            let request = posted("/act?kept=12", line);
            let done = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 12");
            };
            answer.send(Some(3)).unwrap();
            let done = done.await.unwrap();
            assert!(done.starts_with("HTTP/1.1 204"), "{done}");
            assert!(
                matches!(
                    heard.recv().await,
                    Some(Internal::Act { message: ToDaemon::Submit { key: 3, ref text, .. } }) if text == "go on"
                ),
                "the line goes to the chat kept as 12, not to the key the page held"
            );

            let opened = ask(port, &posted("/act", r#"{"NewChat":{"folder":null}}"#), "").await;
            assert!(opened.starts_with("HTTP/1.1 204"), "{opened}");
            assert!(
                matches!(
                    heard.recv().await,
                    Some(Internal::Act {
                        message: ToDaemon::NewChat { folder: None }
                    })
                ),
                "nothing done in another chat on the way"
            );

            let events = tokio::task::spawn_local(ask(
                port,
                "GET /events?chat=7 HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\r\n",
                "",
            ));
            let Some(Internal::View { id, .. }) = heard.recv().await else {
                panic!("the phone did not come");
            };
            assert!(
                matches!(
                    heard.recv().await,
                    Some(Internal::ViewChat { id: of, key: None }) if of == id
                ),
                "an address of an older coxd watches no chat"
            );
            events.abort();
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn draws_in_the_window_colors_and_shows_the_icons_to_a_paired_phone() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, _heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            // The pairing page is drawn in them too.
            let theme = ask(port, &get("/theme.css", ""), "").await;
            assert!(theme.starts_with("HTTP/1.1 200"), "{theme}");
            assert!(theme.contains("--asking-ground: #1e1b15;"), "{theme}");
            let unpaired = ask(port, &get("/project-icon/1", ""), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let cookie = "Cookie: cox_phone=secret\r\n";
            let none = ask(port, &get("/project-icon/1", cookie), "").await;
            assert!(none.starts_with("HTTP/1.1 404"), "{none}");
            let elsewhere = ask(port, &get("/project-icon/..%2fphone-token", cookie), "").await;
            assert!(elsewhere.starts_with("HTTP/1.1 404"), "{elsewhere}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn serves_the_map_page_and_the_chats_map_to_a_paired_phone_alone() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            for path in [
                "/map/",
                "/map/app.js",
                "/map/theme.css",
                "/map/api/map?kept=12",
            ] {
                let unpaired = ask(port, &get(path, ""), "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{path}: {unpaired}");
            }

            // The files the window's stage serves, and the theme beside
            // them, which the phone's page may frame, and no other.
            let page = ask(port, &get("/map/", cookie), "").await;
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            assert!(
                page.contains("content-type: text/html; charset=utf-8"),
                "{page}"
            );
            assert!(
                page.contains(&format!("content-security-policy: {FRAMED_POLICY}")),
                "{page}"
            );
            assert!(FRAMED_POLICY.contains("default-src 'self'"));
            assert!(FRAMED_POLICY.contains("frame-ancestors 'self'"));
            assert!(page.contains("href=\"./theme.css\""), "{page}");
            assert!(
                !page.contains("\"cox:"),
                "nothing the phone refuses: {page}"
            );
            for (file, bytes) in crate::map::PAGE {
                let served = ask(port, &get(&format!("/map/{file}"), cookie), "").await;
                assert!(served.starts_with("HTTP/1.1 200"), "{file}: {served}");
                assert!(served.contains(kind_of(file)), "{file}: {served}");
                assert!(
                    served.ends_with(std::str::from_utf8(bytes).unwrap()),
                    "{file} is served as it is"
                );
            }
            let theme = ask(port, &get("/map/theme.css", cookie), "").await;
            assert!(theme.contains("text/css"), "{theme}");
            assert!(theme.contains("--asking-ground: #1e1b15;"), "{theme}");
            let missing = ask(port, &get("/map/../app.js", cookie), "").await;
            assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");

            // The map of the project where the chat kept as 12 works, as
            // the window's Map page asks for it.
            let unnamed = ask(port, &get("/map/api/map", cookie), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
            for (path, asked, again) in [
                ("/map/api/map?kept=12", None, false),
                ("/map/api/map/use%3Aflow?kept=12", Some("use:flow"), false),
                ("/map/api/map/again/use?kept=12", Some("use"), true),
            ] {
                let request = get(path, cookie);
                let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
                let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 12");
                };
                answer.send(Some(7)).unwrap();
                let Some(Internal::Map {
                    of: WhoseFolder::Chat(7),
                    name,
                    again: drawn_again,
                    part,
                    answer,
                }) = heard.recv().await
                else {
                    panic!("coxd is not asked the map of the chat 7");
                };
                assert_eq!((name.as_deref(), drawn_again), (asked, again), "{path}");
                assert_eq!(part, crate::map::Part::default(), "{path}");
                answer.send(Some(r#"{"state":"none"}"#.to_owned())).unwrap();
                let told = told.await.unwrap();
                assert!(told.starts_with("HTTP/1.1 200"), "{path}: {told}");
                assert!(told.contains("content-type: application/json"), "{told}");
                assert!(told.ends_with(r#"{"state":"none"}"#), "{told}");
            }
            let request = get("/map/api/map?kept=13", cookie);
            let gone = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 13, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 13");
            };
            answer.send(None).unwrap();
            let gone = gone.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
            let deeper = ask(port, &get("/map/api/map/a/b?kept=12", cookie), "").await;
            assert!(deeper.starts_with("HTTP/1.1 404"), "{deeper}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// A project whose one trace is `my order`: an order placed, its
    /// answer lost.
    fn traced_project() -> crate::testing::TempDir {
        let project = crate::testing::TempDir::new();
        std::fs::create_dir_all(project.join("traces")).unwrap();
        std::fs::write(
            project.join("traces/my order.json"),
            include_str!("../trace/fixtures/order-commit-lost.json"),
        )
        .unwrap();
        project
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_the_traces_of_the_project_its_chat_works_in() {
        let project = traced_project();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            // Read by coxd itself, as the window's Contracts page asks.
            let unnamed = ask(port, &get("/map/api/trace/my%20order", cookie), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
            let mut told = async |path: &str| {
                let request = get(path, cookie);
                let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
                let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 12");
                };
                answer.send(Some(7)).unwrap();
                let Some(Internal::Folder {
                    of: WhoseFolder::Chat(7),
                    answer,
                }) = heard.recv().await
                else {
                    panic!("coxd is not asked where the chat 7 works");
                };
                answer.send(Some(project.to_path_buf())).unwrap();
                let told = told.await.unwrap();
                assert!(told.starts_with("HTTP/1.1 200"), "{path}: {told}");
                assert!(told.contains("content-type: application/json"), "{told}");
                let (_, body) = told.split_once("\r\n\r\n").unwrap();
                serde_json::from_str::<serde_json::Value>(body).unwrap()
            };
            // On the list as a single trace, and each told by its name.
            let listed = told("/map/api/contract?kept=12").await;
            assert_eq!(listed["contracts"], serde_json::json!([]));
            assert_eq!(listed["traces"][0]["name"], "my order");
            assert_eq!(listed["traces"][0]["verdict"], "conformant");
            let drawn = told("/map/api/trace/my%20order?kept=12").await;
            assert_eq!(drawn["state"], "drawn");
            assert_eq!(drawn["file"], "traces/my order.json");
            assert_eq!(drawn["trace"]["steps"].as_array().unwrap().len(), 10);
            let tag = drawn["tag"].as_str().unwrap();
            let again = told(&format!("/map/api/trace/my%20order?kept=12&seen={tag}")).await;
            assert_eq!(again, serde_json::json!({ "state": "same", "tag": tag }));
            let other = told("/map/api/trace/lease?kept=12").await;
            assert_eq!(other["state"], "missing");
            assert_eq!(other["names"], serde_json::json!(["my order"]));

            let request = get("/map/api/trace/my%20order?kept=13", cookie);
            let gone = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 13, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 13");
            };
            answer.send(None).unwrap();
            let gone = gone.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
            let deeper = ask(port, &get("/map/api/trace/a/b?kept=12", cookie), "").await;
            assert!(deeper.starts_with("HTTP/1.1 404"), "{deeper}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn sends_what_opens_the_contracts_page_it_had_to_the_map_page() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let cookie = "Cookie: cox_phone=secret\r\n";

            for path in [
                "/contract/?kept=12",
                "/map/api/contract?kept=12",
                "/map/api/contract/order?kept=12",
            ] {
                let unpaired = ask(port, &get(path, ""), "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{path}: {unpaired}");
            }
            let sent = ask(port, &get("/contract/?kept=12", cookie), "").await;
            assert!(sent.starts_with("HTTP/1.1 303"), "{sent}");
            assert!(
                sent.contains("location: /map/?kept=12&was=contract\r\n"),
                "{sent}"
            );
            let file = ask(port, &get("/contract/app.js", cookie), "").await;
            assert!(file.starts_with("HTTP/1.1 404"), "{file}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_the_contracts_of_the_project_it_names() {
        let folder = TempDir::new();
        std::fs::create_dir_all(folder.join("contracts/order")).unwrap();
        std::fs::write(
            folder.join("contracts/order/contract.json"),
            include_str!("../contract/fixtures/order.json"),
        )
        .unwrap();
        let project: ProjectId = serde_json::from_str("3").unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let request = "GET /map/api/contract?project=3 HTTP/1.1\r\nHost: x\r\n\
                Cookie: cox_phone=secret\r\nConnection: close\r\n\r\n";
            let told = tokio::task::spawn_local(async move { ask(port, request, "").await });
            let Some(Internal::Folder { of, answer }) = heard.recv().await else {
                panic!("coxd is not asked where the project is");
            };
            assert_eq!(of, WhoseFolder::Project(project));
            answer.send(Some(folder.to_path_buf())).unwrap();
            let told = told.await.unwrap();
            assert!(told.starts_with("HTTP/1.1 200"), "{told}");
            assert!(told.contains(r#""name":"order""#), "{told}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// What a paired phone is told at `path`, as JSON, of the chat kept
    /// as 12, which is the chat 7 and works in `project`.
    async fn told_of_the_chat(
        port: u16,
        heard: &mut tokio::sync::mpsc::UnboundedReceiver<Internal>,
        project: &Path,
        path: &str,
    ) -> serde_json::Value {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
             Connection: close\r\n\r\n"
        );
        let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
        let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
            panic!("coxd is not asked the key of the chat kept as 12");
        };
        answer.send(Some(7)).unwrap();
        let Some(Internal::Folder {
            of: WhoseFolder::Chat(7),
            answer,
        }) = heard.recv().await
        else {
            panic!("coxd is not asked where the chat 7 works");
        };
        answer.send(Some(project.to_path_buf())).unwrap();
        let told = told.await.unwrap();
        assert!(told.starts_with("HTTP/1.1 200"), "{path}: {told}");
        assert!(told.contains("content-type: application/json"), "{told}");
        let (_, body) = told.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_paired_phone_the_contracts_of_the_project_its_chat_works_in() {
        let project = TempDir::new();
        std::fs::create_dir_all(project.join("contracts/my order")).unwrap();
        for (file, text) in [
            (
                "contract.json",
                include_str!("../contract/fixtures/order.json"),
            ),
            (
                "evidence.json",
                include_str!("../contract/fixtures/order.evidence.json"),
            ),
        ] {
            std::fs::write(project.join("contracts/my order").join(file), text).unwrap();
        }
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |path: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     Connection: close\r\n\r\n"
                )
            };

            let unnamed = ask(port, &get("/map/api/contract"), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
            let mut told =
                async |path: &str| told_of_the_chat(port, &mut heard, &project, path).await;
            let listed = told("/map/api/contract?kept=12").await;
            assert_eq!(listed["state"], "listed");
            assert_eq!(listed["contracts"][0]["name"], "my order");
            assert_eq!(listed, told("/map/api/contract/?kept=12").await);
            let tag = listed["tag"].as_str().unwrap();
            let same = told(&format!("/map/api/contract?kept=12&seen={tag}")).await;
            assert_eq!(same, serde_json::json!({ "state": "same", "tag": tag }));
            let drawn = told("/map/api/contract/my%20order?kept=12").await;
            assert_eq!(drawn["state"], "drawn");
            assert_eq!(drawn["file"], "contracts/my order/contract.json");
            assert_eq!(drawn["contract"]["title"], "Place an order");
            let tag = drawn["tag"].as_str().unwrap();
            let again = told(&format!("/map/api/contract/my%20order?kept=12&seen={tag}")).await;
            assert_eq!(again, serde_json::json!({ "state": "same", "tag": tag }));
            let other = told("/map/api/contract/lease?kept=12").await;
            assert_eq!(other["state"], "missing");
            assert_eq!(other["names"], serde_json::json!(["my order"]));
            // A contract of the project's folder is measured in no
            // repository, and wants no map of it drawn.
            assert!(heard.try_recv().is_err());

            let request = get("/map/api/contract?kept=13");
            let gone = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { number: 13, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 13");
            };
            answer.send(None).unwrap();
            let gone = gone.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
            let deeper = ask(port, &get("/map/api/contract/a/b?kept=12"), "").await;
            assert!(deeper.starts_with("HTTP/1.1 404"), "{deeper}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn has_the_map_a_contract_waits_for_drawn_once_and_answers_without_it() {
        let data = TempDir::new();
        storage::keep_on_this_thread(Some(data.to_path_buf()));
        let project = TempDir::new();
        let shop = project.join("directories/shop");
        for (file, text) in [
            (
                "maps/use.json",
                r#"{ "nodes": { "shop": { "name": "Shop" }, "orders": { "name": "Orders" } },
                     "top": { "center": "shop" },
                     "levels": { "shop": { "box": [0, 0, 600, 300], "parts": { "orders": [40, 40] } } },
                     "states": { "orders": { "name": "Orders table", "in": "orders" } } }"#,
            ),
            (
                "directories/shop/contracts/order/contract.json",
                include_str!("../contract/fixtures/order.json"),
            ),
        ] {
            let file = project.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        crate::testing::run_git(&shop, &["init", "--quiet"]).unwrap();
        crate::testing::run_git(&shop, &["add", "--all"]).unwrap();
        crate::testing::run_git(&shop, &["commit", "--quiet", "-m", "c"]).unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let mut told =
                async |path: &str| told_of_the_chat(port, &mut heard, &project, path).await;

            let drawn = told("/map/api/contract/shop%2Forder?kept=12").await;
            assert_eq!(drawn["state"], "drawn");
            assert_eq!(drawn["contract"]["map"]["is"], "wanted");
            assert_eq!(drawn.get("map_wanted"), None, "the page is not told it");

            // Asked of coxd's main loop for nothing but the drawing, and
            // once, however often the page asks.
            let Ok(Internal::Map {
                of: WhoseFolder::Chat(7),
                name,
                again: false,
                part: crate::map::Part::Nothing,
                ..
            }) = heard.try_recv()
            else {
                panic!("the map is not asked for");
            };
            assert_eq!(name.as_deref(), Some("use"));
            let mut told =
                async |path: &str| told_of_the_chat(port, &mut heard, &project, path).await;
            let again = told("/map/api/contract/shop%2Forder?kept=12").await;
            assert_eq!(again["contract"]["map"]["is"], "wanted");
            assert!(heard.try_recv().is_err(), "the map is asked for once");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
        storage::keep_on_this_thread(None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn packs_a_trace_for_a_phone_that_reads_gzip() {
        let project = traced_project();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let request = "GET /map/api/trace/my%20order?kept=12 HTTP/1.1\r\nHost: x\r\n\
                Cookie: cox_phone=secret\r\nAccept-Encoding: gzip, deflate, br\r\n\
                Connection: close\r\n\r\n";
            let told = tokio::task::spawn_local(async move { ask_bytes(port, request).await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 12");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Folder {
                of: WhoseFolder::Chat(7),
                answer,
            }) = heard.recv().await
            else {
                panic!("coxd is not asked where the chat 7 works");
            };
            answer.send(Some(project.to_path_buf())).unwrap();

            let (top, body) = told.await.unwrap();
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            assert!(top.contains("content-encoding: gzip"), "{top}");
            assert!(top.contains("content-type: application/json"), "{top}");
            let mut plain = String::new();
            flate2::read::GzDecoder::new(body.as_slice())
                .read_to_string(&mut plain)
                .expect("it is gzip");
            let drawn: serde_json::Value = serde_json::from_str(&plain).unwrap();
            assert_eq!(drawn["state"], "drawn");
            assert!(
                body.len() * 2 < plain.len(),
                "{} of {}",
                body.len(),
                plain.len()
            );
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// What a conversation is steered with, as its agent's pill and the
    /// thread's habits, is in the head, under the ruler: the head stays
    /// while the conversation scrolls, and the page shows a conversation
    /// from its end.
    #[test]
    fn the_page_keeps_the_controls_of_a_conversation_in_its_head() {
        let page = cox_phone_page::file("/").unwrap();
        let at = |part: &str| {
            page.find(part)
                .unwrap_or_else(|| panic!("the page lacks {part}"))
        };

        let head = at("<header id=\"head\">");
        let pulse = at("<div id=\"pulse\"");
        let controls = at("<div id=\"controls\"");
        let end = at("</header>");

        assert!(head < pulse && pulse < controls && controls < end);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_phone_paired_or_not_is_told_to_put_the_page_on_its_home_screen_with_coxs_icon() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str, cookie: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let paired = "Cookie: cox_phone=secret\r\n";

            // The page, and the page that pairs a phone, say the same of
            // the home screen.
            for (cookie, status) in [(paired, "200"), ("", "401")] {
                let (head, page) = ask_bytes(port, &get("/", cookie)).await;
                assert!(head.starts_with(&format!("HTTP/1.1 {status}")), "{head}");
                // The page names its files by its tag, and its colors by
                // theirs, 16 letters.
                let page = String::from_utf8(page).unwrap();
                let mut pieces = page.replace(&named(""), "");
                let mut page = String::new();
                while let Some((before, after)) = pieces.split_once("?v=") {
                    page.push_str(before);
                    pieces = after[16..].to_owned();
                }
                page.push_str(&pieces);
                for says in ON_A_HOME_SCREEN {
                    assert!(page.contains(says), "{status} lacks {says}: {page}");
                }
                assert!(
                    !page.contains("apple-mobile-web-app-status-bar-style"),
                    "{status}: {page}"
                );
            }
            let (head, refused) = ask_bytes(port, &get("/pair/guess", "")).await;
            assert!(head.starts_with("HTTP/1.1 403"), "{head}");
            let refused = String::from_utf8(refused).unwrap();
            assert!(refused.contains(ON_A_HOME_SCREEN[3]), "{refused}");

            // A phone gets every icon the page or the manifest names
            // without the cookie, as a PNG of the size it is named by.
            let (head, manifest) = ask_bytes(port, &get("/manifest.webmanifest", "")).await;
            assert!(head.starts_with("HTTP/1.1 200"), "{head}");
            let manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
            assert_eq!(manifest["display"], "standalone");
            let mut named = vec![("/apple-touch-icon.png".to_owned(), "180x180".to_owned())];
            for icon in manifest["icons"].as_array().unwrap() {
                assert_eq!(icon["type"], "image/png", "{icon}");
                named.push((
                    icon["src"].as_str().unwrap().to_owned(),
                    icon["sizes"].as_str().unwrap().to_owned(),
                ));
            }
            assert!(
                named.iter().any(|(_, sizes)| sizes == "192x192")
                    && named.iter().any(|(_, sizes)| sizes == "512x512"),
                "{named:?}"
            );
            for (at, sizes) in named {
                let (head, png) = ask_bytes(port, &get(&at, "")).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{at}: {head}");
                assert!(head.contains("content-type: image/png"), "{at}: {head}");
                assert!(head.contains("etag: W/\""), "{at}: {head}");
                let icon = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
                    .unwrap_or_else(|why| panic!("{at} is no PNG: {why}"));
                assert_eq!(format!("{}x{}", icon.width(), icon.height()), sizes, "{at}");
                let (head, to_the_paired) = ask_bytes(port, &get(&at, paired)).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{at}: {head}");
                assert_eq!(to_the_paired, png, "{at}");
            }

            // What is beside the icons stays the paired phone's alone.
            let (head, _) = ask_bytes(port, &get("/icon-64.png", "")).await;
            assert!(head.starts_with("HTTP/1.1 401"), "{head}");
            let (head, _) = ask_bytes(port, &get("/icon-64.png", paired)).await;
            assert!(head.starts_with("HTTP/1.1 404"), "{head}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// The head of what `request` is answered, and what it holds, as it
    /// was sent.
    async fn ask_bytes(port: u16, request: &str) -> (String, Vec<u8>) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        let end = answer
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .expect("the answer has a head");
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        (head, answer[end + 4..].to_vec())
    }

    #[tokio::test(flavor = "current_thread")]
    async fn packs_a_map_and_a_pages_file_for_a_phone_that_reads_gzip() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let get = |path: &str, accepts: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     {accepts}Connection: close\r\n\r\n"
                )
            };
            let unpacked = |bytes: &[u8]| {
                let mut plain = Vec::new();
                flate2::read::GzDecoder::new(bytes)
                    .read_to_end(&mut plain)
                    .expect("it is gzip");
                plain
            };
            let gzip = "Accept-Encoding: gzip, deflate, br\r\n";

            let map = format!(r#"{{"state":"ready","map":"{}"}}"#, "type ".repeat(4000));
            let request = get("/map/api/map?kept=12", gzip);
            let told = tokio::task::spawn_local(async move { ask_bytes(port, &request).await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat kept as 12");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Map { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked the map of the chat 7");
            };
            answer.send(Some(map.clone())).unwrap();
            let (top, body) = told.await.unwrap();
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            assert!(top.contains("content-encoding: gzip"), "{top}");
            assert!(top.contains("vary: Accept-Encoding"), "{top}");
            assert!(top.contains("content-type: application/json"), "{top}");
            assert!(
                body.len() * 10 < map.len(),
                "{} bytes of {}",
                body.len(),
                map.len()
            );
            assert_eq!(unpacked(&body), map.as_bytes());

            let (_, canvas) = crate::map::PAGE
                .iter()
                .find(|(file, _)| *file == "canvas.js")
                .unwrap();
            let (top, body) = ask_bytes(port, &get("/map/canvas.js", gzip)).await;
            assert!(top.contains("content-encoding: gzip"), "{top}");
            assert!(top.contains(FRAMED_POLICY), "{top}");
            assert_eq!(unpacked(&body), *canvas);

            // As it is: for a phone that does not read gzip, and what is
            // too short to gain by it.
            for accepts in ["", "Accept-Encoding: br, gzip;q=0\r\n"] {
                let (top, body) = ask_bytes(port, &get("/map/canvas.js", accepts)).await;
                assert!(!top.contains("content-encoding"), "{accepts}: {top}");
                assert_eq!(body, *canvas);
            }
            let (top, body) = ask_bytes(port, &get("/map/plugin.json", gzip)).await;
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            assert!(!top.contains("content-encoding"), "{top}");
            assert!(body.len() < PACKED_FROM);
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// What a stream of events holds, as a phone reads it off `stream`
    /// after the answer's head: the chunks it is sent in, put together,
    /// and unpacked as they come when the stream is gzip.
    struct Followed {
        stream: tokio::net::TcpStream,
        /// What came and is not yet read as a chunk.
        came: Vec<u8>,
        /// What unpacks the chunks, if the stream is packed, and what
        /// the chunks held.
        held: Result<flate2::write::GzDecoder<Vec<u8>>, Vec<u8>>,
    }

    impl Followed {
        /// Asks `port` for `request`, and reads the head of the answer.
        async fn asked(port: u16, request: &str) -> (String, Self) {
            use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
            let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut came = Vec::new();
            let end = loop {
                if let Some(end) = came.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    break end;
                }
                let mut chunk = [0_u8; 4096];
                let read = stream.read(&mut chunk).await.unwrap();
                assert_ne!(read, 0, "the answer has a head");
                came.extend_from_slice(&chunk[..read]);
            };
            let top = String::from_utf8_lossy(&came[..end]).into_owned();
            let held = if top.contains("content-encoding: gzip") {
                Ok(flate2::write::GzDecoder::new(Vec::new()))
            } else {
                Err(Vec::new())
            };
            let came = came.split_off(end + 4);
            (top, Self { stream, came, held })
        }

        /// The chunks that came whole, taken out of what came.
        fn chunks(&mut self) -> Vec<u8> {
            let mut whole = Vec::new();
            loop {
                let Some(line) = self.came.windows(2).position(|bytes| bytes == b"\r\n") else {
                    return whole;
                };
                let size = std::str::from_utf8(&self.came[..line]).unwrap();
                let size = usize::from_str_radix(size, 16).unwrap();
                let end = line + 2 + size + 2;
                if self.came.len() < end {
                    return whole;
                }
                whole.extend_from_slice(&self.came[line + 2..end - 2]);
                self.came.drain(..end);
            }
        }

        /// What the stream told so far, as text.
        fn told(&mut self) -> String {
            use std::io::Write as _;
            let chunks = self.chunks();
            let told = match &mut self.held {
                Ok(gzip) => {
                    gzip.write_all(&chunks).expect("it is gzip");
                    gzip.flush().expect("it is gzip");
                    gzip.get_ref()
                }
                Err(plain) => {
                    plain.extend_from_slice(&chunks);
                    plain
                }
            };
            String::from_utf8_lossy(told).into_owned()
        }

        /// Reads until the stream told `until`, and answers all it told.
        async fn until(&mut self, until: &str) -> String {
            use tokio::io::AsyncReadExt as _;
            loop {
                let told = self.told();
                if told.contains(until) {
                    return told;
                }
                let mut chunk = [0_u8; 4096];
                let read = self.stream.read(&mut chunk).await.unwrap();
                assert_ne!(read, 0, "the stream ended before {until}: {told}");
                self.came.extend_from_slice(&chunk[..read]);
            }
        }

        /// Reads to the end of the stream, and answers whether what
        /// packed it, if anything did, ended whole.
        async fn ended(mut self) -> bool {
            use tokio::io::AsyncReadExt as _;
            let mut rest = Vec::new();
            self.stream.read_to_end(&mut rest).await.unwrap();
            self.came.extend_from_slice(&rest);
            self.told();
            match self.held {
                Ok(gzip) => gzip.finish().is_ok(),
                Err(_) => true,
            }
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_a_phone_first_the_tag_of_the_page_it_serves_which_the_page_says_too() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |path: &str, accepts: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     {accepts}Connection: close\r\n\r\n"
                )
            };
            let page = ask(port, &get("/", ""), "").await;
            let (_, tag) = page
                .split_once(r#"<meta name="page-tag" content=""#)
                .expect("the page says its tag");
            let tag = &tag[..tag.find('"').unwrap()];
            assert!(!tag.is_empty(), "{page}");
            let served = ask(port, &get(&named("/readings/fresh.js"), ""), "").await;
            assert!(served.ends_with(cox_phone_page::file("/readings/fresh.js").unwrap()));
            assert!(loads(&page, "/readings/fresh.js"), "{page}");

            // Before coxd has anything to tell of the chats, packed or not.
            let first = format!("data: {{\"Page\":\"{tag}\"}}\n\n");
            for accepts in ["", "Accept-Encoding: gzip\r\n"] {
                let (_, mut stream) = Followed::asked(port, &get("/events", accepts)).await;
                let Some(Internal::View { phone, .. }) = heard.recv().await else {
                    panic!("the phone did not come");
                };
                assert_eq!(stream.until("\n\n").await, first, "{accepts}");
                phone.send(FromDaemon::Staged {}).unwrap();
                let told = stream.until("Staged").await;
                assert!(told.starts_with(&first), "{accepts}: {told}");
                drop(phone);
                assert!(stream.ended().await, "{accepts}");
                while !matches!(heard.recv().await, Some(Internal::Unview { .. })) {}
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn packs_the_events_one_by_one_for_a_phone_that_reads_gzip() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let get = |accepts: &str| {
                format!(
                    "GET /events HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     {accepts}Connection: close\r\n\r\n"
                )
            };
            let listed =
                r#"data: {"Listing":{"projects":[],"chats":[],"archived":[],"agents":[],"tag":""#;
            let staged = "data: {\"Staged\":{}}\n\n";
            for (accepts, packs) in [
                ("Accept-Encoding: gzip, deflate, br\r\n", true),
                ("Accept-Encoding: br, gzip;q=0\r\n", false),
                ("", false),
            ] {
                let (top, mut stream) = Followed::asked(port, &get(accepts)).await;
                assert!(top.starts_with("HTTP/1.1 200"), "{top}");
                assert!(top.contains("content-type: text/event-stream"), "{top}");
                assert_eq!(top.contains("content-encoding: gzip"), packs, "{top}");
                assert_eq!(top.contains("vary: Accept-Encoding"), packs, "{top}");
                let Some(Internal::View { phone, .. }) = heard.recv().await else {
                    panic!("the phone did not come");
                };
                assert!(matches!(
                    heard.recv().await,
                    Some(Internal::ViewChat { key: None, .. })
                ));

                // Each event is read whole before the next is told: none
                // waits in what packs the stream for more to come.
                let page = stream.until("\"}\n\n").await;
                phone
                    .send(FromDaemon::Listing(super::super::wire::Listing::default()))
                    .unwrap();
                let told = stream.until("\"}}\n\n").await;
                let told = told.strip_prefix(&page).unwrap_or(&told);
                assert!(told.starts_with(listed), "{accepts}: {told}");
                phone.send(FromDaemon::Staged {}).unwrap();
                // The stream's first beat may come behind it.
                let told = stream.until(staged).await.replace(": beat\n\n", "");
                assert!(told.ends_with(staged), "{accepts}: {told}");

                drop(phone);
                assert!(stream.ended().await, "{accepts}: what packed it is cut off");
                assert!(matches!(heard.recv().await, Some(Internal::Unview { .. })));
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the phone is told in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_phone_not_paired_gets_all_that_the_page_that_pairs_it_names() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get =
                |path: &str| format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
            let (head, page) = ask_bytes(port, &get("/")).await;
            assert!(head.starts_with("HTTP/1.1 401"), "{head}");
            assert_eq!(page, NOT_PAIRED.as_bytes());

            let asked: Vec<&str> = NOT_PAIRED
                .split("href=\"")
                .skip(1)
                .filter_map(|after| after.split('"').next())
                .collect();
            // Its look is the window's colors and the stylesheets the page
            // keeps for it, which a phone gets before it is paired.
            let styles: Vec<&str> = NOT_PAIRED
                .split("rel=\"stylesheet\" href=\"")
                .skip(1)
                .filter_map(|after| after.split('"').next())
                .collect();
            let mut look = vec!["/theme.css"];
            look.extend(cox_phone_page::PAIRING);
            assert_eq!(styles, look);
            for style in cox_phone_page::PAIRING {
                assert!(PUBLIC.contains(style), "{style}");
            }
            for name in asked {
                let (head, _) = ask_bytes(port, &get(name)).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{name}: {head}");
            }

            // The page a phone has once paired names its manifest by the
            // page's tag, and a browser asks for that without the cookie.
            let manifest = named("/manifest.webmanifest");
            let (head, _) = ask_bytes(port, &get(&manifest)).await;
            assert!(head.starts_with("HTTP/1.1 200"), "{manifest}: {head}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_phone_that_holds_a_file_of_the_page_as_it_is_is_not_sent_it_again() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str, with: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     {with}Connection: close\r\n\r\n"
                )
            };
            let tag_of = |head: &str| {
                let (_, tag) = head.split_once("etag: ").expect("the answer has a tag");
                tag.lines().next().unwrap().to_owned()
            };
            let gzip = "Accept-Encoding: gzip, deflate, br\r\n";
            let (_, canvas) = crate::map::PAGE
                .iter()
                .find(|(file, _)| *file == "canvas.js")
                .unwrap();
            let look = theme::css().into_bytes();
            let page = cox_phone_page::file("/").unwrap();
            let page = versioned(page, &cox_phone_page::tag_of(&look)).into_bytes();
            let files: [(&str, &[u8]); 5] = [
                ("/", &page),
                ("/sw.js", cox_phone_page::file("/sw.js").unwrap().as_bytes()),
                (
                    "/base.css",
                    cox_phone_page::file("/base.css").unwrap().as_bytes(),
                ),
                ("/theme.css", &look),
                ("/map/canvas.js", canvas),
            ];
            let mut tags = BTreeSet::new();
            for (path, file) in files {
                let (head, body) = ask_bytes(port, &get(path, "")).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}");
                assert!(head.contains("cache-control: no-cache"), "{path}: {head}");
                assert_eq!(body, file, "{path}");
                let tag = tag_of(&head);
                assert!(tag.starts_with("W/\""), "{path}: {tag}");

                // The phone holds it as it is, packed or not, alone or
                // among other tags, and whichever way it writes the tag.
                let strong = tag.trim_start_matches("W/");
                for held in [
                    format!("If-None-Match: {tag}\r\n"),
                    format!("If-None-Match: {strong}\r\n"),
                    format!("If-None-Match: \"other\", {tag}\r\n"),
                    format!("If-None-Match: {tag}\r\n{gzip}"),
                ] {
                    let (head, body) = ask_bytes(port, &get(path, &held)).await;
                    assert!(head.starts_with("HTTP/1.1 304"), "{path}, {held}: {head}");
                    assert_eq!(tag_of(&head), tag, "{path}, {held}");
                    assert!(head.contains("cache-control: no-cache"), "{path}: {head}");
                    assert!(!head.contains("content-encoding"), "{path}: {head}");
                    assert!(body.is_empty(), "{path}, {held}: {} bytes", body.len());
                }

                // It holds another, as of a coxd before this one.
                let other = "If-None-Match: W/\"0123456789abcdef\"\r\n";
                let (head, body) = ask_bytes(port, &get(path, other)).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}");
                assert_eq!(tag_of(&head), tag, "{path}");
                assert_eq!(body, file, "{path}");

                // Packed, it goes by the same tag.
                let (head, _) = ask_bytes(port, &get(path, gzip)).await;
                assert!(head.contains("content-encoding: gzip"), "{path}: {head}");
                assert_eq!(tag_of(&head), tag, "{path}");
                tags.insert(tag);
            }
            assert_eq!(tags.len(), files.len(), "each file has a tag of its own");

            // What is no file of the page has no tag.
            let (head, _) = ask_bytes(port, &get("/nothing", "")).await;
            assert!(head.starts_with("HTTP/1.1 404"), "{head}");
            assert!(!head.contains("etag"), "{head}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_phone_keeps_a_file_the_page_names_by_its_tag_without_asking_again() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, _heard) = served(Telemetry::off()).await;
            let get = |path: &str, with: &str| {
                format!(
                    "GET {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     {with}Connection: close\r\n\r\n"
                )
            };
            let kept = "cache-control: private, max-age=31536000, immutable";
            let etag_of = |head: &str| {
                let (_, tag) = head.split_once("etag: ").expect("the answer has a tag");
                tag.lines().next().unwrap().to_owned()
            };

            let (head, page) = ask_bytes(port, &get("/", "")).await;
            assert!(head.starts_with("HTTP/1.1 200"), "{head}");
            assert!(head.contains("cache-control: no-cache"), "{head}");
            let page = String::from_utf8(page).unwrap();
            assert!(
                !page.contains("<html lang=\"en\" data-telemetry>"),
                "{page}"
            );

            let tag = page_tag();
            for (at, _, holds) in cox_phone_page::FILES {
                let by_tag = named(at);
                if *at == "/" || *at == "/sw.js" {
                    // The page and the service worker go by their paths
                    // alone, and are asked for each time.
                    assert!(!page.contains(&format!("\"{by_tag}\"")), "{at}: {page}");
                    let (head, _) = ask_bytes(port, &get(at, "")).await;
                    assert!(head.starts_with("HTTP/1.1 200"), "{at}: {head}");
                    assert!(head.contains("cache-control: no-cache"), "{at}: {head}");
                    let (head, _) = ask_bytes(port, &get(&by_tag, "")).await;
                    assert!(head.starts_with("HTTP/1.1 404"), "{by_tag}: {head}");
                    assert!(head.contains("cache-control: no-store"), "{by_tag}: {head}");
                    continue;
                }
                // The page names all but the look of the page that pairs a
                // phone, which coxd writes itself.
                let pairs = cox_phone_page::PAIRING[1..].contains(at);
                let named = page.contains(&format!("\"{by_tag}\""));
                assert_eq!(named, !pairs, "{at}: {page}");
                assert!(!page.contains(&format!("\"{at}\"")), "{at}: {page}");

                let (head, body) = ask_bytes(port, &get(&by_tag, "")).await;
                assert!(head.starts_with("HTTP/1.1 200"), "{by_tag}: {head}");
                assert!(head.contains(kept), "{by_tag}: {head}");
                assert_eq!(body, holds.as_bytes(), "{by_tag}");
                let holding = format!("If-None-Match: {}\r\n", etag_of(&head));
                let (head, _) = ask_bytes(port, &get(&by_tag, &holding)).await;
                assert!(head.starts_with("HTTP/1.1 304"), "{by_tag}: {head}");

                // By a tag the page has no more, as a page of a coxd
                // before this one names it, the phone is sent on to the
                // file by the tag the page has now, and keeps nothing of
                // that.
                let stale = format!("/v/0123456789abcdef{at}");
                let (head, body) = ask_bytes(port, &get(&stale, "")).await;
                assert!(head.starts_with("HTTP/1.1 307"), "{stale}: {head}");
                assert!(
                    head.contains(&format!("location: {by_tag}\r\n")),
                    "{stale}: {head}"
                );
                assert!(head.contains("cache-control: no-store"), "{stale}: {head}");
                assert!(!head.contains("etag"), "{stale}: {head}");
                assert!(body.is_empty(), "{stale}");

                // By its path alone it is only what a phone gets before it
                // has the page.
                let (head, _) = ask_bytes(port, &get(at, "")).await;
                if PUBLIC.contains(at) {
                    assert!(head.starts_with("HTTP/1.1 200"), "{at}: {head}");
                    assert!(head.contains("cache-control: no-cache"), "{at}: {head}");
                } else {
                    assert!(head.starts_with("HTTP/1.1 404"), "{at}: {head}");
                }
            }

            // No tag names what is no file of the page, nor what coxd
            // answers elsewhere, and nothing of the answer is kept.
            for path in [
                format!("/v/{tag}/nothing.js"),
                "/v/0123456789abcdef/nothing.js".to_owned(),
                format!("/v/{tag}/events"),
                format!("/v/{tag}/theme.css"),
                format!("/v/{tag}"),
            ] {
                let (head, _) = ask_bytes(port, &get(&path, "")).await;
                assert!(head.starts_with("HTTP/1.1 404"), "{path}: {head}");
                assert!(!head.contains("immutable"), "{path}: {head}");
            }

            // The window's colors go by a tag of their own.
            let look = page
                .split('"')
                .find(|name| name.starts_with("/theme.css?v="))
                .unwrap_or_else(|| panic!("the page names its colors by no tag: {page}"));
            let (head, _) = ask_bytes(port, &get(look, "")).await;
            assert!(head.contains(kept), "{look}: {head}");
            let (head, _) = ask_bytes(port, &get("/theme.css?v=0123456789abcdef", "")).await;
            assert!(head.starts_with("HTTP/1.1 200"), "{head}");
            assert!(head.contains("cache-control: no-cache"), "{head}");

            // A phone not paired is kept out of the script whatever tag
            // it names it by, and keeps nothing of the answer.
            for script in [
                named(cox_phone_page::START),
                format!("/v/0123456789abcdef{}", cox_phone_page::START),
            ] {
                let unpaired =
                    format!("GET {script} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
                let (head, _) = ask_bytes(port, &unpaired).await;
                assert!(head.starts_with("HTTP/1.1 401"), "{script}: {head}");
                assert!(head.contains("cache-control: no-cache"), "{script}: {head}");
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn asks_the_map_of_a_project_by_the_project_whatever_chat_is_named() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let cookie = "Cookie: cox_phone=secret\r\n";
            let get = |path: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            let request = get("/map/api/map/use?project=3&kept=12");
            let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Map {
                of: WhoseFolder::Project(project),
                name,
                answer,
                ..
            }) = heard.recv().await
            else {
                panic!("coxd is not asked the map of a project");
            };
            assert_eq!(project.to_string(), "3");
            assert_eq!(name.as_deref(), Some("use"));
            answer.send(Some(r#"{"state":"none"}"#.to_owned())).unwrap();
            let told = told.await.unwrap();
            assert!(told.starts_with("HTTP/1.1 200"), "{told}");
            assert!(told.ends_with(r#"{"state":"none"}"#), "{told}");

            let request = get("/map/api/map?project=4");
            let gone = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Map { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked the map of a project");
            };
            answer.send(None).unwrap();
            let gone = gone.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
            assert!(gone.ends_with("No such chat or project"), "{gone}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn asks_for_the_part_of_the_map_the_phone_asks_for() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", None)),
                None,
                internal,
                Telemetry::off(),
            ));
            let cookie = "Cookie: cox_phone=secret\r\n";
            let get = |path: &str| {
                format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
            };
            for (query, asked) in [
                (
                    "seen=0123456789abcdef",
                    crate::map::Part::Outline {
                        seen: Some("0123456789abcdef".to_owned()),
                    },
                ),
                (
                    "detail=shop%2FCart",
                    crate::map::Part::Type("shop/Cart".to_owned()),
                ),
            ] {
                let request = get(&format!("/map/api/map?kept=12&{query}"));
                let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
                let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat kept as 12");
                };
                answer.send(Some(7)).unwrap();
                let Some(Internal::Map { part, answer, .. }) = heard.recv().await else {
                    panic!("coxd is not asked the map of the chat 7");
                };
                assert_eq!(part, asked, "{query}");
                answer.send(Some(r#"{"tag":"0123"}"#.to_owned())).unwrap();
                let told = told.await.unwrap();
                assert!(told.ends_with(r#"{"tag":"0123"}"#), "{told}");
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[test]
    fn reads_which_trace_the_contracts_page_asks_for_as_the_stage_has_it() {
        assert_eq!(
            named_asked("/map/api/trace", TRACE_API),
            Some(Asked::Listed)
        );
        assert_eq!(
            named_asked("/map/api/trace/", TRACE_API),
            Some(Asked::Listed)
        );
        assert_eq!(
            named_asked("/map/api/trace/order", TRACE_API),
            Some(Asked::Named("order".to_owned()))
        );
        // A repository's trace, named after it, has its `/` encoded.
        assert_eq!(
            named_asked("/map/api/trace/app%2Forder-1", TRACE_API),
            Some(Asked::Named("app/order-1".to_owned()))
        );
        assert_eq!(named_asked("/map/api/traces", TRACE_API), None);
        assert_eq!(named_asked("/map/api/trace/a/b", TRACE_API), None);
        assert_eq!(named_asked("/trace/app.js", TRACE_API), None);
        assert_eq!(named_asked("/map/api/map", TRACE_API), None);
        assert_eq!(
            named_asked("/map/api/contract/shop%2Forder", CONTRACT_API),
            Some(Asked::Named("shop/order".to_owned()))
        );
        assert_eq!(named_asked("/map/api/contract", TRACE_API), None);
    }

    #[test]
    fn reads_which_map_the_map_page_asks_for_as_the_stage_has_it() {
        assert_eq!(map_asked("/map/api/map"), Some((None, false)));
        assert_eq!(map_asked("/map/api/map/"), Some((None, false)));
        assert_eq!(
            map_asked("/map/api/map/use"),
            Some((Some("use".to_owned()), false))
        );
        // A repository's map, named after it, has its `/` encoded.
        assert_eq!(
            map_asked("/map/api/map/again/a%2Fb"),
            Some((Some("a/b".to_owned()), true))
        );
        assert_eq!(map_asked("/map/api/map/again/"), Some((None, true)));
        assert_eq!(map_asked("/map/api/maps"), None);
        assert_eq!(map_asked("/map/api/map/a/b"), None);
        assert_eq!(map_asked("/map/app.js"), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_the_phone_coxd_key_and_keeps_where_to_push() {
        let folder = TempDir::new();
        let pushes = Pushes::open_at(&folder.join("push-key"), folder.join("pushes.json")).unwrap();
        let key = pushes.public_key();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (internal, mut heard) = unbounded_channel();
            tokio::task::spawn_local(serve(
                listener,
                Rc::new(Phones::holding("secret", Some(pushes))),
                None,
                internal,
                Telemetry::off(),
            ));
            assert!(
                matches!(heard.recv().await, Some(Internal::Push { .. })),
                "the daemon is not told where to push"
            );

            let worker = ask(port, "GET /sw.js HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", "").await;
            assert!(worker.starts_with("HTTP/1.1 200"), "{worker}");
            let unpaired = ask(port, "GET /push HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let told = ask(
                port,
                "GET /push HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\nConnection: close\r\n\r\n",
                "",
            )
            .await;
            assert!(told.ends_with(&format!(r#"{{"key":"{key}"}}"#)), "{told}");

            let posting = |path: &str, headers: &str, body: &str| {
                format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n{headers}\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let point = format!("BA{}", "A".repeat(85));
            let subscription = |endpoint: &str| {
                format!(
                    r#"{{"endpoint":"{endpoint}","expirationTime":null,"keys":{{"p256dh":"{point}","auth":"AAAAAAAAAAAAAAAAAAAAAA"}}}}"#
                )
            };
            let ours = subscription("https://web.push.apple.com/QAbc");
            let unsaid = ask(port, &posting("/push", "", &ours), "").await;
            assert!(unsaid.starts_with("HTTP/1.1 403"), "{unsaid}");
            let elsewhere = ask(
                port,
                &posting("/push", "X-Cox: phone\r\n", &subscription("https://127.0.0.1/a")),
                "",
            )
            .await;
            assert!(elsewhere.starts_with("HTTP/1.1 400"), "{elsewhere}");
            let done = ask(port, &posting("/push", "X-Cox: phone\r\n", &ours), "").await;
            assert!(done.starts_with("HTTP/1.1 204"), "{done}");
            let kept = std::fs::read_to_string(folder.join("pushes.json")).unwrap();
            assert!(kept.contains("https://web.push.apple.com/QAbc"), "{kept}");

            let ended = ask(
                port,
                &posting("/push/end", "X-Cox: phone\r\n", r#"{"endpoint":"https://web.push.apple.com/QAbc"}"#),
                "",
            )
            .await;
            assert!(ended.starts_with("HTTP/1.1 204"), "{ended}");
            let kept = std::fs::read_to_string(folder.join("pushes.json")).unwrap();
            assert!(!kept.contains("web.push.apple.com"), "{kept}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[test]
    fn finds_the_secret_in_the_link_pasted() {
        let secret = "0123456789abcdef".repeat(4);
        assert_eq!(
            pasted(&format!(
                "link=https%3A%2F%2Fmac.tail.ts.net%2Fpair%2F{secret}"
            )),
            secret
        );
        assert_eq!(pasted(&format!("link={secret}+")), secret);
        assert_eq!(pasted("link=short"), "short");
    }

    #[test]
    fn tells_what_changed_up_to_as_many_lines_as_it_shows() {
        use cox_git::changes::{Diff, File, How, Kind, Line, Since};
        let line = |kind, text: &str| Line {
            kind,
            old: None,
            new: Some(1),
            at: 1,
            text: text.to_owned(),
        };
        let file = |path: &str, lines: Vec<Line>| File {
            path: path.into(),
            was: None,
            how: How::Changed,
            added: lines.iter().filter(|line| line.kind == Kind::Added).count(),
            removed: 0,
            lines,
            binary: false,
        };
        let many = (0..MOST_LINES).map(|_| line(Kind::Same, "x")).collect();
        let diff = Diff {
            top: "/work".into(),
            since: Since::Head("abc1234".to_owned()),
            files: vec![
                file(
                    "a.rs",
                    vec![line(Kind::Stretch, "@@"), line(Kind::Added, "fn a() {}")],
                ),
                file("b.rs", many),
            ],
        };
        let told = told_changes(&diff);
        assert_eq!(told["since"], "since the last commit, abc1234");
        assert_eq!(told["files"][0]["path"], "a.rs");
        assert_eq!(told["files"][0]["how"], "M");
        assert_eq!(told["files"][0]["added"], 1);
        assert_eq!(told["files"][0]["cut"], false);
        assert_eq!(told["files"][0]["lines"][1]["kind"], "added");
        assert_eq!(told["files"][0]["lines"][1]["text"], "fn a() {}");
        assert_eq!(told["files"][1]["cut"], true);
        assert_eq!(told["files"][1]["lines"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn does_only_what_the_page_does() {
        /// What the phone may do with a message.
        #[derive(Debug, PartialEq)]
        enum May {
            InChat(u64),
            Apart,
            Not,
        }
        let done = |mut message: ToDaemon| match done_on_the_page(&mut message) {
            Some(Done::In(key)) => May::InChat(*key),
            Some(Done::Apart) => May::Apart,
            None => May::Not,
        };
        let line = |attached: Vec<Attachment>| ToDaemon::Submit {
            key: 1,
            text: "go on".to_owned(),
            attached,
            step: None,
        };
        assert_eq!(done(line(Vec::new())), May::InChat(1));
        assert_eq!(done(ToDaemon::Choose { key: 1, index: 0 }), May::InChat(1));
        assert_eq!(done(ToDaemon::Stop { key: 1 }), May::InChat(1));
        assert_eq!(
            done(ToDaemon::Set {
                key: 1,
                id: "model".to_owned(),
                value: "opus".to_owned(),
            }),
            May::InChat(1)
        );
        assert_eq!(
            done(ToDaemon::SwitchAgent {
                key: 1,
                agent: "registry:gemini".to_owned(),
            }),
            May::InChat(1)
        );
        assert_eq!(done(ToDaemon::NewChat { folder: None }), May::Apart);
        assert_eq!(done(ToDaemon::NewProjectAside), May::Apart);
        // A wake the standing thread booked is taken back from the page.
        assert_eq!(done(ToDaemon::Unbook { wake: 1 }), May::Apart);
        // The human's habits are kept, changed and removed from the page.
        let remove = super::super::wire::HabitEdit::Remove { habit: 1 };
        assert_eq!(done(ToDaemon::Habit(remove)), May::Apart);
        assert_eq!(
            done(ToDaemon::NewProject(super::super::wire::Draft::default())),
            May::Not
        );
        assert_eq!(done(ToDaemon::Open { folder: None }), May::Not);
        // A chat is marked done and reopened, put away and brought back,
        // as from the window's menu of it.
        assert_eq!(
            done(ToDaemon::Resolve {
                key: 1,
                resolved: true
            }),
            May::InChat(1)
        );
        assert_eq!(
            done(ToDaemon::Archive {
                key: 1,
                archived: false
            }),
            May::InChat(1)
        );
        assert_eq!(
            done(ToDaemon::Rename {
                key: 1,
                name: "Renamed".to_owned()
            }),
            May::Not
        );
    }

    /// A picture `width` by `height`, of noise, which PNG cannot make
    /// small, as a PNG file holds it.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut seed = 1_u32;
        let noisy = image::RgbImage::from_fn(width, height, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [red, green, blue, _] = seed.to_be_bytes();
            image::Rgb([red, green, blue])
        });
        let mut bytes = Vec::new();
        noisy
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn sends_a_line_from_the_page_with_pictures_cox_keeps_and_nothing_else() {
        use cox_core::entry::{Picture, PictureFormat};
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.to_path_buf()));
        let may = |attached: Vec<Attachment>| {
            let mut line = ToDaemon::Submit {
                key: 1,
                text: String::new(),
                attached,
                step: None,
            };
            done_on_the_page(&mut line).is_some()
        };
        let kept = crate::media::keep_picture(&png(4, 4)).unwrap();
        let handed = Attachment::picture("shot.png".to_owned(), kept.clone());
        let lines = Attachment {
            label: "main.rs:1".to_owned(),
            uri: "file:///w/main.rs#L1".to_owned(),
            text: "fn main() {}".to_owned(),
            picture: None,
        };
        let never_kept = Picture::named([0; 16], PictureFormat::Png, (4, 4));

        let sent = [
            may(vec![handed.clone()]),
            may(vec![handed.clone(), handed.clone()]),
        ];
        let refused = [
            may(vec![lines.clone()]),
            may(vec![handed.clone(), lines]),
            may(vec![Attachment::picture("shot.png".to_owned(), never_kept)]),
            may(vec![Attachment {
                text: "read /etc/passwd".to_owned(),
                ..handed.clone()
            }]),
            may(vec![Attachment {
                uri: "file:///etc/passwd".to_owned(),
                ..handed
            }]),
        ];
        storage::keep_on_this_thread(None);

        assert_eq!(sent, [true; 2], "a line with pictures Cox keeps");
        assert_eq!(refused, [false; 5], "a line with anything else handed");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn keeps_a_picture_the_page_uploads_and_answers_what_hands_it_with_a_line() {
        let folder = TempDir::new();
        storage::keep_on_this_thread(Some(folder.to_path_buf()));
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let posted = |path: &str, headers: &str, body: &[u8]| {
                let mut request = format!(
                    "POST {path} HTTP/1.1\r\nHost: x\r\n{headers}Content-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                request.extend_from_slice(body);
                request
            };
            // Longer than a line may be.
            let photo = png(400, 400);
            assert!(photo.len() > MOST, "{}", photo.len());
            let upload = "/picture?name=IMG%200001.png";

            let small = png(6, 2);
            let unpaired = ask(port, posted(upload, "X-Cox: phone\r\n", &small), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let elsewhere = "Cookie: cox_phone=secret\r\n";
            let elsewhere = ask(port, posted(upload, elsewhere, &small), "").await;
            assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
            assert!(
                !storage::path(Kept::Media).unwrap().exists(),
                "nothing is kept for who is not the page"
            );

            let words = ask(port, posted(upload, FROM_THE_PAGE, b"only words"), "").await;
            assert!(words.starts_with("HTTP/1.1 400"), "{words}");
            assert!(words.ends_with("it is no picture Cox can read"), "{words}");

            let taken = ask(port, posted(upload, FROM_THE_PAGE, &photo), "").await;
            assert!(taken.starts_with("HTTP/1.1 200"), "{taken}");
            let handed = json_of(&taken);
            assert_eq!(handed["label"], "IMG 0001.png", "{handed}");
            assert_eq!(handed["text"], "", "{handed}");
            assert_eq!(handed["image"]["size"], serde_json::json!([400, 400]));
            let file = handed["image"]["file"].as_str().expect("the copy's name");
            let (told, shown) = ask_bytes(
                port,
                &format!(
                    "GET /media/{file} HTTP/1.1\r\nHost: x\r\nCookie: cox_phone=secret\r\n\
                     Connection: close\r\n\r\n"
                ),
            )
            .await;
            assert!(told.starts_with("HTTP/1.1 200"), "{told}");
            assert!(told.contains("content-type: image/png"), "{told}");
            assert_eq!(shown, photo, "the page shows what it uploaded");

            let unnamed = ask(port, posted("/picture", FROM_THE_PAGE, &small), "").await;
            assert_eq!(json_of(&unnamed)["label"], "Picture 6×2", "{unnamed}");

            // What coxd answered goes back as it is, with no words.
            let line =
                serde_json::json!({ "Submit": { "key": 0, "text": "", "attached": [handed] } })
                    .to_string();
            let headers = format!("{FROM_THE_PAGE}Content-Type: application/json\r\n");
            let line = posted("/act?kept=12", &headers, line.as_bytes());
            let sent = tokio::task::spawn_local(async move { ask(port, line, "").await });
            let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat");
            };
            answer.send(Some(7)).unwrap();
            let sent = sent.await.unwrap();
            assert!(sent.starts_with("HTTP/1.1 204"), "{sent}");
            let Some(Internal::Act {
                message:
                    ToDaemon::Submit {
                        key: 7,
                        text,
                        attached,
                        ..
                    },
            }) = heard.recv().await
            else {
                panic!("the line is not sent");
            };
            assert_eq!(text, "");
            let [attached] = &attached[..] else {
                panic!("{attached:?}");
            };
            assert_eq!(attached.label, "IMG 0001.png");
            let picture = attached.picture.as_ref().expect("the picture handed");
            assert_eq!((picture.name(), picture.size()), (file, (400, 400)));
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
        storage::keep_on_this_thread(None);
    }
}
