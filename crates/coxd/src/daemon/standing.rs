//! The standing thread: the one conversation of the human's that does not
//! end and belongs to no project, which they talk to without choosing
//! where.
//!
//! Every rule that is the thread's alone is here:
//!
//! - what it is in coxd: a [`Slot`], as a chat's, held in
//!   `Daemon::standing`, never among the chats listed or put away. Every
//!   list is built from those, so the thread is in none: not the window's,
//!   not Activity's, not the one the chats' agents are told, not a
//!   phone's;
//! - what the human may do to it ([`takes`]): what one does in a
//!   conversation, and nothing one does to a piece of work;
//! - how its agent is set up ([`setup`]) and what it is told: what it is
//!   ([`STANCE`]), as its session starts, and the projects ([`brief`]),
//!   with each line that starts a turn of it, the human's, a wake's or
//!   the reports of the chats it opened, that finds them changed since
//!   it was last told ([`Standing::projects`]), and with them the
//!   human's habits (see [`habits`]). Which of Cox's tools it gets is its
//!   seat's (see [`crate::agent::setup::Seat::Standing`]);
//! - what it is told and reads of what the human has open in the
//!   window (see [`screen`]);
//! - what it is told of a project that does not say what it is
//!   ([`glance::Glances`]): the start of its README and its last commits, read
//!   apart from coxd's loop;
//! - what it is told of a chat that asks the human (see [`brief`]): all
//!   of the ask, to relay, as the human answers it in the thread, and
//!   the thread passes their answer on (see [`asked`]);
//! - which project a chat it opens is of ([`brief::project_named`]): the one it
//!   names, of those it was told, since it is in none itself;
//! - how a schedule wakes it ([`Standing::wake`]): with a line of the
//!   schedule's, when it neither works nor asks;
//! - how the chats wake it ([`gathered`], [`Standing::wake_on_chats`]):
//!   by itself, with no trigger, unless `settings.json` turns it off
//!   (see [`crate::settings::Standing`]), the thread is told as a chat's
//!   turn ends or it asks the human, what happened
//!   within [`gathered::GATHERS`] in one wake, of the chats the
//!   human does not look at, and never of its own turns nor of the chats
//!   it opened, which report to it;
//! - how a start of coxd wakes it ([`Standing::wake_on_start`]): by
//!   itself too, on the chats that stopped with the last coxd, which is
//!   [`self::start`]'s to say;
//! - when the human talks with it ([`Talk`]): while they do, what the
//!   chats came to, and the reports of the chats it opened, start no turn
//!   of it, and are held until the talk has rested for [`SETTLES`];
//! - what is held meanwhile ([`held`]), read from where it is held and
//!   never kept apart, which its agent is told by name with the human's
//!   next line ([`held::HELD`]), and reads whole with `held_reports`, which
//!   takes it as told;
//! - what its queue lists to the window and the phones ([`held::queue`]): what
//!   is held, and every chat that asks the human now;
//! - what it is told of what the human did in a chat directly, not
//!   through it (see [`direct`]): of each chat the last,
//!   with the next line that goes to its agent, once, beside how the
//!   chat stands then, so that it holds what it says to it; which wakes
//!   nothing, and settles what was gathered of the chat;
//! - how it wakes itself: its agent books a wake, once, for a time, to
//!   look at something ([`Standing::book`], within the limits of
//!   [`booked`]), which goes as a schedule's does
//!   ([`Standing::wake_booked`]) unless it, or the human, takes it back
//!   first ([`Standing::unbook`]);
//! - what its ruler draws ([`Standing::pulse`]): the wakes that went in
//!   a span of time, each with what its turn came to and one line of it,
//!   read from what is kept by when they woke, and when its schedules
//!   wake it next (see [`pulse`]);
//! - what a turn of it came to ([`pulse::came`]): a wake that found nothing is
//!   quiet, and raises nothing; any other turn is counted until the human
//!   looks ([`Standing::ended`], [`Standing::pill`]);
//! - what rings the human ([`rings`]): only its asking them something.

pub mod asked;
pub(super) mod booked;
pub(super) mod brief;
pub(super) mod busy;
pub(super) mod direct;
pub(super) mod gathered;
pub(super) mod glance;
pub(super) mod habits;
pub(super) mod held;
pub(super) mod pulse;
pub(super) mod screen;
pub(super) mod start;
#[cfg(test)]
mod tests;
pub(super) mod told;
mod wakes;

use std::hash::{Hash as _, Hasher as _};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cox_core::entry::{self, Entry};
use cox_core::store::{BookedWake, KeptChat, Store, TurnEnd, Unseen};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use self::habits::Habits;
use self::pulse::Came;
use super::wire::{self, ChatRow, Pill, StandingRow, ToDaemon};
use super::{Behind, Slot, Whose, pulls};
use crate::agent::setup::{Policy, Setup};
use crate::chats::chat::conversation::State;
use crate::chats::schedule::Cron;

/// What the thread goes by until the human names it otherwise.
pub const NAME: &str = "Cox";

/// What the thread's agent does with no human to ask, as a policy reads
/// it: it reads, searches and fetches, and asks before anything else.
const ALLOWS: &[&str] = &["read:*", "search:*", "think:*", "fetch:*"];

/// How long the talk between the human and the thread rests before it has
/// settled: what the chats came to meanwhile is held until then, so that it
/// does not cut into what they say to each other. Counted from the last
/// the human wrote or answered, or from the end of the turn their line
/// started, whichever is later: a pause to read a reply and write the next
/// line is shorter.
pub(super) const SETTLES: Duration = Duration::from_mins(3);

/// What the thread's agent is told it is, after the instructions every
/// chat's agent gets, which name tools it does not have.
///
/// The agent the window's tests fake takes words of its prompt for cues
/// (see `crates/cox/tests/fake_agent`), and this is in the thread's first
/// prompt: a word that starts with `wait` here holds every turn of the
/// thread in those tests, and one that starts with `questions` or
/// `permission` has every turn of it ask the human.
pub(super) const STANCE: &str = "You are the human's standing thread: one conversation that \
    does not end and belongs to no project. The human talks to you here without choosing a \
    project or a chat. Work out which project each line is about from the projects, which \
    Cox tells you with the human's lines, anew each time they changed, and say which you \
    took it to be of when that was a guess. Answer what you can from here: you work in the \
    folder the projects are under, and read their folders and wikis without asking. You \
    read any chat of any project with read_chat, by its number, whether you opened it or \
    not: to answer what the human was doing, read the chats at work or asking that the \
    projects name. Where a project's chats say none, none is at work or asking. The human \
    sees a chat by its title and never by its number: name each chat to them by its title, \
    and its project, and keep its number for the tools, which take it. Write the title as \
    a Markdown link to the chat, as `[title](cox://kept/<number>)`, the title alone as the \
    link's text and the chat's number in its address, so that the human opens the chat \
    from its name: the number goes nowhere else in what you write to them. Of a chat you know \
    by its number alone, as from a line of the human's or a page of a wiki, read the title \
    with read_chat before you name it. How a \
    project's open pull requests stand, their CI and review, is told with the projects, as \
    Cox last read it: answer from that, as `gh` may not run where you work, and say when \
    Cox does not follow a pull request. You do not change a project's files yourself: when \
    the human asks for work in a project, open a chat there with agent, naming the project \
    as `project`, and tell the human which project you chose and the title the chat goes by \
    in that project's list. In a turn a line of the human's started, show them that chat \
    in their window with show_chat, and likewise a chat you sent their word to with \
    agent_continue, or one that asks them something when they would see it; when its \
    answer says nothing was shown, the title is enough. Give it what the human asked, in their words, and what you \
    found out; it is told its project's instructions itself. It asks the human in its own \
    chat for what it may not do alone. Cox tells you its report once it ends its turn: tell \
    the human what came of it, in short. When a chat asks the human something, one you \
    opened or not, Cox tells you all of what it asks, with its report or with the projects, \
    each ask by a number: relay it to the human here, naming the chat by its title, with \
    each question and its options as they stand, so that they can answer without opening \
    that chat. Once the human answered it here, pass their answer on with answer_chat, \
    giving the chat's number, the ask's number, and the words of theirs that answer it. \
    Every answer you pass on comes from the human's own words, a denial too: never choose \
    an option they did not state, and never answer for them, however sure it seems. When \
    their words do not settle which chat, which ask or which option they mean, put that to \
    them first. When something you started or promised is to be looked at again hours or \
    days on, as a review, CI, or what the human asked you to check tomorrow, book a wake \
    of your own with wake_me, saying what to look at then, and tell the human when you \
    look again. Book none to poll: the report of a chat you opened comes by itself, and \
    the human's schedules wake you as they set them. Cox tells you the wakes you booked \
    as they change; take one back with cancel_wake once it is settled. A wake the human \
    took back is theirs to decide: never book it again unless they ask. To pass word to a chat that is there already, one \
    the human opened too, send it a line with agent_continue, giving its number as `chat`: \
    the line shows in that chat as passed on by you. A chat at work takes it into its turn, \
    or once that ends, as the answer says; one that asks the human something takes no \
    line: tell the human it did not go, and end your turn. Cox tells you no report of a chat \
    you did not open: read what it replied with read_chat. Cox wakes you by itself \
    on what happened in such chats, a turn that ended or something asked of the human, \
    and the wake's line names each: tell the human of them as it asks. Only the chats you opened report \
    to you, and are yours to stop and mark done. When you cannot tell which project a line is \
    about, ask, naming the projects it could be and why, before you open a chat. Of Cox's \
    own tools you have only those that run and read chats, the wikis and what research \
    kept: none that shows on a stage, none that proposes a project, its name or what it \
    is. Write to the human as short written reports, key and value rows where they fit, in \
    the language they write in.";

/// The line that enters a chat the thread did not open, when the thread,
/// which goes by `name`, passes it `text`: marked as the thread's, since
/// the conversation shows it as a line of Cox's, as it shows a line of
/// the agent of the chat that opened it, and the human who opens the chat
/// is to see who said it.
pub(super) fn word(name: &str, text: &str) -> String {
    format!(
        "The human's standing thread, \"{name}\", which they talk to outside any project, \
         passes this on to this chat:\n\n{text}"
    )
}

/// Where the human wrote a line to the thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrote {
    Window,
    Phone,
}

/// The talk between the human and the thread: when it last moved. It
/// alone says whether the talk has settled, which every line Cox would
/// start a turn of the thread with by itself on what the chats came to
/// asks first. Not kept: a coxd that starts holds no talk, and tells at
/// once what was held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Talk {
    /// When it last moved, if it did since coxd started.
    last: Option<Instant>,
}

impl Talk {
    /// It moved at `now`: the human wrote to the thread or answered what
    /// it asked them, or the turn a line of theirs started ended. It only
    /// moves forward.
    pub(super) fn moved(&mut self, now: Instant) {
        self.last = Some(self.last.map_or(now, |last| last.max(now)));
    }

    /// Whether it has settled at `now`: there was none, or it rested for
    /// [`SETTLES`] since it last moved.
    pub(super) fn settled(self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.saturating_duration_since(last) >= SETTLES)
    }
}

/// Whether `message`, from the window or a phone, moves the human's talk
/// with the thread, which goes by the key `thread`: a line they write to
/// it that says something, and their answer to what it asks them. Each
/// message is named, as in [`takes`], so that a new one is put on one side
/// before Cox builds.
pub(super) fn talks(message: &ToDaemon, thread: u64) -> bool {
    match message {
        ToDaemon::Submit {
            key,
            text,
            attached,
            ..
        } => *key == thread && entry::says_something(text, attached),
        ToDaemon::Choose { key, .. } | ToDaemon::AnswerQuestion { key, .. } => *key == thread,
        // What is done to the thread, or to a chat, without saying
        // anything to its agent, and what is done to no chat.
        ToDaemon::Shown { .. }
        | ToDaemon::Watch { .. }
        | ToDaemon::TakeBack { .. }
        | ToDaemon::Stop { .. }
        | ToDaemon::Resolve { .. }
        | ToDaemon::Archive { .. }
        | ToDaemon::Rename { .. }
        | ToDaemon::Set { .. }
        | ToDaemon::SwitchAgent { .. }
        | ToDaemon::AnswerProposal { .. }
        | ToDaemon::AnswerKeep { .. }
        | ToDaemon::SaveToWiki { .. }
        | ToDaemon::Float { .. }
        | ToDaemon::Over { .. }
        | ToDaemon::Unbook { .. }
        | ToDaemon::Habit(_)
        | ToDaemon::Pulse { .. }
        | ToDaemon::Open { .. }
        | ToDaemon::NewProject(_)
        | ToDaemon::NewProjectAside
        | ToDaemon::NewChat { .. }
        | ToDaemon::StageOf { .. }
        | ToDaemon::Tabs { .. }
        | ToDaemon::Ran { .. }
        | ToDaemon::Seen { .. }
        | ToDaemon::Looked { .. }
        | ToDaemon::Prepared { .. }
        | ToDaemon::Home { .. }
        | ToDaemon::UnpairPhones
        | ToDaemon::PhoneChanged
        | ToDaemon::Mcp(_)
        | ToDaemon::RenameProject { .. }
        | ToDaemon::SetAbout { .. }
        | ToDaemon::KeepAel { .. }
        | ToDaemon::CompareWith { .. }
        | ToDaemon::ArchiveProject { .. }
        | ToDaemon::DeleteProject { .. }
        | ToDaemon::Sync { .. }
        | ToDaemon::Map { .. } => false,
    }
}

/// Whether the end of a turn of the thread that started on `opener` moves
/// the human's talk with it: one a line of theirs started. A turn Cox
/// started, on a wake or on the reports of the chats it opened, is not
/// the human talking, so that what is told at a break does not hold back
/// what comes next.
pub(super) fn turn_talks(opener: Option<&Entry>) -> bool {
    matches!(opener, Some(Entry::Human(_)))
}

/// The standing thread in coxd.
pub(super) struct Standing {
    /// Its conversation and how it stands, as a chat's slot holds them.
    /// Always of no project, with no parent, the human's, not done, set
    /// up as [`setup`] says.
    slot: Slot,
    /// What its agent was last told of the projects, with a line, as
    /// [`told_as`] marks it: a line tells it again when it differs. Not
    /// kept, and forgotten as its agent starts, so the first line after
    /// that tells it, whether the agent goes on with its session or not.
    told: Option<u64>,
    /// How many of its turns ended with something for the human since
    /// they last looked, and what the store keeps of it, which is written
    /// only when it differs.
    unseen: Unseen,
    kept_unseen: Unseen,
    /// Whether the window's float of it is open: what ends while it is,
    /// in a window that is there, the human sees as it ends.
    float_open: bool,
    /// Where the human wrote their last line to it: the float may stay
    /// open in the window while they talk to it from their phone.
    wrote: Wrote,
    /// The human's talk with it, as it last moved.
    talk: Talk,
    /// When a schedule wakes it next, if one does.
    next: Option<Timestamp>,
    /// The wakes its agent booked that did not go yet, the one due first
    /// first, as the store keeps them.
    booked: Vec<BookedWake>,
    /// What its agent was last told of the wakes it booked, with a line,
    /// as [`told_as`] marks it: told again when it differs, as the
    /// projects are, and forgotten with them.
    told_booked: Option<u64>,
    /// The wakes the human took back since its agent was last told the
    /// wakes it booked: told with them, so that it does not take one for
    /// lost and book it again. Not kept: after coxd starts again, its
    /// agent is told only the wakes that stand.
    taken_back: Vec<BookedWake>,
    /// The human's schedules that wake it, each by its name, as the
    /// minute's pass last read them: what its ruler tells the next times
    /// of.
    schedules: Vec<(String, Cron)>,
    /// Until when its agent was told what the human did in the chats
    /// directly (see [`direct::direct_told`]): what they did since goes with its
    /// next line. Not forgotten as its agent starts: it marks what
    /// happened, which is told once, not how things stand.
    heard: Timestamp,
    /// What its agent was last told of the chats whose word is held, with
    /// a line of the human's or as `held_reports` answered, as
    /// [`held::held_told`] marks them: a line of the human's tells them again
    /// when they differ. Forgotten as its agent starts, and as a line of
    /// Cox's tells it what they came to.
    told_held: Option<u64>,
    /// What its agent was last told of what the window shows the human,
    /// with a line of the human's, as [`told_as`] marks it: a line of
    /// theirs tells it again when it differs. Forgotten as its agent
    /// starts.
    told_screen: Option<u64>,
    /// The human's habits, told to its agent with the projects.
    habits: Habits,
    /// How many entries its conversation held as the line went that last
    /// told its agent all of this. The conversation keeps a line of the
    /// human's without what Cox told with it, so not which line told.
    entries_when_told: Option<usize>,
}

/// How the chat of `slot` stands as its conversation has it, once read,
/// which is ahead of the slot until coxd next looks at it.
fn state_of(slot: &Slot) -> State {
    slot.chat
        .as_ref()
        .map_or(slot.state, |chat| chat.conversation().state())
}

/// Whether the thread rings the human, as a phone's notification or the
/// Mac's: only as it comes to ask them something, `asks`. What a wake
/// found and what a turn reported are counted on its pill, and ring
/// nothing.
pub(super) fn rings(asks: bool) -> bool {
    asks
}

impl Standing {
    /// The thread whose conversation is kept as `kept`, going by `key` in
    /// this run, closed, its last turn cut off as `cut_off` says. What is
    /// kept of how the chat is set up is not read: its setup is
    /// [`setup`]'s, the same whenever it is read. `unseen` of its turns
    /// ended with something for the human since they last looked, as the
    /// store keeps it, as it keeps `booked`, the wakes its agent booked
    /// that did not go yet, and `habits`, the human's.
    pub(super) fn read(
        kept: KeptChat,
        key: u64,
        cut_off: Option<TurnEnd>,
        unseen: Unseen,
        mut booked: Vec<BookedWake>,
        habits: Habits,
    ) -> Self {
        booked.sort_by_key(|wake| (wake.at, wake.id));
        Self {
            slot: Slot {
                key,
                project: 0,
                kept: Some(kept.id),
                name: kept.name,
                named: kept.named,
                titled: None,
                state: State::Closed,
                unread: false,
                plan_changes: 0,
                asks: false,
                behind: Behind::Untold,
                parent: None,
                whose: Whose::Human,
                kept_report: None,
                shows: false,
                setup: Some(setup()),
                folder: None,
                pulls: pulls::Pulls::default(),
                spent: super::spent_kept(kept.spent.as_deref()),
                resolved: None,
                active: kept.active,
                cut_off,
                direct: None,
                chat: None,
            },
            told: None,
            unseen,
            kept_unseen: unseen,
            float_open: false,
            wrote: Wrote::Window,
            talk: Talk::default(),
            next: None,
            booked,
            told_booked: None,
            taken_back: Vec::new(),
            schedules: Vec::new(),
            heard: Timestamp::now(),
            told_held: None,
            told_screen: None,
            habits,
            entries_when_told: None,
        }
    }

    pub(super) fn key(&self) -> u64 {
        self.slot.key
    }

    /// Its slot, for what is done in a conversation by its key, as in
    /// any chat's.
    pub(super) fn slot(&self) -> &Slot {
        &self.slot
    }

    pub(super) fn slot_mut(&mut self) -> &mut Slot {
        &mut self.slot
    }

    /// Until when its agent was told what the human did in the chats
    /// directly.
    pub(super) fn heard(&self) -> Timestamp {
        self.heard
    }

    /// The human's habits, as its agent is told them: edited through
    /// [`super::Daemon::edit_habit`] alone.
    pub(super) fn habits_mut(&mut self) -> &mut Habits {
        &mut self.habits
    }

    /// The human's talk with it moved at `now` (see [`Talk::moved`]).
    pub(super) fn talked(&mut self, now: Instant) {
        self.talk.moved(now);
    }

    /// Whether the human's talk with it has settled at `now`, so that Cox
    /// starts a turn of it on what the chats came to (see
    /// [`Talk::settled`]).
    pub(super) fn talk_settled(&self, now: Instant) -> bool {
        self.talk.settled(now)
    }

    /// Follows a turn of it that ended as `came`: one that is not quiet
    /// is counted, unless the human looks at the thread, `looked_at`, and
    /// so saw it end.
    pub(super) fn ended(&mut self, came: Came, looked_at: bool) {
        match came {
            Came::Quiet => {}
            _ if looked_at => {}
            Came::Found => self.unseen.found += 1,
            Came::Reported => self.unseen.reported += 1,
        }
    }

    /// Whether the window's float of it is open.
    pub(super) fn float_open(&self) -> bool {
        self.float_open
    }

    /// The window's float of it opened, or was put away, as `open` says.
    /// Opening it is looking.
    pub(super) fn float(&mut self, open: bool) {
        self.float_open = open;
        if open {
            self.seen();
        }
    }

    /// Whether the human looks at it: its float is open in a window that
    /// is there, `window`, or a phone shows it, `phone`.
    pub(super) fn looked_at(&self, window: bool, phone: bool) -> bool {
        (self.float_open && window) || phone
    }

    /// The human wrote it a line, `from` the window or a phone.
    pub(super) fn wrote(&mut self, from: Wrote) {
        self.wrote = from;
    }

    /// Whether the human talks to it in the window now: its float is
    /// open in a window that is there, `window`, and their last line to
    /// it came from there. Only then is the window theirs to be moved
    /// for what they asked of the thread.
    pub(super) fn talked_to_in_window(&self, window: bool) -> bool {
        self.float_open && window && self.wrote == Wrote::Window
    }

    /// The human looked at it: nothing of it is unseen.
    pub(super) fn seen(&mut self) {
        self.unseen = Unseen::default();
    }

    /// Keeps in `store` how many of its turns ended unseen, when that
    /// changed since it was last kept.
    pub(super) fn keep(&mut self, store: &Store) {
        if self.unseen == self.kept_unseen {
            return;
        }
        match store.keep_standing_unseen(self.unseen) {
            Ok(()) => self.kept_unseen = self.unseen,
            Err(error) => {
                tracing::error!("what ended unseen in the standing thread is not kept: {error:#}");
            }
        }
    }

    /// A schedule wakes it next at `next`, if one does: one of
    /// `schedules`, those that wake it, each by its name.
    pub(super) fn plan(&mut self, next: Option<Timestamp>, schedules: Vec<(String, Cron)>) {
        self.next = next;
        self.schedules = schedules;
    }

    /// How its pill shows it, in the order of what matters to the human:
    /// it asks, before what ended unseen, before it works, before it
    /// sleeps until its next wake, a schedule's or one it booked,
    /// whichever comes first.
    fn pill(&self, now: Instant) -> Pill {
        if self.slot.state == State::Asking {
            Pill::Asks
        } else if !self.unseen.is_none() {
            Pill::Unseen(self.unseen)
        } else if self.slot.at_work(now) {
            Pill::Works
        } else {
            Pill::Sleeps {
                next: self
                    .next
                    .map(Timestamp::as_millisecond)
                    .into_iter()
                    .chain(self.booked.first().map(|wake| wake.at))
                    .min(),
            }
        }
    }

    /// How the window and the phones are told of it: what `row`, its
    /// slot's as a chat's, has of it, working in `cwd`, with its `queue`
    /// (see [`held::queue`]).
    pub(super) fn row(
        &self,
        row: ChatRow,
        cwd: PathBuf,
        queue: Vec<wire::Queued>,
    ) -> Option<Box<StandingRow>> {
        Some(Box::new(StandingRow {
            key: row.key,
            kept: row.kept?,
            name: row.name,
            open: row.open,
            again: row.again,
            state: row.state,
            agent: row.agent,
            cwd,
            spent: row.spent,
            pill: self.pill(Instant::now()),
            wakes: self.booked.clone(),
            habits: self.habits.holding().to_vec(),
            queue,
        }))
    }
}

/// How the thread's agent is set up. Worked out here each time, never
/// kept: the same after coxd starts again, and changed for the thread by
/// changing this.
///
/// It allows [`ALLOWS`] with no human to ask. It leaves the stage at
/// `Drive`, though the thread's seat gives it none: a chat the thread
/// opens drives its stage only when its opener's setup does (see
/// [`Setup::opened_by`]).
pub(super) fn setup() -> Setup {
    Setup {
        policy: Policy {
            allow: ALLOWS.iter().map(|&pattern| pattern.to_owned()).collect(),
            ..Policy::default()
        },
        ..Setup::default()
    }
}

/// Whether `message`, from the window or a phone, is done now that the
/// thread goes by the key `standing`: anything not done to the thread,
/// and, of what is, only what one does in a conversation. Each message
/// is named, so that a new one is put on one side before Cox builds.
pub(super) fn takes(message: &ToDaemon, standing: u64) -> bool {
    match message {
        // What one does in a conversation: the thread's as any chat's.
        ToDaemon::Watch { .. }
        | ToDaemon::Submit { .. }
        | ToDaemon::Choose { .. }
        | ToDaemon::AnswerQuestion { .. }
        | ToDaemon::TakeBack { .. }
        | ToDaemon::Stop { .. }
        | ToDaemon::AnswerKeep { .. }
        | ToDaemon::Set { .. }
        | ToDaemon::SwitchAgent { .. }
        | ToDaemon::Rename { .. }
        | ToDaemon::Float { .. }
        | ToDaemon::Over { .. }
        | ToDaemon::Unbook { .. }
        | ToDaemon::Pulse { .. }
        | ToDaemon::Habit(_)
        // What is done to no chat.
        | ToDaemon::Open { .. }
        | ToDaemon::NewProject(_)
        | ToDaemon::NewProjectAside
        | ToDaemon::NewChat { .. }
        | ToDaemon::StageOf { .. }
        | ToDaemon::Tabs { .. }
        | ToDaemon::Ran { .. }
        | ToDaemon::Seen { .. }
        | ToDaemon::Looked { .. }
        | ToDaemon::Prepared { .. }
        | ToDaemon::Home { .. }
        | ToDaemon::UnpairPhones
        | ToDaemon::PhoneChanged
        | ToDaemon::Mcp(_)
        | ToDaemon::RenameProject { .. }
        | ToDaemon::SetAbout { .. }
        | ToDaemon::KeepAel { .. }
        | ToDaemon::CompareWith { .. }
        | ToDaemon::ArchiveProject { .. }
        | ToDaemon::DeleteProject { .. }
        | ToDaemon::Sync { .. }
        | ToDaemon::Map { .. } => true,
        // What one does to a piece of work: never to the thread. Showing
        // it would keep it as the chat its project showed last.
        ToDaemon::Shown { key, .. } => *key != Some(standing),
        ToDaemon::Archive { key, .. }
        | ToDaemon::Resolve { key, .. }
        | ToDaemon::AnswerProposal { key, .. }
        | ToDaemon::SaveToWiki { key } => *key != standing,
    }
}

/// `at` as the thread's agent is told a time, by the clock of `zone`.
fn clock(at: Timestamp, zone: &TimeZone) -> String {
    at.to_zoned(zone.clone())
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

/// What marks `brief`, what the agent is told of the projects, to tell
/// whether it changed since a wake last told it.
pub(super) fn told_as(brief: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    brief.hash(&mut hasher);
    hasher.finish()
}
