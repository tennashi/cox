//! The relay between one chat's agent and the browser's `DevTools` port.
//! The agent's browser tools connect here instead of to CEF; the relay
//! passes their messages through, keeping the agent to its own chat's
//! pages, and tells that chat's stage of the input the agent sends to a
//! page, so the stage can show where the agent points, clicks and types.
//!
//! Every chat's pages are in the same browser, so the relay hides the rest
//! of the browser from the agent: what it hears of other targets, and what
//! it asks of them (see [`Scope`]). A page another chat's agent is at work
//! on the agent reads, but does not act on (see [`Pages::lock`]).
//!
//! The agent opens and closes pages as tabs of its chat's stage: the relay
//! asks the stage instead of the browser. Whoever opens a tab, the stage
//! tells the relay before CEF makes its page (see [`Pages`]), and the relay
//! holds back what the browser says until it knows the new page, so that
//! the agent hears of its chat's new tabs, and of no one else's.
//!
//! The relay listens on a port of `127.0.0.1`, which anything on the
//! machine reaches, so it lets in only what names the stage's secret in
//! the address it asks for, as the agent's tools do, and no web page (see
//! [`let_in`]).
//!
//! Seen from the page, the agent's clicks and the human's are the same
//! clicks: only here, on the agent's own connection, can they be told
//! apart.
//!
//! Typing says nothing of where it goes, so when the agent types, the
//! relay asks the page itself which element has the focus, and keeps the
//! answer from the agent.
//!
//! The agent works on pages the window does not draw, which the browser
//! would hide: the relay says which pages the agent drives, as it asks
//! something of them and while it waits for their answers, for the
//! browser to keep them shown meanwhile (see [`crate::sight`]).
//!
//! - [`scope`] decides, message by message, what the agent sees and what
//!   is refused.
//! - [`driven`] keeps which pages the agent drives.
//! - [`seen`] sees the agent's input to a page in its messages, and
//!   asks the page where the agent types.
//! - [`devtools`] talks to the browser's `DevTools` port on the relay's
//!   own: its endpoint, and the tab that holds a page.

mod devtools;
mod driven;
mod scope;
mod seen;

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, TcpListener as StdTcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use cox_core::secret::Secret;
use futures_util::{SinkExt as _, Stream, StreamExt as _};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{oneshot, watch};
use tokio_tungstenite::accept_hdr_async_with_config;
use tokio_tungstenite::tungstenite::handshake::server;
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;
use tokio_tungstenite::tungstenite::{self, Message};

use self::devtools::{browser_endpoint, config, find_tabs};
use self::driven::{Driven, STILL_EVERY};
pub use self::driven::{Drives, Stalled};
use self::scope::{Ask, Reply, Request, Said, Scope, let_go};
use self::seen::{Answer, OWN_IDS, answer, ask_focused, observe};
use crate::TargetId;

/// Input the agent sent to the page. Positions are in CSS pixels of the
/// page's viewport, which are the stage's logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AgentInput {
    /// The pointer moved to `(x, y)`, or a button came up there.
    Move { x: f32, y: f32 },
    /// A button went down at `(x, y)`.
    Press { x: f32, y: f32 },
    /// The wheel turned at `(x, y)`.
    Wheel { x: f32, y: f32 },
    /// A key, or text, went to the focused element.
    Type,
    /// The element the agent types into has these bounds.
    Field {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
}

/// What the relay tells the chat's stage, or asks of it, for the agent.
/// Pages are named by their `DevTools` target ids.
#[derive(Debug)]
pub enum FromAgent {
    /// The agent worked on `page`, when the relay knows which: sent it
    /// `input`, or with `None`, navigated it.
    Worked {
        page: Option<String>,
        input: Option<AgentInput>,
    },
    /// The agent asks for a new tab showing `url`, shown unless it asks for
    /// it in the `background`. The stage answers with the new page's id,
    /// or `None` when it opened none.
    Open {
        url: String,
        background: bool,
        answer: oneshot::Sender<Option<TargetId>>,
    },
    /// The agent asks to close the tab of `page`. The stage answers whether
    /// it did, or why not.
    Close {
        page: String,
        answer: oneshot::Sender<Result<(), &'static str>>,
    },
}

/// What the relay knows of one chat's pages.
#[derive(Debug, Default)]
pub struct Known {
    /// How many pages are opening that the relay does not know yet.
    pub(super) opening: usize,
    /// Each page, in the order the relay came to know it.
    pub(super) pages: Vec<KnownPage>,
    /// The pages another chat's agent is at work on, each with that
    /// chat's name.
    pub(super) locked: HashMap<String, String>,
}

/// One of a chat's pages, as the relay knows it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct KnownPage {
    pub(super) page: String,
    pub(super) tab: Tab,
    /// Whether the page was open before it was the chat's, as one the
    /// human hands to the chat: the browser told of it then, so the
    /// relay tells the agent of it itself.
    pub(super) handed: bool,
}

/// The tab that holds a page, as the relay knows it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tab {
    /// Not found yet, as when the browser did not answer in time: the
    /// relay searches again now and then, for as long as the page is the
    /// chat's.
    Searching,
    /// The browser has no tabs: the agent reaches the page itself.
    None,
    Is(String),
}

impl Tab {
    pub(super) fn id(&self) -> Option<&String> {
        match self {
            Self::Is(tab) => Some(tab),
            Self::Searching | Self::None => None,
        }
    }
}

impl Known {
    fn has(&self, page: &str) -> bool {
        self.pages.iter().any(|known| known.page == page)
    }
}

/// A page whose tab the relay is to find, once CEF names it.
struct Find {
    page: TargetId,
    /// Whether it is handed to the chat, rather than opening.
    handed: bool,
}

/// One chat's pages, which its agent sees. The stage says when it opens a
/// page, before CEF makes it, and which page it is once CEF has made it;
/// the relay finds the tab that holds it. The stage also hands the chat a
/// page open already, and takes one back. Cloning it shares the same
/// pages.
#[derive(Clone)]
pub struct Pages {
    known: Arc<watch::Sender<Known>>,
    /// Where the relay finds the tabs of new pages.
    names: UnboundedSender<Find>,
}

impl Pages {
    /// Says that a page of the chat is about to open. Call it before CEF
    /// is asked for the page, and say which page it is with
    /// [`Opening::is`].
    #[must_use]
    pub fn opening(&self) -> Opening {
        self.known.send_modify(|known| known.opening += 1);
        Opening {
            pages: Some(self.clone()),
        }
    }

    fn opened(&self) {
        self.known.send_modify(|known| known.opening -= 1);
    }

    /// The page `page`, open already, is the chat's from now on: the agent
    /// hears of it, as if it had just opened, once the relay has found its
    /// tab.
    pub fn hand(&self, page: TargetId) {
        // With the relay gone, no agent is there to hear of it.
        let _ = self.names.send(Find { page, handed: true });
    }

    /// The pages another chat's agent is at work on are those of
    /// `locked`, each with that chat's name, from now on: the agent reads
    /// them, but what it asks that acts on one, as a click, a key, going
    /// to another address or closing it, is refused, the answer naming
    /// the chat.
    pub fn lock(&self, locked: HashMap<String, String>) {
        self.known.send_if_modified(|known| {
            if known.locked == locked {
                return false;
            }
            known.locked = locked;
            true
        });
    }

    /// The page `page` is the chat's no longer: the agent hears that it is
    /// gone, and lets go of it.
    pub fn forget(&self, page: &str) {
        self.known.send_if_modified(|known| {
            let had = known.pages.len();
            known.pages.retain(|known| known.page != page);
            known.pages.len() != had
        });
    }
}

/// A page about to open, until the relay knows it. Dropped before saying
/// which page it is, it opened none.
pub struct Opening {
    pages: Option<Pages>,
}

impl Opening {
    /// The page that opened is `page`.
    pub fn is(mut self, page: TargetId) {
        if let Some(pages) = self.pages.take()
            && let Err(unsent) = pages.names.send(Find {
                page,
                handed: false,
            })
        {
            // The relay is gone, and no one is waiting for the page.
            drop(unsent);
            pages.opened();
        }
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(pages) = self.pages.take() {
            pages.opened();
        }
    }
}

/// The relay of one chat, as its stage holds it.
pub struct Relay {
    /// The port the agent's browser tools connect to.
    pub port: u16,
    pub pages: Pages,
    pub from_agent: UnboundedReceiver<FromAgent>,
    pub serving: Serving,
}

/// What keeps the relay serving. Dropped, the relay closes its port and
/// the agent's connections, and its thread ends before the drop returns.
pub struct Serving {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Serving {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How often, at most, the relay asks where the agent types: once for a
/// run of keys is enough.
const ASK_EVERY: Duration = Duration::from_millis(250);

/// How long the relay waits for CEF to name the page, before it gives up
/// on the agent's connection.
const PAGE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the relay looks for the tabs that hold the pages, each time.
const TAB_TIMEOUT: Duration = Duration::from_secs(2);

/// How long the relay waits to search again for the tabs it did not find,
/// at first; it waits twice as long each time after, up to
/// [`SEARCH_AGAIN_AT_MOST`].
const SEARCH_AGAIN: Duration = Duration::from_millis(250);

const SEARCH_AGAIN_AT_MOST: Duration = Duration::from_secs(8);

/// How long the relay waits to know the pages that are opening.
const OPENING_TIMEOUT: Duration = PAGE_TIMEOUT.saturating_add(TAB_TIMEOUT);

/// Starts the relay of one chat on a port of its own, in front of the
/// `DevTools` port `devtools_port`, for what names `secret` as it
/// connects. The chat's stage tells it of the pages it opens, and it
/// tells `drives` each page the agent drives.
///
/// # Errors
///
/// Returns an error if no port is free to listen on.
pub fn start(devtools_port: u16, drives: Drives, secret: Secret) -> anyhow::Result<Relay> {
    let listener = StdTcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let (seen, from_agent) = unbounded_channel();
    let (names, to_find) = unbounded_channel();
    let pages = Pages {
        known: Arc::new(watch::Sender::new(Known::default())),
        names,
    };
    let known = Arc::clone(&pages.known);
    let (stop, stopped) = oneshot::channel();
    let thread = thread::spawn(move || {
        let served = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)
            .and_then(|runtime| {
                runtime.block_on(serve(
                    listener,
                    devtools_port,
                    known,
                    to_find,
                    seen,
                    drives,
                    Arc::new(secret),
                    stopped,
                ))
            });
        if let Err(error) = served {
            tracing::error!("a relay to the stage stopped: {error:#}");
        }
    });
    Ok(Relay {
        port,
        pages,
        from_agent,
        serving: Serving {
            stop: Some(stop),
            thread: Some(thread),
        },
    })
}

/// Accepts the agent's connections, and relays each to the browser, and
/// finds the tabs of the pages the stage opens.
#[expect(
    clippy::too_many_arguments,
    reason = "all that `start` made for the relay's thread, each used here once"
)]
async fn serve(
    listener: StdTcpListener,
    devtools_port: u16,
    known: Arc<watch::Sender<Known>>,
    mut to_find: UnboundedReceiver<Find>,
    seen: UnboundedSender<FromAgent>,
    drives: Drives,
    secret: Arc<Secret>,
    mut stopped: oneshot::Receiver<()>,
) -> anyhow::Result<()> {
    let listener = TcpListener::from_std(listener)?;
    let (named, to_search) = unbounded_channel();
    tokio::spawn(search_tabs(devtools_port, Arc::clone(&known), to_search));
    loop {
        tokio::select! {
            _ = &mut stopped => return Ok(()),
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let known = known.subscribe();
                let seen = seen.clone();
                let drives = Arc::clone(&drives);
                let secret = Arc::clone(&secret);
                tokio::spawn(async move {
                    let relayed = relay(stream, devtools_port, known, seen, drives, &secret);
                    if let Err(error) = relayed.await {
                        tracing::warn!("a connection to the stage ended: {error:#}");
                    }
                });
            }
            Some(find) = to_find.recv() => {
                let known = Arc::clone(&known);
                let named = named.clone();
                tokio::spawn(async move {
                    let Find { page, handed } = find;
                    match name(page).await {
                        Some(page) => {
                            let _ = named.send(Named { page, handed });
                        }
                        None if !handed => known.send_modify(|known| known.opening -= 1),
                        None => {}
                    }
                });
            }
        }
    }
}

/// The page `page` turns out to be once CEF has named it, or `None` when
/// CEF named none in time.
async fn name(mut page: TargetId) -> Option<String> {
    match tokio::time::timeout(PAGE_TIMEOUT, page.wait_for(Option::is_some)).await {
        Ok(Ok(page)) => page.clone(),
        Ok(Err(_)) => None,
        Err(_) => {
            tracing::warn!("CEF did not name a page in time, so its agent does not see it");
            None
        }
    }
}

/// A page CEF named, which the relay does not know yet.
struct Named {
    page: String,
    /// Whether it is handed to the chat, rather than opening.
    handed: bool,
}

/// Searches for the tabs that hold the pages `named`, and those the relay
/// knows whose tabs it has not found yet, all at once, on one connection:
/// a page named is known from the first search on, found or not, and the
/// relay searches again, ever more seldom, until each is found or gone.
async fn search_tabs(
    devtools_port: u16,
    known: Arc<watch::Sender<Known>>,
    mut named: UnboundedReceiver<Named>,
) {
    let mut new = Vec::new();
    let mut again = SEARCH_AGAIN;
    let mut failing = false;
    loop {
        let searching = known
            .borrow()
            .pages
            .iter()
            .any(|known| known.tab == Tab::Searching);
        if new.is_empty() {
            if searching {
                tokio::select! {
                    () = tokio::time::sleep(again) => {
                        again = (again * 2).min(SEARCH_AGAIN_AT_MOST);
                    }
                    Some(page) = named.recv() => new.push(page),
                }
            } else {
                let Some(page) = named.recv().await else {
                    return;
                };
                new.push(page);
                again = SEARCH_AGAIN;
            }
        }
        while let Ok(page) = named.try_recv() {
            new.push(page);
        }
        let pages: HashSet<String> = known
            .borrow()
            .pages
            .iter()
            .filter(|known| known.tab == Tab::Searching)
            .map(|known| known.page.clone())
            .chain(new.iter().map(|named| named.page.clone()))
            .collect();
        let found = tokio::time::timeout(TAB_TIMEOUT, async {
            find_tabs(&browser_endpoint(devtools_port).await?, &pages).await
        })
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("the browser did not answer in time")));
        let tab = |page: &str| match &found {
            Ok(None) => Tab::None,
            Ok(Some(tabs)) => tabs
                .get(page)
                .map_or(Tab::Searching, |tab| Tab::Is(tab.clone())),
            Err(_) => Tab::Searching,
        };
        known.send_modify(|known| {
            for page in &mut known.pages {
                if page.tab == Tab::Searching {
                    page.tab = tab(&page.page);
                }
            }
            for Named { page, handed } in new.drain(..) {
                if !handed {
                    known.opening -= 1;
                }
                let tab = tab(&page);
                known.pages.push(KnownPage { page, tab, handed });
            }
        });
        // Said once a run of failed searches starts, not at each of them.
        if let Err(error) = &found
            && !failing
        {
            tracing::warn!(
                "no tabs found for the stage's pages, so the relay searches again: {error:#}"
            );
        }
        failing = found.is_err();
    }
}

/// The scope of one connection, and the chat's pages it learns from.
struct Learning {
    scope: Scope,
    known: watch::Receiver<Known>,
}

impl Learning {
    /// The scope of the pages `known` has now: nothing is said of them,
    /// as the browser tells the agent of them as it asks.
    fn new(mut known: watch::Receiver<Known>, ends: &Ends) -> Self {
        let mut scope = Scope::default();
        scope.learn(&known.borrow_and_update(), || ends.own_id());
        Self { scope, known }
    }

    /// Learns what changed in the chat's pages since it last did, and says
    /// so to either end.
    fn catch_up(&mut self, ends: &Ends) {
        if !self.known.has_changed().unwrap_or(false) {
            return;
        }
        let Self { scope, known } = self;
        for said in scope.learn(&known.borrow_and_update(), || ends.own_id()) {
            match said {
                Said::ToAgent(text) => ends.to_client(Message::text(text)),
                Said::ToBrowser(text) => ends.to_browser(Message::text(text)),
            }
        }
    }
}

impl std::ops::Deref for Learning {
    type Target = Scope;

    fn deref(&self) -> &Scope {
        &self.scope
    }
}

impl std::ops::DerefMut for Learning {
    fn deref_mut(&mut self) -> &mut Scope {
        &mut self.scope
    }
}

/// Where one connection of the relay's sends what it hears from either
/// end, and the numbers of its own requests.
struct Ends {
    client: UnboundedSender<Message>,
    browser: UnboundedSender<Message>,
    /// The stage, which may be gone while the agent carries on.
    stage: UnboundedSender<FromAgent>,
    next_id: AtomicU64,
    /// The pages the agent drives on this connection.
    driven: Mutex<Driven>,
}

impl Ends {
    fn new(
        client: UnboundedSender<Message>,
        browser: UnboundedSender<Message>,
        stage: UnboundedSender<FromAgent>,
        drives: Drives,
    ) -> Self {
        Self {
            client,
            browser,
            stage,
            next_id: AtomicU64::new(OWN_IDS),
            driven: Mutex::new(Driven::new(drives)),
        }
    }

    fn own_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    fn to_client(&self, message: Message) {
        // The agent's end is gone once the connection closes.
        let _ = self.client.send(message);
    }

    fn to_browser(&self, message: Message) {
        let _ = self.browser.send(message);
    }

    fn to_stage(&self, heard: FromAgent) {
        let _ = self.stage.send(heard);
    }

    fn driven(&self) -> MutexGuard<'_, Driven> {
        self.driven.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The agent asks `request`: if it goes to a page, as `scope` has
    /// its session, the agent drives that page.
    fn drives(&self, request: &Value, scope: &Scope) {
        let page = request["sessionId"]
            .as_str()
            .and_then(|session| scope.page_of(session));
        if let Some(page) = page {
            let method = request["method"].as_str().unwrap_or_default();
            self.driven()
                .asked(request["id"].as_u64(), method, page, Instant::now());
        }
    }

    /// Says the pages the agent waits for an answer from, now and then,
    /// for as long as the connection lasts.
    async fn waits(&self) {
        loop {
            tokio::time::sleep(STILL_EVERY).await;
            self.driven().still(Instant::now());
        }
    }
}

/// Relays one connection of the agent's, which names `secret`, to the
/// browser, until either end closes.
async fn relay(
    client: TcpStream,
    devtools_port: u16,
    mut known: watch::Receiver<Known>,
    stage: UnboundedSender<FromAgent>,
    drives: Drives,
    secret: &Secret,
) -> anyhow::Result<()> {
    #[expect(clippy::result_large_err, reason = "the answer tungstenite takes")]
    let admit = |request: &server::Request, response| let_in(request, response, secret);
    let client = accept_hdr_async_with_config(client, admit, Some(config())).await?;
    let endpoint = browser_endpoint(devtools_port).await?;
    // The agent sees the pages the stage has opened so far.
    if tokio::time::timeout(OPENING_TIMEOUT, known.wait_for(|known| known.opening == 0))
        .await
        .is_err()
    {
        tracing::warn!("the stage's pages did not open in time, so its agent sees those that did");
    }
    let opened = known.clone();
    let (browser, _) =
        tokio_tungstenite::connect_async_with_config(endpoint, Some(config()), true).await?;
    let (mut to_client, mut from_client) = client.split();
    let (mut to_browser, from_browser) = browser.split();
    // Both ends hear from both directions: the relay answers what it
    // refuses the agent, and lets go of what it hides.
    let (for_client, mut client_queue) = unbounded_channel::<Message>();
    let (for_browser, mut browser_queue) = unbounded_channel::<Message>();
    // What the agent asks of the stage, with the ids of its requests.
    let (for_stage, stage_queue) = unbounded_channel::<(Value, Ask)>();
    let ends = Ends::new(for_client, for_browser, stage, drives);
    let followed = known.clone();
    let scope = Mutex::new(Learning::new(known.clone(), &ends));
    let scope = || {
        let mut learning = scope.lock().unwrap_or_else(PoisonError::into_inner);
        learning.catch_up(&ends);
        learning
    };
    let upstream = async {
        let mut asked = None::<Instant>;
        while let Some(message) = from_client.next().await {
            let message = message?;
            let Message::Text(text) = &message else {
                if relayed(&message) {
                    ends.to_browser(message);
                }
                continue;
            };
            let Ok(request) = serde_json::from_str::<Value>(text.as_str()) else {
                ends.to_browser(message);
                continue;
            };
            let decided = scope().request(&request);
            match decided {
                Request::Pass => {}
                Request::Refuse(answer) => {
                    ends.to_client(Message::text(answer));
                    continue;
                }
                Request::Ask(ask) => {
                    let _ = for_stage.send((request["id"].clone(), ask));
                    continue;
                }
            }
            // The page hears that the agent drives it before it hears
            // what the agent asks.
            ends.drives(&request, &scope());
            let typed_in = if let Some((input, session)) = observe(&request) {
                let page = session
                    .as_deref()
                    .and_then(|session| scope().page_of(session));
                ends.to_stage(FromAgent::Worked { page, input });
                session.filter(|_| input == Some(AgentInput::Type))
            } else {
                None
            };
            ends.to_browser(message);
            if let Some(session) = typed_in
                && asked.is_none_or(|asked| asked.elapsed() >= ASK_EVERY)
            {
                asked = Some(Instant::now());
                ends.to_browser(Message::text(ask_focused(ends.own_id(), &session)));
            }
        }
        anyhow::Ok(())
    };
    let downstream = hear_browser(from_browser, known, |message| {
        deliver(message, &mut scope(), &ends);
    });
    let to_client = async {
        while let Some(message) = client_queue.recv().await {
            to_client.send(message).await?;
        }
        anyhow::Ok(())
    };
    let to_browser = async {
        while let Some(message) = browser_queue.recv().await {
            to_browser.send(message).await?;
        }
        anyhow::Ok(())
    };
    tokio::select! {
        ended = upstream => ended,
        ended = downstream => ended,
        ended = ask_stage(stage_queue, &ends, opened) => ended,
        ended = to_client => ended,
        ended = to_browser => ended,
        ended = follow(followed, || drop(scope())) => ended,
        () = ends.waits() => Ok(()),
    }
}

/// Has `learn` learn of the chat's pages as `known` changes, so that the
/// agent hears of the pages handed to its chat, and taken back, as they
/// are, not when it next says something.
async fn follow(mut known: watch::Receiver<Known>, learn: impl Fn()) -> anyhow::Result<()> {
    while known.changed().await.is_ok() {
        learn();
    }
    // Once the stage is gone, no page changes hands any more.
    std::future::pending().await
}

/// Delivers what the browser says, from `browser`, in order, holding it
/// back while a page is opening: it may be of that page, which the agent is
/// to hear of once the relay knows it.
async fn hear_browser(
    mut browser: impl Stream<Item = Result<Message, tungstenite::Error>> + Unpin,
    mut known: watch::Receiver<Known>,
    mut deliver: impl FnMut(Message),
) -> anyhow::Result<()> {
    let mut held = Vec::new();
    let mut watching = true;
    loop {
        tokio::select! {
            message = browser.next() => {
                let Some(message) = message else {
                    return Ok(());
                };
                let message = message?;
                if watching && known.borrow().opening > 0 {
                    held.push(message);
                } else {
                    held.drain(..).chain([message]).for_each(&mut deliver);
                }
            }
            changed = known.changed(), if watching => {
                // Once the stage is gone, no page opens any more.
                watching = changed.is_ok();
                if !watching || known.borrow().opening == 0 {
                    held.drain(..).for_each(&mut deliver);
                }
            }
        }
    }
}

/// Passes on `message`, from the browser, as `scope` has it.
fn deliver(message: Message, scope: &mut Scope, ends: &Ends) {
    let Message::Text(text) = &message else {
        if relayed(&message) {
            ends.to_client(message);
        }
        return;
    };
    ends.driven().heard(text.as_str());
    if let Answer::ToRelay { field, session } = answer(text.as_str()) {
        if let Some(field) = field {
            let page = session
                .as_deref()
                .and_then(|session| scope.page_of(session));
            ends.to_stage(FromAgent::Worked {
                page,
                input: Some(field),
            });
        }
        return;
    }
    match scope.reply(text.as_str()) {
        Reply::Pass => ends.to_client(message),
        Reply::Replace(text) => ends.to_client(Message::text(text)),
        Reply::Drop => {}
        Reply::Hide { session, waiting } => {
            for request in let_go(&session, waiting, || ends.own_id()) {
                ends.to_browser(Message::text(request));
            }
        }
    }
}

/// Carries out what the agent asks of the stage, from `queue`, one at a
/// time, and answers the agent.
async fn ask_stage(
    mut queue: UnboundedReceiver<(Value, Ask)>,
    ends: &Ends,
    mut known: watch::Receiver<Known>,
) -> anyhow::Result<()> {
    while let Some((id, ask)) = queue.recv().await {
        let done = match ask {
            Ask::Open { url, background } => {
                open_tab(&ends.stage, &mut known, url, background).await
            }
            Ask::Close { page } => close_tab(&ends.stage, page).await,
        };
        let answer = match done {
            Ok(result) => json!({ "id": id, "result": result }),
            Err(message) => json!({
                "id": id,
                "error": { "code": -32000, "message": message },
            }),
        };
        ends.to_client(Message::text(answer.to_string()));
    }
    Ok(())
}

/// Asks the stage for a new tab showing `url`, and answers with its page's
/// id once the relay knows the page, when the agent has heard of it.
async fn open_tab(
    stage: &UnboundedSender<FromAgent>,
    known: &mut watch::Receiver<Known>,
    url: String,
    background: bool,
) -> Result<Value, &'static str> {
    let (answer, answered) = oneshot::channel();
    stage
        .send(FromAgent::Open {
            url,
            background,
            answer,
        })
        .map_err(|_| "The stage is closed")?;
    let mut page = answered
        .await
        .ok()
        .flatten()
        .ok_or("The stage opened no tab")?;
    let page = tokio::time::timeout(PAGE_TIMEOUT, page.wait_for(Option::is_some))
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|page| page.clone())
        .ok_or("The new tab has no page")?;
    tokio::time::timeout(OPENING_TIMEOUT, known.wait_for(|known| known.has(&page)))
        .await
        .ok()
        .and_then(Result::ok)
        .map(drop)
        .ok_or("The new tab did not open in time")?;
    Ok(json!({ "targetId": page }))
}

/// Asks the stage to close the tab of `page`.
async fn close_tab(
    stage: &UnboundedSender<FromAgent>,
    page: String,
) -> Result<Value, &'static str> {
    let (answer, answered) = oneshot::channel();
    stage
        .send(FromAgent::Close { page, answer })
        .map_err(|_| "The stage is closed")?;
    answered.await.map_err(|_| "The stage is closed")??;
    Ok(json!({ "success": true }))
}

/// Lets in a connection that asks for an address ending in `secret`, as
/// the agent's tools do, and names no origin; and refuses any other,
/// which would drive the folder's pages as the tools do: a program that
/// found the relay's port, and a web page, for which a browser names an
/// origin, even one that learned the secret.
#[expect(clippy::result_large_err, reason = "the answer tungstenite takes")]
fn let_in(
    request: &server::Request,
    response: server::Response,
    secret: &Secret,
) -> Result<server::Response, server::ErrorResponse> {
    let why = if request.headers().contains_key(ORIGIN) {
        "A web page cannot reach the stage"
    } else if secret.ends(request.uri().path()) {
        return Ok(response);
    } else {
        "The address does not name the stage's secret"
    };
    let mut refused = server::ErrorResponse::new(Some(why.to_owned()));
    *refused.status_mut() = StatusCode::FORBIDDEN;
    Err(refused)
}

/// Whether a message goes on to the other end. Pings and pongs are each
/// end's business with the relay, which answers them itself.
fn relayed(message: &Message) -> bool {
    matches!(message, Message::Text(_) | Message::Binary(_))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::FutureExt as _;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

    use super::*;

    /// The relay of a chat whose stage opened the page `PAGE`, in front of
    /// the fake browser, with the agent connected to it.
    async fn connect() -> (Agent, Relay, watch::Sender<Option<String>>) {
        connect_telling(Arc::new(|_: &str, _: Option<Stalled<'_>>| {})).await
    }

    /// The same, with the relay telling `drives` the pages the agent
    /// drives.
    async fn connect_telling(drives: Drives) -> (Agent, Relay, watch::Sender<Option<String>>) {
        connect_to(0, drives).await
    }

    /// The same, in front of a fake browser that hangs up on the first
    /// `hang_ups` connections to its endpoint.
    async fn connect_to(
        hang_ups: usize,
        drives: Drives,
    ) -> (Agent, Relay, watch::Sender<Option<String>>) {
        let browser = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let devtools_port = browser.local_addr().unwrap().port();
        tokio::spawn(fake_browser(browser, hang_ups));
        let relay = start(devtools_port, drives, Secret::kept(SECRET).unwrap()).unwrap();
        let (named, page) = watch::channel(Some("PAGE".to_owned()));
        relay.pages.opening().is(page);
        let (agent, _) = tokio_tungstenite::connect_async(address(&relay, SECRET))
            .await
            .unwrap();
        (agent, relay, named)
    }

    /// The secret the agent's tools are let in by.
    const SECRET: &str = "open";

    /// The address something connects to `relay` at, naming `secret`.
    fn address(relay: &Relay, secret: &str) -> String {
        format!("ws://127.0.0.1:{}/devtools/browser/{secret}", relay.port)
    }

    /// The status `relay` refuses `request` with.
    async fn refused(request: impl IntoClientRequest + Unpin) -> u16 {
        match tokio_tungstenite::connect_async(request).await {
            Err(tungstenite::Error::Http(response)) => response.status().as_u16(),
            other => panic!(
                "it is refused, not {:?}",
                other.map(|(_, response)| response)
            ),
        }
    }

    type Agent = WebSocketStream<MaybeTlsStream<TcpStream>>;

    /// Sends `request` as the agent, and returns the next `answers`
    /// messages the agent hears.
    async fn ask(agent: &mut Agent, request: &str, answers: usize) -> Vec<Value> {
        agent.send(Message::text(request)).await.unwrap();
        hear(agent, answers).await
    }

    /// The next `answers` messages the agent hears, as JSON.
    async fn hear(agent: &mut Agent, answers: usize) -> Vec<Value> {
        let mut heard = Vec::new();
        for _ in 0..answers {
            let message = tokio::time::timeout(Duration::from_secs(5), agent.next())
                .await
                .expect("the relay answers");
            let text = message.unwrap().unwrap().into_text().unwrap();
            heard.push(serde_json::from_str(text.as_str()).unwrap());
        }
        heard
    }

    /// The messages `texts` as JSON values, which compare by what they
    /// say rather than by the order of their keys.
    fn json(texts: &[&str]) -> Vec<Value> {
        texts
            .iter()
            .map(|text| serde_json::from_str(text).unwrap())
            .collect()
    }

    /// Takes what the relay tells the stage next, of the agent's work.
    async fn worked(relay: &mut Relay) -> (Option<String>, Option<AgentInput>) {
        match relay.from_agent.recv().await {
            Some(FromAgent::Worked { page, input }) => (page, input),
            other => panic!("the agent worked on a page, not {other:?}"),
        }
    }

    /// What the agent asks of a page, a screenshot of it among it, has the
    /// relay say that the agent drives the page, by the time the browser
    /// answers; what it asks of the browser itself drives no page.
    #[tokio::test]
    async fn the_relay_says_which_page_the_agent_drives_as_it_asks_something_of_it() {
        let driven = Arc::new(Mutex::new(Vec::new()));
        let telling = Arc::clone(&driven);
        let (mut agent, _relay, _named) =
            connect_telling(Arc::new(move |page: &str, _: Option<Stalled<'_>>| {
                telling.lock().unwrap().push(page.to_owned());
            }))
            .await;
        let driven = || std::mem::take(&mut *driven.lock().unwrap());

        ask(&mut agent, r#"{"id":1,"method":"Target.attachToTarget","params":{"targetId":"PAGE","flatten":true}}"#, 2).await;
        assert_eq!(driven(), [] as [&str; 0]);
        let screenshot =
            r#"{"id":2,"sessionId":"s-PAGE","method":"Page.captureScreenshot","params":{}}"#;
        assert_eq!(ask(&mut agent, screenshot, 1).await, json(&[screenshot]));
        assert_eq!(driven(), ["PAGE"]);
        let waits = r#"{"id":3,"sessionId":"s-PAGE","method":"Runtime.evaluate","params":{"expression":"1"}}"#;
        assert_eq!(ask(&mut agent, waits, 1).await, json(&[waits]));
        assert_eq!(driven(), ["PAGE"]);
    }

    /// A browser with two tabs, each holding a page, and the relay in
    /// front of it, kept to one page: the agent hears of its page only,
    /// what it sends that page reaches the browser as it is, the answers
    /// come back, and the work is seen. The relay's own question, after
    /// the agent types, does not come back to the agent.
    #[tokio::test]
    async fn relays_both_ways_for_the_agents_page_and_sees_its_work() {
        let (mut agent, mut relay, _named) = connect().await;

        assert_eq!(
            ask(
                &mut agent,
                r#"{"id":0,"method":"Target.setDiscoverTargets","params":{"discover":true}}"#,
                2
            )
            .await,
            json(&[
                r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"PAGE","type":"page"}}}"#,
                r#"{"id":0,"result":{}}"#,
            ])
        );
        assert_eq!(
            ask(&mut agent, r#"{"id":1,"method":"Target.attachToTarget","params":{"targetId":"OTHER","flatten":true}}"#, 1).await,
            json(&[r#"{"id":1,"error":{"code":-32000,"message":"No target with given id found"}}"#])
        );
        assert_eq!(
            ask(&mut agent, r#"{"id":2,"method":"Target.attachToTarget","params":{"targetId":"PAGE","flatten":true}}"#, 2).await,
            json(&[
                r#"{"method":"Target.attachedToTarget","params":{"sessionId":"s-PAGE","targetInfo":{"targetId":"PAGE","type":"page"},"waitingForDebugger":false}}"#,
                r#"{"id":2,"result":{"sessionId":"s-PAGE"}}"#,
            ])
        );
        for message in [
            r#"{"id":3,"sessionId":"s-PAGE","method":"Input.dispatchMouseEvent","params":{"type":"mousePressed","x":10,"y":20}}"#,
            r#"{"id":4,"sessionId":"s-PAGE","method":"Input.insertText","params":{"text":"Rust"}}"#,
            r#"{"id":5,"sessionId":"s-PAGE","method":"Page.reload","params":{}}"#,
        ] {
            assert_eq!(ask(&mut agent, message, 1).await, json(&[message]));
        }
        let page = Some("PAGE".to_owned());
        assert_eq!(
            worked(&mut relay).await,
            (page.clone(), Some(AgentInput::Press { x: 10., y: 20. }))
        );
        assert_eq!(
            worked(&mut relay).await,
            (page.clone(), Some(AgentInput::Type))
        );
        assert_eq!(worked(&mut relay).await, (page, None));
    }

    /// The agent asks for a tab, which the stage opens; the agent hears of
    /// the new tab, which the browser tells of around the time it opens,
    /// and works on its page. Then it closes the tab, but not the last.
    #[tokio::test]
    async fn the_agent_opens_and_closes_tabs_on_the_stage() {
        let (mut agent, mut relay, _named) = connect().await;

        agent
            .send(Message::text(
                r#"{"id":1,"method":"Target.createTarget","params":{"url":"https://example.com/"}}"#,
            ))
            .await
            .unwrap();
        let Some(FromAgent::Open {
            url,
            background: false,
            answer,
        }) = relay.from_agent.recv().await
        else {
            panic!("the stage is asked for a tab");
        };
        assert_eq!(url, "https://example.com/");
        let opening = relay.pages.opening();
        // The fake browser echoes this back as if it told of the new tab.
        let created = r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"NEW-TAB","type":"tab"}}}"#;
        agent.send(Message::text(created)).await.unwrap();
        let (_new_named, new) = watch::channel(Some("NEW".to_owned()));
        opening.is(new.clone());
        answer.send(Some(new)).unwrap();
        let heard = hear(&mut agent, 2).await;
        assert!(
            json(&[r#"{"id":1,"result":{"targetId":"NEW"}}"#, created])
                .iter()
                .all(|message| heard.contains(message)),
            "the agent hears of the new tab and of its page, in either order: {heard:?}"
        );

        assert_eq!(
            ask(&mut agent, r#"{"id":2,"method":"Target.attachToTarget","params":{"targetId":"NEW","flatten":true}}"#, 2).await,
            json(&[
                r#"{"method":"Target.attachedToTarget","params":{"sessionId":"s-NEW","targetInfo":{"targetId":"NEW","type":"page"},"waitingForDebugger":false}}"#,
                r#"{"id":2,"result":{"sessionId":"s-NEW"}}"#,
            ])
        );
        let click = r#"{"id":3,"sessionId":"s-NEW","method":"Input.dispatchMouseEvent","params":{"type":"mousePressed","x":1,"y":2}}"#;
        assert_eq!(ask(&mut agent, click, 1).await, json(&[click]));
        assert_eq!(
            worked(&mut relay).await,
            (
                Some("NEW".to_owned()),
                Some(AgentInput::Press { x: 1., y: 2. })
            )
        );

        for (request, page, closed) in [
            (
                r#"{"id":4,"method":"Target.closeTarget","params":{"targetId":"NEW-TAB"}}"#,
                "NEW",
                Ok(()),
            ),
            (
                r#"{"id":5,"method":"Target.closeTarget","params":{"targetId":"PAGE"}}"#,
                "PAGE",
                Err("The stage keeps its last tab open"),
            ),
        ] {
            agent.send(Message::text(request)).await.unwrap();
            let Some(FromAgent::Close {
                page: asked,
                answer,
            }) = relay.from_agent.recv().await
            else {
                panic!("the stage is asked to close a tab");
            };
            assert_eq!(asked, page);
            answer.send(closed).unwrap();
        }
        assert_eq!(
            hear(&mut agent, 2).await,
            json(&[
                r#"{"id":4,"result":{"success":true}}"#,
                r#"{"id":5,"error":{"code":-32000,"message":"The stage keeps its last tab open"}}"#,
            ])
        );
    }

    /// The stage hands the chat the page `OTHER`, open already, of which
    /// the agent heard nothing: the agent hears of it now, and the browser
    /// attaches it to its tab, as the agent asked to be attached to every
    /// tab. Taken back, the page is gone, for the agent.
    #[tokio::test]
    async fn the_agent_hears_of_a_page_handed_to_its_chat_and_taken_back() {
        let (mut agent, relay, _named) = connect().await;
        assert_eq!(
            ask(
                &mut agent,
                r#"{"id":0,"method":"Target.setDiscoverTargets","params":{"discover":true}}"#,
                2
            )
            .await,
            json(&[
                r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"PAGE","type":"page"}}}"#,
                r#"{"id":0,"result":{}}"#,
            ])
        );
        assert_eq!(
            ask(
                &mut agent,
                r#"{"id":1,"method":"Target.setAutoAttach","params":{"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true}}"#,
                2
            )
            .await,
            json(&[
                r#"{"method":"Target.attachedToTarget","params":{"sessionId":"s-TAB","targetInfo":{"targetId":"TAB","type":"tab"},"waitingForDebugger":false}}"#,
                r#"{"id":1,"result":{}}"#,
            ])
        );

        let (_other_named, other) = watch::channel(Some("OTHER".to_owned()));
        relay.pages.hand(other);
        assert_eq!(
            hear(&mut agent, 3).await,
            json(&[
                r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"OTHER-TAB","type":"tab"}}}"#,
                r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"OTHER","type":"page"}}}"#,
                r#"{"method":"Target.attachedToTarget","params":{"sessionId":"s-OTHER-TAB","targetInfo":{"targetId":"OTHER-TAB","type":"tab"},"waitingForDebugger":false}}"#,
            ])
        );

        relay.pages.forget("OTHER");
        assert_eq!(
            hear(&mut agent, 3).await,
            json(&[
                r#"{"method":"Target.detachedFromTarget","params":{"sessionId":"s-OTHER-TAB"}}"#,
                r#"{"method":"Target.targetDestroyed","params":{"targetId":"OTHER"}}"#,
                r#"{"method":"Target.targetDestroyed","params":{"targetId":"OTHER-TAB"}}"#,
            ])
        );
        assert_eq!(
            ask(&mut agent, r#"{"id":2,"method":"Target.attachToTarget","params":{"targetId":"OTHER","flatten":true}}"#, 1).await,
            json(&[r#"{"id":2,"error":{"code":-32000,"message":"No target with given id found"}}"#])
        );
    }

    /// The browser hangs up on the relay's search for the tab of `PAGE`, as
    /// it may while the relay searches for the tabs of many pages at once:
    /// the agent is attached to the page's tab all the same, as its tools
    /// reach a page through its tab, and list no page without one.
    #[tokio::test]
    async fn the_agent_reaches_a_page_through_its_tab_though_the_first_search_for_the_tab_failed() {
        let (mut agent, _relay, _named) =
            connect_to(1, Arc::new(|_: &str, _: Option<Stalled<'_>>| {})).await;
        assert_eq!(
            ask(
                &mut agent,
                r#"{"id":0,"method":"Target.setDiscoverTargets","params":{"discover":true}}"#,
                2
            )
            .await,
            json(&[
                r#"{"method":"Target.targetCreated","params":{"targetInfo":{"targetId":"PAGE","type":"page"}}}"#,
                r#"{"id":0,"result":{}}"#,
            ])
        );
        agent
            .send(Message::text(
                r#"{"id":1,"method":"Target.setAutoAttach","params":{"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true}}"#,
            ))
            .await
            .unwrap();
        // The tab may be found before the agent asks or after, when the
        // agent hears of it first.
        let attached = json(&[
            r#"{"method":"Target.attachedToTarget","params":{"sessionId":"s-TAB","targetInfo":{"targetId":"TAB","type":"tab"},"waitingForDebugger":false}}"#,
        ])
        .remove(0);
        let mut heard = Vec::new();
        while !heard.contains(&attached) {
            heard.extend(hear(&mut agent, 1).await);
        }
        assert!(
            heard.contains(&json(&[r#"{"id":1,"result":{}}"#])[0]),
            "{heard:?}"
        );
    }

    /// A browser's connection, and what makes it say each message.
    fn browser_saying() -> (
        UnboundedSender<Message>,
        impl Stream<Item = Result<Message, tungstenite::Error>> + Unpin,
    ) {
        let (said, heard) = unbounded_channel();
        let heard = futures_util::stream::unfold(heard, |mut heard| async move {
            heard.recv().await.map(|message| (Ok(message), heard))
        });
        (said, Box::pin(heard))
    }

    /// Polls `hearing` until it waits, and returns what it delivered.
    fn delivered_now(
        hearing: &mut (impl Future<Output = anyhow::Result<()>> + Unpin),
        delivered: &mut UnboundedReceiver<Message>,
    ) -> Vec<String> {
        assert!(
            hearing.now_or_never().is_none(),
            "the browser is still open"
        );
        let mut texts = Vec::new();
        while let Ok(message) = delivered.try_recv() {
            texts.push(message.into_text().unwrap().to_string());
        }
        texts
    }

    #[test]
    fn what_the_browser_says_while_a_page_opens_is_held_until_the_relay_knows_the_page() {
        let (said, browser) = browser_saying();
        let known = watch::Sender::new(Known {
            opening: 1,
            ..Known::default()
        });
        let (deliver, mut delivered) = unbounded_channel();
        let mut hearing =
            std::pin::pin!(hear_browser(browser, known.subscribe(), |message| deliver
                .send(message)
                .unwrap(),));

        said.send(Message::text("created")).unwrap();
        said.send(Message::text("attached")).unwrap();
        assert_eq!(
            delivered_now(&mut hearing, &mut delivered),
            Vec::<String>::new()
        );

        known.send_modify(|known| known.opening = 0);
        said.send(Message::text("loaded")).unwrap();
        assert_eq!(
            delivered_now(&mut hearing, &mut delivered),
            ["created", "attached", "loaded"]
        );
    }

    #[test]
    fn what_the_browser_says_while_no_page_opens_goes_on_at_once() {
        let (said, browser) = browser_saying();
        let known = watch::Sender::new(Known::default());
        let (deliver, mut delivered) = unbounded_channel();
        let mut hearing =
            std::pin::pin!(hear_browser(browser, known.subscribe(), |message| deliver
                .send(message)
                .unwrap(),));

        said.send(Message::text("loaded")).unwrap();
        assert_eq!(delivered_now(&mut hearing, &mut delivered), ["loaded"]);
    }

    #[tokio::test]
    async fn a_web_page_cannot_connect_though_it_names_the_secret() {
        let (_agent, relay, _named) = connect().await;
        let mut request = address(&relay, SECRET).into_client_request().unwrap();
        request.headers_mut().insert(
            "Origin",
            tungstenite::http::HeaderValue::from_static("https://evil.example"),
        );

        assert_eq!(refused(request).await, 403);
    }

    #[tokio::test]
    async fn what_does_not_name_the_secret_cannot_connect() {
        let (_agent, relay, _named) = connect().await;

        for address in [
            format!("ws://127.0.0.1:{}/devtools/browser", relay.port),
            address(&relay, "guess"),
            format!("ws://127.0.0.1:{}/{SECRET}/devtools/browser", relay.port),
        ] {
            assert_eq!(refused(address.as_str()).await, 403, "{address}");
        }
    }

    #[tokio::test]
    async fn the_relay_stops_once_dropped() {
        let (mut agent, relay, _named) = connect().await;
        let port = relay.port;

        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || drop(relay)),
        )
        .await
        .expect("the relay's thread ends")
        .unwrap();

        assert!(
            TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
        let heard = tokio::time::timeout(Duration::from_secs(5), agent.next())
            .await
            .expect("the agent's connection ends");
        assert!(!matches!(heard, Some(Ok(Message::Text(_)))), "{heard:?}");
    }

    /// Answers each `/json/version`, keeping the connection open as the
    /// browser does, and serves each connection to the endpoint it named:
    /// the tabs `TAB`, `OTHER-TAB` and `NEW-TAB` hold the pages `PAGE`,
    /// `OTHER` and `NEW`. It answers what the relay and the agent ask about
    /// them, and echoes the rest. It hangs up on the first `hang_ups`
    /// connections to its endpoint.
    async fn fake_browser(listener: TcpListener, mut hang_ups: usize) {
        let port = listener.local_addr().unwrap().port();
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let peeked = socket.peek(&mut request).await.unwrap();
            if !request[..peeked].starts_with(b"GET /json/version") {
                if hang_ups > 0 {
                    hang_ups -= 1;
                    continue;
                }
                tokio::spawn(fake_endpoint(socket));
                continue;
            }
            let _ = socket.read(&mut request).await.unwrap();
            let body = format!(
                r#"{{"Browser":"Fake","webSocketDebuggerUrl":"ws://127.0.0.1:{port}/devtools/browser/fake"}}"#
            );
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(answer.as_bytes()).await.unwrap();
            tokio::spawn(async move {
                // Open until the relay hangs up.
                let _ = socket.read(&mut request).await;
            });
        }
    }

    async fn fake_endpoint(socket: TcpStream) {
        let mut socket = tokio_tungstenite::accept_async(socket).await.unwrap();
        let info = |target: &str| {
            let kind = if target.ends_with("TAB") {
                "tab"
            } else {
                "page"
            };
            json!({ "targetId": target, "type": kind })
        };
        // The tabs the browser attached to, on the browser's own session.
        let mut attached = std::collections::HashSet::new();
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = &message else {
                continue;
            };
            let request: Value = serde_json::from_str(text.as_str()).unwrap();
            let params = &request["params"];
            let mut sent = Vec::new();
            match request["method"].as_str().unwrap_or_default() {
                "Target.getTargets" => sent.push(json!({
                    "id": request["id"],
                    "result": { "targetInfos": [info("TAB"), info("OTHER-TAB"), info("NEW-TAB")] },
                })),
                "Target.setDiscoverTargets" => {
                    for target in ["OTHER", "PAGE"] {
                        sent.push(json!({
                            "method": "Target.targetCreated",
                            "params": { "targetInfo": info(target) },
                        }));
                    }
                    sent.push(json!({ "id": request["id"], "result": {} }));
                }
                "Target.attachToTarget" => {
                    let target = params["targetId"].as_str().unwrap();
                    let session = format!("s-{target}");
                    sent.push(json!({
                        "method": "Target.attachedToTarget",
                        "params": {
                            "sessionId": session,
                            "targetInfo": info(target),
                            "waitingForDebugger": false,
                        },
                    }));
                    sent.push(json!({ "id": request["id"], "result": { "sessionId": session } }));
                }
                // The browser attaches to the tabs it is not attached to.
                "Target.setAutoAttach" if request["sessionId"].is_null() => {
                    for tab in ["TAB", "OTHER-TAB"] {
                        if attached.insert(tab) {
                            sent.push(json!({
                                "method": "Target.attachedToTarget",
                                "params": {
                                    "sessionId": format!("s-{tab}"),
                                    "targetInfo": info(tab),
                                    "waitingForDebugger": false,
                                },
                            }));
                        }
                    }
                    sent.push(json!({ "id": request["id"], "result": {} }));
                }
                "Target.detachFromTarget" => {
                    let session = params["sessionId"].as_str().unwrap();
                    attached.retain(|tab| session.strip_prefix("s-") != Some(tab));
                    sent.push(json!({ "id": request["id"], "result": {} }));
                    sent.push(json!({
                        "method": "Target.detachedFromTarget",
                        "params": { "sessionId": session },
                    }));
                }
                "Target.setAutoAttach" => {
                    let session = request["sessionId"].as_str().unwrap();
                    let page = session.trim_start_matches("s-").trim_end_matches("-TAB");
                    let page = if page == "TAB" { "PAGE" } else { page };
                    sent.push(json!({
                        "method": "Target.attachedToTarget",
                        "sessionId": session,
                        "params": {
                            "sessionId": format!("s-{page}"),
                            "targetInfo": info(page),
                            "waitingForDebugger": false,
                        },
                    }));
                    sent.push(json!({ "id": request["id"], "sessionId": session, "result": {} }));
                }
                _ => {
                    socket.send(message).await.unwrap();
                    continue;
                }
            }
            for message in sent {
                // The relay hangs up once it found what it searched for.
                if socket
                    .send(Message::text(message.to_string()))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
}
