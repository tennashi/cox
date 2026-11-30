//! The other machines whose coxd runs chats for this one, as this coxd,
//! their home, reaches them (see [`crate::daemon::guests`] for the other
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
//! keeps, so that however Cox stopped on either side, the two agree.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::future::Future as _;
use std::process::Stdio;
use std::rc::Rc;
use std::time::Duration;

use cox_core::peer::{self, Answered, Ask, Frame, Greeting, Hosted, InstallId, Order, Peer, Seq};
use cox_core::store::{self, Store};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Notify, oneshot, watch};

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

/// How many lines the machine may say before the greeting, which home
/// lets go of, as a shell's startup files there print before Cox's relay
/// runs.
const LINES_BEFORE_GREETING: usize = 20;

/// What runs the relay of a machine: `ssh` (see [`ssh`]), or, in a test,
/// a command that reaches a coxd on this machine.
pub type Dial = Rc<dyn Fn(&Machine) -> Command>;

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
}

/// What the connections share.
struct Shared {
    store: Rc<Store>,
    /// This coxd, as it greets another.
    home: Peer,
    dial: Dial,
    listed: RefCell<Vec<Machine>>,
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
    /// done, so that its connection is to be kept.
    fn needs(&self, name: &str) -> bool {
        self.store
            .away()
            .inspect_err(|error| tracing::error!("the chats away cannot be read: {error:#}"))
            .unwrap_or_default()
            .iter()
            .any(|copy| copy.machine == name && !copy.done)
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
    /// The machines `listed`, reached as `dial` runs their relay, greeted
    /// as `home`, each with the chats `store` keeps as running there. None
    /// is dialed before [`Self::start`].
    #[must_use]
    pub fn new(store: Rc<Store>, home: Peer, listed: Vec<Machine>, dial: Dial) -> Self {
        Self {
            shared: Rc::new(Shared {
                store,
                home,
                dial,
                listed: RefCell::new(listed),
            }),
            links: RefCell::new(HashMap::new()),
        }
    }

    /// The machines of the settings, reached over `ssh` (see [`ssh`]).
    #[must_use]
    pub fn of_settings(store: Rc<Store>, home: Peer) -> Self {
        let listed = crate::settings::Saved::read().machines;
        Self::new(store, home, listed, Rc::new(ssh))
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
        crate::daemon::guests::SOCKET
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
        let reconciled =
            tokio::task::spawn_local(reconcile(name.clone(), Rc::clone(&shared), asks.clone()));
        let why = connection.serve(&mut asked).await;
        reconciled.abort();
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
    let mut command = (shared.dial)(machine);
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
    async fn serve(&mut self, asked: &mut UnboundedReceiver<Asking>) -> Down {
        let mut waiting: HashMap<u64, oneshot::Sender<Result<Answered, NotDone>>> = HashMap::new();
        let mut asks = 0;
        let lost = loop {
            tokio::select! {
                line = self.read.next_line() => match line {
                    Ok(Some(line)) => match serde_json::from_str::<Frame>(&line) {
                        Ok(Frame::Answer { id, answer }) => {
                            if let Some(waits) = waiting.remove(&id) {
                                let _ = waits.send(answer.map_err(NotDone::Refused));
                            }
                        }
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
                    asks += 1;
                    let mut line = match serde_json::to_vec(&Frame::Ask { id: asks, ask }) {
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
                    waiting.insert(asks, answer);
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
/// `asks`. A coxd of an older build, which lists none, is left as it is.
async fn reconcile(name: String, shared: Rc<Shared>, asks: UnboundedSender<Asking>) {
    let hosted = match asked(&asks, Ask::Guests).await {
        Ok(Answered::Guests { guests }) => guests,
        Ok(answer) => {
            tracing::warn!(
                machine = name.as_str(),
                "the chats there are not listed: {answer:?}"
            );
            return;
        }
        Err(why) => {
            tracing::info!(
                machine = name.as_str(),
                "the chats there are not listed: {why}"
            );
            return;
        }
    };
    let copies = match shared.store.away() {
        Ok(copies) => copies,
        Err(error) => {
            tracing::error!("the chats away cannot be read: {error:#}");
            return;
        }
    };
    for Hosted { handle, taken } in hosted {
        if handle.home != shared.home.install {
            continue;
        }
        let kept = copies.iter().any(|copy| {
            copy.machine == name && copy.chat.chat().number() == handle.chat && !copy.done
        });
        if kept {
            continue;
        }
        let close = Ask::Tell {
            handle: handle.clone(),
            orders: vec![(Seq(taken.0 + 1), Order::Close { have: None })],
        };
        match asked(&asks, close).await {
            Ok(_) => {
                tracing::info!(machine = name.as_str(), %handle, "closed a chat home is done with");
            }
            Err(why) => {
                tracing::warn!(machine = name.as_str(), %handle, "a chat home is done with stays: {why}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(cox: &str, data: &str) -> Machine {
        Machine {
            name: "sub".to_owned(),
            ssh: "pon-work-sub".to_owned(),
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
                "pon-work-sub",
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
}
