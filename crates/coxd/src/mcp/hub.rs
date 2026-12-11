//! The hub: the one thread that owns the registry of the servers
//! `mcp.json` lists, and writes what the rest of coxd reads of them.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use super::listing::{Entry, Flaw, Kind, Listing, Name, Seats, Stdio};
use super::{Handed, Offer};
use crate::storage::{Kept, Stamp};

/// How often the hub looks whether `mcp.json` changed, as the window
/// looks at the files of the settings.
const FOLLOW_EVERY: Duration = Duration::from_millis(500);

/// The registry: every server `mcp.json` lists, by the name it lists it
/// by, which a flawed one may not even be allowed.
struct Hub {
    servers: BTreeMap<String, Listed>,
    /// What the launcher reads of the registry.
    offers: Arc<RwLock<Vec<Offer>>>,
}

/// One listed server, as the hub holds it.
#[derive(Debug, PartialEq, Eq)]
enum Listed {
    /// A program the agents run themselves.
    Stdio(Stdio, Seats),
    /// One `mcp.json` does not say enough of: why.
    Flawed(Flaw),
}

impl Hub {
    /// Makes the registry say what `mcp.json` says now, then writes the
    /// offers. A `mcp.json` that cannot be read changes nothing: the
    /// servers stay as they were until it can. Run twice on the same
    /// file, the second changes nothing.
    fn reread(&mut self) {
        let listing = match Listing::read() {
            Ok(listing) => listing,
            Err(error) => {
                tracing::warn!("the MCP servers stay as they were: {error:#}");
                return;
            }
        };
        let mut servers = BTreeMap::new();
        for (name, entry) in listing.entries() {
            match entry {
                Ok(Entry { chats, kind, .. }) => match kind {
                    Kind::Stdio(stdio) => {
                        servers.insert(name, Listed::Stdio(stdio, chats));
                    }
                    Kind::Remote(_) => {
                        tracing::warn!(
                            server = name,
                            "a remote MCP server is not handed to the agents yet"
                        );
                    }
                },
                Err(flaw) => {
                    tracing::warn!(server = name, "mcp.json does not say what it is: {flaw}");
                    servers.insert(name, Listed::Flawed(flaw));
                }
            }
        }
        self.servers = servers;
        self.write_offers();
    }

    /// Writes what the agents are handed now, whole.
    fn write_offers(&self) {
        let offers = self
            .servers
            .iter()
            .filter_map(|(name, listed)| match listed {
                Listed::Stdio(stdio, chats) => Some(Offer {
                    name: Name::parse(name).ok()?,
                    chats: *chats,
                    how: Handed::Run(stdio.clone()),
                }),
                Listed::Flawed(_) => None,
            })
            .collect();
        *self.offers.write().unwrap_or_else(PoisonError::into_inner) = offers;
    }
}

/// Runs the hub on this thread until `dropped` says every
/// [`super::Mcp`] is: reads `mcp.json`, says on `ready` that its offers
/// are written, then follows the file as it changes.
///
/// # Errors
///
/// When its runtime does not start.
pub fn run(
    dropped: tokio::sync::oneshot::Receiver<()>,
    offers: Arc<RwLock<Vec<Offer>>>,
    ready: &std::sync::mpsc::Sender<()>,
) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let file = crate::storage::path(Kept::Mcp);
    let stamp = move || file.as_deref().and_then(|file| Stamp::of(file).ok());
    let mut hub = Hub {
        servers: BTreeMap::new(),
        offers,
    };
    runtime.block_on(async move {
        let mut seen = stamp();
        hub.reread();
        let _ = ready.send(());
        let mut tick = tokio::time::interval(FOLLOW_EVERY);
        let mut dropped = std::pin::pin!(dropped);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    let now = stamp();
                    if now != seen {
                        seen = now;
                        hub.reread();
                    }
                }
                _ = &mut dropped => return,
            }
        }
    });
    Ok(())
}
