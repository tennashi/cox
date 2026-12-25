//! A window that takes nothing of what coxd tells it, as one stopped in
//! a debugger: coxd lets it go rather than keep all of it, the chats go
//! on, and the window that comes next lists everything anew. A window
//! that reads is told all of it, however much waits.

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

use super::process::{UNTAKEN, connect};
use super::*;
use crate::testing::waits::GIVEN_UP;

/// A window the test plays on a connection to coxd, as the connection
/// `id`.
struct Connected {
    id: u64,
    lines: Lines<BufReader<OwnedReadHalf>>,
    _write: OwnedWriteHalf,
    _says: UnboundedReceiver<ToDaemon>,
}

impl Connected {
    /// Comes, says its hello, and reads that coxd took it: a window coxd
    /// lets go once it took nothing for as long as `untaken`.
    async fn comes(
        daemon: &mut Daemon,
        heard: &mut UnboundedReceiver<Internal>,
        id: u64,
        untaken: Duration,
    ) -> Self {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (to, says) = unbounded_channel();
        let internal = daemon.internal.clone();
        tokio::task::spawn_local(connect(id, theirs, to, internal, untaken));
        let (read, mut write) = ours.into_split();
        let hello = Hello {
            home: Some(daemon.projects[0].folder.clone()),
            version: Some(wire::VERSION),
            ..Hello::default()
        };
        let mut line = serde_json::to_vec(&hello).unwrap();
        line.push(b'\n');
        write.write_all(&line).await.unwrap();
        let mut window = Self {
            id,
            lines: BufReader::new(read).lines(),
            _write: write,
            _says: says,
        };
        hears_until(daemon, heard, |daemon| daemon.window_id == Some(id)).await;
        assert_eq!(
            window.reads().await,
            Some(FromDaemon::Joined(wire::VERSION))
        );
        window
    }

    /// The next message coxd wrote, or none once coxd let the window go.
    async fn reads(&mut self) -> Option<FromDaemon> {
        let line = tokio::time::timeout(GIVEN_UP, self.lines.next_line())
            .await
            .expect("coxd writes, or lets the window go");
        serde_json::from_str(&line.ok()??).ok()
    }
}

/// Has the daemon hear what it is told, and settle, as its loop does,
/// until `done` says so of it.
async fn hears_until(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    done: impl Fn(&Daemon) -> bool,
) {
    while !done(daemon) {
        let event = tokio::time::timeout(GIVEN_UP, heard.recv())
            .await
            .expect("the daemon is told what the test waits for")
            .unwrap();
        daemon.hear(event);
        daemon.settle();
    }
}

/// How long the window that does not read may take nothing, for the
/// test not to wait as long as [`UNTAKEN`].
const SOON: Duration = Duration::from_millis(200);

#[test]
fn a_window_that_does_not_read_is_let_go_and_the_next_lists_everything_anew() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut stopped = Connected::comes(&mut daemon, &mut heard, 1, SOON).await;
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        assert_eq!(agents.0.borrow().len(), 1, "the chat's agent started");

        // More than the socket holds, told to a window that reads none
        // of it.
        let told = "x".repeat(8 << 20);
        daemon.tell(FromDaemon::Map { id: 0, told });
        hears_until(&mut daemon, &mut heard, |daemon| daemon.window.is_none()).await;
        while stopped.reads().await.is_some() {}

        assert!(daemon.chats[0].chat.is_some(), "the chat goes on");
        let mut next = Connected::comes(&mut daemon, &mut heard, stopped.id + 1, UNTAKEN).await;
        let listed = loop {
            match next.reads().await {
                Some(FromDaemon::Listing(listing)) => break listing,
                Some(_) => {}
                None => panic!("the window that came next was let go"),
            }
        };
        assert_eq!(listed.chats.len(), 1, "{listed:?}");
    });
}

/// A hundred times as many messages as waited at the most to be written
/// to the window of a run of the fake agent's tour, 4 of 3212 bytes in
/// all, each as long as those were.
const BURST: u64 = 400;
const EACH: usize = 803;

#[test]
fn a_window_that_reads_is_told_all_of_a_burst() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut window = Connected::comes(&mut daemon, &mut heard, 1, UNTAKEN).await;

        // All in one turn of the loop, before any of it is written.
        let told = "x".repeat(EACH);
        for id in 0..BURST {
            let told = told.clone();
            daemon.tell(FromDaemon::Map { id, told });
        }
        let mut read = 0;
        while read < BURST {
            match window.reads().await {
                Some(FromDaemon::Map { id, .. }) => {
                    assert_eq!(id, read, "in the order told");
                    read += 1;
                }
                Some(_) => {}
                None => panic!("a window that reads was let go"),
            }
        }
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.window_id, Some(window.id));
    });
}

/// What waited for the window coxd let go on 2026-12-25 as it came: two
/// conversations told whole, as that of the standing thread, which was
/// of 45 MB, then the rest.
const WHOLE: [usize; 2] = [46 << 20, 32 << 20];

#[test]
fn a_window_that_reads_is_told_conversations_of_more_than_any_measure_at_once() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut window = Connected::comes(&mut daemon, &mut heard, 1, UNTAKEN).await;

        // All in one turn of the loop, before any of it is written.
        for (id, bytes) in (0..).zip(WHOLE) {
            let told = "x".repeat(bytes);
            daemon.tell(FromDaemon::Map { id, told });
        }
        for id in 2..24 {
            let told = String::new();
            daemon.tell(FromDaemon::Map { id, told });
        }
        let mut read = 0;
        while read < 24 {
            match window.reads().await {
                Some(FromDaemon::Map { id, .. }) => {
                    assert_eq!(id, read, "in the order told");
                    read += 1;
                }
                Some(_) => {}
                None => panic!("a window that reads was let go, after {read} messages"),
            }
        }
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.window_id, Some(window.id));
    });
}

/// As many lists as the chats of 2026-12-25 changed before the window
/// read one, when eighteen of them started within a second.
const LISTS: usize = 30;

#[test]
fn a_window_is_told_the_list_as_it_is_now_not_each_it_was_while_it_waited() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut window = Connected::comes(&mut daemon, &mut heard, 1, UNTAKEN).await;

        // All in one turn of the loop, before any of it is written.
        let list = |chosen| wire::Listing {
            chosen,
            ..wire::Listing::default()
        };
        for chosen in 1..=LISTS {
            daemon.tell(FromDaemon::Listing(list(chosen)));
        }
        daemon.tell(FromDaemon::Map {
            id: 0,
            told: String::new(),
        });
        let mut lists = Vec::new();
        loop {
            match window.reads().await {
                Some(FromDaemon::Listing(listing)) => lists.push(listing.chosen),
                Some(FromDaemon::Map { .. }) => break,
                Some(_) => {}
                None => panic!("a window that reads was let go"),
            }
        }
        assert_eq!(lists.last(), Some(&LISTS), "the list as it is now");
        assert!(
            lists.iter().filter(|&&chosen| chosen != 0).count() == 1,
            "only the list as it is now, of those told at once: {lists:?}"
        );
    });
}
