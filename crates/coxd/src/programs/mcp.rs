//! The MCP servers Cox manages for the human: those `mcp.json` lists (see
//! [`listing`]), which every chat's agent is handed alike, whichever
//! agent it talks to.
//!
//! A program the human lists is handed to the agent as it is, for the
//! agent to run. A remote server is relayed: coxd authorizes with it
//! (OAuth), keeps and renews its tokens, and the agent reaches it over
//! stdio, through `cox --mcp <socket>`, the bridge every chat's own
//! tools go through, to a relay in coxd that speaks Streamable HTTP to
//! the server. A server not connected yet is handed all the same: its
//! relay answers in its place, says to ask the human to connect it, and
//! tells the agent its tools changed once they have. A server the human
//! turned off is handed to no agent, and keeps its tokens.
//!
//! An agent that asks permission for a call of a tool of one of them has
//! the human asked, unless the server's `allow` in `mcp.json` has a
//! pattern for the tool's name (see [`listing::Allowed`]): each chat's
//! agent holds an [`Allows`], which answers by what the file says as the
//! agent asks, so that what the human allows no more is asked again in a
//! chat that runs.
//!
//! Everything stateful lives on one thread, the hub (see `hub`): the
//! registry of the servers, each remote server's standing (see `grant`),
//! the authorizations in flight (see `flight`), the sockets and every
//! relay (see `relay`). A server's tokens have one owner, so its socket
//! is the server's, not a chat's: each connection accepted on it is one
//! agent's MCP session. The rest of coxd holds [`Mcp`], a handle: what
//! the human asks goes in ([`Ask`]), and two things come out, both whole
//! snapshots, never diffs: the [`Offer`]s the launcher hands the agents,
//! which each chat's [`Allows`] reads too, and the [`Row`]s the settings screen shows beside what `mcp.json`
//! says.
//!
//! What is kept, each with one writer: `mcp.json`, the human's and the
//! settings screen's, which coxd only reads; and each remote server's
//! tokens, in `state/mcp/<name>.json`, the hub's alone. Both are for the
//! human alone (mode 0600).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use anyhow::Context as _;
use cox_acp::McpServer;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::agent::setup::{McpTool, Seat};
use crate::programs::binaries::{Binary, Choice, Managed, Prefers};
use crate::programs::tools::Around;
use listing::Stdio;

mod catalog;
mod flight;
mod grant;
mod http;
mod hub;
pub mod listing;
mod oauth;
mod relay;

/// The MCP servers Cox manages for the human, as the rest of coxd holds
/// them: those `mcp.json` lists, the remote ones relayed with the tokens
/// coxd keeps. Cheap to clone; every clone reaches the same hub.
///
/// Dropping the last clone stops the hub: its sockets close, and each
/// agent's bridge hears the end.
#[derive(Clone)]
pub struct Mcp {
    /// What the human, through a window, asks of the hub.
    asks: UnboundedSender<Ask>,
    /// What the hub hands the agents now. The hub alone writes it, whole,
    /// after the sockets it names listen; the launcher, and each chat's
    /// [`Allows`], only read it.
    offers: Arc<RwLock<Vec<Offer>>>,
    /// How every server stands now, as the hub last told it.
    rows: watch::Receiver<Vec<Row>>,
}

impl Mcp {
    /// Starts the hub on a thread of its own, reading the `mcp.json` and
    /// the tokens of the data folder this thread keeps to (see
    /// [`crate::host::storage::kept_on_this_thread`]), and following
    /// `mcp.json` as it changes. The programs the agents run are looked
    /// for on `path`, a value of `PATH`, to say on a row that one is
    /// missing.
    ///
    /// # Errors
    ///
    /// When the thread, or the folder of the sockets, cannot be made. A
    /// `mcp.json` that cannot be read is no error: it lists nothing
    /// until it can.
    pub fn start(path: OsString) -> anyhow::Result<Self> {
        let offers = Arc::new(RwLock::new(Vec::new()));
        let (asks, asked) = tokio::sync::mpsc::unbounded_channel();
        let (told, rows) = watch::channel(Vec::new());
        let (ready, read) = std::sync::mpsc::channel();
        let written = Arc::clone(&offers);
        let data = crate::host::storage::kept_on_this_thread();
        std::thread::Builder::new()
            .name("coxd's MCP servers".to_owned())
            .spawn(move || {
                crate::host::storage::keep_on_this_thread(data);
                if let Err(error) = hub::run(asked, written, told, path, &ready) {
                    tracing::error!("the MCP servers of mcp.json stopped: {error:#}");
                }
            })
            .context("the thread of the MCP servers does not start")?;
        // So that a chat started at once is handed them.
        read.recv()
            .context("the MCP servers ended before mcp.json was read")?;
        Ok(Self { asks, offers, rows })
    }

    /// The servers a chat that sits where `seat` says is handed, as they
    /// stand now: each listed for that seat, a remote one while its
    /// socket listens. A remote server not connected yet is offered: its
    /// relay tells the agent to ask the human to connect it.
    #[must_use]
    pub fn offers(&self, seat: Seat) -> Vec<Offer> {
        self.offers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|offer| offer.chats.has(seat))
            .cloned()
            .collect()
    }

    /// Which calls of the servers' tools the agent of a chat that sits
    /// where `seat` says makes without asking, as `mcp.json` says each
    /// time it is asked.
    #[must_use]
    pub fn allows(&self, seat: Seat) -> Allows {
        Allows {
            offers: Arc::clone(&self.offers),
            seat,
        }
    }

    /// Does what the human asked on the settings screen. Never fails
    /// here: how it went shows in the rows told next.
    pub fn ask(&self, ask: Ask) {
        // A hub that is gone has no rows to tell.
        let _ = self.asks.send(ask);
    }

    /// How every server stands, each time any of them changes, and each
    /// time one asks with [`Ask::Look`]: what the daemon passes on to
    /// its windows as `FromDaemon::Mcp`.
    #[must_use]
    pub fn rows(&self) -> watch::Receiver<Vec<Row>> {
        self.rows.clone()
    }
}

/// One server as an agent is handed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The name the agent knows it by.
    pub name: listing::Name,
    /// Which chats are handed it.
    pub chats: listing::Seats,
    /// Which of its tools those chats' agents call without asking.
    pub allow: listing::Allowed,
    /// How the agent reaches it.
    pub how: Handed,
}

/// Which calls of the tools of `mcp.json`'s servers one chat's agent
/// makes without asking the human: those of a server the chat is handed,
/// where it sits, that the server's `allow` has a pattern for. It
/// answers by what `mcp.json` says as it is asked, not as it said when
/// the agent started. Cheap to clone, and sent to the agent's thread.
#[derive(Clone)]
pub struct Allows {
    offers: Arc<RwLock<Vec<Offer>>>,
    seat: Seat,
}

impl Allows {
    /// Allows nothing: for an agent with no chat, which is handed no
    /// server of `mcp.json`.
    #[must_use]
    pub fn none() -> Self {
        Self {
            offers: Arc::default(),
            seat: Seat::Project,
        }
    }

    /// Whether `mcp.json` allows a call of `tool` now.
    #[must_use]
    pub fn allows(&self, tool: McpTool<'_>) -> bool {
        self.offers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|offer| {
                offer.name.as_str() == tool.server
                    && offer.chats.has(self.seat)
                    && offer.allow.allows(tool.tool)
            })
    }
}

/// How an agent reaches a server Cox hands it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handed {
    /// Through `cox --mcp <socket>`, the bridge, to the relay in coxd.
    Relayed {
        /// Where the relay listens.
        socket: PathBuf,
    },
    /// As the program the human listed, run by the agent itself.
    Run(listing::Stdio),
}

impl Offer {
    /// The server as ACP names it to the agent: the bridge run from
    /// `exe`, the `cox` that runs, for a relayed one; the human's
    /// program, as [`binary`] says which runs where `path`, a value of
    /// `PATH`, is searched, for one run as it is. `None`, with a
    /// warning, when there is no `exe` for the bridge, or no such
    /// program.
    #[must_use]
    pub fn for_agent(&self, exe: Option<&Path>, path: &OsStr) -> Option<McpServer> {
        match &self.how {
            Handed::Relayed { socket } => {
                let Some(exe) = exe else {
                    tracing::warn!(
                        server = %self.name,
                        "Cox does not know where it runs from, so the agent is not handed the server"
                    );
                    return None;
                };
                Some(crate::agent::tools::bridged(
                    self.name.as_str(),
                    exe.to_owned(),
                    socket,
                ))
            }
            Handed::Run(stdio) => {
                let Some(command) = program(stdio, &around(path)) else {
                    tracing::warn!(
                        server = %self.name,
                        "the agent is not handed the server: {}",
                        no_program(&stdio.command)
                    );
                    return None;
                };
                Some(McpServer {
                    name: self.name.as_str().to_owned(),
                    command,
                    args: stdio.args.clone(),
                    env: stdio.env.clone().into_iter().collect(),
                })
            }
        }
    }
}

#[cfg(test)]
impl Allows {
    /// What the agent of a chat at `seat` is allowed while `mcp.json`
    /// lists `servers`, each a program, with no hub.
    pub(crate) fn listing(servers: &serde_json::Value, seat: Seat) -> Self {
        let offers = servers
            .as_object()
            .expect("the servers by name")
            .iter()
            .map(|(name, entry)| {
                let entry = listing::Entry::parse(name, entry).expect("an entry");
                let listing::Kind::Stdio(stdio) = entry.kind else {
                    panic!("{name} is no program");
                };
                Offer {
                    name: entry.name,
                    chats: entry.chats,
                    allow: entry.allow,
                    how: Handed::Run(stdio),
                }
            })
            .collect();
        Self {
            offers: Arc::new(RwLock::new(offers)),
            seat,
        }
    }
}

/// What the human asks of a server, by its name, on the settings screen.
/// Each can be asked twice, or of a server that is gone, and changes
/// nothing the second time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    /// Tell the rows as they stand, as a window that opens its settings
    /// asks.
    Look,
    /// Start authorizing: discover the server's endpoints, listen for
    /// the callback if the redirect is this Mac's, and tell the address
    /// the human's browser is to open. One already in flight is
    /// replaced. A server that is connected stays so until the new
    /// authorization gives tokens.
    Connect {
        /// The name `mcp.json` lists the server by.
        server: String,
    },
    /// Finish an authorization in flight with the address the browser
    /// was redirected to, which the human pasted. The callback's
    /// listener ends the same way, with the address it was asked for.
    /// Which authorization it finishes is told by the address alone; one
    /// that is for none changes nothing (see [`reads_as_redirected`]).
    Finish {
        /// The server whose row the human pasted it on.
        server: String,
        /// The address, whole.
        redirected: String,
    },
    /// Give up the authorization in flight.
    Cancel {
        /// The name `mcp.json` lists the server by.
        server: String,
    },
    /// Forget the server's tokens.
    Disconnect {
        /// The name `mcp.json` lists the server by.
        server: String,
    },
}

/// One server as the settings screen shows it beside what `mcp.json`
/// says of it. It never carries a token, nor the client's secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// The name `mcp.json` lists it by, which the screen joins its rows
    /// on.
    pub name: String,
    /// How it stands.
    pub standing: Standing,
    /// How many agents are connected to its relay now; none for a server
    /// the agents run themselves, which coxd does not see.
    pub sessions: usize,
    /// Why the last session an agent asked of it could not be opened, in
    /// brief, if it could not: the server's own words, when it refused.
    /// Apart from how it stands, since a server that takes no token, or
    /// whose tokens are kept, can refuse a session all the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unopened: Option<String>,
}

/// How a server stands, as the human is shown. Worked out from what the
/// hub holds each time the rows are told; never kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    /// It cannot be handed to the agents: `mcp.json` does not say what
    /// it is, its program is not on `PATH`, or Cox cannot relay it. Why.
    Flawed(String),
    /// The agents run it themselves.
    Runs,
    /// Relayed without a token: none is kept, and the server asked for
    /// none so far.
    Open,
    /// It needs the human to connect it.
    Unconnected {
        /// Why, when the last try failed, or its tokens stopped working.
        why: Option<String>,
    },
    /// Its tokens stopped working, and nothing renews them: the human is
    /// to connect it again.
    Expired {
        /// Why they stopped working.
        why: String,
    },
    /// It needs a client of the human's own before it can be connected:
    /// its entry names none, and the server registers none.
    NeedsClient {
        /// What the server said in refusing to register one, if it was
        /// asked.
        refused: Option<String>,
    },
    /// An authorization is in flight: the human's browser is to open
    /// `authorize`, and the provider sends it back to `redirect`.
    Awaiting {
        /// The address the browser is to open.
        authorize: String,
        /// Where the provider sends the browser back.
        redirect: String,
        /// Whether coxd listens there; if not, the human pastes the
        /// address the browser ended at into the screen.
        listening: bool,
    },
    /// The code came back, and is being exchanged for tokens.
    Exchanging,
    /// Tokens are kept.
    Connected {
        /// When the access token ends, in seconds since the epoch, if it
        /// does; it is renewed before then.
        expires: Option<u64>,
        /// What the tokens are for.
        scopes: Vec<String>,
        /// Why the human's last try to connect it again gave no new
        /// tokens, if it did not: the tokens kept serve on all the same.
        failed: Option<String>,
    },
}

/// Whether `redirected`, an address the human pasted, reads as one a
/// provider redirects a browser to, for the settings screen to say
/// before it asks with [`Ask::Finish`].
///
/// # Errors
///
/// When it is no address, or carries neither a code nor an error, in the
/// human's words.
pub fn reads_as_redirected(redirected: &str) -> Result<(), String> {
    oauth::Callback::parse(redirected).map(|_| ())
}

/// This machine, searched by `path`, a value of `PATH`, in place of
/// its own.
fn around(path: &OsStr) -> Around {
    Around {
        path: Some(path.to_owned()),
        ..Around::here()
    }
}

/// The programs `stdio` may be run as on the machine `around` says, and
/// which runs: the one rule for what an agent is handed and what the
/// settings screen lights. They are every program named as its `command`
/// on the `PATH` and in the folders programs are usually in, or the one
/// at `command` when it is a path, which the listing lets be one from
/// `/` only. The one the human chose runs while it is there, found or
/// not; else the first, which is what ran before there was a choice.
/// What they chose is a program of that name, which the listing sees
/// to: one of another name would be run with what is not its own.
#[must_use]
pub fn binary(stdio: &Stdio, around: &Around) -> Binary {
    let command = Path::new(&stdio.command);
    let named = if stdio.command.contains('/') {
        vec![command.to_owned()]
    } else {
        let folders = around.searched();
        folders.iter().map(|folder| folder.join(command)).collect()
    };
    let chosen = stdio.binary.clone();
    let found = crate::programs::binaries::each_once(named.into_iter().chain(chosen.clone()));
    let choice = chosen.map(Choice::At);
    Binary::of(found, Managed::None, choice.as_ref(), Prefers::Path)
}

/// The program [`binary`] says runs, as an absolute path, which ACP asks
/// for.
fn program(stdio: &Stdio, around: &Around) -> Option<PathBuf> {
    let binary = binary(stdio, around);
    binary.running().map(|runs| runs.path.clone())
}

/// What a row says of a server whose `command` names no program that can
/// be run.
fn no_program(command: &str) -> String {
    if command.contains('/') {
        format!("There is no program to run at `{command}`.")
    } else {
        format!("There is no `{command}` to run on the PATH Cox runs with.")
    }
}

#[cfg(test)]
mod tests;
