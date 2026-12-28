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
//! The page is the files of [`cox_phone_page`], built into Cox. It follows
//! the chats on `/events` (see [`events`]), posts what the human does on it
//! (see [`posts`]), and reads the rest as the human opens it (see
//! [`reads`]). [`answers`] is how coxd answers it, and [`settings`] what
//! the human's settings say of it.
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
//! The page lists, too, the tabs the Mac's stage has where a chat works,
//! or in a project's own folder, on `/stage`, and reads those coxd can
//! read itself, as a file or what changed, on `/stage/read`, whether a
//! window runs or not (see [`stage`]). A page that lists them reads them
//! again as `/events` says a stage changed, [`super::wire::FromDaemon::Staged`].
//!
//! A tab of a page served on the Mac's own address, as the web app the
//! agent makes is, or a page Cox hosts (see [`crate::host::hosting`]), the
//! human turns on in that list, for the phone to touch it: the page posts
//! to `/stage/serve`, naming the tab, and shows it in a frame, as the
//! relay passes it on at the same port of the Mac's name (see [`relay`]).
//! Nothing is passed on that the human did not turn on, and a tab stays
//! on until they turn it off, it closes or leaves its port, or the page
//! is made again (see [`chosen`]).
//!
//! The page asks, too, to be told of the chats that need the human while
//! they are away from the Mac, with Web Push (see [`self::push`]): it
//! reads coxd's key on `/push`, and posts where to push to it there, or
//! to `/push/end` to be told no more, its service worker, `/sw.js`,
//! showing what is pushed.
//!
//! When `settings.json` names where coxd sends what it measures of
//! itself (see [`crate::host::telemetry`]), the page measures itself too, as
//! how long a cold start and the opening of a chat take on the phone,
//! which coxd cannot see, and posts it to `/telemetry` every few
//! seconds, for coxd to send with its own. coxd tells the page to, in the
//! page's own file, as `data-telemetry` on its `<html>`; a page not told
//! measures and posts nothing, and coxd takes no report.

use std::convert::Infallible;
use std::rc::Rc;
use std::time::Instant;

use anyhow::Context as _;
use bytes::Bytes;
use cox_core::storage::{self, Kept};
use cox_core::store::ProjectId;
use cox_core::theme;
use cox_phone_page::{tag_of, versioned};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::{JoinHandle, JoinSet};

mod answers;
pub mod chosen;
mod events;
mod home_icon;
mod listed;
mod phones;
mod posts;
pub mod push;
mod reads;
pub mod relay;
pub(super) mod serving;
mod settings;
mod stage;
pub(crate) mod tailnet;
#[cfg(test)]
mod tests;

use self::answers::{Body, PAGE_POLICY, TEXT, accepts_gzip, answer, by_tag, media, packed, tagged};
use self::chosen::{Choosing, Chosen, Handing};
pub use self::phones::Phones;
use self::push::Pushes;
use self::reads::{
    CONTRACT_API, CONTRACTS, TRACE_API, framed_page, map_asked, moved, named_asked, project_icon,
};
pub use self::settings::{
    Config, PORT, Pairing, Said, config, keep_how, keep_on, link, new_token, paired, pairing, said,
    tailnet_name, token,
};
use super::{Internal, Staged, WhoseFolder};
use crate::chats::activity;
use crate::host::telemetry::{Histogram, Telemetry, instruments};

/// The cookie that holds the secret, once the phone is paired.
const COOKIE: &str = "cox_phone";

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

/// The page as coxd serves it now: the phones it lets in, the tabs the
/// human chose to have passed on to them, and what serves them, until it
/// is stopped.
pub struct Serving {
    /// How it is served, as the settings said when it started.
    pub config: Config,
    pub phones: Rc<Phones>,
    /// What chooses the tabs the relay passes on, unless no relay runs,
    /// as its port is taken.
    pub choosing: Option<Choosing>,
    /// What accepts on the page's port and the relay's, and what follows
    /// the tailnet.
    tasks: Vec<JoinHandle<()>>,
}

impl Serving {
    /// A page with a relay, and nothing that listens.
    #[cfg(test)]
    pub(super) fn relaying() -> Self {
        let (choosing, _, _) = chosen::chosen(PORT, PORT + 1, false);
        Self {
            config: Config {
                port: PORT,
                tailscale: false,
            },
            phones: Rc::new(Phones::holding("secret", None)),
            choosing: Some(choosing),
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
    let before = said().map_or(settings::unsaid(true).config, |said| said.config);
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
/// it the tabs the human chooses of what is served on the Mac's own
/// address, and, when `config` leaves the tailnet to coxd, has it hand
/// them to the phone.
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
    let link = cox_core::secret::kept(Kept::PhoneToken)?;
    let listener = listen(port).await?;
    tracing::info!(port, "coxd serves the phone");
    let pushes = Pushes::open()
        .inspect_err(|error| tracing::error!("nothing is pushed to the phones: {error:#}"))
        .ok();
    let phones = Rc::new(Phones::open(link, pushes));
    let mut tasks = Vec::new();
    let relayed = relay(port, &phones, tailscale, &mut tasks).await;
    let (choosing, chosen, handing) = match relayed {
        Some((choosing, chosen, handing)) => (Some(choosing), Some(chosen), Some(handing)),
        None => (None, None, None),
    };
    if tailscale {
        tasks.push(tokio::task::spawn_local(tailnet::follow_tailnet(
            port,
            chosen.clone().zip(handing),
        )));
    }
    tasks.push(tokio::task::spawn_local(serve(
        listener,
        Rc::clone(&phones),
        chosen,
        internal,
        telemetry,
    )));
    Ok(Serving {
        config,
        phones,
        choosing,
        tasks,
    })
}

/// Starts the relay, which passes on to the phone the tabs the human
/// chooses of what is served on the Mac's own address, on the port after
/// the page's `port`, to the page's `phones`: what chooses them and what
/// reads them, unless it cannot listen, with what serves added to
/// `tasks`. With `tailscale`, the phone waits for the tailnet to hand a
/// port to the relay as it turns a tab on.
async fn relay(
    port: u16,
    phones: &Rc<Phones>,
    tailscale: bool,
    tasks: &mut Vec<JoinHandle<()>>,
) -> Option<(Choosing, Chosen, Handing)> {
    let at = relay::port(port)?;
    let listener = listen(at)
        .await
        .inspect_err(|error| tracing::warn!("nothing is passed on to the phone: {error:#}"))
        .ok()?;
    let (choosing, chosen, handing) = chosen::chosen(port, at, tailscale);
    tasks.push(tokio::task::spawn_local(relay::serve(
        listener,
        relay::Relay::new(Rc::clone(phones), port, chosen.clone()),
    )));
    Some((choosing, chosen, handing))
}

/// Serves the page on `listener` to the `phones`, telling the daemon, on
/// `internal`, of the phones that follow the chats, and pushing to them
/// what it says of the chats; the pages it frames being passed on by the
/// relay, as the tabs of `relayed` are chosen, if one runs (see
/// [`relay`]). How long each answer took, and how large it is, is
/// recorded on `telemetry`, under the pattern of what was asked for (see
/// [`instruments::route`]).
pub async fn serve(
    listener: TcpListener,
    phones: Rc<Phones>,
    relayed: Option<Chosen>,
    internal: UnboundedSender<Internal>,
    telemetry: Telemetry,
) {
    // What it started ends with it, the connections too: a page that
    // stopped answers no phone that came before.
    let mut connections = JoinSet::new();
    if let Some(pushes) = &phones.pushes {
        let (to, notices) = unbounded_channel();
        if internal.send(Internal::Push { to }).is_ok() {
            connections.spawn_local(push::push_all(
                Rc::clone(pushes),
                notices,
                telemetry.clone(),
            ));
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

/// What a request that cannot be answered is answered instead: the
/// status, and why, as text.
type Refused = (StatusCode, &'static str);

/// What answers the phones.
struct Page {
    phones: Rc<Phones>,
    internal: UnboundedSender<Internal>,
    /// The tabs chosen, which the relay passes on to the phone, if one
    /// runs.
    relayed: Option<Chosen>,
    /// Where what the page's answers took goes, if anywhere.
    telemetry: Telemetry,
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

    /// How the chats stand, as coxd lists them, and what the agent of
    /// each at work, or asking, does now and asks, by its key, or nothing
    /// while coxd stops.
    async fn standing(&self) -> Option<(activity::Told, Vec<(u64, crate::chats::commands::Now)>)> {
        let (asked, standing) = tokio::sync::oneshot::channel();
        self.internal
            .send(Internal::Activity { answer: asked })
            .ok()?;
        self.telemetry.waited("activity", standing).await.ok()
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
}

/// The `<html>` tag of the page's file, as it is kept.
const UNTOLD: &str = "<html lang=\"en\">";

/// That tag when coxd tells the page to report what it measures of
/// itself.
const TOLD_TO_REPORT: &str = "<html lang=\"en\" data-telemetry>";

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
