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
//! - how its agent is set up ([`setup`]) and what it is told ([`STANCE`],
//!   [`brief`]). Which of Cox's tools it gets is its seat's (see
//!   [`crate::agent::setup::Seat::Standing`]);
//! - which project a chat it opens is of ([`project_named`]): the one it
//!   names, of those it was told, since it is in none itself;
//! - how a schedule wakes it ([`Standing::wake`]): with a line of the
//!   schedule's, when it neither works nor asks;
//! - what a turn of it came to ([`came`]): a wake that found nothing is
//!   quiet, and raises nothing; any other turn is counted until the human
//!   looks ([`Standing::ended`], [`Standing::pill`]);
//! - what rings the human ([`rings`]): only its asking them something.

use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};
use std::path::PathBuf;
use std::time::Instant;

use cox_core::entry::{Entry, Wake, WokenBy};
use cox_core::store::{KeptChat, Store, TurnEnd, Unseen};
use jiff::{Timestamp, Zoned};

use super::wire::{ChatRow, Pill, ProjectPull, StandingRow, ToDaemon};
use super::{Behind, Project, Slot, Whose, pulls, working};
use crate::agent::setup::{Policy, Setup};
use crate::chat::conversation::State;
use crate::github::PullState;

/// What the thread goes by until the human names it otherwise.
pub const NAME: &str = "Cox";

/// The line a wake's reply ends with when it found nothing for the human.
/// A wake's line asks for it, and [`came`] reads it: nothing else knows it.
pub(super) const QUIET: &str = "NOTHING TO TELL";

/// What the thread's agent does with no human to ask, as a policy reads
/// it: it reads, searches and fetches, and asks before anything else.
const ALLOWS: &[&str] = &["read:*", "search:*", "think:*", "fetch:*"];

/// How many of a project's open pull requests the agent is told, at most,
/// the last seen.
const PULLS_TOLD: usize = 10;

/// How many of a project's chats at work or asking the agent is told, at
/// most, the last the list shows.
const BUSY_TOLD: usize = 10;

/// What the thread's agent is told it is, after the instructions every
/// chat's agent gets, which name tools it does not have.
pub(super) const STANCE: &str = "You are the human's standing thread: one conversation that \
    does not end and belongs to no project. The human talks to you here without choosing a \
    project or a chat. Work out which project each line is about from the projects below, and \
    say which you took it to be of when that was a guess. Answer what you can from here: you \
    work in the folder the projects are under, and read their folders and wikis without \
    asking. You do not change a project's files yourself: when the human asks for work in a \
    project, open a chat there with agent, naming the project as `project`, and tell the \
    human which project you chose and the title the chat goes by in that project's list. \
    Give it what the human asked, in their words, and what you found out; it is told its \
    project's instructions itself. It asks the human in its own chat for what it may not do \
    alone. Cox tells you its report once it ends its turn: tell the human what came of it, in \
    short. When you cannot tell which project a line is about, ask, naming the projects it \
    could be and why, before you open a chat. Of Cox's own tools you have only those that run \
    and read chats, the wikis and what research kept: none that shows on a stage, none that \
    proposes a project, its name or what it is. Write to the human as short written reports, \
    key and value rows where they fit, in the language they write in.";

/// The standing thread in coxd.
pub(super) struct Standing {
    /// Its conversation and how it stands, as a chat's slot holds them.
    /// Always of no project, with no parent, the human's, not done, with
    /// no goal, set up as [`setup`] says.
    slot: Slot,
    /// What its agent was last told of the projects in a wake's line, as
    /// [`told_as`] marks it: a wake tells it again when it differs. Not
    /// kept, so the first wake after coxd starts tells it again.
    told: Option<u64>,
    /// How many of its turns ended with something for the human since
    /// they last looked, and what the store keeps of it, which is written
    /// only when it differs.
    unseen: Unseen,
    kept_unseen: Unseen,
    /// Whether the window's float of it is open: what ends while it is,
    /// in a window that is there, the human sees as it ends.
    float_open: bool,
    /// When a schedule wakes it next, if one does.
    next: Option<Timestamp>,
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

/// What the turn that started on `opener`, in which the agent last told
/// `told`, came to.
pub(super) fn came(opener: Option<&Entry>, told: Option<&str>) -> Came {
    let Some(Entry::Wake(_)) = opener else {
        return Came::Reported;
    };
    let last = told.and_then(|told| {
        told.lines()
            .map(|line| line.trim_matches(|c: char| !c.is_alphanumeric()))
            .rfind(|line| !line.is_empty())
    });
    if last.is_some_and(|last| last.eq_ignore_ascii_case(QUIET)) {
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

/// A wake to send the thread's agent, and what to keep once it went.
pub(super) struct Waking {
    pub wake: Wake,
    /// What its line tells of the projects, as [`Standing::told`] keeps it.
    told: u64,
}

impl Standing {
    /// The thread whose conversation is kept as `kept`, going by `key` in
    /// this run, closed, its last turn cut off as `cut_off` says. What is
    /// kept of how the chat is set up is not read: its setup is
    /// [`setup`]'s, the same whenever it is read. `unseen` of its turns
    /// ended with something for the human since they last looked, as the
    /// store keeps it.
    pub(super) fn read(kept: KeptChat, key: u64, cut_off: Option<TurnEnd>, unseen: Unseen) -> Self {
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
                goal: None,
                parent: None,
                whose: Whose::Human,
                kept_report: None,
                setup: Some(setup()),
                folder: None,
                ending: None,
                pulls: pulls::Pulls::default(),
                spent: super::spent_kept(kept.spent.as_deref()),
                resolved: None,
                active: kept.active,
                cut_off,
                chat: None,
            },
            told: None,
            unseen,
            kept_unseen: unseen,
            float_open: false,
            next: None,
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

    /// Whether a wake goes in at `now`: its agent takes no turn, runs
    /// nothing by itself, and asks the human nothing.
    pub(super) fn wakeable(&self, now: Instant) -> bool {
        !self.slot.at_work(now) && self.slot.state != State::Asking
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
        brief: &str,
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
        line.push_str(&crate::schedule::line(text, name, now, last));
        let told = told_as(brief);
        if self.told != Some(told) {
            line.push_str("\n\nThe projects, as they stand now:\n");
            line.push_str(brief.trim_end());
        }
        let _ = write!(
            line,
            "\n\nWhen nothing of this needs the human, say in one line what you checked, then \
             end your reply with a line of its own: {QUIET}. Otherwise tell them what you \
             found, and end with no such line."
        );
        Waking {
            wake: Wake {
                at: now.timestamp().as_millisecond(),
                by: WokenBy::Schedule {
                    name: name.to_owned(),
                },
                line,
            },
            told,
        }
    }

    /// Keeps what the wake `went`, whose line went to the agent, told it
    /// of the projects.
    pub(super) fn told(&mut self, went: &Waking) {
        self.told = Some(went.told);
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

    /// A schedule wakes it next at `next`, if one does.
    pub(super) fn plan(&mut self, next: Option<Timestamp>) {
        self.next = next;
    }

    /// How its pill shows it, in the order of what matters to the human:
    /// it asks, before what ended unseen, before it works, before it
    /// sleeps until its next wake.
    fn pill(&self, now: Instant) -> Pill {
        if self.slot.state == State::Asking {
            Pill::Asks
        } else if !self.unseen.is_none() {
            Pill::Unseen(self.unseen)
        } else if self.slot.at_work(now) {
            Pill::Works
        } else {
            Pill::Sleeps {
                next: self.next.map(Timestamp::as_millisecond),
            }
        }
    }

    /// How the window and the phones are told of it: what `row`, its
    /// slot's as a chat's, has of it, working in `cwd`.
    pub(super) fn row(&self, row: ChatRow, cwd: PathBuf) -> Option<StandingRow> {
        Some(StandingRow {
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
        })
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
        | ToDaemon::Stop { .. }
        | ToDaemon::AnswerKeep { .. }
        | ToDaemon::Set { .. }
        | ToDaemon::SwitchAgent { .. }
        | ToDaemon::Rename { .. }
        | ToDaemon::Float { .. }
        // What is done to no chat.
        | ToDaemon::Open { .. }
        | ToDaemon::NewProject
        | ToDaemon::NewProjectAside
        | ToDaemon::NewChat { .. }
        | ToDaemon::StageOf { .. }
        | ToDaemon::Tabs { .. }
        | ToDaemon::Ran { .. }
        | ToDaemon::Seen { .. }
        | ToDaemon::Prepared { .. }
        | ToDaemon::Home { .. }
        | ToDaemon::UnpairPhones
        | ToDaemon::RenameProject { .. }
        | ToDaemon::SetAbout { .. }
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
        | ToDaemon::Merge { key }
        | ToDaemon::SetGoal { key, .. }
        | ToDaemon::AnswerProposal { key, .. }
        | ToDaemon::ChangeProposal { key, .. }
        | ToDaemon::StartSketch { key, .. }
        | ToDaemon::EndSketch { key, .. }
        | ToDaemon::SaveToWiki { key } => *key != standing,
    }
}

/// What marks `brief`, what the agent is told of the projects, to tell
/// whether it changed since a wake last told it.
fn told_as(brief: &str) -> u64 {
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

/// What the thread's agent, whose chat goes by the key `thread`, is told
/// of the projects, to tell which a line is about: each the human has,
/// neither put away nor deleted, Cox's own left out, with its folder,
/// what it is, the folder of its wiki when it has one, its open pull
/// requests and its chats at work or asking the human; then the chats it
/// opened that are not marked done, by the numbers `read_chat` takes.
pub(super) fn brief(
    projects: &[Project],
    chats: &[Slot],
    pulls: &[ProjectPull],
    thread: u64,
) -> String {
    let mut told = String::new();
    for (index, project) in told_of(projects) {
        let _ = writeln!(told, "- {}, in {}", project.name, project.folder.display());
        if let Some(about) = project.about.as_deref().map(str::trim)
            && !about.is_empty()
        {
            let _ = writeln!(told, "  about: {about}");
        }
        let wiki = project.folder.join(crate::wiki::PROJECT_WIKI);
        if wiki.is_dir() {
            let _ = writeln!(told, "  wiki: {}", wiki.display());
        }
        let open: Vec<String> = pulls
            .iter()
            .filter(|pull| pull.project == index)
            .filter_map(|pull| {
                let status = pull.status.as_ref()?;
                matches!(status.state, PullState::Open | PullState::Draft).then(|| {
                    format!(
                        "{}#{} \"{}\"",
                        pull.pull.repo, pull.pull.number, status.title
                    )
                })
            })
            .collect();
        if !open.is_empty() {
            let from = open.len().saturating_sub(PULLS_TOLD);
            let _ = writeln!(told, "  open pull requests: {}", open[from..].join("; "));
        }
        let busy: Vec<String> = chats
            .iter()
            .filter(|slot| slot.project == index && slot.resolved.is_none())
            .filter_map(|slot| {
                let stands = match slot.state {
                    State::Asking => "asks the human",
                    state if working(state) => "at work",
                    _ => return None,
                };
                Some(format!("\"{}\" ({stands})", slot.name))
            })
            .collect();
        if !busy.is_empty() {
            let from = busy.len().saturating_sub(BUSY_TOLD);
            let _ = writeln!(told, "  chats: {}", busy[from..].join("; "));
        }
    }
    if told.is_empty() {
        told.push_str("The human has no project yet.\n");
    }
    let opened: Vec<String> = chats
        .iter()
        .filter(|slot| slot.parent == Some(thread) && slot.resolved.is_none())
        .filter_map(|slot| {
            let stands = match slot.state {
                State::Asking => "asks the human",
                state if working(state) => "at work",
                _ => "not at work",
            };
            Some(format!(
                "- chat {}, in {}: \"{}\" ({stands})\n",
                slot.kept?,
                projects.get(slot.project)?.name,
                slot.name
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
                ToDaemon::Merge { key },
                ToDaemon::SetGoal { key, goal: None },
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
        ];

        for message in taken {
            assert!(takes(&message, 7), "{message:?}");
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
