//! A window that takes too little of what coxd tells it, as one stopped
//! in a debugger: coxd lets it go rather than keep all of it, the chats
//! go on, and the window that comes next lists everything anew.

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

use super::process::{MOST_WAITING, connect};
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
    /// Comes, says its hello, and reads that coxd took it.
    async fn comes(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>, id: u64) -> Self {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (to, says) = unbounded_channel();
        tokio::task::spawn_local(connect(id, theirs, to, daemon.internal.clone()));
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

#[test]
fn a_window_that_does_not_read_is_let_go_and_the_next_lists_everything_anew() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut stopped = Connected::comes(&mut daemon, &mut heard, 1).await;
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        assert_eq!(agents.0.borrow().len(), 1, "the chat's agent started");

        // More than may wait, told to a window that reads none of it.
        let told = "x".repeat(1 << 20);
        for id in 0..(MOST_WAITING >> 20) as u64 + 3 {
            let told = told.clone();
            daemon.tell(FromDaemon::Map { id, told });
        }
        hears_until(&mut daemon, &mut heard, |daemon| daemon.window.is_none()).await;
        while stopped.reads().await.is_some() {}

        assert!(daemon.chats[0].chat.is_some(), "the chat goes on");
        let mut next = Connected::comes(&mut daemon, &mut heard, stopped.id + 1).await;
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
        let mut window = Connected::comes(&mut daemon, &mut heard, 1).await;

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
