//! The chats this coxd keeps a copy of, as their home, while the coxd of
//! another machine runs them (see [`crate::machines`]): a subagent an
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

use cox_core::entry::Entry;
use cox_core::goal::Goal;
use cox_core::peer::{Answered, Ask, Handle, Order, Phase, Seq, Speaker, Spec, Stands, Work};
use cox_core::store::{Away, KeptAway, Named};
use tokio::sync::oneshot;

use super::{Behind, Daemon, NAME_LENGTH, Slot, State, Whose};
use crate::agent::mcp::OpenedChat;
use crate::agent::setup::{Setup, StageUse, Withheld};
use crate::daemon::wire::ToDaemon;
use crate::machines::{Fetched, MachineSaid, Machines};
use crate::worktrees;

/// How a chat that runs on another machine stands, as its home keeps it.
pub(super) struct Mirror {
    away: Away,
    machine: String,
    work: Option<Work>,
    /// Where the repository of its worktree's directory is there.
    repository: Option<PathBuf>,
    /// How it stands there, as last heard in this run.
    stands: Option<Stands>,
    /// How many of its turns had ended as the chat that opened it last
    /// heard its report.
    reported: u64,
    /// The commit of its branch fetched last.
    fetched: Option<String>,
    /// The commit whose fetch failed, not to be tried again.
    unfetched: Option<String>,
    /// Whether a fetch of its branch runs.
    fetching: bool,
    /// What came back of its branch, as its report says.
    back: Option<String>,
    /// The last line or opening owed it, which sets it to work once taken.
    awaited: Seq,
    /// Whether it was owed its closing, once done.
    closing: bool,
}

impl Mirror {
    fn of(kept: &KeptAway) -> Self {
        Self {
            away: kept.chat,
            machine: kept.machine.clone(),
            work: kept.work.clone(),
            repository: kept.repository.clone(),
            stands: None,
            reported: kept.reported,
            fetched: kept.fetched.clone(),
            unfetched: None,
            fetching: false,
            back: None,
            awaited: Seq::default(),
            closing: false,
        }
    }

    /// How it stands, as the daemon reviews it: at work while a line owed
    /// it is not taken, or its branch is not fetched; as its coxd said
    /// otherwise, at work for a state this Cox does not know; and closed
    /// until its coxd said, as before it is reached in this run.
    pub(super) fn state(&self) -> State {
        let Some(stands) = &self.stands else {
            return if self.awaited > Seq::default() {
                State::Busy
            } else {
                State::Closed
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

    /// The state the agent that opened it last heard of, for its report:
    /// at work while a turn ended that it did not hear of, so that a turn
    /// that started and ended while this Cox did not run is reported.
    pub(super) fn was(&self, now: State) -> State {
        if self
            .stands
            .as_ref()
            .is_some_and(|stands| stands.turns_ended > self.reported)
        {
            State::Busy
        } else {
            now
        }
    }

    /// Whether its branch moved past what was fetched of it.
    fn fetch_due(&self) -> bool {
        let commit = self
            .stands
            .as_ref()
            .and_then(|stands| stands.commit.as_ref());
        self.work.is_some()
            && self.repository.is_some()
            && commit.is_some()
            && commit != self.fetched.as_ref()
            && commit != self.unfetched.as_ref()
    }
}

/// A chat an agent asked to run on another machine, as it waits for the
/// machine to be ready.
pub(super) struct Opening {
    /// The chat whose agent asked.
    parent: u64,
    project: usize,
    name: String,
    setup: Setup,
    withheld: Withheld,
    spec: Spec,
    machine: String,
}

/// What the daemon hears of a chat it opens on another machine, as that
/// goes on apart from it.
pub(super) enum AwaySaid {
    /// The machine is ready for `opening`, with where its repository is
    /// there, or cannot take it, with why.
    Ready {
        opening: Box<Opening>,
        ready: Result<PathBuf, String>,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
    /// The machine took the opening of the copy `key`, or will once it is
    /// reached again, with why it was not, or refused it, with why.
    Told {
        key: u64,
        told: Result<Option<String>, String>,
        opened: OpenedChat,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    },
}

/// Where an order owed a chat that runs on another machine is.
pub(super) enum Owed {
    /// Sent to the machine, which is up.
    Sent,
    /// Kept until Cox reaches the machine again, as it cannot now: why.
    Waits(String),
}

/// What a chat an agent asked to run on another machine is to be.
pub(super) struct Asked {
    pub text: String,
    pub title: Option<String>,
    pub setup: Setup,
    pub model: Option<String>,
    pub goal: Option<Goal>,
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
    pub(super) fn read_mirrors(&mut self) {
        let kept = match self.store.away() {
            Ok(kept) => kept,
            Err(error) => {
                tracing::error!("the chats away cannot be read: {error:#}");
                return;
            }
        };
        for copy in kept {
            let key = self
                .chats
                .iter()
                .chain(&self.archived)
                .find(|slot| slot.kept == Some(copy.chat.chat()))
                .map(|slot| slot.key);
            if let Some(key) = key {
                self.mirrors.insert(key, Mirror::of(&copy));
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
    /// as its chat says, with what came back of its branch.
    pub(super) fn mirror_stands(&self, key: u64, stands: &mut crate::agent::mcp::Waited) {
        if let Some(mirror) = self.mirrors.get(&key) {
            stands.back.clone_from(&mirror.back);
        }
    }

    /// Opens, under the chat `key`, a chat that runs on another machine as
    /// `asked` says, and answers on `answer` how it goes by, once the
    /// machine is ready for it; or why not, at once when the machine
    /// cannot be reached, with nothing kept.
    pub(super) fn open_away(
        &mut self,
        key: u64,
        asked: Asked,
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
                answer.send(Err(why)).ok();
            }
        }
    }

    /// What the chat `asked` opens under the chat `key` is to be, and the
    /// machines, or why it cannot open.
    fn ready_away(&self, key: u64, asked: Asked) -> Result<(Opening, Rc<Machines>), String> {
        let machines = self.reaching()?;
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
            goal: asked.goal,
            model: asked.model,
            agent: None,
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
            machine,
        } = opening;
        let repository = match ready {
            Ok(repository) => repository,
            Err(why) => {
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
        let mut mirror = Mirror {
            work: Some(spec.work.clone()),
            repository: Some(repository),
            awaited: Seq::OPEN,
            ..Mirror::of(&KeptAway {
                chat: away,
                cursor: cox_core::store::Rev::default(),
                machine: machine.clone(),
                done: false,
                work: None,
                repository: None,
                reported: 0,
                fetched: None,
                owes: true,
            })
        };
        mirror.fetched = Some(spec.work.from.clone());
        self.mirrors.insert(key, mirror);
        let opened = OpenedChat {
            number: away.chat().number(),
            name,
            folder: None,
            withheld,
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
            answer.send(Ok(opened)).ok();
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
                    Ok(None)
                }
                Ok(answer) => Err(format!("it answered {answer:?}")),
                Err(why)
                    if matches!(machines.reached(&machine), crate::machines::Reached::Up(_)) =>
                {
                    Err(why.to_string())
                }
                Err(why) => Ok(Some(why.to_string())),
            };
            let _ = said.send(AwaySaid::Told {
                key,
                told,
                opened,
                answer,
            });
        });
    }

    /// Answers the agent that opened the copy `key` how its opening went:
    /// `told`, taken, or queued as the connection went, with why, or
    /// refused, with why, which marks it done and owes it nothing more.
    pub(super) fn told_away(
        &mut self,
        key: u64,
        told: Result<Option<String>, String>,
        opened: OpenedChat,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
    ) {
        match told {
            Ok(None) => {
                answer.send(Ok(opened)).ok();
            }
            Ok(Some(why)) => {
                tracing::warn!(chat = key, "the opening of a chat away waits: {why}");
                answer.send(Ok(opened)).ok();
            }
            Err(why) => {
                if let Some(mirror) = self.mirrors.get(&key) {
                    let away = mirror.away;
                    if let Err(error) = self.store.took(away, Seq(u64::MAX)) {
                        tracing::error!("a chat not opened is owed its opening still: {error:#}");
                    }
                }
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    mirror.awaited = Seq::default();
                    mirror.closing = true;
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
            goal: None,
            parent: Some(parent),
            whose: Whose::ran(parent, Some(&setup)),
            kept_report: None,
            setup: Some(setup),
            folder: None,
            ending: None,
            pulls: super::pulls::Pulls::default(),
            spent: None,
            resolved: None,
            active: cox_core::store::now(),
            cut_off: None,
            chat: None,
        });
        if let Err(error) = self.store.name_chat(away.chat(), name, Named::FirstLine) {
            tracing::error!("the chat's name is not kept: {error:#}");
        }
        self.chat(key);
        key
    }

    /// Does what was heard of a chat being opened on another machine.
    pub(super) fn hear_away(&mut self, said: AwaySaid) {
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
        }
    }

    /// Does what a machine's connection told.
    pub(super) fn hear_machine(&mut self, said: MachineSaid) {
        match said {
            MachineSaid::Mirrored { away, stands } => {
                let Some(key) = self.key_of(away) else {
                    return;
                };
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    mirror.stands = Some(stands);
                }
                self.fetch_away(key);
                self.read_again(key);
                self.chat(key);
            }
            MachineSaid::Fetched { away, fetched } => {
                let Some(key) = self.key_of(away) else {
                    return;
                };
                if let Ok(Fetched { commit, .. }) = &fetched
                    && let Err(error) = self.store.keep_fetched(away, commit)
                {
                    tracing::error!("what was fetched is not kept: {error:#}");
                }
                if let Some(mirror) = self.mirrors.get_mut(&key) {
                    mirror.fetching = false;
                    let commit = mirror
                        .stands
                        .as_ref()
                        .and_then(|stands| stands.commit.clone());
                    let uncommitted = mirror
                        .stands
                        .as_ref()
                        .map_or(0, |stands| stands.uncommitted);
                    let from = mirror
                        .work
                        .as_ref()
                        .map_or_else(String::new, |work| short(&work.from));
                    let machine = mirror.machine.clone();
                    let left = match uncommitted {
                        0 => format!("nothing is left uncommitted on `{machine}`"),
                        1 => format!("1 file is left uncommitted on `{machine}`"),
                        count => format!("{count} files are left uncommitted on `{machine}`"),
                    };
                    mirror.back = Some(match fetched {
                        Ok(Fetched { commit, name, past }) => {
                            let at = short(&commit);
                            mirror.fetched = Some(commit);
                            let commits = if past == 1 { "commit" } else { "commits" };
                            format!(
                                "Fetched `{name}` at `{at}`, {past} {commits} past `{from}`; \
                                 {left}."
                            )
                        }
                        Err(why) => {
                            mirror.unfetched = commit;
                            format!(
                                "Its branch could not be fetched from `{machine}`: {why}; {left}."
                            )
                        }
                    });
                }
                self.close_away(key);
            }
        }
    }

    /// Fetches the branch of the copy `key` when it moved past what was
    /// fetched of it, unless a fetch runs.
    fn fetch_away(&mut self, key: u64) {
        let Some(project) = self.slot(key).map(|slot| slot.project) else {
            return;
        };
        let folder = self.projects[project].folder.clone();
        let Some(mirror) = self.mirrors.get_mut(&key) else {
            return;
        };
        if mirror.fetching || !mirror.fetch_due() {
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
    pub(super) fn order_away(&mut self, key: u64, order: &Order) -> Option<Owed> {
        let mirror = self.mirrors.get_mut(&key)?;
        let seq = match self.store.owe(mirror.away, order) {
            Ok(seq) => seq,
            Err(error) => return Some(Owed::Waits(format!("Cox could not keep it: {error:#}"))),
        };
        if matches!(order, Order::Line { .. }) {
            mirror.awaited = seq;
            mirror.closing = false;
        }
        let machine = mirror.machine.clone();
        let Ok(machines) = self.reaching() else {
            return Some(Owed::Waits("this Cox reaches no other machine".to_owned()));
        };
        if machines.deliver(&machine) {
            Some(Owed::Sent)
        } else {
            let why = match machines.reached(&machine) {
                crate::machines::Reached::Down { why, .. } => why.to_string(),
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
    pub(super) fn close_away(&mut self, key: u64) {
        let done = self.slot(key).is_some_and(|slot| slot.resolved.is_some());
        let Some(mirror) = self.mirrors.get_mut(&key) else {
            return;
        };
        if !done || mirror.closing || mirror.fetching || mirror.fetch_due() {
            return;
        }
        mirror.closing = true;
        let close = Order::Close {
            have: mirror.fetched.clone(),
        };
        self.order_away(key, &close);
    }

    /// Keeps that the agent that opened the copy `key` heard how it stands.
    pub(super) fn heard_away(&mut self, key: u64) {
        let Some(mirror) = self.mirrors.get_mut(&key) else {
            return;
        };
        let Some(turns) = mirror.stands.as_ref().map(|stands| stands.turns_ended) else {
            return;
        };
        mirror.reported = turns;
        if let Err(error) = self.store.keep_reported(mirror.away, turns) {
            tracing::error!("that its report was heard is not kept: {error:#}");
        }
    }

    /// Does what the human did in the window to a copy as the order it
    /// owes it, and answers `None`; or answers `message` as it came, for a
    /// chat that is no copy, or for what is not owed.
    pub(super) fn act_away(&mut self, message: ToDaemon) -> Option<ToDaemon> {
        let key = match &message {
            ToDaemon::Submit { key, .. }
            | ToDaemon::Choose { key, .. }
            | ToDaemon::AnswerQuestion { key, .. }
            | ToDaemon::Stop { key }
            | ToDaemon::SetGoal { key, .. } => *key,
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
                self.reopen(key);
                if let Some(slot) = self.slot_mut(key) {
                    slot.whose = Whose::Human;
                }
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
            ToDaemon::SetGoal { goal, .. } => Order::SetGoal { goal },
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

    fn mirror(reported: u64, stands: Option<Stands>) -> Mirror {
        let store = Store::in_memory().unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Chat 2", None, "sub", &[])
            .unwrap();
        Mirror {
            stands,
            ..Mirror::of(&KeptAway {
                chat: away,
                cursor: Rev::default(),
                machine: "sub".to_owned(),
                done: false,
                work: None,
                repository: None,
                reported,
                fetched: None,
                owes: false,
            })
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
    fn a_turn_that_ended_while_its_opener_did_not_hear_is_reported_once() {
        let slept = mirror(1, Some(idle(2)));
        assert_eq!(slept.state(), State::Idle);
        assert_eq!(slept.was(State::Idle), State::Busy, "a turn ended unheard");

        let heard = mirror(2, Some(idle(2)));
        assert_eq!(heard.was(State::Idle), State::Idle, "heard once, as kept");
    }

    #[test]
    fn a_chat_away_works_until_its_line_is_taken_and_stands_closed_until_heard_of() {
        assert_eq!(mirror(0, None).state(), State::Closed);
        let mut owed = mirror(0, Some(idle(1)));
        owed.awaited = Seq(2);
        assert_eq!(owed.state(), State::Busy, "a line owed, not taken");
        owed.stands = Some(Stands {
            taken: Seq(2),
            ..idle(1)
        });
        assert_eq!(owed.state(), State::Idle);
        let newer = mirror(
            0,
            Some(Stands {
                state: Phase::Unknown,
                ..Stands::default()
            }),
        );
        assert_eq!(newer.state(), State::Busy, "a state this Cox does not know");
    }
}
