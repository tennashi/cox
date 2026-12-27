//! The MCP servers on the settings screen, as a list and the detail of
//! the one chosen there (see [`registry`](super::registry)): the servers
//! `mcp.json` lists, then every server Cox knows that it does not list
//! (see [`coxd::programs::mcp::listing`]). A server Cox knows is turned on with its
//! switch, and connected, with nothing typed; any other is added with
//! `Custom…`, by its address or its command.
//!
//! The detail says which chats get the server and which of its tools
//! their agents call without asking. A remote server's has how its
//! authorization stands, as coxd tells it (see [`coxd::programs::mcp::Row`]), and
//! what the human can ask of it now: `Connect` opens the provider's page
//! in their browser, and where coxd does not listen for the browser to
//! come back, the detail takes the address it ended at, pasted. A
//! program's has the programs found of it on this machine, the one that
//! runs lit (see [`coxd::programs::mcp::binary`]). What an entry writes by hand of
//! how its server is reached is folded away under `Override`.
//!
//! A client's secret is never shown: its input says one is kept, and
//! what the human types there is cleared as it is kept. Neither it, nor a
//! program's variables, nor the address of a server Cox knows is in what
//! [`McpSection::described`] says.
//!
//! The file stays what Cox goes by: each change is of one key, written at
//! once (see [`Listing::change`]), leaving what else the file holds, and
//! the section reads it again as it changes (see [`McpSection::reread`]).
//! Looking at a file writes nothing.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, Focusable as _, Subscription, Window, div,
    prelude::*,
};

use super::chip;
use super::form::{self, Tone};
use super::registry::{self, Item, Registered, Registry, Selection, Switch};
use super::words::{Part, Words};
use crate::ui::controls::button::Kind as ButtonKind;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::programs::agents::line;
use coxd::programs::binaries::Choice;
use coxd::programs::mcp::listing::{
    self, Change, Client, Entry, Flaw, Key, Kind, Listing, Reach, Seats, Stdio, Written,
};
use coxd::programs::mcp::{Ask, Standing, reads_as_redirected};
use coxd::programs::tools::Around;
use coxd::reading::theme::{ASKING, FAILED, FAINT};

/// The human asked this of an MCP server, for coxd to do.
pub struct Asked(pub Ask);

/// What says an item is a server of the human's own.
const CUSTOM: &str = "custom";

/// What the input of a client's secret shows while one is kept.
const SECRET_KEPT: &str = "•••••••• kept";

/// The keys under `Override`, of a remote server then of a program.
const KEYS: [Key; 8] = [
    Key::Url,
    Key::ClientId,
    Key::ClientSecret,
    Key::Redirect,
    Key::Scopes,
    Key::Command,
    Key::Args,
    Key::Env,
];

/// What `Override` calls `key`, beside its input.
fn label(key: Key) -> &'static str {
    match key {
        Key::Url => "URL",
        Key::ClientId => "Client ID",
        Key::ClientSecret => "Client secret",
        Key::Redirect => "Redirect URL",
        Key::Scopes => "Scopes",
        Key::Command => "Command",
        Key::Args => "Args",
        Key::Env => "Env",
    }
}

/// What a test finds the input of `key` by, after `mcp-override-`, and
/// what the section calls it as it tells of itself.
fn slug(key: Key) -> &'static str {
    match key {
        Key::Url => "url",
        Key::ClientId => "client-id",
        Key::ClientSecret => "client-secret",
        Key::Redirect => "redirect",
        Key::Scopes => "scopes",
        Key::Command => "command",
        Key::Args => "args",
        Key::Env => "env",
    }
}

/// What the input of `key` shows while it is empty and nothing holds in
/// its place.
fn like(key: Key) -> &'static str {
    match key {
        Key::Url => "https://mcp.example.com/mcp",
        Key::ClientId | Key::ClientSecret | Key::Redirect => "",
        Key::Scopes => "Those the server offers",
        Key::Command => "program",
        Key::Args => "arguments…",
        Key::Env => "NAME=value",
    }
}

/// An input whose text is kept as the keyboard leaves it.
struct Typed {
    input: Entity<LineInput>,
    /// What it holds when nothing in it waits to be kept, to the letter:
    /// what it was filled with from `mcp.json`, spaces around it too, or
    /// what was last kept of it.
    saved: String,
}

/// The input of one key of the server shown.
struct Field {
    key: Key,
    typed: Typed,
}

impl Typed {
    fn text(&self, cx: &App) -> String {
        self.input.read(cx).text().trim().to_owned()
    }

    /// Whether the human typed in it since it was filled or kept. It is
    /// compared as it was filled, not as it would be kept: an entry
    /// only looked at is never written, whatever it holds.
    fn changed(&self, cx: &App) -> bool {
        self.input.read(cx).text() != self.saved
    }

    /// Takes what it holds now as kept.
    fn kept(&mut self, cx: &App) {
        self.saved = self.input.read(cx).text().to_owned();
    }
}

/// One of the chips that say which chats get a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chats {
    All,
    Standing,
    Home,
    Project,
}

impl Chats {
    const EACH: [Self; 4] = [Self::All, Self::Standing, Self::Home, Self::Project];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Standing => "Cox chat",
            Self::Home => "Home",
            Self::Project => "Projects",
        }
    }

    /// What a test finds its chip by.
    fn selector(self) -> &'static str {
        match self {
            Self::All => "mcp-chats-all",
            Self::Standing => "mcp-chats-standing",
            Self::Home => "mcp-chats-home",
            Self::Project => "mcp-chats-project",
        }
    }

    /// Whether the chip is lit when `seats` get the server: the chip of
    /// all when all do, and those of the seats only when not all do.
    fn chosen(self, seats: Seats) -> bool {
        let all = seats == Seats::ALL;
        match self {
            Self::All => all,
            Self::Standing => !all && seats.standing,
            Self::Home => !all && seats.home,
            Self::Project => !all && seats.project,
        }
    }

    /// The seats that get the server once the chip is clicked while
    /// `seats` do: all, or, for a seat's chip, `seats` with that seat
    /// turned, starting from none when all had it. A click that would
    /// leave no chat changes nothing.
    fn clicked(self, seats: Seats) -> Seats {
        let none = Seats {
            project: false,
            home: false,
            standing: false,
        };
        let mut turned = if seats == Seats::ALL { none } else { seats };
        match self {
            Self::All => return Seats::ALL,
            Self::Standing => turned.standing = !turned.standing,
            Self::Home => turned.home = !turned.home,
            Self::Project => turned.project = !turned.project,
        }
        if turned == none { seats } else { turned }
    }
}

/// What the human can ask of a remote server's authorization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Connect,
    Reconnect,
    Cancel,
    Disconnect,
}

impl Offer {
    fn label(self) -> &'static str {
        match self {
            Self::Connect => "Connect",
            Self::Reconnect => "Reconnect",
            Self::Cancel => "Cancel",
            Self::Disconnect => "Disconnect",
        }
    }

    /// What a test finds its button by.
    fn selector(self) -> &'static str {
        match self {
            Self::Connect => "mcp-connect",
            Self::Reconnect => "mcp-reconnect",
            Self::Cancel => "mcp-cancel",
            Self::Disconnect => "mcp-disconnect",
        }
    }

    fn kind(self) -> ButtonKind {
        match self {
            Self::Connect => ButtonKind::Primary,
            Self::Reconnect | Self::Cancel => ButtonKind::Plain,
            Self::Disconnect => ButtonKind::Quiet,
        }
    }
}

/// How a remote server's authorization stands, as the detail shows it:
/// every state of it is read off here.
struct Stands {
    /// The word the list and the pill say it in.
    word: &'static str,
    tone: Tone,
    offers: &'static [Offer],
    /// The one line under the pill, when the human must act or something
    /// failed.
    line: Option<String>,
    /// Whether the browser is awaited where coxd does not listen, so that
    /// the human pastes the address it ended at.
    pastes: bool,
}

/// How the remote server of `entry` stands, which coxd told as `told`,
/// if it told of it: a server Cox knows that `mcp.json` does not list is
/// none of coxd's yet.
fn stands(entry: &Entry, client: &Client, told: Option<&coxd::programs::mcp::Row>) -> Stands {
    let known = match entry.reach {
        Reach::Catalog(known) => Some(known),
        Reach::Overridden(_) | Reach::Own => None,
    };
    let no_client = "Write a client ID under Override.";
    let by_hand = known.is_some_and(|known| known.needs_client) && *client == Client::Registers;
    let plain = |word, tone, offers, line: Option<&String>| Stands {
        word,
        tone,
        offers,
        line: line.cloned(),
        pastes: false,
    };
    let connect: &[Offer] = &[Offer::Connect];
    let mut stands = match told.map(|told| &told.standing) {
        None | Some(Standing::Open | Standing::Runs) if by_hand => plain(
            "Needs client ID",
            Tone::Asks,
            connect,
            Some(&no_client.to_owned()),
        ),
        None | Some(Standing::Runs) => plain("Not connected", Tone::Plain, connect, None),
        Some(Standing::Open) if known.is_some() => {
            plain("Not connected", Tone::Plain, connect, None)
        }
        Some(Standing::Open) => plain("No token", Tone::Plain, connect, None),
        Some(Standing::Flawed(why)) => plain("Failed", Tone::Failed, &[], Some(why)),
        Some(Standing::Unconnected { why: None }) => {
            plain("Not connected", Tone::Asks, connect, None)
        }
        Some(Standing::Unconnected { why }) => {
            plain("Not connected", Tone::Failed, connect, why.as_ref())
        }
        Some(Standing::Expired { why }) => plain("Token expired", Tone::Asks, connect, Some(why)),
        Some(Standing::NeedsClient { refused }) => plain(
            "Needs client ID",
            Tone::Asks,
            connect,
            Some(refused.as_ref().unwrap_or(&no_client.to_owned())),
        ),
        Some(Standing::Awaiting { listening, .. }) => Stands {
            word: "Waiting",
            tone: Tone::Asks,
            offers: &[Offer::Cancel],
            line: (!listening).then(|| "Paste the address the browser ended at.".to_owned()),
            pastes: !listening,
        },
        Some(Standing::Exchanging) => plain("Connecting", Tone::Plain, &[Offer::Cancel], None),
        Some(Standing::Connected { failed, .. }) => plain(
            "Connected",
            Tone::Well,
            &[Offer::Reconnect, Offer::Disconnect],
            failed.as_ref(),
        ),
    };
    // A session that could not be opened is said however the server
    // stands: one that takes no token, or whose tokens are kept, can
    // refuse a session all the same.
    if let Some(why) = told.and_then(|told| told.unopened.as_ref()) {
        stands.tone = Tone::Failed;
        stands.line = Some(why.clone());
    }
    stands
}

/// `address`, where a browser is sent to authorize, without what it is
/// asked with there: the client, the `state` and the proof are not for
/// what the section tells of itself.
fn without_query(address: &str) -> String {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    address[..end].to_owned()
}

/// What `typed`, the line of an `Env`, sets, by the names alone. The
/// line is split as it is when kept, so that no part of a value with a
/// space in it reads as a name; one that does not read as variables is
/// said to be that, and none of it shown.
fn variables(typed: &str) -> String {
    let names = line::split(typed).ok().and_then(|words| {
        let names = words.iter().map(|word| match word.split_once('=') {
            Some((name, _)) if !name.is_empty() => Some(name.to_owned()),
            _ => None,
        });
        names.collect::<Option<Vec<String>>>()
    });
    match names {
        Some(names) => format!("sets {}", names.join(" ")),
        None => "not read".to_owned(),
    }
}

/// The MCP servers, to turn on, connect and change.
pub struct McpSection {
    registry: Registry,
    /// What `mcp.json` held as the section read it last.
    listed: Listing,
    /// Why `mcp.json` cannot be read, when it cannot.
    unreadable: Option<String>,
    /// How every server stands, as coxd last told it.
    stands: Vec<coxd::programs::mcp::Row>,
    /// The server the human asked here to connect, until coxd says where
    /// their browser is to go.
    asked: Option<String>,
    allow: Typed,
    /// The address the browser ended at, to paste.
    pasted: Entity<LineInput>,
    /// The inputs under `Override` of the server shown.
    fields: [Field; 8],
    /// The server the inputs were last filled for.
    filled: Option<String>,
    /// The name, and the address or the command, of a server to add.
    adding: [Entity<LineInput>; 2],
    /// What the line over the detail says, and in which color.
    told: Option<(String, u32)>,
    words: Words,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Asked> for McpSection {}

impl McpSection {
    /// The section, as `mcp.json` lists the servers now, writing what it
    /// says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let input = |like: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = LineInput::new(cx);
                input.set_placeholder(like, cx);
                input
            })
        };
        let typed = |like, cx: &mut Context<Self>| Typed {
            input: input(like, cx),
            saved: String::new(),
        };
        let allow = typed("read_* search_*", cx);
        let pasted = input("https://…?code=…&state=…", cx);
        let fields = KEYS.map(|key| Field {
            key,
            typed: typed(like(key), cx),
        });
        let adding = [
            input("my-server", cx),
            input("https://mcp.example.com/mcp, or npx -y my-server", cx),
        ];
        let mut subscriptions = vec![
            cx.subscribe(&allow.input, |section, _, Submitted, cx| {
                section.keep_allow(cx);
            }),
            cx.subscribe(&allow.input, |section, _, Blurred, cx| {
                section.keep_allow(cx);
            }),
            cx.subscribe(&pasted, |section, _, Submitted, cx| section.finish(cx)),
        ];
        for field in &fields {
            let key = field.key;
            subscriptions.extend([
                cx.subscribe(&field.typed.input, move |section, _, Submitted, cx| {
                    section.save(key, cx);
                }),
                cx.subscribe(&field.typed.input, move |section, _, Blurred, cx| {
                    section.keep_typed(key, cx);
                }),
            ]);
        }
        for input in &adding {
            subscriptions.push(cx.subscribe(input, |section, _, Submitted, cx| section.add(cx)));
        }
        let mut section = Self {
            registry: Registry::new("mcp", "MCP server", cx),
            listed: Listing::default(),
            unreadable: None,
            stands: Vec::new(),
            asked: None,
            allow,
            pasted,
            fields,
            filled: None,
            adding,
            told: None,
            words,
            _subscriptions: subscriptions,
        };
        section.read(true, cx);
        section
    }

    /// Shows what `mcp.json` holds now, when it changed since the section
    /// read it; an input changed and not kept stays as the human left it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    /// Reads `mcp.json`, and, when it changed since it was read, or
    /// `first`, shows it and looks for the programs of its servers.
    fn read(&mut self, first: bool, cx: &mut Context<Self>) {
        let listing = match Listing::read() {
            Ok(listing) => {
                self.unreadable = None;
                listing
            }
            Err(error) => {
                self.unreadable = Some(format!("{error:#}"));
                Listing::default()
            }
        };
        if first || listing != self.listed {
            self.take(listing, first, cx);
        }
        cx.notify();
    }

    /// Shows `listing`, what `mcp.json` holds now, and looks for the
    /// programs of its servers, reading the version each says when
    /// `versions`.
    fn take(&mut self, listing: Listing, versions: bool, cx: &mut Context<Self>) {
        self.listed = listing;
        self.fill(false, cx);
        self.say();
        self.look_at(versions, cx);
        cx.notify();
    }

    /// Takes in how every server stands, as coxd tells it, and opens the
    /// provider's page in the human's browser for the server they asked
    /// here to connect, once coxd says where it is.
    pub fn stand(&mut self, stands: Vec<coxd::programs::mcp::Row>, cx: &mut Context<Self>) {
        self.stands = stands;
        let awaited = self.asked.as_ref().and_then(|asked| {
            let told = self.stands.iter().find(|told| told.name == *asked)?;
            match &told.standing {
                Standing::Awaiting { authorize, .. } => Some(authorize.clone()),
                _ => None,
            }
        });
        if let Some(authorize) = awaited {
            self.asked = None;
            cx.open_url(&authorize);
        }
        self.say();
        cx.notify();
    }

    /// Every server the list shows, by its name, as `mcp.json` reads.
    fn servers(&self) -> Vec<(String, Result<Entry, Flaw>)> {
        self.listed.catalog()
    }

    /// What coxd told of the server listed as `name`, if it told of it.
    fn told_of(&self, name: &str) -> Option<&coxd::programs::mcp::Row> {
        self.stands.iter().find(|told| told.name == name)
    }

    /// Has the list say how each remote server, and each entry that
    /// cannot be read, stands; a program's programs say how it does.
    fn say(&mut self) {
        let mut said = HashMap::new();
        for (name, entry) in self.servers() {
            match entry.as_ref().map(|entry| (entry, &entry.kind)) {
                Ok((entry, Kind::Remote(remote))) => {
                    let stands = stands(entry, &remote.client, self.told_of(&name));
                    said.insert(name, (stands.word.to_owned(), stands.tone));
                }
                Ok((_, Kind::Stdio(_))) => {}
                Err(_) => {
                    said.insert(name, ("Not read".to_owned(), Tone::Failed));
                }
            }
        }
        self.registry.say(said);
    }

    /// Looks for the programs of every server the agents run, off the
    /// window's thread, and shows what it finds. With `versions`, each
    /// program of a server Cox knows is asked its version: a runner, as
    /// `npx`. A program the human named is not run to ask.
    fn look_at(&self, versions: bool, cx: &mut Context<Self>) {
        let around = Around::here();
        let mut known = HashSet::new();
        let mut programs: Vec<(String, Stdio)> = Vec::new();
        for (name, entry) in self.servers() {
            let Ok(entry) = entry else {
                continue;
            };
            if let Kind::Stdio(stdio) = entry.kind {
                if versions && matches!(entry.reach, Reach::Catalog(_)) {
                    known.insert(name.clone());
                }
                programs.push((name, stdio));
            }
        }
        registry::off_window(
            move || {
                let found = programs
                    .iter()
                    .map(|(name, stdio)| {
                        (name.clone(), coxd::programs::mcp::binary(stdio, &around))
                    })
                    .collect();
                registry::asked(found, |name, binary| {
                    if known.contains(name) {
                        binary.versioned()
                    } else {
                        binary
                    }
                })
            },
            |section: &mut Self, found, cx| {
                section.registry.take(found);
                cx.notify();
            },
            cx,
        );
    }

    /// The servers as the list shows them: one Cox knows by what the
    /// catalog calls it, one of the human's own by its name over where
    /// it is reached.
    fn items(&self) -> Vec<Item> {
        let item = |name: String, entry: Result<Entry, Flaw>| {
            let known = match &entry {
                Ok(entry) => entry.reach.known(),
                Err(_) => listing::Known::named(&name),
            };
            let sub = match (&entry, known) {
                (_, Some(known)) => known.sub.to_owned(),
                (Ok(entry), None) => match &entry.kind {
                    Kind::Remote(remote) => remote.url.host_str().unwrap_or_default().to_owned(),
                    Kind::Stdio(stdio) => stdio.command.clone(),
                },
                (Err(_), None) => "mcp.json".to_owned(),
            };
            let off = match &entry {
                Ok(entry) => entry.off,
                Err(_) => self.listed.turned_off(&name),
            };
            Item {
                name: known.map_or_else(|| name.clone(), |known| known.title.to_owned()),
                key: name,
                sub,
                tags: if known.is_none() {
                    vec![CUSTOM]
                } else {
                    Vec::new()
                },
                switch: if off { Switch::Off } else { Switch::On },
            }
        };
        let servers = self.servers().into_iter();
        servers.map(|(name, entry)| item(name, entry)).collect()
    }

    /// The server the detail shows, by its name, as `mcp.json` reads,
    /// unless it shows the fields of a server to add.
    fn shown(&self) -> Option<(String, Result<Entry, Flaw>)> {
        let items = self.items();
        let name = &self.registry.selected(&items)?.key;
        let mut servers = self.servers().into_iter();
        servers.find(|(listed, _)| listed == name)
    }

    /// Whether a server that is turned on needs the human before the
    /// agents get it, which the list of the panes marks.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.items()
            .iter()
            .filter(|item| item.switch != Switch::Off)
            .any(|item| {
                let stands = self.registry.stands(&item.key);
                stands.is_some_and(|(_, tone)| matches!(tone, Tone::Asks | Tone::Failed))
            })
    }

    /// Shows in the inputs what the entry of the server shown holds: in
    /// every input when `anew`, or when another server is shown than
    /// they were filled for, or else in those that hold nothing that
    /// waits to be kept.
    fn fill(&mut self, anew: bool, cx: &mut Context<Self>) {
        let shown = self.shown();
        let name = shown.as_ref().map(|(name, _)| name.clone());
        let anew = anew || self.filled != name;
        let written = name
            .as_ref()
            .map_or_default(|name| self.listed.fields(name));
        for field in &mut self.fields {
            let written = written.iter().find(|written| written.key == field.key);
            let (held, like) = match written {
                Some(written) => {
                    let like = match (&written.written, &written.default) {
                        (Written::Secret, _) => SECRET_KEPT.to_owned(),
                        (_, Some(default)) => default.clone(),
                        (_, None) => like(field.key).to_owned(),
                    };
                    let held = match &written.written {
                        Written::Text(text) => text.clone(),
                        Written::Nothing | Written::Secret => String::new(),
                    };
                    (held, like)
                }
                None => (String::new(), like(field.key).to_owned()),
            };
            field
                .typed
                .input
                .update(cx, |input, cx| input.set_placeholder(like, cx));
            if !anew && field.typed.changed(cx) {
                continue;
            }
            field
                .typed
                .input
                .update(cx, |input, cx| input.set_text(&held, cx));
            field.typed.saved = held;
        }
        let allowed = match &shown {
            Some((_, Ok(entry))) => entry.allow.patterns().join(" "),
            _ => String::new(),
        };
        if anew || !self.allow.changed(cx) {
            self.allow
                .input
                .update(cx, |input, cx| input.set_text(&allowed, cx));
            self.allow.saved = allowed;
        }
        if anew {
            self.pasted.update(cx, |input, cx| input.set_text("", cx));
        }
        self.filled = name;
    }

    /// Changes the server listed as `name` as `change` says, and shows
    /// `mcp.json` as it then is, or says why it stays as it was.
    fn apply(&mut self, name: &str, change: Change, cx: &mut Context<Self>) -> bool {
        let kept = Listing::read()
            .map_err(|error| format!("{error:#}"))
            .and_then(|mut listing| {
                listing
                    .change(name, change)
                    .map_err(|why| why.to_string())?;
                listing.keep().map_err(|error| {
                    tracing::error!("mcp.json is not kept: {error:#}");
                    format!("Cox cannot keep it: {error:#}")
                })?;
                Ok(listing)
            });
        match kept {
            Ok(listing) => {
                self.told = None;
                self.unreadable = None;
                self.take(listing, false, cx);
                true
            }
            Err(why) => {
                self.told = Some((why, FAILED));
                cx.notify();
                false
            }
        }
    }

    /// Keeps the patterns the input of `Allow` holds, when they are not
    /// those kept.
    fn keep_allow(&mut self, cx: &mut Context<Self>) {
        let Some((name, Ok(_))) = self.shown() else {
            return;
        };
        if !self.allow.changed(cx) {
            return;
        }
        let typed = self.allow.text(cx);
        let patterns = typed.split_whitespace().map(str::to_owned).collect();
        self.allow.kept(cx);
        if !self.apply(&name, Change::Allow(patterns), cx) {
            self.allow.saved = String::new();
        }
    }

    /// Keeps what the input of `key` holds, when it is not kept, as when
    /// the keyboard leaves it.
    fn keep_typed(&mut self, key: Key, cx: &mut Context<Self>) {
        let changed = |field: &Field| field.key == key && field.typed.changed(cx);
        if self.fields.iter().any(changed) {
            self.save(key, cx);
        }
    }

    /// Keeps what every input of the detail holds that is not kept.
    fn keep_inputs(&mut self, cx: &mut Context<Self>) {
        self.keep_allow(cx);
        for key in KEYS {
            self.keep_typed(key, cx);
        }
    }

    /// Keeps what the screen holds that is not kept yet, as it closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_inputs(cx);
        let [name, what] = &self.adding;
        let whole = |input: &Entity<LineInput>| !input.read(cx).text().trim().is_empty();
        if whole(name) && whole(what) {
            self.add(cx);
        }
    }

    /// Keeps what the input of `key` holds as that key of the server
    /// shown; emptied, the key goes from its entry. A secret typed is
    /// cleared from its input as it is kept, and an empty input leaves
    /// the one kept.
    fn save(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some((name, _)) = self.shown() else {
            return;
        };
        let Some(at) = self.fields.iter().position(|field| field.key == key) else {
            return;
        };
        let typed = self.fields[at].typed.text(cx);
        let secret = key == Key::ClientSecret;
        if secret && typed.is_empty() {
            return;
        }
        self.fields[at].typed.kept(cx);
        let kept = self.apply(&name, Change::Set(key, typed), cx);
        if !kept {
            self.fields[at].typed.saved = String::new();
        } else if secret {
            let field = &mut self.fields[at];
            field
                .typed
                .input
                .update(cx, |input, cx| input.set_text("", cx));
            field.typed.saved = String::new();
        }
    }

    /// Asks coxd what `offer` says of the server listed as `name`. A
    /// server Cox knows that `mcp.json` does not list is listed first,
    /// turned off: connecting it hands it to no agent.
    fn ask(&mut self, name: &str, offer: Offer, cx: &mut Context<Self>) {
        self.keep_inputs(cx);
        let server = name.to_owned();
        let ask = match offer {
            Offer::Connect | Offer::Reconnect => {
                if !self.listed.lists(name) && !self.apply(name, Change::Enable(false), cx) {
                    return;
                }
                self.asked = Some(server.clone());
                Ask::Connect { server }
            }
            Offer::Cancel => {
                self.asked = None;
                Ask::Cancel { server }
            }
            Offer::Disconnect => Ask::Disconnect { server },
        };
        self.told = None;
        cx.emit(Asked(ask));
        cx.notify();
    }

    /// Finishes the authorization of the server shown with the address
    /// the human pasted, if it reads as one a provider sends a browser
    /// back to.
    fn finish(&mut self, cx: &mut Context<Self>) {
        let Some((server, _)) = self.shown() else {
            return;
        };
        let redirected = self.pasted.read(cx).text().trim().to_owned();
        if let Err(why) = reads_as_redirected(&redirected) {
            self.told = Some((why, FAILED));
            return cx.notify();
        }
        self.pasted.update(cx, |input, cx| input.set_text("", cx));
        self.told = None;
        cx.emit(Asked(Ask::Finish { server, redirected }));
        cx.notify();
    }

    /// Empties the fields of the server to add.
    fn empty_adding(&self, cx: &mut Context<Self>) {
        for input in &self.adding {
            input.update(cx, |input, cx| input.set_text("", cx));
        }
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(why) = &self.unreadable {
            lines.push(format!("MCP servers: {why}"));
        }
        let items = self.items();
        lines.extend(self.registry.described(&items, cx));
        match self.shown() {
            Some((name, Ok(entry))) => {
                let chats: Vec<&str> = Chats::EACH
                    .into_iter()
                    .filter(|chip| chip.chosen(entry.chats))
                    .map(Chats::label)
                    .collect();
                lines.push(format!("MCP server chats: {}", chats.join(", ")));
                lines.push(format!("MCP server allow: {:?}", self.allow.text(cx)));
                match &entry.kind {
                    Kind::Remote(remote) => {
                        lines.push(self.described_auth(&name, &entry, &remote.client));
                    }
                    Kind::Stdio(Stdio {
                        binary: Some(_), ..
                    }) => lines.push("MCP server binary: chosen [Use first found]".to_owned()),
                    Kind::Stdio(_) => {}
                }
                lines.extend(self.described_overrides(&name, cx));
            }
            Some((name, Err(flaw))) => {
                lines.push(format!("MCP server not read: {flaw}"));
                lines.extend(self.described_overrides(&name, cx));
            }
            None => {}
        }
        if let Some((told, _)) = &self.told {
            lines.push(format!("MCP server told: {told}"));
        }
        lines
    }

    /// How the authorization of the remote server listed as `name`
    /// stands, and what it offers, in a line.
    fn described_auth(&self, name: &str, entry: &Entry, client: &Client) -> String {
        let told = self.told_of(name);
        let stands = stands(entry, client, told);
        let mut line = format!("MCP server auth: {}", stands.word);
        if let Some(Standing::Awaiting {
            authorize,
            redirect,
            listening,
        }) = told.map(|told| &told.standing)
        {
            let comes = if *listening { "heard" } else { "pasted" };
            let authorize = without_query(authorize);
            let _ = write!(line, ", at {authorize}, back to {redirect}, {comes}");
        }
        if let Some(why) = &stands.line {
            let _ = write!(line, " — {why}");
        }
        let offers: Vec<&str> = stands.offers.iter().map(|offer| offer.label()).collect();
        if !offers.is_empty() {
            let _ = write!(line, " [{}]", offers.join(", "));
        }
        line
    }

    /// What `Override` holds of the server listed as `name`, a line for
    /// each key the entry writes, and, while it is unfolded, for each it
    /// does not: never a secret, a variable's value, or the address of a
    /// server Cox knows.
    fn described_overrides(&self, name: &str, cx: &App) -> Vec<String> {
        let mut lines = Vec::new();
        for written in self.listed.fields(name) {
            let Some(field) = self.fields.iter().find(|field| field.key == written.key) else {
                continue;
            };
            let key = slug(field.key);
            let typed = field.typed.text(cx);
            let said = match (field.key, &written.written) {
                (Key::ClientSecret, Written::Nothing) if typed.is_empty() => None,
                (Key::ClientSecret, Written::Nothing) => Some("typed, not kept".to_owned()),
                (Key::ClientSecret, _) => Some("kept, not shown".to_owned()),
                (Key::Env, _) if !typed.is_empty() => Some(variables(&typed)),
                (_, _) if !typed.is_empty() => Some(format!("{typed:?}")),
                (..) => None,
            };
            match said {
                Some(said) => lines.push(format!("MCP server override {key}: {said}")),
                None if self.registry.overriding() => {
                    lines.push(format!("MCP server override {key}: empty"));
                }
                None => {}
            }
        }
        lines
    }

    /// The list of the servers, for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let items = self.items();
        self.registry.list(&items, window, cx)
    }

    /// The head of the detail of `item`: its name over its faint line,
    /// then `Remove` where `removes`.
    fn render_head(item: &Item, removes: bool, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let name = item.key.clone();
        let remove = removes.then(|| {
            registry::small("mcp-remove".into(), "Remove", ButtonKind::Quiet).on_hint_click(
                cx.listener(move |section, _, _, cx| {
                    section.apply(&name, Change::Remove, cx);
                }),
            )
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(Registry::head(item, words)))
            .children(remove)
    }

    /// The chips that say which chats get the server listed as `name`,
    /// `seats` now.
    fn render_chats(name: &str, seats: Seats, cx: &mut Context<Self>) -> Div {
        let chips = Chats::EACH.map(|chats| {
            let name = name.to_owned();
            chip(
                chats.selector().to_owned(),
                chats.label().to_owned(),
                chats.chosen(seats),
            )
            .on_hint_click(cx.listener(move |section, _, _, cx| {
                section.apply(&name, Change::Chats(chats.clicked(seats)), cx);
            }))
        });
        div().flex().flex_wrap().gap_2().children(chips)
    }

    /// How the authorization of the remote server of `entry` stands,
    /// and what the human can ask of it.
    fn render_auth(
        &self,
        entry: &Entry,
        client: &Client,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = entry.name.as_str();
        let stands = stands(entry, client, self.told_of(name));
        let offers = stands.offers.iter().map(|&offer| {
            let name = name.to_owned();
            registry::small(offer.selector().into(), offer.label(), offer.kind())
                .on_hint_click(cx.listener(move |section, _, _, cx| section.ask(&name, offer, cx)))
        });
        // The browser opened as coxd said where: this opens it again, for
        // one that was closed, or never came.
        let awaited = match self.told_of(name).map(|told| &told.standing) {
            Some(Standing::Awaiting { authorize, .. }) => Some(authorize.clone()),
            _ => None,
        };
        let open = awaited.map(|authorize| {
            registry::small("mcp-open".into(), "Open browser", ButtonKind::Plain)
                .on_hint_click(cx.listener(move |_, _, _, cx| cx.open_url(&authorize)))
        });
        let line = div()
            .flex()
            .items_center()
            .gap_2()
            .child(form::pill(stands.tone, stands.word).debug_selector(|| "mcp-pill".to_owned()))
            .child(div().flex_1())
            .children(open)
            .children(offers);
        let color = match stands.tone {
            Tone::Failed => FAILED,
            Tone::Asks => ASKING,
            Tone::Plain | Tone::Well | Tone::Off => FAINT,
        };
        let said = stands.line.as_ref().map(|said| {
            words
                .note(said, color)
                .debug_selector(|| "mcp-auth-line".to_owned())
        });
        let pasted = stands.pastes.then(|| {
            let focused = self.pasted.focus_handle(cx).is_focused(window);
            form::framed(&self.pasted, focused).debug_selector(|| "mcp-pasted".to_owned())
        });
        registry::section()
            .child(words.heading("AUTH"))
            .child(line)
            .children(said)
            .children(pasted)
    }

    /// What `Override` holds of the server listed as `name`, while it is
    /// unfolded: what its entry writes by hand of how it is reached.
    fn render_override(&self, name: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let mut rows = form::rows();
        for written in self.listed.fields(name) {
            let Some(field) = self.fields.iter().find(|field| field.key == written.key) else {
                continue;
            };
            let key = field.key;
            let focused = field.typed.input.focus_handle(cx).is_focused(window);
            let input = form::framed(&field.typed.input, focused)
                .debug_selector(move || format!("mcp-override-{}", slug(key)));
            rows = rows.child(form::row(label(key), input));
        }
        rows
    }

    /// The fold of `Override` of the server listed as `name`, and what
    /// is under it while it is unfolded.
    fn render_fold(&self, name: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let fields = self.listed.fields(name);
        let set = (fields.iter()).any(|field| field.written != Written::Nothing);
        let fold = self.registry.fold(set, cx);
        let over = self
            .registry
            .overriding()
            .then(|| self.render_override(name, window, cx));
        registry::section().child(fold).children(over)
    }

    /// The detail of `item`, the server `mcp.json` reads as `entry`.
    fn render_server(
        &self,
        item: &Item,
        entry: &Result<Entry, Flaw>,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let detail = div().flex().flex_col().gap(gpui::px(22.));
        let name = item.key.as_str();
        let entry = match entry {
            Ok(entry) => entry,
            Err(flaw) => {
                let why = format!("mcp.json: {flaw}");
                return detail
                    .child(Self::render_head(item, true, words, cx))
                    .child(
                        words
                            .note(&why, FAILED)
                            .debug_selector(|| "mcp-flaw".to_owned()),
                    )
                    .child(self.render_fold(name, window, cx));
            }
        };
        let removes = self.listed.lists(name) && !matches!(entry.reach, Reach::Catalog(_));
        let head = Self::render_head(item, removes, words, cx);
        let focused = self.allow.input.focus_handle(cx).is_focused(window);
        let allow =
            form::framed(&self.allow.input, focused).debug_selector(|| "mcp-allow".to_owned());
        let rest = [
            form::row("Chats", Self::render_chats(name, entry.chats, cx)).into_any_element(),
            form::row("Allow", allow).into_any_element(),
        ];
        let settings = self.registry.settings(item, words, rest, cx);
        let reached = match &entry.kind {
            Kind::Remote(remote) => self.render_auth(entry, &remote.client, words, window, cx),
            Kind::Stdio(stdio) => {
                // The one way back from a choice: the others make one.
                let first = stdio.binary.is_some().then(|| {
                    let name = name.to_owned();
                    let first = registry::small(
                        "mcp-first-found".into(),
                        "Use first found",
                        ButtonKind::Plain,
                    )
                    .on_hint_click(cx.listener(move |section, _, _, cx| {
                        section.apply(&name, Change::Binary(None), cx);
                    }));
                    div().flex().child(first)
                });
                self.registry
                    .programs(name, "BINARY", words, cx)
                    .children(first)
            }
        };
        detail
            .child(head)
            .child(settings)
            .child(reached)
            .child(self.render_fold(name, window, cx))
    }

    /// The fields of a server to add.
    fn render_adding(&self, words: &mut Part, window: &Window, cx: &mut Context<Self>) -> Div {
        let [name, what] = &self.adding;
        let fields = [
            ("Name", "mcp-custom-name", name),
            ("URL or command", "mcp-custom-what", what),
        ];
        let told = self.told.as_ref().map(|(told, _)| told.as_str());
        self.registry
            .custom("Custom server", &fields, told, words, window, cx)
    }
}

impl Registered for McpSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_inputs(cx);
        if selection == Selection::Custom {
            window.focus(&self.adding[0].focus_handle(cx));
        } else {
            // `Cancel` leaves nothing for the closing screen to add.
            self.empty_adding(cx);
        }
        self.registry.select(selection);
        self.told = None;
        self.fill(true, cx);
        cx.notify();
    }

    fn switch(&mut self, key: &str, on: bool, cx: &mut Context<Self>) {
        // Off is what a server Cox knows is while nothing lists it.
        if on || self.listed.lists(key) {
            self.apply(key, Change::Enable(on), cx);
        }
    }

    fn choose(&mut self, key: &str, choice: Choice, cx: &mut Context<Self>) {
        if let Choice::At(path) = choice {
            self.apply(key, Change::Binary(Some(path)), cx);
        }
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.look_at(true, cx);
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let text = |input: &Entity<LineInput>| input.read(cx).text().trim().to_owned();
        let [name, what] = &self.adding;
        let (name, what) = (text(name), text(what));
        if self.apply(&name, Change::Add { what }, cx) {
            self.empty_adding(cx);
            self.registry.select(Selection::Item(name));
            self.fill(true, cx);
        }
    }
}

impl Render for McpSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let items = self.items();
        let selection = self.registry.selection(&items);
        // The words are numbered as they are written, so the lines over
        // the detail go first.
        let unreadable = self.unreadable.as_ref().map(|why| {
            words
                .note(why, FAILED)
                .debug_selector(|| "mcp-unreadable".to_owned())
        });
        let told = (selection != Some(Selection::Custom))
            .then_some(self.told.as_ref())
            .flatten()
            .map(|(told, color)| {
                words
                    .note(told, *color)
                    .debug_selector(|| "mcp-told".to_owned())
            });
        let detail = match (selection, self.registry.selected(&items)) {
            (Some(Selection::Custom), _) => self.render_adding(&mut words, window, cx),
            (_, Some(item)) => match self.shown() {
                Some((_, entry)) => self.render_server(item, &entry, &mut words, window, cx),
                None => div(),
            },
            _ => div(),
        };
        form::rows()
            .children(unreadable)
            .children(told)
            .child(detail)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(standing: Standing) -> coxd::programs::mcp::Row {
        coxd::programs::mcp::Row {
            name: "server".to_owned(),
            standing,
            sessions: 0,
            unopened: None,
        }
    }

    /// How a server of the human's own stands once coxd tells `standing`
    /// of it.
    fn stood(standing: Standing) -> Stands {
        let entry = Entry::parse("server", &json!({ "url": "https://example.com/mcp" })).unwrap();
        stands(&entry, &Client::Registers, Some(&told(standing)))
    }

    #[test]
    fn each_standing_says_its_word_and_offers_what_the_human_can_ask_of_it() {
        let awaiting = |listening| Standing::Awaiting {
            authorize: "https://provider.example/authorize?state=s".to_owned(),
            redirect: listing::REDIRECT.to_owned(),
            listening,
        };
        let said = |standing| {
            let stands = stood(standing);
            (stands.word, stands.offers, stands.pastes)
        };
        let connect = &[Offer::Connect][..];

        assert_eq!(said(Standing::Open), ("No token", connect, false));
        assert_eq!(
            said(Standing::Unconnected { why: None }),
            ("Not connected", connect, false)
        );
        assert_eq!(
            said(Standing::Expired {
                why: "revoked".to_owned()
            }),
            ("Token expired", connect, false)
        );
        assert_eq!(
            said(Standing::NeedsClient { refused: None }),
            ("Needs client ID", connect, false)
        );
        assert_eq!(
            said(awaiting(true)),
            ("Waiting", &[Offer::Cancel][..], false)
        );
        assert_eq!(
            said(awaiting(false)),
            ("Waiting", &[Offer::Cancel][..], true)
        );
        assert_eq!(
            said(Standing::Exchanging),
            ("Connecting", &[Offer::Cancel][..], false)
        );
        assert_eq!(
            said(Standing::Connected {
                expires: None,
                scopes: Vec::new(),
                failed: None,
            }),
            (
                "Connected",
                &[Offer::Reconnect, Offer::Disconnect][..],
                false
            )
        );
        assert_eq!(
            said(Standing::Flawed("no relay".to_owned())),
            ("Failed", &[][..], false)
        );
    }

    #[test]
    fn a_line_is_said_only_when_the_human_must_act_or_something_failed() {
        let line = |standing| stood(standing).line;

        assert_eq!(line(Standing::Open), None);
        assert_eq!(line(Standing::Unconnected { why: None }), None);
        assert_eq!(line(Standing::Exchanging), None);
        let connected = |failed: Option<&str>| Standing::Connected {
            expires: Some(1),
            scopes: vec!["read".to_owned()],
            failed: failed.map(str::to_owned),
        };
        assert_eq!(line(connected(None)), None);
        assert_eq!(line(connected(Some("denied"))), Some("denied".to_owned()));
        let refused = Standing::Unconnected {
            why: Some("refused".to_owned()),
        };
        assert_eq!(line(refused), Some("refused".to_owned()));
        let needs = line(Standing::NeedsClient { refused: None }).unwrap();
        assert!(needs.contains("client ID"), "{needs}");

        // Why a session could not be opened is said however it stands.
        let entry = Entry::parse("server", &json!({ "url": "https://example.com/mcp" })).unwrap();
        let unopened = coxd::programs::mcp::Row {
            unopened: Some("not enabled".to_owned()),
            ..told(connected(None))
        };
        let stands = stands(&entry, &Client::Registers, Some(&unopened));
        assert_eq!(stands.line, Some("not enabled".to_owned()));
        assert_eq!(stands.tone, Tone::Failed);
    }

    #[test]
    fn a_server_whose_provider_registers_no_client_says_so_before_it_is_asked() {
        let slack = Entry::parse("slack", &json!({ "off": true })).unwrap();
        let Kind::Remote(remote) = &slack.kind else {
            panic!("slack is remote");
        };
        assert_eq!(stands(&slack, &remote.client, None).word, "Needs client ID");

        let with_client = json!({ "oauth": { "client_id": "1.2" } });
        let slack = Entry::parse("slack", &with_client).unwrap();
        let Kind::Remote(remote) = &slack.kind else {
            panic!("slack is remote");
        };
        assert_eq!(stands(&slack, &remote.client, None).word, "Not connected");

        let notion = Entry::parse("notion", &json!({})).unwrap();
        let Kind::Remote(remote) = &notion.kind else {
            panic!("notion is remote");
        };
        assert_eq!(stands(&notion, &remote.client, None).word, "Not connected");
    }

    #[test]
    fn the_chips_turn_the_seats_and_never_leave_no_chat() {
        let only = |project, home, standing| Seats {
            project,
            home,
            standing,
        };

        assert_eq!(
            Chats::Home.clicked(Seats::ALL),
            only(false, true, false),
            "from all, a seat's chip starts from none"
        );
        assert_eq!(
            Chats::Project.clicked(only(false, true, false)),
            only(true, true, false)
        );
        assert_eq!(
            Chats::Home.clicked(only(false, true, false)),
            only(false, true, false),
            "the last seat stays"
        );
        assert_eq!(Chats::All.clicked(only(false, true, false)), Seats::ALL);
        assert!(Chats::All.chosen(Seats::ALL));
        assert!(!Chats::Home.chosen(Seats::ALL));
        assert!(Chats::Home.chosen(only(false, true, false)));
    }

    #[test]
    fn what_the_section_tells_of_itself_holds_no_query_and_no_value() {
        assert_eq!(
            without_query("https://provider.example/authorize?client_id=c&state=s"),
            "https://provider.example/authorize"
        );
        assert_eq!(variables("TOKEN=t0ps3cret OTHER=x=y"), "sets TOKEN OTHER");
        assert_eq!(variables("AUTH='Bearer s3cret' B=\"x y\""), "sets AUTH B");
        for unread in ["AUTH='Bearer s3cret", "s3cret", "=s3cret"] {
            assert_eq!(variables(unread), "not read");
        }
    }
}
