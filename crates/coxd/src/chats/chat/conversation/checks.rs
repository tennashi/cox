//! The triggers of the folder a chat works in that are due as a turn ends,
//! as the agent ends it (see [`crate::chats::trigger`]), run then, in order, each
//! a [`Due`] that the host hands the conversation ahead of the turn's end:
//! a command, which passes when it exits 0, or an agent of its own, which
//! says whether it found something. The first that fails stops them, and
//! Cox sends the chat's agent what it found as the next turn, and the
//! agent goes on, until they all pass, or the chat has taken as many
//! turns on the human's line as one line gets, or the agent stops calling
//! tools, which says it waits for the human. The conversation shows them
//! on one line of chips (see [`Entry::Checks`]).
//!
//! The triggers that run as something else happens in the chat, as its
//! agent writing a page of the wiki, the host hands the conversation as
//! it happens (see [`Conversation::run_event`]), and they run once the
//! chat waits for the human, all of them, on a line of their own (see
//! [`Entry::Event`]): what they find stays there, and the agent is not
//! told it. A trigger `by: this` tells the chat's agent what it says, as
//! the next turn, in the human's place, once those that run with it went.

use std::collections::VecDeque;
use std::path::PathBuf;

use super::{Check, CheckState, Conversation, Entry, LINE_TURNS, OUTPUT_TAIL, State, tail};
use crate::agent::Command;
use crate::agent::mcp::{Ended, Ran};
use crate::chats::chat::judge::Verdict;

/// How many turns in a row without a tool call stop a chat that a trigger
/// sends on: an agent that only talks waits for the human.
const IDLE_TURNS: usize = 2;

/// A trigger due as a turn ends, or as something else happens (see
/// [`crate::chats::trigger`]): what it goes by, and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub name: String,
    /// Its file, which tells it from another of the same name.
    pub file: std::path::PathBuf,
    pub does: Does,
}

/// What a trigger due does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    /// Runs the command, passing when it exits 0.
    Run(String),
    /// Asks an agent of its own what the trigger says, which ends its
    /// reply with `PASS`, or `FAIL: ` and why.
    Ask(String),
    /// Tells the chat's agent what the trigger says, as the next turn,
    /// once what runs with it went: once for a line of the human's, as a
    /// turn ends.
    Tell(String),
}

/// What happened in a chat, besides a turn's end, whose triggers run:
/// the event, as a trigger's `on` names it, as `wiki.written`, and what
/// the agent of a trigger is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    pub on: String,
    pub about: String,
}

/// What runs as a turn ended, or as something else happened, while it
/// does: as the chat checks, and as the agent asks the human in the
/// middle of it, which it goes on with once they answered.
#[derive(Debug)]
pub(super) struct Checks {
    /// The trigger that runs now.
    at: Due,
    /// The triggers due that have not run yet.
    rest: VecDeque<Due>,
    /// The entry that shows what runs, and the place in it of what runs
    /// now.
    marks: (usize, usize),
    /// What happened whose triggers run, or `None` for those of a turn's
    /// end.
    event: Option<Happened>,
    /// What the triggers `by: this` that went tell the agent once the
    /// rest went, by their files.
    tells: Vec<(PathBuf, String)>,
    /// What came back of what runs now while the agent asked the human,
    /// which the chat takes once they answered.
    held: Option<Came>,
}

/// What came back of what runs as a turn ended, or as something else
/// happened, as the host hands it to the conversation.
#[derive(Debug)]
pub enum Came {
    /// How the command of the trigger that runs went, as
    /// [`Conversation::checked`] takes it.
    Ran(Result<Ran, String>),
    /// What the agent of the trigger that runs said, as
    /// [`Conversation::found`] takes it.
    Found(Result<String, String>),
}

impl Conversation {
    /// Hands the conversation the triggers due as the turn that runs
    /// ends, which run in order, if it ends as the agent ends it.
    pub fn set_due(&mut self, due: Vec<Due>) {
        self.due = due;
    }

    /// Runs `at`, then `rest`, shown on a line of chips of their own, as
    /// `happened`, or as the turn ended.
    pub(super) fn run_checks(&mut self, at: Due, rest: VecDeque<Due>, happened: Option<Happened>) {
        let marks = std::iter::once(&at)
            .chain(&rest)
            .map(|due| Check {
                name: due.name.clone(),
                state: CheckState::Waiting,
                said: None,
            })
            .collect();
        self.push(match &happened {
            Some(happened) => Entry::Event {
                on: happened.on.clone(),
                checks: marks,
            },
            None => Entry::Checks(marks),
        });
        self.checks = Some(Checks {
            at,
            rest,
            marks: (self.entries.len() - 1, 0),
            event: happened,
            tells: Vec::new(),
            held: None,
        });
        self.state = State::Checking;
        self.mark(CheckState::Running);
    }

    /// Has `due`, the triggers that run on what `happened`, run as soon as
    /// the chat waits for the human, which the host starts them with (see
    /// [`Self::run_waiting`]).
    pub fn run_event(&mut self, happened: Happened, due: Vec<Due>) {
        if due.is_empty() {
            return;
        }
        self.waiting.push_back((happened, due));
    }

    /// Starts the triggers of what happened first that wait, if any do
    /// and the chat waits for the human; answers whether it did.
    pub fn run_waiting(&mut self) -> bool {
        if self.state != State::Idle {
            return false;
        }
        let Some((happened, mut due)) = self.waiting.pop_front() else {
            return false;
        };
        // A trigger by: this tells the agent once for a line.
        due.retain(|due| !matches!(due.does, Does::Tell(_)) || !self.told_line.contains(&due.file));
        let mut rest = VecDeque::from(due);
        let Some(first) = rest.pop_front() else {
            return self.run_waiting();
        };
        self.run_checks(first, rest, Some(happened));
        true
    }

    /// What happened whose triggers run now, while they do, as against
    /// those of a turn's end.
    #[must_use]
    pub fn event(&self) -> Option<&Happened> {
        self.checks.as_ref()?.event.as_ref()
    }

    /// What the trigger `by: this` that runs now tells the agent, while
    /// one runs.
    #[must_use]
    pub fn telling(&self) -> Option<&str> {
        match self.trigger()?.does {
            Does::Tell(ref text) => Some(text),
            _ => None,
        }
    }

    /// Takes what the trigger `by: this` that runs now tells the agent, to
    /// tell it once the rest went, and returns the next turn to send, if
    /// that was the last.
    pub fn tell(&mut self) -> Option<Command> {
        self.taking()?;
        let due = self.trigger()?.clone();
        let Does::Tell(text) = due.does else {
            return None;
        };
        self.checks.as_mut()?.tells.push((due.file, text));
        self.say("Told the chat's agent, once the rest went.");
        self.next(CheckState::Passed)
    }

    /// Marks what runs now as `state`, on the line of chips.
    fn mark(&mut self, state: CheckState) {
        let Some((entry, at)) = self.check_at() else {
            return;
        };
        if let Some(marks) = self.entries.get_mut(entry).and_then(Entry::checks_mut)
            && let Some(mark) = marks.get_mut(at)
        {
            mark.state = state;
            self.changed.insert(entry);
        }
    }

    /// Keeps what what runs now `said`, on its chip, for the human to read
    /// there.
    fn say(&mut self, said: &str) {
        let Some((entry, at)) = self.check_at() else {
            return;
        };
        if let Some(marks) = self.entries.get_mut(entry).and_then(Entry::checks_mut)
            && let Some(mark) = marks.get_mut(at)
        {
            mark.said = Some(tail(said, OUTPUT_TAIL)).filter(|said| !said.is_empty());
            self.changed.insert(entry);
        }
    }

    /// What runs now passed: the next runs, or, when none is left, the
    /// chat waits for the human, as [`Self::next`] says.
    fn passed(&mut self) -> Option<Command> {
        self.next(CheckState::Passed)
    }

    /// What runs now went as `state` says, and what runs on: the next, or,
    /// when none is left, the chat waits for the human, unless the
    /// triggers `by: this` that went tell the agent what they say, which
    /// returns the turn to send.
    fn next(&mut self, state: CheckState) -> Option<Command> {
        self.mark(state);
        let checks = self.checks.as_mut()?;
        checks.marks.1 += 1;
        if let Some(due) = checks.rest.pop_front() {
            checks.at = due;
            self.mark(CheckState::Running);
            return None;
        }
        let Checks { event, tells, .. } = self.checks.take()?;
        self.state = State::Idle;
        if tells.is_empty() {
            return None;
        }
        if event.is_none() && self.turns >= LINE_TURNS {
            self.push(Entry::Note(format!(
                "The triggers by: this tell the agent nothing more: the chat took \
                 {LINE_TURNS} turns, as many as one line gets; send a line to go on."
            )));
            return None;
        }
        let (files, texts): (Vec<PathBuf>, Vec<String>) = tells.into_iter().unzip();
        self.told_line.extend(files);
        let prompt = texts.join("\n\n");
        if event.is_none() {
            self.turns += 1;
        }
        self.push(Entry::Cox(prompt.clone()));
        self.state = State::Busy;
        Some(Command::Prompt(prompt.into()))
    }

    /// Stops what runs as the turn ended, marking what runs now as
    /// `state`; what has not run yet stays waiting. The chat waits for the
    /// human, unless it goes on, as [`Self::go_on`] says; while the agent
    /// asks them, it does once they answered.
    pub(super) fn stop_checks(&mut self, state: CheckState) {
        self.mark(state);
        self.checks = None;
        if self.state == State::Asking {
            self.before_asking = State::Idle;
        } else {
            self.state = State::Idle;
        }
    }

    /// What runs now could not run: as a turn ends, what was to run after
    /// it does not, and the chat waits for the human; as something else
    /// happened, the rest runs.
    fn broken(&mut self) -> Option<Command> {
        if self.event().is_some() {
            return self.next(CheckState::Broken);
        }
        self.stop_checks(CheckState::Broken);
        None
    }

    /// The name of the trigger that runs now, as the line of chips shows
    /// it, while one runs.
    #[must_use]
    pub fn running_check(&self) -> Option<&str> {
        if self.state != State::Checking {
            return None;
        }
        self.entries.iter().rev().find_map(|entry| {
            entry
                .checks()?
                .iter()
                .find(|check| check.state == CheckState::Running)
                .map(|check| check.name.as_str())
        })
    }

    /// Where the chip of what runs now is, as the turn ended: the entry
    /// of the line of chips, and its place in it, while something runs.
    #[must_use]
    pub fn check_at(&self) -> Option<(usize, usize)> {
        Some(self.checks.as_ref()?.marks)
    }

    /// Whether what runs as the turn ended, or as something else
    /// happened, runs: as the chat checks, and as the agent asks the
    /// human in the middle of it.
    #[must_use]
    pub fn runs_checks(&self) -> bool {
        self.checks.is_some()
    }

    /// Keeps `came`, what came back of what runs, while the agent asks
    /// the human in the middle of it, for the host to take once they
    /// answered (see [`Self::take_held`]).
    pub fn hold(&mut self, came: Came) {
        if let Some(checks) = &mut self.checks {
            checks.held = Some(came);
        }
    }

    /// What came back of what runs while the agent asked the human in the
    /// middle of it, once they answered, for the host to take as it would
    /// have then.
    pub fn take_held(&mut self) -> Option<Came> {
        self.taking()?;
        self.checks.as_mut()?.held.take()
    }

    /// What runs, while the chat takes what comes back of it: as it
    /// checks, not as the agent asks the human in the middle of it, when
    /// the host holds what comes (see [`Self::hold`]).
    fn taking(&self) -> Option<&Checks> {
        self.checks
            .as_ref()
            .filter(|_| self.state == State::Checking)
    }

    /// The trigger that runs now, if one does.
    #[must_use]
    pub fn trigger(&self) -> Option<&Due> {
        Some(&self.checks.as_ref()?.at)
    }

    /// The command of the trigger that runs, while one that runs a
    /// command does.
    #[must_use]
    pub fn checking(&self) -> Option<&str> {
        match &self.trigger()?.does {
            Does::Run(command) => Some(command),
            Does::Ask(_) | Does::Tell(_) => None,
        }
    }

    /// The trigger whose agent is asked, while it is.
    #[must_use]
    pub fn asking(&self) -> Option<&Due> {
        self.trigger()
            .filter(|due| matches!(due.does, Does::Ask(_)))
    }

    /// Takes how the command of the trigger that runs went, `ran`, and
    /// returns the next turn to send the agent, when it failed and the
    /// chat goes on. When it passed, what is due next runs, as
    /// [`Self::checking`] and the others say, or the chat waits for the
    /// human; it waits too when the command could not run, or the chat
    /// has taken as many turns as one line gets, or the agent made no
    /// tool call in its last turns.
    pub fn checked(&mut self, ran: Result<Ran, String>) -> Option<Command> {
        self.taking()?;
        let command = self.checking()?.to_owned();
        let name = self.trigger()?.name.clone();
        let ran = match ran {
            Ok(ran) => ran,
            Err(error) => {
                self.say(&error);
                self.push(Entry::Note(format!(
                    "The trigger `{name}` could not run: {error}"
                )));
                return self.broken();
            }
        };
        self.say(&ran.output);
        let failed = match ran.ended {
            Ended::Exited(0) => return self.passed(),
            Ended::Closed => {
                self.push(Entry::Note(format!(
                    "The trigger `{name}` did not run: the terminal of `{command}` was closed."
                )));
                return self.broken();
            }
            ended => format!("The trigger `{name}` did not pass: `{command}` {ended}."),
        };
        if self.event().is_some() {
            return self.next(CheckState::Failed);
        }
        let output = tail(&ran.output, OUTPUT_TAIL);
        let go_on = "Fix what it found; the triggers run again as your turn ends.";
        let told = if output.is_empty() {
            format!("{go_on} It printed nothing.")
        } else {
            format!("{go_on} It printed, at the end:\n\n{output}")
        };
        self.stop_checks(CheckState::Failed);
        self.go_on(&failed, &told)
    }

    /// Takes what the agent of the trigger that runs said, `said`, or why
    /// it could not say, and returns the next turn to send the chat's
    /// agent, when the trigger found something and the chat goes on;
    /// otherwise what is due next runs, or the chat waits for the human,
    /// as after [`Conversation::checked`].
    pub fn found(&mut self, said: Result<String, String>) -> Option<Command> {
        self.taking()?;
        let name = self.asking()?.name.clone();
        let said = match said {
            Ok(said) => said,
            Err(error) => {
                self.say(&error);
                self.push(Entry::Note(format!(
                    "The trigger `{name}` could not run: {error}"
                )));
                return self.broken();
            }
        };
        self.say(&said);
        let why = match Verdict::of(&said) {
            Verdict::Met(_) => return self.passed(),
            // What happened besides a turn's end, the agent is not told.
            Verdict::NotMet(_) if self.event().is_some() => {
                return self.next(CheckState::Failed);
            }
            Verdict::NotMet(why) => why,
        };
        let found = format!("The trigger `{name}` found something: {why}");
        let told = format!(
            "Act on what it said; the triggers run again as your turn ends. It said:\n\n{}",
            tail(&said, OUTPUT_TAIL)
        );
        self.stop_checks(CheckState::Failed);
        self.go_on(&found, &told)
    }

    /// Goes on after a trigger that failed, `failed` as it went: returns
    /// the next turn, telling the agent so and `told`, unless the chat has
    /// taken as many turns as one line gets, or the agent made no tool
    /// call in its last turns, when the chat notes so and waits for the
    /// human.
    fn go_on(&mut self, failed: &str, told: &str) -> Option<Command> {
        if self.turns >= LINE_TURNS {
            self.push(Entry::Note(format!(
                "{failed} The chat took {LINE_TURNS} turns on your line, as many as one line gets; send a line to go on."
            )));
            return None;
        }
        if self.turns_without_tools() >= IDLE_TURNS {
            self.push(Entry::Note(format!(
                "{failed} The agent made no tool call in its last {IDLE_TURNS} turns, so it may wait for you."
            )));
            return None;
        }
        let prompt = format!("{failed} {told}");
        self.turns += 1;
        self.push(Entry::Cox(prompt.clone()));
        self.state = State::Busy;
        Some(Command::Prompt(prompt.into()))
    }

    /// How many of the last turns made no tool call, counting back from
    /// the last turn to the first that made one.
    fn turns_without_tools(&self) -> usize {
        let mut turns = 0;
        let mut called = false;
        for entry in self.entries.iter().rev() {
            match entry {
                Entry::ToolCall { .. } => called = true,
                Entry::Human(_) | Entry::Cox(_) | Entry::Wake(_) | Entry::Reports(_) => {
                    if called {
                        break;
                    }
                    turns += 1;
                }
                _ => {}
            }
        }
        turns
    }
}

#[cfg(test)]
mod tests {
    use cox_acp::{PermissionAnswer, StopReason};

    use super::super::tests::{step, unstamped, unstamped_steps};
    use super::super::{StepState, ToolCallResult};
    use super::*;
    use crate::agent::{AgentEvent, Prompt};

    /// How a trigger's command went: it exited with `code`, printing
    /// `output`.
    #[expect(clippy::unnecessary_wraps, reason = "what `checked` takes")]
    fn ran(code: i32, output: &str) -> Result<Ran, String> {
        Ok(Ran {
            output: output.to_owned(),
            ended: Ended::Exited(code),
        })
    }

    /// The trigger `ci`, which runs `cargo test`.
    fn ci() -> Due {
        Due {
            name: "ci".to_owned(),
            file: "/work/triggers/ci.md".into(),
            does: Does::Run("cargo test".to_owned()),
        }
    }

    /// The trigger `simplify`, which asks its agent.
    fn simplify() -> Due {
        Due {
            name: "simplify".to_owned(),
            file: "/home/me/cox/triggers/simplify.md".into(),
            does: Does::Ask("Say what could be simpler.".to_owned()),
        }
    }

    /// The triggers `ci` and `simplify`, due as the turn ends.
    fn ci_and_simplify() -> Vec<Due> {
        vec![ci(), simplify()]
    }

    /// How the line of chips of what ran as the turn ended stands, by
    /// name.
    fn marks(conversation: &Conversation) -> Vec<(String, CheckState)> {
        conversation
            .entries()
            .iter()
            .rev()
            .find_map(|entry| {
                Some(
                    entry
                        .checks()?
                        .iter()
                        .map(|check| (check.name.clone(), check.state))
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    /// The agent takes a turn, with a tool call when `calling`, and ends
    /// it as it does.
    fn take_turn(conversation: &mut Conversation, calling: bool) {
        if calling {
            let id = format!("call-{}", conversation.entries().len());
            conversation.apply(AgentEvent::ToolCall {
                id,
                title: Some("Edit x.txt".to_owned()),
                kind: None,
                content: None,
                result: Some(ToolCallResult::Completed),
            });
        }
        conversation.apply(AgentEvent::ReplyText("Done.".to_owned()));
        conversation.apply(AgentEvent::TurnEnded(StopReason::EndTurn));
    }

    /// The agent takes a turn as `ci` is due, with a tool call when
    /// `calling`, and ends it as it does.
    fn take_turn_to_ci(conversation: &mut Conversation, calling: bool) {
        conversation.set_due(vec![ci()]);
        take_turn(conversation, calling);
    }

    /// A conversation whose agent takes a turn on "fix" as `ci` is due,
    /// with a tool call when `calling`, which ends.
    fn checking_ci(calling: bool) -> Conversation {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        take_turn_to_ci(&mut conversation, calling);
        conversation
    }

    #[test]
    fn a_trigger_by_this_tells_the_agent_once_for_a_line() {
        let commit = || Due {
            name: "commit".to_owned(),
            file: "/p/triggers/commit.md".into(),
            does: Does::Tell("Write the commit message.".to_owned()),
        };
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(vec![commit(), ci()]);
        take_turn(&mut conversation, true);
        assert_eq!(conversation.telling(), Some("Write the commit message."));
        // It tells once the rest went.
        assert_eq!(conversation.tell(), None);
        assert_eq!(conversation.checking(), Some("cargo test"));
        assert_eq!(
            conversation.checked(ran(0, "ok")),
            Some(Command::Prompt(
                "Write the commit message.".to_owned().into()
            ))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(
            conversation.entries().last(),
            Some(&Entry::Cox("Write the commit message.".to_owned()))
        );
        // The turn it starts does not tell it again.
        conversation.set_due(vec![commit()]);
        take_turn(&mut conversation, true);
        assert_eq!(conversation.state(), State::Idle);
        // The next line does.
        conversation.submit("and the docs");
        conversation.set_due(vec![commit()]);
        take_turn(&mut conversation, true);
        assert_eq!(conversation.telling(), Some("Write the commit message."));
    }

    #[test]
    fn a_trigger_by_this_of_what_happened_tells_the_agent_once_for_a_line() {
        let commit = Due {
            name: "commit".to_owned(),
            file: "/p/triggers/commit.md".into(),
            does: Does::Tell("Write the commit message.".to_owned()),
        };
        let happened = Happened {
            on: "wiki.written".to_owned(),
            about: "The chat's agent wrote the page `gpui-layout`.".to_owned(),
        };
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        take_turn(&mut conversation, true);
        conversation.run_event(happened.clone(), vec![commit.clone()]);
        assert!(conversation.run_waiting());
        assert_eq!(
            conversation.tell(),
            Some(Command::Prompt(
                "Write the commit message.".to_owned().into()
            ))
        );
        // What happens again in the turn it starts tells nothing more.
        take_turn(&mut conversation, true);
        conversation.run_event(happened, vec![commit]);
        assert!(!conversation.run_waiting());
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn what_happened_runs_its_triggers_once_the_chat_waits_untold() {
        let happened = || Happened {
            on: "wiki.written".to_owned(),
            about: "The chat's agent wrote the page `gpui-layout`.".to_owned(),
        };
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        take_turn(&mut conversation, true);
        assert_eq!(conversation.state(), State::Idle);

        conversation.run_event(happened(), ci_and_simplify());
        assert!(conversation.run_waiting());
        assert_eq!(conversation.state(), State::Checking);
        assert_eq!(conversation.event(), Some(&happened()));
        assert!(matches!(
            conversation.entries().last(),
            Some(Entry::Event { on, .. }) if on == "wiki.written"
        ));
        // What a trigger finds stays on its chip, and the rest still run.
        assert_eq!(conversation.checked(ran(1, "a test failed")), None);
        assert_eq!(
            conversation.asking().map(|due| due.name.as_str()),
            Some("simplify")
        );
        assert_eq!(conversation.found(Ok("FAIL: it repeats".to_owned())), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(conversation.event(), None);
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Failed),
                ("simplify".to_owned(), CheckState::Failed),
            ]
        );

        // While the agent is at work, they wait for its turn to end.
        conversation.submit("more");
        conversation.run_event(happened(), ci_and_simplify());
        assert!(!conversation.run_waiting());
        take_turn(&mut conversation, true);
        assert_eq!(conversation.state(), State::Idle);
        assert!(conversation.run_waiting());
        assert_eq!(conversation.state(), State::Checking);
    }

    #[test]
    fn the_triggers_run_in_order_until_one_fails() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);
        assert_eq!(conversation.state(), State::Checking);
        assert_eq!(conversation.checking(), Some("cargo test"));
        assert_eq!(
            conversation.trigger().map(|due| due.name.as_str()),
            Some("ci")
        );
        assert_eq!(conversation.running_check(), Some("ci"));
        // A line of the human's waits for them.
        assert_eq!(conversation.submit("again"), None);

        assert_eq!(conversation.checked(ran(0, "test result: ok")), None);
        assert_eq!(conversation.state(), State::Checking);
        assert_eq!(conversation.checking(), None);
        assert_eq!(
            conversation.asking().map(|due| due.name.as_str()),
            Some("simplify")
        );
        assert_eq!(conversation.running_check(), Some("simplify"));
        // Its agent is told what the turn said, not what ran after.
        assert_eq!(conversation.turn_told(), Some("Done."));

        let said = "Read the diff.\nFAIL: parse repeats read";
        let told = "The trigger `simplify` found something: parse repeats read \
                    Act on what it said; the triggers run again as your turn ends. \
                    It said:\n\nRead the diff.\nFAIL: parse repeats read";
        assert_eq!(
            conversation.found(Ok(said.to_owned())),
            Some(Command::Prompt(told.to_owned().into()))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Passed),
                ("simplify".to_owned(), CheckState::Failed),
            ]
        );

        // The next turn runs them all again, and once they pass, the chat
        // waits for the human.
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);
        conversation.checked(ran(0, "ok"));
        assert_eq!(conversation.found(Ok("Fine.\nPASS".to_owned())), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Passed),
                ("simplify".to_owned(), CheckState::Passed),
            ]
        );
    }

    #[test]
    fn a_trigger_that_fails_keeps_the_rest_from_running() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);
        assert_eq!(conversation.checking(), Some("cargo test"));
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Running),
                ("simplify".to_owned(), CheckState::Waiting),
            ]
        );

        let told = "The trigger `ci` did not pass: `cargo test` exit code 101. Fix what it \
                    found; the triggers run again as your turn ends. It printed, at the \
                    end:\n\n1 failed";
        assert_eq!(
            conversation.checked(ran(101, "1 failed")),
            Some(Command::Prompt(told.to_owned().into()))
        );
        // The trigger after the one that failed did not run.
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Failed),
                ("simplify".to_owned(), CheckState::Waiting),
            ]
        );

        // A turn with nothing due ends as it did.
        take_turn(&mut conversation, true);
        assert_eq!(conversation.state(), State::Idle);
    }

    #[test]
    fn a_trigger_that_fails_sends_the_agent_on_until_it_passes() {
        let mut conversation = checking_ci(true);
        conversation.take_changed();

        let prompt = "The trigger `ci` did not pass: `cargo test` exit code 2. Fix what it \
                      found; the triggers run again as your turn ends. It printed, at the \
                      end:\n\nerror: x is not defined";
        assert_eq!(
            conversation.checked(ran(2, "error: x is not defined\n\n")),
            Some(Command::Prompt(prompt.to_owned().into()))
        );
        assert_eq!(conversation.state(), State::Busy);
        assert_eq!(conversation.checking(), None);
        // Its chip shows that it failed, with what it printed.
        assert_eq!(conversation.take_changed(), [3, 4]);
        assert_eq!(
            conversation.entries()[3],
            Entry::Checks(vec![Check {
                name: "ci".to_owned(),
                state: CheckState::Failed,
                said: Some("error: x is not defined".to_owned()),
            }])
        );
        assert_eq!(conversation.entries()[4], Entry::Cox(prompt.to_owned()));

        take_turn_to_ci(&mut conversation, true);
        assert_eq!(conversation.checked(ran(0, "ok")), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.entries().last(),
            Some(&Entry::Checks(vec![Check {
                name: "ci".to_owned(),
                state: CheckState::Passed,
                said: Some("ok".to_owned()),
            }]))
        );
    }

    #[test]
    fn a_trigger_whose_command_prints_nothing_says_so() {
        let mut conversation = checking_ci(true);
        assert_eq!(
            conversation.checked(ran(1, "")),
            Some(Command::Prompt(
                "The trigger `ci` did not pass: `cargo test` exit code 1. Fix what it found; \
                 the triggers run again as your turn ends. It printed nothing."
                    .to_owned()
                    .into()
            ))
        );
    }

    #[test]
    fn a_trigger_that_cannot_run_waits_for_the_human() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);
        conversation.checked(ran(0, ""));
        assert_eq!(conversation.found(Err("its agent closed".to_owned())), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some("The trigger `simplify` could not run: its agent closed")
        );
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Passed),
                ("simplify".to_owned(), CheckState::Broken),
            ]
        );
        // What its agent answers once the chat waits changes nothing.
        let entries = conversation.entries().len();
        assert_eq!(conversation.found(Ok("PASS".to_owned())), None);
        assert_eq!(conversation.entries().len(), entries);
    }

    #[test]
    fn a_trigger_whose_command_cannot_run_waits_for_the_human() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);
        assert_eq!(
            conversation.checked(Err("the chat has no terminal to run it in".to_owned())),
            None
        );
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some("The trigger `ci` could not run: the chat has no terminal to run it in")
        );
        // What was to run after it does not.
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Broken),
                ("simplify".to_owned(), CheckState::Waiting),
            ]
        );

        conversation.submit("fix");
        take_turn_to_ci(&mut conversation, true);
        let closed = Ok(Ran {
            output: String::new(),
            ended: Ended::Closed,
        });
        assert_eq!(conversation.checked(closed), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some("The trigger `ci` did not run: the terminal of `cargo test` was closed.")
        );
    }

    #[test]
    fn stopping_while_a_trigger_runs_gives_the_rest_up() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);

        assert_eq!(conversation.cancel(), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.entries().last(),
            Some(&Entry::Note("Stopped.".to_owned()))
        );
        // What the command answers once it is stopped changes nothing.
        let entries = conversation.entries().len();
        assert_eq!(conversation.checked(ran(1, "")), None);
        assert_eq!(conversation.entries().len(), entries);
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Waiting),
                ("simplify".to_owned(), CheckState::Waiting),
            ]
        );
        assert_eq!(
            conversation.submit("again"),
            Some(Command::Prompt("again".to_owned().into()))
        );
    }

    #[test]
    fn each_turn_a_trigger_starts_plans_anew() {
        let mut conversation = checking_ci(true);
        let first = vec![step("Fix", StepState::Completed)];
        let then = vec![step("Fix more", StepState::InProgress)];
        conversation.checked(ran(1, ""));
        conversation.apply(AgentEvent::Plan(then.clone()));
        assert_eq!(conversation.last_plan().map(unstamped_steps), Some(then));

        conversation.apply(AgentEvent::Plan(first.clone()));
        let plans: Vec<_> = conversation
            .entries()
            .iter()
            .filter(|entry| matches!(entry, Entry::Plan(_)))
            .map(unstamped)
            .collect();
        assert_eq!(plans, [Entry::Plan(first)]);
    }

    #[test]
    fn tells_the_agent_the_end_of_a_long_output() {
        let mut conversation = checking_ci(true);
        let output = format!("{}{}", "x".repeat(100), "y".repeat(OUTPUT_TAIL));

        let Some(Command::Prompt(Prompt { text: prompt, .. })) =
            conversation.checked(ran(1, &output))
        else {
            panic!("the agent goes on");
        };
        assert!(prompt.ends_with(&format!("[…]{}", "y".repeat(OUTPUT_TAIL))));
        assert!(!prompt.contains("xy"), "{prompt}");
    }

    #[test]
    fn a_trigger_that_fails_stops_sending_an_agent_that_only_talks_on() {
        let mut conversation = checking_ci(false);
        assert!(conversation.checked(ran(1, "")).is_some());

        take_turn_to_ci(&mut conversation, false);
        assert_eq!(conversation.checked(ran(1, "")), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some(
                "The trigger `ci` did not pass: `cargo test` exit code 1. The agent made no tool call in its last 2 turns, so it may wait for you."
            )
        );
    }

    #[test]
    fn a_trigger_that_fails_stops_after_as_many_turns_as_one_line_gets() {
        let mut conversation = checking_ci(true);
        for _ in 1..LINE_TURNS {
            assert!(conversation.checked(ran(1, "")).is_some());
            take_turn_to_ci(&mut conversation, true);
        }

        assert_eq!(conversation.checked(ran(1, "")), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some(
                "The trigger `ci` did not pass: `cargo test` exit code 1. The chat took 10 turns on your line, as many as one line gets; send a line to go on."
            )
        );
        // The human's line starts the count again.
        conversation.submit("go on");
        take_turn_to_ci(&mut conversation, true);
        assert!(conversation.checked(ran(1, "")).is_some());
    }

    #[test]
    fn the_triggers_by_this_tell_nothing_more_after_as_many_turns_as_one_line_gets() {
        let commit = Due {
            name: "commit".to_owned(),
            file: "/p/triggers/commit.md".into(),
            does: Does::Tell("Write the commit message.".to_owned()),
        };
        let mut conversation = checking_ci(true);
        for _ in 1..LINE_TURNS {
            assert!(conversation.checked(ran(1, "")).is_some());
            conversation.set_due(vec![ci(), commit.clone()]);
            take_turn(&mut conversation, true);
        }
        assert_eq!(conversation.checked(ran(0, "")), None);
        assert_eq!(conversation.telling(), Some("Write the commit message."));

        assert_eq!(conversation.tell(), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            conversation.last_said(),
            Some(
                "The triggers by: this tell the agent nothing more: the chat took 10 turns, \
                 as many as one line gets; send a line to go on."
            )
        );
    }

    #[test]
    fn a_turn_that_is_stopped_or_fails_runs_no_trigger() {
        let mut conversation = Conversation::new();
        conversation.submit("wait");
        conversation.set_due(vec![ci()]);
        conversation.cancel();
        conversation.apply(AgentEvent::TurnEnded(StopReason::Cancelled));
        assert_eq!(conversation.state(), State::Idle);

        conversation.submit("fail");
        conversation.set_due(vec![ci()]);
        conversation.apply(AgentEvent::TurnFailed("lost".to_owned()));
        assert_eq!(conversation.state(), State::Idle);

        conversation.submit("long");
        conversation.set_due(vec![ci()]);
        conversation.apply(AgentEvent::TurnEnded(StopReason::MaxTokens));
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(marks(&conversation), []);
    }

    /// The agent goes on by itself after its turn ended, and asks the
    /// human's permission.
    fn ask_after_the_turn(conversation: &mut Conversation) {
        conversation.apply(AgentEvent::WentOn);
        conversation.apply(AgentEvent::PermissionRequest {
            id: "call-9".to_owned(),
            title: Some("touch y.txt".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        });
    }

    #[test]
    fn what_runs_as_the_turn_ended_goes_on_once_the_human_answers_the_agent() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(ci_and_simplify());
        take_turn(&mut conversation, true);

        ask_after_the_turn(&mut conversation);
        assert_eq!(conversation.state(), State::Asking);
        assert_eq!(
            conversation.choose(0),
            Some(Command::Answer(PermissionAnswer::Select(0)))
        );
        assert_eq!(conversation.state(), State::Checking);
        assert_eq!(conversation.checking(), Some("cargo test"));

        // `cargo test` ends once the human answered, and the trigger
        // after it runs.
        assert_eq!(conversation.checked(ran(0, "ok")), None);
        assert_eq!(
            conversation.asking().map(|due| due.name.as_str()),
            Some("simplify")
        );
        assert_eq!(conversation.found(Ok("PASS".to_owned())), None);
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            marks(&conversation),
            [
                ("ci".to_owned(), CheckState::Passed),
                ("simplify".to_owned(), CheckState::Passed),
            ]
        );
    }

    #[test]
    fn what_a_triggers_agent_finds_as_the_agent_asked_sends_it_on_once_the_human_answers() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(vec![simplify()]);
        take_turn(&mut conversation, true);
        ask_after_the_turn(&mut conversation);
        conversation.choose(1);

        assert_eq!(
            conversation.asking().map(|due| due.name.as_str()),
            Some("simplify")
        );
        let Some(Command::Prompt(Prompt { text: prompt, .. })) =
            conversation.found(Ok("FAIL: it says hello".to_owned()))
        else {
            panic!("the agent goes on");
        };
        assert!(
            prompt.starts_with("The trigger `simplify` found something: it says hello"),
            "{prompt}"
        );
        assert_eq!(conversation.state(), State::Busy);
    }

    #[test]
    fn stopping_the_agent_that_asks_as_a_trigger_runs_gives_the_trigger_up() {
        let mut conversation = checking_ci(true);
        ask_after_the_turn(&mut conversation);

        assert_eq!(conversation.cancel(), Some(Command::Cancel));
        assert_eq!(conversation.state(), State::Stopping);
        conversation.apply(AgentEvent::TurnEnded(StopReason::Cancelled));
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(
            marks(&conversation),
            [("ci".to_owned(), CheckState::Waiting)]
        );
        assert_eq!(conversation.checked(ran(1, "")), None);
        assert_eq!(
            conversation.submit("again"),
            Some(Command::Prompt("again".to_owned().into()))
        );
    }

    #[test]
    fn what_comes_back_as_the_agent_asks_is_taken_once_the_human_answers() {
        let mut conversation = checking_ci(true);
        ask_after_the_turn(&mut conversation);
        // While the human is asked, the chat takes nothing that comes back.
        let entries = conversation.entries().len();
        assert_eq!(conversation.checked(ran(0, "ok")), None);
        assert_eq!(conversation.entries().len(), entries);
        conversation.hold(Came::Ran(ran(1, "error")));
        assert_eq!(conversation.state(), State::Asking);
        assert!(conversation.take_held().is_none());

        conversation.choose(0);
        let Some(Came::Ran(ran)) = conversation.take_held() else {
            panic!("what `cargo test` answered is kept");
        };
        assert!(conversation.checked(ran).is_some());
        assert_eq!(conversation.state(), State::Busy);
        assert!(conversation.take_held().is_none());
    }

    #[test]
    fn a_triggers_agent_that_gives_no_verdict_found_something() {
        let mut conversation = Conversation::new();
        conversation.submit("fix");
        conversation.set_due(vec![simplify()]);
        take_turn(&mut conversation, true);
        let prompt = conversation
            .found(Ok("I am not sure what you mean.".to_owned()))
            .expect("the chat goes on");
        let Command::Prompt(Prompt { text: prompt, .. }) = prompt else {
            panic!("a prompt");
        };
        assert!(
            prompt.starts_with(
                "The trigger `simplify` found something: it gave no verdict Act on what it said;"
            ),
            "{prompt}"
        );
        assert!(prompt.ends_with("I am not sure what you mean."), "{prompt}");
    }

    #[test]
    fn a_closed_conversation_that_is_opened_again_runs_the_triggers_due() {
        let mut conversation = Conversation::closed(vec![Entry::Human("fix".to_owned())]);
        conversation.reopen();
        conversation.submit("again");
        take_turn_to_ci(&mut conversation, true);
        assert_eq!(conversation.checking(), Some("cargo test"));
    }
}
