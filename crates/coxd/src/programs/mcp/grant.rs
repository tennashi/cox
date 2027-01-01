//! A remote server's tokens, and the one place they are read, renewed and
//! kept: a [`Server`] of the hub's registry, which says how the server
//! stands (see [`Standing`]).
//!
//! A provider that rotates revokes a refresh token as it answers with
//! the next, so each server's tokens have one owner, the hub, and one
//! renewal at a time (see [`Server::renewed`]).

use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use cox_core::storage::Kept;

use super::flight::Flight;
use super::http::Web;
use super::listing::{Client, Name, Remote, Secret};
use super::oauth::{self, Challenge, Endpoints, Proof, Refused, Registered, Tokens, Who};

/// How long before an access token ends it is renewed, in seconds, so
/// that a message sent now does not arrive with it ended.
const RENEWED_BEFORE: u64 = 60;

/// What coxd keeps of one authorization, as `state/mcp/<name>.json`, the
/// human's alone. coxd's hub is its only writer, and no one else reads
/// it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Grant {
    /// What it was given for. A grant read beside an entry that says
    /// otherwise is not that entry's: it is never sent to another server.
    given_for: GivenFor,
    access: Secret,
    /// What renews `access`, when the provider gave one.
    refresh: Option<Secret>,
    /// When the access token ends, in seconds since the epoch, if it
    /// does.
    expires: Option<u64>,
    scopes: Vec<String>,
    /// Where and how it is renewed, as discovered when it was given: a
    /// renewal fetches no metadata.
    token: url::Url,
    proof: Proof,
    /// The resource the tokens are for, which a renewal names again.
    resource: String,
}

/// What a grant was given for: the server's URL and the client's id.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct GivenFor {
    url: String,
    client_id: String,
}

/// The client Cox registered itself as with a server's authorization
/// server (RFC 7591), kept as `state/mcp/<name>.client.json`, the
/// human's alone, beside the tokens and apart from them: it outlives
/// them, so that connecting again registers nothing anew. coxd's hub is
/// its only writer. `mcp.json` never holds it: a client the human wrote
/// there is used in its place.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Registration {
    /// What it was registered for. One read beside an entry of another
    /// server is not that entry's.
    registered_for: RegisteredFor,
    id: String,
    /// Its secret, when the server gave one.
    secret: Option<Secret>,
    /// How it proves itself at the token endpoint.
    proof: Proof,
}

/// What a client was registered for: the server's URL, where it was
/// registered, and where it said the browser is sent back.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct RegisteredFor {
    url: String,
    at: String,
    redirect: String,
}

impl Grant {
    /// The grant of `tokens`, given at `endpoints` for the server of
    /// `entry` to the client `id`, now.
    pub fn of(entry: &Remote, id: &str, endpoints: &Endpoints, tokens: Tokens) -> Self {
        Self {
            given_for: GivenFor {
                url: entry.url.to_string(),
                client_id: id.to_owned(),
            },
            access: tokens.access,
            refresh: tokens.refresh,
            expires: tokens.expires_in.map(|seconds| now() + seconds),
            scopes: tokens.scopes,
            token: endpoints.token.clone(),
            proof: endpoints.proof,
            resource: endpoints.resource.clone(),
        }
    }

    /// The grant once `tokens` renewed it: what the provider did not say
    /// again, as a refresh token it does not rotate, stays.
    fn renewed_with(&self, tokens: Tokens) -> Self {
        Self {
            access: tokens.access,
            refresh: tokens.refresh.or_else(|| self.refresh.clone()),
            expires: tokens.expires_in.map(|seconds| now() + seconds),
            scopes: if tokens.scopes.is_empty() {
                self.scopes.clone()
            } else {
                tokens.scopes
            },
            ..self.clone()
        }
    }
}

/// Now, in seconds since the epoch.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// How a remote server stands: the state machine of a server. One value,
/// in one cell, changed only by [`Server`]'s methods, each of which tells
/// the relays and the rows after.
///
/// ```text
///            connect                callback/paste           tokens
/// Open ─┐  ───────────▶ Awaiting ───────────────▶ Exchanging ─────▶ Connected
///       ├▶ Unconnected ◀── cancel, timeout, denied, refused ──┘        │
///  401 ─┘       ▲                                                      │
///               └──────────── disconnect ──────────────────────────────┤
///            Expired ◀───────── renewal refused for good ──────────────┘
/// ```
///
/// `Expired` stands as `Unconnected` does, and says that tokens were
/// kept until they stopped working.
///
/// A connect of a server whose entry names no client, and which
/// registers none, ends in `NeedsClient`, which stands as `Unconnected`
/// does to an agent.
///
/// A flight started from `Connected` holds the grant it was started
/// with, which goes on serving, and being renewed, while the human
/// consents; the new grant replaces it when it comes. A flight that ends
/// without one goes back to `Connected` on the grant it held, saying why.
pub enum Standing {
    /// No grant, and the server asked for none yet.
    Open,
    /// No grant, and one is needed; why, when a try failed.
    Unconnected { why: Option<String> },
    /// No grant any more: the tokens kept stopped working, for `why`,
    /// and the human is to connect again.
    Expired { why: String },
    /// No grant, and no client to ask for one as: the human is to write
    /// one into the entry. What the server said in refusing to register
    /// one, if it was asked.
    NeedsClient { refused: Option<String> },
    /// An authorization is in flight, beside the grant kept before it, if
    /// one was. Dropping the flight stops its listener and its timeout.
    Awaiting(Box<Flight>, Option<Grant>),
    /// The code is being exchanged, beside the grant kept before it, if
    /// one was; a second callback finds no flight.
    Exchanging(Option<Grant>),
    /// Tokens are kept.
    Connected {
        grant: Grant,
        /// Why the last authorization started from here gave no tokens,
        /// if it did not.
        failed: Option<String>,
    },
}

impl Standing {
    /// The grant that serves now, whatever is under way beside it.
    fn grant(&self) -> Option<&Grant> {
        match self {
            Self::Connected { grant, .. }
            | Self::Awaiting(_, Some(grant))
            | Self::Exchanging(Some(grant)) => Some(grant),
            Self::Open
            | Self::Unconnected { .. }
            | Self::Expired { .. }
            | Self::NeedsClient { .. }
            | Self::Awaiting(_, None)
            | Self::Exchanging(None) => None,
        }
    }

    /// The grant that serves now, to renew it in place.
    fn grant_mut(&mut self) -> Option<&mut Grant> {
        match self {
            Self::Connected { grant, .. }
            | Self::Awaiting(_, Some(grant))
            | Self::Exchanging(Some(grant)) => Some(grant),
            Self::Open
            | Self::Unconnected { .. }
            | Self::Expired { .. }
            | Self::NeedsClient { .. }
            | Self::Awaiting(_, None)
            | Self::Exchanging(None) => None,
        }
    }
}

/// The token to send, and which renewal it came of.
#[derive(Clone, Debug)]
pub struct Bearer {
    /// The access token.
    pub token: Secret,
    /// Counts the server's renewals: what a relay names when the server
    /// refuses the token, so that a token already renewed is not renewed
    /// again.
    generation: u64,
}

/// Why there is no token to send.
#[derive(Debug)]
pub enum NoBearer {
    /// The server takes none so far: send without.
    Open,
    /// The human is to connect it: what the agent is told.
    Unconnected(String),
    /// The provider could not be asked just now: what the agent is told;
    /// the grant stays.
    ForNow(String),
}

/// A renewal under way: the generation of the token it renews, and
/// where how it ended is told to each who waits on it.
struct Renewing {
    generation: u64,
    ended: tokio::sync::watch::Receiver<Option<Renewal>>,
}

/// How a renewal ended, as each who waited on it is told.
#[derive(Clone, Debug)]
enum Renewal {
    /// The standing says what came of it: renewed, or forgotten.
    Done,
    /// The provider could not be asked, or did not say the grant is
    /// over: the grant stays, and this is what the agent is told.
    ForNow(String),
}

/// One remote server in the hub's registry: its entry, and how it
/// stands. `Rc`, on the hub's thread only.
pub struct Server {
    /// The name `mcp.json` lists it by.
    pub name: Name,
    /// What `mcp.json` says of it now: what the human changes of it but
    /// its address and its client changes it in place.
    entry: RefCell<Remote>,
    /// The client Cox registered itself as, when the entry names none
    /// and one was registered for this server.
    registration: RefCell<Option<Registration>>,
    standing: RefCell<Standing>,
    generation: Cell<u64>,
    /// Counts what the human asked of the authorization: what a step
    /// that waited on the provider checks before it changes the
    /// standing, so that one the human gave up changes nothing.
    attempt: Cell<u64>,
    /// Whether the hub holds it no more, as its entry changed or went: a
    /// renewal may still run then, and its file may be another's by now.
    let_go: Cell<bool>,
    /// The one renewal under way, until it ends: the next relay to want
    /// one waits on it, and is told how it ended. It runs on a task of
    /// its own, so it ends whoever stops waiting.
    renewing: RefCell<Option<Renewing>>,
    /// Tells each relay that the standing changed: to go through, or to
    /// stop, and to tell its agent that the tools changed.
    changed: tokio::sync::watch::Sender<u64>,
    /// How many agents are connected.
    links: Cell<usize>,
    /// What the server last asked with a 401, for the next authorization
    /// to find its metadata by.
    challenged: RefCell<Option<Challenge>>,
    /// Why the last session an agent asked of it could not be opened, in
    /// brief, if it could not: what each relay tells its agent, and the
    /// row says.
    unopened: RefCell<Option<String>>,
    /// Has the hub tell the rows again.
    told: Box<dyn Fn()>,
}

impl Server {
    /// The server of `entry`, standing as its kept grant says, if it was
    /// given for the URL and the client `entry` names, or, when it names
    /// none, the client kept as registered for that URL. `told` is called
    /// each time its row changes.
    pub fn read(name: Name, entry: Remote, told: Box<dyn Fn()>) -> Self {
        let registration = match &entry.client {
            Client::Given { .. } => None,
            Client::Registers => registered(&name, &entry),
        };
        let id = match &registration {
            Some(registration) => Some(registration.id.as_str()),
            None => client_id(&entry),
        };
        let standing = match kept(&name, &entry, id) {
            Some(grant) => Standing::Connected {
                grant,
                failed: None,
            },
            None => Standing::Open,
        };
        Self {
            name,
            entry: RefCell::new(entry),
            registration: RefCell::new(registration),
            standing: RefCell::new(standing),
            generation: Cell::new(0),
            attempt: Cell::new(0),
            let_go: Cell::new(false),
            renewing: RefCell::new(None),
            changed: tokio::sync::watch::Sender::new(0),
            links: Cell::new(0),
            challenged: RefCell::new(None),
            unopened: RefCell::new(None),
            told,
        }
    }

    /// What `mcp.json` says of it now.
    pub fn entry(&self) -> Remote {
        self.entry.borrow().clone()
    }

    /// Whether `entry` is of this server: of its address, and its client.
    /// Its tokens and its agents' sessions are of those alone.
    pub fn is_for(&self, entry: &Remote) -> bool {
        let now = self.entry.borrow();
        now.url == entry.url && client_id(&now) == client_id(entry)
    }

    /// Takes in what `mcp.json` says of it now, which [`Server::is_for`]
    /// says is of it: the client's secret, the scopes and the redirect
    /// change, and its agents stay connected.
    pub fn update(&self, entry: Remote) {
        *self.entry.borrow_mut() = entry;
        (self.told)();
    }

    /// The token to send now: the kept one; or, when it ends within a
    /// minute, the one of a renewal ([`Server::renewed`]).
    pub async fn bearer(self: &Rc<Self>, web: &Web) -> Result<Bearer, NoBearer> {
        let current = self.current()?;
        let ends = self
            .standing
            .borrow()
            .grant()
            .filter(|grant| grant.refresh.is_some())
            .and_then(|grant| grant.expires);
        match ends {
            Some(ends) if ends <= now() + RENEWED_BEFORE => {
                match self.renewed(web, &current).await {
                    // Not ended yet: the server may still take it.
                    Err(NoBearer::ForNow(_)) if now() < ends => Ok(current),
                    renewed => renewed,
                }
            }
            _ => Ok(current),
        }
    }

    /// The token to send after the server refused `refused`: the current
    /// one, if it was renewed since; else a renewal's.
    ///
    /// One renewal at a time: one under way is waited on, and its end
    /// answers each who waited, a failure too, without asking the
    /// provider again; a call that comes after it ended starts the next.
    /// The renewal runs to its end on a task of its own, whoever stops
    /// waiting, as the agent hanging up (see [`Server::renew`]).
    pub async fn renewed(self: &Rc<Self>, web: &Web, refused: &Bearer) -> Result<Bearer, NoBearer> {
        loop {
            if self.generation.get() != refused.generation {
                return self.current();
            }
            let under_way = self
                .renewing
                .borrow()
                .as_ref()
                .map(|renewing| (renewing.generation, renewing.ended.clone()));
            let (generation, mut ended) = match under_way {
                Some(under_way) => under_way,
                None => match self.start_renewal(web) {
                    Some(started) => started,
                    None => return self.current(),
                },
            };
            let renewal = match ended.wait_for(Option::is_some).await {
                Ok(ended) => ended.clone(),
                Err(_) => None,
            };
            if generation != refused.generation {
                continue;
            }
            return match renewal {
                Some(Renewal::Done) => self.current(),
                Some(Renewal::ForNow(why)) => Err(NoBearer::ForNow(why)),
                None => Err(NoBearer::ForNow(format!(
                    "{} could not renew its token just now: the renewal stopped",
                    self.name
                ))),
            };
        }
    }

    /// Starts renewing the grant that serves now, on a task of its own,
    /// and answers its generation and where its end is told; or `None`
    /// when there is no grant, or nothing renews it, which forgets it.
    fn start_renewal(
        self: &Rc<Self>,
        web: &Web,
    ) -> Option<(u64, tokio::sync::watch::Receiver<Option<Renewal>>)> {
        let grant = self.standing.borrow().grant().cloned()?;
        let generation = self.generation.get();
        let (Some(refresh), Some((id, secret))) = (grant.refresh.clone(), self.client()) else {
            self.drop_grant("Its token stopped working, and nothing renews it.".to_owned());
            return None;
        };
        let (tell, ended) = tokio::sync::watch::channel(None);
        *self.renewing.borrow_mut() = Some(Renewing {
            generation,
            ended: ended.clone(),
        });
        let (server, web) = (Rc::clone(self), web.clone());
        tokio::task::spawn_local(async move {
            let who = (id, secret, refresh);
            let renewal = server.renew(web, grant, who, generation).await;
            *server.renewing.borrow_mut() = None;
            let _ = tell.send(Some(renewal));
        });
        Some((generation, ended))
    }

    /// The renewal of `grant`, of `generation`, as the client and with
    /// the refresh token `who` names, in order: ask the provider, on the
    /// blocking pool; on tokens, write the grant's file, then serve the
    /// new grant; refused for good, forget the grant; refused for now,
    /// change nothing. What the human did meanwhile, disconnecting,
    /// connecting anew, or taking the entry out, wins. A crash between
    /// the provider's answer and the write loses the grant: the human
    /// connects again.
    async fn renew(
        &self,
        web: Web,
        grant: Grant,
        who: (String, Option<Secret>, Secret),
        generation: u64,
    ) -> Renewal {
        let asked = {
            let grant = grant.clone();
            tokio::task::spawn_blocking(move || {
                let (id, secret, refresh) = who;
                let who = Who {
                    id: &id,
                    secret: secret.as_ref(),
                };
                oauth::refresh(
                    &web,
                    &grant.token,
                    grant.proof,
                    who,
                    &refresh,
                    &grant.resource,
                )
            })
        };
        let answered = asked
            .await
            .unwrap_or_else(|error| Err(Refused::ForNow(error.to_string())));
        let still = self.standing.borrow().grant() == Some(&grant)
            && self.generation.get() == generation
            && (!self.let_go.get() || read(&self.name).as_ref() == Some(&grant));
        match answered {
            Ok(tokens) if still => {
                let renewed = grant.renewed_with(tokens);
                if let Err(error) = keep(&self.name, &renewed) {
                    tracing::error!(server = %self.name, "its renewed tokens are not kept: {error}");
                }
                self.generation.set(self.generation.get() + 1);
                if let Some(kept) = self.standing.borrow_mut().grant_mut() {
                    *kept = renewed;
                }
                self.say();
                tracing::info!(server = %self.name, "its token was renewed");
                Renewal::Done
            }
            Err(Refused::ForGood(why)) if still => {
                self.drop_grant(format!("Its tokens stopped working: {why}."));
                Renewal::Done
            }
            Err(Refused::NoClient(why)) if still => {
                self.forget_client();
                self.drop_grant(format!("Its tokens stopped working: {why}."));
                Renewal::Done
            }
            Ok(_) | Err(Refused::ForGood(_) | Refused::NoClient(_)) => Renewal::Done,
            Err(Refused::ForNow(why)) => {
                tracing::warn!(server = %self.name, "its token was not renewed: {why}");
                Renewal::ForNow(format!(
                    "{} could not renew its token just now: {why}",
                    self.name
                ))
            }
        }
    }

    /// The token kept now, as it is.
    pub fn current(&self) -> Result<Bearer, NoBearer> {
        let standing = self.standing.borrow();
        if let Standing::Open = &*standing {
            return Err(NoBearer::Open);
        }
        match standing.grant() {
            Some(grant) => Ok(Bearer {
                token: grant.access.clone(),
                generation: self.generation.get(),
            }),
            None => Err(NoBearer::Unconnected(self.unconnected())),
        }
    }

    /// What an agent is told of a server the human is to connect.
    pub fn unconnected(&self) -> String {
        format!(
            "{} is not connected. Ask the human to connect it in Cox's settings, under MCP \
             servers; its tools come once they have.",
            self.name
        )
    }

    /// The client Cox asks as, its id and its secret: the one the entry
    /// gives, which the human registered, or else the one Cox registered
    /// itself as, if it did.
    pub fn client(&self) -> Option<(String, Option<Secret>)> {
        match &self.entry.borrow().client {
            Client::Given { id, secret } => Some((id.clone(), secret.clone())),
            Client::Registers => {
                let registration = self.registration.borrow();
                let registration = registration.as_ref()?;
                Some((registration.id.clone(), registration.secret.clone()))
            }
        }
    }

    /// How the client Cox registered itself as proves itself, if one is
    /// kept that was registered to be sent back to `redirect`, and at
    /// `at` where the server names a place to register now: one
    /// registered elsewhere, or for another redirect, is not asked as
    /// again.
    pub fn registered_at(&self, at: Option<&url::Url>, redirect: &url::Url) -> Option<Proof> {
        let registration = self.registration.borrow();
        let registration = registration.as_ref()?;
        let registered_for = &registration.registered_for;
        let there = at.is_none_or(|at| registered_for.at == at.as_str());
        (there && registered_for.redirect == redirect.as_str()).then_some(registration.proof)
    }

    /// Keeps `registered`, the client Cox was just registered as at `at`
    /// to be sent back to `redirect`, in place of the one kept before.
    /// Tokens given to that one are no tokens of this: they are
    /// forgotten.
    ///
    /// # Errors
    ///
    /// When its file cannot be written: nothing changes.
    pub fn register(
        &self,
        at: &url::Url,
        redirect: &url::Url,
        registered: Registered,
    ) -> io::Result<()> {
        let registration = Registration {
            registered_for: RegisteredFor {
                url: self.entry.borrow().url.to_string(),
                at: at.to_string(),
                redirect: redirect.to_string(),
            },
            id: registered.id,
            secret: registered.secret,
            proof: registered.proof,
        };
        keep_client(&self.name, &registration)?;
        *self.registration.borrow_mut() = Some(registration);
        if self.standing.borrow().grant().is_some() {
            self.drop_grant("It was given to a client Cox is no more.".to_owned());
        }
        tracing::info!(server = %self.name, "Cox registered itself as a client of it");
        Ok(())
    }

    /// Forgets the client Cox registered itself as, and its file, as the
    /// provider knows it no more: the next connect registers anew.
    pub fn forget_client(&self) {
        if self.registration.take().is_some() {
            remove(client_file(&self.name));
        }
    }

    /// Ends an authorization that found no client to ask as: the entry
    /// names none, and the server registered none, saying `refused` if
    /// it was asked. The server stands `NeedsClient`, or `Connected`
    /// again on the grant that served beside it, saying so.
    pub fn needs_client(&self, refused: Option<String>) {
        let grant = self.standing.borrow().grant().cloned();
        self.stand(match grant {
            Some(grant) => {
                let refused =
                    refused.unwrap_or_else(|| "the provider registers no client.".to_owned());
                let failed = Some(format!("It needs a client ID to connect again: {refused}"));
                Standing::Connected { grant, failed }
            }
            None => Standing::NeedsClient { refused },
        });
    }

    /// The server asked for a token where none was kept: it stands
    /// `Unconnected` from `Open`. Anything else stays. What it asked with
    /// is kept for the next authorization.
    pub fn asked_for_one(&self, challenge: &Challenge) {
        *self.challenged.borrow_mut() = Some(challenge.clone());
        if matches!(&*self.standing.borrow(), Standing::Open) {
            self.stand(Standing::Unconnected { why: None });
        }
    }

    /// What the server last asked with a 401, if it did.
    pub fn challenged(&self) -> Option<Challenge> {
        self.challenged.borrow().clone()
    }

    /// Begins what the human asked of the authorization, giving up what
    /// was under way, and answers its number, for [`Server::is`].
    pub fn begin(&self) -> u64 {
        self.attempt.set(self.attempt.get() + 1);
        self.attempt.get()
    }

    /// The hub holds it no more: gives up what was under way, and leaves
    /// its file be, unless the file still keeps the grant a renewal is of.
    pub fn let_go(&self) {
        self.begin();
        self.let_go.set(true);
    }

    /// The number of what the human last asked of the authorization.
    pub fn attempt(&self) -> u64 {
        self.attempt.get()
    }

    /// Whether `attempt` is still what the human last asked.
    pub fn is(&self, attempt: u64) -> bool {
        self.attempt.get() == attempt
    }

    /// Stands `Awaiting` on `flight`, beside the grant that serves now:
    /// the browser is to open its address.
    pub fn await_callback(&self, flight: Flight) {
        let grant = self.standing.borrow().grant().cloned();
        self.stand(Standing::Awaiting(Box::new(flight), grant));
    }

    /// The `state` of the authorization in flight, if one is.
    pub fn flight(&self) -> Option<String> {
        match &*self.standing.borrow() {
            Standing::Awaiting(flight, _) => Some(flight.state.clone()),
            _ => None,
        }
    }

    /// Takes the flight whose `state` came back, to exchange its code:
    /// the server stands `Exchanging`, so a second callback finds none.
    pub fn take_flight(&self, state: &str) -> Option<Flight> {
        if self.flight().as_deref() != Some(state) {
            return None;
        }
        let Standing::Awaiting(flight, grant) = self.standing.replace(Standing::Open) else {
            unreachable!("a flight is in the standing");
        };
        *self.standing.borrow_mut() = Standing::Exchanging(grant);
        self.say();
        Some(*flight)
    }

    /// Whether a code is being exchanged.
    pub fn exchanging(&self) -> bool {
        matches!(&*self.standing.borrow(), Standing::Exchanging(_))
    }

    /// Keeps `grant`, then stands `Connected`: the end of a flight.
    ///
    /// # Errors
    ///
    /// When its file cannot be written: the standing stays.
    pub fn connected(&self, grant: Grant) -> io::Result<()> {
        keep(&self.name, &grant)?;
        self.generation.set(self.generation.get() + 1);
        self.stand(Standing::Connected {
            grant,
            failed: None,
        });
        tracing::info!(server = %self.name, "it is connected");
        Ok(())
    }

    /// Ends an authorization that gave no tokens: the server stands
    /// `Connected` again on the grant that served beside it, saying
    /// `why`, or `Unconnected`, with `why`.
    pub fn settle(&self, why: Option<String>) {
        if let Some(why) = &why {
            tracing::warn!(server = %self.name, "it was not connected: {why}");
        }
        let grant = self.standing.borrow().grant().cloned();
        self.stand(match grant {
            Some(grant) => Standing::Connected { grant, failed: why },
            None => Standing::Unconnected { why },
        });
    }

    /// Forgets the grant and its file; stands `Unconnected`. The client
    /// Cox registered itself as stays, to connect again as.
    pub fn disconnect(&self) {
        self.begin();
        remove(file(&self.name));
        self.stand(Standing::Unconnected { why: None });
    }

    /// Forgets the grant and its file, as its tokens stopped working,
    /// saying `why`: an authorization in flight goes on without it.
    fn drop_grant(&self, why: String) {
        tracing::warn!(server = %self.name, "{why}");
        remove(file(&self.name));
        let was = self.standing.replace(Standing::Open);
        self.stand(match was {
            Standing::Awaiting(flight, _) => Standing::Awaiting(flight, None),
            Standing::Exchanging(_) => Standing::Exchanging(None),
            Standing::Open
            | Standing::Unconnected { .. }
            | Standing::Expired { .. }
            | Standing::NeedsClient { .. }
            | Standing::Connected { .. } => Standing::Expired { why },
        });
    }

    /// Stands as `standing`, and tells the relays and the rows. Why no
    /// session was opened is forgotten: it was said of the standing
    /// before, and a relay that fails again says it again.
    fn stand(&self, standing: Standing) {
        *self.standing.borrow_mut() = standing;
        self.unopened.take();
        self.say();
    }

    /// Keeps `why` a session could not be opened, or that one was, with
    /// `None`. The rows are told only when that changes: a relay that
    /// tries again and fails the same way tells nothing.
    pub fn opens(&self, why: Option<String>) {
        if *self.unopened.borrow() == why {
            return;
        }
        *self.unopened.borrow_mut() = why;
        (self.told)();
    }

    /// Why the last session could not be opened, if it could not.
    pub fn unopened(&self) -> Option<String> {
        self.unopened.borrow().clone()
    }

    /// Tells the relays and the rows that the standing changed.
    fn say(&self) {
        self.changed.send_modify(|changes| *changes += 1);
        (self.told)();
    }

    /// Whether the human is to connect it before a message passes: what
    /// makes a relay answer in its place.
    pub fn needs_connecting(&self) -> bool {
        matches!(
            &*self.standing.borrow(),
            Standing::Unconnected { .. } | Standing::Expired { .. } | Standing::NeedsClient { .. }
        )
    }

    /// Whether a message can be sent it now: with its token, or with
    /// none while it asks for none.
    pub fn passes(&self) -> bool {
        let standing = self.standing.borrow();
        matches!(&*standing, Standing::Open) || standing.grant().is_some()
    }

    /// Counts one more agent connected, until what it answers is dropped.
    pub fn linked(self: &Rc<Self>) -> Linked {
        self.links.set(self.links.get() + 1);
        (self.told)();
        Linked(Rc::clone(self))
    }

    /// As the settings screen shows it.
    pub fn row(&self) -> super::Row {
        let standing = match &*self.standing.borrow() {
            Standing::Open => super::Standing::Open,
            Standing::Unconnected { why } => super::Standing::Unconnected { why: why.clone() },
            Standing::Expired { why } => super::Standing::Expired { why: why.clone() },
            Standing::NeedsClient { refused } => super::Standing::NeedsClient {
                refused: refused.clone(),
            },
            Standing::Awaiting(flight, _) => super::Standing::Awaiting {
                authorize: flight.authorize.to_string(),
                redirect: flight.redirect.to_string(),
                listening: flight.listening(),
            },
            Standing::Exchanging(_) => super::Standing::Exchanging,
            Standing::Connected { grant, failed } => super::Standing::Connected {
                expires: grant.expires,
                scopes: grant.scopes.clone(),
                failed: failed.clone(),
            },
        };
        super::Row {
            name: self.name.as_str().to_owned(),
            standing,
            sessions: self.links.get(),
            unopened: self.unopened(),
        }
    }

    /// Wakes when the standing changes.
    pub fn watch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }
}

/// One agent connected to a server, counted until this is dropped.
pub struct Linked(Rc<Server>);

impl Drop for Linked {
    fn drop(&mut self) {
        self.0.links.set(self.0.links.get().saturating_sub(1));
        (self.0.told)();
    }
}

/// Where the grant of the server named `name` is kept.
fn file(name: &Name) -> Option<PathBuf> {
    Some(cox_core::storage::path(Kept::McpGrants)?.join(format!("{name}.json")))
}

/// Where the client Cox registered itself as with the server named
/// `name` is kept. No server is named with a `.`, so no server's tokens
/// are kept there.
fn client_file(name: &Name) -> Option<PathBuf> {
    Some(cox_core::storage::path(Kept::McpGrants)?.join(format!("{name}.client.json")))
}

/// The client kept as registered for the server named `name`, if it was
/// registered for the URL `entry` says.
fn registered(name: &Name, entry: &Remote) -> Option<Registration> {
    let file = client_file(name)?;
    let bytes = fs::read(&file).ok()?;
    let registration = serde_json::from_slice::<Registration>(&bytes)
        .inspect_err(|error| tracing::warn!("{} is no client: {error}", file.display()))
        .ok()?;
    if registration.registered_for.url == entry.url.as_str() {
        return Some(registration);
    }
    tracing::info!(server = %name, "its kept client was registered for another server");
    None
}

/// Keeps `registration` for the server named `name`, for the human
/// alone.
fn keep_client(name: &Name, registration: &Registration) -> io::Result<()> {
    let file =
        client_file(name).ok_or_else(|| io::Error::other("there is no place to keep a client"))?;
    let json = serde_json::to_vec_pretty(registration).map_err(io::Error::other)?;
    cox_core::storage::keep_secret(&file, &json)
}

/// The grant kept for the server named `name`, if it was given for the
/// URL `entry` says and the client `id`. One given for another URL or
/// client is left be, never sent: it serves again once the entry names
/// what it was given for.
fn kept(name: &Name, entry: &Remote, id: Option<&str>) -> Option<Grant> {
    let grant = read(name)?;
    let given_for = id.map(|id| GivenFor {
        url: entry.url.to_string(),
        client_id: id.to_owned(),
    });
    if Some(&grant.given_for) == given_for.as_ref() {
        return Some(grant);
    }
    tracing::info!(server = %name, "its kept tokens were given for another server or client");
    None
}

/// The grant in the file of the server named `name`, whatever it was
/// given for.
fn read(name: &Name) -> Option<Grant> {
    let file = file(name)?;
    let bytes = fs::read(&file).ok()?;
    serde_json::from_slice::<Grant>(&bytes)
        .inspect_err(|error| tracing::warn!("{} is no grant: {error}", file.display()))
        .ok()
}

/// The id of the client `entry` names, if the human wrote one there.
fn client_id(entry: &Remote) -> Option<&str> {
    match &entry.client {
        Client::Given { id, .. } => Some(id),
        Client::Registers => None,
    }
}

/// Keeps `grant` for the server named `name`, for the human alone.
fn keep(name: &Name, grant: &Grant) -> io::Result<()> {
    let file = file(name).ok_or_else(|| io::Error::other("there is no place to keep tokens"))?;
    let json = serde_json::to_vec_pretty(grant).map_err(io::Error::other)?;
    cox_core::storage::keep_secret(&file, &json)
}

/// Takes away `file`, a server's grant or its client, if it is there.
fn remove(file: Option<PathBuf>) {
    let Some(file) = file else {
        return;
    };
    match fs::remove_file(&file) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::error!("{} stays: {error}", file.display()),
    }
}

/// Takes away the grants and the clients kept for servers `mcp.json`
/// lists no more, by whether `listed` says a name is still listed.
pub fn sweep(listed: impl Fn(&str) -> bool) {
    let Some(folder) = cox_core::storage::path(Kept::McpGrants) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = path.file_name().and_then(|name| name.to_str());
        let of = name
            .and_then(|name| name.split_once('.'))
            .filter(|(_, kind)| matches!(*kind, "json" | "client.json"))
            .map(|(server, _)| server);
        if of.is_some_and(|server| !listed(server)) {
            tracing::info!("{} is of a server listed no more", path.display());
            let _ = fs::remove_file(&path);
        }
    }
}
