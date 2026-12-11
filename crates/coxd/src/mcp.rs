//! The MCP servers Cox manages for the human: those `mcp.json` lists (see
//! [`listing`]), which every chat's agent is handed alike, whichever
//! agent it talks to.
//!
//! A program the human lists is handed to the agent as it is, for the
//! agent to run.
//!
//! Everything stateful lives on one thread, the hub (see `hub`): the
//! registry of the servers, read from `mcp.json` and read again as it
//! changes. The rest of coxd holds [`Mcp`], a handle to it, and reads
//! what the hub last wrote: the [`Offer`]s the launcher hands the agents.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use anyhow::Context as _;
use cox_acp::McpServer;

use crate::agent::setup::Seat;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the relay of a remote server, which comes next, asks through it"
    )
)]
mod http;
mod hub;
pub mod listing;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the relay of a remote server, which comes next, authorizes with it"
    )
)]
mod oauth;

/// The MCP servers Cox manages for the human, as the rest of coxd holds
/// them: those `mcp.json` lists. Cheap to clone; every clone reaches the
/// same hub.
///
/// Dropping the last clone stops the hub.
#[derive(Clone)]
pub struct Mcp {
    /// What the hub hands the agents now. The hub alone writes it, whole;
    /// the launcher only reads it.
    offers: Arc<RwLock<Vec<Offer>>>,
    /// Keeps the hub running: it stops once every clone is dropped.
    _running: Arc<tokio::sync::oneshot::Sender<()>>,
}

impl Mcp {
    /// Starts the hub on a thread of its own, reading the `mcp.json` of
    /// the data folder this thread keeps to (see
    /// [`crate::storage::kept_on_this_thread`]), and following it as it
    /// changes.
    ///
    /// # Errors
    ///
    /// When the thread cannot be made, or ends before it read the file.
    /// A `mcp.json` that cannot be read is no error: it lists nothing
    /// until it can.
    pub fn start() -> anyhow::Result<Self> {
        let offers = Arc::new(RwLock::new(Vec::new()));
        let (running, dropped) = tokio::sync::oneshot::channel();
        let (ready, read) = std::sync::mpsc::channel();
        let written = Arc::clone(&offers);
        let data = crate::storage::kept_on_this_thread();
        std::thread::Builder::new()
            .name("coxd's MCP servers".to_owned())
            .spawn(move || {
                crate::storage::keep_on_this_thread(data);
                if let Err(error) = hub::run(dropped, written, &ready) {
                    tracing::error!("the MCP servers of mcp.json stopped: {error:#}");
                }
            })
            .context("the thread of the MCP servers does not start")?;
        // So that a chat started at once is handed them.
        read.recv()
            .context("the MCP servers ended before mcp.json was read")?;
        Ok(Self {
            offers,
            _running: Arc::new(running),
        })
    }

    /// The servers a chat that sits where `seat` says is handed, as they
    /// stand now: each listed for that seat.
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
}

/// One server as an agent is handed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The name the agent knows it by.
    pub name: listing::Name,
    /// Which chats are handed it.
    pub chats: listing::Seats,
    /// How the agent reaches it.
    pub how: Handed,
}

/// How an agent reaches a server Cox hands it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handed {
    /// As the program the human listed, run by the agent itself.
    Run(listing::Stdio),
}

impl Offer {
    /// The server as ACP names it to the agent: the human's program,
    /// found on `path`, a value of `PATH`, for one run as it is. `None`,
    /// with a warning, when there is no such program on `path`.
    #[must_use]
    pub fn for_agent(&self, path: &OsStr) -> Option<McpServer> {
        match &self.how {
            Handed::Run(stdio) => {
                let Some(command) = program(&stdio.command, path) else {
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

/// The program the human wrote as `command`, as an absolute path, which
/// ACP asks for: `command` itself when it is a path, which the listing
/// lets be one from `/` only, or else the first program so named in the
/// directories of `path`. Either way one that can be run.
fn program(command: &str, path: &OsStr) -> Option<PathBuf> {
    let written = Path::new(command);
    if command.contains('/') {
        let runs = written.is_absolute() && crate::agent::tools::runs(written);
        return runs.then(|| written.to_owned());
    }
    crate::agent::tools::find(command, path)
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
