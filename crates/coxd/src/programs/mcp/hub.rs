//! The hub: the one thread that owns the registry of the servers
//! `mcp.json` lists, each remote server's tokens and relays, and the
//! authorizations in flight, and writes what the rest of coxd reads of
//! them.
//!
//! Its insides are `Rc` and `RefCell`, on a current-thread runtime, as
//! each chat's tool server has; what waits on the network runs on the
//! blocking pool, or on a task of its own, and changes a server's
//! standing only if the human did not ask otherwise meanwhile (see
//! [`Server::is`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use crate::host::socket::Listener;
use cox_core::storage::{Kept, Stamp};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;

use super::flight::{self, Aborted, Flight, Listeners, Took};
use super::grant::{Grant, Server};
use super::http::Web;
use super::listing::{Allowed, Client, Flaw, Kind, Listing, Name, Redirect, Remote, Seats, Stdio};
use super::oauth::{self, Callback, Pkce, Proof, Refused, Who};
use super::{Ask, Handed, Offer, Row, Standing, relay};

/// How often the hub looks whether `mcp.json` changed, as the window
/// looks at the files of the settings.
const FOLLOW_EVERY: Duration = Duration::from_millis(500);

/// How long the human has to consent in the browser before an
/// authorization is given up.
const FLIGHT_LASTS: Duration = Duration::from_mins(10);

/// What comes in to the hub from its own parts, beside what the human
/// asks: from the callback's listeners, from a flight's clock, and from
/// a server whose row changed.
pub enum Asked {
    /// A listener heard this path and query, and waits on `took` to
    /// answer the browser the page of what the hub took of it.
    Redirected {
        redirected: String,
        took: Option<tokio::sync::oneshot::Sender<Took>>,
    },
    /// The time of the flight a server sent with `state` is over.
    Expired { server: String, state: String },
    /// A row changed: tell them all.
    Tell,
}

/// The registry: every server `mcp.json` lists, by the name it lists it
/// by, which a flawed one may not even be allowed.
struct Hub {
    servers: BTreeMap<String, Listed>,
    /// The callback's listeners up now.
    listeners: Rc<RefCell<Listeners>>,
    web: Web,
    /// The folder of the relays' sockets, of this hub's own.
    sockets: PathBuf,
    /// The `PATH` the programs the agents run are found on.
    path: OsString,
    /// What the launcher reads of the registry.
    offers: Arc<RwLock<Vec<Offer>>>,
    /// What the settings screen is told of it.
    rows: tokio::sync::watch::Sender<Vec<Row>>,
    /// Where the hub's own parts tell it.
    asked: UnboundedSender<Asked>,
    /// Where `mcp.json` is, if Cox has a place for it.
    file: Option<PathBuf>,
    /// How `mcp.json` was when it was last read.
    seen: Option<Stamp>,
}

/// One listed server, as the hub holds it.
enum Listed {
    /// A remote server, relayed while it is on.
    Remote(Held, Terms),
    /// A program the agents run themselves.
    Stdio(Stdio, Terms),
    /// One `mcp.json` does not say enough of, or Cox cannot serve: why.
    Flawed(Flaw),
}

/// What `mcp.json` says of handing a server, whatever kind it is: a
/// change of it changes the offers alone.
struct Terms {
    /// Whether no agent is handed it.
    off: bool,
    /// Which chats are handed it.
    chats: Seats,
    /// Which of its tools those chats' agents call without asking.
    allow: Allowed,
}

/// A remote server the hub holds for as long as `mcp.json` lists it: its
/// standing and its tokens, which the human connects and disconnects
/// whether it is on or off, and its relay, which only one that is on
/// has. Dropping it gives up its authorization, and its say over the
/// server's file (see [`Server::let_go`]).
struct Held {
    server: Rc<Server>,
    /// `None` while it is turned off: there is then no socket for an
    /// agent to reach it by, so its tokens are sent nowhere.
    relay: Option<Relay>,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.server.let_go();
    }
}

/// A server being relayed on its socket. Dropping it closes the socket
/// and every relay on it.
struct Relay {
    socket: PathBuf,
    /// The task that accepts the agents, and holds their relays.
    _accepting: Aborted,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

impl Hub {
    /// Makes the registry say what `mcp.json` says now. A remote entry
    /// whose address and client did not change keeps its relays and its
    /// standing, and takes in the rest of what it says; one whose address
    /// or client changed, or that went, is dropped and made again. One
    /// turned off loses its socket and keeps its standing. Then the
    /// tokens of servers listed no more are taken away, the offers are
    /// written, and the rows told. A `mcp.json` that cannot be read
    /// changes nothing: the servers stay as they were until it can. Run
    /// twice on the same file, the second changes nothing.
    fn reread(&mut self) {
        self.seen = self.stamp();
        let listing = match Listing::read() {
            Ok(listing) => listing,
            Err(error) => {
                tracing::warn!("the MCP servers stay as they were: {error:#}");
                return;
            }
        };
        let mut was = std::mem::take(&mut self.servers);
        for (listed_as, entry) in listing.entries() {
            let before = was.remove(&listed_as);
            let listed = match entry {
                Err(flaw) => {
                    tracing::warn!(
                        server = listed_as,
                        "mcp.json does not say what it is: {flaw}"
                    );
                    Listed::Flawed(flaw)
                }
                Ok(entry) => {
                    let terms = Terms {
                        off: entry.off,
                        chats: entry.chats,
                        allow: entry.allow,
                    };
                    match (entry.kind, before) {
                        (Kind::Stdio(stdio), _) => Listed::Stdio(stdio, terms),
                        (Kind::Remote(remote), Some(Listed::Remote(held, _)))
                            if held.server.is_for(&remote) =>
                        {
                            if held.server.entry() != remote {
                                held.server.update(remote);
                            }
                            self.relayed(held, terms)
                        }
                        (Kind::Remote(remote), before) => {
                            // Its socket is free before the next listens there.
                            drop(before);
                            let asked = self.asked.clone();
                            let told = Box::new(move || {
                                let _ = asked.send(Asked::Tell);
                            });
                            let server = Rc::new(Server::read(entry.name, remote, told));
                            let held = Held {
                                server,
                                relay: None,
                            };
                            self.relayed(held, terms)
                        }
                    }
                }
            };
            self.servers.insert(listed_as, listed);
        }
        drop(was);
        super::grant::sweep(|name| self.servers.contains_key(name));
        self.write_offers();
        self.tell();
    }

    /// How `mcp.json` is now, to tell whether it changed.
    fn stamp(&self) -> Option<Stamp> {
        self.file.as_deref().and_then(|file| Stamp::of(file).ok())
    }

    /// Reads `mcp.json` again if it changed since it was read.
    fn follow(&mut self) {
        if self.stamp() != self.seen {
            self.reread();
        }
    }

    /// `held` as `terms` says it is handed: relayed on a socket while it
    /// is on, and on none while it is off. Run twice, the second changes
    /// nothing.
    fn relayed(&self, mut held: Held, terms: Terms) -> Listed {
        if terms.off {
            held.relay = None;
            return Listed::Remote(held, terms);
        }
        if held.relay.is_some() {
            return Listed::Remote(held, terms);
        }
        let name = &held.server.name;
        let socket = self.sockets.join(name.as_str());
        let listener = crate::agent::mcp::listen(&socket)
            .and_then(|bound| bound.listen().map_err(anyhow::Error::from));
        let listener = match listener {
            Ok(listener) => listener,
            Err(error) => {
                tracing::error!(server = %name, "it is not relayed: {error:#}");
                return Listed::Flawed(Flaw(format!("Cox cannot relay it: {error:#}.")));
            }
        };
        let accepting =
            tokio::task::spawn_local(accept(listener, Rc::clone(&held.server), self.web.clone()));
        held.relay = Some(Relay {
            socket,
            _accepting: Aborted(accepting.abort_handle()),
        });
        Listed::Remote(held, terms)
    }

    /// Writes what the agents are handed now, whole.
    fn write_offers(&self) {
        let offers = self
            .servers
            .iter()
            .filter_map(|(name, listed)| {
                let (terms, how) = match listed {
                    Listed::Remote(held, terms) => (
                        terms,
                        Handed::Relayed {
                            socket: held.relay.as_ref()?.socket.clone(),
                        },
                    ),
                    Listed::Stdio(stdio, terms) => (terms, Handed::Run(stdio.clone())),
                    Listed::Flawed(_) => return None,
                };
                if terms.off {
                    return None;
                }
                Some(Offer {
                    name: Name::parse(name).ok()?,
                    chats: terms.chats,
                    allow: terms.allow.clone(),
                    how,
                })
            })
            .collect();
        *self.offers.write().unwrap_or_else(PoisonError::into_inner) = offers;
    }

    /// Tells every row as it stands now.
    fn tell(&self) {
        let rows = self
            .servers
            .iter()
            .map(|(name, listed)| match listed {
                Listed::Remote(held, _) => held.server.row(),
                Listed::Stdio(stdio, _) => Row {
                    name: name.clone(),
                    standing: match super::program(stdio, &super::around(&self.path)) {
                        Some(_) => Standing::Runs,
                        None => Standing::Flawed(super::no_program(&stdio.command)),
                    },
                    sessions: 0,
                    unopened: None,
                },
                Listed::Flawed(flaw) => Row {
                    name: name.clone(),
                    standing: Standing::Flawed(flaw.0.clone()),
                    sessions: 0,
                    unopened: None,
                },
            })
            .collect();
        self.rows.send_replace(rows);
    }

    /// The remote server listed as `name`, if one is.
    fn remote(&self, name: &str) -> Option<&Rc<Server>> {
        match self.servers.get(name)? {
            Listed::Remote(held, _) => Some(&held.server),
            Listed::Stdio(..) | Listed::Flawed(_) => None,
        }
    }

    /// Does what the human asked on the settings screen. A server is
    /// connected as `mcp.json` says it now, read again first, so that
    /// Connect sent right after a save uses what was saved.
    fn step(&mut self, ask: Ask) {
        match ask {
            Ask::Look => self.tell(),
            Ask::Connect { server } => {
                self.reread();
                self.connect(&server);
            }
            Ask::Finish { redirected, .. } => {
                self.redirected(&redirected);
            }
            Ask::Cancel { server } => {
                if let Some(server) = self.remote(&server) {
                    server.begin();
                    if server.flight().is_some() || server.exchanging() {
                        server.settle(None);
                    }
                }
            }
            Ask::Disconnect { server } => {
                if let Some(server) = self.remote(&server) {
                    server.disconnect();
                }
            }
        }
    }

    /// Takes in what one of the hub's own parts tells it.
    fn hear(&self, asked: Asked) {
        match asked {
            Asked::Redirected { redirected, took } => {
                let taken = self.redirected(&redirected);
                if let Some(took) = took {
                    let _ = took.send(taken);
                }
            }
            Asked::Expired { server, state } => {
                if let Some(server) = self.remote(&server)
                    && server.flight().as_deref() == Some(&state)
                {
                    server.begin();
                    server.settle(Some(
                        "The authorization was not finished in ten minutes.".to_owned(),
                    ));
                }
            }
            Asked::Tell => self.tell(),
        }
    }

    /// Starts authorizing the server listed as `name`, on a task of its
    /// own: discovers where, listens for the callback if the redirect is
    /// this Mac's, and stands the server `Awaiting`, with the address
    /// the human's browser is to open. One already under way is given
    /// up.
    fn connect(&self, name: &str) {
        let Some(server) = self.remote(name).cloned() else {
            return;
        };
        let attempt = server.begin();
        let (web, asked) = (self.web.clone(), self.asked.clone());
        let listeners = Rc::clone(&self.listeners);
        tokio::task::spawn_local(async move {
            let entry = server.entry();
            let found = {
                let (web, url, challenge) = (web.clone(), entry.url.clone(), server.challenged());
                tokio::task::spawn_blocking(move || oauth::discover(&web, &url, challenge.as_ref()))
                    .await
            };
            if !server.is(attempt) {
                return;
            }
            let found = match found.map_err(anyhow::Error::from).flatten() {
                Ok(found) => found,
                Err(error) => return server.settle(Some(format!("{error:#}."))),
            };
            let proof = match &entry.client {
                Client::Given { secret, .. } => found.proof(secret.is_some()),
                Client::Registers => match registered(&server, &web, &found, &entry).await {
                    Ok(proof) => proof,
                    Err(Unregistered::Refused(refused)) => {
                        return server.needs_client(refused);
                    }
                    Err(Unregistered::ForNow(why)) => {
                        let why = format!("Cox could not register itself as a client: {why}");
                        return server.settle(Some(why));
                    }
                },
            };
            let (true, Some((id, _))) = (server.is(attempt), server.client()) else {
                return;
            };
            let prepared = Pkce::new().and_then(|pkce| Ok((pkce, oauth::random(16)?)));
            let (pkce, state) = match prepared {
                Ok(prepared) => prepared,
                Err(error) => return server.settle(Some(format!("{error:#}."))),
            };
            let endpoints = found.proven(proof);
            let redirect = &entry.redirect;
            let scopes = entry.scopes.as_ref().unwrap_or(&endpoints.scopes);
            let authorize =
                oauth::authorize_url(&endpoints, &id, redirect.url(), &pkce, &state, scopes);
            let listener = match redirect {
                Redirect::Loopback { port, .. } => listeners.borrow_mut().on(*port, &asked),
                Redirect::Elsewhere(_) => None,
            };
            let expired = Asked::Expired {
                server: server.name.as_str().to_owned(),
                state: state.clone(),
            };
            let expiry = tokio::task::spawn_local(async move {
                tokio::time::sleep(FLIGHT_LASTS).await;
                let _ = asked.send(expired);
            });
            let flight = Flight::new(
                state,
                pkce,
                endpoints,
                (authorize, redirect.url().clone()),
                listener,
                expiry.abort_handle(),
            );
            server.await_callback(flight);
        });
    }

    /// Takes in the address a browser was redirected to, which a
    /// listener heard or the human pasted: finds the flight it is for by
    /// its `state`, and exchanges its code for tokens on a task of its
    /// own. One for no flight is left be, with a warning. Answers what
    /// it took of it.
    fn redirected(&self, redirected: &str) -> Took {
        let flights: Vec<(&str, String)> = self
            .servers
            .keys()
            .filter_map(|name| Some((name.as_str(), self.remote(name)?.flight()?)))
            .collect();
        let flights = flights.iter().map(|(name, state)| (*name, state.as_str()));
        let (name, callback) = match flight::matched(redirected, flights) {
            Ok(matched) => matched,
            Err(why) => {
                tracing::warn!("a redirect was not taken: {why}");
                return Took::Nothing;
            }
        };
        let Some(server) = self.remote(name).cloned() else {
            return Took::Nothing;
        };
        let (code, state) = match callback {
            Callback::Code { code, state } => (code, state),
            Callback::Denied {
                error, description, ..
            } => {
                server.begin();
                let said = description.map_or_default(|description| format!(" ({description})"));
                server.settle(Some(format!("The provider said no: {error}{said}.")));
                return Took::Denied;
            }
        };
        let (Some(flight), Some((id, secret))) = (server.take_flight(&state), server.client())
        else {
            return Took::Nothing;
        };
        let Flight {
            pkce,
            endpoints,
            redirect,
            ..
        } = flight;
        let (web, attempt) = (self.web.clone(), server.attempt());
        tokio::task::spawn_local(async move {
            let exchanged = {
                let (endpoints, id) = (endpoints.clone(), id.clone());
                tokio::task::spawn_blocking(move || {
                    let who = Who {
                        id: &id,
                        secret: secret.as_ref(),
                    };
                    oauth::exchange(&web, &endpoints, who, &code, &pkce, &redirect)
                })
                .await
            };
            if !(server.is(attempt) && server.exchanging()) {
                return;
            }
            let kept = match exchanged {
                Ok(Ok(tokens)) => server
                    .connected(Grant::of(&server.entry(), &id, &endpoints, tokens))
                    .map_err(|error| format!("Its tokens cannot be kept: {error}.")),
                Ok(Err(Refused::NoClient(why))) => {
                    server.forget_client();
                    Err(format!("No tokens were given: {why}."))
                }
                Ok(Err(Refused::ForGood(why) | Refused::ForNow(why))) => {
                    Err(format!("No tokens were given: {why}."))
                }
                Err(error) => Err(format!("No tokens were given: {error}.")),
            };
            if let Err(why) = kept {
                server.settle(Some(why));
            }
        });
        Took::Code
    }
}

/// Why Cox asks as no client it registered itself as.
enum Unregistered {
    /// The server registers none: what it said, if it was asked.
    Refused(Option<String>),
    /// It could not be asked, or what it gave could not be kept.
    ForNow(String),
}

/// How the client Cox registered itself as with `server` proves itself:
/// the one kept, if it was registered for the redirect of `entry` and
/// not elsewhere than `found` says, or else one registered now, and kept
/// before it is used, so that it is the one asked as next time. The one
/// kept is looked at first: a server that registers no more still knows
/// the clients it registered. One registered now is kept even when the
/// human asked for something else meanwhile, unless what they asked
/// kept one of its own, which a flight may be asking as: then that one
/// stays.
async fn registered(
    server: &Server,
    web: &Web,
    found: &oauth::Discovered,
    entry: &Remote,
) -> Result<Proof, Unregistered> {
    let redirect = entry.redirect.url().clone();
    if let Some(proof) = server.registered_at(found.registers.as_ref(), &redirect) {
        return Ok(proof);
    }
    let Some(at) = found.registers.clone() else {
        return Err(Unregistered::Refused(None));
    };
    let asked = {
        let (web, found, at, redirect) = (web.clone(), found.clone(), at.clone(), redirect.clone());
        let scopes = entry.scopes.clone();
        tokio::task::spawn_blocking(move || {
            oauth::register(&web, &found, &at, &redirect, scopes.as_deref())
        })
        .await
    };
    let registered = match asked {
        Ok(Ok(registered)) => registered,
        Ok(Err(oauth::Unregistered::Refused(why))) => {
            return Err(Unregistered::Refused(Some(format!("{why}."))));
        }
        Ok(Err(oauth::Unregistered::ForNow(why))) => {
            return Err(Unregistered::ForNow(format!("{why}.")));
        }
        Err(error) => return Err(Unregistered::ForNow(format!("{error}."))),
    };
    if let Some(proof) = server.registered_at(Some(&at), &redirect) {
        return Ok(proof);
    }
    let proof = registered.proof;
    server
        .register(&at, &redirect, registered)
        .map_err(|error| Unregistered::ForNow(format!("Its client cannot be kept: {error}.")))?;
    Ok(proof)
}

/// Relays each agent that connects to `listener` to `server`, until
/// dropped, which drops every relay.
async fn accept(listener: Listener, server: Rc<Server>, web: Web) {
    let mut relays = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let stream = match accepted {
                    Ok(stream) => stream,
                    Err(error) => {
                        tracing::error!(server = %server.name, "its agents cannot come: {error}");
                        return;
                    }
                };
                let (server, web) = (Rc::clone(&server), web.clone());
                relays.spawn_local(async move {
                    let _linked = server.linked();
                    if let Err(error) = relay::relay(stream, Rc::clone(&server), web).await {
                        tracing::warn!(server = %server.name, "a relay ended: {error:#}");
                    }
                });
            }
            Some(_) = relays.join_next(), if !relays.is_empty() => {}
        }
    }
}

/// Runs the hub on this thread until `asks` closes, as every
/// [`super::Mcp`] is dropped: reads `mcp.json`, says on `ready` that its
/// offers are written, then does what the human asks, and follows the
/// file as it changes. The programs the agents run are looked for on
/// `path`, for their rows.
///
/// # Errors
///
/// When its runtime does not start, or the folder of its sockets cannot
/// be made.
pub fn run(
    mut asks: UnboundedReceiver<Ask>,
    offers: Arc<RwLock<Vec<Offer>>>,
    rows: tokio::sync::watch::Sender<Vec<Row>>,
    path: OsString,
    ready: &std::sync::mpsc::Sender<()>,
) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let sockets = crate::agent::mcp::private_directory()?;
    let (asked, mut heard) = unbounded_channel();
    let mut hub = Hub {
        servers: BTreeMap::new(),
        listeners: Rc::default(),
        web: Web::new(),
        sockets: sockets.clone(),
        path,
        offers,
        rows,
        asked,
        file: cox_core::storage::path(Kept::Mcp),
        seen: None,
    };
    tokio::task::LocalSet::new().block_on(&runtime, async move {
        hub.reread();
        let _ = ready.send(());
        let mut tick = tokio::time::interval(FOLLOW_EVERY);
        loop {
            tokio::select! {
                ask = asks.recv() => match ask {
                    Some(ask) => hub.step(ask),
                    None => return,
                },
                Some(asked) = heard.recv() => hub.hear(asked),
                _ = tick.tick() => hub.follow(),
            }
        }
    });
    if let Err(error) = std::fs::remove_dir_all(&sockets) {
        tracing::warn!("{} is left behind: {error}", sockets.display());
    }
    Ok(())
}
