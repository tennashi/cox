//! coxd: the daemon as a process of its own, `cox --daemon`, which runs
//! the chats whether a window shows them or not, and goes on after the
//! window closes, until it is stopped (SIGTERM, SIGINT or SIGHUP) or its
//! socket is taken away.
//!
//! A window reaches it on a Unix socket, `run/coxd.sock` in Cox's data
//! folder (see [`crate::storage`]), one message a line, each a JSON
//! object: the window says its [`Hello`] first, and the daemon answers
//! [`FromDaemon::Joined`], after which each line the window writes is a
//! [`ToDaemon`] and each the daemon writes a [`FromDaemon`] (see
//! [`super::wire`]). One window at a time: another is answered
//! [`FromDaemon::Taken`]. A window of another build, as once `cargo
//! xtask install` replaced the program coxd runs, is taken if it speaks
//! as coxd does (see [`super::wire::Version`]). One that speaks otherwise,
//! or that asks coxd to stop, as when the human restarts Cox and coxd, is
//! answered [`FromDaemon::Busy`] while a chat is at work, and comes again
//! later; once none is, or at once when it asks so, it is answered
//! [`FromDaemon::Outdated`], and coxd stops, for the window to start one
//! of its own build (see [`super::client`]).
//!
//! Every minute, coxd runs the human's schedules that are due (see
//! [`crate::schedule`]), whether a window is there or not.
//!
//! Unless the settings turn it off, coxd serves the human's phone a page
//! of the chats too (see [`super::phone`]).
//!
//! The coxd of another machine reaches it on another socket beside the
//! window's, `run/peer.sock`, to have it run chats for it (see
//! [`super::guests`]).

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anyhow::Context as _;
use cox_core::store::Store;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use super::wire::{FromDaemon, Hello, ToDaemon};
use super::{Daemon, Internal, Spawns};
use crate::socket::Listener;
use crate::telemetry::{Counter, Gauge, Telemetry};

/// How often coxd looks whether it was asked to stop, and whether its
/// socket is still where a window finds it.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// The chats coxd runs on: their store, and why nothing of it is kept
/// past this run, when it is one in memory in place of the database that
/// could not be opened.
pub struct Chats {
    pub(super) store: Rc<Store>,
    pub(super) unkept: Option<String>,
}

impl Chats {
    /// The chats `store` keeps.
    #[must_use]
    pub fn kept(store: Store) -> Self {
        Self {
            store: Rc::new(store),
            unkept: None,
        }
    }

    /// The chats of this run only, in `store`, which the human is told,
    /// with `why`, for as long as coxd runs.
    #[must_use]
    pub fn unkept(store: Store, why: String) -> Self {
        Self {
            store: Rc::new(store),
            unkept: Some(why),
        }
    }
}

/// How long a coxd that does not run waits for a window to tell why: as
/// long as a window waits for the coxd it started to answer.
const REFUSES_FOR: Duration = Duration::from_secs(10);

/// Runs coxd on `socket` until it is stopped: the chats `chats` opens,
/// once coxd has the socket, Cox's own working in `home`, their agents
/// started by `spawns`, all made on this thread, and what it measures of
/// itself recorded on `telemetry`.
///
/// # Errors
///
/// When the socket cannot be listened on, or when another coxd answers on
/// it already, or when `chats` says why coxd is not to run, which the
/// window that comes first is told.
pub fn run(
    socket: &Path,
    home: PathBuf,
    chats: impl FnOnce() -> anyhow::Result<Chats>,
    spawns: impl FnOnce() -> Rc<dyn Spawns>,
    telemetry: &Telemetry,
) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("the daemon's runtime does not start")?;
    let local = tokio::task::LocalSet::new();
    local.block_on(&runtime, async move {
        let listener = listen(socket)?;
        let bound = std::fs::metadata(socket)?.ino();
        let chats = match chats() {
            Ok(chats) => chats,
            Err(why) => {
                tracing::error!("coxd does not run: {why:#}");
                let told = tokio::time::timeout(REFUSES_FOR, refuse(&listener, &why)).await;
                if told.is_err() {
                    tracing::info!("no window came to be told why");
                }
                let_go(socket, Some(bound));
                return Err(why);
            }
        };
        let (to, from_window) = unbounded_channel();
        let (internal, heard) = unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        tokio::task::spawn_local(accept(listener, to, internal.clone()));
        let homes = socket.with_file_name(super::guests::SOCKET);
        let (from_home, from_homes) = unbounded_channel();
        let homes_bound = match listen(&homes) {
            Ok(listener) => {
                tokio::task::spawn_local(super::guests::serve(listener, from_home));
                std::fs::metadata(&homes)
                    .ok()
                    .map(|metadata| metadata.ino())
            }
            Err(error) => {
                tracing::error!("no home elsewhere reaches coxd: {error:#}");
                None
            }
        };
        let stopping = stop_when_asked(socket.to_owned(), bound, stop, telemetry.clone());
        tokio::task::spawn_local(stopping);
        tokio::task::spawn_local(schedules(internal.clone()));
        tokio::task::spawn_local(super::pulls::look(internal.clone()));
        let running = socket.with_file_name(RUNNING);
        if telemetry.on() {
            started(telemetry, &running);
            tokio::task::spawn_local(telemetry.clone().watch_lag());
        }
        let mut phones = None;
        let mut mocks = None;
        if let Some(port) = super::phone::port() {
            match super::phone::token() {
                Ok(token) => match super::phone::listen(port).await {
                    Ok(phone) => {
                        tracing::info!(port, "coxd serves the phone");
                        let pushes = super::push::Pushes::open()
                            .inspect_err(|error| {
                                tracing::error!("nothing is pushed to the phones: {error:#}");
                            })
                            .ok();
                        let served = Rc::new(super::phone::Phones::new(token, pushes));
                        let tailscale = super::phone::tailscale();
                        let relayed = relay(port, &served, tailscale).await;
                        mocks = relayed.as_ref().and_then(|relayed| relayed.mocks.clone());
                        if tailscale {
                            tokio::task::spawn_local(super::phone::follow_tailnet(
                                port,
                                relayed.as_ref().map(|relayed| Rc::clone(&relayed.ports)),
                            ));
                        }
                        tokio::task::spawn_local(super::phone::serve(
                            phone,
                            Rc::clone(&served),
                            relayed,
                            internal.clone(),
                            telemetry.clone(),
                        ));
                        phones = Some(served);
                    }
                    // As when another Cox, run from elsewhere, serves its
                    // phone there.
                    Err(error) => tracing::warn!("the phone is not served: {error:#}"),
                },
                Err(error) => tracing::error!("the phone cannot be served: {error:#}"),
            }
        }
        tracing::info!(socket = %socket.display(), "coxd runs");
        let mut daemon = Daemon::new(home, false, chats.store, spawns(), internal);
        daemon.unkept = chats.unkept;
        daemon.phones = phones;
        daemon.mocks = mocks;
        daemon.telemetry = telemetry.clone();
        daemon.awake = crate::awake::Awake::caffeinate();
        daemon
            .serve(None, from_window, heard, from_homes, stopped)
            .await;
        // The homes' first: a coxd that starts once the window's socket is
        // gone finds theirs free too, rather than this one's still there.
        let_go(&homes, homes_bound);
        let_go(socket, Some(bound));
        ran_out(&running);
        tracing::info!("coxd stops");
        Ok(())
    })
}

/// Starts the relay, which passes what is served on the Mac's own
/// address on to the phone, on the port after the page's `port`, to the
/// page's `phones`, and serves the sketches' mocks, and the folders an
/// agent has served, on the port after it, for it to pass them on too:
/// what it passes on, unless it cannot listen. With `tailscale`, the
/// phone waits for the tailnet to hand a port to the relay before it is
/// told of it.
async fn relay(
    port: u16,
    phones: &Rc<super::phone::Phones>,
    tailscale: bool,
) -> Option<super::phone::Relayed> {
    use super::phone::{Relayed, listen, mocks, relay};
    let at = relay::port(port)?;
    let listener = listen(at)
        .await
        .inspect_err(|error| tracing::warn!("nothing is passed on to the phone: {error:#}"))
        .ok()?;
    let ports = Rc::new(relay::Ports::new(port, at, tailscale));
    tokio::task::spawn_local(relay::serve(
        listener,
        relay::Relay {
            phones: Rc::clone(phones),
            page: port,
            ports: Rc::clone(&ports),
        },
    ));
    let mocks = match mocks::port(port) {
        Some(mocks) => match listen(mocks).await {
            Ok(listener) => {
                let mocks = mocks::Mocks {
                    port: mocks,
                    served: Rc::default(),
                };
                tokio::task::spawn_local(mocks::serve(listener, mocks.clone()));
                ports.want(relay::Wanting::Mocks, [mocks.port].into());
                Some(mocks)
            }
            Err(error) => {
                tracing::warn!("the sketches are not served: {error:#}");
                None
            }
        },
        None => None,
    };
    Some(Relayed { mocks, ports })
}

/// Tells the window that comes first on `listener` that coxd does not
/// run, and `why`, in answer to its hello.
async fn refuse(listener: &Listener, why: &anyhow::Error) {
    let refused = FromDaemon::Refused {
        why: format!("{why:#}"),
    };
    let Ok(mut line) = serde_json::to_vec(&refused) else {
        return;
    };
    line.push(b'\n');
    loop {
        let Ok(stream) = listener.accept().await else {
            continue;
        };
        let (read, mut write) = stream.into_split();
        let said = BufReader::new(read).lines().next_line().await;
        if matches!(said, Ok(Some(_))) && write.write_all(&line).await.is_ok() {
            return;
        }
    }
}

/// Takes away `socket`, which was the file `bound`, unless another coxd
/// listens there now, as when the data folder was made again.
fn let_go(socket: &Path, bound: Option<u64>) {
    if bound.is_some()
        && std::fs::metadata(socket)
            .map(|metadata| metadata.ino())
            .ok()
            == bound
    {
        let _ = std::fs::remove_file(socket);
    }
}

/// Listens on `socket`, unless a coxd answers there already: a socket no
/// coxd answers at was left by one that ended.
fn listen(socket: &Path) -> anyhow::Result<Listener> {
    if socket.exists() {
        anyhow::ensure!(
            std::os::unix::net::UnixStream::connect(socket).is_err(),
            "another coxd answers on {}",
            socket.display()
        );
        let _ = std::fs::remove_file(socket);
    }
    if let Some(folder) = socket.parent() {
        std::fs::create_dir_all(folder)?;
    }
    crate::socket::bind(socket)
        .and_then(crate::socket::Bound::listen)
        .with_context(|| format!("cannot listen on {}", socket.display()))
}

/// The file, beside coxd's socket, that says a coxd that measures itself
/// runs: one left there by a coxd that is no more says that coxd stopped
/// without saying so, as one that crashed, or was killed.
const RUNNING: &str = "coxd.running";

/// Tells `telemetry` that coxd started, and, when the coxd before left
/// `running` there, that it stopped without saying so; then leaves
/// `running` there as this coxd's.
fn started(telemetry: &Telemetry, running: &Path) {
    telemetry.count(Counter::Starts, &[]);
    telemetry.now(Gauge::StartedAt, &[]);
    crate::chat::handover::starts(telemetry);
    if running.exists() {
        telemetry.now(Gauge::StoppedAt, &["crashed"]);
    }
    if let Err(error) = std::fs::write(running, std::process::id().to_string()) {
        tracing::warn!("a coxd that stops without saying so is not told: {error}");
    }
}

/// Takes `running` away as coxd stops by itself, if it is this coxd's:
/// one whose data folder was made again leaves the next coxd's be.
fn ran_out(running: &Path) {
    let mine =
        std::fs::read_to_string(running).is_ok_and(|kept| kept == std::process::id().to_string());
    if mine {
        let _ = std::fs::remove_file(running);
    }
}

/// Stops the daemon once a signal asks it to, or once its socket, which
/// was the file `bound`, is gone, as when its data folder was taken away,
/// telling `telemetry` which.
async fn stop_when_asked(
    socket: PathBuf,
    bound: u64,
    stop: oneshot::Sender<()>,
    telemetry: Telemetry,
) {
    if let Err(error) = cox_core::quit::on_signals() {
        tracing::error!("signals end coxd without stopping the agents: {error}");
    }
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        if cox_core::quit::take_asked() {
            tracing::info!("coxd was asked to stop");
            telemetry.now(Gauge::StoppedAt, &["signal"]);
            break;
        }
        if std::fs::metadata(&socket)
            .map(|metadata| metadata.ino())
            .ok()
            != Some(bound)
        {
            tracing::info!("coxd's socket is gone");
            telemetry.now(Gauge::StoppedAt, &["socket_gone"]);
            break;
        }
    }
    let _ = stop.send(());
}

/// How long after it starts coxd first looks which of the human's
/// schedules are due, and how often it looks after.
const SCHEDULES_FIRST: Duration = Duration::from_secs(5);
const SCHEDULES_EVERY: Duration = Duration::from_mins(1);

/// Has the daemon run the schedules that are due, now and then, as
/// `internal` tells it (see [`crate::schedule`]).
async fn schedules(internal: UnboundedSender<Internal>) {
    tokio::time::sleep(SCHEDULES_FIRST).await;
    loop {
        if internal.send(Internal::Schedules).is_err() {
            return;
        }
        tokio::time::sleep(SCHEDULES_EVERY).await;
    }
}

/// Takes each window that comes to `listener`, passing on what it says to
/// the daemon, on `to`, once the daemon took it, as `internal` asks.
async fn accept(
    listener: Listener,
    to: UnboundedSender<ToDaemon>,
    internal: UnboundedSender<Internal>,
) {
    let mut last = 0;
    loop {
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            Err(error) => {
                tracing::error!("a window could not come: {error}");
                continue;
            }
        };
        last += 1;
        tokio::task::spawn_local(connect(last, stream, to.clone(), internal.clone()));
    }
}

/// Serves the window of the connection `id` on `stream`, telling the
/// daemon it came, and, once the daemon took it, what it says, until it
/// goes.
async fn connect(
    id: u64,
    stream: UnixStream,
    to: UnboundedSender<ToDaemon>,
    internal: UnboundedSender<Internal>,
) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let hello = match lines.next_line().await {
        Ok(Some(line)) => match serde_json::from_str::<Hello>(&line) {
            Ok(hello) => hello,
            Err(error) => {
                tracing::error!("a window said no hello: {error}");
                return;
            }
        },
        _ => return,
    };
    let (window, told) = unbounded_channel();
    let (answer, answered) = oneshot::channel();
    let attach = Internal::Attach {
        id,
        hello,
        window,
        answer,
    };
    if internal.send(attach).is_err() {
        return;
    }
    let Ok(answer) = answered.await else {
        return;
    };
    if write_line(&mut write, &answer).await.is_err() {
        let _ = internal.send(Internal::Detach { id });
        return;
    }
    match answer {
        FromDaemon::Joined(_) => {}
        FromDaemon::Outdated => {
            tracing::info!("a window that coxd is to stop for came: coxd stops for it");
            let _ = write.shutdown().await;
            let _ = internal.send(Internal::Quit);
            return;
        }
        _ => return,
    }
    tracing::info!("a window came");
    let writes = tokio::task::spawn_local(tell(write, told));
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => match serde_json::from_str::<ToDaemon>(&line) {
                Ok(message) => {
                    if to.send(message).is_err() {
                        break;
                    }
                }
                Err(error) => tracing::error!("the window said what coxd cannot read: {error}"),
            },
            Ok(None) => break,
            Err(error) => {
                tracing::error!("the window could not be heard: {error}");
                break;
            }
        }
    }
    let _ = internal.send(Internal::Detach { id });
    writes.abort();
}

/// Writes to the window each message the daemon tells it, `told`, until
/// the daemon lets it go, or it cannot be written to.
async fn tell(
    mut write: tokio::net::unix::OwnedWriteHalf,
    mut told: UnboundedReceiver<FromDaemon>,
) {
    while let Some(message) = told.recv().await {
        if let Err(error) = write_line(&mut write, &message).await {
            tracing::warn!("the window could not be told: {error}");
            break;
        }
    }
}

/// Writes `message` as a line of JSON.
async fn write_line(
    write: &mut tokio::net::unix::OwnedWriteHalf,
    message: &impl serde::Serialize,
) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    write.write_all(&line).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::testing::{Collector, Held, labels};

    #[test]
    fn a_coxd_that_stopped_without_saying_so_is_told_as_the_next_starts() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let folder = crate::testing::TempDir::new();
        let running = folder.join(RUNNING);

        started(&telemetry, &running);
        ran_out(&running);
        started(&telemetry, &running);
        started(&telemetry, &running);
        std::fs::write(&running, "another coxd's").unwrap();
        ran_out(&running);
        assert!(running.exists(), "the next coxd's is left be");

        let sent = collector.sent_by(&telemetry);
        let held = |name: &str| {
            let mut of = sent.iter().filter(|series| series.name == name);
            let one = of.next().map(|series| (series.labels.clone(), series.held));
            assert!(of.next().is_none(), "{name}: {sent:?}");
            one
        };
        let moment = |held: Option<(_, Held)>| match held {
            Some((labels, Held::Now(at))) if at > 1.7e9 => labels,
            held => panic!("{held:?}"),
        };
        assert_eq!(
            held("cox.daemon.starts").map(|(_, held)| held),
            Some(Held::Total(3.0))
        );
        assert_eq!(moment(held("cox.daemon.started_at")), labels(&[]));
        let asked: Vec<_> = sent
            .iter()
            .filter(|series| series.name == "cox.subagent.handovers")
            .map(|series| series.held)
            .collect();
        assert_eq!(asked, [Held::Total(0.0); 6], "none yet, for each role");
        assert_eq!(
            moment(held("cox.daemon.stopped_at")),
            labels(&[("why", "crashed")])
        );
    }
}
