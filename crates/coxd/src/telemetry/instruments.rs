//! The table of what coxd, the window and the phone's page measure of
//! themselves: each instrument's kind and name, its unit, which sets a
//! histogram's buckets, the labels a measurement carries, each with the
//! values it may take, and which process records it (see [`Service`]).
//!
//! The table is the one place that says them. coxd records by
//! [`Histogram`], [`Counter`] or [`Gauge`], each of which [`Telemetry`]
//! records in its own way, and what the page reports is read against the
//! same table, by the name the page says a histogram by (see
//! [`Histogram::reported`]). A label's value the table does not let
//! through is told as [`OTHER`], so that neither a path, with a chat's
//! number or a file's name in it, nor anything a page sends makes a series
//! of its own. The one label whose values are no list is [`PROJECT`],
//! which lets through the names of the projects coxd knows.
//!
//! [`Telemetry`]: super::Telemetry

use std::borrow::Cow;

/// What a label's value is told as when the table does not let it through.
pub const OTHER: &str = "other";

/// What an instrument counts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// A time of the length of a request or a draw: up to ten minutes.
    Seconds,
    /// A time of the length of a turn, a run of CI or an indexing: from a
    /// tenth of a second to hours.
    LongSeconds,
    /// A time a thread stuck, which is not told under three seconds and
    /// rarely runs past a minute: in seconds, half a second apart from
    /// three on, so that one hang's quantile reads close to it.
    Stuck,
    Bytes,
    /// A size on disk, of all the files of a kind: up to a petabyte.
    Stored,
    /// A moment, as seconds since the epoch: when something last
    /// happened, on a gauge.
    Moment,
    /// How much of a whole something is, from none of it to all: as how
    /// full a context is.
    Share,
    /// An amount of US dollars.
    Dollars,
    /// A number of things in a histogram, as the events that wait in a
    /// channel.
    Count,
    /// A number of the things a counter or a gauge is of, named as
    /// OpenTelemetry annotates a unit, as `{project}`. Prometheus leaves
    /// an annotation out of the name it keeps the instrument by, whereas
    /// it names a gauge in `1` a ratio.
    Things(&'static str),
}

impl Unit {
    /// The unit as OpenTelemetry writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Seconds | Self::LongSeconds | Self::Stuck | Self::Moment => "s",
            Self::Bytes | Self::Stored => "By",
            Self::Count | Self::Share => "1",
            Self::Dollars => "{USD}",
            Self::Things(things) => things,
        }
    }

    /// The upper bounds of the buckets a histogram in this unit sorts its
    /// measurements into.
    #[must_use]
    pub fn buckets(self) -> Vec<f64> {
        match self {
            Self::Seconds => vec![
                0.0005, 0.001, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.15, 0.25, 0.35, 0.5,
                0.75, 1.0, 1.5, 2.5, 5.0, 10.0, 30.0,
            ],
            Self::Stuck => vec![
                3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 15.0, 20.0, 30.0, 45.0,
                60.0, 120.0, 300.0,
            ],
            Self::LongSeconds | Self::Moment => vec![
                0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0,
                1800.0, 3600.0, 7200.0, 14400.0, 28800.0,
            ],
            Self::Bytes | Self::Stored => (8..=24).map(|power| f64::from(1_u32 << power)).collect(),
            Self::Share => (1..=10).map(|tenth| f64::from(tenth) / 10.0).collect(),
            Self::Count | Self::Dollars | Self::Things(_) => vec![
                0.0, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 500.0, 2000.0, 10000.0,
            ],
        }
    }

    /// Whether `value` is one a measurement in this unit can be: a number,
    /// not under zero, and not so large that only a mistake, or a page
    /// that is not Cox's, would say it.
    #[must_use]
    pub fn takes(self, value: f64) -> bool {
        let most = match self {
            Self::Seconds => 600.0,
            // A year: coxd itself runs for weeks.
            Self::LongSeconds => 366.0 * 86_400.0,
            Self::Stuck => 86_400.0,
            Self::Share => 1.0,
            Self::Stored => 1e15,
            Self::Moment => 1e11,
            Self::Bytes | Self::Count | Self::Dollars | Self::Things(_) => 1e9,
        };
        value.is_finite() && (0.0..=most).contains(&value)
    }
}

/// The values a label may take.
#[derive(Debug, PartialEq, Eq)]
pub enum Values {
    /// The few the table lists.
    Listed(&'static [&'static str]),
    /// The names of the projects coxd knows, as [`ProjectNames`] holds them.
    Projects,
}

/// The names of the projects coxd knows, which are all a label of
/// [`Values::Projects`] lets through: none, when the settings turn the
/// names off.
#[derive(Debug, Default)]
pub struct ProjectNames(Vec<String>);

impl ProjectNames {
    /// The projects named `names`.
    pub fn named<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Self(names.into_iter().map(str::to_owned).collect())
    }

    /// Whether these are the projects named `names`, in their order.
    pub fn are<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        self.0.iter().map(String::as_str).eq(names)
    }

    fn name(&self, said: &str) -> Option<&str> {
        self.0
            .iter()
            .map(String::as_str)
            .find(|name| *name == said && !name.is_empty())
    }
}

/// A label of an instrument: its key, and the values it may take.
#[derive(Debug, PartialEq, Eq)]
pub struct Label {
    pub key: &'static str,
    pub values: Values,
}

impl Label {
    /// The values the table lists for it: none for one whose values are
    /// no list.
    #[must_use]
    pub const fn listed(&self) -> &'static [&'static str] {
        match self.values {
            Values::Listed(values) => values,
            Values::Projects => &[],
        }
    }

    /// The value `said` is told as: itself when the table lists it, or
    /// when it names one of `projects` for a label of theirs, else
    /// [`OTHER`].
    #[must_use]
    pub fn value(&self, said: &str, projects: &ProjectNames) -> Cow<'static, str> {
        match self.values {
            Values::Listed(values) => values
                .iter()
                .find(|value| **value == said)
                .map(|value| Cow::Borrowed(*value)),
            Values::Projects => projects.name(said).map(|name| Cow::Owned(name.to_owned())),
        }
        .unwrap_or(Cow::Borrowed(OTHER))
    }
}

/// The project a measurement is of, by its name: see [`Values::Projects`].
pub const PROJECT: Label = Label {
    key: "project",
    values: Values::Projects,
};

/// What a phone asked for, as the pattern of its path: a value ending in
/// `/*` stands for every path under it (see [`route`]).
pub const ROUTE: Label = Label {
    key: "route",
    values: Values::Listed(&[
        "/",
        "/app.js",
        "/app.css",
        "/theme.css",
        "/habits.js",
        "/habits.css",
        "/bubbles.js",
        "/sw.js",
        "/manifest.webmanifest",
        "/icon.svg",
        "/events",
        "/activity",
        "/activity/timeline",
        "/activity/resume",
        "/activity/fix",
        "/content",
        "/entries",
        "/pulse",
        "/changes",
        "/pages",
        "/stage",
        "/stage/read",
        "/stage/look",
        "/sketch",
        "/diagram",
        "/act",
        "/picture",
        "/push",
        "/push/end",
        "/telemetry",
        "/pair",
        "/pair/*",
        "/media/*",
        "/project-icon/*",
        "/map/api/*",
        "/map/*",
        "/trace/api/*",
        "/trace/*",
        "/contract/api/*",
        "/contract/*",
    ]),
};

/// The route a request at `path` is counted under: the value of [`ROUTE`]
/// that is the path whole, or else the longest that stands for it, or
/// [`OTHER`].
#[must_use]
pub fn route(path: &str) -> &'static str {
    let whole = ROUTE.listed().iter().find(|route| **route == path);
    let under = || {
        ROUTE
            .listed()
            .iter()
            .filter(|route| {
                route
                    .strip_suffix('*')
                    .is_some_and(|start| path.starts_with(start))
            })
            .max_by_key(|route| route.len())
    };
    whole.or_else(under).copied().unwrap_or(OTHER)
}

/// The status coxd answered a phone with: `304` for a file of the page
/// the phone holds as it is.
pub const STATUS: Label = Label {
    key: "status",
    values: Values::Listed(&[
        "200", "204", "206", "303", "304", "400", "401", "403", "404", "409", "413", "500", "503",
    ]),
};

/// What a phone's request asked coxd's main loop for.
pub const ASK: Label = Label {
    key: "ask",
    values: Values::Listed(&[
        "key",
        "standing",
        "tabs",
        "content",
        "entries",
        "folder",
        "sketching",
        "map",
        "activity",
        "pulse",
    ]),
};

/// What coxd's main loop heard: `window` for what a window said, `home`
/// and `machine` for what a Cox elsewhere said, else the kind of what
/// coxd's own tasks told it.
pub const EVENT: Label = Label {
    key: "event",
    values: Values::Listed(&[
        "window",
        "agent",
        "asked",
        "stage",
        "relay",
        "checked",
        "logged_in",
        "judge",
        "trigger",
        "gathered",
        "gathered_enough",
        "stop_due",
        "settled",
        "held_due",
        "cancel",
        "attach",
        "detach",
        "glanced",
        "view",
        "view_chat",
        "key",
        "standing",
        "unview",
        "act",
        "folder",
        "map",
        "activity",
        "content",
        "entries",
        "pulse",
        "tabs",
        "look",
        "sketching",
        "push",
        "phone_made",
        "quit",
        "schedules",
        "chats_gathered",
        "pulls",
        "pulled",
        "listed",
        "tidied",
        "made",
        "mcp",
        "home",
        "machine",
    ]),
};

/// The kind of an event coxd tells a phone: `patch_first` is the patch
/// that tells a conversation whole, as a phone opens it, and `patch_held`
/// the word told in its place to a phone that holds that conversation as
/// it is.
pub const TOLD: Label = Label {
    key: "kind",
    values: Values::Listed(&["listing", "patch_first", "patch_held", "patch", "news"]),
};

/// The kind of phone a page's report came from, which coxd reads from
/// the request and the page does not say.
pub const CLIENT: Label = Label {
    key: "client",
    values: Values::Listed(&["ios", "android"]),
};

/// What a cold start of the page had reached, in the order a start
/// reaches them. Before the answer's first byte: the service worker
/// started, the browser began to fetch the page, the name looked up, the
/// connection opened, TLS agreed on it, and the request sent. Then the
/// answer's first byte, the document read, the first list of chats, that
/// list drawn on the screen, and the browser's first contentful paint.
/// For a page that starts on a conversation, as the standing thread's,
/// then the conversation's first patch, and the conversation drawn on
/// the screen.
pub const COLD_PHASE: Label = Label {
    key: "phase",
    values: Values::Listed(&[
        "worker",
        "fetch",
        "dns",
        "connect",
        "tls",
        "request",
        "response",
        "dom",
        "listing",
        "drawn",
        "fcp",
        "patch",
        "conversation",
    ]),
};

/// A file of the page, as the browser timed its fetch.
pub const FILE: Label = Label {
    key: "file",
    values: Values::Listed(&[
        "document",
        "app.js",
        "app.css",
        "theme.css",
        "habits.js",
        "habits.css",
        "bubbles.js",
    ]),
};

/// Where the browser had a file of the page from: its own copy, with
/// nothing asked of coxd, its own copy once coxd said it is as it is, or
/// coxd.
pub const SOURCE_OF_FILE: Label = Label {
    key: "from",
    values: Values::Listed(&["cache", "revalidated", "network"]),
};

/// What the page had reached after it came back from behind another app:
/// the stream of events opened, the list of chats came, when the page
/// holds another, the patch of the conversation shown came, or the word
/// that the page holds it as it is, and what came was drawn on the
/// screen.
pub const RESUME_PHASE: Label = Label {
    key: "phase",
    values: Values::Listed(&["open", "listing", "patch", "drawn"]),
};

/// What the opening of a chat had reached: the list of chats that came
/// after the tap, the conversation's first patch, and the conversation
/// drawn on the screen.
pub const OPEN_PHASE: Label = Label {
    key: "phase",
    values: Values::Listed(&["listing", "patch", "drawn"]),
};

/// The view the page drew: its top, or a chat.
pub const VIEW: Label = Label {
    key: "view",
    values: Values::Listed(&["home", "chat"]),
};

/// The kind of an event the page was told: `held` for the word that it
/// holds the conversation it follows again as it is.
pub const HEARD: Label = Label {
    key: "kind",
    values: Values::Listed(&["listing", "patch", "held", "news"]),
};

/// How a turn of an agent ended, as Cox keeps it: `other` for a reason
/// Cox does not know.
pub const ENDED: Label = Label {
    key: "ended",
    values: Values::Listed(&[
        "done",
        "stopped",
        "too_long",
        "too_many_requests",
        "refused",
        "failed",
        "limited",
        "closed",
    ]),
};

/// The kind of a tool call, as the agent said it: `other` for a call of
/// another kind, or of none it said.
pub const TOOL: Label = Label {
    key: "tool",
    values: Values::Listed(&[
        "read",
        "edit",
        "delete",
        "move",
        "search",
        "execute",
        "think",
        "fetch",
        "switch_mode",
    ]),
};

/// Who the chat an agent works in is, by the top of the tree of chats it
/// is in: the standing thread, or a chat the human opened, itself, a
/// chat its agent opened, or one opened further under it. `other` for a
/// chat run for a Cox elsewhere.
pub const ROLE: Label = Label {
    key: "role",
    values: Values::Listed(&[
        "standing",
        "human",
        "child_of_standing",
        "below_standing",
        "child_of_human",
        "below_human",
    ]),
};

/// What a part of a turn's length went to: the agent's own work, a wait
/// for the human, or a wait for a subagent and for no human.
pub const SPENT: Label = Label {
    key: "spent",
    values: Values::Listed(&["work", "human", "subagent"]),
};

/// Which of what an agent wrote as it asked for a subagent: the prompt,
/// or the context it gave beside it.
pub const PART: Label = Label {
    key: "part",
    values: Values::Listed(&["prompt", "context"]),
};

/// What a tool call did, of those a turn ended before its agent asked
/// for a subagent: `change` for an edit, a deletion or a move, `other`
/// for a call of another kind, or of none the agent said.
pub const DID: Label = Label {
    key: "did",
    values: Values::Listed(&["read", "search", "fetch", "execute", "change"]),
};

/// Who sent a subagent a line after the one that opened it: the agent
/// that opened it, or the human.
pub const FROM: Label = Label {
    key: "from",
    values: Values::Listed(&["parent", "human"]),
};

/// How a tool call, or a compaction, ended.
pub const RESULT: Label = Label {
    key: "result",
    values: Values::Listed(&["completed", "failed", "cancelled"]),
};

/// What an agent asked: permission for a tool call, or questions of the
/// human.
pub const ASKED: Label = Label {
    key: "asked",
    values: Values::Listed(&["permission", "question"]),
};

/// Who answers what an agent asked: the policy its chat was set up with,
/// in the human's place, or the human.
pub const ANSWERS: Label = Label {
    key: "by",
    values: Values::Listed(&["policy", "human"]),
};

/// Whether the human answered what an agent asked them: `no` when the
/// turn stopped, or the agent closed, before they did.
pub const ANSWERED: Label = Label {
    key: "answered",
    values: Values::Listed(&["yes", "no"]),
};

/// The kind of tokens a turn spent.
pub const TOKEN: Label = Label {
    key: "token",
    values: Values::Listed(&["input", "output", "cache_read", "cache_write"]),
};

/// What started a compaction of an agent's context: `other` when the
/// agent did not say.
pub const TRIGGER: Label = Label {
    key: "trigger",
    values: Values::Listed(&["idle", "automatic", "manual"]),
};

/// How an agent's session opened: new, the one the chat had before, or
/// new and told the conversation so far.
pub const OPENED: Label = Label {
    key: "opened",
    values: Values::Listed(&["new", "resumed", "retold"]),
};

/// How a chat whose agent runs stands: at work, waiting for the human to
/// answer what its agent asks, or waiting for a line.
pub const STANDS: Label = Label {
    key: "state",
    values: Values::Listed(&["at_work", "asking", "idle"]),
};

/// Where a subagent runs: on this machine, or on another of the settings.
pub const WHERE: Label = Label {
    key: "where",
    values: Values::Listed(&["here", "machine"]),
};

/// What a subagent that is a sketch starts from: `none` for one that is
/// no sketch.
pub const SKETCH: Label = Label {
    key: "sketch",
    values: Values::Listed(&["none", "project", "empty"]),
};

/// Whether Cox made a worktree for a subagent to work in.
pub const WORKTREE: Label = Label {
    key: "worktree",
    values: Values::Listed(&["yes", "no"]),
};

/// Whether a subagent an agent asked for opened.
pub const OPENING: Label = Label {
    key: "result",
    values: Values::Listed(&["opened", "failed"]),
};

/// Who marked a chat done: the human, or Cox, for an agent's work that
/// came to its end.
pub const RESOLVED_BY: Label = Label {
    key: "by",
    values: Values::Listed(&["human", "agent"]),
};

/// What a trigger ran on, as its file says it.
pub const ON: Label = Label {
    key: "on",
    values: Values::Listed(&[
        "turn.end",
        "goal.met",
        "wiki.written",
        "sketch.end",
        "chat.open",
        "plan.changed",
        "permission.asked",
        "schedule",
    ]),
};

/// What runs a trigger: a shell, the chat's own agent, or an agent Cox
/// starts for it.
pub const RUN_BY: Label = Label {
    key: "by",
    values: Values::Listed(&["shell", "this", "new"]),
};

/// Whose a trigger is: the project's own, or the human's, which runs in
/// every project.
pub const SCOPE: Label = Label {
    key: "scope",
    values: Values::Listed(&["project", "global"]),
};

/// How a trigger's run ended: it passed, it failed, as when it found
/// something, or it could not run.
pub const CHECK: Label = Label {
    key: "result",
    values: Values::Listed(&["passed", "failed", "broken"]),
};

/// What came of a schedule that was due: its chat opened, or it waited,
/// the chat of its last run being at work still.
pub const SCHEDULED: Label = Label {
    key: "result",
    values: Values::Listed(&["ran", "waited"]),
};

/// What woke the standing thread: a schedule of the human's, a wake it
/// booked, or what happened in the chats.
pub const WOKEN_BY: Label = Label {
    key: "by",
    values: Values::Listed(&["schedule", "booked", "chats"]),
};

/// What came of a wake of the standing thread that was due: it went, it
/// waited for the thread to be free, or the thread's agent took no line.
pub const WAKE: Label = Label {
    key: "result",
    values: Values::Listed(&["woke", "waited", "failed"]),
};

/// What a turn of the standing thread came to: a wake that found nothing,
/// a wake that found something, or any other turn.
pub const CAME: Label = Label {
    key: "came",
    values: Values::Listed(&["quiet", "found", "reported"]),
};

/// How the CI of a pull request ended: `ended` when no check passed or
/// failed.
pub const CI: Label = Label {
    key: "outcome",
    values: Values::Listed(&["passed", "failed", "ended"]),
};

/// Whether a chat was told that CI ended: `no` for a pull request no chat
/// opened.
pub const CI_TOLD: Label = Label {
    key: "told",
    values: Values::Listed(&["yes", "no"]),
};

/// How a pull request Cox reads stands.
pub const PULL: Label = Label {
    key: "state",
    values: Values::Listed(&["open", "draft"]),
};

/// How the checks of a pull request stand: `none` for one with no check.
pub const CHECKS: Label = Label {
    key: "checks",
    values: Values::Listed(&["pending", "passed", "failed", "skipped", "none"]),
};

/// What Cox ran `gh` for: to read a pull request, or to list the
/// human's.
pub const GH: Label = Label {
    key: "operation",
    values: Values::Listed(&["view", "list"]),
};

/// How a call of `gh` went: `missing` when `gh` is not found,
/// `logged_out` when it is not logged in, `timeout` when it did not
/// answer in time.
pub const GH_RESULT: Label = Label {
    key: "result",
    values: Values::Listed(&["ok", "missing", "logged_out", "failed", "timeout"]),
};

/// How a push to a phone went: `gone` when the phone takes pushes there
/// no more.
pub const PUSHED: Label = Label {
    key: "result",
    values: Values::Listed(&["done", "gone", "failed"]),
};

/// Why news was not pushed to the phones: the human is at the Mac, or
/// looks at the chat on a phone.
pub const HELD_BACK: Label = Label {
    key: "why",
    values: Values::Listed(&["at_the_mac", "looked_at"]),
};

/// How Cox stands with another machine of the settings: not dialed yet,
/// up, or why it is not reached.
pub const MACHINE: Label = Label {
    key: "state",
    values: Values::Listed(&[
        "untried",
        "up",
        "unreachable",
        "no_cox",
        "not_listening",
        "too_far_apart",
    ]),
};

/// What came of something Cox asked the coxd of another machine: done,
/// refused there, not sent, or sent with no answer back.
pub const MACHINE_ASK: Label = Label {
    key: "result",
    values: Values::Listed(&["done", "refused", "not_sent", "unanswered"]),
};

/// Why coxd stopped: a signal asked it to, its socket was gone, as when
/// its data folder was taken away, a window asked it to, or, told as the
/// next coxd starts, it stopped without saying so, as one that crashed
/// or was killed.
pub const STOPPED: Label = Label {
    key: "why",
    values: Values::Listed(&["signal", "socket_gone", "quit", "crashed"]),
};

/// What came of a chat whose turn coxd went under, as coxd started
/// again: it went on, its agent took no line, or it waits for the human,
/// as it asked them something, or was cut off again in the turn that
/// resumed it.
pub const RESUMED: Label = Label {
    key: "outcome",
    values: Values::Listed(&["went_on", "not_sent", "asks", "again"]),
};

/// How grave what coxd logged is.
pub const LOGGED: Label = Label {
    key: "level",
    values: Values::Listed(&["warn", "error", "panic"]),
};

/// The crate of Cox that logged something, as the start of its target.
pub const SOURCE: Label = Label {
    key: "source",
    values: Values::Listed(&[
        "cox",
        "coxd",
        "cox_acp",
        "cox_android",
        "cox_browser",
        "cox_core",
        "cox_editor",
        "cox_git",
        "cox_mac",
    ]),
};

/// What coxd could not keep in its store: `open` for the store itself,
/// which then lasts for the run only, else what of a chat.
pub const NOT_KEPT: Label = Label {
    key: "failed",
    values: Values::Listed(&[
        "open", "entry", "turn", "settings", "commands", "plan", "spent",
    ]),
};

/// A kind of what Cox keeps on disk.
pub const KEPT: Label = Label {
    key: "kept",
    values: Values::Listed(&[
        "chats",
        "logs",
        "media",
        "stage",
        "sketches",
        "indexes",
        "downloads",
        "playgrounds",
        "worktrees",
    ]),
};

/// A program coxd runs and waits for, by the name of its file.
pub const PROGRAM: Label = Label {
    key: "program",
    values: Values::Listed(&[
        "rust-analyzer",
        "scip-typescript",
        "scip-python",
        "scip-go",
        "mise",
        "go",
        "sh",
        "bash",
        "zsh",
        "fish",
    ]),
};

/// How a program coxd ran ended: it exited well, it exited otherwise, it
/// took longer than its deadline, or coxd stopped it.
pub const PROCESS_ENDED: Label = Label {
    key: "ended",
    values: Values::Listed(&["ok", "failed", "deadline", "stopped"]),
};

/// What of the telemetry a send carried.
pub const SIGNAL: Label = Label {
    key: "signal",
    values: Values::Listed(&["metrics", "logs", "traces"]),
};

/// How a send of the telemetry went: taken, answered with an error, or
/// not answered.
pub const SENT: Label = Label {
    key: "result",
    values: Values::Listed(&["ok", "refused", "failed"]),
};

/// Work the window's thread did that Cox times by name: a turn it gave
/// CEF.
pub const WORK: Label = Label {
    key: "work",
    values: Values::Listed(&["cef"]),
};

/// What a page of the stage asked for at a `cox:` address, as the
/// pattern of the address: what Cox knows at `cox://api/<what>`, by the
/// first part of its path alone, a file of a page Cox has built in, or a
/// file of a plugin of the project's, whose name is not told.
pub const ADDRESS: Label = Label {
    key: "address",
    values: Values::Listed(&[
        "api/theme.css",
        "api/media",
        "api/map",
        "api/trace",
        "api/contract",
        "api/wiki",
        "api/triggers",
        "api/activity",
        "api/project-wiki",
        "api/raw",
        "api/project-raw",
        "page",
        "plugin",
    ]),
};

/// Whether there was something at the address a page asked for.
pub const SERVED: Label = Label {
    key: "served",
    values: Values::Listed(&["yes", "no"]),
};

/// How the window came to the coxd it shows the chats of: it joined the
/// one that ran, it started one, it had the one that ran stop and
/// started its own, or it waited for the one that ran to end its work
/// first.
pub const REACHED: Label = Label {
    key: "reached",
    values: Values::Listed(&["joined", "started", "replaced", "waited"]),
};

/// The process of Cox that records an instrument, and sends it as the
/// service of its name: coxd, or the window. A process makes only its
/// own instruments, so that no series is sent that stays empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Coxd,
    Window,
}

impl Service {
    /// The name it sends as, which OpenTelemetry calls `service.name`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Coxd => super::COXD,
            Self::Window => super::logs::WINDOW,
        }
    }
}

/// How an instrument keeps what is recorded on it, which is also how it
/// is recorded and how it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Sorts each measurement into buckets: how long, or how large,
    /// something was each time.
    Histogram,
    /// Adds up, and never goes down while coxd runs: how often something
    /// happened, or how much of something there was in all.
    Counter,
    /// Holds the last value it was set to: how much of something there is
    /// now.
    Gauge,
}

impl Kind {
    /// The kind as the documentation's table writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Histogram => "histogram",
            Self::Counter => "counter",
            Self::Gauge => "gauge",
        }
    }
}

/// What the table says of an instrument.
#[derive(Debug)]
pub struct Spec {
    pub kind: Kind,
    /// Its name, as OpenTelemetry is told it.
    pub name: &'static str,
    pub unit: Unit,
    /// The labels a measurement of it carries, in the order their values
    /// are given in.
    pub labels: &'static [&'static Label],
    /// The name the phone's page reports it by, for a histogram the page
    /// measures. Its first label is then [`CLIENT`], which coxd gives,
    /// and the page says the rest.
    pub page: Option<&'static str>,
    /// The process that records it.
    pub by: Service,
}

impl Spec {
    /// The labels of a measurement of it whose values are `said`, in the
    /// order of its labels: each key with the value it is told as (see
    /// [`Label::value`]), which is [`OTHER`] for one that is not said.
    pub fn labelled<'a>(
        &self,
        said: &'a [&'a str],
        projects: &'a ProjectNames,
    ) -> impl Iterator<Item = (&'static str, Cow<'static, str>)> + 'a {
        self.labels.iter().enumerate().map(move |(at, label)| {
            (
                label.key,
                said.get(at)
                    .map_or(Cow::Borrowed(OTHER), |said| label.value(said, projects)),
            )
        })
    }
}

/// The process a line of the table says records its instrument: coxd,
/// unless the line ends in `by` and another.
macro_rules! by {
    () => {
        Service::Coxd
    };
    ($by:ident) => {
        Service::$by
    };
}

/// Declares the instruments of one kind as an enum, one variant for each
/// line, with what the table says of each.
macro_rules! kind {
    (
        $(#[$of:meta])*
        $kind:ident {$(
            $(#[$doc:meta])*
            $instrument:ident =
                $name:literal, $unit:ident $(($things:literal))?, [$($label:ident),*], $page:expr
                $(, by $by:ident)?;
        )*}
    ) => {
        $(#[$of])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $kind {
            $($(#[$doc])* $instrument,)*
        }

        impl $kind {
            /// Every one of them, in the order of their numbers.
            pub const ALL: &'static [Self] = &[$(Self::$instrument,)*];

            /// What the table says of it.
            #[must_use]
            pub const fn spec(self) -> &'static Spec {
                match self {
                    $(Self::$instrument => &Spec {
                        kind: Kind::$kind,
                        name: $name,
                        unit: Unit::$unit $(($things))?,
                        labels: &[$(&$label,)*],
                        page: $page,
                        by: by!($($by)?),
                    },)*
                }
            }
        }
    };
}

/// Declares [`Histogram`], [`Counter`] and [`Gauge`], and [`Instrument`],
/// which is any of them, so that the instruments and the table cannot
/// differ. Only a histogram has a name the page reports it by. A line
/// that ends in `by Window` is of an instrument the window records, and
/// every other of one coxd does (see [`Service`]).
macro_rules! instruments {
    (
        histograms {$(
            $(#[$histogram_doc:meta])*
            $histogram:ident = $histogram_name:literal, $histogram_unit:ident,
                [$($histogram_label:ident),*], $page:expr $(, by $histogram_by:ident)?;
        )*}
        counters {$(
            $(#[$counter_doc:meta])*
            $counter:ident = $counter_name:literal, $counter_unit:ident $(($counted:literal))?,
                [$($counter_label:ident),*] $(, by $counter_by:ident)?;
        )*}
        gauges {$(
            $(#[$gauge_doc:meta])*
            $gauge:ident = $gauge_name:literal, $gauge_unit:ident $(($held:literal))?,
                [$($gauge_label:ident),*] $(, by $gauge_by:ident)?;
        )*}
    ) => {
        kind! {
            /// A histogram of what coxd, or the phone's page, measured:
            /// recorded with [`Telemetry::record`], [`Telemetry::seconds`]
            /// or [`Telemetry::amount`].
            ///
            /// [`Telemetry::record`]: super::Telemetry::record
            /// [`Telemetry::seconds`]: super::Telemetry::seconds
            /// [`Telemetry::amount`]: super::Telemetry::amount
            Histogram {$(
                $(#[$histogram_doc])*
                $histogram = $histogram_name, $histogram_unit, [$($histogram_label),*], $page
                    $(, by $histogram_by)?;
            )*}
        }
        kind! {
            /// A counter of what happened in coxd: counted with
            /// [`Telemetry::count`], or added to with [`Telemetry::add`].
            ///
            /// [`Telemetry::count`]: super::Telemetry::count
            /// [`Telemetry::add`]: super::Telemetry::add
            Counter {$(
                $(#[$counter_doc])*
                $counter = $counter_name, $counter_unit $(($counted))?, [$($counter_label),*], None
                    $(, by $counter_by)?;
            )*}
        }
        kind! {
            /// A gauge of how much of something coxd has now: set with
            /// [`Telemetry::set`], where what it tells changes.
            ///
            /// [`Telemetry::set`]: super::Telemetry::set
            Gauge {$(
                $(#[$gauge_doc])*
                $gauge = $gauge_name, $gauge_unit $(($held))?, [$($gauge_label),*], None
                    $(, by $gauge_by)?;
            )*}
        }

        impl Instrument {
            /// Every instrument: the histograms, then the counters, then
            /// the gauges.
            pub const ALL: &'static [Self] = &[
                $(Self::Histogram(Histogram::$histogram),)*
                $(Self::Counter(Counter::$counter),)*
                $(Self::Gauge(Gauge::$gauge),)*
            ];
        }
    };
}

/// An instrument of any kind, as the documentation goes
/// through them all. coxd records by the kind's own type, so that it
/// cannot record on an instrument in another kind's way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Histogram(Histogram),
    Counter(Counter),
    Gauge(Gauge),
}

impl Instrument {
    /// What the table says of it.
    #[must_use]
    pub const fn spec(self) -> &'static Spec {
        match self {
            Self::Histogram(histogram) => histogram.spec(),
            Self::Counter(counter) => counter.spec(),
            Self::Gauge(gauge) => gauge.spec(),
        }
    }
}

impl From<Histogram> for Instrument {
    fn from(histogram: Histogram) -> Self {
        Self::Histogram(histogram)
    }
}

impl From<Counter> for Instrument {
    fn from(counter: Counter) -> Self {
        Self::Counter(counter)
    }
}

impl From<Gauge> for Instrument {
    fn from(gauge: Gauge) -> Self {
        Self::Gauge(gauge)
    }
}

instruments! {
    histograms {
        /// How long coxd took to have its answer to a phone's request:
        /// for the stream of events, until the stream opened.
        HttpDuration = "cox.phone.http.duration", Seconds, [ROUTE, STATUS], None;
        /// The size of an answer to a phone, as sent, packed if it was.
        HttpResponseSize = "cox.phone.http.response.size", Bytes, [ROUTE, STATUS], None;
        /// How long a phone's request waited for coxd's main loop to
        /// answer what it asked.
        AskWait = "cox.phone.ask.wait", Seconds, [ASK], None;
        /// The size of an event told to a phone.
        SseEventSize = "cox.phone.sse.event.size", Bytes, [TOLD], None;
        /// How long coxd took to write an event for a phone as JSON.
        SseEncodeDuration = "cox.phone.sse.encode.duration", Seconds, [TOLD], None;
        /// How many events waited behind the one coxd told a phone.
        SseQueue = "cox.phone.sse.queue", Count, [], None;
        /// How long coxd's main loop took over one thing it heard.
        HearDuration = "cox.daemon.hear.duration", Seconds, [EVENT], None;
        /// How long coxd's main loop took to settle after what it heard,
        /// as listing the chats again for the windows and the phones.
        SettleDuration = "cox.daemon.settle.duration", Seconds, [], None;
        /// How late coxd's one thread came back to a timer.
        LoopLag = "cox.daemon.loop.lag", Seconds, [], None;
        /// How long coxd took to read a closed chat as it was opened.
        ChatReadDuration = "cox.daemon.chat.read.duration", Seconds, [PROJECT], None;
        /// How many entries a closed chat held as it was opened.
        ChatReadEntries = "cox.daemon.chat.read.entries", Count, [PROJECT], None;
        /// How long coxd had run as it stopped.
        RunDuration = "cox.daemon.run.duration", LongSeconds, [], None;
        /// How long a turn of an agent took, from the line it was sent
        /// until it ended.
        TurnDuration = "cox.agent.turn.duration", LongSeconds, [PROJECT, ENDED, ROLE], None;
        /// How long a turn of an agent took without what it waited for the
        /// human and for subagents.
        TurnWork = "cox.agent.turn.work", LongSeconds, [ROLE], None;
        /// How long after a turn's line the agent first said or did
        /// something.
        TurnFirstOutput = "cox.agent.turn.first_output", LongSeconds, [PROJECT], None;
        /// How long a tool call of an agent took.
        ToolDuration = "cox.agent.tool.duration", LongSeconds, [TOOL], None;
        /// How long an agent waited for the human to answer what it
        /// asked.
        HumanWait = "cox.agent.ask.wait", LongSeconds, [PROJECT, ASKED, ANSWERED], None;
        /// How full an agent's context was, each time the agent told it.
        ContextUsed = "cox.agent.context.used", Share, [PROJECT], None;
        /// How long an agent took to start, from when Cox started it
        /// until its session opened.
        StartDuration = "cox.agent.start.duration", LongSeconds, [PROJECT, OPENED], None;
        /// How long coxd took to measure what a kind of what Cox keeps
        /// holds on disk.
        DiskMeasureDuration = "cox.daemon.disk.measure.duration", LongSeconds, [KEPT], None;
        /// How long a program coxd ran and waited for took.
        ProcessDuration = "cox.daemon.process.duration", LongSeconds,
            [PROGRAM, PROCESS_ENDED], None;
        /// How long a subagent lasted, from when an agent opened it until
        /// it was marked done.
        SubagentDuration = "cox.subagent.duration", LongSeconds, [PROJECT, RESOLVED_BY], None;
        /// How long a trigger's run took, from when it started until its
        /// result was known.
        TriggerRunDuration = "cox.trigger.run.duration", LongSeconds, [RUN_BY, CHECK], None;
        /// How long the CI of a pull request ran, as coxd saw it.
        CiDuration = "cox.ci.duration", LongSeconds, [CI], None;
        /// How long after the page was asked for a cold start reached
        /// each phase.
        PageColdStart = "cox.phone.page.cold_start", Seconds, [CLIENT, COLD_PHASE], Some("cold");
        /// How long the browser took to fetch a file of the page.
        PageResourceDuration = "cox.phone.page.resource.duration", Seconds,
            [CLIENT, FILE], Some("resource");
        /// How long the browser took to have a file of the page, by where
        /// it had it from.
        PageResourceSource = "cox.phone.page.resource.source", Seconds,
            [CLIENT, SOURCE_OF_FILE], Some("source");
        /// How long after the tap the opening of a chat reached each
        /// phase.
        PageChatOpen = "cox.phone.page.chat_open", Seconds, [CLIENT, OPEN_PHASE], Some("open");
        /// How long after the page came back from behind another app it
        /// reached each phase.
        PageResume = "cox.phone.page.resume", Seconds, [CLIENT, RESUME_PHASE], Some("resume");
        /// How long the page's script took over one draw.
        PageDrawDuration = "cox.phone.page.draw.duration", Seconds, [CLIENT, VIEW], Some("draw");
        /// How long from the start of a draw until the browser had
        /// painted it.
        PageDrawToPaint = "cox.phone.page.draw.to_paint", Seconds, [CLIENT, VIEW], Some("paint");
        /// How long the page took to parse an event.
        PageSseParseDuration = "cox.phone.page.sse.parse.duration", Seconds,
            [CLIENT, HEARD], Some("sse_parse");
        /// How late a timer of the page's thread fired: the most in each
        /// report.
        PageLag = "cox.phone.page.lag", Seconds, [CLIENT], Some("lag");
        /// How many pixels a draw of the page was wider than the screen,
        /// each time it came to be by another number: a page that fits
        /// tells none.
        PageOverflow = "cox.phone.page.overflow", Count, [CLIENT, VIEW], Some("overflow");
        /// How small the browser showed a draw of the page, of its own
        /// size, each time it came to shrink it to another: a page shown
        /// at its own size tells none.
        PageScale = "cox.phone.page.scale", Share, [CLIENT, VIEW], Some("scale");
        /// How long the window's thread was busy, each time it was for a
        /// tenth of a second or more: nothing on the window moved then.
        WindowBusy = "cox.window.busy.duration", Seconds, [], None, by Window;
        /// How long work Cox times by name kept the window's thread, each
        /// time it did for a tenth of a second or more.
        WindowWork = "cox.window.work.duration", Seconds, [WORK], None, by Window;
        /// How long the window's thread stuck, each time it did for three
        /// seconds or more, told once it was free.
        WindowHang = "cox.window.hang.duration", Stuck, [], None, by Window;
        /// How long the window took to draw itself, from when it started
        /// to lay itself out until it had painted, before the picture
        /// went to the screen.
        WindowDraw = "cox.window.draw.duration", Seconds, [], None, by Window;
        /// How long a page of the stage took to paint after the wheel
        /// first turned on it since its last picture.
        WheelWait = "cox.window.page.wheel.wait", Seconds, [], None, by Window;
        /// How long the window took to answer a page of the stage that
        /// asked for a `cox:` address.
        AddressDuration = "cox.window.address.duration", Seconds, [ADDRESS, SERVED], None,
            by Window;
    }
    counters {
        /// How often coxd started.
        Starts = "cox.daemon.starts", Things("{start}"), [];
        /// How many chats were cut off as coxd stopped.
        Resumes = "cox.daemon.resumes", Things("{chat}"), [PROJECT, RESUMED];
        /// How often coxd logged a warning, an error or a panic.
        Logged = "cox.daemon.logged", Things("{line}"), [LOGGED, SOURCE];
        /// How often coxd could not keep something in its store.
        StoreFailures = "cox.daemon.store.failures", Things("{failure}"), [NOT_KEPT];
        /// How often coxd sent its telemetry.
        TelemetrySends = "cox.daemon.telemetry.sends", Things("{send}"), [SIGNAL, SENT];
        /// How long the turns of agents took, by what the time went to.
        TurnTime = "cox.agent.turn.time", LongSeconds, [ROLE, SPENT];
        /// How many tool calls of agents ended.
        ToolCalls = "cox.agent.tool.calls", Things("{call}"), [PROJECT, TOOL, RESULT, ROLE];
        /// How often an agent asked permission, or questions.
        Asks = "cox.agent.asks", Things("{ask}"), [PROJECT, ASKED, ANSWERS, ROLE];
        /// How many tokens the turns of agents spent.
        Tokens = "cox.agent.tokens", Things("{token}"), [PROJECT, TOKEN, ROLE];
        /// What the sessions of agents cost.
        Cost = "cox.agent.cost", Dollars, [PROJECT, ROLE];
        /// How often an agent compacted its context.
        Compactions = "cox.agent.compactions", Things("{compaction}"), [PROJECT, TRIGGER, RESULT];
        /// How often an agent did not start.
        StartFailures = "cox.agent.start.failures", Things("{failure}"), [PROJECT];
        /// How often an agent asked for a subagent.
        SubagentOpens = "cox.subagent.opens", Things("{subagent}"),
            [PROJECT, WHERE, SKETCH, WORKTREE, OPENING];
        /// How often an agent asked for a subagent with `agent`, by who
        /// the chat that asked is.
        Handovers = "cox.subagent.handovers", Things("{handover}"), [ROLE];
        /// How many bytes agents wrote as they asked for subagents.
        HandoverSize = "cox.subagent.handover.size", Bytes, [ROLE, PART];
        /// How many places in the code agents named as they asked for
        /// subagents.
        HandoverPlaces = "cox.subagent.handover.places", Things("{place}"), [ROLE];
        /// How many tool calls the turns of agents had ended as they
        /// asked for subagents.
        HandoverLeadCalls = "cox.subagent.handover.lead.calls", Things("{call}"), [ROLE, DID];
        /// How long the turns of agents had run as they asked for
        /// subagents.
        HandoverLeadDuration = "cox.subagent.handover.lead.duration", LongSeconds, [ROLE];
        /// How many lines subagents were sent after the one that opened
        /// them.
        SubagentLines = "cox.subagent.lines", Things("{line}"), [ROLE, FROM];
        /// How often a trigger started to run on what happened in a chat.
        TriggerFires = "cox.trigger.fires", Things("{fire}"), [PROJECT, ON, RUN_BY, SCOPE];
        /// How often a schedule that opens a chat was due.
        ScheduleRuns = "cox.schedule.runs", Things("{run}"), [PROJECT, SCHEDULED];
        /// How often a wake of the standing thread was due.
        StandingWakes = "cox.standing.wakes", Things("{wake}"), [WOKEN_BY, WAKE];
        /// How many turns of the standing thread ended.
        StandingTurns = "cox.standing.turns", Things("{turn}"), [CAME];
        /// How often the CI of a pull request ended.
        CiEnds = "cox.ci.ends", Things("{run}"), [PROJECT, CI, CI_TOLD];
        /// How often Cox ran `gh`.
        GhCalls = "cox.gh.calls", Things("{call}"), [GH, GH_RESULT];
        /// How many pushes Cox sent to the phones.
        PushSends = "cox.push.sends", Things("{push}"), [PUSHED];
        /// How often news was not pushed to the phones.
        PushHeld = "cox.push.held", Things("{push}"), [HELD_BACK];
        /// How often Cox asked something of the coxd of another machine.
        MachineAsks = "cox.machine.asks", Things("{ask}"), [MACHINE_ASK];
        /// How often a page of the stage took long enough to paint after
        /// the wheel turned for the human to see it stuck.
        PageStuck = "cox.window.page.stuck", Things("{wait}"), [], by Window;
        /// How often the window sent its telemetry.
        WindowTelemetrySends = "cox.window.telemetry.sends", Things("{send}"), [SIGNAL, SENT],
            by Window;
    }
    gauges {
        /// How many projects coxd knows.
        Projects = "cox.daemon.projects", Things("{project}"), [];
        /// How many chats have an agent that runs.
        Chats = "cox.daemon.chats", Things("{chat}"), [PROJECT, STANDS];
        /// When coxd last started. Each start sets another value, which is
        /// how starts are counted with no zero told at a restart.
        StartedAt = "cox.daemon.started_at", Moment, [];
        /// When coxd last stopped for each reason, as it stopped, or, for
        /// one that stopped without saying so, as the next started.
        StoppedAt = "cox.daemon.stopped_at", Moment, [STOPPED];
        /// How much what Cox keeps holds on disk.
        DiskSize = "cox.daemon.disk.size", Stored, [KEPT];
        /// How many subagents are at work.
        SubagentsAtWork = "cox.subagents.at_work", Things("{subagent}"), [PROJECT];
        /// How many wakes the standing thread booked that have not gone.
        BookedWakes = "cox.standing.wakes.booked", Things("{wake}"), [];
        /// How many pull requests Cox reads.
        Pulls = "cox.pulls", Things("{pull}"), [PROJECT, PULL, CHECKS];
        /// How many other machines the settings list.
        Machines = "cox.machines", Things("{machine}"), [MACHINE];
        /// How many chats on other machines are owed an order not taken.
        MachineOrders = "cox.machine.orders.waiting", Things("{chat}"), [];
        /// When the window last started, told once it came to coxd. Each
        /// start sets another value, which is how starts are counted: a
        /// window starts again too often for a counter that counts one
        /// in each run to tell them.
        WindowStartedAt = "cox.window.started_at", Moment, [REACHED], by Window;
        /// How long the window that runs took to come to coxd as it
        /// started.
        DaemonWait = "cox.window.daemon.wait", LongSeconds, [REACHED], by Window;
        /// When the window's thread was last seen stuck for three seconds
        /// or more, set while it is stuck. Each hang sets another value,
        /// which is how hangs are counted, one that ends as the human
        /// quits Cox too.
        WindowHungAt = "cox.window.hung_at", Moment, [], by Window;
    }
}

impl Histogram {
    /// The histogram the phone's page reports as `said`, if it reports
    /// one so.
    #[must_use]
    pub fn reported(said: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|histogram| histogram.spec().page == Some(said))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn told(spec: &Spec, said: &[&str], projects: &ProjectNames) -> Vec<(&'static str, String)> {
        spec.labelled(said, projects)
            .map(|(key, value)| (key, value.into_owned()))
            .collect()
    }

    #[test]
    fn a_route_is_its_pattern_whatever_the_path_names() {
        assert_eq!(route("/"), "/");
        assert_eq!(route("/events"), "/events");
        assert_eq!(route("/media/12/shot.png"), "/media/*");
        assert_eq!(route("/map/api/map/use"), "/map/api/*");
        assert_eq!(route("/map/app.js"), "/map/*");
        assert_eq!(route("/trace/api/trace/app%2Forder"), "/trace/api/*");
        assert_eq!(route("/trace/api/trace"), "/trace/api/*");
        assert_eq!(route("/trace/timeline.js"), "/trace/*");
        assert_eq!(
            route("/contract/api/contract/shop%2Forder"),
            "/contract/api/*"
        );
        assert_eq!(route("/contract/matrix.js"), "/contract/*");
        assert_eq!(route("/pair"), "/pair");
        assert_eq!(route("/pair/the-secret"), "/pair/*");
        assert_eq!(route("/habits.js"), "/habits.js");
        assert_eq!(route("/habits.css"), "/habits.css");
        assert_eq!(route("/bubbles.js"), "/bubbles.js");
        assert_eq!(route("/wp-login.php"), OTHER);
    }

    #[test]
    fn a_label_tells_a_value_it_does_not_list_as_other() {
        let none = ProjectNames::default();
        assert_eq!(
            told(Histogram::HttpDuration.spec(), &["/media/*", "418"], &none),
            [
                ("route", "/media/*".to_owned()),
                ("status", OTHER.to_owned())
            ]
        );
        assert_eq!(
            told(
                Histogram::HttpDuration.spec(),
                &["/habits.js", "304"],
                &none
            ),
            [
                ("route", "/habits.js".to_owned()),
                ("status", "304".to_owned())
            ]
        );
        assert_eq!(
            told(Histogram::AskWait.spec(), &[], &none),
            [("ask", OTHER.to_owned())]
        );
    }

    #[test]
    fn a_project_is_told_by_its_name_only_when_coxd_knows_it() {
        let spec = Histogram::ChatReadDuration.spec();
        let known = ProjectNames::named(["cox", "untitled-1", ""]);
        let project = |said, projects| told(spec, &[said], projects)[0].1.clone();
        assert_eq!(project("cox", &known), "cox");
        assert_eq!(project("untitled-1", &known), "untitled-1");
        assert_eq!(project("Cox", &known), OTHER);
        assert_eq!(project("/Users/me/cox", &known), OTHER);
        assert_eq!(project("", &known), OTHER);
        assert_eq!(project("cox", &ProjectNames::default()), OTHER);
        assert!(known.are(["cox", "untitled-1", ""]));
        assert!(!known.are(["cox"]));
    }

    #[test]
    fn the_page_reports_only_the_instruments_it_measures() {
        assert_eq!(Histogram::reported("cold"), Some(Histogram::PageColdStart));
        assert_eq!(Histogram::reported("cox.phone.http.duration"), None);
        assert_eq!(Histogram::reported("nothing"), None);
    }

    #[test]
    fn every_instrument_has_a_name_of_its_own_and_the_page_says_its_own_by_client() {
        assert_eq!(
            Instrument::ALL.len(),
            Histogram::ALL.len() + Counter::ALL.len() + Gauge::ALL.len()
        );
        let names: BTreeSet<_> = Instrument::ALL
            .iter()
            .map(|instrument| instrument.spec().name)
            .collect();
        assert_eq!(names.len(), Instrument::ALL.len());
        let said: Vec<_> = Instrument::ALL
            .iter()
            .filter_map(|instrument| instrument.spec().page)
            .collect();
        assert_eq!(said.iter().collect::<BTreeSet<_>>().len(), said.len());
        for instrument in Instrument::ALL {
            let spec = instrument.spec();
            assert_eq!(
                spec.page.is_some(),
                spec.labels.first() == Some(&&CLIENT),
                "{}",
                spec.name
            );
            let keys: BTreeSet<_> = spec.labels.iter().map(|label| label.key).collect();
            assert_eq!(keys.len(), spec.labels.len(), "{}", spec.name);
        }
    }

    #[test]
    fn an_instrument_is_of_the_kind_its_type_says() {
        assert_eq!(Histogram::RunDuration.spec().kind, Kind::Histogram);
        assert_eq!(Counter::Starts.spec().kind, Kind::Counter);
        assert_eq!(Gauge::Projects.spec().kind, Kind::Gauge);
        assert_eq!(
            Instrument::from(Counter::Starts).spec().name,
            "cox.daemon.starts"
        );
    }

    #[test]
    fn the_window_records_the_instruments_named_for_it_and_coxd_the_rest() {
        for instrument in Instrument::ALL {
            let spec = instrument.spec();
            let by = if spec.name.starts_with("cox.window.") {
                Service::Window
            } else {
                Service::Coxd
            };
            assert_eq!(spec.by, by, "{}", spec.name);
        }
        assert_eq!(Service::Window.name(), "cox-window");
    }

    #[test]
    fn no_gauge_is_in_the_unit_prometheus_names_a_ratio_by() {
        for gauge in Gauge::ALL {
            let spec = gauge.spec();
            assert_ne!(spec.unit.name(), "1", "{}", spec.name);
        }
    }

    #[test]
    fn the_documentation_lists_every_instrument_with_its_kind_its_unit_and_labels() {
        let documentation = include_str!("../../../../docs/configuration.md");
        let listed: Vec<_> = documentation
            .lines()
            .filter(|line| line.starts_with("| `cox."))
            .collect();
        assert_eq!(listed.len(), Instrument::ALL.len());
        for instrument in Instrument::ALL {
            let spec = instrument.spec();
            let labels: Vec<_> = spec
                .labels
                .iter()
                .map(|label| format!("`{}`", label.key))
                .collect();
            let labels = if labels.is_empty() {
                "none".to_owned()
            } else {
                labels.join(", ")
            };
            let row = format!(
                "| `{}` | {} | {} | {labels} |",
                spec.name,
                spec.kind.name(),
                spec.unit.name()
            );
            assert!(
                listed.iter().any(|line| line.starts_with(&row)),
                "docs/configuration.md does not list {row}"
            );
        }
    }

    #[test]
    fn a_unit_takes_only_what_a_measurement_can_be() {
        assert!(Unit::Seconds.takes(0.0));
        assert!(Unit::Seconds.takes(1.5));
        assert!(!Unit::Seconds.takes(-1.0));
        assert!(!Unit::Seconds.takes(f64::NAN));
        assert!(!Unit::Seconds.takes(f64::INFINITY));
        assert!(!Unit::Seconds.takes(86_400.0));
        assert!(Unit::Bytes.takes(400_000.0));
    }

    #[test]
    fn a_share_is_of_a_whole() {
        assert!(Unit::Share.takes(0.0));
        assert!(Unit::Share.takes(1.0));
        assert!(!Unit::Share.takes(1.5));
        assert_eq!(Unit::Share.buckets().last(), Some(&1.0));
        assert!(Unit::Share.buckets().is_sorted());
    }

    #[test]
    fn the_labels_list_the_kinds_of_tool_and_the_ways_a_turn_ends() {
        use cox_core::store::Ended;
        let none = ProjectNames::default();
        for kind in cox_acp::ToolKind::ALL {
            assert_eq!(TOOL.value(kind.name(), &none), kind.name());
        }
        for how in [
            Ended::Done,
            Ended::Stopped,
            Ended::TooLong,
            Ended::TooManyRequests,
            Ended::Refused,
            Ended::Failed,
            Ended::Limited,
            Ended::Closed,
            Ended::Other,
        ] {
            assert_eq!(ENDED.value(how.word(), &none), how.word());
        }
    }

    #[test]
    fn the_labels_list_the_roles_of_a_chat() {
        use crate::chat::handover::Role;
        let none = ProjectNames::default();
        let words: Vec<_> = Role::EACH.iter().map(|role| role.word()).collect();
        assert_eq!(words, ROLE.listed());
        assert_eq!(ROLE.value(Role::Guest.word(), &none), OTHER);
    }

    #[test]
    fn the_labels_list_what_a_turn_s_time_went_to() {
        use crate::chat::waits::TimeOn;
        let words: Vec<_> = TimeOn::EACH.iter().map(|on| on.word()).collect();
        assert_eq!(words, SPENT.listed());
    }

    #[test]
    fn the_labels_list_what_a_tool_call_did() {
        use crate::chat::handover::Did;
        let none = ProjectNames::default();
        let words: Vec<_> = Did::EACH.iter().map(|did| did.word()).collect();
        let listed: Vec<_> = DID.listed().iter().copied().chain([OTHER]).collect();
        assert_eq!(words, listed);
        for did in Did::EACH {
            assert_eq!(DID.value(did.word(), &none), did.word());
        }
    }

    #[test]
    fn the_labels_list_who_sends_a_subagent_a_line() {
        use crate::chat::handover::Line;
        let words: Vec<_> = Line::EACH.iter().map(|line| line.word()).collect();
        assert_eq!(words, FROM.listed());
    }

    #[test]
    fn the_labels_list_the_ways_a_window_reaches_coxd() {
        use crate::daemon::client::Reached;
        let none = ProjectNames::default();
        for reached in [
            Reached::Joined,
            Reached::Started,
            Reached::Replaced,
            Reached::Waited,
        ] {
            assert_eq!(REACHED.value(reached.word(), &none), reached.word());
        }
    }

    #[test]
    fn a_hang_is_told_within_half_a_second_from_three_seconds_on() {
        let buckets = Unit::Stuck.buckets();
        assert!(buckets.is_sorted());
        let bounds: Vec<f64> = [3.0].into_iter().chain(buckets).collect();
        for pair in bounds.windows(2).filter(|pair| pair[1] <= 6.0) {
            assert!(pair[1] - pair[0] <= 0.5, "{pair:?}");
        }
        for pair in bounds.windows(2).filter(|pair| pair[1] <= 10.0) {
            assert!(pair[1] - pair[0] <= 1.0, "{pair:?}");
        }
        assert!(bounds.iter().any(|bound| *bound >= 60.0));
        assert_eq!(Unit::Stuck.name(), "s");
        assert!(Unit::Stuck.takes(3600.0));
    }

    #[test]
    fn a_long_time_fits_where_a_short_one_is_left_out() {
        let hours = 3.0 * 3600.0;
        assert!(!Unit::Seconds.takes(hours));
        assert!(Unit::LongSeconds.takes(hours));
        assert!(!Unit::LongSeconds.takes(f64::INFINITY));
        let buckets = Unit::LongSeconds.buckets();
        assert!(buckets.first().is_some_and(|least| *least < 1.0));
        assert!(buckets.last().is_some_and(|most| *most > hours));
        assert!(buckets.is_sorted());
        assert_eq!(Unit::LongSeconds.name(), Unit::Seconds.name());
    }
}
