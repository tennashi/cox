//! The other machines whose coxd runs chats for this one, as this coxd,
//! their home, reaches them (see [`crate::daemon::peers::guests`] for the other
//! side).
//!
//! Each machine of the settings ([`Machine`]) has one connection, on a
//! task of the daemon's thread: a command, `ssh` but for tests, that runs
//! Cox's relay there, `cox --mcp <data>/run/peer.sock`, which carries the
//! lines the two coxds say and starts nothing. The coxd there greets
//! first, home greets back, and they talk in the highest version both
//! speak. How home stands with the machine is one value, [`Reached`],
//! which all that asks reads. When the connection ends, it is dialed again,
//! each wait longer, while a chat kept here runs there and is not done; a
//! machine nothing needs is dialed again only once asked.
//!
//! Each time the connection comes up, home asks the coxd there which chats
//! it runs for home, and closes those home is done with or no longer
//! keeps, so that however Cox stopped on either side, the two agree. Then
//! it sends each chat there the orders owed it, and follows each from how
//! far its copy here is written: each batch the coxd there sends is
//! written to the copy once ([`Store::keep_synced`]), and the daemon hears
//! of it ([`MachineSaid`]). Code comes back through Git: home pushes the
//! commit a chat starts from before it opens there, and fetches its
//! branch as its turns end.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::future::Future as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use cox_core::peer::{
    self, Answered, Ask, Batch, Frame, Greeting, Handle, Hosted, InstallId, Order, Peer, Seq,
    Stands, Work,
};
use cox_core::store::{self, Away, KeptAway, Store, Synced};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Notify, oneshot, watch};

use crate::host::telemetry::{Counter, Telemetry};
use crate::settings::Machine;

/// How long the coxd of a machine has to greet, from the dial on.
const GREETING_WAIT: Duration = Duration::from_secs(30);

/// How long the connection waits to dial again after it ended, at first;
/// each wait after is twice the one before, up to [`LAST_WAIT`].
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LAST_WAIT: Duration = Duration::from_mins(5);

/// How long a connection lasts for the wait after it ends to start again
/// from [`FIRST_WAIT`]: one that ends sooner, as when the coxd there
/// greets and goes, waits longer each time.
const STEADY: Duration = Duration::from_mins(1);

/// How long a Git command that reaches another machine may take, past
/// which it is stopped, as one whose connection hangs would never end.
const GIT_WAIT: Duration = Duration::from_mins(10);

/// How many lines the machine may say before the greeting, which home
/// lets go of, as a shell's startup files there print before Cox's relay
/// runs.
const LINES_BEFORE_GREETING: usize = 20;

/// How home reaches a machine: what runs Cox's relay there, `ssh` (see
/// [`ssh`]), and where Git reaches a repository there, over `ssh` too; or,
/// in a test, a command and a path that reach a coxd on this machine.
#[derive(Clone)]
pub struct Dial {
    pub relay: Arc<Relay>,
    pub git: Arc<GitAt>,
}

/// What runs Cox's relay on a machine.
pub type Relay = dyn Fn(&Machine) -> Command + Send + Sync;

/// Where Git reaches the repository at a path of a machine.
pub type GitAt = dyn Fn(&Machine, &Path) -> String + Send + Sync;

impl Dial {
    /// Over `ssh`, as the settings say to reach each machine.
    #[must_use]
    pub fn ssh() -> Self {
        Self {
            relay: Arc::new(ssh),
            git: Arc::new(|machine, repository| {
                format!("ssh://{}{}", machine.ssh, repository.display())
            }),
        }
    }
}

/// What the connections tell the daemon.
#[derive(Debug)]
pub enum MachineSaid {
    /// The copy `away` was written as far as the coxd that runs its chat
    /// sent, and the chat stands there as `stands`.
    Mirrored { away: Away, stands: Stands },
    /// Home fetched the branch of the copy `away`, or could not, with why.
    Fetched {
        away: Away,
        fetched: Result<Fetched, String>,
    },
    /// The coxd there keeps no chat for the copy `away`, which it opened:
    /// it was deleted there.
    Gone { away: Away },
}

/// A branch of a chat away, fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// The commit it is at.
    pub commit: String,
    /// How many commits it is past the one the chat started from.
    pub past: u64,
}

/// How home stands with a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reached {
    /// Not dialed yet in this run.
    Untried,
    Up(Up),
    Down {
        why: Down,
        /// Since when, in milliseconds since the epoch.
        since: i64,
    },
}

/// The coxd a machine runs, as it greeted home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Up {
    pub runner: InstallId,
    /// What its build is, as it says, for the human to read.
    pub build: String,
    /// The version the two talk in.
    pub version: u32,
    /// Since when, in milliseconds since the epoch.
    pub since: i64,
}

/// Why home does not reach the coxd of a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Down {
    /// The settings list no machine of the name.
    NotListed(String),
    /// The machine was not reached, or the connection to it was lost, as
    /// `ssh` says.
    Unreachable(String),
    /// The machine has no Cox where the settings say.
    NoCox(String),
    /// Cox is there, but no coxd listens there for other machines: none
    /// runs, or it is of a build from before it did.
    NotListening(String),
    /// The coxd there speaks no version this one does.
    TooFarApart(peer::TooFarApart),
}

impl fmt::Display for Down {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotListed(name) => {
                write!(formatter, "the settings list no machine named `{name}`")
            }
            Self::Unreachable(why) => write!(formatter, "it cannot be reached: {why}"),
            Self::NoCox(why) => write!(formatter, "Cox is not where the settings say: {why}"),
            Self::NotListening(why) => write!(
                formatter,
                "Cox is there, but no coxd of it takes chats from other machines: it does \
                 not run, or is older than one that does ({why})"
            ),
            Self::TooFarApart(apart) => write!(formatter, "{apart}"),
        }
    }
}

/// Why what home asked of the coxd of a machine was not done, as far as
/// home can tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotDone {
    /// The coxd there answered that it could not do it: why.
    Refused(String),
    /// It did not reach the coxd there, which so did not do it: why.
    NotSent(String),
    /// It went, but the connection ended before the answer came, so the
    /// coxd there may have done it: why.
    Unanswered(String),
}

impl fmt::Display for NotDone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) | Self::NotSent(why) | Self::Unanswered(why) => {
                formatter.write_str(why)
            }
        }
    }
}

/// The machines of the settings, and home's connection to each that was
/// needed or asked for in this run.
pub struct Machines {
    shared: Rc<Shared>,
    links: RefCell<HashMap<String, MachineLink>>,
    telemetry: Telemetry,
}

/// What the connections share.
struct Shared {
    store: Rc<Store>,
    /// This coxd, as it greets another.
    home: Peer,
    dial: Dial,
    listed: RefCell<Vec<Machine>>,
    /// What the daemon is told.
    said: UnboundedSender<MachineSaid>,
}

impl Shared {
    fn machine(&self, name: &str) -> Option<Machine> {
        self.listed
            .borrow()
            .iter()
            .find(|machine| machine.name == name)
            .cloned()
    }

    /// Whether a chat kept here runs on the machine `name` and is not
    /// done, or is owed an order, so that its connection is to be kept.
    fn needs(&self, name: &str) -> bool {
        self.copies_on(name)
            .iter()
            .any(|copy| !copy.done || copy.owes)
    }

    /// The copies kept here of the chats that run on the machine `name`.
    fn copies_on(&self, name: &str) -> Vec<KeptAway> {
        self.store
            .away()
            .inspect_err(|error| tracing::error!("the chats away cannot be read: {error:#}"))
            .unwrap_or_default()
            .into_iter()
            .filter(|copy| copy.machine == name)
            .collect()
    }

    /// What both coxds name the copy `away` by.
    fn handle(&self, away: Away) -> Handle {
        Handle {
            home: self.home.install.clone(),
            chat: away.chat().number(),
        }
    }
}

/// Home's connection to one machine, as the rest of coxd holds it.
struct MachineLink {
    dialed: watch::Receiver<Dialed>,
    asks: UnboundedSender<Asking>,
    wake: Rc<Notify>,
}

/// How a connection stands, and how many times it was dialed.
#[derive(Clone, Debug)]
struct Dialed {
    reached: Reached,
    dials: u64,
}

/// What is asked of the coxd of a machine, and where its answer goes.
struct Asking {
    ask: Ask,
    answer: oneshot::Sender<Result<Answered, NotDone>>,
}

impl Machines {
    /// The machines `listed`, reached as `dial` says, greeted as `home`,
    /// each with the chats `store` keeps as running there, telling the
    /// daemon on `said` how those go. None is dialed before
    /// [`Self::start`].
    #[must_use]
    pub fn new(
        store: Rc<Store>,
        home: Peer,
        listed: Vec<Machine>,
        dial: Dial,
        said: UnboundedSender<MachineSaid>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                store,
                home,
                dial,
                listed: RefCell::new(listed),
                said,
            }),
            links: RefCell::new(HashMap::new()),
            telemetry: Telemetry::off(),
        }
    }

    /// The machines, with what comes of what is asked of them counted on
    /// `telemetry`.
    #[must_use]
    pub fn measured_by(mut self, telemetry: Telemetry) -> Self {
        self.telemetry = telemetry;
        self
    }

    /// How home stands with each machine of the settings now.
    #[must_use]
    pub fn all_reached(&self) -> Vec<Reached> {
        let listed: Vec<String> = self
            .shared
            .listed
            .borrow()
            .iter()
            .map(|machine| machine.name.clone())
            .collect();
        listed.iter().map(|name| self.reached(name)).collect()
    }

    /// The machine named `name` in the settings, as they were last read.
    #[must_use]
    pub fn machine(&self, name: &str) -> Option<Machine> {
        self.shared.machine(name)
    }

    /// Dials each machine a chat kept here runs on and is not done. Only
    /// on the daemon's thread, whose tasks the connections are.
    pub fn start(&self) {
        let listed: Vec<String> = self
            .shared
            .listed
            .borrow()
            .iter()
            .map(|machine| machine.name.clone())
            .collect();
        for name in listed {
            if self.shared.needs(&name) {
                self.link(&name);
            }
        }
    }

    /// Takes the machines of the settings as they are now, `listed`: a
    /// machine dropped from them is not dialed again.
    pub fn relist(&self, listed: Vec<Machine>) {
        *self.shared.listed.borrow_mut() = listed;
    }

    /// How home stands with the machine `name` now.
    #[must_use]
    pub fn reached(&self, name: &str) -> Reached {
        if self.shared.machine(name).is_none() {
            return Reached::Down {
                why: Down::NotListed(name.to_owned()),
                since: store::now(),
            };
        }
        self.links
            .borrow()
            .get(name)
            .map_or(Reached::Untried, |link| {
                link.dialed.borrow().reached.clone()
            })
    }

    /// Waits until how home stands with the machine `name` changes, and
    /// answers how it stands then; at once for a machine not listed.
    pub async fn changed(&self, name: &str) -> Reached {
        let Some((mut dialed, _)) = self.link(name) else {
            return self.reached(name);
        };
        dialed.borrow_and_update();
        let _ = dialed.changed().await;
        self.reached(name)
    }

    /// Reaches the machine `name`, dialing it when it is not up, and
    /// answers how that went.
    ///
    /// # Errors
    ///
    /// Why the machine is not reached.
    pub async fn reach(&self, name: &str) -> Result<Up, Down> {
        let Some((mut dialed, wake)) = self.link(name) else {
            return Err(Down::NotListed(name.to_owned()));
        };
        let dials = {
            let now = dialed.borrow_and_update();
            if let Reached::Up(up) = &now.reached {
                return Ok(up.clone());
            }
            now.dials
        };
        wake.notify_one();
        loop {
            if dialed.changed().await.is_err() {
                return Err(Down::NotListed(name.to_owned()));
            }
            let now = dialed.borrow_and_update();
            match &now.reached {
                Reached::Up(up) => return Ok(up.clone()),
                Reached::Down { why, .. } if now.dials > dials => return Err(why.clone()),
                _ => {}
            }
        }
    }

    /// Asks the coxd of the machine `name` `ask`, reaching it first, and
    /// answers what it answered.
    ///
    /// # Errors
    ///
    /// Why it was not done: the machine is not reached, the coxd there
    /// could not do it, or the connection ended before it answered.
    pub async fn ask(&self, name: &str, ask: Ask) -> Result<Answered, NotDone> {
        let answered = self.ask_uncounted(name, ask).await;
        let result = match &answered {
            Ok(_) => "done",
            Err(NotDone::Refused(_)) => "refused",
            Err(NotDone::NotSent(_)) => "not_sent",
            Err(NotDone::Unanswered(_)) => "unanswered",
        };
        self.telemetry.count(Counter::MachineAsks, &[result]);
        answered
    }

    /// [`Self::ask`], uncounted.
    async fn ask_uncounted(&self, name: &str, ask: Ask) -> Result<Answered, NotDone> {
        self.reach(name)
            .await
            .map_err(|down| NotDone::NotSent(down.to_string()))?;
        let asks = self
            .links
            .borrow()
            .get(name)
            .map(|link| link.asks.clone())
            .ok_or_else(|| NotDone::NotSent(Down::NotListed(name.to_owned()).to_string()))?;
        asked(&asks, ask).await
    }

    /// Sends the chats on the machine `name` the orders owed them, now if
    /// it is up, or else once it is: answers whether it is up.
    pub fn deliver(&self, name: &str) -> bool {
        let Some((dialed, wake)) = self.link(name) else {
            return false;
        };
        if !matches!(dialed.borrow().reached, Reached::Up(_)) {
            wake.notify_one();
            return false;
        }
        let asks = self.links.borrow().get(name).map(|link| link.asks.clone());
        if let Some(asks) = asks {
            let (name, shared) = (name.to_owned(), Rc::clone(&self.shared));
            tokio::task::spawn_local(async move { deliver(&name, &shared, &asks).await });
        }
        true
    }

    /// Follows the copy `away` of a chat on the machine `name` from how far
    /// it is written, as the connection does for each as it comes up.
    ///
    /// # Errors
    ///
    /// Why the machine is not reached, or does not run the chat.
    pub async fn follow(&self, name: &str, away: Away) -> Result<(), String> {
        let since = self
            .shared
            .copies_on(name)
            .into_iter()
            .find(|copy| copy.chat == away)
            .map(|copy| copy.cursor)
            .ok_or("no such chat is kept here")?;
        let follow = Ask::Follow {
            handle: self.shared.handle(away),
            since,
        };
        self.ask(name, follow)
            .await
            .map(|_| ())
            .map_err(|why| why.to_string())
    }

    /// Makes the machine `name` ready for a chat that works on `work`, of
    /// the repository `home` of this machine, a directory of the project
    /// `project`: reaches it, has it place the repository, and pushes the
    /// commit the chat starts from to it. Answers where the repository is
    /// there.
    ///
    /// # Errors
    ///
    /// Why the machine is not reached, or cannot take the chat.
    pub async fn ready(
        &self,
        name: &str,
        project: &str,
        work: &Work,
        home: &Path,
    ) -> Result<PathBuf, String> {
        let machine = self
            .machine(name)
            .ok_or_else(|| Down::NotListed(name.to_owned()).to_string())?;
        self.reach(name).await.map_err(|down| down.to_string())?;
        let origin = git(home, &["remote", "get-url", "origin"])
            .await
            .ok()
            .map(|origin| without_secrets(&origin));
        let place = Ask::Place {
            project: project.to_owned(),
            directory: work.directory.clone(),
            origin,
        };
        let repository = match self.ask(name, place).await.map_err(|why| why.to_string())? {
            Answered::Placed { repository } => repository,
            answer => return Err(format!("it answered {answer:?} to where its repository is")),
        };
        let to = (self.shared.dial.git)(&machine, &repository);
        let refspec = format!("+{}:{}", work.from, peer::start_ref(&work.branch));
        git(home, &["push", "--quiet", &to, &refspec])
            .await
            .map_err(|why| format!("the commit {} could not be pushed there: {why}", work.from))?;
        Ok(repository)
    }

    /// Fetches the branch of the copy `away`, which works on `work` in
    /// `repository` on the machine `name`, into `home`, the repository
    /// of this machine it is of, as `cox-<name>/<branch>`, and tells the
    /// daemon how that went.
    pub fn fetch(&self, name: &str, away: Away, work: Work, repository: &Path, home: PathBuf) {
        let Some(machine) = self.machine(name) else {
            return;
        };
        let from = (self.shared.dial.git)(&machine, repository);
        let said = self.shared.said.clone();
        tokio::task::spawn_local(async move {
            let kept = fetched_as(&machine.name, &work.branch);
            let refspec = format!("+refs/heads/{}:refs/remotes/{kept}", work.branch);
            let fetched = async {
                git(&home, &["fetch", "--quiet", &from, &refspec]).await?;
                let commit = git(&home, &["rev-parse", &format!("refs/remotes/{kept}")]).await?;
                let past = git(
                    &home,
                    &["rev-list", "--count", &format!("{}..{commit}", work.from)],
                )
                .await?
                .parse()
                .unwrap_or_default();
                Ok(Fetched { commit, past })
            }
            .await;
            let _ = said.send(MachineSaid::Fetched { away, fetched });
        });
    }

    /// The connection to the machine `name`, started now if it was not:
    /// how it stands, and what wakes it to dial.
    fn link(&self, name: &str) -> Option<(watch::Receiver<Dialed>, Rc<Notify>)> {
        self.shared.machine(name)?;
        let mut links = self.links.borrow_mut();
        // One that ended, as the machine left the settings, is started anew
        // for the machine listed again.
        links.retain(|_, link| !link.asks.is_closed());
        let link = links.entry(name.to_owned()).or_insert_with(|| {
            let (tell, dialed) = watch::channel(Dialed {
                reached: Reached::Untried,
                dials: 0,
            });
            let (asks, asked) = unbounded_channel();
            let wake = Rc::new(Notify::new());
            tokio::task::spawn_local(connect(
                name.to_owned(),
                Rc::clone(&self.shared),
                tell,
                asked,
                Rc::clone(&wake),
                asks.clone(),
            ));
            MachineLink { dialed, asks, wake }
        });
        Some((link.dialed.clone(), Rc::clone(&link.wake)))
    }
}

/// Sends `ask` on `asks`, and answers what the coxd there answered.
async fn asked(asks: &UnboundedSender<Asking>, ask: Ask) -> Result<Answered, NotDone> {
    let (answer, answered) = oneshot::channel();
    asks.send(Asking { ask, answer })
        .map_err(|_| NotDone::NotSent("the connection is gone".to_owned()))?;
    // Dropped unanswered, it may have gone: Cox let the connection go.
    answered.await.unwrap_or_else(|_| {
        Err(NotDone::Unanswered(
            "the connection ended before the answer came".to_owned(),
        ))
    })
}

/// Runs `ssh` to the machine, which runs Cox's relay there, `<cox> --mcp
/// <data>/run/peer.sock`, and nothing else: an option Cox does not know
/// would start its window there.
#[must_use]
pub fn ssh(machine: &Machine) -> Command {
    let socket = format!(
        "{}/run/{}",
        machine.data.trim_end_matches('/'),
        crate::daemon::peers::guests::SOCKET
    );
    let relay = format!(
        "{} {} {}",
        remote(&machine.cox),
        crate::agent::mcp::OPTION,
        remote(&socket)
    );
    let mut command = Command::new("ssh");
    command.args([
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=15",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
        "--",
        &machine.ssh,
        &relay,
    ]);
    command
}

/// `path`, a path on another machine, as its shell reads it back: from
/// its home when it starts with `~/`.
fn remote(path: &str) -> String {
    let quoted = |word: &str| format!("'{}'", word.replace('\'', r"'\''"));
    match path.strip_prefix("~/") {
        Some(rest) => format!("~/{}", quoted(rest)),
        None => quoted(path),
    }
}

/// The connection to the machine `name`: dialed when a chat there needs
/// it, or once `wake` is told, and again, each wait longer, once it ends
/// while a chat needs it. How it stands goes on `tell`; what is asked of
/// the machine comes on `asked`, and goes out while it is up.
async fn connect(
    name: String,
    shared: Rc<Shared>,
    tell: watch::Sender<Dialed>,
    mut asked: UnboundedReceiver<Asking>,
    wake: Rc<Notify>,
    asks: UnboundedSender<Asking>,
) {
    let mut wait = FIRST_WAIT;
    let mut first = true;
    loop {
        let needed = shared.needs(&name);
        if !first || !needed {
            if needed {
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = wake.notified() => {}
                }
                wait = (wait * 2).min(LAST_WAIT);
            } else {
                wake.notified().await;
            }
        }
        first = false;
        forget(&wake);
        let Some(machine) = shared.machine(&name) else {
            let why = Down::NotListed(name.clone());
            down(&tell, why.clone());
            refuse(&mut asked, &why);
            return;
        };
        let mut connection = match dial(&machine, &shared).await {
            Ok(connection) => connection,
            Err(why) => {
                tracing::info!(machine = name.as_str(), "not reached: {why}");
                down(&tell, why.clone());
                refuse(&mut asked, &why);
                continue;
            }
        };
        tracing::info!(
            machine = name.as_str(),
            runner = connection.up.runner.as_str(),
            "reached"
        );
        let up_at = tokio::time::Instant::now();
        tell.send_modify(|dialed| {
            dialed.reached = Reached::Up(connection.up.clone());
            dialed.dials += 1;
        });
        let synced = tokio::task::spawn_local(sync(name.clone(), Rc::clone(&shared), asks.clone()));
        let why = connection.serve(&mut asked, &shared, &asks).await;
        synced.abort();
        tracing::info!(machine = name.as_str(), "the connection ended: {why}");
        if up_at.elapsed() >= STEADY {
            wait = FIRST_WAIT;
        }
        down(&tell, why.clone());
        refuse(&mut asked, &why);
    }
}

/// Forgets that `wake` was told before now: a dial that starts answers
/// those who asked.
fn forget(wake: &Notify) {
    let notified = wake.notified();
    tokio::pin!(notified);
    // Polled once, it takes the wake kept for it, if there is one.
    let _ = notified
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()));
}

/// Tells how the connection stands once a dial or a connection ended.
fn down(tell: &watch::Sender<Dialed>, why: Down) {
    tell.send_modify(|dialed| {
        dialed.reached = Reached::Down {
            why,
            since: store::now(),
        };
        dialed.dials += 1;
    });
}

/// Answers what waits to be asked of a machine that is down, `why`.
fn refuse(asked: &mut UnboundedReceiver<Asking>, why: &Down) {
    while let Ok(asking) = asked.try_recv() {
        let _ = asking.answer.send(Err(NotDone::NotSent(why.to_string())));
    }
}

/// A connection to the coxd of a machine, greeted.
struct Joined {
    up: Up,
    child: Child,
    write: ChildStdin,
    read: tokio::io::Lines<BufReader<ChildStdout>>,
    errors: tokio::task::JoinHandle<String>,
}

/// Runs the relay of `machine` and greets the coxd there as `shared` says
/// home is.
async fn dial(machine: &Machine, shared: &Shared) -> Result<Joined, Down> {
    let mut command = (shared.dial.relay)(machine);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command
        .spawn()
        .map_err(|error| Down::Unreachable(format!("the command does not run: {error}")))?;
    let (Some(mut write), Some(read), Some(errors)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(Down::Unreachable("the command has no pipes".to_owned()));
    };
    let errors = tokio::task::spawn_local(last_said(errors));
    let mut read = BufReader::new(read).lines();
    let first = first_json(&mut read, &machine.name);
    let greeting = match tokio::time::timeout(GREETING_WAIT, first).await {
        Err(_) => {
            return Err(Down::Unreachable(format!(
                "nothing answered in {} seconds",
                GREETING_WAIT.as_secs()
            )));
        }
        Ok(Ok(Some(line))) => line,
        Ok(_) => return Err(ended(child, errors).await),
    };
    let runner = match serde_json::from_str::<Greeting>(&greeting) {
        Ok(Greeting::Up(runner)) => runner,
        Ok(Greeting::Down { why }) => return Err(Down::NotListening(why)),
        Ok(Greeting::Unknown) | Err(_) => {
            let said: String = greeting.chars().take(200).collect();
            return Err(Down::NoCox(format!(
                "what answered is not Cox's coxd: {said}"
            )));
        }
    };
    let version = peer::agree(peer::SPEAKS, runner.speaks).map_err(Down::TooFarApart)?;
    let mut line = serde_json::to_vec(&Greeting::Up(shared.home.clone()))
        .expect("a greeting is written as JSON");
    line.push(b'\n');
    if let Err(error) = write.write_all(&line).await {
        return Err(Down::Unreachable(format!(
            "it could not be greeted: {error}"
        )));
    }
    Ok(Joined {
        up: Up {
            runner: runner.install,
            build: runner.build,
            version,
            since: store::now(),
        },
        child,
        write,
        read,
        errors,
    })
}

/// The first line `read` says that is JSON, as a greeting is, letting go
/// of up to [`LINES_BEFORE_GREETING`] lines before it that are not, and
/// telling the log of each; past those, the next line, whatever it is.
async fn first_json(
    read: &mut tokio::io::Lines<BufReader<ChildStdout>>,
    machine: &str,
) -> std::io::Result<Option<String>> {
    for _ in 0..LINES_BEFORE_GREETING {
        let Some(line) = read.next_line().await? else {
            return Ok(None);
        };
        if serde_json::from_str::<serde::de::IgnoredAny>(&line).is_ok() {
            return Ok(Some(line));
        }
        let said: String = line.chars().take(200).collect();
        tracing::info!(machine, "let go of a line said before the greeting: {said}");
    }
    read.next_line().await
}

/// Why the relay ended, `child`, as how it ended and what it said on
/// `errors` tell: the shell's 127 or 126 is no Cox there, `ssh`'s own 255
/// no way there, and any other end of the relay no coxd there.
async fn ended(mut child: Child, errors: tokio::task::JoinHandle<String>) -> Down {
    let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    let said = tokio::time::timeout(Duration::from_secs(1), errors)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let code = match status {
        Ok(Ok(status)) => status.code(),
        _ => None,
    };
    let said = if said.is_empty() {
        code.map_or_else(
            || "it ended".to_owned(),
            |code| format!("it ended with {code}"),
        )
    } else {
        said
    };
    match code {
        Some(255) => Down::Unreachable(said),
        Some(126 | 127) => Down::NoCox(said),
        _ => Down::NotListening(said),
    }
}

/// The last line `errors` said that is not empty.
async fn last_said(errors: tokio::process::ChildStderr) -> String {
    let mut said = String::new();
    let _ = BufReader::new(errors).read_to_string(&mut said).await;
    said.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

impl Joined {
    /// Sends what is `asked` of the coxd there and hands it each answer,
    /// until the connection ends; answers why it ended.
    async fn serve(
        &mut self,
        asked: &mut UnboundedReceiver<Asking>,
        shared: &Rc<Shared>,
        asks: &UnboundedSender<Asking>,
    ) -> Down {
        let mut waiting: HashMap<u64, oneshot::Sender<Result<Answered, NotDone>>> = HashMap::new();
        let mut numbered = 0;
        let lost = loop {
            tokio::select! {
                line = self.read.next_line() => match line {
                    Ok(Some(line)) => match serde_json::from_str::<Frame>(&line) {
                        Ok(Frame::Answer { id, answer }) => {
                            if let Some(waits) = waiting.remove(&id) {
                                let _ = waits.send(answer.map_err(NotDone::Refused));
                            }
                        }
                        Ok(Frame::Batch(batch)) => mirrored(shared, asks, batch),
                        Ok(frame) => tracing::debug!("a machine said what is not read yet: {frame:?}"),
                        Err(error) => tracing::warn!("a machine said what Cox cannot read: {error}"),
                    },
                    Ok(None) => break None,
                    Err(error) => break Some(format!("it could not be heard: {error}")),
                },
                asking = asked.recv() => {
                    let Some(Asking { ask, answer }) = asking else {
                        break Some("Cox let it go".to_owned());
                    };
                    numbered += 1;
                    let mut line = match serde_json::to_vec(&Frame::Ask { id: numbered, ask }) {
                        Ok(line) => line,
                        Err(error) => {
                            let _ = answer.send(Err(NotDone::NotSent(error.to_string())));
                            continue;
                        }
                    };
                    line.push(b'\n');
                    // A line not written whole is not read there.
                    if let Err(error) = self.write.write_all(&line).await {
                        let why = format!("it could not be told: {error}");
                        let _ = answer.send(Err(NotDone::NotSent(why.clone())));
                        break Some(why);
                    }
                    waiting.insert(numbered, answer);
                }
            }
        };
        for (_, waits) in waiting {
            let _ = waits.send(Err(NotDone::Unanswered(
                "the connection ended before the answer came".to_owned(),
            )));
        }
        let status = tokio::time::timeout(Duration::from_secs(2), self.child.wait())
            .await
            .map_or_else(
                |_| {
                    let _ = self.child.start_kill();
                    None
                },
                Result::ok,
            );
        let said = tokio::time::timeout(Duration::from_secs(1), &mut self.errors)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let why = lost.unwrap_or_else(|| {
            if said.is_empty() {
                "the coxd there went".to_owned()
            } else {
                said
            }
        });
        match status.and_then(|status| status.code()) {
            Some(255) => Down::Unreachable(why),
            _ => Down::NotListening(why),
        }
    }
}

/// Closes each chat the coxd of the machine `name` runs for this home that
/// this home is done with, or does not keep as running there, asking on
/// `asks`: one whose closing that coxd took, and stopped before it did it,
/// is owed it again. A coxd of an older build, which lists none, is left as
/// it is.
async fn reconcile(name: &str, shared: &Shared, asks: &UnboundedSender<Asking>) {
    let hosted = match asked(asks, Ask::Guests).await {
        Ok(Answered::Guests { guests }) => guests,
        Ok(answer) => {
            tracing::warn!(machine = name, "the chats there are not listed: {answer:?}");
            return;
        }
        Err(why) => {
            tracing::info!(machine = name, "the chats there are not listed: {why}");
            return;
        }
    };
    let copies = shared.copies_on(name);
    for Hosted { handle, taken } in hosted {
        if handle.home != shared.home.install {
            continue;
        }
        let copy = copies
            .iter()
            .find(|copy| copy.chat.chat().number() == handle.chat);
        match copy {
            Some(copy) if !copy.done => continue,
            // Owed as any order is, so that its place is kept here, and
            // again if it was before: the chat is open there, so a closing
            // it took was not done. One it did not take is owed it still.
            Some(copy) => {
                let have = copy.fetched.as_deref();
                if let Err(error) = shared.store.owe_close_again(copy.chat, taken, have) {
                    tracing::error!(%handle, "a chat home is done with is not closed: {error:#}");
                }
                continue;
            }
            None => {}
        }
        let close = Ask::Tell {
            handle: handle.clone(),
            orders: vec![(Seq(taken.0 + 1), Order::Close { have: None })],
        };
        match asked(asks, close).await {
            Ok(_) => {
                tracing::info!(machine = name, %handle, "closed a chat home is done with");
            }
            Err(why) => {
                tracing::warn!(machine = name, %handle, "a chat home is done with stays: {why}");
            }
        }
    }
}

/// What the connection to the machine `name` does as it comes up, asking
/// on `asks`: closes what home is done with there, sends each chat there
/// what it is owed, and follows each from how far its copy is written.
async fn sync(name: String, shared: Rc<Shared>, asks: UnboundedSender<Asking>) {
    reconcile(&name, &shared, &asks).await;
    deliver(&name, &shared, &asks).await;
    for copy in shared.copies_on(&name) {
        if copy.done && !copy.owes {
            continue;
        }
        let follow = Ask::Follow {
            handle: shared.handle(copy.chat),
            since: copy.cursor,
        };
        match asked(&asks, follow).await {
            Ok(Answered::Gone) => gone(&shared, copy.chat),
            Ok(_) => {}
            Err(why) => {
                tracing::warn!(machine = name.as_str(), chat = %copy.chat.chat(), "not followed: {why}");
            }
        }
    }
}

/// Sends each chat on the machine `name` the orders owed it, asking on
/// `asks`, and forgets those its coxd took.
async fn deliver(name: &str, shared: &Shared, asks: &UnboundedSender<Asking>) {
    for copy in shared.copies_on(name).into_iter().filter(|copy| copy.owes) {
        let orders = match shared.store.owed(copy.chat) {
            Ok(orders) => orders,
            Err(error) => {
                tracing::error!("the orders owed a chat cannot be read: {error:#}");
                continue;
            }
        };
        let tell = Ask::Tell {
            handle: shared.handle(copy.chat),
            orders,
        };
        match asked(asks, tell).await {
            Ok(Answered::Told { taken }) => {
                if let Err(error) = shared.store.took(copy.chat, taken) {
                    tracing::error!("the orders taken are owed still: {error:#}");
                }
            }
            Ok(Answered::Gone) => gone(shared, copy.chat),
            Ok(answer) => tracing::warn!("a machine told orders answered {answer:?}"),
            Err(why) => {
                tracing::warn!(machine = name, chat = %copy.chat.chat(), "orders not taken: {why}");
            }
        }
    }
}

/// Tells the daemon that the coxd there keeps no chat for the copy `away`,
/// unless its opening is owed still, which opens it there once taken.
fn gone(shared: &Shared, away: Away) {
    let opening = shared
        .store
        .owed(away)
        .is_ok_and(|owed| owed.iter().any(|(seq, _)| *seq == Seq::OPEN));
    if !opening {
        let _ = shared.said.send(MachineSaid::Gone { away });
    }
}

/// Writes `batch`, which the coxd of a machine sent of a chat it runs for
/// home, to its copy, asking on `asks` to be sent it again from where the
/// copy is when it does not start there, and tells the daemon.
fn mirrored(shared: &Shared, asks: &UnboundedSender<Asking>, batch: Batch) {
    if batch.handle.home != shared.home.install {
        return;
    }
    let copy = shared
        .store
        .away()
        .unwrap_or_default()
        .into_iter()
        .find(|copy| copy.chat.chat().number() == batch.handle.chat);
    let Some(copy) = copy else {
        tracing::warn!(handle = %batch.handle, "a machine sent a batch of a chat not kept here");
        return;
    };
    let (handle, stands) = (batch.handle.clone(), batch.head.clone());
    match shared
        .store
        .keep_synced(copy.chat, &store::Batch::from(batch))
    {
        Ok(Synced::Applied { .. }) => {
            if let Err(error) = shared.store.took(copy.chat, stands.taken) {
                tracing::error!("the orders taken are owed still: {error:#}");
            }
            let _ = shared.said.send(MachineSaid::Mirrored {
                away: copy.chat,
                stands,
            });
        }
        Ok(Synced::Stale { cursor }) => {
            let follow = Ask::Follow {
                handle,
                since: cursor,
            };
            let (answer, _) = oneshot::channel();
            let _ = asks.send(Asking {
                ask: follow,
                answer,
            });
        }
        Err(error) => tracing::error!(%handle, "a batch is not kept: {error:#}"),
    }
}

/// The URL of a remote, `url`, as another machine may be told it: with no
/// password or token, nor, over HTTP, the user that may stand for one;
/// over `ssh`, which a key opens, the user stays.
fn without_secrets(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let Some((user, host)) = host.rsplit_once('@') else {
        return url.to_owned();
    };
    let user = match user.split_once(':') {
        _ if scheme.starts_with("http") => None,
        Some((user, _)) => Some(user),
        None => Some(user),
    };
    match user {
        Some(user) => format!("{scheme}://{user}@{host}{path}"),
        None => format!("{scheme}://{host}{path}"),
    }
}

/// What home keeps the branch `branch` of a chat on the machine `machine`
/// as, once fetched, among its remote branches: `cox-sub/fix`.
#[must_use]
pub fn fetched_as(machine: &str, branch: &str) -> String {
    format!("cox-{machine}/{branch}")
}

/// Runs Git in `folder` with `args`, as it reaches another machine over
/// `ssh` asking nothing, and answers what it printed; stopped past
/// [`GIT_WAIT`].
async fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    git_within(folder, args, GIT_WAIT).await
}

/// Runs Git as [`git`] does, stopped past `most`.
async fn git_within(folder: &Path, args: &[&str], most: Duration) -> Result<String, String> {
    let running = Command::from(cox_git::git::command())
        .current_dir(folder)
        .args(args)
        .env(
            "GIT_SSH_COMMAND",
            "ssh -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15 \
             -o ServerAliveCountMax=3",
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let ran = tokio::time::timeout(most, running)
        .await
        .map_err(|_| format!("Git did not end in {} seconds", most.as_secs()))?
        .map_err(|error| format!("git does not run: {error}"))?;
    if ran.status.success() {
        Ok(String::from_utf8_lossy(&ran.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&ran.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(cox: &str, data: &str) -> Machine {
        Machine {
            name: "sub".to_owned(),
            ssh: "mac-mini".to_owned(),
            cox: cox.to_owned(),
            data: data.to_owned(),
            permissions: None,
        }
    }

    fn said(command: &Command) -> Vec<String> {
        let command = command.as_std();
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn ssh_runs_only_cox_s_relay_there_its_paths_read_by_the_shell_there() {
        let command = ssh(&machine(
            crate::settings::MACHINE_COX,
            crate::settings::MACHINE_DATA,
        ));
        let words = said(&command);
        assert_eq!(words[0], "ssh");
        assert!(words.contains(&"BatchMode=yes".to_owned()));
        assert_eq!(
            words[words.len() - 3..],
            [
                "--",
                "mac-mini",
                "~/'Applications/Cox.app/Contents/MacOS/Cox' --mcp \
                 ~/'Library/Application Support/Cox/run/peer.sock'"
            ]
        );
        let words = said(&ssh(&machine("/opt/it's/cox", "/srv/cox/")));
        assert_eq!(
            words.last().unwrap(),
            r"'/opt/it'\''s/cox' --mcp '/srv/cox/run/peer.sock'"
        );
    }

    #[test]
    fn git_that_does_not_end_is_stopped_past_its_deadline() {
        let folder = crate::testing::TempDir::new();
        crate::testing::run_git(&folder, &["init", "--quiet"]).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ran = runtime.block_on(git_within(
            &folder,
            // A transport that answers nothing, as a connection that hangs.
            &["-c", "protocol.ext.allow=always", "fetch", "ext::sleep 30"],
            Duration::from_secs(1),
        ));
        assert_eq!(ran, Err("Git did not end in 1 seconds".to_owned()));
    }

    #[test]
    fn a_remote_s_url_is_told_another_machine_with_no_secret_in_it() {
        assert_eq!(
            without_secrets("https://x-access-token:ghs_abc123@github.com/tennashi/cox.git"),
            "https://github.com/tennashi/cox.git"
        );
        assert_eq!(
            without_secrets("https://ghp_abc123@github.com/tennashi/cox"),
            "https://github.com/tennashi/cox"
        );
        assert_eq!(
            without_secrets("ssh://git:secret@example.com:2222/cox.git"),
            "ssh://git@example.com:2222/cox.git"
        );
        for kept in [
            "ssh://git@example.com/cox.git",
            "git@github.com:tennashi/cox.git",
            "https://github.com/tennashi/cox.git",
            "/srv/git/cox.git",
        ] {
            assert_eq!(without_secrets(kept), kept);
        }
    }
}
