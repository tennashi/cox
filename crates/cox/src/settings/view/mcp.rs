//! The MCP servers on the settings screen: those the human lists in
//! `mcp.json` (see [`coxd::mcp::listing`]), which every chat's agent is
//! handed alike, a row each. A remote server's row has its address, the
//! client Cox is to its provider, where the provider sends the browser
//! back, and the scopes to ask for; a program's has its command on one
//! line, as a shell takes it (see [`coxd::agents::line`]), and its
//! environment as `NAME=value` words. Both say which chats get it, and
//! which of its tools their agents call without asking, as patterns of
//! the tools' names (see [`listing::Allowed`]). Enter
//! keeps a row, as the keyboard leaving it does once it has a name and an
//! address or a command; × takes it out of the list, and "Add server"
//! adds one of either kind.
//!
//! How a server stands coxd tells (see [`coxd::mcp::Row`]), and the row
//! says it, with what the human can ask of it now (see [`stands`]):
//! Connect opens the provider's page in their browser, and while the
//! provider is waited for, the row takes the address the browser ended
//! at, pasted, for when the browser could not reach Cox.
//!
//! A client's secret is never shown: the row says one is kept, and what
//! the human types in its place is cleared as it is kept. Neither it nor
//! a program's environment is in what [`McpSection::described`] says.
//!
//! The file stays what Cox goes by: what the section keeps it writes to
//! it at once, leaving what else it holds, and it reads it again as it
//! changes (see [`McpSection::reread`]).

use std::fmt::Write as _;

use gpui::{
    App, Context, Entity, EventEmitter, Focusable, SharedString, Subscription, Window, div,
    prelude::*, px, rgb,
};
use serde_json::{Map, Value, json};

use super::chip;
use super::form::{self, Tone};
use super::words::{Part, Words};
use crate::ui::button::{INPUT_HEIGHT, Kind as Look, button};
use crate::ui::icons::{Icon, icon};
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use coxd::agents::line;
use coxd::mcp::listing::{self, Client, Entry, Kind, Listing, Seats};
use coxd::mcp::{Ask, Standing, reads_as_redirected};
use coxd::theme::{ACCENT, ASKING, BORDER, DIM, FAILED, FAINT, FOREGROUND, HOVER, LINK};

/// The human asked this of an MCP server, for coxd to do.
pub struct Asked(pub Ask);

/// The MCP servers `mcp.json` lists, as rows to change.
pub struct McpSection {
    rows: Vec<Row>,
    /// What `mcp.json` held as the rows were made or last kept, to tell a
    /// change of the human's to the file from Cox's own.
    listed: Option<Listing>,
    /// Why `mcp.json` cannot be read, when it cannot.
    unreadable: Option<String>,
    /// How every server stands, as coxd last told it.
    stands: Vec<coxd::mcp::Row>,
    /// Whether the list of the kinds of server to add is open.
    adding: bool,
    /// What tells the next row from the others.
    next_key: u64,
    words: Words,
}

/// One thing a row's server is told by, which the human types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Url,
    ClientId,
    Secret,
    Redirect,
    Scopes,
    Command,
    Env,
    Allow,
}

impl Field {
    /// What a remote server is told by, down its row.
    const REMOTE: [Self; 6] = [
        Self::Url,
        Self::ClientId,
        Self::Secret,
        Self::Redirect,
        Self::Scopes,
        Self::Allow,
    ];

    /// What a program is told by, down its row.
    const STDIO: [Self; 3] = [Self::Command, Self::Env, Self::Allow];

    /// What the row calls it, beside its input.
    fn label(self) -> &'static str {
        match self {
            Self::Url => "URL",
            Self::ClientId => "Client ID",
            Self::Secret => "Client secret",
            Self::Redirect => "Redirect URL",
            Self::Scopes => "Scopes",
            Self::Command => "Command",
            Self::Env => "Env",
            Self::Allow => "Allow",
        }
    }

    /// What its input shows while it is empty.
    fn placeholder(self) -> &'static str {
        match self {
            Self::Url => "https://mcp.example.com/mcp",
            Self::ClientId => "The client you registered with the provider",
            Self::Secret => NO_SECRET,
            Self::Redirect => listing::REDIRECT,
            Self::Scopes => "Those the server offers",
            Self::Command => "program arguments…",
            Self::Env => "NAME=value",
            Self::Allow => "read_* search_*",
        }
    }

    /// What a test finds its input by, with the row's key after it.
    fn selector(self) -> &'static str {
        match self {
            Self::Url => "mcp-url",
            Self::ClientId => "mcp-client-id",
            Self::Secret => "mcp-secret",
            Self::Redirect => "mcp-redirect",
            Self::Scopes => "mcp-scopes",
            Self::Command => "mcp-command",
            Self::Env => "mcp-env",
            Self::Allow => "mcp-allow",
        }
    }
}

/// What the secret's input shows, empty, while no secret is kept.
const NO_SECRET: &str = "Only if the client has one";
/// What it shows while one is kept, in place of the secret.
const SECRET_KEPT: &str = "•••••••• kept: type another to replace it";
/// What it shows once the human asked to forget the one kept.
const SECRET_FORGOTTEN: &str = "Forgotten as the row is kept";

/// What a row is of: the two kinds of server, or an entry of `mcp.json`
/// Cox cannot tell the kind of.
enum Form {
    /// A remote server.
    Remote {
        secret: SecretKept,
        /// Where the human pastes the address their browser ended at.
        pasted: Entity<LineInput>,
        /// Whether the human asked here to connect it, and their browser
        /// is still to open the provider's page.
        asked: bool,
    },
    /// A program the agents run.
    Stdio,
    /// An entry that cannot be told, and why: it is shown to take out, or
    /// to mend in the file.
    Untold(String),
}

/// What `mcp.json` keeps of a client's secret, as the row says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SecretKept {
    No,
    Yes,
    /// One is kept, which the human asked to forget: it goes as the row
    /// is kept.
    ToForget,
}

impl SecretKept {
    fn placeholder(self) -> &'static str {
        match self {
            Self::No => NO_SECRET,
            Self::Yes => SECRET_KEPT,
            Self::ToForget => SECRET_FORGOTTEN,
        }
    }
}

/// What a row's inputs hold, but the secret: what is compared to tell
/// whether the row holds what is not kept.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Typed {
    name: String,
    /// Each field's text, in the order of the row's inputs, the
    /// secret's always empty.
    texts: Vec<String>,
    chats: Seats,
}

impl Typed {
    /// What the inputs of the row of `entry` hold when they hold what
    /// `mcp.json` says.
    fn of(entry: &Entry) -> Self {
        let mut texts = match &entry.kind {
            Kind::Remote(remote) => {
                let id = match &remote.client {
                    Client::Given { id, .. } => id.clone(),
                    Client::Registers => String::new(),
                };
                let redirect = remote.redirect.url().as_str();
                let shared = url::Url::parse(listing::REDIRECT)
                    .is_ok_and(|shared| shared.as_str() == redirect);
                vec![
                    remote.url.to_string(),
                    id,
                    String::new(),
                    if shared {
                        String::new()
                    } else {
                        redirect.to_owned()
                    },
                    remote.scopes.as_deref().unwrap_or_default().join(" "),
                ]
            }
            Kind::Stdio(stdio) => {
                let command: Vec<String> = std::iter::once(stdio.command.clone())
                    .chain(stdio.args.iter().cloned())
                    .collect();
                let env: Vec<String> = stdio
                    .env
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect();
                vec![line::joined(&command), line::joined(&env)]
            }
        };
        texts.push(entry.allow.patterns().join(" "));
        Self {
            name: entry.name.as_str().to_owned(),
            texts,
            chats: entry.chats,
        }
    }

    /// An empty row.
    fn empty(fields: &[Field]) -> Self {
        Self {
            name: String::new(),
            texts: vec![String::new(); fields.len()],
            chats: Seats::ALL,
        }
    }
}

/// A server `mcp.json` lists, or one the human adds, not kept yet.
struct Row {
    key: u64,
    /// Its name as `mcp.json` keeps it, if it keeps it.
    kept: Option<String>,
    form: Form,
    name: Entity<LineInput>,
    /// The input of each field of its kind, down the row.
    inputs: Vec<(Field, Entity<LineInput>)>,
    /// Which chats get it, as the chips say.
    chats: Seats,
    /// What the inputs and the chips hold when they hold what is kept.
    saved: Typed,
    /// What the line under the row says of what the human did, and in
    /// which color.
    told: Option<(String, u32)>,
    _subscriptions: Vec<Subscription>,
}

impl Row {
    /// What the inputs and the chips hold.
    fn typed(&self, cx: &App) -> Typed {
        Typed {
            name: self.name.read(cx).text().trim().to_owned(),
            texts: self
                .inputs
                .iter()
                .map(|(field, input)| match field {
                    Field::Secret => String::new(),
                    _ => input.read(cx).text().trim().to_owned(),
                })
                .collect(),
            chats: self.chats,
        }
    }

    /// The secret the human typed, if they typed one.
    fn secret_typed(&self, cx: &App) -> Option<String> {
        let (_, input) = self
            .inputs
            .iter()
            .find(|(field, _)| *field == Field::Secret)?;
        let typed = input.read(cx).text().trim();
        (!typed.is_empty()).then(|| typed.to_owned())
    }

    /// Whether the row holds what is not kept.
    fn changed(&self, cx: &App) -> bool {
        let secret = matches!(
            self.form,
            Form::Remote {
                secret: SecretKept::ToForget,
                ..
            }
        ) || self.secret_typed(cx).is_some();
        match self.form {
            Form::Untold(_) => false,
            _ => self.kept.is_none() || secret || self.typed(cx) != self.saved,
        }
    }

    /// Whether the row has what a server cannot be kept without: a name,
    /// and an address or a command, the first of its fields.
    fn whole(&self, cx: &App) -> bool {
        let typed = self.typed(cx);
        !typed.name.is_empty() && typed.texts.first().is_some_and(|first| !first.is_empty())
    }

    /// Whether it is a row of the kind of server `kind` is.
    fn is_of(&self, kind: &Kind) -> bool {
        matches!(
            (&self.form, kind),
            (Form::Remote { .. }, Kind::Remote(_)) | (Form::Stdio, Kind::Stdio(_))
        )
    }

    /// Takes in what `mcp.json` says of its server now: inputs that hold
    /// what was kept show what is kept now, and those the human changed
    /// keep what they hold.
    fn take(&mut self, entry: &Entry, cx: &mut App) {
        let follows = !self.changed(cx);
        let saved = Typed::of(entry);
        if follows {
            set_text(&self.name, &saved.name, cx);
            for ((_, input), text) in self.inputs.iter().zip(&saved.texts) {
                set_text(input, text, cx);
            }
            self.chats = saved.chats;
        }
        self.saved = saved;
        let has = matches!(
            &entry.kind,
            Kind::Remote(listing::Remote {
                client: Client::Given {
                    secret: Some(_),
                    ..
                },
                ..
            })
        );
        if let Form::Remote { secret, .. } = &mut self.form {
            *secret = match (*secret, has) {
                (SecretKept::ToForget, true) => SecretKept::ToForget,
                (_, true) => SecretKept::Yes,
                (_, false) => SecretKept::No,
            };
        }
        self.show_secret(cx);
    }

    /// Has the secret's input say, empty, what is kept of the secret.
    fn show_secret(&self, cx: &mut App) {
        let Form::Remote { secret, .. } = &self.form else {
            return;
        };
        let placeholder = secret.placeholder();
        for (field, input) in &self.inputs {
            if *field == Field::Secret {
                input.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
            }
        }
    }
}

/// Has `input` hold `text`, unless it does.
fn set_text(input: &Entity<LineInput>, text: &str, cx: &mut App) {
    if input.read(cx).text() != text {
        input.update(cx, |input, cx| input.set_text(text, cx));
    }
}

/// What a row says of how its server stands, and what it offers the
/// human to ask of it.
#[derive(Debug, PartialEq, Eq)]
struct Stands {
    /// How it stands, in a word or two, for the row's pill; none for a
    /// program, which the row calls one already.
    pill: Option<&'static str>,
    /// How it stands, in full: the row shows it under the pill only
    /// while it asks the human or says what failed, and `cox --inspect
    /// state` tells it always.
    words: String,
    color: u32,
    offers: &'static [Offer],
    /// What the row says over the field the human pastes the address
    /// their browser ended at into, while it shows one.
    paste: Option<&'static str>,
}

/// What the human can ask of a server from its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Connect,
    /// To connect a connected server anew, as for more scopes: its
    /// tokens stay until the new ones come.
    Reconnect,
    Cancel,
    Disconnect,
}

impl Offer {
    fn label(self) -> &'static str {
        match self {
            Self::Connect => "Connect",
            Self::Reconnect => "Connect again",
            Self::Cancel => "Cancel",
            Self::Disconnect => "Disconnect",
        }
    }

    /// What a test finds its button by, with the row's key after it.
    fn selector(self) -> &'static str {
        match self {
            Self::Connect => "mcp-connect",
            Self::Reconnect => "mcp-reconnect",
            Self::Cancel => "mcp-cancel",
            Self::Disconnect => "mcp-disconnect",
        }
    }

    fn look(self) -> Look {
        match self {
            Self::Connect => Look::Plain,
            Self::Reconnect | Self::Cancel | Self::Disconnect => Look::Quiet,
        }
    }

    /// What it asks coxd of the server named `server`.
    fn ask(self, server: String) -> Ask {
        match self {
            Self::Connect | Self::Reconnect => Ask::Connect { server },
            Self::Cancel => Ask::Cancel { server },
            Self::Disconnect => Ask::Disconnect { server },
        }
    }
}

/// What a row whose server stands as `standing` says, in which color, and
/// what it offers: every state the row shows is read off here.
fn stands(standing: &Standing) -> Stands {
    let pill = match standing {
        Standing::Flawed(_) => Some("Flawed"),
        Standing::Runs => None,
        Standing::Open => Some("No token"),
        Standing::Unconnected { .. } => Some("Not connected"),
        Standing::NeedsClient { .. } => Some("Needs client ID"),
        Standing::Awaiting { .. } => Some("Waiting"),
        Standing::Exchanging => Some("Connecting"),
        Standing::Connected { .. } => Some("Connected"),
    };
    let (words, color, offers, paste): (String, u32, &'static [Offer], Option<&'static str>) =
        match standing {
            Standing::Flawed(why) => (why.clone(), FAILED, &[], None),
            Standing::Runs => ("The agents run it themselves.".to_owned(), DIM, &[], None),
            Standing::Open => (
                "Relayed with no token so far: connect it if the server asks for one.".to_owned(),
                DIM,
                &[Offer::Connect],
                None,
            ),
            Standing::Unconnected { why: None } | Standing::NeedsClient { refused: None } => (
                "Not connected: the agents are told to ask you to connect it.".to_owned(),
                ASKING,
                &[Offer::Connect],
                None,
            ),
            Standing::Unconnected { why: Some(why) }
            | Standing::NeedsClient { refused: Some(why) } => (
                format!("Not connected: {why}"),
                FAILED,
                &[Offer::Connect],
                None,
            ),
            Standing::Awaiting {
                authorize,
                redirect,
                listening,
            } => (
                format!(
                    "Waiting for you to allow Cox in your browser. The provider sends the \
                     browser back to {redirect}: register it there as a redirect URL. If \
                     the browser did not open, open {authorize}"
                ),
                ASKING,
                &[Offer::Cancel],
                Some(if *listening {
                    "If the browser cannot reach Cox there, paste the address it ended at, \
                     and press Enter."
                } else {
                    "Cox does not listen there, so the only way is to paste the address \
                     the browser ended at, and press Enter."
                }),
            ),
            Standing::Exchanging => (
                "Getting the tokens…".to_owned(),
                DIM,
                &[Offer::Cancel],
                None,
            ),
            Standing::Connected {
                expires,
                scopes,
                failed,
            } => {
                let mut words = match expires {
                    Some(expires) => format!(
                        "Connected: the token runs out at {}, and Cox renews it before then.",
                        at(*expires)
                    ),
                    None => "Connected: the token does not run out.".to_owned(),
                };
                if !scopes.is_empty() {
                    words.push_str(" Scopes: ");
                    words.push_str(&scopes.join(", "));
                    words.push('.');
                }
                let color = match failed {
                    Some(why) => {
                        words.push_str(" Connecting it again failed, so these tokens stay: ");
                        words.push_str(why);
                        ASKING
                    }
                    None => ACCENT,
                };
                (words, color, &[Offer::Reconnect, Offer::Disconnect], None)
            }
        };
    Stands {
        pill,
        words,
        color,
        offers,
        paste,
    }
}

/// What the row of a server told as `told` says of it, and in which
/// color: how it stands, how many agents are connected to it, and why
/// its last session could not be opened, in the color of what failed
/// however the server stands.
fn says(told: &coxd::mcp::Row) -> (String, u32) {
    let shown = stands(&told.standing);
    let mut said = shown.words;
    if told.sessions > 0 {
        let _ = write!(said, " Agents connected to it now: {}.", told.sessions);
    }
    match &told.unopened {
        Some(why) => {
            said.push_str(&unopened(why));
            (said, FAILED)
        }
        None => (said, shown.color),
    }
}

/// What a row says, after how its server stands, of a session that could
/// not be opened for `why`.
fn unopened(why: &str) -> String {
    format!(" Its last session could not be opened: {why}")
}

/// `seconds` since the epoch as the day and the time of the human's
/// clock.
fn at(seconds: u64) -> String {
    i64::try_from(seconds)
        .ok()
        .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok())
        .map_or_else(
            || "a time Cox cannot tell".to_owned(),
            |time| {
                time.to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%m/%d %H:%M")
                    .to_string()
            },
        )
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

    /// What a test finds its chip by, with the row's key after it.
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

/// `seats` as `chats` of an entry of `mcp.json` says them.
fn chats_written(seats: Seats) -> Value {
    if seats == Seats::ALL {
        return json!("all");
    }
    let listed: Vec<&str> = [
        (seats.project, "project"),
        (seats.home, "home"),
        (seats.standing, "standing"),
    ]
    .into_iter()
    .filter_map(|(has, seat)| has.then_some(seat))
    .collect();
    json!(listed)
}

/// The entry of `mcp.json` a row of `fields` that holds `typed` says,
/// with `secret` as its client's when it has one.
///
/// # Errors
///
/// When what it holds is no server, in the human's words.
fn entry(fields: &[Field], typed: &Typed, secret: Option<&str>) -> Result<Entry, String> {
    let text = |field: Field| {
        fields
            .iter()
            .zip(&typed.texts)
            .find_map(|(of, text)| (*of == field).then_some(text.as_str()))
            .unwrap_or_default()
    };
    let mut said = Map::new();
    said.insert("chats".to_owned(), chats_written(typed.chats));
    let allow: Vec<&str> = text(Field::Allow)
        .split([' ', ','])
        .filter(|pattern| !pattern.is_empty())
        .collect();
    said.insert("allow".to_owned(), json!(allow));
    if fields.contains(&Field::Url) {
        let mut oauth = Map::new();
        for (key, field) in [
            ("client_id", Field::ClientId),
            ("redirect", Field::Redirect),
        ] {
            if !text(field).is_empty() {
                oauth.insert(key.to_owned(), json!(text(field)));
            }
        }
        if let Some(secret) = secret {
            oauth.insert("client_secret".to_owned(), json!(secret));
        }
        let scopes: Vec<&str> = text(Field::Scopes)
            .split([' ', ','])
            .filter(|scope| !scope.is_empty())
            .collect();
        if !scopes.is_empty() {
            oauth.insert("scopes".to_owned(), json!(scopes));
        }
        said.insert("url".to_owned(), json!(text(Field::Url)));
        said.insert("oauth".to_owned(), Value::Object(oauth));
    } else {
        let command = line::split(text(Field::Command))?;
        let Some((program, args)) = command.split_first() else {
            return Err("Give the program the agents run.".to_owned());
        };
        let mut env = Map::new();
        for word in line::split(text(Field::Env))? {
            let assigned = word.split_once('=').filter(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            let Some((name, value)) = assigned else {
                return Err(format!(
                    "{word} in the environment is not written NAME=value."
                ));
            };
            env.insert(name.to_owned(), json!(value));
        }
        said.insert("command".to_owned(), json!(program));
        said.insert("args".to_owned(), json!(args));
        said.insert("env".to_owned(), Value::Object(env));
    }
    Entry::parse(&typed.name, &Value::Object(said)).map_err(|flaw| flaw.0)
}

/// The secret `listing` keeps of the client of the server named `name`,
/// if it keeps one.
fn secret_kept(listing: &Listing, name: &str) -> Option<String> {
    let (_, entry) = listing
        .entries()
        .into_iter()
        .find(|(listed, _)| listed == name)?;
    match entry.ok()?.kind {
        Kind::Remote(listing::Remote {
            client:
                Client::Given {
                    secret: Some(secret),
                    ..
                },
            ..
        }) => Some(secret.expose().to_owned()),
        Kind::Remote(_) | Kind::Stdio(_) => None,
    }
}

impl McpSection {
    /// The section, with the servers `mcp.json` lists now, writing what
    /// it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let mut section = Self {
            rows: Vec::new(),
            listed: None,
            unreadable: None,
            stands: Vec::new(),
            adding: false,
            next_key: 0,
            words,
        };
        section.reread(cx);
        section
    }

    /// Reads `mcp.json` again, as it changed, and shows its servers as
    /// it has them when another program changed it, as when the human
    /// edits the file: a row the human changed and did not keep keeps
    /// what it holds, and a row being added stays.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        match Listing::read() {
            Ok(listing) => {
                self.unreadable = None;
                if self.listed.as_ref() != Some(&listing) {
                    self.fill(listing, cx);
                }
            }
            Err(error) => {
                self.unreadable = Some(format!("{error:#}"));
                self.rows.clear();
                self.listed = None;
            }
        }
        cx.notify();
    }

    /// Takes in how every server stands, as coxd tells it, and opens the
    /// provider's page in the human's browser for each server they asked
    /// here to connect, once coxd says where it is.
    pub fn stand(&mut self, stands: Vec<coxd::mcp::Row>, cx: &mut Context<Self>) {
        self.stands = stands;
        for row in &mut self.rows {
            let Form::Remote { asked, .. } = &mut row.form else {
                continue;
            };
            let standing = self
                .stands
                .iter()
                .find(|stands| Some(&stands.name) == row.kept.as_ref())
                .map(|stands| &stands.standing);
            if let (true, Some(Standing::Awaiting { authorize, .. })) = (*asked, standing) {
                *asked = false;
                cx.open_url(authorize);
            }
        }
        cx.notify();
    }

    /// Keeps each row that holds what is not kept, and all a server
    /// needs, as when the screen closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        let changed: Vec<u64> = self
            .rows
            .iter()
            .filter(|row| row.changed(cx) && row.whole(cx))
            .map(|row| row.key)
            .collect();
        for key in changed {
            self.save(key, cx);
        }
    }

    /// Shows the servers as `listing`, which `mcp.json` holds now, has
    /// them, in its order, each in the row it had when it had one of its
    /// kind, then the rows being added.
    fn fill(&mut self, listing: Listing, cx: &mut Context<Self>) {
        let mut before = std::mem::take(&mut self.rows);
        let mut rows = Vec::new();
        for (name, entry) in listing.entries() {
            let had = before
                .iter()
                .position(|row| row.kept.as_deref() == Some(&name))
                .map(|at| before.remove(at));
            rows.push(match (entry, had) {
                (Ok(entry), Some(mut row)) if row.is_of(&entry.kind) => {
                    row.take(&entry, cx);
                    row
                }
                (Ok(entry), had) => {
                    let fields: &[Field] = match entry.kind {
                        Kind::Remote(_) => &Field::REMOTE,
                        Kind::Stdio(_) => &Field::STDIO,
                    };
                    let mut row = self.row(Some(name), fields, cx);
                    row.take(&entry, cx);
                    row.told = had.and_then(|had| had.told);
                    row
                }
                (Err(flaw), _) => {
                    let mut row = self.row(Some(name), &[], cx);
                    row.form = Form::Untold(flaw.0);
                    row
                }
            });
        }
        rows.extend(before.into_iter().filter(|row| row.kept.is_none()));
        self.rows = rows;
        self.listed = Some(listing);
        cx.notify();
    }

    /// An empty row of a server told by `fields`, those of a remote
    /// server or of a program, kept as `kept` if it is.
    fn row(&mut self, kept: Option<String>, fields: &[Field], cx: &mut Context<Self>) -> Row {
        let key = self.next_key;
        self.next_key += 1;
        let line_input = |placeholder: &'static str, wraps: bool, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = if wraps {
                    LineInput::wrapping(cx)
                } else {
                    LineInput::new(cx)
                };
                input.set_placeholder(placeholder, cx);
                input
            })
        };
        let name = line_input("Name", false, cx);
        if let Some(kept) = &kept {
            name.update(cx, |input, cx| input.set_text(kept, cx));
        }
        let inputs: Vec<(Field, Entity<LineInput>)> = fields
            .iter()
            .map(|field| {
                let wraps = matches!(
                    field,
                    Field::Command | Field::Env | Field::Scopes | Field::Allow
                );
                (*field, line_input(field.placeholder(), wraps, cx))
            })
            .collect();
        let mut subscriptions = Vec::new();
        for input in std::iter::once(&name).chain(inputs.iter().map(|(_, input)| input)) {
            subscriptions.push(cx.subscribe(input, move |section, _, Submitted, cx| {
                section.save(key, cx);
            }));
            subscriptions.push(cx.subscribe(input, move |section, _, Blurred, cx| {
                section.keep_typed(key, cx);
            }));
        }
        let form = if fields.contains(&Field::Url) {
            let pasted = line_input("The address your browser ended at", true, cx);
            subscriptions.push(cx.subscribe(&pasted, move |section, _, Submitted, cx| {
                section.finish(key, cx);
            }));
            Form::Remote {
                secret: SecretKept::No,
                pasted,
                asked: false,
            }
        } else {
            Form::Stdio
        };
        let mut saved = Typed::empty(fields);
        saved.name = kept.clone().unwrap_or_default();
        Row {
            key,
            kept,
            form,
            name,
            inputs,
            chats: Seats::ALL,
            saved,
            told: None,
            _subscriptions: subscriptions,
        }
    }

    fn at(&mut self, key: u64) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.key == key)
    }

    /// Says `told` under the row of `key`, in `color`.
    fn tell(&mut self, key: u64, told: impl Into<String>, color: u32, cx: &mut Context<Self>) {
        if let Some(row) = self.at(key) {
            row.told = Some((told.into(), color));
        }
        cx.notify();
    }

    /// How coxd says the server of `row` stands, once it told of it.
    fn standing(&self, row: &Row) -> Option<&coxd::mcp::Row> {
        let kept = row.kept.as_ref()?;
        self.stands.iter().find(|stands| &stands.name == kept)
    }

    /// Keeps the row of `key` when it holds what is not kept, and all a
    /// server needs, as when the keyboard leaves one of its inputs: a
    /// row half written waits for the rest.
    fn keep_typed(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        if row.changed(cx) && row.whole(cx) {
            self.save(key, cx);
        }
    }

    /// Keeps the row of `key` in `mcp.json`, as its inputs and chips say.
    fn save(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        let forgets = match row.form {
            Form::Remote { secret, .. } => secret == SecretKept::ToForget,
            Form::Stdio => false,
            Form::Untold(_) => return,
        };
        let typed = row.typed(cx);
        if typed.name.is_empty() {
            return self.tell(key, "Name the server.", FAILED, cx);
        }
        let fields: Vec<Field> = row.inputs.iter().map(|(field, _)| *field).collect();
        let secret_typed = row.secret_typed(cx);
        let was = row.kept.clone();
        let kept = Listing::read().and_then(|mut listing| {
            let secret = secret_typed.or_else(|| {
                was.as_deref()
                    .filter(|_| !forgets)
                    .and_then(|was| secret_kept(&listing, was))
            });
            let entry = entry(&fields, &typed, secret.as_deref()).map_err(anyhow::Error::msg)?;
            listing.set(was.as_deref(), &entry)?;
            listing.keep()?;
            Ok(listing)
        });
        let listing = match kept {
            Ok(listing) => listing,
            Err(error) => return self.tell(key, format!("{error:#}"), FAILED, cx),
        };
        let name = typed.name.clone();
        if let Some(row) = self.at(key) {
            row.kept = Some(name.clone());
            // The row holds what is kept now, so it takes what the file
            // says, as the address written whole.
            row.saved = typed;
            if let Form::Remote { secret, .. } = &mut row.form {
                *secret = SecretKept::No;
            }
            for (field, input) in &row.inputs {
                if *field == Field::Secret {
                    input.update(cx, |input, cx| input.set_text("", cx));
                }
            }
            row.told = None;
        }
        self.fill(listing, cx);
    }

    /// Takes the server of the row of `key` out of `mcp.json`; a row
    /// being added goes.
    fn remove(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(at) = self.rows.iter().position(|row| row.key == key) else {
            return;
        };
        if let Some(name) = self.rows[at].kept.clone() {
            let kept = Listing::read().and_then(|mut listing| {
                listing.remove(&name);
                listing.keep()?;
                Ok(listing)
            });
            match kept {
                Ok(listing) => self.listed = Some(listing),
                Err(error) => return self.tell(key, format!("{error:#}"), FAILED, cx),
            }
        }
        self.rows.remove(at);
        cx.notify();
    }

    /// Has the chats `chip` says get the server of the row of `key`,
    /// keeping it if the row is whole.
    fn choose_chats(&mut self, key: u64, chip: Chats, cx: &mut Context<Self>) {
        if let Some(row) = self.at(key) {
            row.chats = chip.clicked(row.chats);
        }
        self.keep_typed(key, cx);
        cx.notify();
    }

    /// Has the secret `mcp.json` keeps for the row of `key` go as the
    /// row is kept, which it is at once if it is whole.
    fn forget_secret(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(row) = self.at(key) else {
            return;
        };
        if let Form::Remote { secret, .. } = &mut row.form {
            *secret = SecretKept::ToForget;
        }
        row.show_secret(cx);
        self.keep_typed(key, cx);
        cx.notify();
    }

    /// Asks coxd what `offer` says of the server of the row of `key`,
    /// once the row holds nothing that is not kept.
    fn ask(&mut self, key: u64, offer: Offer, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        let (Some(server), false) = (row.kept.clone(), row.changed(cx)) else {
            return self.tell(key, "Keep it first, with Enter.", ASKING, cx);
        };
        let ask = offer.ask(server);
        if let Some(row) = self.at(key) {
            if let Form::Remote { asked, .. } = &mut row.form {
                *asked = matches!(ask, Ask::Connect { .. });
            }
            row.told = None;
        }
        cx.emit(Asked(ask));
        cx.notify();
    }

    /// Finishes the authorization of the row of `key` with the address
    /// the human pasted, if it reads as one a provider sends a browser
    /// back to.
    fn finish(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        let (Form::Remote { pasted, .. }, Some(server)) = (&row.form, row.kept.clone()) else {
            return;
        };
        let pasted = pasted.clone();
        let redirected = pasted.read(cx).text().trim().to_owned();
        if let Err(why) = reads_as_redirected(&redirected) {
            return self.tell(key, why, FAILED, cx);
        }
        pasted.update(cx, |input, cx| input.set_text("", cx));
        if let Some(row) = self.at(key) {
            row.told = None;
        }
        cx.emit(Asked(Ask::Finish { server, redirected }));
        cx.notify();
    }

    /// Adds an empty row of a remote server, or of a program, with the
    /// keyboard in its name.
    fn add(&mut self, fields: &[Field], window: &mut Window, cx: &mut Context<Self>) {
        self.adding = false;
        let row = self.row(None, fields, cx);
        window.focus(&row.name.focus_handle(cx));
        self.rows.push(row);
        cx.notify();
    }

    /// What the section shows, a line each, for `cox --inspect state`:
    /// never a client's secret, nor what a program's environment sets.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines: Vec<String> = self
            .rows
            .iter()
            .map(|row| self.described_row(row, cx))
            .collect();
        if let Some(why) = &self.unreadable {
            lines.push(format!("mcp.json cannot be read: {why}"));
        }
        if self.adding {
            lines.push("The kinds of MCP server to add are listed".to_owned());
        }
        lines
    }

    fn described_row(&self, row: &Row, cx: &App) -> String {
        let name = row.name.read(cx).text().trim().to_owned();
        let (kind, secret) = match &row.form {
            Form::Remote { secret, .. } => ("remote", Some(*secret)),
            Form::Stdio => ("program", None),
            Form::Untold(why) => return format!("MCP server {name:?}: {why}"),
        };
        let mut line = format!("MCP server {name:?} ({kind})");
        for (field, input) in &row.inputs {
            let text = input.read(cx).text().trim();
            let said = match field {
                Field::Secret => match (text.is_empty(), secret) {
                    (false, _) => "typed, not shown".to_owned(),
                    (true, Some(SecretKept::Yes)) => "kept, not shown".to_owned(),
                    (true, Some(SecretKept::ToForget)) => "to forget".to_owned(),
                    (true, _) => "none".to_owned(),
                },
                Field::Env => {
                    let names: Vec<String> = line::split(text)
                        .unwrap_or_default()
                        .iter()
                        .map(|word| word.split_once('=').map_or(word.as_str(), |(name, _)| name))
                        .map(|name| format!("{name}=…"))
                        .collect();
                    format!("{:?}", names.join(" "))
                }
                _ => format!("{text:?}"),
            };
            let _ = write!(line, "; {} {said}", field.label());
        }
        let chats: Vec<&str> = Chats::EACH
            .into_iter()
            .filter(|chip| chip.chosen(row.chats))
            .map(Chats::label)
            .collect();
        let _ = write!(line, "; for {}", chats.join(", "));
        if row.changed(cx) {
            line.push_str(" (not kept)");
        }
        if let Some(told) = self.standing(row) {
            let shown = stands(&told.standing);
            let _ = write!(line, "; {}", shown.words);
            if let Some(how) = shown.paste {
                let _ = write!(line, " A field takes the address pasted: {how}");
            }
            if told.sessions > 0 {
                let _ = write!(line, " Agents connected: {}.", told.sessions);
            }
            let offers: Vec<&str> = shown.offers.iter().map(|offer| offer.label()).collect();
            if !offers.is_empty() {
                let _ = write!(line, " Offers {}.", offers.join(", "));
            }
            if let Some(why) = &told.unopened {
                line.push_str(&unopened(why));
            }
        }
        if let Some((told, _)) = &row.told {
            line.push_str(" — ");
            line.push_str(told);
        }
        line
    }

    /// The row's name, what kind of server it is, and the × that takes
    /// it out.
    fn render_head(row: &Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let key = row.key;
        let changed = row.changed(cx);
        let kind = match row.form {
            Form::Remote { .. } => "Remote server, relayed by Cox",
            Form::Stdio => "Program the agents run",
            Form::Untold(_) => "Cox cannot tell what it is",
        };
        let remove = div()
            .id(("mcp-remove", key))
            .debug_selector(move || format!("mcp-remove-{key}"))
            .flex_shrink_0()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .child(icon(Icon::Close, 13., FAINT))
            .tooltip(tip("Take it out of mcp.json"))
            .on_hint_click(cx.listener(move |section, _, _, cx| section.remove(key, cx)));
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                framed(&row.name, changed)
                    .debug_selector(move || format!("mcp-name-{key}"))
                    .w(px(180.))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child(kind),
            )
            .child(remove)
    }

    /// One field of the row: what it is called, and its input, with the
    /// button that forgets the secret beside the secret's while one is
    /// kept.
    fn render_field(
        row: &Row,
        field: Field,
        input: &Entity<LineInput>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let key = row.key;
        let selector = field.selector();
        let forget = matches!(
            (field, &row.form),
            (
                Field::Secret,
                Form::Remote {
                    secret: SecretKept::Yes,
                    ..
                }
            )
        )
        .then(|| {
            button(("mcp-secret-forget", key), "Forget", Look::Quiet)
                .h(px(INPUT_HEIGHT))
                .on_hint_click(cx.listener(move |section, _, _, cx| section.forget_secret(key, cx)))
        });
        labelled(field.label())
            .child(
                framed(input, row.changed(cx))
                    .debug_selector(move || format!("{selector}-{key}"))
                    .flex_1()
                    .min_w_0(),
            )
            .children(forget)
    }

    /// The chips that say which chats get the row's server.
    fn render_chats(row: &Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let key = row.key;
        labelled("Chats").children(Chats::EACH.map(|chats| {
            chip(
                format!("{}-{key}", chats.selector()),
                chats.label().to_owned(),
                chats.chosen(row.chats),
            )
            .cursor_pointer()
            .on_hint_click(cx.listener(move |section, _, _, cx| {
                section.choose_chats(key, chats, cx);
            }))
        }))
    }

    /// How the row's server stands, with what the human can ask of it,
    /// and, while the provider is waited for, the field that takes the
    /// address their browser ended at.
    fn render_standing(
        &self,
        row: &Row,
        words: &mut Part,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let key = row.key;
        let told = self.standing(row)?;
        let shown = stands(&told.standing);
        let (said, color) = says(told);
        let offers = shown.offers.iter().map(|offer| {
            let offer = *offer;
            button((offer.selector(), key), offer.label(), offer.look())
                .on_hint_click(cx.listener(move |section, _, _, cx| section.ask(key, offer, cx)))
        });
        let tone = match color {
            ACCENT => Tone::Well,
            ASKING => Tone::Asks,
            FAILED => Tone::Failed,
            _ => Tone::Plain,
        };
        let asks = matches!(tone, Tone::Asks | Tone::Failed).then(|| {
            words
                .note(&said, color)
                .debug_selector(move || format!("mcp-standing-{key}"))
        });
        let line = div()
            .flex()
            .items_center()
            .gap_2()
            .children(shown.pill.map(|pill| {
                form::pill(tone, pill).debug_selector(move || format!("mcp-pill-{key}"))
            }))
            .child(div().flex_1())
            .children(offers);
        let paste = match (&row.form, shown.paste) {
            (Form::Remote { pasted, .. }, Some(how)) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(words.note(how, FAINT))
                    .child(
                        framed(pasted, false).debug_selector(move || format!("mcp-pasted-{key}")),
                    ),
            ),
            _ => None,
        };
        let stands = shown.pill.is_some() || !shown.offers.is_empty();
        (stands || asks.is_some() || paste.is_some()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(stands.then_some(line))
                .children(asks)
                .children(paste)
        })
    }

    fn render_row(
        &self,
        row: &Row,
        words: &mut Part,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let head = Self::render_head(row, cx);
        let fields: Vec<_> = row
            .inputs
            .iter()
            .map(|(field, input)| Self::render_field(row, *field, input, cx))
            .collect();
        let untold = match &row.form {
            Form::Untold(why) => Some(words.note(why, FAILED)),
            Form::Remote { .. } | Form::Stdio => None,
        };
        let chats = untold.is_none().then(|| Self::render_chats(row, cx));
        // What mcp.json does not tell, coxd calls flawed in the same
        // words.
        let standing = match untold {
            Some(_) => None,
            None => self.render_standing(row, words, cx),
        };
        let told = row
            .told
            .as_ref()
            .map(|(told, color)| words.note(told, *color));
        div()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(BORDER))
            .child(head)
            .children(fields)
            .children(chats)
            .children(untold)
            .children(standing)
            .children(told)
    }

    /// The kinds of server to add, under "Add server" while it is open.
    fn render_adding(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let add = |fields: &'static [Field]| {
            cx.listener(move |section: &mut Self, _, window, cx| section.add(fields, window, cx))
        };
        div()
            .p_1()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(rgb(coxd::theme::RAISED))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                choice(
                    "add-mcp-remote".into(),
                    "A remote server".to_owned(),
                    "Its address, which Cox relays to every agent, connecting with OAuth"
                        .to_owned(),
                )
                .on_hint_click(add(&Field::REMOTE)),
            )
            .child(
                choice(
                    "add-mcp-program".into(),
                    "A program".to_owned(),
                    "The command of a server the agents run themselves, over stdio".to_owned(),
                )
                .on_hint_click(add(&Field::STDIO)),
            )
    }
}

impl EventEmitter<Asked> for McpSection {}

/// A line of a row that starts with what it holds is called.
fn labelled(label: &'static str) -> gpui::Div {
    div().flex().items_center().gap_2().child(
        div()
            .w(px(96.))
            .flex_shrink_0()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .child(label),
    )
}

/// `input` in its frame, marked when its row holds what is not kept.
fn framed(input: &Entity<LineInput>, changed: bool) -> gpui::Div {
    div()
        .min_h(px(INPUT_HEIGHT))
        .px_2()
        .py(px(4.))
        .flex()
        .items_center()
        .border_1()
        .border_color(rgb(if changed { LINK } else { BORDER }))
        .rounded(px(10.))
        .text_size(px(13.))
        .text_color(rgb(FOREGROUND))
        .child(input.clone())
}

impl Render for McpSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        // The words are numbered as they are written, so the line over
        // the rows goes first.
        let unreadable = self.unreadable.as_ref().map(|why| {
            words.note(
                &format!("mcp.json cannot be read, so it is left as it is: {why}"),
                FAILED,
            )
        });
        let rows: Vec<_> = self
            .rows
            .iter()
            .map(|row| self.render_row(row, &mut words, cx))
            .collect();
        let adding = self.adding;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(unreadable)
            .child(div().mt_1().flex().flex_col().gap_3().children(rows))
            .when(self.unreadable.is_none(), |section| {
                section
                    .child(
                        div().mt_1().flex().items_center().gap_3().child(
                            button(
                                "add-mcp-server",
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(Icon::Plus, 14., DIM))
                                    .child("Add server"),
                                Look::Plain,
                            )
                            .h(px(INPUT_HEIGHT))
                            .on_hint_click(cx.listener(
                                |section, _, _, cx| {
                                    section.adding = !section.adding;
                                    cx.notify();
                                },
                            )),
                        ),
                    )
                    .when(adding, |section| section.child(Self::render_adding(cx)))
            })
    }
}

/// A choice of the list "Add server" opens, which says `name`, and `said`
/// under it, and a test finds by `id`.
fn choice(id: SharedString, name: String, said: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .px_3()
        .py(px(6.))
        .flex()
        .flex_col()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(HOVER)))
        .child(div().text_size(px(13.)).child(name))
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(FAINT))
                .truncate()
                .child(said),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(standing: &Standing) -> (&'static [Offer], bool) {
        let shown = stands(standing);
        (shown.offers, shown.paste.is_some())
    }

    #[test]
    fn each_standing_offers_what_the_human_can_ask_of_it() {
        let awaiting = |listening| Standing::Awaiting {
            authorize: "https://provider.example/authorize?state=s".to_owned(),
            redirect: listing::REDIRECT.to_owned(),
            listening,
        };

        assert_eq!(
            offered(&Standing::Flawed("why".to_owned())),
            (&[][..], false)
        );
        assert_eq!(offered(&Standing::Runs), (&[][..], false));
        assert_eq!(offered(&Standing::Open), (&[Offer::Connect][..], false));
        assert_eq!(
            offered(&Standing::Unconnected { why: None }),
            (&[Offer::Connect][..], false)
        );
        assert_eq!(
            offered(&Standing::Unconnected {
                why: Some("refused".to_owned())
            }),
            (&[Offer::Connect][..], false)
        );
        assert_eq!(offered(&awaiting(true)), (&[Offer::Cancel][..], true));
        assert_eq!(offered(&awaiting(false)), (&[Offer::Cancel][..], true));
        assert_eq!(
            offered(&Standing::Exchanging),
            (&[Offer::Cancel][..], false)
        );
        assert_eq!(
            offered(&Standing::Connected {
                expires: None,
                scopes: Vec::new(),
                failed: None,
            }),
            (&[Offer::Reconnect, Offer::Disconnect][..], false)
        );
        assert_eq!(
            offered(&Standing::Connected {
                expires: None,
                scopes: Vec::new(),
                failed: Some("access_denied".to_owned()),
            }),
            (&[Offer::Reconnect, Offer::Disconnect][..], false)
        );
    }

    #[test]
    fn a_redirect_cox_does_not_listen_on_is_said_to_leave_only_pasting() {
        let said = |listening| {
            stands(&Standing::Awaiting {
                authorize: "https://provider.example/authorize".to_owned(),
                redirect: "https://example.com/back".to_owned(),
                listening,
            })
        };

        assert!(said(false).paste.unwrap().contains("the only way"));
        assert!(!said(true).paste.unwrap().contains("the only way"));
        assert!(said(false).words.contains("https://example.com/back"));
        assert!(
            said(false)
                .words
                .ends_with("open https://provider.example/authorize")
        );
    }

    #[test]
    fn why_a_server_is_not_connected_and_what_its_tokens_are_for_are_said() {
        let refused = stands(&Standing::Unconnected {
            why: Some("the provider said invalid_client".to_owned()),
        });
        let connected = stands(&Standing::Connected {
            expires: Some(1_797_000_000),
            scopes: vec!["echo:read".to_owned(), "echo:write".to_owned()],
            failed: None,
        });
        let reconnect_failed = stands(&Standing::Connected {
            expires: None,
            scopes: Vec::new(),
            failed: Some("The provider said no: access_denied.".to_owned()),
        });

        assert!(refused.words.contains("the provider said invalid_client"));
        assert_eq!(refused.color, FAILED);
        assert!(connected.words.contains("runs out at"));
        assert!(connected.words.contains("echo:read, echo:write"));
        assert_eq!(connected.color, ACCENT);
        assert!(reconnect_failed.words.starts_with("Connected: "));
        assert!(
            reconnect_failed
                .words
                .contains("Connecting it again failed, so these tokens stay: The provider said no")
        );
        assert_eq!(reconnect_failed.color, ASKING);
    }

    #[test]
    fn why_a_session_could_not_be_opened_is_said_after_how_the_server_stands() {
        let told = |unopened: Option<&str>| coxd::mcp::Row {
            name: "slack".to_owned(),
            standing: Standing::Connected {
                expires: None,
                scopes: Vec::new(),
                failed: None,
            },
            sessions: 1,
            unopened: unopened.map(str::to_owned),
        };

        let refused = says(&told(Some("the server answered 400: App is not enabled.")));
        let open = says(&told(None));

        assert_eq!(
            refused.0,
            "Connected: the token does not run out. Agents connected to it now: 1. Its last \
             session could not be opened: the server answered 400: App is not enabled."
        );
        assert_eq!(refused.1, FAILED);
        assert_eq!(
            open.0,
            "Connected: the token does not run out. Agents connected to it now: 1."
        );
        assert_eq!(open.1, ACCENT);
    }

    #[test]
    fn a_name_of_capitals_is_refused_as_it_is_kept() {
        let typed = |name: &str| Typed {
            name: name.to_owned(),
            texts: vec!["/bin/echo".to_owned(), String::new(), String::new()],
            chats: Seats::ALL,
        };

        let refused = entry(&Field::STDIO, &typed("Slack"), None).unwrap_err();

        assert!(refused.contains("lowercase"), "{refused}");
        assert!(entry(&Field::STDIO, &typed("slack"), None).is_ok());
    }

    #[test]
    fn the_chips_turn_the_seats_and_never_leave_no_chat() {
        let only = |standing, home, project| Seats {
            project,
            home,
            standing,
        };

        assert_eq!(
            Chats::Standing.clicked(Seats::ALL),
            only(true, false, false)
        );
        assert_eq!(
            Chats::Home.clicked(only(true, false, false)),
            only(true, true, false)
        );
        assert_eq!(Chats::Project.clicked(only(true, true, false)), Seats::ALL);
        assert_eq!(
            Chats::Standing.clicked(only(true, false, false)),
            only(true, false, false),
            "the last seat stays"
        );
        assert_eq!(Chats::All.clicked(only(false, true, false)), Seats::ALL);
        assert!(Chats::All.chosen(Seats::ALL));
        assert!(!Chats::Standing.chosen(Seats::ALL));
        assert!(Chats::Standing.chosen(only(true, false, false)));
    }
}
