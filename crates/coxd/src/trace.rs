//! Traces of a project: what its parts did, step by step, and what each
//! believed meanwhile, against what was true, read from the folder of the
//! contract a trace is a run of, or else from `traces`, in the project's
//! folder and in each repository's (see [`crate::shelf`]), for the Trace
//! page, on the stage and on the phone, and for `show_trace`. A trace is
//! a file of one of three forms, each read into the one [`Trace`] the page draws:
//!
//! - Cox's own, `<name>.json`, which an agent writes from a test's log or
//!   a history (see [`cox`]);
//! - ITF, `<name>.itf.json`, as Quint and Apalache write it, drawn as
//!   its variables (see [`itf`]);
//! - ITF seen through a lens, `<name>.lens.json` beside it, or a lens of
//!   the folder that names it with `for`, drawn as a Cox trace is (see
//!   [`lens`]).
//!
//! A trace is named by its file, without what it ends in, after its
//! contract's name and `/` for a run of one, as `order/normal`, and first
//! its repository's and `/` for a repository's, as `cox/order/normal`. Unlike a map, a chat that works in a worktree Cox made
//! has its repository's traces as the worktree has them, so that an
//! agent shows the trace it just wrote on its branch.
//!
//! Every rule is here, behind [`any`], [`listed`] and [`told`]: the page
//! draws what it is told and judges nothing, so that the stage, the
//! phone and the agent are told the same. No trace is conformant unless
//! its file, or its lens, says so. What a check against a contract
//! found ([`crate::check`]) is read from the file the check wrote, and
//! told beside that verdict, never in its place.
//!
//! - [`drawn`] is the one shape, and what is worked out of a trace read.
//!
//! How its files are found is [`crate::named`]'s, and what a trace
//! points at on the Map and in the code [`crate::refs`]'s, which
//! contracts share.

mod binding;
mod checked;
mod cox;
mod drawn;
mod history;
mod itf;
mod lens;
mod sides;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cox_core::address::percent_encoded;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

pub(crate) use self::binding::{
    Believed, Binding, Carried, Clock, Judges, Lost, Observations, Observed, Own, Telling,
};
#[cfg(test)]
pub(crate) use self::binding::{Seen, ViewWords, Words};
pub(crate) use self::checked::{
    Against, CheckFile, CheckOfSeveral, Exercise, Finding, FindingIs, Found, GivenFrom,
    GivenJudged, Met, Recorded, Ruled, Said as CheckSaid, Through, Timed, WayJudged, Written,
    before as check_before, file_of as check_file, folded as check_folded, sha256,
    text as check_text, who as check_who,
};
use self::checked::{CHECK, Hashed};
pub(crate) use self::cox::{AboutSaid, At, TimeSaid};
pub use self::drawn::{
    About, Band, BandKind, Cell, Check, Effect, Form, Glimpse, Is, Judged, Link, Mark, Message,
    Noted, OfParty, Place, Row, Said, Source, Stands, Step, Time, Trace, Verdict,
};
pub use self::sides::{Beside, Doubt, OfContract, OfSide, Paired, Side, Which};
use crate::contract::{EVIDENCE_BEFORE, OfPattern, Patternless, Unbound};
use crate::named::{Project, stamp, stats, tagged};
use crate::pattern;
use crate::refs;
use crate::shelf::{Holds, Home, Shelf, TRACES};

/// What a lens's file ends in.
const LENS: &str = ".lens.json";
/// What an ITF trace's file ends in.
const ITF: &str = ".itf.json";

/// The Trace page's files, by their paths within it, built into Cox: the
/// stage serves them at `cox://trace/`, the phone at `/trace/`.
pub const PAGE: &[(&str, &[u8])] = &[
    (
        "plugin.json",
        include_bytes!("../../cox/plugins/trace/plugin.json"),
    ),
    (
        "index.html",
        include_bytes!("../../cox/plugins/trace/index.html"),
    ),
    (
        "trace.css",
        include_bytes!("../../cox/plugins/trace/trace.css"),
    ),
    ("app.js", include_bytes!("../../cox/plugins/trace/app.js")),
    ("list.js", include_bytes!("../../cox/plugins/trace/list.js")),
    (
        "timeline.js",
        include_bytes!("../../cox/plugins/trace/timeline.js"),
    ),
    (
        "detail.js",
        include_bytes!("../../cox/plugins/trace/detail.js"),
    ),
    (
        "sides.js",
        include_bytes!("../../cox/plugins/trace/sides.js"),
    ),
    // The figure of a run of a pattern, the Contracts page's own.
    (
        "run.js",
        include_bytes!("../../cox/plugins/contract/run.js"),
    ),
    (
        "run.css",
        include_bytes!("../../cox/plugins/contract/run.css"),
    ),
];

/// How a trace and a lens are written, as the agent is told when it names
/// a trace there is none of, or one that does not read.
pub const FORMAT: &str = r#"A trace is a file `<name>.json`, written by hand from a test's log or a history, or `<name>.itf.json`, ITF as Quint or Apalache write it, read as it is. Where it goes is what it is a trace of, in the project's folder or in a repository's:

- A run of one contract goes in that contract's folder, `contracts/<contract>/runs/`, and is named `<contract>/<name>`.
- Any other trace, of no contract or of several, goes in `traces/`, and is named `<name>`.

A trace by hand:

{
  "title": "Order placed, its answer lost",
  "about": { "source": "fault_injection", "cause": "The proxy drops the first answer.", "commit": "3a4fe4ef" },
  "time": { "unit": "ms" },
  "actors": [
    { "id": "client", "name": "Shop page", "place": "browser" },
    { "id": "api", "name": "Orders API", "place": "server", "see": [{ "node": "orders" }] }
  ],
  "facts": [{ "id": "order", "name": "Order for key k1", "effect": "commit", "state": "orders" }],
  "start": { "truth": { "order": "absent" } },
  "steps": [
    { "id": "sent", "by": "client", "does": "POST /orders", "at": [997, 1003],
      "sends": [{ "id": "req1", "to": "api", "says": "POST /orders" }],
      "believes": { "order": { "pending": { "until": 6000 } } } },
    { "by": "api", "does": "COMMIT order o1", "at": 1008, "receives": "req1",
      "truth": { "order": "placed" }, "believes": { "order": "placed" },
      "sends": [{ "id": "res1", "to": "client", "says": "201 Created" }],
      "see": [{ "code": "src/orders/service.ts:88" }] },
    { "does": "the proxy drops the answer", "at": [1013, 1016], "loses": "res1" },
    { "id": "timeout", "by": "client", "does": "time out", "at": 6000,
      "believes": { "order": { "unknown": { "until": 36000, "why": "no answer to req1" } } } }
  ],
  "verdict": { "is": "inconclusive", "at": "timeout", "reason": "The run ends before the client retries." }
}

- `actors` are the lanes, in order; `place` is where one runs, a place of the map or any name: a message between two places crosses a boundary. `facts` are what the trace is about: each has a truth, and each actor a belief of it. `effect` is `commit` or `irreversible`: every change of that fact's truth is marked so.
- A step is what one actor did at once (`by`), or what the world did (no `by`, as a loss or an expiry). It says only what it changed. Step 0 is the start; the first of `steps` is step 1. `id` names a step, for `verdict.at` and `show_trace`.
- `truth`: `{fact: value}`, values texts in your own words, `null` for none. `believes`: what the step's own actor now believes, `{fact: belief}`; a belief changes only at a step of its actor, as it receives, times out or reads. A belief is the truth's value as the actor has it (drawn as agreeing while it equals the truth at the same step, as differing while not), `{"pending": {"until", "why"}}` while it waits, `{"unknown": {"until", "why"}}` when it cannot tell, or `null`. `start.believes` is `{actor: {fact: belief}}`.
- Messages: `sends: [{id, to, says, retries}]` at the sender's step, `receives: <id>` at a later step of the actor it is to, `loses: <id>` at the step it is lost. A message sent again is a message of its own that `retries` the first.
- `at`: a number in `time.unit` (`ms`, `s`, `us`, `ns` or `tick`; `ms` unless given), or `[earliest, latest]`; or RFC 3339 texts throughout. `until` is a deadline in the same.
- `see`, on an actor, a fact or a step: `{"node": id}`, `{"line": [from, to]}`, `{"state": id}`, `{"place": id}` of the map `map` names (the project's first unless given), or `{"code": "path:line"}` from the folder that holds `traces` and `contracts`. A node or a line is a link that opens the map there; a state or a place is named as the map names it, with no link.
- `about.source`: `model_check`, `fault_injection`, `test`, `history` or `hand`; `made` is when, as RFC 3339.
- `verdict.is`: `conformant`, `non_conformant` or `inconclusive`, with a `reason`, and `at`, a step's number or id. Say `inconclusive` when it cannot be told; leave `verdict` out when nothing judged the trace.

A run of a contract that names a `pattern` says only what happened, and Cox makes the steps, the messages, the beliefs, the binding and the verdict from it. Of `idempotent-retry`:

{
  "title": "The answer is lost, and the client sends again",
  "run_of": "place-order",
  "about": { "source": "fault_injection" },
  "events": [
    { "at": 0, "event": "sent", "n": 1 },
    { "at": 3, "event": "handled", "n": 1, "how": "ran", "counts": { "order": 1, "receipt": 1 }, "answer": "201 order o1" },
    { "at": 5, "event": "answer_lost", "n": 1, "how": "silent" },
    { "at": 10000, "event": "gave_up", "n": 1 },
    { "at": 10000, "event": "sent", "n": 2 },
    { "at": 10003, "event": "handled", "n": 2, "how": "kept", "counts": { "order": 1, "receipt": 1 }, "answer": "201 order o1" },
    { "at": 10006, "event": "answered", "n": 2 }
  ]
}

- `run_of` is the contract; `n` the send an event is about, from 1. `event` is `sent` (with the `intent` it is of and the terminal it is sent `from`, each counted from 1 and 1 unless given, and the `body`, if it is told), `request_lost`, `request_doubled`, `handled` (`how` is `ran`, or `kept` when the server gave the answer it kept; `counts` is how many of each thing the contract counts there are afterwards, of all intents together, read back), `answer_lost` (`how` is `closed` when the server saw the client gone, or `silent`), `answered`, `gave_up`, or `counted` (a last reading of the `counts`, with no `n`). `at`, `note` and `see` are as on a step.
- Each property of the contract is judged by the `counts`, and the verdict is the worst of them. Say only what was observed: a run that ends before the client has an answer shows nothing but what it broke already, and which scenario it is of follows from what happened in it.

A lens, `<name>.lens.json`, draws the ITF trace `<name>.itf.json` beside it, and those of its folder `for` names (`*` for any characters), as lanes. It has the same `title`, `about`, `map`, `actors`, `facts` and `verdict`, with paths into each state where a trace has steps:

{
  "for": ["order-*"],
  "title": "Order with an idempotency key",
  "time": { "path": "clock", "unit": "s" },
  "steps": { "by": { "clientSend": "client", "clientTimeout": "client", "apiHandle": "api" } },
  "actors": [
    { "id": "client", "place": "browser", "believes": { "order": {
        "path": ["client", "view"], "until": ["client", "deadline"],
        "values": { "Idle": null, "Waiting": { "pending": {} }, "Unknown": { "unknown": {} }, "Placed": "placed" } } } },
    { "id": "api", "place": "server" }
  ],
  "facts": [{ "id": "order", "effect": "commit", "path": "placed", "values": { "0": "absent", "1": "placed" } }],
  "messages": { "path": "network", "from": ["src"], "to": ["dst"], "says": ["kind"], "lost_by": ["dropMessage"] },
  "verdict": { "path": "placed",
    "values": { "1": { "is": "conformant", "reason": "The key holds one order." } },
    "otherwise": { "is": "non_conformant", "reason": "The key holds no order, or more than one." } }
}

- A path is a variable's name, or a list of it and keys: a text for a record's field or a map's key, a number for an index, `"value"` for what a variant holds.
- `values` gives a value, written as Quint writes it (`0`, `Waiting`, `Some(3)`), its word in the trace: a truth value for a fact, a belief for `believes`. A value it does not name stands for itself.
- `steps.by` gives the actor of each action (`mbt::actionTaken`, or the value at `steps.label`); the world takes the others.
- `messages.path` is the set or list of messages in flight: one that appears is sent, one that goes is received, or lost at an action of `lost_by`.
- `verdict` is `{is, reason}` as a trace says it, or is read at the last state from `path`: its value's entry of `values`, else `otherwise`, else inconclusive.
- Step 0 is the first state, labelled `start` whatever its action is called. With no `title`, and with no lens, the trace is titled by its `#meta.description`, unless that is a tool's stamp (`Created by …`), else by its name. What its `#meta` says is shown under its own keys, as `#meta.source`.

A trace, or the lens of an ITF trace, may say `contract`: the contract of `contracts` it is a run of, and how its words are the contract's, or a list of such bindings, one for each asking party. `check_contract`, or `cox --check <name>` in a shell, then checks it against that contract and writes `<name>.check.json` beside it, which the page shows under the trace's own verdict; `check_contract` answers how a binding is written for a trace that says none. A history, JSON Lines of a header line and a step, or an event of a run, a line, is taken in as a trace by `check_contract` with `history`.
"#;

/// How a trace is bound to a contract, as a check that cannot be made
/// for want of a binding that fits is answered.
pub const BINDING: &str = r#"A trace is checked against the contract its `contract` key names: a key of a trace by hand, of a history's header, or of the lens of an ITF trace.

"contract": {
  "name": "order",
  "state": { "fact": "order", "none": "absent", "values": { "o1 placed": "placed" } },
  "view": { "of": "client", "none": "none", "unknown": "unknown", "values": { "shown": "placed" } },
  "events": {
    "place": { "does": ["POST /orders", "clientSend"] },
    "retry": { "does": "retry *" },
    "lost-answer": { "loses": "answer" },
    "lost-request": { "loses": "request" }
  },
  "verdict_for": ["one-order-per-key"]
}

- `name` is the contract, as `show_contract` names it; a repository's trace names its repository's contract without the repository's name too.
- `state.fact` is the fact of the trace whose truth is the contract's state. A truth's value is a state's id, or `values` gives it one; `none` is the state of a truth of `null`.
- `view.of` is the asking party: the actor whose belief of that fact is the contract's view. A claim is a view's id, or `values` gives it one; `none` is the view of a belief of `null`, `unknown` the view of a belief that is `unknown`. A `pending` belief is no view: it says a request is in flight.
- `events` says how the trace shows each event of the contract, a fault as well as an operation. `does` is what the step that takes it is called (a step's `does`, the action in ITF), whole, `*` for any run of characters, one or a list. A fault the trace shows as a step, such as a crash or a restart, is told this way. `loses` tells a fault by a lost message instead: `request` when every message of the party's request was lost, `answer` when the request came in and its answer was lost. An event left out is not seen.
- `verdict_for` lists the invariants the trace's own `verdict` is a verdict of.

What is judged is each request of the asking party, from the step it sends at to the step it learns at how it went: the situation it was sent in, by its event or by the fault that broke it, against where the contract's rule leads. Each stay in an unknown situation is judged against the contract's ways out of it.

A trace in which several parties ask says a list of bindings, `"contract": [{...}, {...}]`, one for each party: each names its contract, its fact and its party, and no two the same three. Each is judged alone, and the trace's verdict is the strictest of theirs; a bound party that sends no request leaves the check inconclusive. A problem of a list says which binding, as `contract[1].view.of`. Two parties bound to one fact see each other's changes of it as unexplained, which is inconclusive: bind each to a fact of its own where it has one. One party bound to two facts sends a request about one of them at a time: its bindings' `events` tell which, so name each fact's steps apart, as `POST /orders k1` and `POST /orders k2`; a step that another binding of the party names is not this binding's request, and a step two of them name is refused.
"#;

/// What the Trace page, and `show_trace`, are told of one trace.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Told {
    /// The project has no trace of the name: the names it has.
    Missing { name: String, names: Vec<String> },
    /// The page has it as it is: `seen` was its tag.
    Same { tag: String },
    /// Its file, or its lens, does not read: every problem, each with
    /// where it is.
    Invalid {
        name: String,
        /// Its file, from the project's folder.
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        lens: Option<String>,
        tag: String,
        problems: Vec<String>,
    },
    Drawn {
        name: String,
        /// Its file, from the project's folder.
        file: String,
        /// Its lens's file, likewise, of an ITF trace seen through one.
        #[serde(skip_serializing_if = "Option::is_none")]
        lens: Option<String>,
        /// What the page gives back as `seen`, to be told the trace
        /// again only once a file it is told from changed.
        tag: String,
        /// Of a run of a pattern, what the model and the code say of what
        /// went wrong in it.
        #[serde(skip_serializing_if = "Option::is_none")]
        beside: Option<Beside>,
        trace: Box<Trace>,
    },
}

/// What the Traces page is told of the project's traces.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Traces {
    /// The page has the list as it is: `seen` was its tag.
    Same {
        tag: String,
    },
    Listed(Listing),
}

/// The project's traces, for the page's list.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listing {
    /// The project's name: its folder's.
    pub project: String,
    /// The contracts of a pattern that a trace is a run of, by name, with
    /// those traces, each once.
    pub contracts: Vec<OfContract>,
    /// Every other trace, one that does not read among them.
    pub traces: Vec<Listed>,
    /// What the page gives back as `seen`, to be told the list again
    /// only once a file of a trace, a lens, a check or a contract
    /// changed.
    pub tag: String,
}

/// One of the project's traces, glanced at.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listed {
    /// As `show_trace` takes it: `order`, or `cox/order` for a
    /// repository's.
    pub name: String,
    /// Its file, from the project's folder.
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    #[serde(flatten)]
    pub glance: Glance,
}

/// What a list says of a trace without drawing it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Glance {
    Reads {
        title: String,
        form: Form,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
        /// None is "no verdict", never conformant.
        #[serde(skip_serializing_if = "Option::is_none")]
        verdict: Option<Judged>,
        /// How many steps it has after the start, step 0: its last
        /// step's number, one less than the columns it is drawn as.
        steps: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        made: Option<String>,
        /// What its check against a contract found, if it was checked:
        /// a second verdict beside its own, never in its place.
        #[serde(skip_serializing_if = "Option::is_none")]
        check: Option<Glimpse>,
    },
    Invalid {
        /// How many problems it has, and the first.
        problems: usize,
        first: String,
    },
}

/// Whether the project in `folder` has a trace: a look at its folders'
/// names, with no file read, for the stage's bar to ask every few
/// seconds.
#[must_use]
pub fn any(folder: &Path) -> bool {
    Project::of(folder).places.iter().any(|place| {
        let shelves = Shelf::of(place);
        shelves.iter().any(|shelf| {
            let files = stats(&shelf.folder());
            files.keys().any(|file| traced(file).is_some())
        })
    })
}

/// The traces of the project in `folder`, each glanced at: the project's
/// own by name, then each repository's; or `Same`, with no file read,
/// when `seen` is the list's tag still, for the page to ask every few
/// seconds.
#[must_use]
pub fn listed(folder: &Path, seen: Option<&str>) -> Traces {
    let project = Project::of(folder);
    let tag = tagged(stamped(&project, |_, _| true));
    if seen == Some(tag.as_str()) {
        return Traces::Same { tag };
    }
    let mut runs: BTreeMap<String, (OfPattern, Vec<sides::Ran>)> = BTreeMap::new();
    let mut traces = Vec::new();
    for named in &named(&project) {
        let read = read(&project, named);
        let check = check_of(&project, named, &read.hashed);
        if let Some((of, ran)) = ran(&project, named, &read, check.as_ref()) {
            let (_, runs) = runs
                .entry(of.name.clone())
                .or_insert_with(|| (of, Vec::new()));
            runs.push(ran);
            continue;
        }
        traces.push(Listed {
            name: named.name.clone(),
            file: project.shown(&named.file),
            lens: read.lens.as_deref().map(|lens| project.shown(lens)),
            glance: match read.sheet {
                Ok(sheet) => Glance::Reads {
                    title: sheet.title,
                    form: sheet.form,
                    source: sheet.about.source,
                    verdict: sheet.verdict.map(|verdict| verdict.is),
                    steps: sheet.steps.len().saturating_sub(1),
                    made: sheet.about.made,
                    check: check.map(|check| check.glimpse()),
                },
                Err(problems) => Glance::Invalid {
                    problems: problems.len(),
                    first: problems.into_iter().next().unwrap_or_default(),
                },
            },
        });
    }
    let contracts = runs.into_values();
    Traces::Listed(Listing {
        project: project.name(),
        contracts: contracts
            .map(|(of, runs)| OfContract::of(&of, runs))
            .collect(),
        traces,
        tag,
    })
}

/// The trace named `name` of the project in `folder`, read and drawn; or
/// `Same`, with nothing read, when `seen` is its tag still. A chat that
/// works in a checkout of a repository names its traces without the
/// repository's name too.
#[must_use]
pub fn told(folder: &Path, name: &str, seen: Option<&str>) -> Told {
    let project = Project::of(folder);
    let all = named(&project);
    let Some(named) = project.find(&all, name, |named| &named.name) else {
        return Told::Missing {
            name: name.to_owned(),
            names: all.into_iter().map(|named| named.name).collect(),
        };
    };
    let tag = tag(&project, named);
    if seen == Some(tag.as_str()) {
        return Told::Same { tag };
    }
    let read = read(&project, named);
    let check = check_of(&project, named, &read.hashed);
    let beside = ran(&project, named, &read, check.as_ref())
        .and_then(|(of, ran)| beside(&project, &all, &of, &ran));
    let name = named.name.clone();
    let file = project.shown(&named.file);
    let lens = read.lens.as_deref().map(|lens| project.shown(lens));
    match read.sheet {
        Err(problems) => Told::Invalid {
            name,
            file,
            lens,
            tag,
            problems,
        },
        Ok(sheet) => {
            let atlas = refs::Atlas::of(
                folder,
                sheet.map.as_deref(),
                named.shelf.repository.as_deref(),
                &named.shelf.within,
            );
            let mut trace = drawn::finish(sheet, &atlas);
            if let Some(check) = check {
                check.join(&mut trace);
            }
            Told::Drawn {
                name,
                file,
                lens,
                tag,
                beside,
                trace: Box::new(trace),
            }
        }
    }
}

/// The contract of a pattern that `named`, read as `read` and with its
/// `check`, is a run of, and the run as it is told beside its others.
fn ran(
    project: &Project,
    named: &Named,
    read: &Read,
    check: Option<&Check>,
) -> Option<(OfPattern, sides::Ran)> {
    let sheet = read.sheet.as_ref().ok()?;
    let ran = sides::Ran::of(&named.name, sheet, check)?;
    let contract = &sheet.pattern.as_ref()?.contract;
    let repository = named.shelf.repository.as_deref();
    let of = crate::contract::of_pattern(project, contract, repository).ok()?;
    Some((of, ran))
}

/// Where the page of the contract `of` shows `ran`, a run of it, and what
/// its other runs say of what happened there.
fn beside(project: &Project, all: &[Named], of: &OfPattern, ran: &sides::Ran) -> Option<Beside> {
    let runs = runs_of(project, all, &of.name);
    Beside::of(of, ran, runs)
}

/// Every run of the contract `name`, as `show_contract` takes it: those
/// in its folder.
fn runs_of(project: &Project, all: &[Named], name: &str) -> Vec<sides::Ran> {
    let runs = (all.iter()).filter(|named| named.form == FileForm::Cox && named.is_run_of(name));
    let runs = runs.filter_map(|named| {
        let read = read(project, named);
        let check = check_of(project, named, &read.hashed);
        let (its, ran) = ran(project, named, &read, check.as_ref())?;
        (its.name == name).then_some(ran)
    });
    runs.collect()
}

/// Every run of the contract `name`, as how its properties stand is told
/// from them.
pub(crate) fn runs_told(project: &Project, name: &str) -> Vec<pattern::Ran> {
    let runs = runs_of(project, &named(project), name).into_iter();
    runs.map(sides::Ran::of_contract).collect()
}

/// Where the stage opens the trace `name`.
pub(crate) fn href(name: &str) -> String {
    format!("cox://trace/#{}", percent_encoded(name))
}

/// Which side the trace `name`, as [`names`] has it, tells of: a run of a
/// model tells of the design, and any other of the code.
pub(crate) fn side_of(project: &Project, name: &str) -> Which {
    let all = named(project);
    let named = all.iter().find(|named| named.name == name);
    let sheet = named.and_then(|named| read(project, named).sheet.ok());
    match sheet.and_then(|sheet| sheet.about.source) {
        Some(Source::ModelCheck) => Which::Model,
        _ => Which::Code,
    }
}

/// The check of `named`, whose files hashed as `read` when they were read
/// just now, as its file beside it says it; none of a trace not checked.
///
/// A check's file has the hash of the whole contract, and most of what a
/// contract of a pattern says is nothing a run is judged by: once it
/// changed, its run is judged again, and the check stands while it comes
/// to the same.
fn check_of(project: &Project, named: &Named, read: &[Hashed]) -> Option<Check> {
    let check = checked::file_of(&named.shelf.folder(), &named.stem);
    let shown = project.shown(&check);
    let repository = named.shelf.repository.as_deref();
    let contract = |name: &str| crate::contract::path_named(project, name, repository);
    let mut shown = checked::shown(&check, shown, contract, read)?;
    let contract_alone = matches!(
        shown.stands,
        Stands::Stale {
            trace: false,
            contract: true,
            ..
        }
    );
    if contract_alone && comes_to_the_same(project, named, &check) {
        shown.stands = Stands::Current;
    }
    Some(shown)
}

/// Whether `named` is a run of a pattern that its contract, as it is now,
/// finds the same of as the check in `file` says.
fn comes_to_the_same(project: &Project, named: &Named, file: &Path) -> bool {
    let read = read(project, named);
    let is_run = read
        .sheet
        .as_ref()
        .is_ok_and(|sheet| sheet.pattern.is_some());
    is_run
        && checked::before(file)
            .zip(seen(project, named, read).ok())
            .is_some_and(|(before, seen)| crate::check::comes_to(project, &seen, &before))
}

/// What the checks of the project's traces found of the contract of
/// `home`, as each check's file says it, with how that file stands
/// now: its evidence, and the cells no rule decides that requests were.
/// Nothing is judged again, and a check whose trace is gone says nothing.
pub(crate) fn found_of(project: &Project, home: &Home) -> (Vec<OfTrace>, Vec<Met>) {
    let mut evidence = Vec::new();
    let mut met = Vec::new();
    let own = std::fs::read(home.contract()).map(|bytes| checked::sha256(&bytes));
    let of_another = |shelf: &Shelf| {
        let contract = shelf.contract();
        contract.is_some_and(|contract| contract != home.stem || shelf.within != home.within)
    };
    for named in named(project)
        .iter()
        .filter(|named| !of_another(&named.shelf))
    {
        let file = checked::file_of(&named.shelf.folder(), &named.stem);
        let Some(written) = checked::before(&file) else {
            continue;
        };
        let of = |name: &str| {
            let repository = named.shelf.repository.as_deref();
            crate::contract::home_named(project, name, repository)
                .is_some_and(|(named, _)| named == *home)
        };
        let parts = written.parts();
        let Some(part) = parts.iter().find(|part| of(&part.contract.name)) else {
            continue;
        };
        let read = read(project, named);
        let Some(check) = check_of(project, named, &read.hashed) else {
            continue;
        };
        let found = written.evidence().iter().find(|found| of(&found.contract));
        evidence.extend(found.map(|found| OfTrace {
            trace: named.name.clone(),
            changed: Changed {
                trace: written.trace() != read.hashed,
                contract: own.as_ref().ok().map(|own| *own != part.contract.sha256),
            },
            found: found.clone(),
        }));
        met.extend(check.met(&written, &named.name, of));
    }
    (evidence, met)
}

/// What the check of a trace found of one contract.
pub(crate) struct OfTrace {
    /// The trace, as `show_trace` takes it.
    pub trace: String,
    pub changed: Changed,
    pub found: Found,
}

/// What is another now than it was when a trace was checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    pub trace: bool,
    /// None of what no check of Cox says, which knows no contract's text.
    pub contract: Option<bool>,
}

/// The names of the traces of the project in `folder`, as [`told`] takes
/// them, with no file read: for what names a trace to link to it, as a
/// record of a contract's evidence.
pub(crate) fn names(folder: &Path) -> Vec<String> {
    named(&Project::of(folder))
        .into_iter()
        .map(|named| named.name)
        .collect()
}

/// The names of the traces of `project` that are in `folder`, as [`told`]
/// takes them.
pub(crate) fn names_in(project: &Project, folder: &Path) -> Vec<String> {
    let all = named(project).into_iter();
    let all = all.filter(|named| named.shelf.folder() == folder);
    all.map(|named| named.name).collect()
}

/// A trace file of the project, before it is read.
struct Named {
    /// As `show_trace` takes it.
    name: String,
    /// Its file's name without what it ends in, which a lens is named
    /// after, and names with `for`.
    stem: String,
    file: PathBuf,
    form: FileForm,
    /// The folder it is in.
    shelf: Shelf,
    /// That another file is a trace of the same name, if one is.
    clash: Option<String>,
}

impl Named {
    /// Whether it is in the folder of the contract `name`, as
    /// `show_contract` takes it.
    fn is_run_of(&self, name: &str) -> bool {
        let contract = self.shelf.contract();
        contract.is_some_and(|contract| match &self.shelf.repository {
            Some(repository) => name
                .strip_prefix(repository.as_str())
                .and_then(|name| name.strip_prefix('/'))
                .is_some_and(|name| name == contract),
            None => name == contract,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum FileForm {
    Cox,
    Itf,
}

/// A trace file read: its sheet, or every problem of it, and the lens it
/// was seen through.
struct Read {
    sheet: Result<drawn::Sheet, Vec<String>>,
    lens: Option<PathBuf>,
    /// The files read, the trace's then its lens's, each from the folder
    /// that holds `contracts`, with the hash of the bytes that were read.
    hashed: Vec<Hashed>,
}

/// The project's trace files: its own, then each repository's, named
/// after the repository too; of each the single ones by name, then those
/// of each contract, named after the contract. Two files that are traces of one
/// name, as `order.json` beside `order.itf.json`, are one trace, which
/// does not read.
fn named(project: &Project) -> Vec<Named> {
    let mut all = Vec::new();
    for shelf in project.places.iter().flat_map(Shelf::of) {
        let mut stems: BTreeMap<String, Vec<(FileForm, String)>> = BTreeMap::new();
        for file in stats(&shelf.folder()).into_keys() {
            if let Some((stem, form)) = traced(&file) {
                stems.entry(stem.to_owned()).or_default().push((form, file));
            }
        }
        for (stem, mut forms) in stems {
            forms.sort();
            let clash = match forms.as_slice() {
                [(_, one), (_, other), ..] => {
                    Some(format!("two traces are named {stem}: {one} and {other}"))
                }
                _ => None,
            };
            let Some((form, file)) = forms.into_iter().next() else {
                continue;
            };
            all.push(Named {
                name: format!("{}{stem}", shelf.prefix()),
                stem,
                file: shelf.folder().join(file),
                form,
                shelf: shelf.clone(),
                clash,
            });
        }
    }
    all
}

/// The tag of `named` as it is drawn now: another once its file, a file
/// of its name, a lens of its folder, its check, a contract of the
/// project or a map of the project changed, and, of a run of a pattern,
/// which is told with the others of its contract, any trace. It is told
/// from the files' sizes and times, with none read but a run's own.
fn tag(project: &Project, named: &Named) -> String {
    let is_run = named.form == FileForm::Cox
        && std::fs::read_to_string(&named.file).is_ok_and(|text| pattern::run_of(&text).is_some());
    let mut sum = stamped(project, |shelf, file| {
        let its_own = *shelf == named.shelf
            && (file.ends_with(LENS)
                || file.strip_suffix(CHECK) == Some(&named.stem)
                || traced(file).is_some_and(|(stem, _)| stem == named.stem));
        its_own || is_run
    });
    project.stamp_maps(&mut sum);
    tagged(sum)
}

/// The sum of the files of the project's traces that `counts` takes, each
/// by the folder it is in and its name, and of every contract of the
/// project: a check stands against its contract's file, wherever that is.
fn stamped(project: &Project, counts: impl Fn(&Shelf, &str) -> bool) -> Sha256 {
    let mut sum = Sha256::new();
    for place in &project.places {
        for shelf in Shelf::of(place) {
            stamp(&mut sum, &shelf.folder(), |file| counts(&shelf, file));
        }
        crate::contract::stamp_all(&mut sum, &place.within);
    }
    sum
}

/// Adds every file of the project's traces, and of their checks, as it is
/// now to `sum`.
pub(crate) fn stamp_all(project: &Project, sum: &mut Sha256) {
    for shelf in project.places.iter().flat_map(Shelf::of) {
        stamp(sum, &shelf.folder(), |_| true);
    }
}

/// The trace a file named `file` is, by the name it has within its
/// folder, and its form; none for a lens, for a check's result, and for
/// what is no JSON.
fn traced(file: &str) -> Option<(&str, FileForm)> {
    if file.ends_with(LENS) || file.ends_with(CHECK) {
        return None;
    }
    let (stem, form) = match file.strip_suffix(ITF) {
        Some(stem) => (stem, FileForm::Itf),
        None => (file.strip_suffix(".json")?, FileForm::Cox),
    };
    (!stem.is_empty()).then_some((stem, form))
}

/// The lens the ITF trace `named` is seen through: the one of its name,
/// or else the one of its folder that names it with `for`, if any.
///
/// # Errors
///
/// When two lenses name it with `for`.
fn lens_of(named: &Named) -> Result<Option<PathBuf>, String> {
    let folder = named.shelf.folder();
    let own = folder.join(format!("{}{LENS}", named.stem));
    if own.is_file() {
        return Ok(Some(own));
    }
    let claiming: Vec<String> = stats(&folder)
        .into_keys()
        .filter(|file| file.ends_with(LENS))
        .filter(|file| {
            std::fs::read_to_string(folder.join(file))
                .is_ok_and(|text| lens::claims(&text, &named.stem))
        })
        .collect();
    match claiming.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(folder.join(one))),
        [one, other, ..] => Err(format!(
            "two lenses name the trace with `for`: {one} and {other}"
        )),
    }
}

/// Reads `named` into a sheet, with every problem when it does not read:
/// those of a lens after its file's name.
fn read(project: &Project, named: &Named) -> Read {
    let mut hashed = Vec::new();
    let mut text = |file: &Path| {
        let text = std::fs::read_to_string(file)
            .map_err(|error| vec![format!("{}: {error}", named_of(file))])?;
        hashed.push(Hashed {
            file: format!("{}/{}", named.shelf.local(), named_of(file)),
            sha256: checked::sha256(text.as_bytes()),
        });
        Ok(text)
    };
    let mut lens = None;
    let elsewhere = || {
        let (text, _) = carrier(named)?;
        misplaced(project, &named.shelf, &text).or_else(|| named_as_a_contract(project, named))
    };
    let sheet = match (named.clash.clone().or_else(elsewhere), named.form) {
        (Some(why), _) => Err(vec![why]),
        (None, FileForm::Cox) => {
            let repository = named.shelf.repository.as_deref();
            text(&named.file).and_then(|text| own(project, repository, &text))
        }
        (None, FileForm::Itf) => text(&named.file)
            .and_then(|text| itf::read(&text))
            .and_then(|itf| {
                lens = lens_of(named).map_err(|clash| vec![clash])?;
                let Some(file) = &lens else {
                    return Ok(itf::alone(&itf));
                };
                lens::read(&text(file)?)
                    .and_then(|lens| lens::apply(&lens, &itf))
                    .map_err(|problems| {
                        let file = named_of(file);
                        problems
                            .into_iter()
                            .map(|problem| format!("{file}: {problem}"))
                            .collect()
                    })
            }),
    };
    Read {
        sheet: sheet.map(|mut sheet| {
            if sheet.title.trim().is_empty() {
                sheet.title.clone_from(&named.stem);
            }
            sheet
        }),
        lens,
        hashed,
    }
}

/// Reads the text of a trace of Cox's own form, of a place of
/// `repository`: its steps as they are written, or a run of a pattern as
/// the steps it stands for, one for each event.
///
/// # Errors
///
/// Every problem of it, and, of a run, that its contract is none of a
/// pattern the project has.
fn own(
    project: &Project,
    repository: Option<&str>,
    text: &str,
) -> Result<drawn::Sheet, Vec<String>> {
    let Some(contract) = pattern::run_of(text) else {
        return cox::read(text);
    };
    let contract = crate::contract::of_pattern(project, &contract, repository)
        .map_err(|why| no_run_of(&contract, why))?;
    let run = contract.pattern.run(text)?;
    // Its steps are the run's events, in their order.
    let mut sheet = cox::read(&run.trace().to_string()).map_err(|problems| {
        let placed = |problem: String| match problem.strip_prefix("steps[") {
            Some(rest) => format!("events[{rest}"),
            None => problem,
        };
        problems.into_iter().map(placed).collect::<Vec<_>>()
    })?;
    let times = sheet.steps.iter().skip(1);
    let times = times.map(|step| step.time.as_ref().map(|time| time.text.clone()));
    let times: Vec<Option<String>> = times.collect();
    sheet.pattern = Some(run.drawn(&times));
    Ok(sheet)
}

/// What a run of `contract` is told when `why` there is no contract of a
/// pattern of that name.
fn no_run_of(contract: &str, why: Patternless) -> Vec<String> {
    match why {
        Patternless::Unbound(Unbound::Missing { names, .. }) => vec![format!(
            "run_of: the project has no contract `{contract}`: it has {}",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            }
        )],
        Patternless::Unbound(Unbound::Unreadable { file, problems }) => problems
            .into_iter()
            .map(|why| format!("run_of: {file} does not read: {why}"))
            .collect(),
        Patternless::Plain { file } => vec![format!(
            "run_of: {file} names no `pattern`: a run is of a contract of one, and a trace of \
             any other contract says `actors`, `steps` and `contract`"
        )],
    }
}

/// Why a trace cannot be checked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unobserved {
    /// The project has no trace of the name: the names it has.
    Missing { names: Vec<String> },
    /// Its file, or its lens, does not read: the file, from the
    /// project's folder, and every problem.
    Unreadable { file: String, problems: Vec<String> },
    /// It reads, and says no `contract`: where one is to be written, from
    /// the project's folder, or none for ITF with no lens.
    Unbound { file: String, lens: Option<String> },
}

/// The trace named `name` as a check sees it: through each of its
/// bindings, with the hashes of the bytes read.
///
/// # Errors
///
/// When there is no such trace, it does not read, or it names no
/// contract.
pub(crate) fn observed(project: &Project, name: &str) -> Result<Observations, Unobserved> {
    let all = named(project);
    let Some(named) = project.find(&all, name, |named| &named.name) else {
        return Err(Unobserved::Missing {
            names: all.into_iter().map(|named| named.name).collect(),
        });
    };
    seen(project, named, read(project, named))
}

/// What a check sees of `named`, read as `read`.
fn seen(project: &Project, named: &Named, read: Read) -> Result<Observations, Unobserved> {
    let file = project.shown(&named.file);
    let sheet = read.sheet.map_err(|problems| Unobserved::Unreadable {
        file: file.clone(),
        problems,
    })?;
    let Some(bindings) = sheet.binding.clone() else {
        return Err(Unobserved::Unbound {
            file,
            lens: read.lens.as_deref().map(|lens| project.shown(lens)),
        });
    };
    let status = sheet
        .about
        .said
        .iter()
        .find(|said| said.name == "#meta.status");
    Ok(Observations::through(&bindings, |binding, several| {
        let (steps, messages, clock) = binding::observe(&sheet, binding);
        Observed {
            name: named.name.clone(),
            stem: named.stem.clone(),
            shelf: named.shelf.clone(),
            files: read.hashed.clone(),
            binding: binding.clone(),
            several,
            elsewhere: Vec::new(),
            fellows: Vec::new(),
            steps,
            messages,
            clock,
            verdict: sheet.verdict.clone(),
            commit: sheet.about.commit.clone(),
            judges: (sheet.pattern.as_ref())
                .map_or_else(Judges::default, |drawn| drawn.judges.clone()),
            of_the_model: sheet.pattern.is_some() && sheet.about.source == Some(Source::ModelCheck),
            status: status.map(|said| said.value.clone()),
        }
    }))
}

/// A history read as the trace it is to be, before anything is written.
pub(crate) struct Taken {
    named: Named,
    history: history::History,
    /// The trace's file, from the project's folder.
    pub shown: String,
    /// What its file says now, if it is there.
    before: Option<String>,
    /// The commit the trace taken in before says it was made at.
    kept: Option<String>,
}

/// Reads the history in `files`, each its path and its text, as the trace
/// `name` of `project`. A path given whole is named in the trace from the
/// folder that holds `traces` when it is in it, and else by its file's
/// name alone: no path of one machine goes into a file that is
/// committed, and the same history names itself the same from wherever
/// it is checked. A path not given whole is named as it is. The trace is
/// `name` of `project`:
/// its own, or a repository's when `name` begins with the repository's
/// name, or when the chat works in a checkout of it. Nothing is written.
///
/// # Errors
///
/// When the history does not read (see [`history`]), when `name` is no
/// name a trace's file can have, and when the trace's file is there and
/// was not taken in from a history: Cox writes over no trace a person,
/// or another tool, wrote.
pub(crate) fn take_in(
    project: &Project,
    name: &str,
    files: &[(String, String)],
) -> Result<Taken, Unobserved> {
    let all = named(project);
    let known = project.find(&all, name, |named| &named.name);
    let (shelf, stem) = match known {
        Some(known) => (known.shelf.clone(), known.stem.as_str()),
        None => shelf_for(project, name),
    };
    let file_name = format!("{stem}.json");
    let refused = |file: String, problem: String| Unobserved::Unreadable {
        file,
        problems: vec![problem],
    };
    if stem.is_empty() || stem.starts_with('.') || stem.trim() != stem {
        return Err(refused(
            format!("`{name}`"),
            "a trace's name is the name of its file without `.json`, after its contract's and \
             `/` for a run of one: not empty, beginning with no `.`, and with no space at its \
             start or end"
                .to_owned(),
        ));
    }
    if !matches!(traced(&file_name), Some((_, FileForm::Cox))) {
        return Err(refused(
            name.to_owned(),
            "a history is taken in as a trace of Cox's own form, `<name>.json`: no lens, no ITF, \
             no check's file"
                .to_owned(),
        ));
    }
    if let Some((contract, _)) = stem.split_once(['/', '\\']) {
        return Err(refused(
            name.to_owned(),
            format!(
                "the project has no contract `{contract}` for it to be a run of: a run is named \
                 `<contract>/<run>`, and a trace of no contract, or of several, by its file in \
                 `{TRACES}`"
            ),
        ));
    }
    if matches!(shelf.holds, Holds::Model(_)) {
        return Err(refused(
            name.to_owned(),
            "that folder is for the runs of the contract's model, which Cox makes: take the \
             history in as `<contract>/<run>`"
                .to_owned(),
        ));
    }
    let file = shelf.folder().join(&file_name);
    let shown = project.shown(&file);
    if let Some(clash) = known.and_then(|known| known.clash.clone()) {
        return Err(refused(shown, clash));
    }
    if known.is_some_and(|known| known.form != FileForm::Cox) {
        return Err(refused(
            project.shown(&known.map_or(file, |known| known.file.clone())),
            "the trace is ITF, as a model checker wrote it: a history is taken in under another name"
                .to_owned(),
        ));
    }
    let before = taken_before(&file, &shown)?;
    let kept = before.as_deref().and_then(commit_said);
    let files: Vec<(String, String)> = files
        .iter()
        .map(|(path, text)| (history_named(path, &shelf.within), text.clone()))
        .collect();
    let files = files.as_slice();
    let history = history::read(files).map_err(|problems| Unobserved::Unreadable {
        file: files
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        problems,
    })?;
    Ok(Taken {
        named: Named {
            name: format!("{}{stem}", shelf.prefix()),
            stem: stem.to_owned(),
            file,
            form: FileForm::Cox,
            shelf,
            clash: None,
        },
        history,
        shown,
        before,
        kept,
    })
}

/// The shelf of the trace `name`, or the one it would go on.
pub(crate) fn shelf_asked(project: &Project, name: &str) -> Shelf {
    let all = named(project);
    match project.find(&all, name, |named| &named.name) {
        Some(named) => named.shelf.clone(),
        None => shelf_for(project, name).0,
    }
}

/// The shelf a trace that is not there yet goes on by its `name`, with its
/// name on it: the one whose traces' names begin as it does, the longest
/// such beginning, or else the single traces of the place the chat works
/// in. A chat in a checkout of a repository names its contracts without
/// the repository's name too.
fn shelf_for<'n>(project: &Project, name: &'n str) -> (Shelf, &'n str) {
    let shelves: Vec<Shelf> = project.places.iter().flat_map(Shelf::of).collect();
    let own = |shelf: &Shelf| shelf.repository == project.directory;
    let short = |shelf: &Shelf| {
        let prefix = shelf.prefix();
        let of_own = shelf.repository.as_ref().filter(|_| own(shelf));
        of_own
            .and_then(|repository| prefix.strip_prefix(repository.as_str())?.strip_prefix('/'))
            .map(str::to_owned)
    };
    let found = (shelves.iter())
        .flat_map(|shelf| {
            [Some(shelf.prefix()), short(shelf)]
                .into_iter()
                .flatten()
                .filter(|prefix| !prefix.is_empty())
                .filter_map(|prefix| Some((prefix.len(), shelf, name.strip_prefix(&prefix)?)))
                .collect::<Vec<_>>()
        })
        .max_by_key(|(length, ..)| *length);
    let single = || {
        let mut single = shelves.iter().filter(|shelf| shelf.holds == Holds::Single);
        let all = single.clone().next();
        single.find(|shelf| own(shelf)).or(all)
    };
    match found {
        Some((_, shelf, stem)) => (shelf.clone(), stem),
        None => (
            single().cloned().unwrap_or_else(|| Shelf {
                within: project.root.clone(),
                repository: None,
                holds: Holds::Single,
            }),
            name,
        ),
    }
}

impl Taken {
    /// The trace's file.
    pub fn file(&self) -> &Path {
        &self.named.file
    }

    /// Whether that file still has what it had when the history was read:
    /// what is written over is what was seen to be Cox's.
    pub fn is_as_seen(&self) -> bool {
        std::fs::read_to_string(&self.named.file).ok() == self.before
    }

    /// Whether its file may be written to say `text`: it is not there,
    /// says that already, or is as Cox wrote it.
    ///
    /// # Errors
    ///
    /// When it is a person's: what is not as Cox wrote it, or has no check
    /// that says it is, somebody copied or changed.
    pub fn may_be(&self, text: &str) -> Result<(), Unobserved> {
        if self.before.is_none() || self.says(text) || is_as_taken_in(&self.named.file) {
            return Ok(());
        }
        Err(Unobserved::Unreadable {
            file: self.shown.clone(),
            problems: vec![
                "Cox cannot tell that the trace is as it wrote it: somebody changed it since, it has \
                 lost its check, or an earlier Cox checked it. Keep it under another name, or \
                 delete it, and take the history in again"
                    .to_owned(),
            ],
        })
    }

    /// Whether the file says `text` already.
    pub fn says(&self, text: &str) -> bool {
        self.before.as_deref() == Some(text)
    }

    /// The files it was taken in from, as the trace names them.
    pub fn from(&self) -> &[String] {
        self.history.from()
    }

    /// The commit the trace this history was taken in as before says it
    /// was made at, if it says one.
    pub fn kept_commit(&self) -> Option<&str> {
        self.kept.as_deref()
    }

    /// How many steps it has.
    pub fn steps(&self) -> usize {
        self.history.steps()
    }

    /// What was left out of it, for the caller to be told.
    pub fn notes(&self) -> &[String] {
        &self.history.notes
    }

    /// The trace's text, with `commit` as the commit it was made at
    /// unless the history says one, and what a check sees of that text,
    /// read as its file will be once it is written.
    ///
    /// # Errors
    ///
    /// When the text is no trace that reads, or names no contract.
    pub fn observed(
        &self,
        project: &Project,
        commit: Option<&str>,
    ) -> Result<(String, Observations), Unobserved> {
        let text = self.history.text(commit);
        let alone = run_of_one(project, &self.named.shelf, &text);
        let elsewhere = match (self.named.shelf.home(), alone) {
            (None, Some((_, contract))) => Some(format!(
                "the history is of the contract {contract} alone, so it is a run of it: take it \
                 in as `{contract}/{}`",
                self.named.stem
            )),
            (None, None) => named_as_a_contract(project, &self.named),
            (Some(_), _) => misplaced(project, &self.named.shelf, &text),
        };
        if let Some(why) = elsewhere {
            return Err(Unobserved::Unreadable {
                file: format!("`{}`", self.named.name),
                problems: vec![why],
            });
        }
        let read = Read {
            sheet: own(project, self.named.shelf.repository.as_deref(), &text).map(|mut sheet| {
                if sheet.title.trim().is_empty() {
                    sheet.title.clone_from(&self.named.stem);
                }
                sheet
            }),
            lens: None,
            hashed: vec![Hashed {
                file: format!(
                    "{}/{}",
                    self.named.shelf.local(),
                    named_of(&self.named.file)
                ),
                sha256: checked::sha256(text.as_bytes()),
            }],
        };
        let observed = seen(project, &self.named, read)?;
        Ok((text, observed))
    }
}

/// What the trace taken in before as `file`, shown as `shown`, says, if
/// it is there.
///
/// # Errors
///
/// When `file` is there and says it was taken in from no history: Cox
/// writes over no trace it did not write (see also [`Taken::may_be`]).
fn taken_before(file: &Path, shown: &str) -> Result<Option<String>, Unobserved> {
    let refused = |problem: String| Unobserved::Unreadable {
        file: shown.to_owned(),
        problems: vec![problem],
    };
    let text = match std::fs::read_to_string(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(refused(error.to_string())),
        Ok(text) => text,
    };
    if taken_in(&text).is_none() {
        return Err(refused(
            "the trace was not taken in from a history (it says no `about.history`): Cox writes \
             over no trace it did not write. Take the history in under another name"
                .to_owned(),
        ));
    }
    Ok(Some(text))
}

/// The commit the trace `text` says it was made at.
fn commit_said(text: &str) -> Option<String> {
    let trace: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(trace.pointer("/about/commit")?.as_str()?.to_owned())
}

/// The check's file of the trace of `file`.
fn check_beside(file: &Path) -> Option<PathBuf> {
    let name = named_of(file);
    let (stem, _) = traced(&name)?;
    Some(checked::file_of(file.parent()?, stem))
}

/// Whether the trace of `file` is one Cox took in from a history, as Cox
/// wrote it: its check beside it is of these very bytes. One that says
/// only that it was taken in may be a copy, or changed since, and is a
/// person's.
pub(crate) fn is_as_taken_in(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    let check = check_beside(file).and_then(|check| checked::before(&check));
    taken_in(&text).is_some()
        && check.is_some_and(|check| check.is_as_written(&checked::sha256(text.as_bytes())))
}

/// Whether the trace of `file` says it was taken in from a history.
pub(crate) fn says_taken_in(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|text| taken_in(&text).is_some())
}

/// The trace `text` is, if it was taken in from a history, which it says
/// with `about.history`.
fn taken_in(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .filter(|trace| trace.pointer("/about/history").is_some())
}

/// Whether the trace `text` is a run the model of a pattern made, which
/// it says with `about.tool`.
fn of_a_model(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).is_ok_and(|trace| {
        let tool = trace.pointer("/about/tool").and_then(|tool| tool.as_str());
        tool.is_some_and(pattern::made)
    })
}

/// The file of the folder `traces` that the trace `stem`, a run of a
/// model, is to be written as; or the file that is in its way, with why.
///
/// # Errors
///
/// When a trace of that name is there that no model of Cox made: Cox
/// writes over no trace it did not write.
pub(crate) fn of_the_model(traces: &Path, stem: &str) -> Result<PathBuf, (PathBuf, String)> {
    let file = traces.join(format!("{stem}.json"));
    let itf = traces.join(format!("{stem}{ITF}"));
    if itf.is_file() {
        return Err((
            itf,
            "a run of the model is to have this trace's name".to_owned(),
        ));
    }
    match std::fs::read_to_string(&file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(file),
        Err(error) => Err((file, error.to_string())),
        Ok(text) if of_a_model(&text) => Ok(file),
        Ok(_) => Err((
            file,
            "a run of the model is to have this trace's name, and Cox writes over no trace it \
             did not write: keep yours under another name"
                .to_owned(),
        )),
    }
}

/// The files of the shelf `folder` that Cox wrote, as the files there now
/// say, each with the name its trace has there: the traces that are
/// `written`, with their checks, and the checks of traces that are gone.
/// A trace a person or another tool wrote is none of them, nor is its
/// check, nor what only has the name of a check.
fn written_in(folder: &Path, written: impl Fn(&Path) -> bool) -> Vec<(String, PathBuf)> {
    let files = stats(folder);
    let traces: BTreeMap<&str, bool> = files
        .keys()
        .filter_map(|file| Some((traced(file)?.0, written(&folder.join(file)))))
        .collect();
    let of_cox = files.keys().filter_map(|file| {
        let path = folder.join(file);
        let stem = match file.strip_suffix(CHECK) {
            Some(stem) => traces
                .get(stem)
                .map_or_else(|| checked::before(&path).is_some(), |written| *written)
                .then_some(stem)?,
            None => traced(file).filter(|_| written(&path))?.0,
        };
        Some((stem.to_owned(), path))
    });
    of_cox.collect()
}

/// The runs in `folder` that Cox took in, and what is left of checks.
pub(crate) fn taken_in_of(folder: &Path) -> Vec<(String, PathBuf)> {
    written_in(folder, is_as_taken_in)
}

/// The runs in `folder` that a model of Cox made, and what is left of
/// checks.
pub(crate) fn made_in(folder: &Path) -> Vec<(String, PathBuf)> {
    written_in(folder, |file| {
        std::fs::read_to_string(file).is_ok_and(|text| of_a_model(&text))
    })
}

/// Whether `file`, of a folder of traces, is one a check writes: a
/// check's file, a trace taken in from a history, or a run of a pattern's
/// model, as the file there now says. A trace a person or a model checker
/// wrote is not.
pub(crate) fn written_by_a_check(file: &Path) -> bool {
    let name = named_of(file);
    name.ends_with(CHECK)
        || matches!(traced(&name), Some((_, FileForm::Cox)))
            && std::fs::read_to_string(file)
                .is_ok_and(|text| taken_in(&text).is_some() || of_a_model(&text))
}

/// The commands that move the single traces that are runs of the contract
/// of `home`, and of no other, into its folder, as they are run in the
/// project's folder, each with its check, which has what was given to it.
/// The runs of the model that have the names an earlier Cox gave them are
/// deleted, as they are to be made again. No command writes over a file.
pub(crate) fn moves(project: &Project, home: &Home) -> Vec<String> {
    let of_others = trace_names_of_others(home);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut gone = Vec::new();
    let mut blocked: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut lenses: Vec<(PathBuf, PathBuf)> = Vec::new();
    for named in &named(project) {
        if named.shelf.holds != Holds::Single || named.clash.is_some() {
            continue;
        }
        let Some((text, lens)) = carrier(named) else {
            continue;
        };
        if !run_of_one(project, &named.shelf, &text).is_some_and(|(of, _)| of == *home) {
            continue;
        }
        let check = Some(checked::file_of(&named.shelf.folder(), &named.stem));
        let check = check.filter(|check| check.is_file());
        // As an earlier Cox named them: of another name, it is a copy that
        // somebody kept.
        let made = named.stem.strip_prefix(&home.stem);
        if of_a_model(&text) && made.is_some_and(|rest| rest.starts_with("-model-")) {
            gone.extend(check);
            gone.push(named.file.clone());
            continue;
        }
        // Some disks take two names that differ in their case for one.
        let same =
            |one: &Path, other: &Path| one.as_os_str().eq_ignore_ascii_case(other.as_os_str());
        let taken = |to: &Path| to.exists() || moved.iter().any(|(_, taken)| same(taken, to));
        let to = |stem: &str| {
            let file = named_of(&named.file);
            let ends = file.strip_prefix(named.stem.as_str()).unwrap_or_default();
            (
                home.runs().join(format!("{stem}{ends}")),
                checked::file_of(&home.runs(), stem),
            )
        };
        let in_the_way = |stem: &str| {
            let (trace, check) = to(stem);
            // A trace of the other form would be a second one of the name.
            let others =
                ["json", "itf.json"].map(|ends| home.runs().join(format!("{stem}.{ends}")));
            [trace, check]
                .into_iter()
                .chain(others)
                .find(|to| taken(to))
        };
        let short = named
            .stem
            .strip_prefix(&home.stem)
            .and_then(|rest| rest.strip_prefix('-'))
            // A lens names its traces by their files' names, and so do the
            // records of other tools.
            .filter(|_| named.form == FileForm::Cox && !of_others.contains(&named.stem))
            .filter(|short| !short.is_empty() && !short.starts_with('.'));
        let mut stems = short.into_iter().chain([named.stem.as_str()]);
        let lens = lens.map(|lens| (home.runs().join(named_of(&lens)), lens));
        let lens_taken = (lens.as_ref())
            .filter(|(to, lens)| taken(to) && !lenses.iter().any(|(file, _)| file == lens))
            .map(|(to, _)| to.clone());
        let to = match lens_taken {
            Some(there) => Err(there),
            None => stems
                .find(|stem| in_the_way(stem).is_none())
                .map(to)
                .ok_or_else(|| in_the_way(&named.stem).unwrap_or_else(|| home.runs())),
        };
        let (trace, beside) = match to {
            Ok(to) => to,
            Err(there) => {
                blocked.push((named.file.clone(), there));
                continue;
            }
        };
        moved.push((named.file.clone(), trace));
        moved.extend(check.map(|check| (check, beside)));
        if let Some((to, lens)) = lens
            && !lenses.iter().any(|(file, _)| *file == lens)
        {
            lenses.push((lens, to));
        }
    }
    // A lens goes last: the traces that are left say no contract without it.
    moved.extend(lenses);
    let shown = |file: &Path| quoted(&project.shown(file));
    let mut commands = Vec::new();
    if !moved.is_empty() {
        commands.push(format!("mkdir -p {}", shown(&home.runs())));
    }
    let moved = moved.iter();
    commands.extend(moved.map(|(file, to)| format!("mv -n {} {}", shown(file), shown(to))));
    if !gone.is_empty() {
        let gone: Vec<String> = gone.iter().map(|file| shown(file)).collect();
        commands.push(format!("rm {}", gone.join(" ")));
    }
    commands.extend(blocked.iter().map(|(file, there)| {
        format!(
            "# {} is not moved: {} would be in its way. Rename or delete one of the two",
            project.shown(file),
            project.shown(there)
        )
    }));
    commands
}

/// The traces that the records of other tools name, in the evidence of
/// the contract of `home`, wherever it is: they are to be found still.
fn trace_names_of_others(home: &Home) -> BTreeSet<String> {
    let before = home
        .folder()
        .with_file_name(format!("{}{EVIDENCE_BEFORE}", home.stem));
    let names = [home.evidence(), before].into_iter().flat_map(|file| {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let evidence: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let records = evidence
            .get("records")
            .and_then(|records| records.as_array());
        let text = |record: &serde_json::Value, key: &str| {
            record
                .get(key)
                .and_then(|said| said.as_str().map(str::to_owned))
        };
        let records = records.into_iter().flatten();
        records
            .filter(|record| text(record, "by").as_deref() != Some(crate::contract::BY))
            .filter_map(|record| text(record, "trace"))
            .collect::<Vec<_>>()
    });
    names.collect()
}

/// The text of the file that says which contract the trace `named` is of,
/// its own or its lens's, and that lens; none of ITF with no lens, and of
/// what cannot be read.
fn carrier(named: &Named) -> Option<(String, Option<PathBuf>)> {
    let lens = match named.form {
        FileForm::Cox => None,
        FileForm::Itf => Some(lens_of(named).ok()??),
    };
    let text = std::fs::read_to_string(lens.as_ref().unwrap_or(&named.file)).ok()?;
    Some((text, lens))
}

/// The contracts of the project that `text`, of a trace of `shelf` or of
/// its lens, names, each once: the folder, and the name as
/// `show_contract` takes it.
fn named_by(project: &Project, shelf: &Shelf, text: &str) -> Vec<(Home, String)> {
    let mut all: Vec<(Home, String)> = Vec::new();
    for name in contracts_said(text) {
        let of = crate::contract::home_named(project, &name, shelf.repository.as_deref());
        all.extend(of.filter(|(home, _)| !all.iter().any(|(known, _)| known == home)));
    }
    all
}

/// The contract that `text`, of a trace of `shelf` or of its lens, is a
/// run of, if it is of that one alone: one the project has not is another
/// too.
fn run_of_one(project: &Project, shelf: &Shelf, text: &str) -> Option<(Home, String)> {
    let repository = shelf.repository.as_deref();
    let known = |name: &String| crate::contract::home_named(project, name, repository).is_some();
    if !contracts_said(text).iter().all(known) {
        return None;
    }
    let mut of = named_by(project, shelf, text).into_iter();
    of.next().filter(|_| of.next().is_none())
}

/// Why the single trace `named` is not read, if a contract has its name:
/// the name alone would be the contract's.
fn named_as_a_contract(project: &Project, named: &Named) -> Option<String> {
    let own = Home {
        within: named.shelf.within.clone(),
        stem: named.stem.clone(),
    };
    (named.shelf.holds == Holds::Single && own.contract().is_file()).then(|| {
        format!(
            "a contract is named {} too, and what is asked of that name is asked of it: give \
             {} another name",
            named.name,
            project.shown(&named.file)
        )
    })
}

/// Why a trace of `shelf` that says `text` is not read there, if it is in
/// another folder than the contracts it names have it in: what is a run
/// of one contract is in its folder, and all else is in [`TRACES`].
fn misplaced(project: &Project, shelf: &Shelf, text: &str) -> Option<String> {
    let Some(own) = shelf.home() else {
        let (home, name) = &run_of_one(project, shelf, text)?;
        return Some(format!(
            "it is a run of the contract {name} alone, which is read from {}/. To move it there, \
             with every such trace, run in the project's folder:\n{}",
            project.shown(&home.runs()),
            crate::contract::moves(project, home).join("\n")
        ));
    };
    let of = named_by(project, shelf, text);
    let (_, other) = of.iter().find(|(home, _)| *home != own)?;
    Some(format!(
        "it is in the folder of the contract {}, and names the contract {other}: a run of \
         one contract is in that one's folder, and a trace of several in `{TRACES}`",
        own.stem
    ))
}

/// `word` as a shell takes it for one word.
pub(crate) fn quoted(word: &str) -> String {
    let plain = |one: char| one.is_alphanumeric() || "-_./".contains(one);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// The contracts `text`, a trace of Cox's own form or a lens, says it is
/// of, each once.
fn contracts_said(text: &str) -> Vec<String> {
    let said: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let bindings = match said.get("contract") {
        Some(serde_json::Value::Array(all)) => all.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let names = bindings.into_iter().filter_map(|one| one.get("name"));
    let mut all: Vec<String> = Vec::new();
    for name in said.get("run_of").into_iter().chain(names) {
        if let Some(name) = name.as_str()
            && !all.iter().any(|known| known == name)
        {
            all.push(name.to_owned());
        }
    }
    all
}

/// How a trace taken in from the history at `path` names it: a path
/// given whole from `within`, the folder that holds `contracts`, when it
/// is in it, else by its file's name; a path not given whole as it is.
fn history_named(path: &str, within: &Path) -> String {
    let path = Path::new(path);
    if !path.is_absolute() {
        return path.to_string_lossy().into_owned();
    }
    match path.strip_prefix(within) {
        Ok(inside) => {
            let parts = inside.components();
            let parts: Vec<_> = parts
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            parts.join("/")
        }
        Err(_) => named_of(path),
    }
}

/// The name of `file` within its folder.
fn named_of(file: &Path) -> String {
    file.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}
