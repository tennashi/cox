//! The chats this coxd keeps a copy of, as their home, while the coxd of
//! another machine runs them (see [`crate::daemon::peers::machines`]): a subagent an
//! agent ran with `agent`'s `machine`.
//!
//! A copy has a slot as any chat has, under the chat that opened it, and
//! a [`Chat`] read from what the store keeps of it, which never starts an
//! agent here: only [`cox_core::store::Store::keep_synced`] writes its
//! entries, as the coxd that runs it sends them. How it stands there, as
//! that coxd said last, is its [`Mirror`]: what the reports, the agents
//! that wait for it and the human read in place of its conversation's
//! state. What is done to it here, as the human's line, the parent's
//! next line, a stop or its end, is owed it as an [`Order`], kept until
//! the coxd there took it, and shows once the copy catches up.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use cox_core::entry::Entry;
use cox_core::peer::{Answered, Ask, Handle, Order, Phase, Seq, Speaker, Spec, Stands, Work};
use cox_core::store::{Away, KeptAway, Named, Seen};
use tokio::sync::oneshot;

use super::super::measured::stock::Asked;
use super::super::{Behind, Daemon, NAME_LENGTH, Reopens, Slot, State, Whose};
use crate::agent::mcp::OpenedChat;
use crate::agent::setup::{Setup, StageUse, Withheld};
use crate::chats::chat::handover::Line;
use crate::daemon::peers::machines::{Fetched, MachineSaid, Machines, NotDone};
use crate::daemon::wire::ToDaemon;
use crate::project::worktrees;

/// How long home waits to fetch a branch again whose fetch failed, at
/// first; each wait after is twice the one before, up to
/// [`LAST_REFETCH`].
const FIRST_REFETCH: Duration = Duration::from_mins(1);
const LAST_REFETCH: Duration = Duration::from_mins(30);

/// How long an agent waits for a chat on another machine, at work as last
/// heard of, while Cox cannot reach that machine, before it is told so,
/// rather than held until the machine is back.
const GRACE: Duration = Duration::from_secs(10);

/// How a chat that runs on another machine stands, as its home keeps it.
/// How it stood as the daemon last looked is its slot's state, with
/// [`Self::turns`], both kept with the report its opener is owed.
pub(in crate::daemon) struct Mirror {
    away: Away,
    machine: String,
    work: Option<Work>,
    /// Where the repository of its worktree's directory is there.
    repository: Option<PathBuf>,
    /// How it stands there, as last heard in this run.
    stands: Option<Stands>,
    /// How many of its turns had ended there as the daemon last looked.
    turns: u64,
    /// The commit of its branch fetched last, at first the one it started
    /// from, and how many commits that is past it.
    fetched: Option<String>,
    past: u64,
    /// The commit whose fetch failed, with why: what its report says,
    /// while it is fetched again, each wait longer, `refetch` the next.
    unfetched: Option<(String, String)>,
    refetch: Duration,
    /// Whether a fetch of its branch runs.
    fetching: bool,
    /// What came back of its work, as its report says.
    back: Option<String>,
    /// The last line or opening owed it, which sets it to work once taken.
    awaited: Seq,
    /// What is kept of how it stood and of its report, to keep only what
    /// changed.
    kept: (Option<&'static str>, Seen),
}

impl Mirror {
    /// The copy `kept`, its opener owed `report`, as the store keeps it.
    fn of(kept: &KeptAway, report: Option<&'static str>) -> Self {
        Self {
            away: kept.chat,
            machine: kept.machine.clone(),
            work: kept.work.clone(),
            repository: kept.repository.clone(),
            stands: None,
            turns: kept.seen.turns,
            fetched: kept.fetched.clone(),
            past: kept.past,
            unfetched: None,
            refetch: FIRST_REFETCH,
            fetching: false,
            back: kept.seen.back.clone(),
            awaited: kept.awaited,
            kept: (report, kept.seen.clone()),
        }
    }

    /// How it stands, as the daemon reviews it, having stood as `last`:
    /// at work while a line owed it is not taken, or its branch is not
    /// fetched; as its coxd said otherwise, at work for a state this Cox
    /// does not know; and, until its coxd said in this run, as it stood.
    pub(in crate::daemon) fn state(&self, last: State) -> State {
        let Some(stands) = &self.stands else {
            return if self.awaited > Seq::default() {
                State::Busy
            } else {
                last
            };
        };
        if stands.taken < self.awaited || self.fetch_due() {
            return State::Busy;
        }
        match stands.state {
            Phase::Idle => State::Idle,
            Phase::Asking => State::Asking,
            Phase::Stopping => State::Stopping,
            Phase::Checking => State::Checking,
            Phase::Closed => State::Closed,
            Phase::Busy | Phase::Unknown => State::Busy,
        }
    }

    /// How it stood as the daemon last looked, `last`, or at work when a
    /// turn ended there since, so that a turn that started and ended
    /// while this Cox did not look is reported.
    pub(super) fn was(&self, last: State) -> State {
        if self
            .stands
            .as_ref()
            .is_some_and(|stands| stands.turns_ended > self.turns)
        {
            State::Busy
        } else {
            last
        }
    }

    /// How it stood, having stood as `last` as the daemon last looked (see
    /// [`Self::was`]), and how it stands now (see [`Self::state`]), taken
    /// as how it stood from now on.
    pub(in crate::daemon) fn reviewed(&mut self, last: State) -> (State, State) {
        let (was, now) = (self.was(last), self.state(last));
        self.looked(now);
        (was, now)
    }

    /// Takes how it stands, `now`, as how it stood once the daemon looked,
    /// with what came back of its work once it is not at work.
    fn looked(&mut self, now: State) {
        let Some(stands) = &self.stands else {
            return;
        };
        self.turns = stands.turns_ended;
        if !super::super::at_work(now) {
            self.back = self.says_back();
        }
    }

    /// What came back of its work, as its report says: its branch as
    /// fetched, or why not, and what is left uncommitted there; nothing
    /// for one that works in no worktree.
    fn says_back(&self) -> Option<String> {
        let uncommitted = self.stands.as_ref().map_or(0, |stands| stands.uncommitted);
        let machine = &self.machine;
        let left = match uncommitted {
            0 => format!("nothing is left uncommitted on `{machine}`"),
            1 => format!("1 file is left uncommitted on `{machine}`"),
            count => format!("{count} files are left uncommitted on `{machine}`"),
        };
        let Some(work) = &self.work else {
            return None;
        };
        let from = short(&work.from);
        let commit = self
            .stands
            .as_ref()
            .and_then(|stands| stands.commit.as_ref());
        Some(match (&self.unfetched, &self.fetched) {
            (Some((failed, why)), _) if commit == Some(failed) => {
                format!("Its branch could not be fetched from `{machine}`: {why}; {left}.")
            }
            (_, Some(fetched)) if self.past > 0 => {
                let commits = if self.past == 1 { "commit" } else { "commits" };
                format!(
                    "Fetched `{}` at `{}`, {} {commits} past `{from}`; {left}.",
                    crate::daemon::peers::machines::fetched_as(machine, &work.branch),
                    short(fetched),
                    self.past
                )
            }
            _ => format!(
                "No commits came back: `{}` is at `{from}`, where it started; {left}.",
                work.branch
            ),
        })
    }

    /// How it stood and what its opener is owed, `report`, as they are
    /// kept, if that changed since they were last kept.
    fn to_keep(&self, stood: State, report: Option<&'static str>) -> Option<Seen> {
        let seen = Seen {
            stood: Some(word(stood).to_owned()),
            turns: self.turns,
            back: self.back.clone(),
        };
        (self.kept != (report, seen.clone())).then_some(seen)
    }

    /// Whether its branch moved past what was fetched of it, but to a
    /// commit whose fetch failed, which is fetched again apart from it.
    fn fetch_due(&self) -> bool {
        self.to_fetch()
            .is_some_and(|commit| Some(commit) != self.unfetched.as_ref().map(|(commit, _)| commit))
    }

    /// The commit its branch moved to past what was fetched of it.
    fn to_fetch(&self) -> Option<&String> {
        let commit = self
            .stands
            .as_ref()
            .and_then(|stands| stands.commit.as_ref())?;
        (self.work.is_some() && self.repository.is_some() && Some(commit) != self.fetched.as_ref())
            .then_some(commit)
    }
}

/// The word a state is kept as, for a copy.
const fn word(state: State) -> &'static str {
    match state {
        State::Idle => "idle",
        State::Busy => "busy",
        State::Asking => "asking",
        State::Stopping => "stopping",
        State::Checking => "checking",
        State::Closed => "closed",
    }
}

/// The state kept as `word`, for a copy: at work for none, as before Cox
/// looked, or for one this Cox does not know.
fn stood(word: Option<&str>) -> State {
    match word {
        Some("idle") => State::Idle,
        Some("asking") => State::Asking,
        Some("stopping") => State::Stopping,
        Some("checking") => State::Checking,
        Some("closed") => State::Closed,
        _ => State::Busy,
    }
}

/// A chat an agent asked to run on another machine, as it waits for the
/// machine to be ready.
pub(in crate::daemon) struct Opening {
    /// The chat whose agent asked.
    parent: u64,
    project: usize,
    name: String,
    setup: Setup,
    withheld: Withheld,
    pub(in crate::daemon) spec: Spec,
    /// The agent it is to talk to, as `spec` names it by its id, by the
    /// name the human knows it by.
    agent: Option<String>,
    machine: String,
}

/// What the daemon hears of a chat it opens on another machine, as that
/// goes on apart from it.
pub(in crate::daemon) enum AwaySaid {
    /// The machine is ready for `opening`, with where its repository is
    /// there, or cannot take it, with why.
    Ready {
        opening: Box<Opening>,
        ready: Result<PathBuf, String>,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
    /// How the opening of the copy `key` went (see [`Opened`]).
    Told {
        key: u64,
        told: Opened,
        opened: OpenedChat,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
    /// The branch of the copy `key`, whose fetch failed, is to be fetched
    /// again.
    Refetch { key: u64 },
    /// The agents that wait for the copy `key` have waited a while.
    Waited { key: u64 },
}

/// How the opening of a chat on another machine went, as far as home can
/// tell.
pub(in crate::daemon) enum Opened {
    /// The machine took it.
    Taken,
    /// It went, but the answer did not come back, or this Cox reaches no
    /// machine: it stays owed, and goes once the machine is reached, as
    /// the machine takes it once: why.
    Owed(String),
    /// The machine answered that it cannot open it: why.
    Refused(String),
    /// It did not reach the machine, which so did not open it: why.
    NotSent(String),
}

/// Where an order owed a chat that runs on another machine is.
pub(in crate::daemon) enum Owed {
    /// Sent to the machine, which is up.
    Sent,
    /// Kept until Cox reaches the machine again, as it cannot now: why.
    Waits(String),
}

/// What a chat an agent asked to run on another machine is to be.
pub(in crate::daemon) struct OpenAway {
    pub text: String,
    pub title: Option<String>,
    pub setup: Setup,
    /// The agent it talks to, as the agent that asked named it, if it
    /// named one.
    pub agent: Option<String>,
    pub model: Option<String>,
    pub machine: String,
    pub worktree: worktrees::Asked,
}

/// The first `NAME_LENGTH` characters of `text`'s first line.
fn named_after(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(NAME_LENGTH)
        .collect()
}

impl Daemon {
    /// The machines that run chats for this coxd, reading the settings
    /// again, or why there are none.
    fn reaching(&self) -> Result<Rc<Machines>, String> {
        let machines = self
            .machines
            .clone()
            .ok_or("this Cox reaches no other machine")?;
        machines.relist(crate::settings::Saved::read().machines);
        Ok(machines)
    }

    /// Reads the copies kept, by the chats listed of them.
    pub(in crate::daemon) fn read_mirrors(&mut self) {
        let kept = match self.store.away() {
            Ok(kept) => kept,
            Err(error) => {
                tracing::error!("the chats away cannot be read: {error:#}");
                return;
            }
        };
        for copy in kept {
            let slot = self
                .chats
                .iter_mut()
                .chain(&mut self.archived)
                .find(|slot| slot.kept == Some(copy.chat.chat()));
            if let Some(slot) = slot {
                slot.state = stood(copy.seen.stood.as_deref());
                let report = slot.whose.report().map(super::super::Report::word);
                self.mirrors.insert(slot.key, Mirror::of(&copy, report));
            }
        }
    }

    /// Keeps how each copy stood as the daemon last looked, with the
    /// report its opener is owed, where either changed, in one write.
    pub(in crate::daemon) fn keep_mirrors(&mut self) {
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            let Some(mirror) = self.mirrors.get_mut(&slot.key) else {
                continue;
            };
            let report = slot.whose.report();
            let word = report.map(super::super::Report::word);
            let Some(seen) = mirror.to_keep(slot.state, word) else {
                continue;
            };
            match self.store.keep_seen(mirror.away, word, &seen) {
                Ok(()) => {
                    slot.kept_report = report;
                    mirror.kept = (word, seen);
                }
                Err(error) => tracing::error!("how a chat away stood is not kept: {error:#}"),
            }
        }
    }

    /// The key of the slot of the copy `away`.
    fn key_of(&self, away: Away) -> Option<u64> {
        self.mirrors
            .iter()
            .find(|(_, mirror)| mirror.away == away)
            .map(|(&key, _)| key)
    }

    /// How the copy `key` stands, as the agent that waits for it hears:
    /// as its chat says, asking what its coxd says it asks, with what came
    /// back of its branch.
    pub(in crate::daemon) fn mirror_stands(
        &self,
        key: u64,
        stands: &mut crate::agent::mcp::Waited,
    ) {
        let Some(mirror) = self.mirrors.get(&key) else {
            return;
        };
        stands.back.clone_from(&mirror.back);
        let asks = self
            .slot(key)
            .is_some_and(|slot| slot.state == State::Asking);
        if asks && stands.asking.is_none() {
            stands.asking = mirror
                .stands
                .as_ref()
                .and_then(|there| there.asking.clone());
        }
    }

    /// Opens, under the chat `key`, a chat that runs on another machine as
    /// `asked` says, and answers on `answer` how it goes by, once the
    /// machine is ready for it; or why not, at once when the machine
    /// cannot be reached, with nothing kept.
    pub(in crate::daemon) fn open_away(
        &mut self,
        key: u64,
        asked: OpenAway,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    ) {
        match self.ready_away(key, asked) {
            Ok((opening, machines)) => {
                let said = self.away_said.clone();
                let home = worktrees::directory_of(
                    &self.projects[opening.project].folder,
                    &opening.spec.work.directory,
                );
                tokio::task::spawn_local(async move {
                    let (machine, spec) = (&opening.machine, &opening.spec);
                    let ready = machines
                        .ready(machine, &spec.project, &spec.work, &home)
                        .await;
                    let _ = said.send(AwaySaid::Ready {
                        opening: Box::new(opening),
                        ready,
                        answer,
                    });
                });
            }
            Err(why) => {
                self.subagent_asked(key, Asked::AWAY, None);
                answer.send(Err(why)).ok();
            }
        }
    }

    /// What the chat `asked` opens under the chat `key` is to be, and the
    /// machines, or why it cannot open.
    pub(in crate::daemon) fn ready_away(
        &self,
        key: u64,
        asked: OpenAway,
    ) -> Result<(Opening, Rc<Machines>), String> {
        let machines = self.reaching()?;
        let agent = self.subagent_agent(asked.agent.as_deref())?;
        let Some(listed) = machines.machine(&asked.machine) else {
            return Err(format!(
                "the settings list no machine named `{}`",
                asked.machine
            ));
        };
        let slot = self.slot(key).ok_or("the chat is gone")?;
        if slot.project == 0 {
            return Err(
                "this chat is in no project, so it has no directories to make a worktree of"
                    .to_owned(),
            );
        }
        let (mut setup, withheld) = asked.setup.opened_by(slot.setup.as_ref());
        setup.stage = StageUse::Look;
        let folder = &self.projects[slot.project].folder;
        let (home, from) = worktrees::start_of(folder, &asked.worktree)?;
        let branch = asked
            .worktree
            .branch
            .as_deref()
            .map(str::trim)
            .filter(|branch| !branch.is_empty())
            .ok_or("give `worktree` a `branch`, the one its commits come back on")?;
        cox_git::git::run(&home, &["check-ref-format", "--branch", branch])
            .map_err(|_| format!("`{branch}` is not a name Git takes for a branch"))?;
        let project = folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or("the project's folder has no name")?;
        let name = asked
            .title
            .as_deref()
            .map_or_else(|| named_after(&asked.text), named_after);
        let spec = Spec {
            project,
            title: name.clone(),
            first_line: asked.text,
            opened_by: slot.name.clone(),
            context: setup.context.clone(),
            tools: setup.tools.clone(),
            allow: setup.policy.allow.clone(),
            reject: setup.policy.reject.clone(),
            model: asked.model,
            agent: agent.as_ref().map(|agent| agent.id.clone()),
            work: Work {
                directory: asked.worktree.directory.clone(),
                branch: branch.to_owned(),
                from,
            },
            permissions: listed.permissions,
        };
        let opening = Opening {
            parent: key,
            project: slot.project,
            name,
            setup,
            withheld,
            spec,
            agent: agent.map(|agent| agent.name),
            machine: asked.machine,
        };
        Ok((opening, machines))
    }

    /// Keeps the chat `opening` is, once its machine is ready, with its
    /// opening owed it, in one write, and has the machine open it: answers
    /// the agent that asked how it goes by, or why it did not open.
    pub(super) fn opened_away(
        &mut self,
        opening: Opening,
        ready: Result<PathBuf, String>,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    ) {
        let Opening {
            parent,
            project,
            name,
            setup,
            withheld,
            spec,
            agent,
            machine,
        } = opening;
        let repository = match ready {
            Ok(repository) => repository,
            Err(why) => {
                self.subagent_asked(parent, Asked::AWAY, None);
                answer
                    .send(Err(format!(
                        "`{machine}` cannot take the subagent: {why}. Nothing was opened: run \
                         it here, leaving out `machine`, or tell the human."
                    )))
                    .ok();
                return;
            }
        };
        let Some(parent_kept) = self.slot(parent).and_then(|slot| slot.kept) else {
            answer.send(Err("the chat is gone".to_owned())).ok();
            return;
        };
        let open = Order::Open(Box::new(spec.clone()));
        let kept = self
            .store
            .add_chat_away(
                parent_kept,
                self.projects[project].id,
                &name,
                Some(&setup.to_json()),
                spec.agent.as_deref(),
                &machine,
                std::slice::from_ref(&open),
            )
            .and_then(|away| {
                self.store.keep_repository(away, &repository)?;
                Ok(away)
            });
        let away = match kept {
            Ok(away) => away,
            Err(error) => {
                answer
                    .send(Err(format!("the chat is not kept: {error:#}")))
                    .ok();
                return;
            }
        };
        let key = self.add_mirror(parent, project, away, &name, setup);
        let report = self
            .slot(key)
            .and_then(|slot| slot.whose.report())
            .map(super::super::Report::word);
        let mirror = Mirror::of(
            &KeptAway {
                chat: away,
                cursor: cox_core::store::Rev::default(),
                machine: machine.clone(),
                done: false,
                work: Some(spec.work.clone()),
                repository: Some(repository),
                seen: Seen::default(),
                fetched: Some(spec.work.from.clone()),
                past: 0,
                owes: true,
                awaited: Seq::OPEN,
                closing: false,
            },
            report,
        );
        self.mirrors.insert(key, mirror);
        let opened = OpenedChat {
            number: away.chat().number(),
            name,
            withheld,
            agent,
        };
        self.tell_opening(key, machine, away, open, opened, answer);
    }

    /// Has the machine `machine` open the copy `away`, its slot `key`, as
    /// `open` says, and answers the agent that opened it once it did, as
    /// [`Self::told_away`] does.
    fn tell_opening(
        &self,
        key: u64,
        machine: String,
        away: Away,
        open: Order,
        opened: OpenedChat,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    ) {
        let Ok(machines) = self.reaching() else {
            let _ = self.away_said.send(AwaySaid::Told {
                key,
                told: Opened::Owed("this Cox reaches no other machine".to_owned()),
                opened,
                answer,
            });
            return;
        };
        let handle = Handle {
            home: super::guests::this_coxd().install,
            chat: away.chat().number(),
        };
        let said = self.away_said.clone();
        let store = Rc::clone(&self.store);
        tokio::task::spawn_local(async move {
            let tell = Ask::Tell {
                handle,
                orders: vec![(Seq::OPEN, open)],
            };
            let told = match machines.ask(&machine, tell).await {
                Ok(Answered::Told { taken }) => {
                    if let Err(error) = store.took(away, taken) {
                        tracing::error!("the opening taken is owed still: {error:#}");
                    }
                    machines.deliver(&machine);
                    if let Err(why) = machines.follow(&machine, away).await {
                        tracing::warn!("a chat opened away is not followed yet: {why}");
                    }
                    Opened::Taken
                }
                Ok(answer) => Opened::Refused(format!("it answered {answer:?}")),
                Err(NotDone::Refused(why)) => Opened::Refused(why),
                Err(NotDone::Unanswered(why)) => Opened::Owed(why),
                Err(NotDone::NotSent(why)) => Opened::NotSent(why),
            };
            let _ = said.send(AwaySaid::Told {
                key,
                told,
                opened,
                answer,
            });
        });
    }

    /// Answers the agent that opened the copy `key` how its opening went,
    /// `told`: taken, or owed still, as it may have been taken; refused,
    /// which marks the copy done and owes it nothing more; or not sent, as
    /// the machine could not be reached, which keeps nothing of it.
    pub(in crate::daemon) fn told_away(
        &mut self,
        key: u64,
        told: Opened,
        opened: OpenedChat,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    ) {
        let asker = self.slot(key).and_then(|slot| slot.parent).unwrap_or(key);
        let went = matches!(told, Opened::Taken | Opened::Owed(_));
        self.subagent_asked(asker, Asked::AWAY, went.then_some(opened.number));
        match told {
            Opened::Taken => {
                answer.send(Ok(opened)).ok();
            }
            Opened::Owed(why) => {
                tracing::warn!(chat = key, "the opening of a chat away waits: {why}");
                answer.send(Ok(opened)).ok();
            }
            Opened::NotSent(why) => {
                let machine = self.forget_away(key).unwrap_or_default();
                answer
                    .send(Err(format!(
                        "`{machine}` cannot take the subagent: {why}. Nothing was opened: run \
                         it here, leaving out `machine`, or tell the human."
                    )))
                    .ok();
            }
            Opened::Refused(why) => {
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    if let Err(error) = self.store.owe_nothing(mirror.away) {
                        tracing::error!("a chat not opened is owed its opening still: {error:#}");
                    }
                    mirror.awaited = Seq::default();
                }
                self.resolve(key, cox_core::store::ResolvedBy::Agent);
                answer
                    .send(Err(format!(
                        "the machine did not open the subagent: {why}. Its chat is marked done."
                    )))
                    .ok();
            }
        }
    }

    /// Adds the slot of the copy `away`, named `name`, under the chat
    /// `parent`, in the project at `project`, set up as `setup` says, and
    /// answers its key. Its chat is read from what is kept, and starts no
    /// agent here.
    fn add_mirror(
        &mut self,
        parent: u64,
        project: usize,
        away: Away,
        name: &str,
        setup: Setup,
    ) -> u64 {
        let key = self.next_key();
        self.add(Slot {
            key,
            project,
            kept: Some(away.chat()),
            name: name.to_owned(),
            named: Named::FirstLine,
            titled: None,
            state: State::Busy,
            unread: false,
            plan_changes: 0,
            asks: false,
            behind: Behind::Untold,
            parent: Some(parent),
            whose: Whose::opened(Some(parent)),
            kept_report: None,
            shows: false,
            setup: Some(setup),
            folder: None,
            pulls: super::super::pulls::Pulls::default(),
            spent: None,
            resolved: None,
            active: cox_core::store::now(),
            cut_off: None,
            direct: None,
            chat: None,
        });
        if let Err(error) = self.store.name_chat(away.chat(), name, Named::FirstLine) {
            tracing::error!("the chat's name is not kept: {error:#}");
        }
        self.chat(key);
        key
    }

    /// Does what was heard of a chat being opened on another machine.
    pub(in crate::daemon) fn hear_away(&mut self, said: AwaySaid) {
        match said {
            AwaySaid::Ready {
                opening,
                ready,
                answer,
            } => self.opened_away(*opening, ready, answer),
            AwaySaid::Told {
                key,
                told,
                opened,
                answer,
            } => self.told_away(key, told, opened, answer),
            AwaySaid::Refetch { key } => self.fetch_away(key, true),
            AwaySaid::Waited { key } => self.waited_away(key),
        }
    }

    /// Has the agents that wait for the copy `key`, if it is one, told how
    /// it stands once they have waited [`GRACE`], should its machine not
    /// be reached then (see [`Self::waited_away`]).
    pub(in crate::daemon) fn wait_away(&self, key: u64) {
        if !self.mirrors.contains_key(&key) {
            return;
        }
        let said = self.away_said.clone();
        tokio::task::spawn_local(async move {
            tokio::time::sleep(GRACE).await;
            let _ = said.send(AwaySaid::Waited { key });
        });
    }

    /// Tells the agents that wait for the copy `key` that its machine
    /// cannot be reached, with since when and why, and that it was at work
    /// as last heard of; or, while it is reached, has them wait again.
    fn waited_away(&mut self, key: u64) {
        self.waiting.retain(|(_, answer)| !answer.is_closed());
        if !self.waiting.iter().any(|(waited, _)| *waited == key) {
            return;
        }
        let Some(machine) = self.mirrors.get(&key).map(|mirror| mirror.machine.clone()) else {
            return;
        };
        let reached = self
            .machines
            .as_ref()
            .map(|machines| machines.reached(&machine));
        let Some(crate::daemon::peers::machines::Reached::Down { why, since }) = reached else {
            self.wait_away(key);
            return;
        };
        let at = jiff::Timestamp::from_millisecond(since).map_or_else(
            |_| "a while".to_owned(),
            |at| {
                at.to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%H:%M")
                    .to_string()
            },
        );
        let mut stands = self.stands(key).unwrap_or_default();
        stands.unreachable = Some(format!(
            "runs on `{machine}`, which Cox cannot reach since {at} ({why}); it was at work \
             as last heard of"
        ));
        for (_, answer) in self.waiting.extract_if(.., |(waited, _)| *waited == key) {
            answer.send(Ok(stands.clone())).ok();
        }
    }

    /// Forgets the copy `key`, kept but never sent to its machine, as if
    /// it was never opened, and answers the machine it was for.
    fn forget_away(&mut self, key: u64) -> Option<String> {
        let mirror = self.mirrors.remove(&key)?;
        if let Err(error) = self.store.forget_away(mirror.away) {
            tracing::error!("a chat away never opened is kept still: {error:#}");
        }
        self.chats.retain(|slot| slot.key != key);
        Some(mirror.machine)
    }

    /// Takes the copy `key` as gone, as its coxd keeps no chat for it:
    /// owes it nothing, and, unless it is done already, marks it done and
    /// has its opener hear that once.
    fn lost_away(&mut self, key: u64) {
        let done = self.slot(key).is_some_and(|slot| slot.resolved.is_some());
        let Some(mirror) = self.mirrors.get_mut(&key) else {
            return;
        };
        if let Err(error) = self.store.owe_nothing(mirror.away) {
            tracing::error!("a chat gone there is owed orders still: {error:#}");
        }
        if done {
            return;
        }
        (mirror.stands, mirror.awaited) = (None, Seq::default());
        mirror.back = Some(format!(
            "Its chat is gone from `{}`: the Cox there keeps none for it, as when its \
             project is deleted there. Cox marked it done here.",
            mirror.machine
        ));
        if let Some(slot) = self.slot_mut(key) {
            slot.state = State::Closed;
            if let Some((_, report)) = slot.whose.reports() {
                *report = super::super::Report::Pending;
            }
        }
        self.resolve(key, cox_core::store::ResolvedBy::Agent);
    }

    /// Does what a machine's connection told.
    pub(in crate::daemon) fn hear_machine(&mut self, said: MachineSaid) {
        match said {
            MachineSaid::Mirrored { away, stands } => {
                let Some(key) = self.key_of(away) else {
                    return;
                };
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    mirror.stands = Some(stands);
                }
                self.fetch_away(key, false);
                self.read_again(key);
                self.chat(key);
            }
            MachineSaid::Fetched { away, fetched } => {
                let Some(key) = self.key_of(away) else {
                    return;
                };
                if let Ok(Fetched { commit, past, .. }) = &fetched
                    && let Err(error) = self.store.keep_fetched(away, commit, *past)
                {
                    tracing::error!("what was fetched is not kept: {error:#}");
                }
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    mirror.fetching = false;
                    match fetched {
                        Ok(Fetched { commit, past }) => {
                            (mirror.fetched, mirror.past) = (Some(commit), past);
                            (mirror.unfetched, mirror.refetch) = (None, FIRST_REFETCH);
                        }
                        Err(why) => {
                            tracing::warn!(chat = key, "a branch away is not fetched: {why}");
                            let commit = mirror
                                .stands
                                .as_ref()
                                .and_then(|stands| stands.commit.clone());
                            mirror.unfetched = commit.map(|commit| (commit, why));
                            let (said, wait) = (self.away_said.clone(), mirror.refetch);
                            mirror.refetch = (wait * 2).min(LAST_REFETCH);
                            tokio::task::spawn_local(async move {
                                tokio::time::sleep(wait).await;
                                let _ = said.send(AwaySaid::Refetch { key });
                            });
                        }
                    }
                }
                self.close_away(key);
            }
            MachineSaid::Gone { away } => {
                if let Some(key) = self.key_of(away) {
                    self.lost_away(key);
                }
            }
        }
    }

    /// Fetches the branch of the copy `key` when it moved past what was
    /// fetched of it, unless a fetch runs, or, but `again`, one failed.
    fn fetch_away(&mut self, key: u64, again: bool) {
        let Some(project) = self.slot(key).map(|slot| slot.project) else {
            return;
        };
        let folder = self.projects[project].folder.clone();
        let Some(mirror) = self.mirrors.get_mut(&key) else {
            return;
        };
        let due = if again {
            mirror.to_fetch().is_some()
        } else {
            mirror.fetch_due()
        };
        if mirror.fetching || !due {
            return;
        }
        let (Some(work), Some(repository)) = (mirror.work.clone(), mirror.repository.clone())
        else {
            return;
        };
        mirror.fetching = true;
        let (away, machine) = (mirror.away, mirror.machine.clone());
        let home = worktrees::directory_of(&folder, &work.directory);
        match &self.machines {
            Some(machines) => machines.fetch(&machine, away, work, &repository, home),
            None => mirror.fetching = false,
        }
    }

    /// Owes the copy `key` `order`, and sends it now if its machine is up:
    /// answers whether it went, or `None` for a chat that is no copy.
    pub(in crate::daemon) fn order_away(&mut self, key: u64, order: &Order) -> Option<Owed> {
        let mirror = self.mirrors.get_mut(&key)?;
        let seq = match self.store.owe(mirror.away, order) {
            Ok(seq) => seq,
            Err(error) => return Some(Owed::Waits(format!("Cox could not keep it: {error:#}"))),
        };
        if matches!(order, Order::Line { .. }) {
            mirror.awaited = seq;
        }
        let machine = mirror.machine.clone();
        let Ok(machines) = self.reaching() else {
            return Some(Owed::Waits("this Cox reaches no other machine".to_owned()));
        };
        if machines.deliver(&machine) {
            Some(Owed::Sent)
        } else {
            let why = match machines.reached(&machine) {
                crate::daemon::peers::machines::Reached::Down { why, .. } => why.to_string(),
                _ => "it is not reached yet".to_owned(),
            };
            Some(Owed::Waits(format!(
                "Cox cannot reach `{machine}` now ({why}), and sends it once it does."
            )))
        }
    }

    /// Owes the copy `key` its closing, once it is marked done and its
    /// branch is fetched, with the commit fetched, for the coxd that runs
    /// it to close its agent and take its worktree away when nothing there
    /// is past that.
    pub(in crate::daemon) fn close_away(&mut self, key: u64) {
        let done = self.slot(key).is_some_and(|slot| slot.resolved.is_some());
        let Some(mirror) = self.mirrors.get(&key) else {
            return;
        };
        if !done || mirror.fetching || mirror.fetch_due() {
            return;
        }
        let machine = mirror.machine.clone();
        match self.store.owe_close(mirror.away, mirror.fetched.as_deref()) {
            Ok(true) => {
                if let Ok(machines) = self.reaching() {
                    machines.deliver(&machine);
                }
            }
            Ok(false) => {}
            Err(error) => tracing::error!("a chat away is not closed: {error:#}"),
        }
    }

    /// Does what the human did in the window to a copy as the order it
    /// owes it, and answers `None`; or answers `message` as it came, for a
    /// chat that is no copy, or for what is not owed.
    pub(in crate::daemon) fn act_away(&mut self, message: ToDaemon) -> Option<ToDaemon> {
        let key = match &message {
            ToDaemon::Submit { key, .. }
            | ToDaemon::Choose { key, .. }
            | ToDaemon::AnswerQuestion { key, .. }
            | ToDaemon::Stop { key } => *key,
            _ => return Some(message),
        };
        if !self.mirrors.contains_key(&key) {
            return Some(message);
        }
        let asked_at = || {
            self.slot(key)
                .and_then(|slot| slot.chat.as_ref())
                .and_then(|chat| {
                    chat.conversation().entries().iter().rposition(|entry| {
                        matches!(
                            entry,
                            Entry::Permission { .. } | Entry::Login { .. } | Entry::Question { .. }
                        )
                    })
                })
        };
        let order = match message {
            ToDaemon::Submit { text, attached, .. } => {
                self.reopen(key, Reopens::SubmittedAway);
                if let Some(slot) = self.slot_mut(key) {
                    slot.whose = Whose::Human;
                }
                Line::Human.record(&self.telemetry, self.role(key));
                Order::Line {
                    text,
                    attached,
                    from: Speaker::Human,
                }
            }
            ToDaemon::Choose { index, .. } => Order::Choose {
                at: asked_at()?,
                index,
            },
            ToDaemon::AnswerQuestion { answer, .. } => Order::AnswerQuestion {
                at: asked_at()?,
                answer,
            },
            _ => Order::Stop,
        };
        if let Some(Owed::Waits(why)) = self.order_away(key, &order) {
            tracing::info!(chat = key, "what the human did to a chat away waits: {why}");
        }
        None
    }
}

/// The first seven characters of the commit `commit`, as Git shows it.
fn short(commit: &str) -> String {
    commit.chars().take(7).collect()
}

#[cfg(test)]
mod tests {
    use cox_core::store::{Rev, Store};

    use super::*;

    /// A copy that had ended `turns` of its turns as the daemon last
    /// looked, which stands there as `stands` says, if it was heard of.
    fn mirror(turns: u64, stands: Option<Stands>) -> Mirror {
        let store = Store::in_memory().unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Chat 2", None, None, "sub", &[])
            .unwrap();
        let work = Work {
            directory: "app".to_owned(),
            branch: "fix-cart".to_owned(),
            from: "1111111aaaa".to_owned(),
        };
        Mirror {
            stands,
            ..Mirror::of(
                &KeptAway {
                    chat: away,
                    cursor: Rev::default(),
                    machine: "sub".to_owned(),
                    done: false,
                    fetched: Some(work.from.clone()),
                    work: Some(work),
                    repository: None,
                    seen: Seen {
                        stood: None,
                        turns,
                        back: None,
                    },
                    past: 0,
                    owes: false,
                    awaited: Seq::default(),
                    closing: false,
                },
                None,
            )
        }
    }

    fn idle(turns_ended: u64) -> Stands {
        Stands {
            state: Phase::Idle,
            turns_ended,
            ..Stands::default()
        }
    }

    #[test]
    fn a_turn_that_ended_since_the_daemon_looked_is_reported_once() {
        let mut slept = mirror(1, Some(idle(2)));
        assert_eq!(slept.state(State::Idle), State::Idle);
        assert_eq!(slept.was(State::Idle), State::Busy, "a turn ended unseen");
        slept.looked(State::Idle);
        assert_eq!(slept.was(State::Idle), State::Idle, "seen once");
    }

    #[test]
    fn a_chat_away_works_until_its_line_is_taken_and_stands_as_it_stood_until_heard_of() {
        assert_eq!(mirror(0, None).state(State::Idle), State::Idle);
        assert_eq!(mirror(0, None).state(State::Busy), State::Busy);
        let mut owed = mirror(0, Some(idle(1)));
        owed.awaited = Seq(2);
        assert_eq!(
            owed.state(State::Idle),
            State::Busy,
            "a line owed, not taken"
        );
        owed.stands = Some(Stands {
            taken: Seq(2),
            ..idle(1)
        });
        assert_eq!(owed.state(State::Busy), State::Idle);
        let newer = mirror(
            0,
            Some(Stands {
                state: Phase::Unknown,
                ..Stands::default()
            }),
        );
        assert_eq!(
            newer.state(State::Idle),
            State::Busy,
            "a state this Cox does not know"
        );
    }

    #[test]
    fn a_report_says_what_came_back_of_each_turn() {
        let mut copy = mirror(
            0,
            Some(Stands {
                commit: Some("1111111aaaa".to_owned()),
                uncommitted: 2,
                ..idle(1)
            }),
        );
        copy.looked(State::Idle);
        assert_eq!(
            copy.back.as_deref(),
            Some(
                "No commits came back: `fix-cart` is at `1111111`, where it started; 2 files \
                 are left uncommitted on `sub`."
            )
        );

        copy.stands = Some(Stands {
            commit: Some("2222222bbbb".to_owned()),
            ..idle(2)
        });
        (copy.fetched, copy.past) = (Some("2222222bbbb".to_owned()), 3);
        copy.looked(State::Idle);
        assert_eq!(
            copy.back.as_deref(),
            Some(
                "Fetched `cox-sub/fix-cart` at `2222222`, 3 commits past `1111111`; nothing \
                 is left uncommitted on `sub`."
            )
        );

        copy.stands = Some(Stands {
            commit: Some("3333333cccc".to_owned()),
            uncommitted: 1,
            ..idle(3)
        });
        copy.unfetched = Some(("3333333cccc".to_owned(), "it timed out".to_owned()));
        copy.looked(State::Idle);
        assert_eq!(
            copy.back.as_deref(),
            Some(
                "Its branch could not be fetched from `sub`: it timed out; 1 file is left \
                 uncommitted on `sub`."
            )
        );
    }
}
