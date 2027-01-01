//! The chats this coxd runs for the coxd of another machine, their home,
//! as guests, and the socket homes reach it on, [`SOCKET`], beside the
//! window's.
//!
//! A home reaches the socket through `cox --mcp <socket>` run over ssh,
//! which only carries bytes. Each side writes a [`Greeting`] first, a
//! line of JSON: this coxd `Greeting::Up` with itself, and the home the
//! same with itself. They talk only when [`peer::agree`] finds a version
//! both speak. From then on each line is a [`Frame`]: the home asks, this
//! coxd answers by the same number, and sends, unasked, a [`Batch`] of
//! each guest the home follows each time the guest changes. Nothing here
//! is the window's protocol: a home is never asked the window's `Hello`,
//! so it cannot stop coxd as a window of another build does.
//!
//! A guest is an ordinary chat of this coxd's, opened by its home's first
//! order, [`Order::Open`], in a worktree made for it, its agent set up as
//! the order says but for what a guest does not get (see
//! [`crate::agent::mcp::for_guest`]), with no stage. From then on it runs
//! here as any chat does, its permissions too, whether its
//! home is there or not. Of its home's orders, coxd keeps the last it
//! took, before it does it, so that an order is done once at most,
//! however often it comes. It keeps those it is doing too, until the
//! chat's record holds what came of them: one coxd stopped at is not done
//! again, and the chat says that it may not have been done (see
//! [`undone`]). Of its homes it keeps nothing: what a home was
//! sent goes with its connection, and a home that comes again says where
//! it is up to, as a [`Rev`].

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use cox_core::entry::Attachment;
use cox_core::peer::{
    self, Answered, Ask, Batch, Frame, Greeting, Handle, Hosted, InstallId, Order, Peer, Phase,
    Seq, Speaker, Spec, Stands,
};
use cox_core::storage;
use cox_core::store::{ChatId, Named, ResolvedBy, Rev};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::super::{Daemon, NAME_LENGTH, OpenedBy, Reopens, State};
use crate::agent::setup::{Policy, Setup, StageUse};
use crate::host::socket::Listener;
use crate::project::worktrees;

/// The socket homes reach coxd on, in the folder of the window's.
pub const SOCKET: &str = "peer.sock";

/// What a home elsewhere does, as the daemon hears it. Apart from
/// [`super::super::Internal`], which is among the types the window's protocol
/// is hashed from, so that a change here leaves a window of another
/// build joined to coxd.
pub(in crate::daemon) enum HomeSaid {
    /// The home `home` came, as the connection `id`, to be told on
    /// `tell` what coxd answers it, and how the guests it follows go.
    Came {
        id: u64,
        home: InstallId,
        tell: UnboundedSender<Frame>,
    },
    /// The home of the connection `id` asked `ask`, to be answered by the
    /// number `asked`.
    Asked { id: u64, asked: u64, ask: Ask },
    /// The home of the connection `id` went.
    Went { id: u64 },
}

/// The chats coxd runs for homes elsewhere, and the homes there now.
#[derive(Default)]
pub(in crate::daemon) struct Guests {
    /// Each guest, by the handle its home names it by.
    runs: HashMap<Handle, Guest>,
    /// The homes there now, by their connections.
    homes: HashMap<u64, Follower>,
}

impl Guests {
    /// Whether the chat `key` is one coxd runs for a home elsewhere.
    pub(in crate::daemon) fn runs(&self, key: u64) -> bool {
        self.runs.values().any(|guest| guest.key == key)
    }
}

/// A chat coxd runs for its home.
struct Guest {
    key: u64,
    kept: ChatId,
    /// The last of its home's orders coxd took, as the store keeps it.
    taken: Seq,
    /// The lines its home sent, for its agent once it waits for one, as
    /// the store keeps them with the orders taken.
    lines: VecDeque<Held>,
    /// The orders being done, as the store keeps them, until what came of
    /// them is kept (see [`Daemon::keep_orders_done`]).
    doing: Vec<Order>,
    /// The head of its branch, as last read.
    head: Option<BranchHead>,
}

impl Guest {
    fn new(key: u64, kept: ChatId, taken: Seq, lines: VecDeque<Held>, doing: Vec<Order>) -> Self {
        Self {
            key,
            kept,
            taken,
            lines,
            doing,
            head: None,
        }
    }
}

/// The head of a guest's branch, read once `turns_ended` of its turns had
/// ended, for Git to be asked once a turn, not each time the guest
/// changes.
struct BranchHead {
    turns_ended: u64,
    commit: Option<String>,
    /// How many files the worktree changed that no commit holds.
    uncommitted: u64,
}

/// A line a guest's home sent its agent.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Held {
    text: String,
    attached: Vec<Attachment>,
    from: Speaker,
}

/// A home there now.
struct Follower {
    /// Which home it is.
    home: InstallId,
    /// What it is told: coxd's answers, and the batches of the guests it
    /// follows.
    tell: UnboundedSender<Frame>,
    /// The guests it follows, each with what it was sent last of it.
    follows: HashMap<Handle, Sent>,
}

/// What a home was sent last of a guest it follows.
struct Sent {
    /// How far the guest's record was written.
    rev: Rev,
    /// How it stood, or nothing before the first batch.
    stands: Option<Stands>,
}

/// Takes each home that comes to `listener`, telling the daemon, on
/// `daemon`, that it came, what it asks, and that it went.
pub(in crate::daemon) async fn serve(listener: Listener, daemon: UnboundedSender<HomeSaid>) {
    let mut last = 0;
    loop {
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            Err(error) => {
                tracing::error!("a home could not come: {error}");
                continue;
            }
        };
        last += 1;
        tokio::task::spawn_local(connect(last, stream, daemon.clone()));
    }
}

/// Serves the home of the connection `id` on `stream`: greets it, and,
/// once they speak a version in common, passes on what it asks, until it
/// goes.
async fn connect(id: u64, stream: UnixStream, daemon: UnboundedSender<HomeSaid>) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    if write_line(&mut write, &Greeting::Up(this_coxd()))
        .await
        .is_err()
    {
        return;
    }
    let home = match lines.next_line().await {
        Ok(Some(line)) => match serde_json::from_str::<Greeting>(&line) {
            Ok(Greeting::Up(home)) => home,
            Ok(greeting) => {
                tracing::warn!("a home greeted as no coxd does: {greeting:?}");
                return;
            }
            Err(error) => {
                tracing::warn!("a home said no greeting: {error}");
                return;
            }
        },
        _ => return,
    };
    let version = match peer::agree(peer::SPEAKS, home.speaks) {
        Ok(version) => version,
        Err(apart) => {
            tracing::warn!(
                home = home.install.as_str(),
                "a home is not served: {apart}"
            );
            return;
        }
    };
    tracing::info!(home = home.install.as_str(), version, "a home came");
    let (tell, told) = unbounded_channel();
    let came = HomeSaid::Came {
        id,
        home: home.install,
        tell,
    };
    if daemon.send(came).is_err() {
        return;
    }
    let writes = tokio::task::spawn_local(tell_home(write, told));
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => match serde_json::from_str::<Frame>(&line) {
                Ok(Frame::Ask { id: asked, ask }) => {
                    if daemon.send(HomeSaid::Asked { id, asked, ask }).is_err() {
                        break;
                    }
                }
                Ok(frame) => tracing::warn!("a home said what only a runner says: {frame:?}"),
                Err(error) => tracing::warn!("a home said what coxd cannot read: {error}"),
            },
            Ok(None) => break,
            Err(error) => {
                tracing::warn!("a home could not be heard: {error}");
                break;
            }
        }
    }
    let _ = daemon.send(HomeSaid::Went { id });
    writes.abort();
}

/// Writes to a home each frame the daemon tells it, `told`, until the
/// daemon lets it go, or it cannot be written to.
async fn tell_home(
    mut write: tokio::net::unix::OwnedWriteHalf,
    mut told: UnboundedReceiver<Frame>,
) {
    while let Some(frame) = told.recv().await {
        if let Err(error) = write_line(&mut write, &frame).await {
            tracing::warn!("a home could not be told: {error}");
            break;
        }
    }
}

/// Writes `said` as a line of JSON.
async fn write_line(
    write: &mut tokio::net::unix::OwnedWriteHalf,
    said: &impl serde::Serialize,
) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(said)?;
    line.push(b'\n');
    write.write_all(&line).await
}

/// This coxd, as it greets a home.
pub(crate) fn this_coxd() -> Peer {
    Peer {
        install: install(),
        speaks: peer::SPEAKS,
        build: serde_json::to_string(&super::super::wire::VERSION).unwrap_or_default(),
    }
}

/// Where the name this data folder was given is kept. Not among
/// [`storage::Kept`], which is among the types the window's protocol is
/// hashed from.
const INSTALL: &str = "state/install";

/// The name this data folder was given, given now if it has none yet: a
/// name for this run only when it cannot be kept.
pub(crate) fn install() -> InstallId {
    let file = storage::root().map(|root| root.join(INSTALL));
    if let Some(folder) = file.as_deref().and_then(Path::parent) {
        let _ = std::fs::create_dir_all(folder);
    }
    let kept = file
        .as_deref()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|name| InstallId::try_from(name.trim().to_owned()).ok());
    if let Some(name) = kept {
        return name;
    }
    let mut random = [0_u8; 16];
    if let Err(error) =
        std::fs::File::open("/dev/urandom").and_then(|mut source| source.read_exact(&mut random))
    {
        tracing::error!("this Cox's name is made of the time, not chance: {error}");
        random[..8].copy_from_slice(&cox_core::store::now().to_le_bytes());
    }
    let name = random.iter().fold(String::new(), |mut name, byte| {
        let _ = write!(name, "{byte:02x}");
        name
    });
    let kept = file
        .ok_or_else(|| "it has nowhere to keep it".to_owned())
        .and_then(|file| std::fs::write(file, &name).map_err(|error| error.to_string()));
    if let Err(why) = kept {
        tracing::error!("this Cox's name lasts for this run only: {why}");
    }
    InstallId::try_from(name).expect("letters and digits name an install")
}

/// How many files the worktree `folder` changed that no commit holds, as
/// `git status` counts them: none when Git cannot say.
fn uncommitted(folder: &Path) -> u64 {
    cox_git::git::run(folder, &["status", "--porcelain"]).map_or(0, |said| {
        u64::try_from(said.lines().count()).unwrap_or(u64::MAX)
    })
}

/// Lets go of the commit the guest that works in the worktree `folder`
/// started from, as its home pushed it (see [`peer::start_ref`]), once
/// the guest is closed: its branch holds what it needs of it.
fn let_go_of_start(folder: &Path) {
    let start = cox_git::git::run(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map(|branch| peer::start_ref(branch.trim()))
        .and_then(|start| cox_git::git::run(folder, &["update-ref", "-d", &start]));
    if let Err(why) = start {
        tracing::debug!("the commit a guest started from is held still: {why}");
    }
}

/// Whether `orders` open a guest: the first of them is its opening.
fn opens(orders: &[(Seq, Order)]) -> bool {
    orders.first().is_some_and(|(seq, _)| *seq == Seq::OPEN)
}

/// What a guest's conversation stands as, said as a home reads it.
const fn phase(state: State) -> Phase {
    match state {
        State::Idle => Phase::Idle,
        State::Busy => Phase::Busy,
        State::Asking => Phase::Asking,
        State::Stopping => Phase::Stopping,
        State::Checking => Phase::Checking,
        State::Closed => Phase::Closed,
    }
}

/// How the agent of a guest that works in `folder`, the worktree made for
/// it, is set up, as its home's `spec` asks: with those of Cox's tools it
/// asked for that a guest gets, told first which it does not get as its
/// home keeps what they work on, no stage, and its permission requests
/// answered as asked, but those that change files only within `folder`.
fn guest_setup(spec: &Spec, folder: &Path) -> Setup {
    let asked = spec.tools.as_deref();
    let at_home = crate::agent::mcp::at_home(asked);
    let away = (!at_home.is_empty()).then(|| {
        format!(
            "This chat runs on another machine for the Cox of its home, which keeps the \
             project's wiki and research, so Cox's {} are not given here.",
            at_home.join(", ")
        )
    });
    let context = match (away, spec.context.as_deref()) {
        (Some(away), Some(given)) => Some(format!("{away}\n\n{given}")),
        (away, given) => away.or_else(|| given.map(str::to_owned)),
    };
    Setup {
        context,
        tools: Some(crate::agent::mcp::for_guest(asked)),
        stage: StageUse::Look,
        policy: Policy {
            allow: spec.allow.clone(),
            reject: spec.reject.clone(),
            within: Some(folder.to_owned()),
        },
        folder: Some(folder.to_owned()),
    }
}

/// The lines a guest holds once it took `order`, of those it held,
/// `lines`: one more for a line, and none once it stops or closes, as a
/// line sent while it was at work would set it to work again.
fn held_after(lines: &VecDeque<Held>, order: &Order) -> VecDeque<Held> {
    match order {
        Order::Line {
            text,
            attached,
            from,
        } => {
            let mut held = lines.clone();
            held.push_back(Held {
                text: text.clone(),
                attached: attached.clone(),
                from: *from,
            });
            held
        }
        Order::Stop | Order::Close { .. } => VecDeque::new(),
        _ => lines.clone(),
    }
}

/// `kept`, as the store keeps it.
fn json<T: serde::Serialize + ?Sized>(kept: &T) -> anyhow::Result<String> {
    Ok(serde_json::to_string(kept)?)
}

/// The orders `doing` and `order`, now being done too, but a line, which
/// is held until it goes.
fn doing_after(doing: &[Order], order: &Order) -> Vec<Order> {
    let begun = (!matches!(order, Order::Line { .. })).then_some(order);
    doing.iter().chain(begun).cloned().collect()
}

/// What a guest says of `order`, which coxd was doing as it stopped: that
/// it may not have been done, as coxd does not do it again. Nothing of a
/// closing, which the guest's home sends again while the guest is open
/// (see [`super::machines`]).
fn undone(order: &Order) -> Option<String> {
    let line = match order {
        Order::Open(spec) => &spec.first_line,
        Order::Line { text, .. } => text,
        Order::Close { .. } => return None,
        order => {
            let what = match order {
                Order::Choose { .. } | Order::AnswerQuestion { .. } => {
                    "The answer its home sent to what the agent asked".to_owned()
                }
                Order::Stop => "The stop its home sent".to_owned(),
                Order::Set { id, .. } => format!("The change of the setting `{id}` its home sent"),
                _ => "An order its home sent".to_owned(),
            };
            return Some(format!(
                "{what} may not have been done: Cox stopped as it was doing it, and does not do \
                 it again."
            ));
        }
    };
    Some(format!(
        "A line its home sent may not have reached the agent: Cox stopped as it was sending it, \
         and does not send it again. The line: {line}"
    ))
}

impl Daemon {
    /// Reads the guests kept, by the chats listed of them, each saying
    /// which of its home's orders the last coxd may not have done (see
    /// [`undone`]).
    pub(in crate::daemon) fn read_guests(&mut self) {
        let kept = match self.store.guests() {
            Ok(kept) => kept,
            Err(error) => {
                tracing::error!("the chats run for homes elsewhere cannot be read: {error:#}");
                return;
            }
        };
        for guest in kept {
            let key = self
                .chats
                .iter()
                .chain(&self.archived)
                .find(|slot| slot.kept == Some(guest.chat))
                .map(|slot| slot.key);
            let lines = serde_json::from_str(&guest.held).unwrap_or_else(|error| {
                tracing::error!("the lines a home sent are lost: {error}");
                VecDeque::new()
            });
            let doing: Vec<Order> = serde_json::from_str(&guest.doing).unwrap_or_else(|error| {
                tracing::error!("what was being done for a home is lost: {error}");
                Vec::new()
            });
            let Some(key) = key else {
                continue;
            };
            for said in doing.iter().filter_map(undone) {
                tracing::warn!(chat = %guest.chat, "an order of a home may not have been done");
                if let Some(chat) = self.chat(key) {
                    chat.note(said);
                }
            }
            self.guests.runs.insert(
                guest.handle,
                Guest::new(key, guest.chat, guest.taken, lines, doing),
            );
        }
    }

    /// Keeps that the orders being done for each guest's home were, once
    /// the chat's record, as kept, says what came of them: once it holds
    /// no line for its agent, as it does while that runs something by
    /// itself.
    pub(in crate::daemon) fn keep_orders_done(&mut self) {
        let done: Vec<Handle> = self
            .guests
            .runs
            .iter()
            .filter(|(_, guest)| {
                !guest.doing.is_empty()
                    && self
                        .slot(guest.key)
                        .and_then(|slot| slot.chat.as_ref())
                        .is_some_and(|chat| !chat.holds())
            })
            .map(|(handle, _)| handle.clone())
            .collect();
        for handle in done {
            let Some(guest) = self.guests.runs.get_mut(&handle) else {
                continue;
            };
            let kept = json(&guest.lines)
                .and_then(|held| self.store.keep_held(&handle, &held, &json::<[Order]>(&[])?));
            match kept {
                Ok(()) => guest.doing.clear(),
                Err(error) => {
                    tracing::error!("that a home's orders were done is not kept: {error:#}");
                }
            }
        }
    }

    /// Does what a home did, `said`: a home that came is told, from then
    /// on, the answers to what it asks, and one that went is forgotten,
    /// with what it was sent.
    pub(in crate::daemon) fn hear_home(&mut self, said: HomeSaid) {
        match said {
            HomeSaid::Came { id, home, tell } => {
                self.guests.homes.insert(
                    id,
                    Follower {
                        home,
                        tell,
                        follows: HashMap::new(),
                    },
                );
            }
            HomeSaid::Asked { id, asked, ask } => {
                let answer = self.answer_home(id, ask);
                if let Err(why) = &answer {
                    tracing::warn!(home = id, "what a home asked is not done: {why}");
                }
                if let Some(home) = self.guests.homes.get(&id) {
                    let _ = home.tell.send(Frame::Answer { id: asked, answer });
                }
            }
            HomeSaid::Went { id } => {
                if self.guests.homes.remove(&id).is_some() {
                    tracing::info!(home = id, "a home went");
                }
            }
        }
    }

    fn answer_home(&mut self, id: u64, ask: Ask) -> Result<Answered, String> {
        match ask {
            Ask::Place {
                project,
                directory,
                origin,
            } => self
                .place(&project, &directory, origin.as_deref())
                .map(|repository| Answered::Placed { repository }),
            Ask::Tell { handle, orders } if !self.hosts(&handle) && !opens(&orders) => {
                Ok(Answered::Gone)
            }
            Ask::Tell { handle, orders } => self
                .tell_guest(&handle, orders)
                .map(|taken| Answered::Told { taken }),
            Ask::Follow { handle, .. } if !self.hosts(&handle) => Ok(Answered::Gone),
            Ask::Follow { handle, since } => {
                self.follow(id, handle, since).map(|()| Answered::Following)
            }
            Ask::Ping => Ok(Answered::Pong),
            Ask::Guests => self.hosted(id).map(|guests| Answered::Guests { guests }),
            Ask::Reply { .. } => Err("no tool call of a chat here waits for its home".to_owned()),
            Ask::Check => Err("this Cox does not check its agent for another machine".to_owned()),
            Ask::Unknown => {
                Err("this Cox, of an older build, does not know what was asked".to_owned())
            }
        }
    }

    /// Whether coxd keeps a chat for the guest `handle`, done or not.
    fn hosts(&self, handle: &Handle) -> bool {
        self.guests
            .runs
            .get(handle)
            .is_some_and(|guest| self.slot(guest.key).is_some())
    }

    /// The guests coxd runs for the home of the connection `id`, but
    /// those marked done.
    fn hosted(&self, id: u64) -> Result<Vec<Hosted>, String> {
        let home = &self.guests.homes.get(&id).ok_or("the home went")?.home;
        let mut hosted: Vec<Hosted> = self
            .guests
            .runs
            .iter()
            .filter(|(handle, guest)| {
                handle.home == *home
                    && self
                        .slot(guest.key)
                        .is_some_and(|slot| slot.resolved.is_none())
            })
            .map(|(handle, guest)| Hosted {
                handle: handle.clone(),
                taken: guest.taken,
            })
            .collect();
        hosted.sort_by_key(|hosted| hosted.handle.chat);
        Ok(hosted)
    }

    /// The folder of the project named `project` among this Cox's own
    /// projects, made or not.
    fn project_folder(&self, project: &str) -> Result<PathBuf, String> {
        let name = project.trim();
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(format!("`{project}` is not the name of a project's folder"));
        }
        Ok(self.projects[0]
            .folder
            .join(crate::settings::PROJECTS)
            .join(name))
    }

    /// The repository of the directory `directory` of the project named
    /// `project` among this Cox's projects, made with the project's folder
    /// when either is missing, with `origin` as its remote when it has
    /// none (see [`worktrees::placed`]). The project is kept and listed.
    fn place(
        &mut self,
        project: &str,
        directory: &str,
        origin: Option<&str>,
    ) -> Result<PathBuf, String> {
        let folder = self.project_folder(project)?;
        let repository = worktrees::placed(&folder, directory, origin)?;
        self.project(folder);
        Ok(repository)
    }

    /// Takes the orders its home sent the guest `handle`, in order, but
    /// those taken already, each kept as taken before it is done, and
    /// answers the last taken. The first, [`Seq`] 1, opens it.
    ///
    /// # Errors
    ///
    /// When an order comes before the one ahead of it was taken, or the
    /// first does not open the guest, or the guest cannot open, with why:
    /// that order is not taken, nor any after it.
    fn tell_guest(&mut self, handle: &Handle, orders: Vec<(Seq, Order)>) -> Result<Seq, String> {
        for (seq, order) in orders {
            let taken = self
                .guests
                .runs
                .get(handle)
                .map_or(Seq(0), |guest| guest.taken);
            if seq <= taken {
                continue;
            }
            if seq.0 != taken.0 + 1 {
                return Err(format!(
                    "the order {} of {handle} comes before the order {} was taken",
                    seq.0,
                    taken.0 + 1
                ));
            }
            match order {
                Order::Open(spec) if seq == Seq::OPEN => self.open_guest(handle, &spec)?,
                _ if seq == Seq::OPEN => {
                    return Err(format!("the first order of {handle} does not open it"));
                }
                order => {
                    let Some(guest) = self.guests.runs.get_mut(handle) else {
                        return Err(format!("no chat runs here for {handle}"));
                    };
                    let lines = held_after(&guest.lines, &order);
                    let doing = doing_after(&guest.doing, &order);
                    let held = json(&lines).map_err(|error| error.to_string())?;
                    let begun = json(&doing).map_err(|error| error.to_string())?;
                    match self.store.take(handle, seq, &held, &begun) {
                        Ok(true) => {
                            (guest.taken, guest.lines, guest.doing) = (seq, lines, doing);
                        }
                        Ok(false) => {
                            return Err(format!("the order {} of {handle} is not next", seq.0));
                        }
                        Err(error) => {
                            return Err(format!(
                                "the order {} of {handle} is not taken: {error:#}",
                                seq.0
                            ));
                        }
                    }
                    let key = guest.key;
                    self.order_guest(key, order);
                }
            }
        }
        Ok(self
            .guests
            .runs
            .get(handle)
            .map_or(Seq(0), |guest| guest.taken))
    }

    /// Opens the guest `handle`, as its home's first order, `spec`, says:
    /// in the project named so, made with [`Self::place`] before, in a
    /// worktree made for it of the commit the order names, kept with that
    /// order taken, and told its first line. A worktree
    /// left there as Cox stopped while it opened the guest before, that
    /// holds nothing past that commit, it takes over (see
    /// [`worktrees::make_or_take_over`]), so that the order sent again
    /// opens the guest.
    ///
    /// # Errors
    ///
    /// When the project is not here, or the worktree or the chat cannot be
    /// made, as when a worktree there is another chat's or holds work past
    /// the commit, with why: nothing is taken, and a worktree made for it
    /// goes again, for its home to send it again.
    fn open_guest(&mut self, handle: &Handle, spec: &Spec) -> Result<(), String> {
        let folder = self.project_folder(&spec.project)?;
        let index = self
            .project_at(&folder)
            .filter(|_| folder.is_dir())
            .ok_or_else(|| format!("this Cox has no project {}: place it first", spec.project))?;
        let asked = worktrees::Asked {
            directory: spec.work.directory.clone(),
            branch: Some(spec.work.branch.clone()),
            from: Some(spec.work.from.clone()),
        };
        let made = worktrees::make_or_take_over(&folder, &asked, |chat| {
            self.chats
                .iter()
                .chain(&self.archived)
                .any(|slot| slot.kept.is_some_and(|kept| kept.number() == chat))
        })?;
        let setup = guest_setup(spec, &made);
        let doing = vec![Order::Open(Box::new(spec.clone()))];
        let agents = self.spawns.agents();
        let agent = spec
            .agent
            .as_deref()
            .filter(|id| agents.all().iter().any(|known| known.id == *id));
        let title: String = spec.title.chars().take(NAME_LENGTH).collect();
        let kept = json(&doing).and_then(|doing| {
            self.store.add_guest(
                handle,
                self.projects[index].id,
                &title,
                Some(&setup.to_json()),
                agent,
                &doing,
            )
        });
        let kept = match kept {
            Ok(kept) => kept,
            Err(error) => {
                if let Err(why) = worktrees::unmake(&made) {
                    tracing::error!("the worktree of a chat not kept stays: {why}");
                }
                return Err(format!("the chat is not kept: {error:#}"));
            }
        };
        if let Err(why) = worktrees::claim(&made, kept.number()) {
            tracing::error!("the worktree is not marked as the chat's: {why}");
        }
        let key = self.open_in(index, OpenedBy::Home { kept }, Some(setup), None);
        self.guests.runs.insert(
            handle.clone(),
            Guest::new(key, kept, Seq::OPEN, VecDeque::new(), doing),
        );
        let store = Rc::clone(&self.store);
        if let Some(slot) = self.slot_mut(key) {
            slot.name_as(&title, Named::FirstLine, &store);
        }
        if let Some(chat) = self.chat(key) {
            if let Some(model) = &spec.model {
                chat.run_with(model);
            }
            if let Some(mode) = &spec.permissions {
                chat.run_in_mode(mode);
            }
            let opened_by = format!(
                "{}, on the machine of {}",
                spec.opened_by,
                handle.home.as_str()
            );
            chat.tell(&opened_by, &spec.first_line);
        }
        Ok(())
    }

    /// Does the order `order`, taken, of the guest `key`, as the window's
    /// message for a chat of this Cox's does.
    fn order_guest(&mut self, key: u64, order: Order) {
        match order {
            // Held, with the order taken, until it waits for a line.
            Order::Line { .. } => {}
            Order::Choose { at, index } => {
                if let Some(chat) = self.chat(key)
                    && chat.conversation().asked_at() == Some(at)
                {
                    chat.choose(index);
                }
            }
            Order::AnswerQuestion { at, answer } => {
                if let Some(chat) = self.chat(key)
                    && chat.conversation().asked_at() == Some(at)
                {
                    chat.answer_question(answer);
                }
            }
            Order::Stop => {
                if let Some(chat) = self.chat(key) {
                    chat.stop();
                }
            }
            Order::Set { id, value } => {
                if let Some(chat) = self.chat(key) {
                    chat.set(&id, &value, super::super::chat::Chosen::ForNewChats);
                }
            }
            Order::Close { have } => self.close_guest(key, have.as_deref()),
            Order::Open(_) | Order::Unknown => {
                if let Some(chat) = self.chat(key) {
                    chat.note(
                        "Its home sent this chat an order Cox does not do here, so it was skipped."
                            .to_owned(),
                    );
                }
            }
        }
    }

    /// Closes the guest `key`, its home being done with it:
    /// marks it done, which closes its agent, and takes away the worktree
    /// made for it once nothing there is past `have`, the commit of its
    /// branch its home holds. Closed again, it stays as it is.
    fn close_guest(&mut self, key: u64, have: Option<&str>) {
        self.resolve(key, ResolvedBy::Agent);
        let Some(slot) = self.slot(key) else {
            return;
        };
        let Some(folder) = slot.setup.as_ref().and_then(|setup| setup.folder.clone()) else {
            return;
        };
        let_go_of_start(&folder);
        let Some(have) = have else {
            return;
        };
        let said = if slot.at_work(Instant::now()) {
            format!(
                "The worktree at {} stays: the chat was at work as its home closed it.",
                folder.display()
            )
        } else {
            let _hold = self.tidying.holds.go_on(&folder, None);
            match worktrees::take_away_held(&folder, have) {
                Ok(Some(said)) => said,
                Ok(None) => return,
                Err(why) => format!("The worktree at {} stays: {why}.", folder.display()),
            }
        };
        if let Some(chat) = self.chat(key) {
            chat.note(said);
        }
    }

    /// Has the home of the connection `id` follow the guest `handle` from
    /// `since`: it is sent what the guest's record holds past it, and
    /// then each change, as the daemon settles (see [`Self::tell_homes`]).
    fn follow(&mut self, id: u64, handle: Handle, since: Rev) -> Result<(), String> {
        if !self.guests.runs.contains_key(&handle) {
            return Err(format!("no chat runs here for {handle}"));
        }
        let home = self.guests.homes.get_mut(&id).ok_or("the home went")?;
        home.follows.insert(
            handle,
            Sent {
                rev: since,
                stands: None,
            },
        );
        Ok(())
    }

    /// Sends each guest that waits for a line the next its home sent it,
    /// starting its agent again first if it closed, going on with its
    /// session; one at work takes a line of the agent that opened it
    /// into its turn, when its agent takes lines so.
    pub(in crate::daemon) fn send_guests_lines(&mut self) {
        let due: Vec<(Handle, u64)> = self
            .guests
            .runs
            .iter()
            .filter(|(_, guest)| !guest.lines.is_empty())
            .map(|(handle, guest)| (handle.clone(), guest.key))
            .collect();
        for (handle, key) in due {
            let chat = self.slot(key).and_then(|slot| slot.chat.as_ref());
            let state = chat.map_or(State::Closed, |chat| chat.conversation().state());
            let takes_told = chat.is_some_and(|chat| chat.conversation().takes_told());
            let Some(guest) = self.guests.runs.get_mut(&handle) else {
                continue;
            };
            // A line of the agent that opened the chat goes into the turn
            // the chat takes, when its agent takes lines so, as one sent a
            // chat of this machine does (see [`Chat::told_at_work`]).
            let steers = takes_told
                && guest
                    .lines
                    .front()
                    .is_some_and(|line| line.from != Speaker::Human);
            if !steers && !matches!(state, State::Idle | State::Closed) {
                continue;
            }
            let Some(line) = guest.lines.pop_front() else {
                continue;
            };
            // Kept as going, and held no more, before it goes, so that it
            // goes once at most, and the chat says so if coxd stops here.
            guest.doing.push(Order::Line {
                text: line.text.clone(),
                attached: line.attached.clone(),
                from: line.from,
            });
            let kept = json(&guest.lines)
                .and_then(|held| self.store.keep_held(&handle, &held, &json(&guest.doing)?));
            if let Err(error) = kept {
                tracing::error!("a line a home sent may go twice: {error:#}");
            }
            self.reopen(key, Reopens::HomeLine);
            let _ = self.start_again(key);
            let Some(chat) = self.chat(key) else {
                continue;
            };
            let went = match line.from {
                Speaker::Human => {
                    chat.submit(&line.text, line.attached, None) != super::super::chat::Sent::Not
                }
                Speaker::Parent | Speaker::Unknown => {
                    chat.conversation().state() != State::Closed && {
                        chat.told_at_work(&line.text, Instant::now());
                        true
                    }
                }
            };
            if !went {
                chat.note(format!(
                    "A line its home sent did not go to the agent, which does not start: {}",
                    line.text
                ));
            }
        }
    }

    /// Sends each home what the record of each guest it follows holds
    /// past what it was sent of it, with how the guest stands now, when
    /// either changed: the one way a home both catches up and follows.
    pub(in crate::daemon) fn tell_homes(&mut self) {
        let followed: Vec<(u64, Handle)> = self
            .guests
            .homes
            .iter()
            .flat_map(|(&id, home)| home.follows.keys().map(move |handle| (id, handle.clone())))
            .collect();
        for (id, handle) in followed {
            let Some(stands) = self.stands_of(&handle) else {
                continue;
            };
            let Some(kept) = self.guests.runs.get(&handle).map(|guest| guest.kept) else {
                continue;
            };
            let Some(home) = self.guests.homes.get_mut(&id) else {
                continue;
            };
            let Some(sent) = home.follows.get_mut(&handle) else {
                continue;
            };
            let read = match self.store.since(kept, sent.rev) {
                Ok(read) => read,
                Err(error) => {
                    tracing::error!("what a home follows cannot be read: {error:#}");
                    continue;
                }
            };
            if read.to == sent.rev && sent.stands.as_ref() == Some(&stands) {
                continue;
            }
            sent.rev = read.to;
            sent.stands = Some(stands.clone());
            let _ = home
                .tell
                .send(Frame::Batch(Batch::of(handle, read, stands)));
        }
    }

    /// How the guest `handle` stands now, as its home is told.
    fn stands_of(&mut self, handle: &Handle) -> Option<Stands> {
        let (key, kept, taken) = self
            .guests
            .runs
            .get(handle)
            .map(|guest| (guest.key, guest.kept, guest.taken))?;
        let turns_ended = self
            .store
            .turns_ended(kept)
            .inspect_err(|error| tracing::error!("a guest's turns cannot be counted: {error:#}"))
            .unwrap_or_default();
        let folder = self
            .slot(key)?
            .setup
            .as_ref()
            .and_then(|setup| setup.folder.clone());
        let guest = self.guests.runs.get_mut(handle)?;
        let (commit, uncommitted) = match &guest.head {
            Some(head) if head.turns_ended == turns_ended => {
                (head.commit.clone(), head.uncommitted)
            }
            _ => {
                let commit = folder.as_deref().and_then(worktrees::head);
                let uncommitted = folder.as_deref().map_or(0, uncommitted);
                guest.head = Some(BranchHead {
                    turns_ended,
                    commit: commit.clone(),
                    uncommitted,
                });
                (commit, uncommitted)
            }
        };
        let conversation = self.chat(key)?.conversation();
        Some(Stands {
            state: phase(conversation.state()),
            said: conversation.last_told().map(str::to_owned),
            asking: conversation.asking_for().map(str::to_owned),
            turns_ended,
            taken,
            commit,
            uncommitted,
            wanted: Vec::new(),
        })
    }
}

#[cfg(test)]
impl Daemon {
    /// Has the daemon run the chat `key` for a home that sent it `lines`,
    /// each from who it says, which it holds.
    pub(in crate::daemon) fn guest_holds(&mut self, key: u64, lines: &[(&str, Speaker)]) {
        let handle: Handle = "home-1/1".parse().expect("a handle");
        let kept = self.slot(key).and_then(|slot| slot.kept).expect("kept");
        let lines = lines
            .iter()
            .map(|(text, from)| Held {
                text: (*text).to_owned(),
                attached: Vec::new(),
                from: *from,
            })
            .collect();
        self.guests
            .runs
            .insert(handle, Guest::new(key, kept, Seq::OPEN, lines, Vec::new()));
    }

    /// How many orders of its home's the guest `key` is doing still.
    pub(in crate::daemon) fn guest_doing(&self, key: u64) -> usize {
        self.guests
            .runs
            .values()
            .filter(|guest| guest.key == key)
            .map(|guest| guest.doing.len())
            .sum()
    }

    /// The lines its home sent the guest `key` that it holds still.
    pub(in crate::daemon) fn guest_held(&self, key: u64) -> Vec<String> {
        self.guests
            .runs
            .values()
            .filter(|guest| guest.key == key)
            .flat_map(|guest| guest.lines.iter().map(|line| line.text.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use cox_core::peer::Work;

    use super::*;

    fn spec(tools: Option<&[&str]>, context: Option<&str>) -> Spec {
        Spec {
            project: "shop".to_owned(),
            title: "Fix".to_owned(),
            first_line: "Fix it.".to_owned(),
            opened_by: "Chat 3".to_owned(),
            context: context.map(str::to_owned),
            tools: tools.map(|tools| tools.iter().map(|&tool| tool.to_owned()).collect()),
            allow: vec!["edit:*".to_owned()],
            reject: vec!["execute:git push*".to_owned()],
            model: None,
            agent: None,
            work: Work {
                directory: "app".to_owned(),
                branch: "fix".to_owned(),
                from: "61790c6".to_owned(),
            },
            permissions: None,
        }
    }

    #[test]
    fn a_guest_works_in_its_worktree_with_no_stage_and_is_told_what_its_home_keeps() {
        let folder = Path::new("/src/shop/worktrees/app/fix");
        let setup = guest_setup(&spec(None, Some("Keep to the cart.")), folder);

        assert_eq!(setup.tools, Some(vec!["run_command".to_owned()]));
        assert_eq!(setup.stage, StageUse::Look);
        assert_eq!(setup.folder.as_deref(), Some(folder));
        assert_eq!(
            setup.policy,
            Policy {
                allow: vec!["edit:*".to_owned()],
                reject: vec!["execute:git push*".to_owned()],
                within: Some(folder.to_owned()),
            }
        );
        let context = setup.context.unwrap();
        assert!(context.starts_with("This chat runs on another machine"));
        assert!(context.contains("wiki_read"));
        assert!(context.ends_with("\n\nKeep to the cart."));
    }

    #[test]
    fn a_guest_that_asked_for_none_of_what_its_home_keeps_is_told_nothing_of_it() {
        let setup = guest_setup(&spec(Some(&["run_command"]), None), Path::new("/w"));
        assert_eq!(setup.context, None);
        assert_eq!(setup.tools, Some(vec!["run_command".to_owned()]));
    }
}
