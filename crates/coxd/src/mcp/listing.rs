//! `mcp.json`: the MCP servers the human lists, by hand or on the
//! settings screen, each read into what it is (see [`Entry`]), or why it
//! cannot be told (see [`Flaw`]). coxd only reads the file; the settings
//! screen reads and writes it, each server's object whole, so that what
//! Cox does not know of it stays.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Map, Value, json};

use crate::agent::setup::{Seat, matches};
use crate::agent::tools::COXS_OWN;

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
///                 "env": { "GITHUB_TOKEN": "…" } } } }
/// ```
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

/// A server of `mcp.json`, read into what it is. [`Entry::parse`] is
/// what checks one, and the only maker of one in Cox: its parts are
/// public for the hub and the settings screen to read, so one put
/// together from parts is only as checked as its parts are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name `mcp.json` lists it by.
    pub name: Name,
    /// Which chats get it.
    pub chats: Seats,
    /// Which of its tools those chats' agents call without asking.
    pub allow: Allowed,
    /// What it is.
    pub kind: Kind,
}

impl Entry {
    /// The entry `value` listed as `name`: remote when it has `url`, a
    /// program when it has `command`.
    ///
    /// # Errors
    ///
    /// With the flaw the settings screen shows on its row.
    pub fn parse(name: &str, value: &Value) -> Result<Self, Flaw> {
        let name = Name::parse(name)?;
        let Some(entry) = value.as_object() else {
            return Err(Flaw::new("It is not an object."));
        };
        let chats = Seats::parse(entry.get("chats"))?;
        let allow = Allowed::parse(entry.get("allow"))?;
        let kind = match (entry.get("url"), entry.get("command")) {
            (Some(_), Some(_)) => {
                return Err(Flaw::new(
                    "It has both `url` and `command`: a server is one or the other.",
                ));
            }
            (Some(url), None) => Kind::Remote(Remote::parse(url, entry.get("oauth"))?),
            (None, Some(command)) => Kind::Stdio(Stdio::parse(command, entry)?),
            (None, None) => {
                return Err(Flaw::new(
                    "It has neither `url`, of a remote server, nor `command`, of a program.",
                ));
            }
        };
        Ok(Self {
            name,
            chats,
            allow,
            kind,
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
}

impl Stdio {
    /// The program `command` names, run as `entry`, its object, says.
    fn parse(command: &Value, entry: &Map<String, Value>) -> Result<Self, Flaw> {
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
            None => Vec::new(),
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
        Ok(Self {
            command: command.to_owned(),
            args,
            env,
        })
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

    #[test]
    fn a_file_that_does_not_list_servers_cannot_be_read() {
        let (_folder, file) = listing_file();
        fs::write(&file, r#"{ "mcpServers": [] }"#).unwrap();
        assert!(Listing::read_from(&file).is_err());

        fs::write(&file, "[]").unwrap();
        assert!(Listing::read_from(&file).is_err());
    }
}
