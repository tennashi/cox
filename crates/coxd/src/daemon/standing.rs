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
//!   ([`Glances`]): the start of its README and its last commits, read
//!   apart from coxd's loop;
//! - what it is told of a chat that asks the human ([`chat_asks`]): all
//!   of the ask, to relay, as the human answers it in the thread, and
//!   the thread passes their answer on (see [`asked`]);
//! - which project a chat it opens is of ([`project_named`]): the one it
//!   names, of those it was told, since it is in none itself;
//! - how a schedule wakes it ([`Standing::wake`]): with a line of the
//!   schedule's, when it neither works nor asks;
//! - how the chats wake it ([`Gathered`], [`Standing::wake_on_chats`]):
//!   by itself, with no trigger, unless `settings.json` turns it off
//!   (see [`crate::settings::Standing`]), the thread is told as a chat's
//!   turn ends or it asks the human, what happened
//!   within [`GATHERS`] in one wake ([`LOOK_OVER`]), of the chats the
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
//!   next line ([`HELD`]), and reads whole with `held_reports`, which
//!   takes it as told;
//! - what its queue lists to the window and the phones ([`queue`]): what
//!   is held, and every chat that asks the human now;
//! - what it is told of what the human did in a chat directly, not
//!   through it ([`directly`], [`direct_told`]): of each chat the last,
//!   with the next line that goes to its agent, once, beside how the
//!   chat stands then, so that it holds what it says to it; which wakes
//!   nothing, and settles what was gathered of the chat;
//! - how it wakes itself: its agent books a wake, once, for a time, to
//!   look at something ([`Standing::book`], within [`BOOKED_MOST`],
//!   [`SOONEST`] and [`LATEST`]), which goes as a schedule's does
//!   ([`Standing::wake_booked`]) unless it, or the human, takes it back
//!   first ([`Standing::unbook`]);
//! - what its ruler draws ([`Standing::pulse`]): the wakes that went in
//!   a span of time, each with what its turn came to and one line of it,
//!   read from what is kept by when they woke, and when its schedules
//!   wake it next, within [`PULSE_MOST`] and [`DUE_MOST`];
//! - what a turn of it came to ([`came`]): a wake that found nothing is
//!   quiet, and raises nothing; any other turn is counted until the human
//!   looks ([`Standing::ended`], [`Standing::pill`]);
//! - what rings the human ([`rings`]): only its asking them something.

pub mod asked;
pub(super) mod busy;
pub(super) mod habits;
pub(super) mod screen;
pub(super) mod start;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cox_core::entry::{self, Entry, Wake, WokenBy};
use cox_core::store::{BookedWake, KeptChat, Store, TurnEnd, Unseen};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

use self::habits::Habits;
use super::wire::{self, ChatRow, Pill, ProjectPull, Pulse, StandingRow, ToDaemon, Woke};
use super::{Behind, Project, Slot, Whose, pulls, working};
use crate::agent::mcp::When;
use crate::agent::setup::{Policy, Setup};
use crate::chats::chat::conversation::{QUIET, State, found_nothing, gist, told_in_turn};
use crate::chats::schedule::Cron;
use crate::project::github::{CheckState, Mergeable, PullState, Review, Status};

/// What the thread goes by until the human names it otherwise.
pub const NAME: &str = "Cox";

/// What the thread's agent does with no human to ask, as a policy reads
/// it: it reads, searches and fetches, and asks before anything else.
const ALLOWS: &[&str] = &["read:*", "search:*", "think:*", "fetch:*"];

/// How many of a project's open pull requests the agent is told, at most,
/// the last seen.
const PULLS_TOLD: usize = 10;

/// How many of a project's chats at work or asking the agent is told, at
/// most, the last the list shows.
const BUSY_TOLD: usize = 10;

/// How many of a pull request's checks that failed the agent is told by
/// name, at most.
const FAILED_TOLD: usize = 3;

/// How much of a README's first paragraph the agent is told, at most, in
/// characters.
const README_TOLD: usize = 300;

/// How much of a README is read to find its first paragraph, in bytes.
const README_READ: u64 = 8 * 1024;

/// How many of a project's last commits the agent is told, by their
/// subjects.
const COMMITS_TOLD: usize = 3;

/// How long what was read of a project that does not say what it is
/// stands, before it is read again.
const GLANCE_STANDS: Duration = Duration::from_secs(60);

/// How many wakes the thread's agent has booked at once, at most: a
/// handful it follows, not a schedule of its own making.
pub(super) const BOOKED_MOST: usize = 5;

/// The soonest a wake is booked for, from now: a wake is a turn of its
/// agent, and one each minute is busy polling.
const SOONEST: jiff::SignedDuration = jiff::SignedDuration::from_mins(2);

/// The latest a wake is booked for, from now: what is further off than a
/// month is a schedule's, or forgotten.
const LATEST: jiff::SignedDuration = jiff::SignedDuration::from_hours(30 * 24);

/// How much the thread's agent says of what a wake is for, at most, in
/// characters.
const WHY_MOST: usize = 500;

/// How long what happens in the chats is gathered, from the first of it,
/// before the thread is woken on all of it: chats an agent ran side by
/// side end close together, and a wake is a whole turn of the thread's
/// agent. Counted from the first, not from the last, so that chats that
/// keep ending do not put the wake off; what a chat asks rings the human
/// by itself meanwhile.
pub(super) const GATHERS: Duration = Duration::from_mins(2);

/// How long the talk between the human and the thread rests before it has
/// settled: what the chats came to meanwhile is held until then, so that it
/// does not cut into what they say to each other. Counted from the last
/// the human wrote or answered, or from the end of the turn their line
/// started, whichever is later: a pause to read a reply and write the next
/// line is shorter.
pub(super) const SETTLES: Duration = Duration::from_mins(3);

/// The longest span of time the ruler is told the wakes of at once: twice
/// the longest it shows.
const PULSE_MOST: i64 = 48 * 60 * 60 * 1000;

/// How many times at which a schedule wakes the thread the ruler is told
/// of a span, at most: one each minute of the six hours ahead that the
/// longest span shows.
const DUE_MOST: usize = 360;

/// What a wake on what happened in the chats asks of the thread's agent,
/// before the chats: what the human would otherwise go and look into
/// each chat for.
const LOOK_OVER: &str = "Cox wakes you on this by itself, so that the human need not go and \
    look into each chat. Look over the chats below, and tell the human what needs them: what \
    a chat came to that they have to check, decide or answer. Read a chat with read_chat \
    when what is told of it here is not enough to say.";

/// How a wake that tells of a chat whose turn ended asks its agent to end:
/// the human did not see the chat end, so it tells them of each, whatever
/// it came to, and has no quiet ending to choose.
const TELL_ENDED: &str = "\n\nThe human did not see these chats end, and hears of each \
    from you: tell them of every chat above whose turn ended, a line at least for each, by its \
    title and its project, with what it came to, even when that needs nothing of them, and \
    say so then. Then tell them what needs them, if anything does. This wake does not end \
    quietly.";

/// How much of what a chat last said the thread's agent is told with its
/// turn's end, at most, in characters: it reads the rest with `read_chat`.
const SAID_TOLD: usize = 500;

/// How many chats the human did something in directly the agent is told
/// of with a line, at most, the last first.
const DIRECT_TOLD: usize = 8;

/// How much of a line the human wrote in a chat, or of what a chat asked
/// them, the agent is told with what they did, at most, in characters.
const WROTE_TOLD: usize = 120;

/// What the human did in the chats directly is told under, with a line.
/// It is in the thread's prompts, as [`STANCE`] is, and holds none of the
/// words the window tests' fake agent takes for cues.
pub(super) const DIRECT: &str = "What the human did in the chats themselves, not through \
    you, since a line last told you. They know it: never tell it back to them, and it alone is \
    nothing to report, nor a reason for a wake not to end quietly. Hold what you say of these \
    chats to it, and to how each stands now:";

/// What the chats whose word is held behind the human's talk with the
/// thread are told under, with a line of the human's. It is in the
/// thread's prompts, as [`STANCE`] is, and holds none of the words the
/// window tests' fake agent takes for cues.
pub(super) const HELD: &str = "Held behind this talk: what other chats came to while the human \
    talks with you. Cox holds it in a queue the human can open beside this conversation, and \
    starts no turn of yours on it until the talk has rested a few minutes. Go on with what the \
    human says, and do not bring these up yourself. When they ask what came in, or what is \
    held, name these chats. Before you say what one came to, read it with held_reports, by \
    the chat's number: that answers all of it and takes it from the queue as told, so tell the \
    human what you read. What a chat asks the human is in the projects, whole, by the number \
    answer_chat takes: put its choices to them when they ask, and pass their answer on with \
    answer_chat. A chat that asks stays in the queue until it is answered.";

/// What the projects are told under, with a line: what [`brief`] tells of
/// each, and that what it leaves out is not there.
const PROJECTS: &str = "The human's projects, as they stand now: each with its folder, what \
    it is, as the human set it, or else how its README starts and its last commits, the \
    folder of its own wiki when it has one, the open pull requests Cox follows, \
    with how their CI and review stood when Cox last read them, and its chats that are at \
    work or ask the human something, each by its title, as the human sees it, then the \
    number read_chat takes, and, of each that asks, all of what it asks, by the number of \
    the ask, which answer_chat takes. Where it says none, there are none. A chat that \
    neither works nor asks is not listed, and read_chat takes its number still. Name a chat \
    to the human by its title, written as a Markdown link to the chat, as \
    `[title](cox://kept/<number>)` with the chat's number, which opens it for them.";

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
    /// directly (see [`direct_told`]): what they did since goes with its
    /// next line. Not forgotten as its agent starts: it marks what
    /// happened, which is told once, not how things stand.
    heard: Timestamp,
    /// What its agent was last told of the chats whose word is held, with
    /// a line of the human's or as `held_reports` answered, as
    /// [`held_told`] marks them: a line of the human's tells them again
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

/// What the human did last in a chat directly, not through the thread,
/// and when. How the chat stands is told beside it as it stands when a
/// line tells it, never as it stood then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Direct {
    pub at: Timestamp,
    pub did: Did,
}

/// What the human did in a chat directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Did {
    /// Answered what it asked them: the ask of this number in its
    /// conversation (see [`asked`]).
    Answered { ask: usize },
    /// Wrote it a line, which starts as `said`.
    Wrote { said: String },
    /// Stopped its turn.
    Stopped,
    /// Marked it done.
    Resolved,
    /// Reopened it, marked done.
    Reopened,
    /// Archived it.
    Archived,
    /// Brought it back from the archive.
    BroughtBack,
}

/// What `message`, from the window or a phone, has the human do in a chat
/// directly, and in which, by its key: nothing unless it is done to one
/// chat, which is not the thread's, going by `thread` if there is one,
/// and changes how the chat stands before it is done, as `chat` answers
/// its slot and whether it is archived. A choice where nothing is asked,
/// an empty line, stopping a chat that is not at work, and marking done
/// one that is are none. Each message is named, as in [`takes`], so that
/// a new one is put on one side before Cox builds.
pub(super) fn directly<'a>(
    message: &ToDaemon,
    thread: Option<u64>,
    chat: impl Fn(u64) -> Option<(&'a Slot, bool)>,
) -> Option<(u64, Did)> {
    let of = |key: u64| chat(key).filter(|_| Some(key) != thread);
    let did = match message {
        ToDaemon::Choose { key, .. } | ToDaemon::AnswerQuestion { key, .. } => {
            let (slot, _) = of(*key)?;
            let (ask, _) = slot.chat.as_ref()?.conversation().asks_now()?;
            (*key, Did::Answered { ask })
        }
        ToDaemon::Submit {
            key,
            text,
            attached,
            ..
        } => {
            of(*key)?;
            if !entry::says_something(text, attached) {
                return None;
            }
            let said = starts(text, WROTE_TOLD);
            (*key, Did::Wrote { said })
        }
        ToDaemon::Stop { key } => {
            let (slot, _) = of(*key)?;
            if !working(state_of(slot)) {
                return None;
            }
            (*key, Did::Stopped)
        }
        ToDaemon::Resolve { key, resolved } => {
            let (slot, _) = of(*key)?;
            match (slot.resolved.is_some(), *resolved) {
                (false, true) => (*key, Did::Resolved),
                (true, false) => (*key, Did::Reopened),
                _ => return None,
            }
        }
        ToDaemon::Archive { key, archived } => match (of(*key)?.1, *archived) {
            (false, true) => (*key, Did::Archived),
            (true, false) => (*key, Did::BroughtBack),
            _ => return None,
        },
        // What changes nothing of how a chat's work stands.
        ToDaemon::Shown { .. }
        | ToDaemon::Watch { .. }
        | ToDaemon::TakeBack { .. }
        | ToDaemon::Rename { .. }
        | ToDaemon::Set { .. }
        | ToDaemon::SwitchAgent { .. }
        | ToDaemon::AnswerProposal { .. }
        | ToDaemon::AnswerKeep { .. }
        | ToDaemon::SaveToWiki { .. }
        // What is done to the thread alone, or to no chat.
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
        | ToDaemon::Map { .. } => return None,
    };
    Some(did)
}

/// How the chat of `slot` stands as its conversation has it, once read,
/// which is ahead of the slot until coxd next looks at it.
fn state_of(slot: &Slot) -> State {
    slot.chat
        .as_ref()
        .map_or(slot.state, |chat| chat.conversation().state())
}

/// How `text` starts, on one line, cut at `most` characters.
fn starts(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(most) {
        Some((cut, _)) => format!("{}\u{2026}", text[..cut].trim_end()),
        None => text,
    }
}

/// What the human did, `did`, in the chat of `slot`, after "the human",
/// as the thread's agent is told it: an answer with what was asked and
/// what they answered, when Cox holds the ask.
fn did_told(slot: &Slot, did: &Did) -> String {
    match did {
        Did::Answered { ask } => {
            let asked = slot
                .chat
                .as_ref()
                .and_then(|chat| chat.conversation().entries().get(*ask));
            match asked {
                Some(Entry::Permission {
                    title,
                    options,
                    chosen: Some(chosen),
                    ..
                }) => format!(
                    "answered what it asked, to allow a tool call (ask {ask}), \"{}\", with \
                     \"{}\"",
                    starts(title, WROTE_TOLD),
                    options.get(*chosen).map_or("", String::as_str)
                ),
                Some(Entry::Question {
                    message,
                    questions,
                    answer: Some(answer),
                    ..
                }) => format!(
                    "answered what it asked (ask {ask}), \"{}\", with: {}",
                    starts(message, WROTE_TOLD),
                    answer.said(questions)
                ),
                Some(Entry::Login {
                    chosen: Some(_), ..
                }) => format!("chose a way to log in, as it asked (ask {ask})"),
                _ => format!("answered what it asked (ask {ask})"),
            }
        }
        Did::Wrote { said } if said.is_empty() => "wrote it a line".to_owned(),
        Did::Wrote { said } => format!("wrote it a line, which starts: \"{said}\""),
        Did::Stopped => "stopped it".to_owned(),
        Did::Resolved => "marked it done".to_owned(),
        Did::Reopened => "reopened it".to_owned(),
        Did::Archived => "archived it".to_owned(),
        Did::BroughtBack => "brought it back from the archive".to_owned(),
    }
}

/// How the chat of `slot`, `archived` or not, stands at `now`, as the
/// thread's agent is told it beside what the human did in it: archived,
/// marked done, and that it asks the human, with all of what it asks
/// (see [`asked::told`]), or is at work; or else that its turn ended,
/// or, of one that took none yet, that it is not at work.
fn stands_told(slot: &Slot, archived: bool, now: Instant) -> String {
    let mut stands: Vec<String> = Vec::new();
    if archived {
        stands.push("archived".to_owned());
    }
    if slot.resolved.is_some() {
        stands.push("marked done".to_owned());
    }
    let conversation = slot.chat.as_ref().map(super::chat::Chat::conversation);
    let state = state_of(slot);
    if state == State::Asking {
        stands.push(
            match conversation.and_then(|conversation| conversation.asks_now()) {
                Some((at, entry)) => asked::told(at, entry).replace('\n', "\n  "),
                // A chat that works on another machine: Cox holds only what
                // it asks in short.
                None => format!(
                    "asks the human: {}",
                    conversation
                        .and_then(|conversation| conversation.asking_for())
                        .unwrap_or("something")
                ),
            },
        );
    } else if working(state) || slot.at_work(now) {
        stands.push("at work".to_owned());
    } else if stands.is_empty() {
        let took_a_turn =
            conversation.is_some_and(|conversation| conversation.turn_opener().is_some());
        stands.push(
            if took_a_turn {
                "its turn ended"
            } else {
                "not at work"
            }
            .to_owned(),
        );
    }
    stands.join(", ")
}

/// What the thread's agent, whose chat goes by the key `thread`, is told
/// of what the human did in the chats directly since `heard` (see
/// [`directly`]), in the time of `zone`, and when the last of it was, for
/// [`Standing::told`] to keep once the line went; or nothing, when they
/// did nothing since. Of the chats listed, `chats`, and those put away,
/// `archived`, each of `projects`: the last first, [`DIRECT_TOLD`] at
/// most, each by its title, its number and its project, with when, what
/// they did, and how it stands at `now`; and, of a chat the thread
/// opened that became the human's, that it reports to the thread no
/// more.
pub(super) fn direct_told(
    projects: &[Project],
    chats: &[Slot],
    archived: &[Slot],
    thread: u64,
    heard: Timestamp,
    zone: &TimeZone,
    now: Instant,
) -> Option<(String, Timestamp)> {
    let mut did: Vec<(&Slot, bool, &Direct)> = chats
        .iter()
        .map(|slot| (slot, false))
        .chain(archived.iter().map(|slot| (slot, true)))
        .filter(|(slot, _)| slot.key != thread)
        .filter_map(|(slot, archived)| {
            let direct = slot.direct.as_ref()?;
            (direct.at > heard).then_some((slot, archived, direct))
        })
        .collect();
    did.sort_by_key(|(_, _, direct)| std::cmp::Reverse(direct.at));
    let to = did.first()?.2.at;
    let mut told = DIRECT.to_owned();
    for (slot, archived, direct) in did.iter().take(DIRECT_TOLD) {
        let _ = write!(told, "\n- \"{}\"", slot.name);
        if let Some(kept) = slot.kept {
            let _ = write!(told, " (chat {})", kept.number());
        }
        match projects
            .get(slot.project)
            .filter(|project| project.id.is_some())
        {
            Some(project) => {
                let _ = write!(told, ", in {}", project.name);
            }
            None => told.push_str(", in no project"),
        }
        let _ = write!(
            told,
            ", at {}: the human {}.",
            direct.at.to_zoned(zone.clone()).strftime("%H:%M"),
            did_told(slot, &direct.did)
        );
        if slot.parent == Some(thread) && slot.whose == Whose::Human {
            told.push_str(" It is theirs now, and reports to you no more.");
        }
        let _ = write!(
            told,
            " It stands now: {}",
            stands_told(slot, *archived, now)
        );
    }
    if did.len() > DIRECT_TOLD {
        let _ = write!(told, "\n- and {} more", did.len() - DIRECT_TOLD);
    }
    Some((told, to))
}

/// What happened in a chat that the thread is told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// Its turn ended, and waits for the human.
    Ended,
    /// It came to ask the human something: the ask of this number in its
    /// conversation (see [`asked`]), when Cox holds it.
    Asks { ask: Option<usize> },
}

/// What happened in the chat `chat`, at `at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Happened {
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
pub(super) struct Gathered {
    happened: Vec<Happened>,
    /// When the first of it happened.
    since: Option<Instant>,
}

impl Gathered {
    /// Notes `happened`, at `now`, in place of what it held of that chat;
    /// answers whether it held nothing, so that the wake is due
    /// [`GATHERS`] from now.
    pub(super) fn note(&mut self, happened: Happened, now: Instant) -> bool {
        self.happened.retain(|held| held.chat != happened.chat);
        self.happened.push(happened);
        let first = self.since.is_none();
        self.since.get_or_insert(now);
        first
    }

    /// Whether the thread is to be woken on it at `now`: it holds
    /// something, the first of it from [`GATHERS`] ago or more.
    pub(super) fn due(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now.duration_since(since) >= GATHERS)
    }

    /// What it holds, in the order it happened.
    pub(super) fn happened(&self) -> &[Happened] {
        &self.happened
    }

    /// Forgets all of it: the thread was told, or none of it holds.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Forgets what it holds of the chat `chat`: the human did something
    /// in it since, which settles it.
    pub(super) fn forget(&mut self, chat: u64) {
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
pub(super) fn happened_told(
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
            if slot.resolved.is_some() || !slot.unread || super::working(slot.state) {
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

/// Why a chat's word for the thread is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Holds {
    /// The thread opened it, and has not heard what it came to: its
    /// report is pending (see [`super::Daemon::tell_reports`]).
    Report,
    /// The thread did not open it: what happened in it was gathered, and
    /// holds still, as a wake would tell it, `told` (see
    /// [`happened_told`]).
    Happened { what: What, told: String },
}

/// A chat whose word for the thread is held until the human's talk with
/// it has settled: its slot, its project's name, if it is of one, and why.
pub(super) struct Held<'a> {
    pub slot: &'a Slot,
    pub project: Option<&'a str>,
    pub holds: Holds,
    /// When what is held happened, in milliseconds since the epoch.
    at: i64,
}

impl Held<'_> {
    /// Whether what is held is that the chat asks the human something. A
    /// chat that works on another machine asks as its slot says: its
    /// conversation here is a copy, which never does.
    fn asks(&self) -> bool {
        match &self.holds {
            Holds::Report => {
                state_of(self.slot) == State::Asking || self.slot.state == State::Asking
            }
            Holds::Happened { what, .. } => matches!(what, What::Asks { .. }),
        }
    }

    /// The chat as the thread's agent is told it is held: by its title,
    /// its number and its project, with that its turn ended or that it
    /// asks the human, and no more of what it came to.
    fn named(&self) -> String {
        let mut told = format!("- \"{}\"", self.slot.name);
        if let Some(kept) = self.slot.kept {
            let _ = write!(told, " (chat {})", kept.number());
        }
        match self.project {
            Some(project) => {
                let _ = write!(told, ", in {project}");
            }
            None => told.push_str(", in no project"),
        }
        told.push_str(if self.asks() {
            ": asks the human."
        } else {
            ": its turn ended."
        });
        told
    }
}

/// The chats whose word for the thread, which goes by the key `thread`,
/// is held, in the order it happened: read from where each is held, the
/// chats listed, `chats`, and put away, `archived`, each of `projects`,
/// and what was `gathered`, in the time of `zone`. Those the thread
/// opened whose report it has not heard, and those it did not open of
/// which what was gathered holds still (see [`happened_told`]).
pub(super) fn held<'a>(
    projects: &'a [Project],
    chats: &'a [Slot],
    archived: &'a [Slot],
    gathered: &Gathered,
    thread: u64,
    zone: &TimeZone,
) -> Vec<Held<'a>> {
    let project = |slot: &Slot| {
        projects
            .get(slot.project)
            .filter(|project| project.id.is_some())
            .map(|project| project.name.as_str())
    };
    let reports = chats.iter().chain(archived).filter_map(|slot| {
        let pending = matches!(
            slot.whose,
            Whose::Agent { parent, report: super::Report::Pending } if parent == thread
        );
        pending.then(|| Held {
            slot,
            project: project(slot),
            holds: Holds::Report,
            at: slot.active,
        })
    });
    let happened = gathered.happened().iter().filter_map(|happened| {
        let slot = chats
            .iter()
            .chain(archived)
            .find(|slot| slot.key == happened.chat)?;
        let told = happened_told(slot, project(slot), happened, zone)?;
        Some(Held {
            slot,
            project: project(slot),
            holds: Holds::Happened {
                what: happened.what,
                told,
            },
            at: happened.at.as_millisecond(),
        })
    });
    let mut held: Vec<Held<'a>> = reports.chain(happened).collect();
    held.sort_by_key(|held| held.at);
    held
}

/// The thread's queue, as the window and the phones list it, for the
/// thread that goes by the key `thread`: a row for each chat whose word
/// is held (see [`held`]), and for every other chat that asks the human
/// now, the thread's own asking left out, whether the thread was told of
/// it or not, until it is answered. Read each time from the chats listed,
/// `chats`, and put away, `archived`, each of `projects`, and from what
/// was `gathered`, in the time of `zone`, and never kept, each standing
/// as `stands` reads it (see [`super::Daemon::slot_stands`]). The chats
/// that ask come first, in the order the turns they ask in started,
/// which holds for as long as they ask, so that no row moves under the
/// human's hand as the thread is told of it; then each in the order it
/// happened.
pub(super) fn queue(
    projects: &[Project],
    chats: &[Slot],
    archived: &[Slot],
    gathered: &Gathered,
    thread: u64,
    zone: &TimeZone,
    stands: impl Fn(&Slot) -> Option<crate::agent::mcp::Waited>,
) -> Vec<wire::Queued> {
    let held = held(projects, chats, archived, gathered, thread, zone);
    let asking = chats
        .iter()
        .chain(archived)
        .filter(|slot| slot.asks && slot.key != thread)
        .filter(|slot| !held.iter().any(|held| held.slot.key == slot.key));
    let mut rows: Vec<(&Slot, Option<&str>, i64)> = held
        .iter()
        .map(|held| (held.slot, held.project, held.at))
        .chain(asking.map(|slot| {
            let project = projects
                .get(slot.project)
                .filter(|project| project.id.is_some())
                .map(|project| project.name.as_str());
            (slot, project, slot.active)
        }))
        .collect();
    rows.sort_by_key(|(slot, _, at)| (!slot.asks, if slot.asks { slot.active } else { *at }));
    rows.into_iter()
        .filter_map(|(slot, project, _)| queued(slot, project, stands(slot)))
        .collect()
}

/// The row of the thread's queue for the chat of `slot`, of the project
/// named `project`, if it is of one, which stands as `stands`, once
/// read: how a report of it reads (see
/// [`crate::chats::workflow::subagent_reported`]), what it said cut at
/// [`SAID_TOLD`], and the entry it asks with, when that is a card the
/// human answers. None for a chat that is not kept.
fn queued(
    slot: &Slot,
    project: Option<&str>,
    stands: Option<crate::agent::mcp::Waited>,
) -> Option<wire::Queued> {
    let conversation = slot.chat.as_ref().map(super::chat::Chat::conversation);
    let mut report = match stands {
        Some(stands) => crate::chats::workflow::subagent_reported(&slot.name, &stands),
        // A chat not read since coxd started: Cox holds nothing it said.
        None => entry::Report {
            name: slot.name.clone(),
            stands: entry::Stands::Ended,
            said: None,
            ci: Vec::new(),
        },
    };
    // Its slot says that it asks where Cox holds no word of what: a chat
    // not read, and one on another machine whose coxd told none.
    if slot.asks && !matches!(report.stands, entry::Stands::Asks(_)) {
        report.stands = entry::Stands::Asks("something".to_owned());
    }
    report.said = report.said.map(|said| {
        let said = said.trim();
        match said.char_indices().nth(SAID_TOLD) {
            Some((cut, _)) => format!("{}\u{2026}", said[..cut].trim_end()),
            None => said.to_owned(),
        }
    });
    let ask = conversation
        .filter(|_| slot.asks)
        .and_then(|conversation| conversation.asks_now())
        .filter(|(_, entry)| matches!(entry, Entry::Permission { .. } | Entry::Question { .. }))
        .map(|(ask, _)| ask);
    Some(wire::Queued {
        key: slot.key,
        kept: slot.kept?,
        project: project.map(str::to_owned),
        report,
        ask,
    })
}

/// What the thread's agent is told of the chats `held`, with a line of
/// the human's ([`HELD`], then each by name), and what marks them, each
/// as it happened, and by the entry it asks with, so that a chat that
/// comes to something again, or asks again, is told again; or nothing,
/// when none is held.
pub(super) fn held_told(held: &[Held<'_>]) -> Option<(String, u64)> {
    if held.is_empty() {
        return None;
    }
    let mut told = HELD.to_owned();
    let mut marked = String::new();
    for held in held {
        told.push('\n');
        told.push_str(&held.named());
        let ask = held
            .slot
            .chat
            .as_ref()
            .and_then(|chat| chat.conversation().asks_now())
            .map(|(ask, _)| ask);
        let _ = write!(
            marked,
            "{}:{}:{}:{ask:?};",
            held.slot.key,
            held.at,
            held.asks()
        );
    }
    Some((told, told_as(&marked)))
}

/// What a turn of the thread came to, as its conversation tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Came {
    /// A wake found nothing for the human: its reply ended with [`QUIET`].
    Quiet,
    /// A wake found something.
    Found,
    /// Any other turn: on a line of the human's, as one they wrote into a
    /// wake's turn, or on what Cox told it, as the report of a chat it
    /// opened.
    Reported,
}

impl Came {
    /// What the telemetry names it.
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Found => "found",
            Self::Reported => "reported",
        }
    }
}

/// What the turn that started on `opener`, in which the agent last told
/// `told`, came to.
pub(super) fn came(opener: Option<&Entry>, told: Option<&str>) -> Came {
    let Some(Entry::Wake(wake)) = opener else {
        return Came::Reported;
    };
    // One that tells of a chat that ended found that, whatever it says.
    if wake.by.may_be_quiet() && found_nothing(told) {
        Came::Quiet
    } else {
        Came::Found
    }
}

/// Whether the thread rings the human, as a phone's notification or the
/// Mac's: only as it comes to ask them something, `asks`. What a wake
/// found and what a turn reported are counted on its pill, and ring
/// nothing.
pub(super) fn rings(asks: bool) -> bool {
    asks
}

/// What there is to tell the thread's agent with a line that goes now.
pub(super) struct Brief {
    /// The projects, as they stand (see [`brief`]).
    pub projects: String,
    /// What the human did in the chats directly since a line last told
    /// it, and when the last of it was (see [`direct_told`]).
    pub direct: Option<(String, Timestamp)>,
    /// The chats whose word is held behind the human's talk with the
    /// thread, and what marks them (see [`held_told`]): with a line of
    /// the human's alone, and when some are.
    pub held: Option<(String, u64)>,
    /// What the human has before them of the window (see [`screen`]):
    /// with a line of the human's alone.
    pub screen: Option<screen::Before>,
}

/// What a line tells the thread's agent of the projects, of the wakes it
/// booked, of what the human did in the chats directly and of the
/// human's habits, and what to keep once it went (see
/// [`Standing::projects`]).
pub(super) struct Projects {
    /// What the line says of them, of each when it changed since a line
    /// last told it.
    pub says: Option<String>,
    /// What marks the projects as they stand, as [`Standing::told`] keeps
    /// it, the wakes booked, and the habits.
    mark: u64,
    booked: u64,
    /// Until when the line tells what the human did in the chats
    /// directly, when it tells any.
    heard_to: Option<Timestamp>,
    habits: u64,
    /// What marks the chats held, when the line is one that tells them.
    held: Option<u64>,
    /// What marks what the window shows, when the line is one that tells
    /// it.
    screen: Option<u64>,
}

/// A wake to send the thread's agent, and what to keep once it went.
pub(super) struct Waking {
    pub wake: Wake,
    /// What its line tells of the projects.
    pub projects: Projects,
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

    /// Whether a wake goes in at `now`: its agent takes no turn, runs
    /// nothing by itself, and asks the human nothing.
    pub(super) fn wakeable(&self, now: Instant) -> bool {
        !self.slot.at_work(now) && self.slot.state != State::Asking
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

    /// What a line that goes to its agent now tells of the projects, which
    /// stand as `brief` tells them: all of it, when it differs from what a
    /// line last told, or nothing. Every line that tells them asks here,
    /// a wake's and a report's as the human's, so that its agent is told
    /// them once as they change, whichever comes first. The wakes it booked are told
    /// the same way, in the time of `zone`: as they change, as when the
    /// human took one back, and not while it never booked one. What the
    /// human did in the chats directly since a line last told it goes
    /// with them, whether they changed or not. With a line of the
    /// human's, the chats whose word is held behind their talk are named
    /// after that, when they differ from those last named. What the
    /// window shows them goes after those, with a line of theirs too,
    /// as it changes (see [`screen`]). The human's
    /// habits are told last, as they change too, and while none holds (see
    /// [`Habits::line`]). Once its agent compacted what it holds, all of
    /// it is told again, changed or not (see
    /// [`Self::compacted_since_told`]).
    pub(super) fn projects(&self, brief: &Brief, zone: &TimeZone) -> Projects {
        self.projects_without(brief, zone, None)
    }

    /// As [`Self::projects`], with the wake `going` left out of those it
    /// booked: the one whose line this is.
    fn projects_without(&self, brief: &Brief, zone: &TimeZone, going: Option<i64>) -> Projects {
        let Brief {
            projects,
            direct,
            held,
            screen,
        } = brief;
        let lost = self.compacted_since_told();
        let mark = told_as(projects);
        let wakes: Vec<&BookedWake> = self
            .booked
            .iter()
            .filter(|wake| Some(wake.id) != going)
            .collect();
        let mut listed = booked_list(&wakes, zone);
        let booked = told_as(&listed);
        let tells_booked = !self.taken_back.is_empty()
            || ((lost || self.told_booked != Some(booked))
                && !(wakes.is_empty() && self.told_booked.is_none()));
        for taken in &self.taken_back {
            let at = Timestamp::from_millisecond(taken.at).map_or_default(|at| clock(at, zone));
            let _ = write!(
                listed,
                "\nThe human took back wake {}, which was due {at}, for: {}",
                taken.id, taken.why
            );
        }
        if !self.taken_back.is_empty() {
            listed.push_str("\nNever book again what the human took back, unless they ask for it.");
        }
        let (tells_habits, habits) = self.habits.line(lost);
        let screen = screen.as_ref().map(|before| {
            let told = before.told();
            let mark = told_as(&told);
            // While it was never told a window, nothing is told of none.
            let tells = (lost || self.told_screen != Some(mark))
                && !(*before == screen::Before::NoWindow && self.told_screen.is_none());
            (tells.then_some(told), mark)
        });
        let says: Vec<String> = [
            (lost || self.told != Some(mark))
                .then(|| format!("{PROJECTS}\n\n{}", projects.trim_end())),
            tells_booked.then_some(listed),
            direct.as_ref().map(|(told, _)| told.clone()),
            held.as_ref()
                .filter(|(_, mark)| lost || self.told_held != Some(*mark))
                .map(|(told, _)| told.clone()),
            screen.as_ref().and_then(|(told, _)| told.clone()),
            tells_habits,
        ]
        .into_iter()
        .flatten()
        .collect();
        Projects {
            says: (!says.is_empty()).then(|| says.join("\n\n")),
            mark,
            booked,
            heard_to: direct.as_ref().map(|(_, to)| *to),
            habits,
            held: held.as_ref().map(|(_, mark)| *mark),
            screen: screen.map(|(_, mark)| mark),
        }
    }

    /// Keeps what a line that went to its agent told it of the projects,
    /// of the wakes it booked, of the chats held and of the human's
    /// habits, and until when it told what the human did in the chats
    /// directly.
    pub(super) fn told(&mut self, projects: &Projects) {
        self.told = Some(projects.mark);
        if projects.held.is_some() {
            self.told_held = projects.held;
        }
        if projects.screen.is_some() {
            self.told_screen = projects.screen;
        }
        self.entries_when_told = self
            .slot
            .chat
            .as_ref()
            .map(|chat| chat.conversation().entries().len());
        self.habits.told(projects.habits);
        if let Some(to) = projects.heard_to {
            self.heard_until(to);
        }
        // While it never booked one, nothing was told: the mark of none
        // is kept only once a list was.
        if self.told_booked.is_some() || !self.booked.is_empty() || !self.taken_back.is_empty() {
            self.told_booked = Some(projects.booked);
        }
        self.taken_back.clear();
    }

    /// Its agent knows the chats held as `held` marks them, or that none
    /// is: `held_reports` answered so.
    pub(super) fn knows_held(&mut self, held: Option<u64>) {
        self.told_held = held;
    }

    /// A line of Cox's told its agent what chats held came to: the mark
    /// of those named to it as held is forgotten, so that one of them
    /// held again as it was, as when CI ends on its pull request, is
    /// named again.
    pub(super) fn told_what_was_held(&mut self) {
        self.told_held = None;
    }

    /// A line that went to its agent told it what the human did in the
    /// chats directly until `to`.
    fn heard_until(&mut self, to: Timestamp) {
        self.heard = self.heard.max(to);
    }

    /// Whether its agent compacted what it holds since a line last told
    /// it all of this, as its conversation notes. A compaction that
    /// failed is noted the same, and has it told again what it holds
    /// still.
    fn compacted_since_told(&self) -> bool {
        let (Some(entries_when_told), Some(chat)) = (self.entries_when_told, &self.slot.chat)
        else {
            return false;
        };
        chat.conversation()
            .entries()
            .iter()
            .skip(entries_when_told)
            .any(|entry| matches!(entry, Entry::Compacted(_)))
    }

    /// Its agent starts: what it was told of the projects, of the wakes
    /// it booked and of the human's habits is not held to be with it, as
    /// a session that starts anew has none of it, and one that goes on
    /// may have it from long ago.
    pub(super) fn started(&mut self) {
        self.told = None;
        self.told_booked = None;
        self.told_held = None;
        self.told_screen = None;
        self.entries_when_told = None;
        self.habits.forget();
    }

    /// Books a wake of it, once, due `when`, counted from `now`, to look
    /// at `why`, and keeps it in `store`; answers what its agent is told:
    /// the wake's number and when it is due, with the wakes booked, or
    /// why none was booked. A wake is due on a whole minute, as its
    /// time is shown, and goes on coxd's next look for those due, within
    /// a minute of it.
    pub(super) fn book(
        &mut self,
        store: &Store,
        when: &When,
        why: &str,
        now: &Zoned,
    ) -> Result<String, String> {
        let why = why.trim();
        if why.is_empty() {
            return Err("no why: say what you are to look at then".to_owned());
        }
        if why.chars().count() > WHY_MOST {
            return Err(format!(
                "what the wake is for is said in {WHY_MOST} characters at most: say what to \
                 look at and where, and keep the rest in a wiki page it names"
            ));
        }
        let zone = now.time_zone();
        if self.booked.len() >= BOOKED_MOST {
            return Err(format!(
                "{BOOKED_MOST} wakes are booked, which is the most at once: nothing was \
                 booked. Take one back with cancel_wake first, or look at both in one wake.\n\n{}",
                booked_list(&self.booked.iter().collect::<Vec<_>>(), zone)
            ));
        }
        let at = due(when, now)?;
        let wake = store
            .book_wake(at.as_millisecond(), why, now.timestamp().as_millisecond())
            .map_err(|error| format!("the wake could not be kept: {error:#}"))?;
        let booked = format!(
            "Booked wake {}, due {}; it is {} now.",
            wake.id,
            clock(at, zone),
            clock(now.timestamp(), zone)
        );
        self.booked.push(wake);
        self.booked.sort_by_key(|wake| (wake.at, wake.id));
        let listed = booked_list(&self.booked.iter().collect::<Vec<_>>(), zone);
        // Its agent has the wakes as this answer lists them.
        self.told_booked = Some(told_as(&listed));
        Ok(format!("{booked}\n\n{listed}"))
    }

    /// Forgets the wake booked as `id`, in `store` too, as it went or was
    /// taken back: it does not go again. Answers whether it was booked.
    /// Its agent is told the wakes with its next line, as they changed.
    pub(super) fn unbook(&mut self, store: &Store, id: i64) -> bool {
        let Some(at) = self.booked.iter().position(|wake| wake.id == id) else {
            return false;
        };
        if let Err(error) = store.unbook_wake(id) {
            tracing::error!("a booked wake is not forgotten: {error:#}");
            return false;
        }
        self.booked.remove(at);
        true
    }

    /// The human takes back the wake booked as `id`, in `store` too (see
    /// [`Self::unbook`]): its agent is told so with its next line, and
    /// not to book it again. Answers whether it was booked.
    pub(super) fn take_back(&mut self, store: &Store, id: i64) -> bool {
        let taken = self.booked.iter().find(|wake| wake.id == id).cloned();
        let gone = self.unbook(store, id);
        if gone {
            self.taken_back.extend(taken);
        }
        gone
    }

    /// What its agent is told as it takes back the wake booked as `id`,
    /// in the time of `zone`: the wakes booked still, or that it booked
    /// none of that number.
    pub(super) fn cancel(
        &mut self,
        store: &Store,
        id: i64,
        zone: &TimeZone,
    ) -> Result<String, String> {
        let taken = self.unbook(store, id);
        let listed = booked_list(&self.booked.iter().collect::<Vec<_>>(), zone);
        self.told_booked = Some(told_as(&listed));
        if taken {
            Ok(format!("Took back wake {id}: it does not go.\n\n{listed}"))
        } else {
            Err(format!(
                "No wake {id} is booked: it went, or was taken back, by you or the human.\n\n{listed}"
            ))
        }
    }

    /// How many wakes it booked that have not gone.
    pub(super) fn booked_wakes(&self) -> usize {
        self.booked.len()
    }

    /// The wake it booked that is due at `now`, the one due first, if
    /// one is: one whose time passed while Cox did not run is due still,
    /// and goes once.
    pub(super) fn due_wake(&self, now: Timestamp) -> Option<&BookedWake> {
        self.booked
            .first()
            .filter(|wake| wake.at <= now.as_millisecond())
    }

    /// The wake `booked`, which its agent booked, going at `now`: the
    /// line its agent is sent says when it booked the wake and for when,
    /// what for, in its own words, then what a schedule's wake says (see
    /// [`Self::wake`]), with the wakes it booked besides.
    pub(super) fn wake_booked(&self, booked: &BookedWake, now: &Zoned, brief: &Brief) -> Waking {
        let zone = now.time_zone();
        let at =
            |millis: i64| Timestamp::from_millisecond(millis).map_or_default(|at| clock(at, zone));
        let line = format!(
            "Woken by the wake you booked, at {}: you booked it at {}, for {}, to look at \
             this.\n\n{}",
            clock(now.timestamp(), zone),
            at(booked.booked),
            at(booked.at),
            booked.why
        );
        Self::waking(
            line,
            WokenBy::Booked {
                why: booked.why.clone(),
            },
            now,
            self.projects_without(brief, zone, Some(booked.id)),
        )
    }

    /// The wake by `by` whose line starts as `line`, going at `now`,
    /// which tells `projects` after it, then how a wake that finds
    /// nothing ends.
    fn waking(mut line: String, by: WokenBy, now: &Zoned, projects: Projects) -> Waking {
        if let Some(says) = &projects.says {
            line.push_str("\n\n");
            line.push_str(says);
        }
        if by.may_be_quiet() {
            let _ = write!(
                line,
                "\n\nWhen nothing of this needs the human, say in one line what you checked, \
                 then end your reply with a line of its own: {QUIET}. Otherwise tell them what \
                 you found, and end with no such line."
            );
        } else {
            line.push_str(TELL_ENDED);
        }
        Waking {
            wake: Wake {
                at: now.timestamp().as_millisecond(),
                by,
                line,
            },
            projects,
        }
    }

    /// The wake of the schedule `name`, which asks `text`, run `now`, and
    /// last `last`, if it ran: the line its agent is sent says which
    /// schedule woke it, what the schedule asks, with `{name}`, `{now}`
    /// and `{last}` filled in as in a schedule's chat, and the projects as
    /// `brief` tells them, when that differs from what a wake last told.
    pub(super) fn wake(
        &self,
        name: &str,
        text: &str,
        now: &Zoned,
        last: Option<Timestamp>,
        brief: &Brief,
    ) -> Waking {
        let at = |when: &Zoned| when.strftime("%Y-%m-%d %H:%M").to_string();
        let mut line = format!("Woken by the schedule {name}, at {}", at(now));
        match last {
            Some(last) => {
                let last = last.to_zoned(now.time_zone().clone());
                let _ = write!(line, "; it last woke you at {}.", at(&last));
            }
            None => line.push_str(", for the first time."),
        }
        line.push_str("\n\n");
        line.push_str(&crate::chats::schedule::line(text, name, now, last));
        Self::waking(
            line,
            WokenBy::Schedule {
                name: name.to_owned(),
            },
            now,
            self.projects(brief, now.time_zone()),
        )
    }

    /// The wake on what happened in the human's chats since `since`, as
    /// `told` tells it, a row for each chat (see [`happened_told`]), each
    /// `named` as the human knows it, for its ruler, of which `ended`
    /// ended a turn, going at `now`: the line its agent is
    /// sent says what to make of them ([`LOOK_OVER`]), and the chats,
    /// then what a schedule's wake says (see
    /// [`Self::wake`]). One that tells of a chat that ended does not end
    /// quietly: its agent is asked to tell the human of each that ended
    /// ([`TELL_ENDED`]), and what it says is found, whatever it says.
    pub(super) fn wake_on_chats(
        &self,
        told: &[String],
        named: Vec<String>,
        ended: usize,
        since: Timestamp,
        now: &Zoned,
        brief: &Brief,
    ) -> Waking {
        let zone = now.time_zone();
        let mut line = format!(
            "Woken by what happened in the human's chats, at {}.\n\n{LOOK_OVER}",
            clock(now.timestamp(), zone)
        );
        let _ = write!(
            line,
            "\n\nWhat happened since {}, in chats you did not open, which the human has not \
             looked at since: a chat whose turn ended is left for them to read what it came \
             to, and one that asks, for them to answer. Each by its title, as the human sees \
             it, the number read_chat takes, and its project:\n\n{}",
            clock(since, zone),
            told.join("\n")
        );
        Self::waking(
            line,
            WokenBy::Chats {
                chats: told.len(),
                ended,
                named,
            },
            now,
            self.projects(brief, zone),
        )
    }

    /// The wake on a start of coxd, going at `now`, whose line starts as
    /// `line` says (see [`self::start`]), which tells of the chats
    /// `named`, as the human knows each, that stopped with the last
    /// coxd: then what a schedule's wake says (see [`Self::wake`]).
    pub(super) fn wake_on_start(
        &self,
        line: String,
        named: Vec<String>,
        now: &Zoned,
        brief: &Brief,
    ) -> Waking {
        Self::waking(
            line,
            WokenBy::Start {
                chats: named.len(),
                named,
            },
            now,
            self.projects(brief, now.time_zone()),
        )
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

    /// Its wakes from `from` until before `to`, in milliseconds since
    /// the epoch, [`PULSE_MOST`] of it at most, counted back from `to`,
    /// for its ruler, at `now`: those that went, as `store` keeps them,
    /// read by when they woke and each with its turn alone, so that the
    /// length of the conversation costs nothing; and the times after
    /// `now` at which its schedules wake it, [`DUE_MOST`] at most.
    ///
    /// What a wake came to is read as [`came`] reads it, of its turn once
    /// it is over: the last turn is not while the thread works or asks.
    /// Its line is the chats it tells of, for a wake on chats that names
    /// them, or how what it told starts, for one that found something
    /// (see [`gist`]).
    pub(super) fn pulse(&self, store: &Store, from: i64, to: i64, now: &Zoned) -> Pulse {
        let from = from.max(to.saturating_sub(PULSE_MOST));
        let mut pulse = Pulse {
            from,
            to,
            ..Pulse::default()
        };
        let Some(chat) = self.slot.kept else {
            return pulse;
        };
        let running = !matches!(self.slot.state, State::Idle | State::Closed);
        let went = store.woke(chat, from, to).unwrap_or_else(|error| {
            tracing::error!("the wakes of the standing thread cannot be read: {error:#}");
            Vec::new()
        });
        for (entry, wake) in went {
            let (turn, over) = store.turn_after(chat, entry).unwrap_or_else(|error| {
                tracing::error!("a wake's turn cannot be read: {error:#}");
                (Vec::new(), false)
            });
            let told = told_in_turn(&turn);
            let opener = Entry::Wake(wake);
            let came = (over || !running).then(|| match came(Some(&opener), told) {
                Came::Quiet => wire::Came::Quiet,
                Came::Found | Came::Reported => wire::Came::Found,
            });
            let Entry::Wake(wake) = opener else {
                continue;
            };
            let line = wake.by.line().or_else(|| {
                (came == Some(wire::Came::Found))
                    .then(|| told.and_then(gist))
                    .flatten()
            });
            pulse.woke.push(Woke {
                at: wake.at,
                by: wake.by,
                came,
                line,
                entry,
            });
        }
        let ahead = now.timestamp().as_millisecond().max(from - 1);
        for (name, cron) in &self.schedules {
            let mut after = Timestamp::from_millisecond(ahead).unwrap_or(now.timestamp());
            while let Some(next) = cron.after(after, now.time_zone()) {
                after = next.timestamp();
                if after.as_millisecond() >= to || pulse.due.len() >= DUE_MOST {
                    break;
                }
                pulse.due.push(wire::Due {
                    at: after.as_millisecond(),
                    name: name.clone(),
                });
            }
        }
        pulse.due.sort_by_key(|due| due.at);
        pulse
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
    /// (see [`queue`]).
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

/// What coxd read of a project that does not say what it is, to tell the
/// thread's agent in its place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glance {
    /// How its README starts: its first paragraph, cut at
    /// [`README_TOLD`].
    readme: Option<String>,
    /// The subjects of its last commits, the last first.
    commits: Vec<String>,
}

/// What coxd read of the projects that do not say what they are, each by
/// its folder, and when it last set out to read each: Git and the files
/// are read apart from coxd's loop, so what is told is what was read by
/// then.
#[derive(Default)]
pub(super) struct Glances {
    read: HashMap<PathBuf, Glance>,
    asked: HashMap<PathBuf, Instant>,
}

impl Glances {
    /// The folders of those of `projects` the thread's agent is told that
    /// do not say what they are, and were not set out to be read since
    /// [`GLANCE_STANDS`] before `now`: to read now, with [`glance`], which
    /// this holds to be done.
    pub(super) fn due(&mut self, projects: &[Project], now: Instant) -> Vec<PathBuf> {
        let due: Vec<PathBuf> = told_of(projects)
            .filter(|(_, project)| says_nothing(project))
            .map(|(_, project)| &project.folder)
            .filter(|folder| {
                self.asked
                    .get(*folder)
                    .is_none_or(|asked| now.duration_since(*asked) >= GLANCE_STANDS)
            })
            .cloned()
            .collect();
        for folder in &due {
            self.asked.insert(folder.clone(), now);
        }
        due
    }

    /// Keeps `glance`, what was read of the project in `folder`.
    pub(super) fn keep(&mut self, folder: PathBuf, glance: Glance) {
        self.read.insert(folder, glance);
    }
}

/// Whether `project` does not say what it is: the human set nothing.
fn says_nothing(project: &Project) -> bool {
    project
        .about
        .as_deref()
        .is_none_or(|about| about.trim().is_empty())
}

/// Reads what the project in `folder` shows of itself: how the README of
/// its first repository starts, and that repository's last commits (see
/// [`crate::project::repositories::of`]). It reads a file and runs Git, so it is
/// run apart from coxd's loop.
pub fn glance(folder: &Path) -> Glance {
    let Some((_, repository)) = crate::project::repositories::of(folder).into_iter().next() else {
        return Glance::default();
    };
    let commits = if repository.join(".git").exists() {
        let count = format!("-{COMMITS_TOLD}");
        cox_git::git::run(&repository, &["log", &count, "--format=%s"]).map_or_else(
            |_| Vec::new(),
            |log| log.lines().map(str::to_owned).collect(),
        )
    } else {
        Vec::new()
    };
    Glance {
        readme: readme_in(&repository).as_deref().and_then(first_paragraph),
        commits,
    }
}

/// The start of the README in `folder`, [`README_READ`] of it at most, if
/// it has one: a file named `README`, in any case, with any ending.
fn readme_in(folder: &Path) -> Option<String> {
    let mut readmes: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case("readme"))
                && path.is_file()
        })
        .collect();
    readmes.sort();
    let mut start = Vec::new();
    std::fs::File::open(readmes.first()?)
        .ok()?
        .take(README_READ)
        .read_to_end(&mut start)
        .ok()?;
    Some(String::from_utf8_lossy(&start).into_owned())
}

/// The first paragraph of `readme` that says something, on one line, cut
/// at [`README_TOLD`]: headings, pictures, badges and markup are passed
/// over.
fn first_paragraph(readme: &str) -> Option<String> {
    let says = |line: &&str| {
        !(line.is_empty()
            || line.starts_with(['#', '<', '|', '`'])
            || line.starts_with("![")
            || line.starts_with("[![")
            || line.chars().all(|c| matches!(c, '=' | '-' | '*' | '_')))
    };
    let mut paragraph: Vec<&str> = Vec::new();
    let mut lines = readme.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        // A line a row of `=` or `-` underlines is a heading too.
        let heading = lines
            .peek()
            .is_some_and(|next| !next.is_empty() && next.chars().all(|c| matches!(c, '=' | '-')));
        if says(&line) && !heading {
            paragraph.push(line);
        } else if !paragraph.is_empty() {
            break;
        }
    }
    if paragraph.is_empty() {
        return None;
    }
    let paragraph = paragraph.join(" ");
    Some(match paragraph.char_indices().nth(README_TOLD) {
        Some((cut, _)) => format!("{}…", paragraph[..cut].trim_end()),
        None => paragraph,
    })
}

/// `at` as the thread's agent is told a time, by the clock of `zone`.
fn clock(at: Timestamp, zone: &TimeZone) -> String {
    at.to_zoned(zone.clone())
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

/// When a wake booked for `when` at `now` is due: on the whole minute it
/// names, or the next after it, no sooner than [`SOONEST`] and no later
/// than [`LATEST`]; or why it is not booked, with what time it is, which
/// the agent may not know.
fn due(when: &When, now: &Zoned) -> Result<Timestamp, String> {
    const MINUTE: i64 = 60_000;
    let zone = now.time_zone();
    let it_is = format!("it is {} where the human is", clock(now.timestamp(), zone));
    let at = match when {
        When::In(minutes) => i64::try_from(*minutes)
            .ok()
            .and_then(|minutes| {
                now.timestamp()
                    .checked_add(jiff::SignedDuration::from_mins(minutes))
                    .ok()
            })
            .ok_or_else(|| format!("no such time: {minutes} minutes from now"))?,
        When::At(text) => {
            let unread = || {
                format!(
                    "`at` is a time as `2026-12-03 09:00`, or `09:00` for the next time it is \
                     that time, not \"{text}\": {it_is}"
                )
            };
            // A day and a time first: a time alone is read of both.
            let civil = if let Ok(day_and_time) = text.parse::<jiff::civil::DateTime>() {
                day_and_time
            } else {
                let time = text.parse::<jiff::civil::Time>().map_err(|_| unread())?;
                // The next time the clock says so: today, or tomorrow.
                let today = now.date().to_datetime(time);
                if today > now.datetime() {
                    today
                } else {
                    today
                        .checked_add(jiff::Span::new().days(1))
                        .map_err(|_| unread())?
                }
            };
            civil
                .to_zoned(zone.clone())
                .map_err(|_| unread())?
                .timestamp()
        }
    };
    let from_now = at.duration_since(now.timestamp());
    if from_now < SOONEST {
        return Err(format!(
            "a wake is booked no sooner than {} minutes from now: {it_is}. Nothing was booked.",
            SOONEST.as_mins()
        ));
    }
    if from_now > LATEST {
        return Err(format!(
            "a wake is booked no later than {} days from now: {it_is}. Nothing was booked: \
             what is further off is for a schedule of the human's.",
            LATEST.as_hours() / 24
        ));
    }
    // Up to the whole minute, as its time is shown.
    let millis = at.as_millisecond();
    Timestamp::from_millisecond(
        millis.div_euclid(MINUTE) * MINUTE
            + if millis.rem_euclid(MINUTE) == 0 {
                0
            } else {
                MINUTE
            },
    )
    .map_err(|_| format!("no such time: {it_is}"))
}

/// The wakes the thread's agent booked, `wakes`, as it is told them, in
/// the time of `zone`: each by the number `cancel_wake` takes, when it
/// is due and what for, or that none stands.
fn booked_list(wakes: &[&BookedWake], zone: &TimeZone) -> String {
    if wakes.is_empty() {
        return "The wakes you booked: none stands now.".to_owned();
    }
    let mut told = "The wakes you booked, as they stand now, each by the number cancel_wake \
        takes:"
        .to_owned();
    for wake in wakes {
        let at = Timestamp::from_millisecond(wake.at).map_or_default(|at| clock(at, zone));
        let _ = write!(told, "\n- wake {}, due {at}: {}", wake.id, wake.why);
    }
    told
}

/// What marks `brief`, what the agent is told of the projects, to tell
/// whether it changed since a wake last told it.
pub(super) fn told_as(brief: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    brief.hash(&mut hasher);
    hasher.finish()
}

/// The projects the thread's agent is told, and opens chats in, each
/// with its place among `projects`: those the human has, neither put away
/// nor deleted, Cox's own left out.
fn told_of(projects: &[Project]) -> impl Iterator<Item = (usize, &Project)> {
    projects
        .iter()
        .enumerate()
        .filter(|(_, project)| project.id.is_some() && !project.archived && !project.deleted)
}

/// The project a chat the thread opens is of, by its place among
/// `projects`: the one it names as `named`, of those it was told (see
/// [`brief`]); or why it opens in none, with the names there are. It has
/// to name one: it is in no project a chat of its could open in.
pub(super) fn project_named(projects: &[Project], named: Option<&str>) -> Result<usize, String> {
    let told: Vec<&str> = told_of(projects)
        .map(|(_, project)| project.name.as_str())
        .collect();
    if told.is_empty() {
        return Err(
            "The human has no project yet, so there is none to open a chat in: tell them so."
                .to_owned(),
        );
    }
    let there = format!("The projects are: {}.", told.join(", "));
    let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) else {
        return Err(format!(
            "Say which project the chat opens in, by its name, as `project`. {there}"
        ));
    };
    let of_the_name: Vec<(usize, &Project)> = told_of(projects)
        .filter(|(_, project)| project.name == named)
        .collect();
    match of_the_name[..] {
        [(index, _)] => Ok(index),
        [] => Err(format!("No project is named \"{named}\". {there}")),
        _ => Err(format!(
            "{} projects are named \"{named}\", in {}: ask the human which they mean, and to \
             name them apart. {there}",
            of_the_name.len(),
            of_the_name
                .iter()
                .map(|(_, project)| project.folder.display().to_string())
                .collect::<Vec<_>>()
                .join(" and "),
        )),
    }
}

/// How the open pull request that stands as `status` is told: a draft,
/// how its checks stand together, with the names of those that failed,
/// what its reviews decided, and that it conflicts with its base; each
/// only when Cox read it.
fn pull_stands(status: &Status) -> String {
    let mut stands: Vec<String> = Vec::new();
    if status.state == PullState::Draft {
        stands.push("a draft".to_owned());
    }
    match status.checks() {
        Some(CheckState::Pending) => stands.push("CI runs".to_owned()),
        Some(CheckState::Passed) => stands.push("CI passed".to_owned()),
        Some(CheckState::Failed) => {
            let failed: Vec<&str> = status
                .checks
                .iter()
                .filter(|check| check.state == CheckState::Failed)
                .map(|check| check.name.as_str())
                .collect();
            let mut told = format!(
                "CI failed: {}",
                failed[..failed.len().min(FAILED_TOLD)].join(", ")
            );
            if failed.len() > FAILED_TOLD {
                let _ = write!(told, " and {} more", failed.len() - FAILED_TOLD);
            }
            stands.push(told);
        }
        Some(CheckState::Skipped) | None => {}
    }
    match status.review {
        Some(Review::Approved) => stands.push("approved".to_owned()),
        Some(Review::ChangesRequested) => stands.push("changes requested".to_owned()),
        Some(Review::Required) => stands.push("waits for a review".to_owned()),
        None => {}
    }
    if status.mergeable == Mergeable::Conflicting {
        stands.push("conflicts with its base".to_owned());
    }
    stands.join(", ")
}

/// All of what the chat of `slot` asks the human, while it waits on them,
/// as the thread's agent is told it under the chat's project, to relay
/// (see [`asked::told`]): nothing of a chat Cox does not follow here.
fn chat_asks(slot: &Slot) -> Option<String> {
    let (at, entry) = slot.chat.as_ref()?.conversation().asks_now()?;
    Some(format!(
        "  the chat \"{}\" (chat {}) {}",
        slot.name,
        slot.kept?.number(),
        asked::told(at, entry).replace('\n', "\n  ")
    ))
}

/// How a chat of `slot` stands at `now`, as the thread's agent is told
/// it: it asks the human, or is at work, as its turn runs or what it ran
/// in the background does; or neither.
fn chat_stands(slot: &Slot, now: Instant) -> Option<&'static str> {
    if slot.state == State::Asking {
        Some("asks the human")
    } else if slot.at_work(now) {
        Some("at work")
    } else {
        None
    }
}

/// What the thread's agent, whose chat goes by the key `thread`, is told
/// of the projects at `now`, to tell which a line is about and what goes
/// on in each: each the human has, neither put away nor deleted, Cox's
/// own left out, with its folder, what it is, or else what `glances` has
/// of it, the folder of its wiki when it has one, the open pull requests
/// Cox follows, as it last read them,
/// and its chats at work or asking the human, each by its title, which
/// is what the human sees of it and so what the agent names it by to
/// them, then the number `read_chat` takes, or that it has none of
/// either, and all of what each that asks asks ([`chat_asks`]); then the
/// chats it opened that are not marked done.
pub(super) fn brief(
    projects: &[Project],
    chats: &[Slot],
    pulls: &[ProjectPull],
    glances: &Glances,
    thread: u64,
    now: Instant,
) -> String {
    let mut told = String::new();
    for (index, project) in told_of(projects) {
        let _ = writeln!(told, "- {}, in {}", project.name, project.folder.display());
        if let Some(about) = project.about.as_deref().map(str::trim)
            && !about.is_empty()
        {
            let _ = writeln!(told, "  about: {about}");
        } else if let Some(glance) = glances.read.get(&project.folder) {
            if let Some(readme) = &glance.readme {
                let _ = writeln!(told, "  its README starts: {readme}");
            }
            if !glance.commits.is_empty() {
                let commits: Vec<String> = glance
                    .commits
                    .iter()
                    .map(|subject| format!("\"{subject}\""))
                    .collect();
                let _ = writeln!(told, "  last commits: {}", commits.join("; "));
            }
        }
        let wiki = project.folder.join(crate::kept::wiki::PROJECT_WIKI);
        if wiki.is_dir() {
            let _ = writeln!(told, "  wiki: {}", wiki.display());
        }
        let open: Vec<String> = pulls
            .iter()
            .filter(|pull| pull.project == index)
            .filter_map(|pull| {
                let status = pull.status.as_ref()?;
                matches!(status.state, PullState::Open | PullState::Draft).then(|| {
                    let mut told = format!(
                        "{}#{} \"{}\"",
                        pull.pull.repo, pull.pull.number, status.title
                    );
                    let stands = pull_stands(status);
                    if !stands.is_empty() {
                        let _ = write!(told, " ({stands})");
                    }
                    told
                })
            })
            .collect();
        let from = open.len().saturating_sub(PULLS_TOLD);
        let _ = writeln!(
            told,
            "  open pull requests: {}",
            if open.is_empty() {
                "none that Cox follows".to_owned()
            } else {
                open[from..].join("; ")
            }
        );
        let busy: Vec<(String, Option<String>)> = chats
            .iter()
            .filter(|slot| slot.project == index && slot.resolved.is_none())
            .filter_map(|slot| {
                let stands = chat_stands(slot, now)?;
                Some((
                    format!("\"{}\" (chat {}, {stands})", slot.name, slot.kept?.number()),
                    chat_asks(slot),
                ))
            })
            .collect();
        let from = busy.len().saturating_sub(BUSY_TOLD);
        let (busy, asks): (Vec<String>, Vec<Option<String>>) = busy.into_iter().skip(from).unzip();
        let _ = writeln!(
            told,
            "  chats at work or asking: {}",
            if busy.is_empty() {
                "none".to_owned()
            } else {
                busy.join("; ")
            }
        );
        for asks in asks.into_iter().flatten() {
            let _ = writeln!(told, "{asks}");
        }
    }
    if told.is_empty() {
        told.push_str("The human has no project yet.\n");
    }
    let opened: Vec<String> = chats
        .iter()
        .filter(|slot| slot.parent == Some(thread) && slot.resolved.is_none())
        .filter_map(|slot| {
            Some(format!(
                "- \"{}\", in {} (chat {}, {})\n",
                slot.name,
                projects.get(slot.project)?.name,
                slot.kept?,
                chat_stands(slot, now).unwrap_or("not at work"),
            ))
        })
        .collect();
    if !opened.is_empty() {
        told.push_str("Chats you opened, not marked done:\n");
        told.extend(opened);
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_happens_in_the_chats_is_gathered_from_the_first_and_of_each_chat_the_last() {
        let happened = |chat, what| Happened {
            chat,
            what,
            at: Timestamp::UNIX_EPOCH,
        };
        let start = Instant::now();
        let mut gathered = Gathered::default();
        assert!(!gathered.due(start + GATHERS));

        assert!(gathered.note(happened(1, What::Asks { ask: Some(2) }), start));
        assert!(!gathered.note(happened(2, What::Ended), start + GATHERS / 2));
        assert!(!gathered.note(happened(1, What::Ended), start + GATHERS / 2));
        assert!(!gathered.due(start + GATHERS / 2));
        // Due from the first, though more came since.
        assert!(gathered.due(start + GATHERS));
        let held: Vec<(u64, What)> = gathered
            .happened()
            .iter()
            .map(|happened| (happened.chat, happened.what))
            .collect();
        assert_eq!(held, [(2, What::Ended), (1, What::Ended)]);

        gathered.clear();
        assert!(!gathered.due(start + GATHERS));
        assert!(gathered.note(happened(1, What::Ended), start));

        // What the human settled is forgotten, and with the last of it
        // when the first was.
        assert!(!gathered.note(happened(2, What::Ended), start));
        gathered.forget(1);
        assert!(gathered.due(start + GATHERS));
        gathered.forget(2);
        assert!(!gathered.due(start + GATHERS));
        assert!(gathered.note(happened(1, What::Ended), start));
    }

    #[test]
    fn the_talk_has_settled_once_it_rested_since_it_last_moved_and_while_there_was_none() {
        let start = Instant::now();
        let mut talk = Talk::default();
        assert!(talk.settled(start), "no talk holds nothing back");

        talk.moved(start);
        assert!(!talk.settled(start));
        assert!(!talk.settled(start + SETTLES / 2));
        assert!(talk.settled(start + SETTLES));

        // Each move counts anew, and none moves it back.
        talk.moved(start + SETTLES / 2);
        talk.moved(start);
        assert!(!talk.settled(start + SETTLES));
        assert!(talk.settled(start + SETTLES / 2 + SETTLES));
    }

    #[test]
    fn the_human_s_line_and_answer_to_the_thread_move_the_talk_and_nothing_to_another_chat() {
        let line = |key, text: &str| ToDaemon::Submit {
            key,
            text: text.to_owned(),
            attached: Vec::new(),
            step: None,
        };
        assert!(talks(&line(7, "hello"), 7));
        assert!(!talks(&line(7, "  "), 7), "an empty line says nothing");
        assert!(!talks(&line(8, "hello"), 7));
        assert!(talks(&ToDaemon::Choose { key: 7, index: 0 }, 7));
        assert!(!talks(&ToDaemon::Choose { key: 8, index: 0 }, 7));
        let answer = |key| ToDaemon::AnswerQuestion {
            key,
            answer: entry::QuestionAnswer::Declined,
        };
        assert!(talks(&answer(7), 7));
        assert!(!talks(&answer(8), 7));
        assert!(!talks(&ToDaemon::Stop { key: 7 }, 7));
        assert!(!talks(&ToDaemon::Float { open: true }, 7));
    }

    #[test]
    fn the_chats_held_are_told_under_no_word_the_fake_agent_takes_for_a_cue() {
        // As [`STANCE`], it is in the thread's prompts in the window's
        // tests.
        for cue in ["wait", "questions", "permission"] {
            assert!(
                !HELD
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.to_lowercase().starts_with(cue)),
                "{cue}: {HELD}"
            );
        }
        assert!(HELD.contains("read it with held_reports"), "{HELD}");
        assert!(!HELD.contains("  "), "{HELD}");
    }

    #[test]
    fn only_the_end_of_a_turn_the_human_s_line_started_moves_the_talk() {
        assert!(turn_talks(Some(&Entry::Human("hello".to_owned()))));
        assert!(!turn_talks(Some(&wake())));
        let reports = Entry::Reports(entry::Reports {
            of: Vec::new(),
            line: "The subagent ended its turn.".to_owned(),
        });
        assert!(!turn_talks(Some(&reports)));
        assert!(!turn_talks(None));
    }

    #[test]
    fn the_stance_has_chats_named_to_the_human_by_title_and_holds_no_turn() {
        assert!(
            STANCE.contains("name each chat to them by its title"),
            "{STANCE}"
        );
        // The window tests' fake agent holds a turn whose prompt has a
        // word that starts with `wait`, and asks the human on one that
        // starts with `questions` or `permission`.
        for cue in ["wait", "questions", "permission"] {
            assert!(
                !STANCE
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.to_lowercase().starts_with(cue)),
                "{cue}: {STANCE}"
            );
        }
        // It books a wake to follow up, not to poll.
        assert!(
            STANCE.contains("book a wake of your own with wake_me")
                && STANCE.contains("Book none to poll"),
            "{STANCE}"
        );
        // It shows the human the chat their line went to.
        assert!(
            STANCE.contains("show them that chat in their window with show_chat"),
            "{STANCE}"
        );
        // An answer it passes on is the human's.
        assert!(
            STANCE.contains("Every answer you pass on comes from the human's own words"),
            "{STANCE}"
        );
    }

    #[test]
    fn the_thread_is_told_to_link_each_chat_it_names_as_the_link_is_read() {
        let chat: cox_core::store::ChatId = serde_json::from_str("12").unwrap();
        let form = format!("`[title]({})`", chat.link().replace("12", "<number>"));
        // The stance is told as a session starts, the projects' head to
        // one that goes on too.
        for told in [STANCE, PROJECTS] {
            assert!(told.contains(&form), "{form}: {told}");
            // The window tests' fake agent echoes both and takes these
            // words of a prompt for cues.
            for cue in [
                "wait",
                "slow",
                "background",
                "compacts",
                "questions",
                "permission",
            ] {
                assert!(
                    !told
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word.to_lowercase().starts_with(cue)),
                    "{cue}: {told}"
                );
            }
        }
    }

    #[test]
    fn what_is_done_to_a_piece_of_work_is_not_done_to_the_thread() {
        let refused = |key: u64| {
            [
                ToDaemon::Shown {
                    key: Some(key),
                    project: 0,
                },
                ToDaemon::Archive {
                    key,
                    archived: true,
                },
                ToDaemon::Resolve {
                    key,
                    resolved: true,
                },
                ToDaemon::SaveToWiki { key },
            ]
        };

        for message in refused(7) {
            assert!(!takes(&message, 7), "{message:?}");
        }
        for message in refused(8) {
            assert!(takes(&message, 7), "of another chat: {message:?}");
        }
    }

    #[test]
    fn what_one_does_in_a_conversation_is_done_in_the_thread() {
        let taken = [
            ToDaemon::Watch { key: 7 },
            ToDaemon::Submit {
                key: 7,
                text: "hello".to_owned(),
                attached: Vec::new(),
                step: None,
            },
            ToDaemon::Stop { key: 7 },
            ToDaemon::Shown {
                key: None,
                project: 0,
            },
            ToDaemon::Float { open: true },
            ToDaemon::Unbook { wake: 1 },
            ToDaemon::Pulse { from: 0, to: 1 },
            ToDaemon::Habit(wire::HabitEdit::Remove { habit: 1 }),
        ];

        for message in taken {
            assert!(takes(&message, 7), "{message:?}");
        }
    }

    #[test]
    fn a_booked_wake_is_due_on_a_whole_minute_no_sooner_than_two_and_no_later_than_thirty_days() {
        let now: Zoned = "2026-12-01T09:00:40[UTC]".parse().unwrap();
        let due_at = |when: When| {
            due(&when, &now).map(|at| {
                at.to_zoned(TimeZone::UTC)
                    .strftime("%m/%d %H:%M:%S")
                    .to_string()
            })
        };
        let at = |text: &str| When::At(text.to_owned());

        // Up to the whole minute, as its time is shown.
        assert_eq!(due_at(When::In(2)).as_deref(), Ok("12/01 09:03:00"));
        assert_eq!(due_at(When::In(120)).as_deref(), Ok("12/01 11:01:00"));
        assert_eq!(due_at(at("09:30")).as_deref(), Ok("12/01 09:30:00"));
        assert_eq!(due_at(at("09:00")).as_deref(), Ok("12/02 09:00:00"));
        assert_eq!(
            due_at(at("2026-12-03 09:00")).as_deref(),
            Ok("12/03 09:00:00")
        );
        assert_eq!(
            due_at(at("2026-12-03T09:00:00")).as_deref(),
            Ok("12/03 09:00:00")
        );
        assert_eq!(
            due_at(When::In(30 * 24 * 60)).as_deref(),
            Ok("12/31 09:01:00")
        );

        for refused in [
            When::In(0),
            When::In(1),
            When::In(30 * 24 * 60 + 1),
            When::In(u64::MAX),
            at("09:02"),
            at("2026-11-30 09:00"),
            at("2027-02-01 09:00"),
            at("in two hours"),
        ] {
            let why = due_at(refused.clone()).unwrap_err();
            assert!(
                why.contains("2026-12-01 09:00") || why.starts_with("no such time"),
                "{refused:?} is refused with what time it is: {why}"
            );
        }
    }

    fn wake() -> Entry {
        Entry::Wake(Wake {
            at: 0,
            by: WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        })
    }

    #[test]
    fn a_wake_whose_reply_ends_with_the_quiet_line_found_nothing() {
        let wake = wake();
        let quiet = [
            "Checked 2 pull requests.\nNOTHING TO TELL",
            "Checked 2 pull requests.\n\nNOTHING TO TELL\n\n",
            "nothing to tell",
            "Checked.\n**NOTHING TO TELL**",
            "Checked.\n`NOTHING TO TELL`.",
        ];
        for told in quiet {
            assert_eq!(came(Some(&wake), Some(told)), Came::Quiet, "{told:?}");
        }

        let found = [
            "CI failed on #540.",
            "NOTHING TO TELL\nBut CI failed on #540.",
            "There is NOTHING TO TELL about #540",
        ];
        for told in found {
            assert_eq!(came(Some(&wake), Some(told)), Came::Found, "{told:?}");
        }
        assert_eq!(came(Some(&wake), None), Came::Found, "it told nothing");
    }

    #[test]
    fn a_turn_no_wake_started_is_reported_whatever_it_ends_with() {
        let quiet = Some("NOTHING TO TELL");

        assert_eq!(
            came(Some(&Entry::Human("anything?".to_owned())), quiet),
            Came::Reported
        );
        assert_eq!(
            came(Some(&Entry::Cox("A report.".to_owned())), quiet),
            Came::Reported
        );
        assert_eq!(came(None, quiet), Came::Reported);
    }

    #[test]
    fn only_asking_the_human_rings() {
        assert!(rings(true));
        assert!(!rings(false));
    }

    fn project(id: Option<i64>, name: &str) -> Project {
        Project {
            id: id.map(|id| serde_json::from_value(serde_json::json!(id)).unwrap()),
            name: name.to_owned(),
            folder: PathBuf::from("/projects").join(format!("{name}-{}", id.unwrap_or(0))),
            opened: 0,
            archived: false,
            about: None,
            deleted: false,
            last: None,
        }
    }

    /// An open pull request of the project at `project`, numbered
    /// `number`, whose checks stand as `checks` says, each by its name.
    fn pull(project: usize, number: u64, checks: &[(&str, CheckState)]) -> ProjectPull {
        ProjectPull {
            pull: crate::project::github::Pull {
                repo: "tea/shop".to_owned(),
                number,
            },
            project,
            status: Some(Status {
                title: format!("Pull {number}"),
                state: PullState::Open,
                head: "abc".to_owned(),
                checks: checks
                    .iter()
                    .map(|&(name, state)| crate::project::github::Check {
                        name: name.to_owned(),
                        state,
                        link: None,
                        ended: None,
                    })
                    .collect(),
                times: crate::project::github::Times::default(),
                review: None,
                mergeable: Mergeable::Unknown,
                size: None,
            }),
            author: None,
        }
    }

    #[test]
    fn the_projects_are_told_with_how_each_pull_request_stands_and_what_they_have_none_of() {
        let projects = [
            project(None, "Cox"),
            project(Some(1), "shop"),
            project(Some(2), "notes"),
        ];
        let with = |mut pull: ProjectPull, change: fn(&mut Status)| {
            change(pull.status.as_mut().unwrap());
            pull
        };
        let failed = [
            ("build", CheckState::Passed),
            ("test", CheckState::Failed),
            ("lint", CheckState::Failed),
            ("docs", CheckState::Failed),
            ("e2e", CheckState::Failed),
        ];
        let pulls = [
            with(pull(1, 7, &[("test", CheckState::Pending)]), |status| {
                status.state = PullState::Draft;
            }),
            with(pull(1, 8, &[("test", CheckState::Passed)]), |status| {
                status.review = Some(Review::Required);
            }),
            with(pull(1, 9, &failed), |status| {
                status.review = Some(Review::ChangesRequested);
                status.mergeable = Mergeable::Conflicting;
            }),
            // Cox read nothing of its checks or its reviews: it tells none.
            pull(1, 10, &[]),
            with(pull(1, 11, &[]), |status| status.state = PullState::Merged),
            // One it did not read yet is not known to be open.
            ProjectPull {
                status: None,
                ..pull(1, 12, &[])
            },
        ];

        let told = brief(
            &projects,
            &[],
            &pulls,
            &Glances::default(),
            7,
            Instant::now(),
        );

        assert_eq!(
            told,
            "- shop, in /projects/shop-1\n  \
             open pull requests: tea/shop#7 \"Pull 7\" (a draft, CI runs); \
             tea/shop#8 \"Pull 8\" (CI passed, waits for a review); \
             tea/shop#9 \"Pull 9\" (CI failed: test, lint, docs and 1 more, changes requested, \
             conflicts with its base); \
             tea/shop#10 \"Pull 10\"\n  \
             chats at work or asking: none\n\
             - notes, in /projects/notes-2\n  \
             open pull requests: none that Cox follows\n  \
             chats at work or asking: none\n"
        );
        assert_eq!(
            brief(
                &projects[..1],
                &[],
                &[],
                &Glances::default(),
                7,
                Instant::now()
            ),
            "The human has no project yet.\n"
        );
    }

    #[test]
    fn a_project_that_does_not_say_what_it_is_is_told_by_its_readme_and_last_commits() {
        use crate::testing::{TempDir, git};

        let home = TempDir::new();
        let folder = home.join("shop");
        let repository = folder.join(crate::settings::DIRECTORIES).join("app");
        std::fs::create_dir_all(&repository).unwrap();
        let long = "It takes orders. ".repeat(30);
        std::fs::write(
            repository.join("README.md"),
            format!(
                "# Shop\n\n[![CI](https://ci/badge.svg)](https://ci)\n\n<img src=\"logo.png\">\n\n\
                 A shop that\nsells tea.\n{long}\n\n## Install\n\nRun it.\n"
            ),
        )
        .unwrap();
        let run = |args: &[&str]| {
            let ran = git(&repository).args(args).output().unwrap();
            assert!(ran.status.success(), "{args:?}");
        };
        run(&["init", "--quiet"]);
        for subject in ["one", "two", "three", "four"] {
            run(&["commit", "--quiet", "--allow-empty", "-m", subject]);
        }
        let projects = [
            project(None, "Cox"),
            Project {
                folder: folder.clone(),
                ..project(Some(1), "shop")
            },
            Project {
                folder: folder.clone(),
                about: Some("The human said.".to_owned()),
                ..project(Some(2), "said")
            },
        ];
        let mut glances = Glances::default();
        let now = Instant::now();

        // Only the one that says nothing is read, and once while what was
        // read stands.
        assert_eq!(glances.due(&projects, now), std::slice::from_ref(&folder));
        assert_eq!(
            glances.due(&projects, now + Duration::from_secs(59)),
            Vec::<PathBuf>::new()
        );

        let before = brief(&projects, &[], &[], &glances, 7, now);
        assert!(before.starts_with("- shop, in "), "{before}");
        assert!(!before.contains("README"), "nothing is read yet: {before}");

        let read = glance(&folder);
        let start = format!("A shop that sells tea. {long}");
        let cut: String = start.chars().take(README_TOLD).collect();
        assert_eq!(
            read,
            Glance {
                readme: Some(format!("{}…", cut.trim_end())),
                commits: ["four", "three", "two"].map(str::to_owned).to_vec(),
            }
        );
        glances.keep(folder.clone(), read);
        let told = brief(&projects, &[], &[], &glances, 7, now);
        assert!(
            told.contains(&format!(
                "- shop, in {}\n  its README starts: {}…\n  last commits: \"four\"; \
                 \"three\"; \"two\"\n",
                folder.display(),
                cut.trim_end()
            )),
            "{told}"
        );
        assert!(
            told.contains("  about: The human said.\n  open pull requests"),
            "what the human set stands alone: {told}"
        );
        assert_eq!(
            glances.due(&projects, now + GLANCE_STANDS),
            [folder],
            "it is read again once that passed"
        );

        // A folder with neither tells neither.
        assert_eq!(glance(&home.join("nowhere")), Glance::default());
        assert_eq!(
            first_paragraph("# Title\n\nTitle 2\n=======\n\n![logo](a.png)\n"),
            None
        );
    }

    /// What there is to tell of the projects that stand as `projects`,
    /// when the human did nothing in the chats directly.
    fn told(projects: &str) -> Brief {
        Brief {
            projects: projects.to_owned(),
            direct: None,
            held: None,
            screen: None,
        }
    }

    /// A chat's slot, going by `key`, named `name`, of the project at
    /// `project`, which the human did nothing in.
    fn slot(key: u64, name: &str, project: usize) -> Slot {
        let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
        let mut slot = Standing::read(
            kept,
            key,
            None,
            Unseen::default(),
            Vec::new(),
            Habits::default(),
        )
        .slot;
        slot.name = name.to_owned();
        slot.project = project;
        slot.state = State::Idle;
        slot
    }

    #[test]
    fn what_the_human_does_in_a_chat_directly_is_told_from_how_the_chat_stood() {
        let idle = slot(1, "Cart", 1);
        let busy = Slot {
            state: State::Busy,
            ..slot(2, "Tea", 1)
        };
        let done = Slot {
            resolved: Some(cox_core::store::Resolved {
                at: 0,
                by: cox_core::store::ResolvedBy::Human,
            }),
            ..slot(3, "Old", 1)
        };
        let put_away = slot(4, "Away", 1);
        let thread = slot(7, NAME, 0);
        let did = |message: ToDaemon| {
            directly(&message, Some(7), |key| {
                [&idle, &busy, &done, &put_away, &thread]
                    .into_iter()
                    .find(|slot| slot.key == key)
                    .map(|slot| (slot, slot.key == 4))
            })
        };
        let says = |key: u64, text: &str| ToDaemon::Submit {
            key,
            text: text.to_owned(),
            attached: Vec::new(),
            step: None,
        };
        let resolve = |key, resolved| ToDaemon::Resolve { key, resolved };
        let archive = |key, archived| ToDaemon::Archive { key, archived };

        let wrote = |said: &str| Did::Wrote {
            said: said.to_owned(),
        };
        assert_eq!(
            did(says(1, " fix\nthe cart ")),
            Some((1, wrote("fix the cart")))
        );
        let long = "a".repeat(WROTE_TOLD + 1);
        assert_eq!(
            did(says(1, &long)),
            Some((1, wrote(&format!("{}\u{2026}", "a".repeat(WROTE_TOLD)))))
        );
        assert_eq!(did(says(1, " \n")), None);
        assert_eq!(did(ToDaemon::Stop { key: 2 }), Some((2, Did::Stopped)));
        assert_eq!(did(ToDaemon::Stop { key: 1 }), None);
        assert_eq!(did(resolve(1, true)), Some((1, Did::Resolved)));
        assert_eq!(did(resolve(3, true)), None);
        assert_eq!(did(resolve(3, false)), Some((3, Did::Reopened)));
        assert_eq!(did(resolve(1, false)), None);
        assert_eq!(did(archive(1, true)), Some((1, Did::Archived)));
        assert_eq!(did(archive(4, true)), None);
        assert_eq!(did(archive(4, false)), Some((4, Did::BroughtBack)));
        assert_eq!(did(archive(1, false)), None);
        // Nothing is asked where no conversation was read.
        assert_eq!(did(ToDaemon::Choose { key: 2, index: 0 }), None);
        // What is done to the thread, to a chat that is gone, or to none.
        assert_eq!(did(says(7, "hello")), None);
        assert_eq!(did(ToDaemon::Stop { key: 7 }), None);
        assert_eq!(did(says(9, "hello")), None);
        for message in [
            ToDaemon::Watch { key: 1 },
            ToDaemon::Shown {
                key: Some(1),
                project: 1,
            },
            ToDaemon::Rename {
                key: 1,
                name: "Carts".to_owned(),
            },
            ToDaemon::SaveToWiki { key: 1 },
            ToDaemon::Float { open: true },
            ToDaemon::NewProject(wire::Draft::default()),
        ] {
            assert_eq!(did(message.clone()), None, "{message:?}");
        }
    }

    #[test]
    fn what_the_human_did_directly_is_told_the_last_first_since_a_line_last_told_it() {
        let projects = [project(None, "Cox"), project(Some(1), "shop")];
        let at = |second: i64| Timestamp::from_second(1_800_000_000 + second).unwrap();
        let did = |key: u64, name: &str, project: usize, second: i64, did: Did| Slot {
            direct: Some(Direct {
                at: at(second),
                did,
            }),
            ..slot(key, name, project)
        };
        let chats = vec![
            did(1, "Cart", 1, 60, Did::Stopped),
            did(
                2,
                "Tea",
                1,
                180,
                Did::Wrote {
                    said: "more tea".to_owned(),
                },
            ),
            slot(3, "Untouched", 1),
            Slot {
                parent: Some(7),
                ..did(4, "Look", 0, 120, Did::Reopened)
            },
            // The thread's own is never told.
            did(7, NAME, 0, 240, Did::Stopped),
        ];
        let archived = [did(5, "Old", 1, 30, Did::Archived)];
        let told = |heard: i64| {
            direct_told(
                &projects,
                &chats,
                &archived,
                7,
                at(heard),
                &TimeZone::UTC,
                Instant::now(),
            )
        };

        let (all, to) = told(0).unwrap();
        assert_eq!(to, at(180));
        let clock = |second: i64| {
            at(second)
                .to_zoned(TimeZone::UTC)
                .strftime("%H:%M")
                .to_string()
        };
        assert_eq!(
            all,
            format!(
                "{DIRECT}\n\
                 - \"Tea\" (chat 1), in shop, at {}: the human wrote it a line, which starts: \
                 \"more tea\". It stands now: not at work\n\
                 - \"Look\" (chat 1), in no project, at {}: the human reopened it. It is theirs \
                 now, and reports to you no more. It stands now: not at work\n\
                 - \"Cart\" (chat 1), in shop, at {}: the human stopped it. It stands now: not \
                 at work\n\
                 - \"Old\" (chat 1), in shop, at {}: the human archived it. It stands now: \
                 archived",
                clock(180),
                clock(120),
                clock(60),
                clock(30)
            )
        );
        // Only what they did since.
        let (since, to) = told(60).unwrap();
        assert_eq!(to, at(180));
        assert_eq!(since.matches("\n- ").count(), 2, "{since}");
        assert_eq!(told(180), None);

        // The most at once, and how many it leaves out.
        let many: Vec<Slot> = (0..10_u32)
            .map(|chat| {
                did(
                    10 + u64::from(chat),
                    &format!("Chat {chat}"),
                    1,
                    60 + i64::from(chat),
                    Did::Stopped,
                )
            })
            .collect();
        let (most, to) = direct_told(
            &projects,
            &many,
            &[],
            7,
            at(0),
            &TimeZone::UTC,
            Instant::now(),
        )
        .unwrap();
        assert_eq!(to, at(69));
        let rows: Vec<&str> = most.lines().filter(|row| row.starts_with("- ")).collect();
        assert_eq!(rows.len(), DIRECT_TOLD + 1);
        assert!(rows[0].starts_with("- \"Chat 9\""), "{most}");
        assert!(rows[DIRECT_TOLD - 1].starts_with("- \"Chat 2\""), "{most}");
        assert_eq!(rows[DIRECT_TOLD], "- and 2 more");
    }

    #[test]
    fn what_the_human_did_directly_is_told_under_no_word_the_fake_agent_takes_for_a_cue() {
        for cue in ["wait", "questions", "permission"] {
            assert!(
                !DIRECT
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.to_lowercase().starts_with(cue)),
                "{cue}: {DIRECT}"
            );
        }
    }

    #[test]
    fn a_line_tells_what_the_human_did_directly_once_it_went_whether_the_projects_changed_or_not() {
        let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
        let mut thread = Standing::read(
            kept,
            7,
            None,
            Unseen::default(),
            Vec::new(),
            Habits::default(),
        );
        thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
        let heard = thread.heard();
        let later = heard + jiff::SignedDuration::from_secs(60);
        let with = Brief {
            direct: Some(("They stopped a chat.".to_owned(), later)),
            ..told("- shop\n")
        };

        let line = thread.projects(&with, &TimeZone::UTC);
        assert_eq!(line.says.as_deref(), Some("They stopped a chat."));
        // A line that did not go told nothing.
        assert_eq!(thread.heard(), heard);
        thread.told(&line);
        assert_eq!(thread.heard(), later);
        // An agent that starts is told the projects again, and not what
        // the human did, which it was told once.
        thread.started();
        assert_eq!(thread.heard(), later);
        // A line that tells none of it leaves it there.
        thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
        assert_eq!(thread.heard(), later);
    }

    #[test]
    fn a_line_tells_the_projects_when_they_differ_from_what_a_line_last_told() {
        let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
        let mut thread = Standing::read(
            kept,
            7,
            None,
            Unseen::default(),
            Vec::new(),
            Habits::default(),
        );

        let first = thread.projects(&told("- shop\n"), &TimeZone::UTC);
        assert!(
            first
                .says
                .as_deref()
                .is_some_and(|says| says.starts_with(&format!("{PROJECTS}\n\n- shop\n\n"))),
            "nothing was told yet"
        );
        // A line that did not go told nothing.
        assert!(
            thread
                .projects(&told("- shop\n"), &TimeZone::UTC)
                .says
                .is_some()
        );
        thread.told(&first);
        assert_eq!(
            thread.projects(&told("- shop\n"), &TimeZone::UTC).says,
            None
        );
        assert!(
            thread
                .projects(&told("- shop\n- notes\n"), &TimeZone::UTC)
                .says
                .is_some()
        );
        // An agent that starts has none of it.
        thread.started();
        assert!(
            thread
                .projects(&told("- shop\n"), &TimeZone::UTC)
                .says
                .is_some()
        );
    }

    #[test]
    fn a_line_of_the_human_s_tells_what_the_window_shows_when_it_differs() {
        let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
        let mut thread = Standing::read(
            kept,
            7,
            None,
            Unseen::default(),
            Vec::new(),
            Habits::default(),
        );
        thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
        let shows = |chat: Option<&str>| {
            screen::Before::Screen(Box::new(screen::Screen {
                project: Some("shop".to_owned()),
                chat: chat.map(|title| (title.to_owned(), 12)),
                float: true,
                over: None,
                folder: PathBuf::from("/projects/shop"),
                tabs: 0,
                tab: None,
            }))
        };
        let gone = screen::Before::NoWindow;
        let with = |screen: Option<screen::Before>| Brief {
            screen,
            ..told("- shop\n")
        };
        let says = |thread: &Standing, brief: &Brief| thread.projects(brief, &TimeZone::UTC).says;

        // A line that is not the human's tells nothing of it, and while
        // no window was ever told, nothing is told of none.
        assert_eq!(says(&thread, &with(None)), None);
        assert_eq!(says(&thread, &with(Some(gone.clone()))), None);
        thread.told(&thread.projects(&with(Some(gone.clone())), &TimeZone::UTC));

        let chat = with(Some(shows(Some("Fix the cart"))));
        let first = thread.projects(&chat, &TimeZone::UTC);
        assert_eq!(first.says, Some(shows(Some("Fix the cart")).told()));
        // A line that did not go told nothing.
        assert!(says(&thread, &chat).is_some());
        thread.told(&first);
        assert_eq!(says(&thread, &chat), None);
        // A line of Cox's between leaves what was told as it was.
        thread.told(&thread.projects(&with(None), &TimeZone::UTC));
        assert_eq!(says(&thread, &chat), None);

        assert!(says(&thread, &with(Some(shows(None)))).is_some());
        assert_eq!(
            says(&thread, &with(Some(gone.clone()))),
            Some(screen::NO_WINDOW.to_owned()),
            "the window it was told went"
        );
        // An agent that starts has none of it.
        thread.started();
        assert!(says(&thread, &chat).is_some_and(|says| says.contains(screen::SCREEN)));
    }

    #[test]
    fn a_chat_opens_in_the_one_project_told_that_has_the_name() {
        let projects = [
            project(None, "Cox"),
            project(Some(1), "shop"),
            Project {
                archived: true,
                ..project(Some(2), "put-away")
            },
            project(Some(3), "twin"),
            project(Some(4), "twin"),
            Project {
                deleted: true,
                ..project(Some(5), "gone")
            },
        ];
        let there = "The projects are: shop, twin, twin.";

        assert_eq!(project_named(&projects, Some("shop")), Ok(1));
        assert_eq!(project_named(&projects, Some(" shop ")), Ok(1));
        assert_eq!(
            project_named(&projects, None),
            Err(format!(
                "Say which project the chat opens in, by its name, as `project`. {there}"
            ))
        );
        for unknown in ["tea", "Cox", "put-away", "gone", "Shop"] {
            assert_eq!(
                project_named(&projects, Some(unknown)),
                Err(format!("No project is named \"{unknown}\". {there}"))
            );
        }
        assert_eq!(
            project_named(&projects, Some("twin")),
            Err(format!(
                "2 projects are named \"twin\", in /projects/twin-3 and /projects/twin-4: ask \
                 the human which they mean, and to name them apart. {there}"
            ))
        );
        assert_eq!(
            project_named(&projects[..1], Some("shop")),
            Err(
                "The human has no project yet, so there is none to open a chat in: tell them so."
                    .to_owned()
            )
        );
    }

    #[test]
    fn its_setup_allows_reading_and_asks_of_the_rest() {
        use crate::agent::setup::{Asked, Decision};
        use cox_acp::ToolKind;

        let policy = setup().policy;
        let asked = |kind| Asked {
            title: "anything",
            kind: Some(kind),
            locations: &[],
            tool: None,
        };

        assert_eq!(policy.decide(asked(ToolKind::Read)), Some(Decision::Allow));
        assert_eq!(
            policy.decide(asked(ToolKind::Search)),
            Some(Decision::Allow)
        );
        assert_eq!(policy.decide(asked(ToolKind::Edit)), None);
        assert_eq!(policy.decide(asked(ToolKind::Execute)), None);
    }
}
