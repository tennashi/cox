//! `mcp.json`: the MCP servers the human lists, by hand or on the
//! settings screen, each read into what it is (see [`Entry`]), or why it
//! cannot be told (see [`Flaw`]). coxd only reads the file; the settings
//! screen reads and writes it, one thing of one server at a time (see
//! [`Listing::change`]), so that what Cox does not know of it stays.
//!
//! An entry named as a server Cox knows (see `catalog`) need say nothing
//! of how the server is reached: it then holds only the human's choices,
//! and the catalog says the rest. Nothing of the catalog is written into
//! the file, so what Cox learns of a server later reaches every entry.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Map, Value, json};

use super::catalog::{self, How, Preset};
use crate::agent::setup::{Seat, matches};
use crate::agent::tools::COXS_OWN;
use crate::agents::line;

/// Where a provider sends the browser back when an entry names no
/// redirect: one address for every server, so that the human registers
/// one with each provider.
pub const REDIRECT: &str = "http://localhost:8271/callback";

/// How long a server's name is at most: it is part of the path of its
/// socket, which the system keeps short.
const NAME_AT_MOST: usize = 32;

/// `mcp.json` as it is written: `{ "mcpServers": { "<name>": { … } } }`,
/// the shape MCP servers' own READMEs give, so that an entry pastes in.
/// Each entry is kept whole, with what Cox does not know of it, as
/// `agents::Listing` keeps an agent's. The file is the human's alone
/// (mode 0600): a client's secret, and the environment of a program, are
/// in it.
///
/// ```json
/// { "mcpServers": {
///     "slack": { "url": "https://mcp.slack.com/mcp",
///                "oauth": { "client_id": "123.456", "client_secret": "…",
///                           "redirect": "http://localhost:8271/callback",
///                           "scopes": ["search:read.public"] },
///                "chats": ["standing", "home"],
///                "allow": ["slack_read_*", "slack_search_*"] },
///     "github": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"],
///                 "env": { "GITHUB_TOKEN": "…" } },
///     "notion": {},
///     "linear": { "off": true, "chats": ["project"] } } }
/// ```
///
/// `notion` and `linear` are servers Cox knows, reached as the catalog
/// says; `"off": true` keeps an entry, with its choices and its tokens,
/// and hands it to no agent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Listing {
    servers: Map<String, Value>,
    /// What the file holds beside `mcpServers`, kept as it is.
    rest: Map<String, Value>,
}

impl Listing {
    /// `mcp.json` as it is now, with no servers when there is none. Read
    /// by one that is laxer than the human alone, it is made the human's
    /// alone again.
    ///
    /// # Errors
    ///
    /// When Cox has no place for it, or it is not such an object.
    pub fn read() -> anyhow::Result<Self> {
        Self::read_from(&file()?)
    }

    fn read_from(file: &Path) -> anyhow::Result<Self> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", file.display()));
            }
        };
        crate::storage::tighten(file);
        let mut rest: Map<String, Value> = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a list of MCP servers", file.display()))?;
        let servers = match rest.remove("mcpServers") {
            Some(Value::Object(servers)) => servers,
            None => Map::new(),
            Some(_) => bail!("{} lists its servers as no object", file.display()),
        };
        Ok(Self { servers, rest })
    }

    /// Each server it lists, by name, in the order the file lists them,
    /// as what it is, or why it cannot be told: one entry's flaw hides no
    /// other.
    #[must_use]
    pub fn entries(&self) -> Vec<(String, Result<Entry, Flaw>)> {
        self.servers
            .iter()
            .map(|(name, value)| (name.clone(), Entry::parse(name, value)))
            .collect()
    }

    /// Whether it lists a server as `name`.
    #[must_use]
    pub fn lists(&self, name: &str) -> bool {
        self.servers.contains_key(name)
    }

    /// Every server the settings screen shows: those it lists, then each
    /// server Cox knows that it does not list, as an entry of that name
    /// turned off would read.
    #[must_use]
    pub fn catalog(&self) -> Vec<(String, Result<Entry, Flaw>)> {
        let unlisted = catalog::CATALOG
            .iter()
            .filter(|preset| !self.lists(preset.name))
            .map(|preset| {
                (
                    preset.name.to_owned(),
                    Entry::parse(preset.name, &unlisted()),
                )
            });
        self.entries().into_iter().chain(unlisted).collect()
    }

    /// What the entry listed as `name` writes of how its server is
    /// reached, a field each, in the order the settings screen shows
    /// them under `Override`: those of a remote server or of a program,
    /// by what it is; both an address and a command for one that says
    /// neither, and so cannot be told.
    #[must_use]
    pub fn fields(&self, name: &str) -> Vec<Field> {
        let none = Map::new();
        let written = match self.servers.get(name) {
            Some(Value::Object(written)) => written,
            _ => &none,
        };
        let preset = catalog::named(name);
        let says = |key: &str| written.contains_key(key);
        let keys: &[Key] = match (
            says("url"),
            says("command"),
            preset.map(|preset| &preset.how),
        ) {
            (true, _, _) | (false, false, Some(How::Remote(_))) => &Key::REMOTE,
            (false, true, _) | (false, false, Some(How::Local(..))) => &Key::LOCAL,
            (false, false, None) => &[Key::Url, Key::Command],
        };
        // The catalog says how it is reached only while the entry says
        // neither an address nor a command.
        let preset = preset.filter(|_| !says("url") && !says("command"));
        keys.iter()
            .map(|&key| Field {
                key,
                written: key.written(written),
                default: key.default(preset),
            })
            .collect()
    }

    /// Changes one thing of the server listed as `name`, leaving every
    /// key of its entry that the change is not of, those Cox does not
    /// know too. A server Cox knows that is not listed yet is listed by
    /// the change, turned off unless the change turns it on.
    ///
    /// # Errors
    ///
    /// When the entry read before and would not after, with why; when a
    /// server to add is named as one listed or one Cox knows; or when no
    /// server is named so.
    pub fn change(&mut self, name: &str, change: Change) -> Result<(), Unchanged> {
        if change == Change::Remove {
            self.servers.remove(name);
            return Ok(());
        }
        let before = self.servers.get(name);
        let known = catalog::named(name).is_some();
        let adds = matches!(change, Change::Add { .. });
        let mut entry = match before {
            Some(_) if adds => return Err(Unchanged::Listed(name.to_owned())),
            Some(Value::Object(entry)) => entry.clone(),
            Some(_) => Map::new(),
            None if adds && known => return Err(Unchanged::Known(name.to_owned())),
            None if adds => Map::new(),
            None if known => match unlisted() {
                Value::Object(entry) => entry,
                _ => Map::new(),
            },
            None => return Err(Unchanged::Unlisted(name.to_owned())),
        };
        // An entry Cox cannot read is changed all the same, a key at a
        // time, so that it can be mended here.
        let read = before.is_none_or(|before| Entry::parse(name, before).is_ok());
        let chooses = matches!(change, Change::Binary(Some(_)));
        let renames = matches!(change, Change::Set(Key::Command, _));
        change.apply(&mut entry)?;
        // A choice is of the program `command` names, whoever names it,
        // the entry or the catalog: it goes with that program, and none
        // is taken of another.
        if (chooses || renames)
            && let Ok(after) = Entry::parse(name, &Value::Object(entry.clone()))
            && !matches!(&after.kind, Kind::Stdio(stdio) if stdio.binary.is_some())
        {
            if chooses {
                return Err(Unchanged::Flawed(Flaw::new(
                    "That is not the program its `command` names.",
                )));
            }
            entry.remove("binary");
        }
        let entry = Value::Object(entry);
        match Entry::parse(name, &entry) {
            Err(flaw) if read => Err(Unchanged::Flawed(flaw)),
            _ => {
                self.servers.insert(name.to_owned(), entry);
                Ok(())
            }
        }
    }

    /// Lists `entry` in the place of the one named `was`, or as a new
    /// one, changing only the fields an [`Entry`] has: what else the one
    /// named `was` holds stays.
    ///
    /// # Errors
    ///
    /// When another server is named so already.
    pub fn set(&mut self, was: Option<&str>, entry: &Entry) -> anyhow::Result<()> {
        let name = entry.name.as_str();
        if was != Some(name) && self.servers.contains_key(name) {
            bail!("Another server is named {name} already.");
        }
        let mut kept = match was.and_then(|was| self.servers.remove(was)) {
            Some(Value::Object(kept)) => kept,
            _ => Map::new(),
        };
        entry.write(&mut kept);
        self.servers.insert(name.to_owned(), Value::Object(kept));
        Ok(())
    }

    /// Takes the server named `name` out, if it lists one.
    pub fn remove(&mut self, name: &str) {
        self.servers.remove(name);
    }

    /// Keeps it as `mcp.json`, for the human alone.
    ///
    /// # Errors
    ///
    /// When Cox has no place for it, or it cannot be written.
    pub fn keep(&self) -> anyhow::Result<()> {
        self.keep_in(&file()?)
    }

    fn keep_in(&self, file: &Path) -> anyhow::Result<()> {
        let mut whole = self.rest.clone();
        whole.insert("mcpServers".to_owned(), Value::Object(self.servers.clone()));
        let mut text = serde_json::to_string_pretty(&whole)?;
        text.push('\n');
        crate::storage::keep_secret(file, text.as_bytes())
            .with_context(|| format!("writing {}", file.display()))
    }
}

/// A server of `mcp.json`, read into what it is: what its entry says,
/// with what the catalog says of a server Cox knows where the entry says
/// nothing. [`Entry::parse`] is what checks one, and the only maker of
/// one in Cox: its parts are public for the hub and the settings screen
/// to read, so one put together from parts is only as checked as its
/// parts are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name `mcp.json` lists it by.
    pub name: Name,
    /// Whether it is turned off: kept, with its choices and its tokens,
    /// and handed to no agent.
    pub off: bool,
    /// Which chats get it.
    pub chats: Seats,
    /// Which of its tools those chats' agents call without asking.
    pub allow: Allowed,
    /// What it is.
    pub kind: Kind,
    /// Who says how it is reached.
    pub reach: Reach,
}

/// Who says how a server is reached: the sum the settings screen matches
/// on, to tell a server of the catalog from one of the human's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The catalog: the entry holds only the human's choices.
    Catalog(Known),
    /// The entry, in place of what the catalog says of a server Cox
    /// knows by that name.
    Overridden(Known),
    /// The entry, of a server of the human's own.
    Own,
}

impl Reach {
    /// What the catalog calls the server, when Cox knows it.
    #[must_use]
    pub fn known(self) -> Option<Known> {
        match self {
            Self::Catalog(known) | Self::Overridden(known) => Some(known),
            Self::Own => None,
        }
    }
}

/// What the catalog calls a server Cox knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    /// What the settings screen calls it, as `Notion`.
    pub title: &'static str,
    /// What it is for, in a word, as `Docs`.
    pub sub: &'static str,
}

impl Known {
    /// What the catalog calls the server `mcp.json` lists as `name`, if
    /// Cox knows one: for an entry that cannot be told too.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        catalog::named(name).map(Self::of)
    }

    fn of(preset: &Preset) -> Self {
        Self {
            title: preset.title,
            sub: preset.sub,
        }
    }
}

/// What a server Cox knows reads as while `mcp.json` does not list it.
fn unlisted() -> Value {
    json!({ "off": true })
}

impl Entry {
    /// The entry `value` listed as `name`: remote when it has `url`, a
    /// program when it has `command`, and, with neither, the server Cox
    /// knows as `name`, reached as the catalog says.
    ///
    /// # Errors
    ///
    /// With the flaw the settings screen shows on its row.
    pub fn parse(name: &str, value: &Value) -> Result<Self, Flaw> {
        let name = Name::parse(name)?;
        let Some(entry) = value.as_object() else {
            return Err(Flaw::new("It is not an object."));
        };
        let off = match entry.get("off") {
            None => false,
            Some(Value::Bool(off)) => *off,
            Some(_) => return Err(Flaw::new("Its `off` is neither true nor false.")),
        };
        let chats = Seats::parse(entry.get("chats"))?;
        let allow = Allowed::parse(entry.get("allow"))?;
        let preset = catalog::named(name.as_str());
        let written = preset.map_or(Reach::Own, |preset| Reach::Overridden(Known::of(preset)));
        let (kind, reach) = match (entry.get("url"), entry.get("command"), preset) {
            (Some(_), Some(_), _) => {
                return Err(Flaw::new(
                    "It has both `url` and `command`: a server is one or the other.",
                ));
            }
            (Some(url), None, _) => (
                Kind::Remote(Remote::parse(url, entry.get("oauth"))?),
                written,
            ),
            (None, Some(command), _) => (Kind::Stdio(Stdio::parse(command, &[], entry)?), written),
            (None, None, Some(preset)) => {
                let kind = match preset.how {
                    How::Remote(url) => {
                        Kind::Remote(Remote::parse(&json!(url), entry.get("oauth"))?)
                    }
                    How::Local(program, args) => {
                        Kind::Stdio(Stdio::parse(&json!(program), args, entry)?)
                    }
                };
                (kind, Reach::Catalog(Known::of(preset)))
            }
            (None, None, None) => {
                return Err(Flaw::new(
                    "It has neither `url`, of a remote server, nor `command`, of a program.",
                ));
            }
        };
        Ok(Self {
            name,
            off,
            chats,
            allow,
            kind,
            reach,
        })
    }

    /// Writes what it says into `entry`, an object of `mcp.json`, taking
    /// out what the other kind of server would say, and what says no
    /// more than leaving it out does.
    fn write(&self, entry: &mut Map<String, Value>) {
        match self.chats.listed() {
            Some(chats) => entry.insert("chats".to_owned(), json!(chats)),
            None => entry.remove("chats"),
        };
        set_or_remove(entry, "allow", &self.allow.0, self.allow.0.is_empty());
        match &self.kind {
            Kind::Remote(remote) => {
                for stdio in ["command", "args", "env"] {
                    entry.remove(stdio);
                }
                entry.insert("url".to_owned(), json!(remote.url.as_str()));
                let mut oauth = match entry.remove("oauth") {
                    Some(Value::Object(oauth)) => oauth,
                    _ => Map::new(),
                };
                remote.write(&mut oauth);
                if !oauth.is_empty() {
                    entry.insert("oauth".to_owned(), Value::Object(oauth));
                }
            }
            Kind::Stdio(stdio) => {
                for remote in ["url", "oauth"] {
                    entry.remove(remote);
                }
                entry.insert("command".to_owned(), json!(stdio.command));
                set_or_remove(entry, "args", &stdio.args, stdio.args.is_empty());
                set_or_remove(entry, "env", &stdio.env, stdio.env.is_empty());
            }
        }
    }
}

/// Sets `key` of `object` to `value`, or takes it out when `absent`.
fn set_or_remove(
    object: &mut Map<String, Value>,
    key: &str,
    value: &impl serde::Serialize,
    absent: bool,
) {
    if absent {
        object.remove(key);
    } else {
        object.insert(key.to_owned(), json!(value));
    }
}

/// What kind of server an entry is: the sum the rest of Cox matches on.
/// No optional field says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Reached over Streamable HTTP, relayed by coxd.
    Remote(Remote),
    /// A program the agent runs itself, as it is.
    Stdio(Stdio),
}

/// A remote server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    /// Its MCP endpoint, `https`, or `http` to this Mac alone.
    pub url: url::Url,
    /// Who Cox is to its authorization server.
    pub client: Client,
    /// The scopes to ask for, or, with `None`, what the server's
    /// metadata offers.
    pub scopes: Option<Vec<String>>,
    /// Where its provider sends the browser back.
    pub redirect: Redirect,
}

impl Remote {
    /// The remote server at `url`, authorized as `oauth` says, each a
    /// value of the entry.
    fn parse(url: &Value, oauth: Option<&Value>) -> Result<Self, Flaw> {
        let url = url
            .as_str()
            .and_then(|url| url::Url::parse(url).ok())
            .ok_or_else(|| Flaw::new("Its `url` is no address."))?;
        if !kept_from_others(&url) {
            return Err(Flaw::new(
                "Its `url` is neither `https` nor `http` to this Mac.",
            ));
        }
        let none = Map::new();
        let oauth = match oauth {
            None => &none,
            Some(Value::Object(oauth)) => oauth,
            Some(_) => return Err(Flaw::new("Its `oauth` is not an object.")),
        };
        let text = |key: &str| match oauth.get(key) {
            None => Ok(None),
            Some(Value::String(text)) if !text.is_empty() => Ok(Some(text.as_str())),
            Some(_) => Err(Flaw(format!("Its `oauth.{key}` is not a text."))),
        };
        let client = match (text("client_id")?, text("client_secret")?) {
            (Some(id), secret) => Client::Given {
                id: id.to_owned(),
                secret: secret.map(Secret::new),
            },
            (None, None) => Client::Registers,
            (None, Some(_)) => {
                return Err(Flaw::new(
                    "Its `oauth` has a `client_secret` and no `client_id`.",
                ));
            }
        };
        let scopes = match oauth.get("scopes") {
            None => None,
            Some(scopes) => Some(
                texts(scopes)
                    .ok_or_else(|| Flaw::new("Its `oauth.scopes` is not a list of texts."))?,
            ),
        };
        let redirect = Redirect::parse(text("redirect")?.unwrap_or(REDIRECT))?;
        Ok(Self {
            url,
            client,
            scopes,
            redirect,
        })
    }

    /// Writes what it says of the authorization into `oauth`, the
    /// entry's object of that name.
    fn write(&self, oauth: &mut Map<String, Value>) {
        match &self.client {
            Client::Given { id, secret } => {
                oauth.insert("client_id".to_owned(), json!(id));
                match secret {
                    Some(secret) => {
                        oauth.insert("client_secret".to_owned(), json!(secret.expose()))
                    }
                    None => oauth.remove("client_secret"),
                };
            }
            Client::Registers => {
                oauth.remove("client_id");
                oauth.remove("client_secret");
            }
        }
        match &self.scopes {
            Some(scopes) => oauth.insert("scopes".to_owned(), json!(scopes)),
            None => oauth.remove("scopes"),
        };
        let redirect = self.redirect.url().as_str();
        let default = url::Url::parse(REDIRECT).is_ok_and(|default| default.as_str() == redirect);
        set_or_remove(oauth, "redirect", &redirect, default);
    }
}

/// Whether what is sent to `url` is kept from others on the way: it is
/// `https`, or `http` to this Mac itself. A token, or a client's secret,
/// is sent nowhere else.
pub(super) fn kept_from_others(url: &url::Url) -> bool {
    url.scheme() == "https" || url.scheme() == "http" && on_this_mac(url)
}

/// Whether `url` names this Mac itself.
fn on_this_mac(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain == "localhost",
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// `value` as a list of texts, if it is one.
fn texts(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|text| text.as_str().map(str::to_owned))
        .collect()
}

/// Who Cox is to the server's authorization server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Client {
    /// The client the human registered there: `oauth.client_id`, with
    /// its secret when it is confidential.
    Given {
        /// The client's id.
        id: String,
        /// Its secret, when it has one.
        secret: Option<Secret>,
    },
    /// None given: Cox is to register itself when the human connects
    /// (RFC 7591), where the server lets it. That is not built: until it
    /// is, connecting says a client id is needed. The entry's shape is
    /// the same either way.
    Registers,
}

/// Where the provider sends the browser back, from `oauth.redirect`, or
/// [`REDIRECT`] when none is given. Which it is says whether coxd
/// listens: nothing else does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Redirect {
    /// On this Mac: coxd listens on `port` while an authorization is in
    /// flight, and the human may paste all the same.
    Loopback {
        /// The address, `http` to this Mac.
        url: url::Url,
        /// The port of the address.
        port: u16,
    },
    /// Elsewhere, as an `https` page the provider insists on: the human
    /// pastes the address their browser ended at.
    Elsewhere(url::Url),
}

impl Redirect {
    /// The redirect `text` names.
    fn parse(text: &str) -> Result<Self, Flaw> {
        let url = url::Url::parse(text)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .ok_or_else(|| Flaw::new("Its `oauth.redirect` is no `http` or `https` address."))?;
        let port = url.port_or_known_default();
        Ok(match port {
            Some(port) if url.scheme() == "http" && on_this_mac(&url) => {
                Self::Loopback { url, port }
            }
            _ => Self::Elsewhere(url),
        })
    }

    /// The address itself, as the provider is told it.
    #[must_use]
    pub fn url(&self) -> &url::Url {
        match self {
            Self::Loopback { url, .. } | Self::Elsewhere(url) => url,
        }
    }
}

/// A program the agent runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stdio {
    /// As the human wrote it: the name of a program, found on `PATH`
    /// when handed, or its path from `/`.
    pub command: String,
    /// What it is run with.
    pub args: Vec<String>,
    /// The variables set for it.
    pub env: BTreeMap<String, String>,
    /// The program the human chose to run as `command`, of those this
    /// machine has, as `"binary"` says: its whole path. `None` runs the
    /// first found, as before there was a choice. A choice is of the
    /// program `command` names: a `"binary"` of another name, as one
    /// left from a `command` since changed by hand, is no choice here.
    pub binary: Option<PathBuf>,
}

impl Stdio {
    /// The program `command` names, run as `entry`, its object, says:
    /// with `args`, what the catalog runs it with, while the entry gives
    /// none.
    fn parse(command: &Value, args: &[&str], entry: &Map<String, Value>) -> Result<Self, Flaw> {
        let command = command
            .as_str()
            .filter(|command| !command.is_empty())
            .ok_or_else(|| Flaw::new("Its `command` is not the name of a program."))?;
        // A path is not looked for on `PATH`, and an agent runs in a
        // folder of its own, so one from there names nothing.
        if command.contains('/') && !Path::new(command).is_absolute() {
            return Err(Flaw::new(
                "Its `command` is a path that does not start at `/`: give the whole path, or \
                 the name of a program on `PATH`.",
            ));
        }
        let args = match entry.get("args") {
            None => args.iter().map(|&arg| arg.to_owned()).collect(),
            Some(args) => {
                texts(args).ok_or_else(|| Flaw::new("Its `args` is not a list of texts."))?
            }
        };
        let env = match entry.get("env") {
            None => BTreeMap::new(),
            Some(env) => env
                .as_object()
                .and_then(|env| {
                    env.iter()
                        .map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                        .collect()
                })
                .ok_or_else(|| Flaw::new("Its `env` is not an object of texts."))?,
        };
        let binary = match entry.get("binary") {
            None => None,
            Some(binary) => Some(
                binary
                    .as_str()
                    .map(PathBuf::from)
                    .filter(|binary| binary.is_absolute())
                    .ok_or_else(|| Flaw::new("Its `binary` is not a path that starts at `/`."))?,
            ),
        };
        let binary = binary.filter(|binary| binary.file_name() == Path::new(command).file_name());
        Ok(Self {
            command: command.to_owned(),
            args,
            env,
            binary,
        })
    }
}

/// One thing an entry writes of how its server is reached, which the
/// settings screen shows under `Override`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Url,
    ClientId,
    ClientSecret,
    Redirect,
    Scopes,
    Command,
    Args,
    Env,
}

impl Key {
    /// Those of a remote server, in the order shown.
    const REMOTE: [Self; 5] = [
        Self::Url,
        Self::ClientId,
        Self::ClientSecret,
        Self::Redirect,
        Self::Scopes,
    ];

    /// Those of a program, in the order shown.
    const LOCAL: [Self; 3] = [Self::Command, Self::Args, Self::Env];

    /// The key of `oauth` it is, for one of the authorization.
    fn of_oauth(self) -> Option<&'static str> {
        match self {
            Self::ClientId => Some("client_id"),
            Self::ClientSecret => Some("client_secret"),
            Self::Redirect => Some("redirect"),
            Self::Scopes => Some("scopes"),
            Self::Url | Self::Command | Self::Args | Self::Env => None,
        }
    }

    /// The key of the entry it is, for one that is not of `oauth`.
    fn of_entry(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Command => "command",
            Self::Args => "args",
            Self::Env => "env",
            Self::ClientId | Self::ClientSecret | Self::Redirect | Self::Scopes => "oauth",
        }
    }

    /// What `entry` writes of it, as the human would type it.
    fn written(self, entry: &Map<String, Value>) -> Written {
        let value = match self.of_oauth() {
            Some(key) => entry.get("oauth").and_then(|oauth| oauth.get(key)),
            None => entry.get(self.of_entry()),
        };
        let Some(value) = value else {
            return Written::Nothing;
        };
        if self == Self::ClientSecret {
            return Written::Secret;
        }
        let words = |words: Vec<String>| match self {
            Self::Scopes => words.join(" "),
            _ => line::joined(&words),
        };
        let text = match value {
            Value::String(text) => Some(text.clone()),
            Value::Array(_) => texts(value).map(words),
            Value::Object(env) => env
                .iter()
                .map(|(name, value)| Some(format!("{name}={}", value.as_str()?)))
                .collect::<Option<Vec<String>>>()
                .map(words),
            _ => None,
        };
        // What is not what the key takes is shown as it is written, for
        // the human to see what to mend.
        Written::Text(text.unwrap_or_else(|| value.to_string()))
    }

    /// What holds of it while the entry writes nothing, when something
    /// does: what `preset`, the server Cox knows, says, or what Cox
    /// goes by for every server.
    fn default(self, preset: Option<&Preset>) -> Option<String> {
        match (self, preset.map(|preset| &preset.how)) {
            (Self::Url, Some(How::Remote(url))) => Some((*url).to_owned()),
            (Self::Command, Some(How::Local(program, _))) => Some((*program).to_owned()),
            (Self::Args, Some(How::Local(_, args))) => {
                let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
                Some(line::joined(&args))
            }
            (Self::Redirect, _) => Some(REDIRECT.to_owned()),
            _ => None,
        }
    }

    /// Writes `typed`, what the human typed of it, into `entry`, or
    /// takes it out when that is nothing.
    fn set(self, entry: &mut Map<String, Value>, typed: &str) -> Result<(), Unchanged> {
        let typed = typed.trim();
        let words = || line::split(typed).map_err(|why| Unchanged::Flawed(Flaw::new(why)));
        let value = match self {
            _ if typed.is_empty() => None,
            Self::Url | Self::ClientId | Self::ClientSecret | Self::Redirect | Self::Command => {
                Some(json!(typed))
            }
            Self::Scopes => {
                let scopes: Vec<&str> = typed
                    .split([' ', ','])
                    .filter(|scope| !scope.is_empty())
                    .collect();
                Some(json!(scopes))
            }
            Self::Args => Some(json!(words()?)),
            Self::Env => {
                let mut env = Map::new();
                for word in words()? {
                    let Some((name, value)) =
                        word.split_once('=').filter(|(name, _)| !name.is_empty())
                    else {
                        return Err(Unchanged::Flawed(Flaw(format!(
                            "`{word}` is not a variable as `NAME=value`."
                        ))));
                    };
                    env.insert(name.to_owned(), json!(value));
                }
                Some(Value::Object(env))
            }
        };
        let Some(key) = self.of_oauth() else {
            match value {
                Some(value) => entry.insert(self.of_entry().to_owned(), value),
                None => entry.remove(self.of_entry()),
            };
            return Ok(());
        };
        let mut oauth = match entry.remove("oauth") {
            Some(Value::Object(oauth)) => oauth,
            _ => Map::new(),
        };
        match value {
            Some(value) => oauth.insert(key.to_owned(), value),
            None => oauth.remove(key),
        };
        // A secret is of the client it was given with.
        if self == Self::ClientId && !oauth.contains_key(key) {
            oauth.remove("client_secret");
        }
        if !oauth.is_empty() {
            entry.insert("oauth".to_owned(), Value::Object(oauth));
        }
        Ok(())
    }
}

/// One field of `Override`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: Key,
    /// What the entry writes of it.
    pub written: Written,
    /// What holds while it writes nothing, when something does.
    pub default: Option<String>,
}

/// What an entry writes of a [`Key`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    Nothing,
    /// This, as the human would type it.
    Text(String),
    /// A secret, which is kept and never shown.
    Secret,
}

/// One thing the human changes of a server on the settings screen (see
/// [`Listing::change`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Turns it on, or off: off keeps all else of it.
    Enable(bool),
    /// Which chats get it.
    Chats(Seats),
    /// The patterns of the tools called without asking.
    Allow(Vec<String>),
    /// What the human typed of `Key`; nothing takes the key out, back
    /// to what the catalog, or Cox, says.
    Set(Key, String),
    /// The program that runs as its `command`, by its whole path, or,
    /// with `None`, the first found again.
    Binary(Option<PathBuf>),
    /// Lists a server of the human's own, reached as `what` says: an
    /// address, or a program and what it is run with, on one line.
    Add { what: String },
    /// Takes its entry out: a server Cox knows is then as one never
    /// turned on.
    Remove,
}

impl Change {
    /// Makes the change in `entry`, the object of the server.
    fn apply(self, entry: &mut Map<String, Value>) -> Result<(), Unchanged> {
        match self {
            Self::Enable(true) => {
                entry.remove("off");
            }
            Self::Enable(false) => {
                entry.insert("off".to_owned(), json!(true));
            }
            Self::Chats(seats) => match seats.listed() {
                Some(chats) => {
                    entry.insert("chats".to_owned(), json!(chats));
                }
                None => {
                    entry.remove("chats");
                }
            },
            Self::Allow(patterns) => set_or_remove(entry, "allow", &patterns, patterns.is_empty()),
            Self::Set(key, typed) => key.set(entry, &typed)?,
            Self::Binary(Some(binary)) => {
                entry.insert("binary".to_owned(), json!(binary));
            }
            Self::Binary(None) => {
                entry.remove("binary");
            }
            Self::Add { what } => {
                let what = what.trim();
                if what.starts_with("http://") || what.starts_with("https://") {
                    Key::Url.set(entry, what)?;
                } else {
                    let words =
                        line::split(what).map_err(|why| Unchanged::Flawed(Flaw::new(why)))?;
                    let (command, args) = words.split_first().ok_or_else(|| {
                        Unchanged::Flawed(Flaw::new("Give its address, or the program it runs."))
                    })?;
                    entry.insert("command".to_owned(), json!(command));
                    set_or_remove(entry, "args", &args, args.is_empty());
                }
            }
            Self::Remove => {}
        }
        Ok(())
    }
}

/// Why a change was not made, in the human's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unchanged {
    /// The entry would not read: why.
    Flawed(Flaw),
    /// A server is listed by the name of the one to add already.
    Listed(String),
    /// The name of the one to add is that of a server Cox knows.
    Known(String),
    /// No server is listed by the name.
    Unlisted(String),
}

impl fmt::Display for Unchanged {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flawed(flaw) => flaw.fmt(formatter),
            Self::Listed(name) => write!(formatter, "A server is named {name} already."),
            Self::Known(name) => {
                write!(
                    formatter,
                    "{name} is in the list already: turn it on there."
                )
            }
            Self::Unlisted(name) => write!(formatter, "mcp.json lists no server named {name}."),
        }
    }
}

/// A server's name: what the agent names its tools after, the file of
/// its tokens, and its socket. Lowercase ASCII letters, digits, `-` and
/// `_`, at most 32, and neither `cox` nor `stage`, which are Cox's own.
/// No capitals, as two names that differ only by them are one file where
/// the tokens are kept on a Mac.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// `name`, if a server can be named so.
    ///
    /// # Errors
    ///
    /// With why it cannot.
    pub fn parse(name: &str) -> Result<Self, Flaw> {
        let spelled = !name.is_empty()
            && name.len() <= NAME_AT_MOST
            && name
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'));
        if !spelled {
            return Err(Flaw(format!(
                "Its name is not {NAME_AT_MOST} or fewer of lowercase ASCII letters, digits, \
                 `-` and `_`."
            )));
        }
        if COXS_OWN.contains(&name) {
            return Err(Flaw(format!("`{name}` is the name of Cox's own tools.")));
        }
        Ok(Self(name.to_owned()))
    }

    /// The name as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Which chats get a server: `"chats": "all"` (or absent), or a list of
/// `"project"`, `"home"`, `"standing"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seats {
    /// The chats of the projects.
    pub project: bool,
    /// Cox's own chats, in no project.
    pub home: bool,
    /// The standing thread.
    pub standing: bool,
}

impl Seats {
    /// Every chat.
    pub const ALL: Self = Self {
        project: true,
        home: true,
        standing: true,
    };

    /// The seats `chats`, an entry's value of that name, says.
    fn parse(chats: Option<&Value>) -> Result<Self, Flaw> {
        let flaw = || {
            Flaw::new(
                "Its `chats` is neither \"all\" nor a list of \"project\", \"home\" and \"standing\".",
            )
        };
        let listed = match chats {
            None => return Ok(Self::ALL),
            Some(Value::String(all)) if all == "all" => return Ok(Self::ALL),
            Some(listed) => texts(listed).ok_or_else(flaw)?,
        };
        let mut seats = Self {
            project: false,
            home: false,
            standing: false,
        };
        for seat in listed {
            match seat.as_str() {
                "project" => seats.project = true,
                "home" => seats.home = true,
                "standing" => seats.standing = true,
                _ => return Err(flaw()),
            }
        }
        Ok(seats)
    }

    /// Whether a chat that sits at `seat` gets the server.
    #[must_use]
    pub fn has(self, seat: Seat) -> bool {
        match seat {
            Seat::Project => self.project,
            Seat::Home => self.home,
            Seat::Standing => self.standing,
        }
    }

    /// The seats as `chats` lists them, or `None` for every chat, which
    /// leaving `chats` out says.
    fn listed(self) -> Option<Vec<&'static str>> {
        if self == Self::ALL {
            return None;
        }
        let seats = [
            (self.project, "project"),
            (self.home, "home"),
            (self.standing, "standing"),
        ];
        Some(
            seats
                .into_iter()
                .filter_map(|(has, seat)| has.then_some(seat))
                .collect(),
        )
    }
}

/// The tools of a server that are called without asking the human:
/// `"allow"`, a list of patterns of tools' names as the server lists
/// them, where `*` stands for any run of characters, so that `["*"]` is
/// every tool. Absent, or empty, it is none: a tool no pattern matches
/// is asked of the human. It holds in every chat that gets the server,
/// after the `reject` patterns of the chat's setup had their say (see
/// [`crate::agent::setup`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Allowed(Vec<String>);

impl Allowed {
    /// The tools `allow`, an entry's value of that name, says.
    fn parse(allow: Option<&Value>) -> Result<Self, Flaw> {
        let Some(allow) = allow else {
            return Ok(Self::default());
        };
        texts(allow)
            .filter(|patterns| patterns.iter().all(|pattern| !pattern.is_empty()))
            .map(Self)
            .ok_or_else(|| Flaw::new("Its `allow` is not a list of patterns of tools' names."))
    }

    /// Whether a call of the tool the server lists as `tool` is allowed
    /// without asking.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        self.0.iter().any(|pattern| matches(pattern, tool))
    }

    /// The patterns, as `allow` lists them.
    #[must_use]
    pub fn patterns(&self) -> &[String] {
        &self.0
    }
}

/// A secret of `mcp.json`, or a token. Its `Debug` says only that it is
/// one, so that no log holds it by accident.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// `secret`, kept from what is logged.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// The secret itself, for where it is sent or written.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(…)")
    }
}

/// Why an entry cannot be told, in the human's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flaw(pub String);

impl Flaw {
    fn new(why: &str) -> Self {
        Self(why.to_owned())
    }
}

impl fmt::Display for Flaw {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Where `mcp.json` is.
fn file() -> anyhow::Result<PathBuf> {
    crate::storage::path(crate::storage::Kept::Mcp)
        .context("there is no place to keep the MCP servers")
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::testing::TempDir;

    fn parsed(value: &Value) -> Result<Entry, Flaw> {
        Entry::parse("server", value)
    }

    fn remote(value: &Value) -> Remote {
        match parsed(value).unwrap().kind {
            Kind::Remote(remote) => remote,
            Kind::Stdio(stdio) => panic!("a program: {stdio:?}"),
        }
    }

    /// An `mcp.json` in a folder of the test's own, readable by others,
    /// that lists Slack with a note Cox does not know, beside a key Cox
    /// does not know either, and its path.
    fn listing_file() -> (TempDir, PathBuf) {
        let folder = TempDir::new();
        let file = folder.join("mcp.json");
        let listed = json!({
            "version": 1,
            "mcpServers": {
                "slack": {
                    "url": "https://mcp.slack.com/mcp",
                    "oauth": { "client_id": "1.2", "client_secret": "shh", "audience": "x" },
                    "note": "mine",
                },
            },
        });
        fs::write(&file, listed.to_string()).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        (folder, file)
    }

    fn mode(file: &Path) -> u32 {
        fs::metadata(file).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_remote_server_is_read_with_its_client_and_the_redirect_all_share() {
        let entry = parsed(&json!({
            "url": "https://mcp.slack.com/mcp",
            "oauth": { "client_id": "1.2", "client_secret": "shh" },
        }))
        .unwrap();

        assert_eq!(entry.name.as_str(), "server");
        assert_eq!(entry.chats, Seats::ALL);
        assert_eq!(entry.allow, Allowed::default());
        let Kind::Remote(remote) = entry.kind else {
            panic!("no remote server");
        };
        assert_eq!(remote.url.as_str(), "https://mcp.slack.com/mcp");
        assert_eq!(
            remote.client,
            Client::Given {
                id: "1.2".to_owned(),
                secret: Some(Secret::new("shh")),
            }
        );
        assert_eq!(remote.scopes, None);
        assert_eq!(
            remote.redirect,
            Redirect::Loopback {
                url: url::Url::parse("http://localhost:8271/callback").unwrap(),
                port: 8271,
            }
        );
    }

    #[test]
    fn a_redirect_elsewhere_is_one_coxd_does_not_listen_on() {
        let listens = |redirect: &str| {
            let remote = remote(&json!({
                "url": "https://example.com/mcp",
                "oauth": { "client_id": "id", "redirect": redirect },
            }));
            matches!(remote.redirect, Redirect::Loopback { .. })
        };

        assert!(listens("http://localhost:8080/callback"));
        assert!(listens("http://127.0.0.1:8080/"));
        assert!(!listens("https://example.com/back"));
        assert!(!listens("https://localhost:8080/back"), "coxd has no TLS");
        assert!(!listens("http://example.com/back"));
    }

    #[test]
    fn a_server_with_no_client_id_is_one_cox_is_to_register_with() {
        let remote = remote(&json!({ "url": "https://example.com/mcp" }));

        assert_eq!(remote.client, Client::Registers);
    }

    #[test]
    fn a_program_is_read_with_its_arguments_and_environment() {
        let entry = parsed(&json!({
            "command": "npx",
            "args": ["-y", "server-github"],
            "env": { "GITHUB_TOKEN": "t" },
            "chats": ["standing", "home"],
        }))
        .unwrap();

        assert_eq!(
            entry.kind,
            Kind::Stdio(Stdio {
                command: "npx".to_owned(),
                args: vec!["-y".to_owned(), "server-github".to_owned()],
                env: BTreeMap::from([("GITHUB_TOKEN".to_owned(), "t".to_owned())]),
                binary: None,
            })
        );
        assert!(entry.chats.has(Seat::Standing));
        assert!(entry.chats.has(Seat::Home));
        assert!(!entry.chats.has(Seat::Project));
    }

    #[test]
    fn an_entry_that_cannot_be_told_says_why() {
        let flawed = |value: Value| parsed(&value).unwrap_err().0;

        assert!(flawed(json!("npx")).contains("not an object"));
        assert!(flawed(json!({})).contains("neither"));
        assert!(flawed(json!({ "url": "https://a.example", "command": "npx" })).contains("both"));
        assert!(flawed(json!({ "url": "mcp.slack.com" })).contains("no address"));
        assert!(flawed(json!({ "url": "http://example.com/mcp" })).contains("this Mac"));
        assert!(flawed(json!({ "url": "https://a.example", "oauth": [] })).contains("`oauth`"));
        assert!(
            flawed(json!({ "url": "https://a.example", "oauth": { "client_secret": "s" } }))
                .contains("no `client_id`")
        );
        assert!(
            flawed(json!({ "url": "https://a.example", "oauth": { "scopes": "a b" } }))
                .contains("`oauth.scopes`")
        );
        assert!(
            flawed(json!({ "url": "https://a.example", "oauth": { "redirect": "cox://back" } }))
                .contains("`oauth.redirect`")
        );
        assert!(flawed(json!({ "command": ["npx"] })).contains("`command`"));
        assert!(flawed(json!({ "command": "bin/server" })).contains("does not start at `/`"));
        assert!(flawed(json!({ "command": "./server" })).contains("does not start at `/`"));
        assert!(flawed(json!({ "command": "npx", "args": "-y" })).contains("`args`"));
        assert!(flawed(json!({ "command": "npx", "env": { "A": 1 } })).contains("`env`"));
        assert!(flawed(json!({ "command": "npx", "chats": ["phone"] })).contains("`chats`"));
        assert!(flawed(json!({ "command": "npx", "allow": "*" })).contains("`allow`"));
        assert!(flawed(json!({ "command": "npx", "allow": ["read_*", 1] })).contains("`allow`"));
        assert!(flawed(json!({ "command": "npx", "allow": [""] })).contains("`allow`"));
    }

    #[test]
    fn the_tools_a_pattern_of_allow_matches_are_allowed_and_no_other() {
        let allow = |allow: Value| {
            parsed(&json!({ "command": "npx", "allow": allow }))
                .unwrap()
                .allow
        };

        let reads = allow(json!(["slack_read_*", "slack_search_*"]));
        assert!(reads.allows("slack_read_channel"));
        assert!(reads.allows("slack_search_public"));
        assert!(!reads.allows("slack_send_message"));
        assert!(!reads.allows("read_channel"), "the whole name is matched");
        assert!(allow(json!(["*"])).allows("slack_send_message"));
        assert!(!allow(json!([])).allows("slack_read_channel"));
        let none = parsed(&json!({ "command": "npx" })).unwrap().allow;
        assert!(!none.allows("slack_read_channel"));
    }

    #[test]
    fn a_server_is_named_with_what_a_socket_and_a_file_can_be() {
        let named = |name: &str| Entry::parse(name, &json!({ "command": "npx" })).is_ok();

        assert!(named("slack"));
        assert!(named("git_hub-2"));
        assert!(named(&"a".repeat(32)));
        assert!(!named(&"a".repeat(33)));
        assert!(!named(""));
        assert!(!named("../slack"));
        assert!(!named("my server"));
        assert!(!named("Slack"), "one file with `slack` on a Mac");
        assert!(!named("cox"), "Cox's own tools");
        assert!(!named("stage"), "the stage's tools");
    }

    #[test]
    fn a_local_server_may_be_reached_without_tls() {
        assert!(parsed(&json!({ "url": "http://127.0.0.1:9000/mcp" })).is_ok());
        assert!(parsed(&json!({ "url": "http://localhost:9000/mcp" })).is_ok());
    }

    #[test]
    fn a_secret_is_not_said_when_it_is_printed() {
        let remote = remote(&json!({
            "url": "https://example.com/mcp",
            "oauth": { "client_id": "id", "client_secret": "hunter2" },
        }));

        assert!(!format!("{remote:?}").contains("hunter2"));
    }

    #[test]
    fn no_file_lists_no_servers() {
        let folder = TempDir::new();

        let listing = Listing::read_from(&folder.join("mcp.json")).unwrap();

        assert_eq!(listing.entries(), []);
    }

    #[test]
    fn one_entrys_flaw_hides_no_other() {
        let folder = TempDir::new();
        let file = folder.join("mcp.json");
        let listed = json!({ "mcpServers": { "bad": {}, "good": { "command": "npx" } } });
        fs::write(&file, listed.to_string()).unwrap();

        let entries = Listing::read_from(&file).unwrap().entries();

        assert_eq!(entries.len(), 2);
        assert!(entries[0].1.is_err());
        assert!(entries[1].1.is_ok());
    }

    #[test]
    fn a_file_others_may_read_is_made_the_humans_alone_as_it_is_read() {
        let (_folder, file) = listing_file();

        Listing::read_from(&file).unwrap();

        assert_eq!(mode(&file), 0o600);
    }

    #[test]
    fn a_server_changed_keeps_what_cox_does_not_know_and_is_kept_for_the_human_alone() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();
        let changed = Entry::parse(
            "slack-work",
            &json!({
                "url": "https://mcp.slack.com/mcp",
                "oauth": { "client_id": "3.4", "redirect": "http://localhost:8080/callback" },
                "chats": ["standing"],
                "allow": ["slack_read_*"],
            }),
        )
        .unwrap();

        listing.set(Some("slack"), &changed).unwrap();
        listing.keep_in(&file).unwrap();

        assert_eq!(mode(&file), 0o600);
        let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            kept,
            json!({
                "version": 1,
                "mcpServers": {
                    "slack-work": {
                        "url": "https://mcp.slack.com/mcp",
                        "oauth": {
                            "client_id": "3.4",
                            "redirect": "http://localhost:8080/callback",
                            "audience": "x",
                        },
                        "chats": ["standing"],
                        "allow": ["slack_read_*"],
                        "note": "mine",
                    },
                },
            })
        );
        assert_eq!(
            Listing::read_from(&file).unwrap().entries(),
            [("slack-work".to_owned(), Ok(changed))]
        );
    }

    #[test]
    fn a_server_made_a_program_says_nothing_of_the_remote_one_it_was() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();
        let program = Entry::parse("slack", &json!({ "command": "slack-mcp" })).unwrap();

        listing.set(Some("slack"), &program).unwrap();

        assert_eq!(
            listing.servers["slack"],
            json!({ "command": "slack-mcp", "note": "mine" })
        );
    }

    #[test]
    fn what_leaving_out_says_is_left_out() {
        let mut listing = Listing::default();
        let entry = Entry::parse(
            "open",
            &json!({
                "url": "https://example.com/mcp",
                "oauth": { "redirect": "http://localhost:8271/callback" },
                "chats": "all",
                "allow": [],
            }),
        )
        .unwrap();

        listing.set(None, &entry).unwrap();

        assert_eq!(
            listing.servers["open"],
            json!({ "url": "https://example.com/mcp" })
        );
    }

    #[test]
    fn a_server_cannot_take_the_name_of_another() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();
        let other = Entry::parse("slack", &json!({ "command": "npx" })).unwrap();
        let github = Entry::parse("github", &json!({ "command": "npx" })).unwrap();
        listing.set(None, &github).unwrap();

        assert!(listing.set(None, &other).is_err());
        assert!(listing.set(Some("github"), &other).is_err());

        assert_eq!(listing.entries().len(), 2);
    }

    #[test]
    fn a_server_removed_is_no_longer_listed() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();

        listing.remove("slack");
        listing.keep_in(&file).unwrap();

        assert_eq!(Listing::read_from(&file).unwrap().entries(), []);
    }

    /// The `mcp.json` of someone who wrote it before Cox knew any
    /// server: Slack with a client of their own, a program, and an entry
    /// Cox cannot read.
    fn of_today() -> Value {
        json!({
            "mcpServers": {
                "slack": {
                    "url": "https://mcp.slack.com/mcp",
                    "oauth": { "client_id": "1.2", "client_secret": "shh" },
                    "chats": ["standing", "home"],
                    "allow": ["slack_read_*"],
                },
                "github": {
                    "command": "npx",
                    "args": ["-y", "@modelcontextprotocol/server-github"],
                    "env": { "GITHUB_TOKEN": "t" },
                },
                "broken": { "args": ["-y"] },
            },
        })
    }

    fn listing(listed: &Value) -> Listing {
        let Value::Object(servers) = listed["mcpServers"].clone() else {
            panic!("no servers");
        };
        Listing {
            servers,
            rest: Map::new(),
        }
    }

    #[test]
    fn every_server_cox_knows_reads_from_an_entry_that_says_nothing() {
        let mut names = std::collections::HashSet::new();
        for preset in catalog::CATALOG {
            let entry = Entry::parse(preset.name, &json!({})).unwrap_or_else(|flaw| {
                panic!("{} does not read: {flaw}", preset.name);
            });
            assert!(names.insert(preset.name), "{} is twice", preset.name);
            assert!(!entry.off);
            assert_eq!(
                entry.reach,
                Reach::Catalog(Known {
                    title: preset.title,
                    sub: preset.sub
                })
            );
            match (&preset.how, entry.kind) {
                (How::Remote(url), Kind::Remote(remote)) => {
                    assert_eq!(remote.url.scheme(), "https", "{url}");
                    assert_eq!(remote.client, Client::Registers);
                }
                (How::Local(program, args), Kind::Stdio(stdio)) => {
                    assert_eq!(stdio.command, *program);
                    assert_eq!(stdio.args, *args);
                }
                (how, kind) => panic!("{how:?} read as {kind:?}"),
            }
        }
    }

    #[test]
    fn an_entry_of_a_server_cox_knows_lays_the_humans_choices_over_the_catalog() {
        let notion = Entry::parse(
            "notion",
            &json!({
                "off": true,
                "chats": ["project"],
                "allow": ["search_*"],
                "oauth": { "client_id": "mine", "scopes": ["read"] },
            }),
        )
        .unwrap();
        assert!(notion.off);
        assert!(!notion.chats.has(Seat::Home));
        assert!(notion.allow.allows("search_pages"));
        let Kind::Remote(remote) = notion.kind else {
            panic!("no remote server");
        };
        assert_eq!(remote.url.as_str(), "https://mcp.notion.com/mcp");
        assert_eq!(
            remote.client,
            Client::Given {
                id: "mine".to_owned(),
                secret: None
            }
        );
        assert_eq!(remote.scopes, Some(vec!["read".to_owned()]));

        let playwright = Entry::parse(
            "playwright",
            &json!({ "args": ["-y", "@playwright/mcp@latest", "--headless"], "env": { "A": "b" } }),
        )
        .unwrap();
        let Kind::Stdio(stdio) = playwright.kind else {
            panic!("no program");
        };
        assert_eq!(stdio.command, "npx");
        assert_eq!(stdio.args, ["-y", "@playwright/mcp@latest", "--headless"]);
        assert_eq!(stdio.env["A"], "b");
    }

    #[test]
    fn an_entry_written_before_cox_knew_its_server_reads_as_it_did() {
        let entries = listing(&of_today()).entries();
        let entry = |name: &str| {
            let found = entries.iter().find(|(listed, _)| listed == name);
            found.unwrap().1.clone()
        };

        // Slack is a server Cox knows, and the entry's own address and
        // client are what it goes by.
        let slack = entry("slack").unwrap();
        assert!(!slack.off);
        assert!(matches!(slack.reach, Reach::Overridden(known) if known.title == "Slack"));
        assert!(slack.chats.has(Seat::Standing) && !slack.chats.has(Seat::Project));
        assert!(slack.allow.allows("slack_read_channel"));
        assert_eq!(
            slack.kind,
            Kind::Remote(Remote {
                url: url::Url::parse("https://mcp.slack.com/mcp").unwrap(),
                client: Client::Given {
                    id: "1.2".to_owned(),
                    secret: Some(Secret::new("shh")),
                },
                scopes: None,
                redirect: Redirect::parse(REDIRECT).unwrap(),
            })
        );

        // GitHub's is remote in the catalog, and the entry's program is
        // what runs.
        let github = entry("github").unwrap();
        assert!(matches!(github.reach, Reach::Overridden(_)));
        assert_eq!(
            github.kind,
            Kind::Stdio(Stdio {
                command: "npx".to_owned(),
                args: vec![
                    "-y".to_owned(),
                    "@modelcontextprotocol/server-github".to_owned()
                ],
                env: BTreeMap::from([("GITHUB_TOKEN".to_owned(), "t".to_owned())]),
                binary: None,
            })
        );

        assert!(entry("broken").unwrap_err().0.contains("neither"));
        let custom = Entry::parse("in-house", &json!({ "command": "in-house-mcp" })).unwrap();
        assert_eq!(custom.reach, Reach::Own);
    }

    #[test]
    fn an_entry_whose_off_is_no_switch_cannot_be_told() {
        let flaw = Entry::parse("notion", &json!({ "off": "yes" })).unwrap_err();

        assert!(flaw.0.contains("`off`"), "{flaw}");
    }

    #[test]
    fn looking_at_a_file_changes_nothing_of_it() {
        let folder = TempDir::new();
        let file = folder.join("mcp.json");
        let written = serde_json::to_string_pretty(&of_today()).unwrap();
        fs::write(&file, &written).unwrap();

        let listing = Listing::read_from(&file).unwrap();
        let shown = listing.catalog();
        for (name, _) in &shown {
            let _ = listing.fields(name);
        }

        assert_eq!(fs::read_to_string(&file).unwrap(), written);
        // The servers Cox knows that the file does not list are shown
        // after its own, turned off, and are not written by being shown.
        assert_eq!(shown.len(), 3 + catalog::CATALOG.len() - 2);
        let notion = shown.iter().find(|(name, _)| name == "notion").unwrap();
        assert!(notion.1.as_ref().unwrap().off);
        assert!(!listing.lists("notion"));
    }

    #[test]
    fn a_server_cox_knows_is_listed_by_what_the_human_chooses_of_it_and_no_more() {
        let mut listing = Listing::default();

        listing.change("notion", Change::Enable(true)).unwrap();
        assert_eq!(listing.servers["notion"], json!({}));

        // What is chosen of one never turned on does not turn it on.
        let projects = Seats {
            project: true,
            home: false,
            standing: false,
        };
        listing.change("linear", Change::Chats(projects)).unwrap();
        assert_eq!(
            listing.servers["linear"],
            json!({ "off": true, "chats": ["project"] })
        );
        listing.change("linear", Change::Enable(true)).unwrap();
        listing.change("linear", Change::Enable(true)).unwrap();
        assert_eq!(listing.servers["linear"], json!({ "chats": ["project"] }));

        listing.change("notion", Change::Enable(false)).unwrap();
        let allow = Change::Allow(vec!["search_*".to_owned()]);
        listing.change("notion", allow).unwrap();
        assert_eq!(
            listing.servers["notion"],
            json!({ "off": true, "allow": ["search_*"] })
        );
        listing.change("notion", Change::Remove).unwrap();
        assert!(!listing.lists("notion"));
    }

    #[test]
    fn a_change_is_of_one_key_and_leaves_what_cox_does_not_know() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();
        let set = |key, typed: &str| Change::Set(key, typed.to_owned());

        listing.change("slack", Change::Enable(false)).unwrap();
        listing.change("slack", set(Key::ClientId, "3.4")).unwrap();
        listing
            .change("slack", set(Key::Scopes, "search:read, chat:write"))
            .unwrap();
        listing
            .change(
                "slack",
                set(Key::Redirect, "http://localhost:8080/callback"),
            )
            .unwrap();

        assert_eq!(
            listing.servers["slack"],
            json!({
                "url": "https://mcp.slack.com/mcp",
                "oauth": {
                    "client_id": "3.4",
                    "client_secret": "shh",
                    "audience": "x",
                    "scopes": ["search:read", "chat:write"],
                    "redirect": "http://localhost:8080/callback",
                },
                "note": "mine",
                "off": true,
            })
        );

        // Emptied, a key is taken out; a client's secret goes with its id;
        // with its address gone, Slack is reached as the catalog says.
        listing.change("slack", set(Key::Scopes, "")).unwrap();
        listing.change("slack", set(Key::Redirect, " ")).unwrap();
        listing.change("slack", set(Key::ClientId, "")).unwrap();
        listing.change("slack", set(Key::Url, "")).unwrap();
        assert_eq!(
            listing.servers["slack"],
            json!({ "oauth": { "audience": "x" }, "note": "mine", "off": true })
        );
        let slack = Entry::parse("slack", &listing.servers["slack"]).unwrap();
        assert!(matches!(slack.reach, Reach::Catalog(_)));
    }

    #[test]
    fn a_programs_arguments_and_variables_are_typed_as_a_shell_takes_them() {
        let mut listing = listing(&of_today());
        let set = |key, typed: &str| Change::Set(key, typed.to_owned());

        listing
            .change("github", set(Key::Args, "-y 'a server' --flag"))
            .unwrap();
        listing
            .change("github", set(Key::Env, "GITHUB_TOKEN=t2 NAME='a b'"))
            .unwrap();

        assert_eq!(
            listing.servers["github"],
            json!({
                "command": "npx",
                "args": ["-y", "a server", "--flag"],
                "env": { "GITHUB_TOKEN": "t2", "NAME": "a b" },
            })
        );
        let unnamed = listing.change("github", set(Key::Env, "=x")).unwrap_err();
        assert!(unnamed.to_string().contains("NAME=value"), "{unnamed}");
    }

    #[test]
    fn a_change_that_would_leave_an_entry_cox_cannot_read_is_not_made() {
        let mut listing = listing(&of_today());
        let before = listing.clone();
        let set = |key, typed: &str| Change::Set(key, typed.to_owned());

        let refused = [
            listing.change("slack", set(Key::Url, "mcp.slack.com")),
            listing.change("slack", set(Key::Command, "npx")),
            listing.change("slack", set(Key::Redirect, "cox://back")),
            listing.change("github", set(Key::Command, "./server")),
            listing.change("github", set(Key::Args, "'unclosed")),
            listing.change("nowhere", Change::Enable(true)),
        ];

        assert!(refused.iter().all(Result::is_err), "{refused:?}");
        assert_eq!(listing, before);
        assert_eq!(
            refused[0],
            Err(Unchanged::Flawed(Flaw::new("Its `url` is no address.")))
        );
    }

    #[test]
    fn an_entry_cox_cannot_read_is_mended_a_key_at_a_time() {
        let mut listing = listing(&of_today());
        assert_eq!(
            listing
                .fields("broken")
                .iter()
                .map(|field| field.key)
                .collect::<Vec<_>>(),
            [Key::Url, Key::Command]
        );

        listing.change("broken", Change::Enable(false)).unwrap();
        assert!(Entry::parse("broken", &listing.servers["broken"]).is_err());
        let command = Change::Set(Key::Command, "files-mcp".to_owned());
        listing.change("broken", command).unwrap();

        assert_eq!(
            listing.servers["broken"],
            json!({ "args": ["-y"], "off": true, "command": "files-mcp" })
        );
        assert!(Entry::parse("broken", &listing.servers["broken"]).is_ok());
    }

    #[test]
    fn a_server_of_the_humans_own_is_added_by_its_address_or_its_command() {
        let mut listing = listing(&of_today());
        let add = |what: &str| Change::Add {
            what: what.to_owned(),
        };

        listing
            .change("in-house", add(" https://mcp.example.com/mcp "))
            .unwrap();
        listing.change("files", add("npx -y 'files mcp'")).unwrap();
        listing.change("bare", add("files-mcp")).unwrap();

        assert_eq!(
            listing.servers["in-house"],
            json!({ "url": "https://mcp.example.com/mcp" })
        );
        assert_eq!(
            listing.servers["files"],
            json!({ "command": "npx", "args": ["-y", "files mcp"] })
        );
        assert_eq!(listing.servers["bare"], json!({ "command": "files-mcp" }));
        assert_eq!(
            listing.change("files", add("npx")),
            Err(Unchanged::Listed("files".to_owned()))
        );
        assert_eq!(
            listing.change("notion", add("https://example.com/mcp")),
            Err(Unchanged::Known("notion".to_owned()))
        );
        assert!(listing.change("My Server", add("npx")).is_err());
        assert!(listing.change("empty", add("  ")).is_err());
        assert!(
            listing
                .change("plain", add("http://example.com/mcp"))
                .is_err()
        );
        assert!(!listing.lists("plain"));
    }

    #[test]
    fn override_shows_what_an_entry_writes_and_what_holds_where_it_writes_nothing() {
        let listing = listing(&of_today());
        let shown = |name: &str| -> Vec<(Key, Written, Option<String>)> {
            let fields = listing.fields(name);
            fields
                .into_iter()
                .map(|field| (field.key, field.written, field.default))
                .collect()
        };
        let text = |text: &str| Written::Text(text.to_owned());

        assert_eq!(
            shown("slack"),
            [
                (Key::Url, text("https://mcp.slack.com/mcp"), None),
                (Key::ClientId, text("1.2"), None),
                (Key::ClientSecret, Written::Secret, None),
                (Key::Redirect, Written::Nothing, Some(REDIRECT.to_owned())),
                (Key::Scopes, Written::Nothing, None),
            ]
        );
        assert_eq!(
            shown("github"),
            [
                (Key::Command, text("npx"), None),
                (
                    Key::Args,
                    text("-y @modelcontextprotocol/server-github"),
                    None
                ),
                (Key::Env, text("GITHUB_TOKEN=t"), None),
            ]
        );
        assert_eq!(
            shown("notion")[0],
            (
                Key::Url,
                Written::Nothing,
                Some("https://mcp.notion.com/mcp".to_owned())
            )
        );
        assert_eq!(
            shown("playwright"),
            [
                (Key::Command, Written::Nothing, Some("npx".to_owned())),
                (
                    Key::Args,
                    Written::Nothing,
                    Some("-y @playwright/mcp@latest".to_owned())
                ),
                (Key::Env, Written::Nothing, None),
            ]
        );
    }

    #[test]
    fn a_file_that_does_not_list_servers_cannot_be_read() {
        let (_folder, file) = listing_file();
        fs::write(&file, r#"{ "mcpServers": [] }"#).unwrap();
        assert!(Listing::read_from(&file).is_err());

        fs::write(&file, "[]").unwrap();
        assert!(Listing::read_from(&file).is_err());
    }

    #[test]
    fn the_program_chosen_is_one_key_of_the_entry_and_a_whole_path() {
        let mut listing =
            listing(&json!({ "mcpServers": { "mine": { "command": "npx", "args": ["x"] } } }));
        let chosen = PathBuf::from("/opt/homebrew/bin/npx");

        listing
            .change("mine", Change::Binary(Some(chosen.clone())))
            .unwrap();
        listing
            .change("playwright", Change::Binary(Some(chosen.clone())))
            .unwrap();

        assert_eq!(
            Value::Object(listing.servers.clone()),
            json!({
                "mine": { "command": "npx", "args": ["x"], "binary": "/opt/homebrew/bin/npx" },
                "playwright": { "off": true, "binary": "/opt/homebrew/bin/npx" },
            })
        );
        for name in ["mine", "playwright"] {
            let entry = Entry::parse(name, &listing.servers[name]);
            let Ok(Kind::Stdio(stdio)) = entry.map(|entry| entry.kind) else {
                panic!("{name} is no program");
            };
            assert_eq!(stdio.binary.as_ref(), Some(&chosen));
        }

        listing.change("mine", Change::Binary(None)).unwrap();
        assert_eq!(
            listing.servers["mine"],
            json!({ "command": "npx", "args": ["x"] })
        );
        let relative = Entry::parse("mine", &json!({ "command": "npx", "binary": "bin/npx" }));
        assert!(relative.unwrap_err().to_string().contains("`binary`"));
    }

    #[test]
    fn the_program_chosen_goes_once_the_command_names_another() {
        let chosen = "/opt/homebrew/bin/npx";
        let mut listing = listing(&json!({ "mcpServers": {
            "mine": { "command": "npx", "binary": chosen },
            "playwright": { "binary": chosen },
        } }));
        let command = |typed: &str| Change::Set(Key::Command, typed.to_owned());

        // The same program, said by its path, is the one chosen of.
        listing.change("mine", command("/usr/bin/npx")).unwrap();
        assert_eq!(listing.servers["mine"]["binary"], chosen);
        listing.change("mine", command("uvx")).unwrap();
        assert_eq!(listing.servers["mine"], json!({ "command": "uvx" }));

        // What the catalog names is what an entry that names none runs.
        listing.change("playwright", command("uvx")).unwrap();
        assert_eq!(listing.servers["playwright"], json!({ "command": "uvx" }));
        let uvx = Change::Binary(Some(PathBuf::from("/opt/homebrew/bin/uvx")));
        listing.change("playwright", uvx.clone()).unwrap();
        listing.change("playwright", command("")).unwrap();
        assert_eq!(listing.servers["playwright"], json!({}));

        // No program of another name is chosen, and one written by hand
        // is no choice.
        let other = listing.change("playwright", uvx).unwrap_err();
        assert!(matches!(other, Unchanged::Flawed(_)), "{other:?}");
        let stale = Entry::parse("mine", &json!({ "command": "uvx", "binary": chosen }));
        let Ok(Kind::Stdio(stdio)) = stale.map(|entry| entry.kind) else {
            panic!("it is a program");
        };
        assert_eq!(stdio.binary, None);
    }
}
