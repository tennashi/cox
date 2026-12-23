//! What the telemetry is told of work one chat's agent hands to another:
//! how much the agent said as it asked for the subagent (a [`Brief`]),
//! what its turn had done before it asked (a [`Tally`]), the two as one
//! [`Handover`], and who a chat is in the tree of chats that opened each
//! other (a [`Role`]).
//!
//! All of it is numbers and words of lists in Cox's code: a [`Brief`]
//! is measured where the `agent` tool's arguments are read, and no text
//! goes further.
//!
//! Nothing here is kept. A [`Handover`] is whole as the subagent is
//! asked for, and told then. A [`Role`] is worked out each time it is
//! told, from who opened each chat, which the store keeps, so a coxd
//! that starts again tells a chat as the one before it did.

use std::time::Duration;

use cox_acp::{Microdollars, ToolKind};

use crate::telemetry::instruments::OTHER;
use crate::telemetry::traces::Told;
use crate::telemetry::{Counter, Telemetry};

/// How much an agent said as it asked for a subagent: sizes and counts of
/// the `agent` tool's `prompt` and `context` as the agent wrote them, and
/// no word of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brief {
    /// The prompt's length, in bytes.
    pub prompt: u32,
    /// The length of the `context` the agent gave, in bytes, without what
    /// Cox joins to it: none for none given.
    pub context: u32,
    /// How many places in the code the two name (see [`names_a_place`]).
    pub places: u32,
    /// Whether a `goal` came with them.
    pub goal: bool,
}

impl Brief {
    /// Measures what the agent wrote as `prompt` and `context`, with a
    /// `goal` or not.
    #[must_use]
    pub fn of(prompt: &str, context: Option<&str>, goal: bool) -> Self {
        let context = context.unwrap_or_default();
        let bytes = |text: &str| u32::try_from(text.len()).unwrap_or(u32::MAX);
        Self {
            prompt: bytes(prompt),
            context: bytes(context),
            places: places(prompt).saturating_add(places(context)),
            goal,
        }
    }
}

/// How many places in the code `text` names. Text is cut at whatever no
/// path is written with, so that a path in a sentence with no spaces
/// around it, as Japanese has, counts.
fn places(text: &str) -> u32 {
    let of_a_path = |c: char| c.is_ascii_alphanumeric() || "/._-:".contains(c);
    let named = text
        .split(|c| !of_a_path(c))
        .filter(|word| names_a_place(word));
    u32::try_from(named.count()).unwrap_or(u32::MAX)
}

/// Whether `word` names a place in the code by its look: a path that
/// ends in a file's name with an ending, as `src/main.rs`, a file with a
/// line, as `main.rs:12`, or an item's path, as `chat::Meter`. An
/// address of the web names none.
fn names_a_place(word: &str) -> bool {
    let word = word.trim_matches(|c| ".:-".contains(c));
    if word.contains("//") {
        return false;
    }
    let name = |part: &str| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if word.contains("::") {
        return word.split("::").all(name);
    }
    let (path, line) = word.split_once(':').unwrap_or((word, ""));
    let file = path.rsplit('/').next().unwrap_or_default();
    let ends_as_a_file = file.rsplit_once('.').is_some_and(|(stem, ending)| {
        !stem.is_empty()
            && (1..=5).contains(&ending.len())
            && ending.starts_with(|c: char| c.is_ascii_alphabetic())
            && ending.chars().all(|c| c.is_ascii_alphanumeric())
    });
    let pinned = path.contains('/') || line.starts_with(|c: char| c.is_ascii_digit());
    ends_as_a_file && pinned
}

/// What a tool call is counted as having done: ACP's kinds, fewer. The
/// one list, [`Self::EACH`], gives a [`Tally`] its places, the label
/// `did` its words and a span its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Read,
    Search,
    Fetch,
    Execute,
    /// An edit, a deletion or a move: the agent doing the work itself.
    Change,
    /// A call of another kind, or of none the agent said, as one of an
    /// MCP tool.
    Other,
}

impl Did {
    pub const EACH: [Self; 6] = [
        Self::Read,
        Self::Search,
        Self::Fetch,
        Self::Execute,
        Self::Change,
        Self::Other,
    ];

    /// What a tool call of the kind `kind` did.
    #[must_use]
    pub const fn of(kind: Option<ToolKind>) -> Self {
        match kind {
            Some(ToolKind::Read) => Self::Read,
            Some(ToolKind::Search) => Self::Search,
            Some(ToolKind::Fetch) => Self::Fetch,
            Some(ToolKind::Execute) => Self::Execute,
            Some(ToolKind::Edit | ToolKind::Delete | ToolKind::Move) => Self::Change,
            Some(ToolKind::Think | ToolKind::SwitchMode | ToolKind::Other) | None => Self::Other,
        }
    }

    /// It as the label `did` says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Search => "search",
            Self::Fetch => "fetch",
            Self::Execute => "execute",
            Self::Change => "change",
            Self::Other => OTHER,
        }
    }

    /// The key of the attribute that counts it in what led up to a
    /// handover.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Read => "lead.read",
            Self::Search => "lead.search",
            Self::Fetch => "lead.fetch",
            Self::Execute => "lead.execute",
            Self::Change => "lead.change",
            Self::Other => "lead.other",
        }
    }
}

/// What an agent did in one turn so far. A chat's meter adds to it as
/// the turn runs. Copied as the agent asks for a subagent, it is what led
/// up to the handover; as the turn ends, it is the turn's own account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The tool calls that ended, by what each did, in the order of
    /// [`Did::EACH`].
    calls: [u32; Did::EACH.len()],
    /// The questions it asked the human.
    pub questions: u32,
    /// What the chat's sessions cost more while the turn ran.
    pub cost: Microdollars,
    /// The subagents it asked for.
    pub delegations: u32,
}

impl Tally {
    /// A tool call that did `did` ended.
    pub const fn ended(&mut self, did: Did) {
        let calls = &mut self.calls[did as usize];
        *calls = calls.saturating_add(1);
    }

    /// How many tool calls that did `did` ended.
    #[must_use]
    pub const fn calls(&self, did: Did) -> u32 {
        self.calls[did as usize]
    }
}

/// One delegation, as the side of the agent that asked stands the moment
/// it asks: whole then, and never changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handover {
    pub brief: Brief,
    /// What the turn that asked had done before it asked.
    pub lead: Tally,
    /// How long that turn had run.
    pub age: Duration,
}

impl Handover {
    /// What it adds to each counter, with the values of the counter's
    /// labels after `role`. Every handover adds to the same series, by
    /// none where it has nothing to add.
    fn counted(&self) -> Vec<(Counter, f64, Option<&'static str>)> {
        let mut counted = vec![
            (Counter::Handovers, 1.0, None),
            (
                Counter::HandoverSize,
                f64::from(self.brief.prompt),
                Some("prompt"),
            ),
            (
                Counter::HandoverSize,
                f64::from(self.brief.context),
                Some("context"),
            ),
            (Counter::HandoverPlaces, f64::from(self.brief.places), None),
            (Counter::HandoverLeadDuration, self.age.as_secs_f64(), None),
        ];
        counted.extend(Did::EACH.map(|did| {
            let calls = f64::from(self.lead.calls(did));
            (Counter::HandoverLeadCalls, calls, Some(did.word()))
        }));
        counted
    }

    /// Records it to `telemetry`, as asked for by the agent of a chat
    /// that is `role`.
    pub fn record(&self, telemetry: &Telemetry, role: Role) {
        for (counter, amount, more) in self.counted() {
            let labels: Vec<_> = std::iter::once(role.word()).chain(more).collect();
            telemetry.add(counter, amount, &labels);
        }
    }

    /// It as the attributes of a span: of the `delegation` it is, and of
    /// the first turn of the subagent it opened.
    #[must_use]
    pub fn told(&self) -> Vec<(&'static str, Told)> {
        let Self { brief, lead, age } = self;
        let mut told = vec![
            ("prompt.bytes", Told::Number(brief.prompt.into())),
            ("context.bytes", Told::Number(brief.context.into())),
            ("places", Told::Number(brief.places.into())),
            ("goal", Told::Whether(brief.goal)),
            ("lead.seconds", Told::Seconds(age.as_secs_f64())),
            ("lead.cost", Told::Dollars(lead.cost.dollars())),
            ("lead.questions", Told::Number(lead.questions.into())),
            ("lead.delegations", Told::Number(lead.delegations.into())),
        ];
        told.extend(Did::EACH.map(|did| (did.key(), Told::Number(lead.calls(did).into()))));
        told
    }
}

/// Tells `telemetry`, as coxd starts, none of every series a handover
/// adds to. A counter that is first told at the value it has after one
/// handover reads, to a Prometheus that is told no start, as one that
/// went on from the run before when it held as much then: told none
/// first, what it rises by is counted.
pub fn starts(telemetry: &Telemetry) {
    for role in Role::EACH {
        for (counter, _, more) in Handover::default().counted() {
            let labels: Vec<_> = std::iter::once(role.word()).chain(more).collect();
            telemetry.add(counter, 0.0, &labels);
        }
        for line in Line::EACH.into_iter().filter(|_| role.is_a_subagent()) {
            telemetry.add(Counter::SubagentLines, 0.0, &[role.word(), line.word()]);
        }
    }
}

/// Who sent a subagent a line after the one that opened it. Each is
/// work its handover left to do: a line of the agent that opened it
/// goes on with it or corrects it, and one of the human steps in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The agent that opened it, with `agent_continue`.
    Parent,
    /// The human, in its chat.
    Human,
}

impl Line {
    pub const EACH: [Self; 2] = [Self::Parent, Self::Human];

    /// Who sent it, as the label `from` says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Parent => "parent",
            Self::Human => "human",
        }
    }

    /// Tells `telemetry` that a chat that is `role` was sent the line,
    /// when an agent opened that chat.
    pub fn record(self, telemetry: &Telemetry, role: Role) {
        if role.is_a_subagent() {
            telemetry.count(Counter::SubagentLines, &[role.word(), self.word()]);
        }
    }
}

/// The chat a tree of chats starts from: the one no agent opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Top {
    /// The standing thread.
    Standing,
    /// A chat the human opened.
    Human,
}

/// Who a chat is, by the top of the tree of chats it is in and how far
/// under it the chat is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The top itself.
    Top(Top),
    /// A chat the top's agent opened.
    Child(Top),
    /// A chat an agent under the top's opened: what a subagent hands on
    /// in its turn is still work the top asked for.
    Below(Top),
    /// A chat this Cox runs for a Cox elsewhere, whose tree is there.
    Guest,
}

impl Role {
    /// Every role a label lists, which is each but [`Self::Guest`].
    pub const EACH: [Self; 6] = [
        Self::Top(Top::Standing),
        Self::Top(Top::Human),
        Self::Child(Top::Standing),
        Self::Below(Top::Standing),
        Self::Child(Top::Human),
        Self::Below(Top::Human),
    ];

    /// The role of a chat `under` chats below `top`: none for the top
    /// itself.
    #[must_use]
    pub const fn under(top: Top, under: usize) -> Self {
        match under {
            0 => Self::Top(top),
            1 => Self::Child(top),
            _ => Self::Below(top),
        }
    }

    /// Whether an agent of this Cox opened the chat.
    #[must_use]
    pub const fn is_a_subagent(self) -> bool {
        matches!(self, Self::Child(_) | Self::Below(_))
    }

    /// The role as the label and the attribute `role` say it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Top(Top::Standing) => "standing",
            Self::Top(Top::Human) => "human",
            Self::Child(Top::Standing) => "child_of_standing",
            Self::Below(Top::Standing) => "below_standing",
            Self::Child(Top::Human) => "child_of_human",
            Self::Below(Top::Human) => "below_human",
            Self::Guest => OTHER,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::testing::{Collector, Held};

    #[test]
    fn a_brief_measures_what_the_agent_wrote() {
        let prompt = "Fix `crates/coxd/src/daemon.rs:4094` so that Daemon::asked tells it.";
        let context = "Read docs/configuration.md first.";
        assert_eq!(
            Brief::of(prompt, Some(context), true),
            Brief {
                prompt: 68,
                context: 33,
                places: 3,
                goal: true,
            }
        );
        assert_eq!(
            Brief::of("Find out why the phone is slow.", None, false),
            Brief {
                prompt: 31,
                ..Brief::default()
            }
        );
    }

    #[test]
    fn a_place_in_the_code_is_a_path_to_a_file_a_line_of_one_or_an_item() {
        for (text, named) in [
            ("src/main.rs", 1),
            ("./src/main.rs.", 1),
            ("meter.rs:168-245", 1),
            ("(`crates/coxd/src/chat/meter.rs:452`)", 1),
            ("chat::meter::Meter", 1),
            ("std::mem::take(&mut self.noted)", 1),
            (
                "`daemon.rs`の`Daemon::measure`を`docs/configuration.md`に",
                2,
            ),
            ("meter.rs", 0),
            ("crates/coxd/src", 0),
            ("read/write and/or e.g. i.e. v1.2", 0),
            ("https://example.com/a/page.html", 0),
            ("at 12:30 on 2026-12-23, 3.5 times", 0),
            ("cox.agent.cost{role=\"standing\"}", 0),
            ("::", 0),
            ("", 0),
        ] {
            assert_eq!(places(text), named, "{text}");
        }
    }

    #[test]
    fn a_tool_call_is_counted_as_what_it_did() {
        let mut tally = Tally::default();
        for kind in ToolKind::ALL.map(Some).into_iter().chain([None]) {
            tally.ended(Did::of(kind));
        }
        assert_eq!(Did::EACH.map(|did| tally.calls(did)), [1, 1, 1, 1, 3, 4]);
    }

    #[test]
    fn every_series_a_handover_adds_to_is_told_none_as_coxd_starts() {
        let series = |asked: bool| {
            let collector = Collector::start();
            let telemetry = collector.telemetry();
            starts(&telemetry);
            for role in Role::EACH.into_iter().filter(|_| asked) {
                let handover = Handover {
                    brief: Brief::of("Look at src/main.rs.", Some("Change nothing."), true),
                    lead: Tally::default(),
                    age: Duration::from_secs(3),
                };
                handover.record(&telemetry, role);
                for line in Line::EACH {
                    line.record(&telemetry, role);
                }
            }
            let mut sent = collector.sent_by(&telemetry);
            sent.sort_by_key(|series| (series.name.clone(), series.labels.clone()));
            sent
        };

        let started = series(false);
        assert_eq!(started.len(), Role::EACH.len() * 11 + 4 * 2, "{started:?}");
        for series in &started {
            assert!(series.name.starts_with("cox.subagent."));
            assert_eq!(series.held, Held::Total(0.0), "{series:?}");
        }
        let asked = series(true);
        let named = |sent: &[crate::telemetry::testing::Series]| -> Vec<_> {
            let series = sent.iter();
            series
                .map(|series| (series.name.clone(), series.labels.clone()))
                .collect()
        };
        assert_eq!(
            named(&asked),
            named(&started),
            "a handover adds to no series that was not told none"
        );
        let prompts = asked.iter().filter(|series| {
            series.name == "cox.subagent.handover.size" && series.labels["part"] == "prompt"
        });
        assert_eq!(
            prompts.map(|series| series.held).collect::<Vec<_>>(),
            [Held::Total(20.0); 6]
        );
    }

    #[test]
    fn a_role_is_the_top_of_its_tree_and_how_far_under_it_the_chat_is() {
        let words = |top| [0, 1, 2, 7].map(|under| Role::under(top, under).word());
        assert_eq!(
            words(Top::Standing),
            [
                "standing",
                "child_of_standing",
                "below_standing",
                "below_standing"
            ]
        );
        assert_eq!(
            words(Top::Human),
            ["human", "child_of_human", "below_human", "below_human"]
        );
        assert_eq!(Role::Guest.word(), "other");
    }
}
