//! Traces of a project: what its parts did, step by step, and what each
//! believed meanwhile, against what was true, read from [`FOLDER`] in the
//! project's folder and in each repository's, for the Trace page, on the
//! stage and on the phone, and for `show_trace`. A trace is a file of one
//! of three forms, each read into the one [`Trace`] the page draws:
//!
//! - Cox's own, `<name>.json`, which an agent writes from a test's log or
//!   a history (see [`cox`]);
//! - ITF, `<name>.itf.json`, as Quint and Apalache write it, drawn as
//!   its variables (see [`itf`]);
//! - ITF seen through a lens, `<name>.lens.json` beside it, or a lens of
//!   the folder that names it with `for`, drawn as a Cox trace is (see
//!   [`lens`]).
//!
//! A trace is named as a map is: by its file, without what it ends in,
//! after its repository's name and `/` for a repository's, as
//! `cox/order`. Unlike a map, a chat that works in a worktree Cox made
//! has its repository's traces as the worktree has them, so that an
//! agent shows the trace it just wrote on its branch.
//!
//! Every rule is here, behind [`any`], [`listed`] and [`told`]: the page
//! draws what it is told and judges nothing, so that the stage, the
//! phone and the agent are told the same. No trace is conformant unless
//! its file, or its lens, says so.
//!
//! - [`drawn`] is the one shape, and what is worked out of a trace read.
//! - [`refs`] is what a trace points at on the Map and in the code.

mod cox;
mod drawn;
mod itf;
mod lens;
mod refs;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use cox_editor::map::MAPS_FOLDER;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

pub use self::drawn::{
    About, Band, BandKind, Cell, Effect, Form, Is, Judged, Link, Mark, Message, Place, Row, Said,
    Source, Step, Time, Trace, Verdict,
};

/// Where a project keeps its traces, under its folder and each
/// repository's: a file each, as `traces/order.json` for the trace named
/// `order`.
pub const FOLDER: &str = "traces";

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
];

/// How a trace and a lens are written, as the agent is told when it names
/// a trace there is none of, or one that does not read.
pub const FORMAT: &str = r#"A trace is a file of `traces` in the project's folder, or in a repository's: `traces/<name>.json`, written by hand from a test's log or a history, or `traces/<name>.itf.json`, ITF as Quint or Apalache write it, read as it is.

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
- `see`, on an actor, a fact or a step: `{"node": id}`, `{"line": [from, to]}`, `{"state": id}`, `{"place": id}` of the map `map` names (the project's first unless given), or `{"code": "path:line"}` from the folder that holds `traces`. A node or a line is a link that opens the map there; a state or a place is named as the map names it, with no link.
- `about.source`: `model_check`, `fault_injection`, `test`, `history` or `hand`; `made` is when, as RFC 3339.
- `verdict.is`: `conformant`, `non_conformant` or `inconclusive`, with a `reason`, and `at`, a step's number or id. Say `inconclusive` when it cannot be told; leave `verdict` out when nothing judged the trace.

A lens, `traces/<name>.lens.json`, draws the ITF trace `<name>.itf.json`, and those of its folder `for` names (`*` for any characters), as lanes. It has the same `title`, `about`, `map`, `actors`, `facts` and `verdict`, with paths into each state where a trace has steps:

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
        /// again only once it, its lens or a map changed.
        tag: String,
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
    pub traces: Vec<Listed>,
    /// What the page gives back as `seen`, to be told the list again
    /// only once a file of a trace or a lens changed.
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
        files(&place.within)
            .keys()
            .any(|file| traced(file).is_some())
    })
}

/// The traces of the project in `folder`, each glanced at: the project's
/// own by name, then each repository's; or `Same`, with no file read,
/// when `seen` is the list's tag still, for the page to ask every few
/// seconds.
#[must_use]
pub fn listed(folder: &Path, seen: Option<&str>) -> Traces {
    let project = Project::of(folder);
    let mut sum = Sha256::new();
    for place in &project.places {
        stamp(&mut sum, &place.within.join(FOLDER), |_| true);
    }
    let tag = tagged(sum);
    if seen == Some(tag.as_str()) {
        return Traces::Same { tag };
    }
    let traces = project
        .named()
        .iter()
        .map(|named| {
            let read = read(named);
            Listed {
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
                    },
                    Err(problems) => Glance::Invalid {
                        problems: problems.len(),
                        first: problems.into_iter().next().unwrap_or_default(),
                    },
                },
            }
        })
        .collect();
    Traces::Listed(Listing {
        project: project.root.file_name().map_or_else(
            || project.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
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
    let all = project.named();
    let own = project
        .directory
        .as_ref()
        .map(|directory| format!("{directory}/{name}"));
    let found = all
        .iter()
        .find(|named| named.name == name)
        .or_else(|| all.iter().find(|named| Some(&named.name) == own.as_ref()));
    let Some(named) = found else {
        return Told::Missing {
            name: name.to_owned(),
            names: all.into_iter().map(|named| named.name).collect(),
        };
    };
    let tag = project.tag(named);
    if seen == Some(tag.as_str()) {
        return Told::Same { tag };
    }
    let read = read(named);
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
                named.repository.as_deref(),
                &named.within,
            );
            Told::Drawn {
                name,
                file,
                lens,
                tag,
                trace: Box::new(drawn::finish(sheet, &atlas)),
            }
        }
    }
}

/// A project, as its traces are found: its folder, and each folder that
/// may hold a [`FOLDER`] of them.
struct Project {
    root: PathBuf,
    /// Of a chat in a worktree Cox made, the repository it is of.
    directory: Option<String>,
    places: Vec<Kept>,
}

/// A folder that may hold traces: the project's, or a repository's
/// checkout.
struct Kept {
    within: PathBuf,
    repository: Option<String>,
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
    /// The folder its [`FOLDER`] is in, which its code paths are from.
    within: PathBuf,
    repository: Option<String>,
    /// That another file is a trace of the same name, if one is.
    clash: Option<String>,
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
}

impl Project {
    /// The project `folder` is of: of a worktree Cox made, its project,
    /// with the worktree in place of the checkout of its repository
    /// while it is there.
    fn of(folder: &Path) -> Self {
        let worktree = crate::worktrees::project_of(folder);
        let root = worktree.map_or(folder, |(project, _)| project);
        let directory = worktree.map(|(_, directory)| directory.to_owned());
        let mut places = vec![Kept {
            within: root.to_owned(),
            repository: None,
        }];
        for (name, checkout) in crate::repositories::of(root) {
            let Some(name) = name else {
                continue;
            };
            let within = if directory.as_ref() == Some(&name) && folder.is_dir() {
                folder.to_owned()
            } else {
                checkout
            };
            places.push(Kept {
                within,
                repository: Some(name),
            });
        }
        Self {
            root: root.to_owned(),
            directory,
            places,
        }
    }

    /// The project's trace files: its own by name, then each
    /// repository's, named after the repository too. Two files that are
    /// traces of one name, as `order.json` beside `order.itf.json`, are
    /// one trace, which does not read.
    fn named(&self) -> Vec<Named> {
        let mut all = Vec::new();
        for place in &self.places {
            let mut stems: BTreeMap<String, Vec<(FileForm, String)>> = BTreeMap::new();
            for file in files(&place.within).into_keys() {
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
                    name: match &place.repository {
                        Some(repository) => format!("{repository}/{stem}"),
                        None => stem.clone(),
                    },
                    stem,
                    file: place.within.join(FOLDER).join(file),
                    form,
                    within: place.within.clone(),
                    repository: place.repository.clone(),
                    clash,
                });
            }
        }
        all
    }

    /// `file` from the project's folder, as the human reads it.
    fn shown(&self, file: &Path) -> String {
        file.strip_prefix(&self.root)
            .unwrap_or(file)
            .display()
            .to_string()
    }

    /// The tag of `named` as it is drawn now: another once its file, a
    /// file of its name, a lens of its folder or a map of the project
    /// changed. It is told from the files' sizes and times, with none
    /// read.
    fn tag(&self, named: &Named) -> String {
        let mut sum = Sha256::new();
        stamp(&mut sum, &named.within.join(FOLDER), |file| {
            file.ends_with(LENS) || traced(file).is_some_and(|(stem, _)| stem == named.stem)
        });
        // The maps are the project's, and its repositories' as their own
        // checkouts have them, for a chat in a worktree too.
        stamp(&mut sum, &self.root.join(MAPS_FOLDER), |_| true);
        for (name, checkout) in crate::repositories::of(&self.root) {
            if name.is_some() {
                stamp(&mut sum, &checkout.join(MAPS_FOLDER), |_| true);
            }
        }
        tagged(sum)
    }
}

/// The files of the [`FOLDER`] in `within`, by name, each with its size
/// and when it changed.
fn files(within: &Path) -> BTreeMap<String, (u64, u128)> {
    stats(&within.join(FOLDER))
}

/// The files of `folder`, by name, each with its size and when it
/// changed.
fn stats(folder: &Path) -> BTreeMap<String, (u64, u128)> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let stat = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            let changed = stat.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let name = entry.file_name().into_string().ok()?;
            Some((name, (stat.len(), changed.as_nanos())))
        })
        .collect()
}

/// Adds the files of `folder` that `counts` takes, by name, as they are
/// now, to `sum`.
fn stamp(sum: &mut Sha256, folder: &Path, counts: impl Fn(&str) -> bool) {
    for (name, (size, changed)) in stats(folder) {
        if counts(&name) {
            sum.update(format!("{}/{name}\0{size}\0{changed}\0", folder.display()));
        }
    }
}

fn tagged(sum: Sha256) -> String {
    let sum = format!("{:x}", sum.finalize());
    sum[..16].to_owned()
}

/// The trace a file named `file` is, by the name it has within its
/// folder, and its form; none for a lens, and for what is no JSON.
fn traced(file: &str) -> Option<(&str, FileForm)> {
    if file.ends_with(LENS) {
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
    let folder = named.within.join(FOLDER);
    let own = folder.join(format!("{}{LENS}", named.stem));
    if own.is_file() {
        return Ok(Some(own));
    }
    let claiming: Vec<String> = files(&named.within)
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
fn read(named: &Named) -> Read {
    let text = |file: &Path| {
        std::fs::read_to_string(file).map_err(|error| vec![format!("{}: {error}", named_of(file))])
    };
    let mut lens = None;
    let sheet = match (&named.clash, named.form) {
        (Some(clash), _) => Err(vec![clash.clone()]),
        (None, FileForm::Cox) => text(&named.file).and_then(|text| cox::read(&text)),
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
    }
}

/// The name of `file` within its folder.
fn named_of(file: &Path) -> String {
    file.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}
