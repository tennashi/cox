//! The door of a chat: the port its agent's browser tools reach the
//! chat's stage on, which coxd keeps for as long as the agent runs,
//! whichever window runs.
//!
//! The stage is the window's, and so is the relay to it, which listens
//! on a port the window chose. The agent's browser tools are told their
//! port once, as the agent starts, and connect to it again on each call
//! after their connection ended. Told the relay's own port, they would
//! reach nothing once that window left, though the agent goes on, and an
//! agent that started while no window ran would have none to be told.
//!
//! So they are told the door's:
//!
//! 1. The daemon opens the door as the agent starts ([`Door::open`]), and
//!    keeps it with the agent.
//! 2. Each connection through it asks the daemon for the relay of the
//!    window that runs now ([`Internal::Relay`]), which the daemon asks
//!    that window for the first time, with
//!    [`super::super::wire::FromDaemon::Prepare`], and keeps until the window
//!    leaves ([`WindowRelays`]).
//! 3. The door passes on what the two say, byte for byte: it reads
//!    nothing of it but the first line.
//!
//! With no window, or none that has a relay, the connection ends at once,
//! and the tools try again on their next call.
//!
//! The door is a port of `127.0.0.1`, which anything on the machine
//! reaches, so it lets in only what names the stage's secret, as the
//! tools do, in the address they ask for first (see
//! [`crate::host::secret::stage`]). Anything else is refused before the daemon
//! or the window hears of it.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::net::Ipv4Addr;

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

use super::super::Internal;
use super::{Task, spawn};
use crate::host::secret::Secret;

/// How long the first line of what connects may be, the address it asks
/// for with the secret in it: the tools' is about a hundred bytes.
const FIRST_LINE_AT_MOST: usize = 1024;

/// How long the door waits for that line.
const FIRST_LINE_WITHIN: Duration = Duration::from_secs(10);

/// What the door answers what does not name the secret.
const REFUSED: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// A chat's door, open until `serving` is dropped, which ends what
/// passes through it too.
pub struct Door {
    pub port: u16,
    pub serving: Task,
}

impl Door {
    /// Opens the door of the chat `key` on a free port. Each connection
    /// asks the daemon, on `internal`, for the relay of the window that
    /// runs now, and is passed on to it. A relay that refuses is told to
    /// the daemon and asked for afresh, once. With none, the connection
    /// ends at once. A connection that does not name the stage's secret
    /// is refused.
    ///
    /// # Errors
    ///
    /// When the secret cannot be had, or no port is free.
    pub fn open(key: u64, internal: UnboundedSender<Internal>) -> std::io::Result<Self> {
        let secret = crate::host::secret::stage().map_err(std::io::Error::other)?;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(listener)?;
        let port = listener.local_addr()?.port();
        let serving = spawn(async move {
            let mut passing = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((agent, _)) => {
                            passing.spawn_local(pass(key, agent, secret.clone(), internal.clone()));
                        }
                        Err(error) => {
                            tracing::warn!("a connection to a chat's stage did not come: {error}");
                        }
                    },
                    Some(_) = passing.join_next() => {}
                }
            }
        });
        Ok(Self { port, serving })
    }
}

/// Passes what `agent`, a connection through the door of the chat `key`
/// that names `secret`, and the relay of the window that runs now say on
/// to each other, until either ends.
async fn pass(key: u64, mut agent: TcpStream, secret: Secret, internal: UnboundedSender<Internal>) {
    let Some(said) = let_in(&mut agent, &secret).await else {
        let _ = agent.write_all(REFUSED).await;
        return;
    };
    let Some(port) = relay(key, None, &internal).await else {
        return;
    };
    let mut relay = if let Ok(relay) = connect(port).await {
        relay
    } else {
        // The window stays, and its relay went: it makes another.
        let Some(port) = relay(key, Some(port), &internal).await else {
            return;
        };
        let Ok(relay) = connect(port).await else {
            return;
        };
        relay
    };
    if relay.write_all(&said).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut agent, &mut relay).await;
}

/// What `agent` said so far, to pass on, once its first line, as `GET
/// /devtools/browser/<secret> HTTP/1.1`, names `secret`; or `None` for a
/// line that names another or none, that is too long, or that does not
/// come in time.
async fn let_in(agent: &mut (impl AsyncRead + Unpin), secret: &Secret) -> Option<Vec<u8>> {
    let mut said = Vec::new();
    let line = tokio::time::timeout(FIRST_LINE_WITHIN, async {
        loop {
            if let Some(end) = said.windows(2).position(|pair| pair == b"\r\n") {
                return Some(end);
            }
            if said.len() >= FIRST_LINE_AT_MOST {
                return None;
            }
            let mut chunk = [0; 512];
            let read = agent.read(&mut chunk).await.ok()?;
            if read == 0 {
                return None;
            }
            said.extend_from_slice(&chunk[..read]);
        }
    })
    .await
    .ok()
    .flatten()?;
    let mut words = std::str::from_utf8(&said[..line]).ok()?.split(' ');
    let (Some("GET"), Some(address)) = (words.next(), words.next()) else {
        return None;
    };
    secret.ends(address).then_some(said)
}

async fn connect(port: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await
}

/// The port of the relay the window that runs now has for the chat
/// `key`, which is not the one on `refused`, if any.
async fn relay(
    key: u64,
    refused: Option<u16>,
    internal: &UnboundedSender<Internal>,
) -> Option<u16> {
    let (answer, answered) = oneshot::channel();
    internal
        .send(Internal::Relay {
            key,
            refused,
            answer,
        })
        .ok()?;
    answered.await.ok().flatten()
}

/// The relays the window that runs now made, by chat. The daemon makes
/// it afresh when the window leaves, so that nothing of an earlier
/// window is reached, and what waited for that window hears there is
/// none.
#[derive(Default)]
pub struct WindowRelays(HashMap<u64, WindowRelay>);

enum WindowRelay {
    /// The window was asked for it, as `id`, and `waiting` hear its port.
    Asked {
        id: u64,
        waiting: Vec<oneshot::Sender<Option<u16>>>,
    },
    /// It listens on this port.
    Ready(u16),
}

impl WindowRelays {
    /// Answers `answer` with the port of the relay of the chat `key`,
    /// once the window made it, having forgotten the one kept if it is
    /// the one on `refused`. Returns whether the window is to be asked
    /// for it, as `id`.
    pub fn ask(
        &mut self,
        key: u64,
        refused: Option<u16>,
        answer: oneshot::Sender<Option<u16>>,
        id: u64,
    ) -> bool {
        let asked = |answer| WindowRelay::Asked {
            id,
            waiting: vec![answer],
        };
        match self.0.entry(key) {
            Entry::Vacant(none) => {
                none.insert(asked(answer));
                true
            }
            Entry::Occupied(mut kept) => match kept.get_mut() {
                WindowRelay::Asked { waiting, .. } => {
                    waiting.push(answer);
                    false
                }
                WindowRelay::Ready(port) if Some(*port) == refused => {
                    kept.insert(asked(answer));
                    true
                }
                WindowRelay::Ready(port) => {
                    answer.send(Some(*port)).ok();
                    false
                }
            },
        }
    }

    /// The window answered what it was asked as `id`: the relay listens
    /// on `port`, or did not start, which is not kept, so that the next
    /// connection asks again. An answer to what no one waits for does
    /// nothing.
    pub fn prepared(&mut self, id: u64, port: Option<u16>) {
        let Some(key) = self.0.iter().find_map(|(&key, relay)| {
            matches!(relay, WindowRelay::Asked { id: asked, .. } if *asked == id).then_some(key)
        }) else {
            return;
        };
        let now = port.map(WindowRelay::Ready);
        let before = match now {
            Some(now) => self.0.insert(key, now),
            None => self.0.remove(&key),
        };
        if let Some(WindowRelay::Asked { waiting, .. }) = before {
            for answer in waiting {
                answer.send(port).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the door makes of `said`, all that something that connected
    /// says before it hangs up, when the secret is "open".
    async fn let_in_saying(said: &[u8]) -> Option<Vec<u8>> {
        let (mut door, mut agent) = tokio::io::duplex(4096);
        agent.write_all(said).await.unwrap();
        drop(agent);
        let_in(&mut door, &Secret::kept("open").unwrap()).await
    }

    #[tokio::test]
    async fn the_door_lets_in_only_what_names_the_secret_and_passes_on_all_it_said() {
        let asked = b"GET /devtools/browser/open HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n";
        assert_eq!(let_in_saying(asked).await.as_deref(), Some(&asked[..]));

        for refused in [
            &b"GET /devtools/browser HTTP/1.1\r\nHost: x\r\n\r\n"[..],
            b"GET /devtools/browser/shut HTTP/1.1\r\n\r\n",
            b"GET /json/version HTTP/1.1\r\nReferer: /open\r\n\r\n",
            b"POST /devtools/browser/open HTTP/1.1\r\n\r\n",
            b"GET /devtools/browser/open",
            b"",
        ] {
            assert_eq!(
                let_in_saying(refused).await,
                None,
                "{}",
                String::from_utf8_lossy(refused)
            );
        }
        let long = [b"GET /".to_vec(), vec![b'a'; 2 * FIRST_LINE_AT_MOST]].concat();
        assert_eq!(let_in_saying(&long).await, None);
    }

    /// Asks `relays` for the relay of the chat `key`, as `id`, and
    /// answers whether the window is to be asked, and where the answer
    /// comes.
    fn ask(
        relays: &mut WindowRelays,
        key: u64,
        refused: Option<u16>,
        id: u64,
    ) -> (bool, oneshot::Receiver<Option<u16>>) {
        let (answer, answered) = oneshot::channel();
        (relays.ask(key, refused, answer, id), answered)
    }

    #[test]
    fn the_window_is_asked_once_for_a_chat_and_all_that_wait_hear_its_port() {
        let mut relays = WindowRelays::default();
        let (asks, mut first) = ask(&mut relays, 7, None, 1);
        assert!(asks);
        let (asks, mut second) = ask(&mut relays, 7, None, 2);
        assert!(!asks, "the window was asked already");
        assert!(first.try_recv().is_err(), "the window has not answered");

        relays.prepared(1, Some(4000));

        assert_eq!(first.try_recv(), Ok(Some(4000)));
        assert_eq!(second.try_recv(), Ok(Some(4000)));
        let (asks, mut third) = ask(&mut relays, 7, None, 3);
        assert!(!asks, "the port is kept");
        assert_eq!(third.try_recv(), Ok(Some(4000)));
        let (asks, _other) = ask(&mut relays, 8, None, 4);
        assert!(asks, "each chat has a relay of its own");
    }

    #[test]
    fn an_answer_to_what_no_one_waits_for_does_nothing() {
        let mut relays = WindowRelays::default();
        let (_, mut waits) = ask(&mut relays, 7, None, 2);

        relays.prepared(1, Some(4000));

        assert!(waits.try_recv().is_err(), "it waits for its own answer");
        relays.prepared(2, Some(5000));
        assert_eq!(waits.try_recv(), Ok(Some(5000)));
        relays.prepared(2, Some(6000));
        let (asks, mut kept) = ask(&mut relays, 7, None, 3);
        assert!(!asks);
        assert_eq!(kept.try_recv(), Ok(Some(5000)), "answered once");
    }

    #[test]
    fn a_port_that_refused_is_forgotten_only_while_it_is_the_one_kept() {
        let mut relays = WindowRelays::default();
        ask(&mut relays, 7, None, 1);
        relays.prepared(1, Some(4000));

        let (asks, mut first) = ask(&mut relays, 7, Some(4000), 2);
        assert!(asks, "the window makes another");
        let (asks, mut second) = ask(&mut relays, 7, Some(4000), 3);
        assert!(!asks, "which the next to find it gone waits for too");
        relays.prepared(2, Some(5000));
        assert_eq!(first.try_recv(), Ok(Some(5000)));
        assert_eq!(second.try_recv(), Ok(Some(5000)));

        let (asks, mut late) = ask(&mut relays, 7, Some(4000), 4);
        assert!(!asks, "the one kept now is not the one that refused");
        assert_eq!(late.try_recv(), Ok(Some(5000)));
    }

    #[test]
    fn a_relay_that_did_not_start_is_asked_for_again() {
        let mut relays = WindowRelays::default();
        let (_, mut waits) = ask(&mut relays, 7, None, 1);

        relays.prepared(1, None);

        assert_eq!(waits.try_recv(), Ok(None));
        let (asks, _again) = ask(&mut relays, 7, None, 2);
        assert!(asks);
    }

    #[test]
    fn what_waits_for_a_window_that_left_hears_there_is_none() {
        let mut relays = WindowRelays::default();
        let (_, mut waits) = ask(&mut relays, 7, None, 1);

        relays = WindowRelays::default();

        assert!(matches!(
            waits.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        relays.prepared(1, Some(4000));
        let (asks, _again) = ask(&mut relays, 7, None, 2);
        assert!(asks, "nothing of the window that left is kept");
    }
}
