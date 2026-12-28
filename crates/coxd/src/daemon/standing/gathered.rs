//! What happens in the chats that the standing thread is told of: which of
//! it is noted ([`happened_in`]), gathered for [`GATHERS`] until the thread
//! is woken on all of it at once ([`Gathered`]), and how each is told,
//! while it still holds ([`happened_told`]).

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::super::{Daemon, Internal, Slot, Whose, working};
use super::asked;
use crate::chats::chat::conversation::{Conversation, State};

/// How long what happens in the chats is gathered, from the first of it,
/// before the thread is woken on all of it: chats an agent ran side by
/// side end close together, and a wake is a whole turn of the thread's
/// agent. Counted from the first, not from the last, so that chats that
/// keep ending do not put the wake off; what a chat asks rings the human
/// by itself meanwhile.
pub(in crate::daemon) const GATHERS: Duration = Duration::from_mins(2);

/// How much of what a chat last said the thread's agent is told with its
/// turn's end, at most, in characters: it reads the rest with `read_chat`.
pub(super) const SAID_TOLD: usize = 500;

/// What happened in a chat that the thread is told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum What {
    /// Its turn ended, and waits for the human.
    Ended,
    /// It came to ask the human something: the ask of this number in its
    /// conversation (see [`asked`]), when Cox holds it.
    Asks { ask: Option<usize> },
}

/// What happened in the chat `chat`, at `at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct Happened {
    pub chat: u64,
    pub what: What,
    pub at: Timestamp,
}

/// What happened in the chats that the thread is to be told of, gathered
/// until it is woken on all of it at once: of each chat what happened
/// last, as a chat that asked and then ended ended. Held apart from the
/// thread, which there may not be yet, and not kept: what was gathered
/// as coxd stops is not told, as the turns that ran then are cut off.
#[derive(Default)]
pub(in crate::daemon) struct Gathered {
    happened: Vec<Happened>,
    /// When the first of it happened.
    since: Option<Instant>,
}

impl Gathered {
    /// Notes `happened`, at `now`, in place of what it held of that chat;
    /// answers whether it held nothing, so that the wake is due
    /// [`GATHERS`] from now.
    pub(in crate::daemon) fn note(&mut self, happened: Happened, now: Instant) -> bool {
        self.happened.retain(|held| held.chat != happened.chat);
        self.happened.push(happened);
        let first = self.since.is_none();
        self.since.get_or_insert(now);
        first
    }

    /// Whether the thread is to be woken on it at `now`: it holds
    /// something, the first of it from [`GATHERS`] ago or more.
    pub(in crate::daemon) fn due(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now.duration_since(since) >= GATHERS)
    }

    /// What it holds, in the order it happened.
    pub(in crate::daemon) fn happened(&self) -> &[Happened] {
        &self.happened
    }

    /// Forgets all of it: the thread was told, or none of it holds.
    pub(in crate::daemon) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Forgets what it holds of the chat `chat`: the human did something
    /// in it since, which settles it.
    pub(in crate::daemon) fn forget(&mut self, chat: u64) {
        self.happened.retain(|held| held.chat != chat);
        if self.happened.is_empty() {
            self.since = None;
        }
    }
}

/// What the thread's agent is told of `happened` in the chat of `slot`,
/// of the project named `project`, if it is of one, in the time of
/// `zone`: the chat by its title, its number and its project, then that
/// its turn ended, and how what it last said
/// starts, or all of what it asks the human (see [`asked::told`]). Or
/// nothing, when it holds no more: the human looked at the chat since,
/// or marked it done, its agent took another turn, or what it asked was
/// answered.
pub(in crate::daemon) fn happened_told(
    slot: &Slot,
    project: Option<&str>,
    happened: &Happened,
    zone: &TimeZone,
) -> Option<String> {
    let conversation = slot.chat.as_ref()?.conversation();
    let mut told = format!("- \"{}\" (chat {}), ", slot.name, slot.kept?.number());
    match project {
        Some(project) => {
            let _ = write!(told, "in {project}");
        }
        None => told.push_str("in no project"),
    }
    let at = happened
        .at
        .to_zoned(zone.clone())
        .strftime("%H:%M")
        .to_string();
    match happened.what {
        What::Ended => {
            if slot.resolved.is_some() || !slot.unread || working(slot.state) {
                return None;
            }
            let _ = write!(told, ": its turn ended at {at}.");
            match conversation.turn_told().map(str::trim) {
                Some(said) if !said.is_empty() => {
                    let said = match said.char_indices().nth(SAID_TOLD) {
                        Some((cut, _)) => format!("{}\u{2026}", said[..cut].trim_end()),
                        None => said.to_owned(),
                    };
                    let _ = write!(told, " It last said:\n  {}", said.replace('\n', "\n  "));
                }
                _ => told.push_str(" It said nothing in that turn."),
            }
        }
        What::Asks { ask } => {
            if slot.state != State::Asking {
                return None;
            }
            match (conversation.asks_now(), ask) {
                (Some((now, entry)), Some(ask)) if now == ask => {
                    let _ = write!(told, ", {}", asked::told(now, entry).replace('\n', "\n  "));
                }
                // It asks something else by now, which was noted too, or
                // will be.
                (Some(_), _) => return None,
                // A chat that works on another machine: Cox holds only
                // what it asks in short.
                (None, _) => {
                    let _ = write!(
                        told,
                        ", asks the human, since {at}: {}",
                        conversation.asking_for().unwrap_or("something")
                    );
                }
            }
        }
    }
    Some(told)
}

/// What happened in a chat that the standing thread, whose chat goes by
/// `standing`, may be told of, as a turn of the human's `ended` in it or
/// it `asked` them something, as its `conversation` stands: nothing of a
/// chat the thread opened, whose it is as `whose` says, which reports to
/// it. Its own turns are never asked of here.
pub(in crate::daemon) fn happened_in(
    whose: Whose,
    standing: Option<u64>,
    conversation: &Conversation,
    ended: bool,
    asked: bool,
) -> Option<What> {
    if let Whose::Agent { parent, .. } = whose
        && standing == Some(parent)
    {
        return None;
    }
    if ended {
        Some(What::Ended)
    } else if asked {
        let ask = conversation.asks_now().map(|(ask, _)| ask);
        Some(What::Asks { ask })
    } else {
        None
    }
}

impl Daemon {
    /// Notes `what`, which happened in the chat `key`, for the standing
    /// thread to be told of, with no trigger asking for it, unless the
    /// human turned that off in `settings.json` (see
    /// [`crate::settings::Standing`]) or looks at the chat: gathered with
    /// what happens in the chats within [`GATHERS`] of the
    /// first, and told in one wake (see [`Self::wake_on_chats`]).
    pub(in crate::daemon) fn note_for_standing(&mut self, key: u64, what: What) {
        if !crate::settings::standing().chats {
            return;
        }
        if self.looked_at(key) {
            tracing::debug!(
                chat = key,
                "not noted for the standing thread: the human looks"
            );
            return;
        }
        tracing::info!(chat = key, ?what, "noted for the standing thread");
        let happened = Happened {
            chat: key,
            what,
            at: jiff::Timestamp::now(),
        };
        if self.gathered.note(happened, Instant::now()) {
            let internal = self.internal.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(GATHERS).await;
                let _ = internal.send(Internal::ChatsGathered);
            });
        }
    }
}
