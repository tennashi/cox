//! Trying the model of a contract of a pattern (`cox --check <contract>
//! --model`, and the agent's `check_contract`), and writing the pattern's
//! test helper (`--test-helper`). What the simulator is asked, and how
//! what it answers reads, is [`crate::pattern`]'s; Quint, a program of
//! its own, is run here.
//!
//! A contract with a specification of its own has each `val` that it
//! names a property by tried too, as the specification has it, and what
//! was found is kept in its folder `model`, in `vals.jsonl`, with each
//! run that breaks one as Quint wrote it, in `model/itf`.
//!
//! The model is made from the contract alone, so that its runs show
//! nothing of the code: they are traces to look at, in the contract's
//! folder `model`, and no evidence is written. What is there of an
//! earlier run of the model, and is not made again, is deleted. A refusal
//! writes and deletes nothing, and the same contract tried again changes
//! no file, as each search begins from the same seed.

use std::collections::BTreeSet;
use std::fmt;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::{Refused, Wrote, text_of, tidy, unbound, write};
use crate::contract::{
    OfModel, OfPattern, Patternless, VAL_RUN, ValRan, of_model, of_pattern, val_runs_of, vals_of,
    vals_written,
};
use crate::named::Project;
use crate::pattern::{Finds, Itf, Runs, STEPS, Search, Tried, asks, is_helper};
use crate::process::{Output, run_with_deadline};
use crate::shelf::MODEL;
use crate::trace::{made_in, of_the_model};

/// How long one run of Quint may take: the first may have to be fetched.
const DEADLINE: Duration = Duration::from_mins(5);

/// The ways to start Quint, the one to try first before the other: the
/// human's own, or the one npm has.
const QUINTS: [Start<'_>; 2] = [
    Start {
        program: "quint",
        before: &[],
    },
    Start {
        program: "npx",
        before: &["-y", "@informalsystems/quint@0.35.0"],
    },
];

/// What trying the model of a contract found and wrote. Its `Display` is
/// what the command line prints and the agent is answered.
#[derive(Debug)]
pub struct Modelled {
    /// The contract, as `show_contract` names it.
    pub contract: String,
    searched: Vec<Searched>,
    /// What was found of each `val` of its own specification, by the
    /// property it says.
    vals: Vec<(String, ValRan)>,
    pub wrote: Vec<Wrote>,
    /// The traces of an earlier run of the model that this one did not
    /// make again, and their checks, deleted.
    gone: Vec<String>,
}

/// What was found of a property in one scenario, or with everything the
/// contract lists at once.
#[derive(Debug)]
struct Searched {
    /// What was asked about, as a check names it: `no-duplicate.normal`,
    /// or the property alone.
    target: String,
    breaks: bool,
    /// The run to look at, as `show_trace` names it, if there is one.
    trace: Option<String>,
}

impl Modelled {
    /// Whether a property does not hold.
    #[must_use]
    pub fn breaks(&self) -> bool {
        self.searched.iter().any(|searched| searched.breaks)
            || self.vals.iter().any(|(_, ran)| ran.breaks)
    }

    /// The first trace in which a property does not hold, as `show_trace`
    /// names it, if there is one.
    #[must_use]
    pub fn shows(&self) -> Option<&str> {
        let broken = self.searched.iter().find(|searched| searched.breaks);
        broken?.trace.as_deref()
    }
}

/// What one search came to: the text of the run to look at.
enum Found {
    Break(String),
    /// None, and a run of the scenario, if there was one that ended well.
    NoBreak(Option<String>),
}

/// Runs the simulator in a folder with these arguments, and answers how
/// it ended, for when the file it was told to write is not there: it
/// fails when it finds a run too.
pub(super) type Simulates<'s> = dyn Fn(&Path, &[String]) -> io::Result<String> + Sync + 's;

/// Tries the model of the contract `contract` of the project in `folder`:
/// each property in each scenario it is tried with, then a property that
/// broke in none with all that may go wrong at once, and writes a run of
/// each as a trace.
///
/// # Errors
///
/// [`Refused`], with nothing written.
pub fn model(folder: &Path, contract: &str) -> Result<Modelled, Refused> {
    model_by(folder, contract, &QUINTS)
}

/// [`model`], with the ways to start Quint.
pub(super) fn model_by(
    folder: &Path,
    contract: &str,
    quints: &[Start<'_>],
) -> Result<Modelled, Refused> {
    let project = Project::of(folder);
    let mut own = of_model(&project, contract, project.directory.as_deref());
    let of = match of_named(&project, contract) {
        Ok(of) => Some(of),
        Err(Patternless::Plain { .. }) if own.is_some() => None,
        Err(why) => return Err(refused(why)),
    };
    if of.is_some() {
        own = own.filter(|own| !own.said.properties.is_empty());
    }
    // Told before Quint is looked for: a run of the model shows nothing of
    // the code or the Map, so only the specification's side counts.
    if let Some(why) = super::unpaired(folder, contract, |all| all.spec) {
        return Err(why);
    }
    let quint = Quint::found(quints, &std::env::temp_dir()).map_err(not_tried)?;
    let simulates =
        |within: &Path, args: &[String]| quint.run(within, args).map(|output| quint.ended(&output));
    // First, as a specification that does not read is told at once.
    let vals = own
        .as_ref()
        .map(|own| vals_by(own, &simulates))
        .transpose()?;
    let modelled = match &of {
        Some(of) => tried_by(&project, of, &simulates)?,
        None => Modelled::of(own.as_ref().map_or(contract, |own| &own.name)),
    };
    match (own, vals) {
        (Some(own), Some(vals)) => modelled.with_vals(&project, &own, vals),
        _ => Ok(modelled),
    }
}

impl Modelled {
    /// Of the contract `name`, with nothing tried yet.
    pub(super) fn of(name: &str) -> Self {
        Self {
            contract: name.to_owned(),
            searched: Vec::new(),
            vals: Vec::new(),
            wrote: Vec::new(),
            gone: Vec::new(),
        }
    }

    /// With what was found of each `val` of the contract `own`, kept in
    /// its folder.
    pub(super) fn with_vals(
        mut self,
        project: &Project,
        own: &OfModel,
        vals: Vec<(String, Looked)>,
    ) -> Result<Self, Refused> {
        let kept = kept(project, own, &vals)?;
        self.wrote.extend(kept.wrote);
        self.gone.extend(kept.gone);
        self.vals = (vals.into_iter())
            .map(|(id, looked)| (id, looked.ran))
            .collect();
        Ok(self)
    }
}

/// What was found of a `val`: what is kept of it, and the run that breaks
/// it, as its file is to say it.
#[derive(Clone, Debug)]
pub(super) struct Looked {
    pub ran: ValRan,
    run: Option<String>,
}

/// Tries each `val` that the contract `of` names a property by, in the
/// specification it has of its own.
pub(super) fn vals_by(
    of: &OfModel,
    simulates: &Simulates<'_>,
) -> Result<Vec<(String, Looked)>, Refused> {
    let file = &of.said.file;
    let files = of.files.as_ref().map_err(|why| not_tried(why.en.clone()))?;
    if of.said.properties.is_empty() {
        return Err(Refused::Asked {
            problems: vec![
                "model.properties names no `val`: say which one each invariant is".to_owned(),
            ],
        });
    }
    let sum = ValRan::sum(&files.all, &of.said.main);
    let runs = Runs {
        file,
        main: &of.said.main,
    };
    let scratch = Scratch::new().map_err(|error| not_tried(error.to_string()))?;
    let within = files.copied(&scratch.0);
    let within = within.map_err(|error| not_tried(error.to_string()))?;
    let look = |val: &str| -> Result<Looked, String> {
        let found = shortest(runs, val, &within, simulates)?;
        Ok(Looked {
            ran: ValRan {
                val: val.to_owned(),
                of: sum.clone(),
                breaks: found.is_some(),
                tried: Tried::ASKED,
                steps: found.as_ref().map_or_else(Vec::new, Itf::walk),
                itf: (found.as_ref()).map(|_| ValRan::kept_as(&of.said.main, val)),
            },
            run: found.as_ref().map(Itf::kept),
        })
    };
    // Two properties may be one `val`.
    let vals: BTreeSet<&String> = of.said.properties.values().collect();
    let found = std::thread::scope(|scope| {
        let looking = vals.iter().map(|val| scope.spawn(|| look(val)));
        let looking: Vec<_> = looking.collect();
        let found = looking.into_iter().map(|looking| {
            let found = looking.join();
            found.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });
        found.collect::<Result<Vec<_>, _>>()
    });
    let found = found.map_err(not_tried)?;
    let of_val = |val: &String| found.iter().find(|one| one.ran.val == *val).cloned();
    let ran = of.said.properties.iter();
    let ran = ran.filter_map(|(id, val)| Some((id.clone(), of_val(val)?)));
    Ok(ran.collect())
}

/// What keeping what was found of the `val`s wrote, and the runs of an
/// earlier time that it deleted.
pub(super) struct Kept {
    pub wrote: Vec<Wrote>,
    pub gone: Vec<String>,
}

/// Keeps `vals` in the folder of the contract `of`: what was found of
/// each, and the run that breaks it. A run kept before that none of
/// `vals` is of now is deleted.
pub(super) fn kept(
    project: &Project,
    of: &OfModel,
    vals: &[(String, Looked)],
) -> Result<Kept, Refused> {
    let home = of.home.folder();
    let _lock = write::lock(&home).map_err(super::io(project, &home))?;
    // Two properties may be one `val`.
    let mut all: Vec<&Looked> = Vec::new();
    for (_, looked) in vals {
        if all.iter().all(|one| one.ran.val != looked.ran.val) {
            all.push(looked);
        }
    }
    let folder = val_runs_of(&home);
    let runs = all.iter().filter_map(|one| {
        let file = folder.join(format!("{}{VAL_RUN}", one.ran.itf.as_ref()?));
        Some((file, one.run.as_ref()?))
    });
    let runs: Vec<(PathBuf, &String)> = runs.collect();
    // Before any is written, as a disk may take two names for one.
    let gone: Vec<PathBuf> = (runs_in(project, &folder)?.into_iter())
        .filter(|before| runs.iter().all(|(file, _)| file != before))
        .collect();
    let gone = super::deleted(project, &gone)?;
    let found: Vec<ValRan> = all.iter().map(|one| one.ran.clone()).collect();
    let found = vals_written(&found);
    let texts = std::iter::once((vals_of(&home), &found)).chain(runs);
    let mut wrote = Vec::new();
    for (file, text) in texts {
        wrote.push(Wrote {
            file: project.shown(&file),
            changed: write::file(&file, text).map_err(super::io(project, &file))?,
            of: None,
        });
    }
    if !gone.is_empty() {
        gone_if_empty(&folder).map_err(super::io(project, &folder))?;
    }
    Ok(Kept { wrote, gone })
}

/// Takes the folder `folder` away, unless something is in it.
fn gone_if_empty(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
        _ => Ok(()),
    }
}

/// The runs kept in `folder`, which may not be there: the files Cox
/// writes there, by their names. What else is there is another's, and is
/// left.
fn runs_in(project: &Project, folder: &Path) -> Result<Vec<PathBuf>, Refused> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(Refused::InTheWay {
                file: project.shown(folder),
                why: format!("the runs of the model are kept in this folder: {error}"),
            });
        }
    };
    let files = entries.flatten().filter(|entry| {
        let named = entry.file_name();
        let is_run = named.to_str().is_some_and(|name| name.ends_with(VAL_RUN));
        // A link is not followed: what it leads to is not here.
        is_run && entry.file_type().is_ok_and(|kind| kind.is_file())
    });
    Ok(files.map(|entry| entry.path()).collect())
}

fn not_tried(problem: String) -> Refused {
    Refused::Model { problem }
}

fn of_named(project: &Project, contract: &str) -> Result<OfPattern, Patternless> {
    of_pattern(project, contract, project.directory.as_deref())
}

/// Why a contract of no pattern has no model.
fn refused(why: Patternless) -> Refused {
    match why {
        Patternless::Unbound(why) => unbound(why),
        Patternless::Plain { file } => Refused::Asked {
            problems: vec![format!(
                "{file} has no model: it names no `pattern`, and no specification of its own in \
                 `model`"
            )],
        },
    }
}

/// The contract of a pattern that a chat in `project` names `contract`.
pub(super) fn named(project: &Project, contract: &str) -> Result<OfPattern, Refused> {
    of_named(project, contract).map_err(|why| match why {
        Patternless::Unbound(why) => unbound(why),
        Patternless::Plain { file } => Refused::Asked {
            problems: vec![format!(
                "{file} names no `pattern`: only a contract of one has a test helper"
            )],
        },
    })
}

/// [`model`] of the contract `of`, with `simulates` to run it.
pub(super) fn tried_by(
    project: &Project,
    of: &OfPattern,
    simulates: &Simulates<'_>,
) -> Result<Modelled, Refused> {
    let traces = of.home.model();
    let alone = of.pattern.searches();
    // Told before the minutes a model may take.
    for search in alone.iter().chain(&of.pattern.together(|_| false)) {
        file_of(project, &traces, &search.target())?;
    }
    let scratch = Scratch::new().map_err(|error| not_tried(error.to_string()))?;
    let look = |search: &Search<'_>| looked(search, &of.home.stem, &scratch.0, simulates);
    let look_at = |searches: &[Search<'_>]| {
        std::thread::scope(|scope| {
            let looking = searches.iter().map(|search| scope.spawn(|| look(search)));
            let looking: Vec<_> = looking.collect();
            let found = looking.into_iter().map(|looking| {
                let found = looking.join();
                found.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            });
            found.collect::<Result<Vec<_>, _>>()
        })
        .map_err(not_tried)
    };
    let found = look_at(&alone)?;
    let broke = |property: &str| {
        let mut found = alone.iter().zip(&found);
        found.any(|(search, it)| search.property() == property && matches!(it, Found::Break(_)))
    };
    let together = of.pattern.together(broke);
    let found = found.into_iter().chain(look_at(&together)?);
    let all = alone.iter().chain(&together).zip(found).collect();
    written(project, of, &traces, all)
}

/// Looks for a run that breaks the property, and else for one to show,
/// in a folder of its own in `scratch`.
fn looked(
    search: &Search<'_>,
    contract: &str,
    scratch: &Path,
    simulates: &Simulates<'_>,
) -> Result<Found, String> {
    let within = scratch.join(search.target());
    let files = || -> io::Result<()> {
        std::fs::create_dir(&within)?;
        let mut files = search.files().into_iter();
        files.try_for_each(|(name, text)| std::fs::write(within.join(name), text))
    };
    files().map_err(|error| format!("{}: {error}", within.display()))?;
    let run = |finds: Finds| {
        shortest(Runs::INSTANCE, search.invariant(finds), &within, simulates)?
            .map(|itf| search.run(contract, finds, &itf))
            .transpose()
    };
    Ok(match run(Finds::Break)? {
        Some(text) => Found::Break(text),
        None => Found::NoBreak(run(Finds::Witness)?),
    })
}

/// A run that is what is looked for, if there is one: the first one
/// found, then one of fewer steps for as long as there is one, as a
/// random run wanders, and a person is to read it.
fn shortest(
    of: Runs<'_>,
    invariant: &str,
    within: &Path,
    simulates: &Simulates<'_>,
) -> Result<Option<Itf>, String> {
    let mut found = None;
    let mut steps = STEPS;
    while steps > 0 {
        let out = format!("{invariant}-{steps}.itf.json");
        let ended = simulates(within, &asks(of, invariant, steps, &out))
            .map_err(|error| format!("Quint does not start: {error}"))?;
        let text = std::fs::read_to_string(within.join(&out)).map_err(|_| ended)?;
        let itf =
            Itf::read(&text).map_err(|error| format!("Quint's run does not read: {error}"))?;
        if !itf.breaks() {
            break;
        }
        // Fewer each time, whatever the simulator answers.
        steps = itf.steps().min(steps).saturating_sub(1);
        found = Some(itf);
    }
    Ok(found)
}

/// Writes the runs found as traces, each only if it changes, and tells
/// what was found.
fn written(
    project: &Project,
    of: &OfPattern,
    traces: &Path,
    all: Vec<(&Search<'_>, Found)>,
) -> Result<Modelled, Refused> {
    let home = of.home.folder();
    let _lock = write::lock(&home).map_err(super::io(project, &home))?;
    let mut runs = Vec::new();
    let mut searched = Vec::new();
    for (search, found) in all {
        let breaks = matches!(found, Found::Break(_));
        let (Found::Break(text) | Found::NoBreak(Some(text))) = found else {
            searched.push(Searched {
                target: search.target(),
                breaks,
                trace: None,
            });
            continue;
        };
        let stem = search.target();
        let file = file_of(project, traces, &stem)?;
        runs.push((file, text));
        searched.push(Searched {
            target: search.target(),
            breaks,
            trace: Some(format!("{}/{MODEL}/{stem}", of.name)),
        });
    }
    // Before any is written, as a disk may take two names for one.
    let made = |stem: &str| {
        let mut files = runs.iter().filter_map(|(file, _)| file.file_stem());
        files.any(|made| made == stem)
    };
    let gone: Vec<PathBuf> = (made_in(traces).into_iter())
        .filter(|(stem, _)| !made(stem))
        .map(|(_, file)| file)
        .collect();
    let gone = super::deleted(project, &gone)?;
    let mut wrote = Vec::new();
    for (file, text) in runs {
        wrote.push(Wrote {
            file: project.shown(&file),
            changed: write::file(&file, &text).map_err(super::io(project, &file))?,
            of: None,
        });
    }
    Ok(Modelled {
        contract: of.name.clone(),
        searched,
        vals: Vec::new(),
        wrote,
        gone,
    })
}

/// The file of `traces` to write the trace `stem` as.
fn file_of(project: &Project, traces: &Path, stem: &str) -> Result<PathBuf, Refused> {
    of_the_model(traces, stem).map_err(|(file, why)| Refused::InTheWay {
        file: project.shown(&file),
        why,
    })
}

/// Writes the test helper of the contract `contract` of the project in
/// `folder` into `file`, from that folder, with the contract's numbers.
///
/// # Errors
///
/// [`Refused`], with nothing written: also when `file` is there and is
/// no helper.
pub fn test_helper(folder: &Path, contract: &str, file: &Path) -> Result<Wrote, Refused> {
    let project = Project::of(folder);
    let of = named(&project, contract)?;
    let file = tidy(&folder.join(file));
    let before = text_of(&file).map_err(super::io(&project, &file))?;
    if before.is_some_and(|text| !is_helper(&text)) {
        return Err(Refused::InTheWay {
            file: project.shown(&file),
            why: "it is there, and is no test helper Cox wrote: name another file".to_owned(),
        });
    }
    Ok(Wrote {
        file: project.shown(&file),
        changed: write::file(&file, &of.pattern.helper(&of.home.stem))
            .map_err(super::io(&project, &file))?,
        of: None,
    })
}

/// A way to start Quint.
#[derive(Clone, Copy, Debug)]
pub(super) struct Start<'s> {
    pub program: &'s str,
    pub before: &'s [&'s str],
}

/// Quint, as it is started.
#[derive(Debug)]
pub(super) struct Quint<'s> {
    start: Start<'s>,
    /// The folder npm is to keep what it fetches in, where its own
    /// cannot be written, as in an agent's sandbox.
    cache: Option<PathBuf>,
}

impl<'s> Quint<'s> {
    /// The first of `starts` there is, once it answered: npm fetches it
    /// here, before several are started at once. Where npm may not write
    /// its own cache, it is given one in `temp`, which is kept, so that
    /// the next run fetches nothing. That one is tried after any failure
    /// once it is there: with no network, npm fails before it writes.
    pub(super) fn found(starts: &[Start<'s>], temp: &Path) -> Result<Self, String> {
        let scratch = Scratch::new().map_err(|error| error.to_string())?;
        for &start in starts {
            let mut quint = Self { start, cache: None };
            let answers = |quint: &Self| match quint.run(&scratch.0, &["--version".to_owned()]) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(format!("{} does not start: {error}", start.program)),
                Ok(output) => Ok(Some(output)),
            };
            let Some(mut output) = answers(&quint)? else {
                continue;
            };
            let cache = cache_of(temp, start);
            if !output.success() && (npm_may_not_write(&output) || cache.exists()) {
                quint.cache = Some(made(cache)?);
                output = answers(&quint)?.unwrap_or(output);
            }
            if output.success() {
                return Ok(quint);
            }
            return Err(quint.ended(&output));
        }
        Err(
            "it needs Quint: put `quint` on the PATH, or Node.js, whose `npx` fetches it"
                .to_owned(),
        )
    }

    pub(super) fn run(&self, within: &Path, args: &[String]) -> io::Result<Output> {
        let mut command = Command::new(self.start.program);
        if let Some(cache) = &self.cache {
            // Of one version, so what it holds is never out of date, and
            // is used with no network.
            command.arg("--cache").arg(cache).arg("--prefer-offline");
        }
        let args = args.iter().map(String::as_str);
        command.args(self.start.before.iter().copied().chain(args));
        run_with_deadline(command.current_dir(within), None, DEADLINE, |_| {})
    }

    /// How it ended, and what it printed.
    fn ended(&self, output: &Output) -> String {
        let said = [&output.stdout, &output.stderr]
            .map(|said| String::from_utf8_lossy(said).trim().to_owned())
            .join("\n");
        let how = match output.status {
            Some(status) => status.to_string(),
            None => format!("no answer after {} minutes", DEADLINE.as_secs() / 60),
        };
        let cache = self.cache.as_ref().map_or_else(String::new, |cache| {
            let cache = cache.display();
            format!(" (with npm's cache in {cache})")
        });
        format!(
            "{} ended with {how}{cache}:\n{}",
            self.start.program,
            said.trim()
        )
    }
}

/// Whether npm says that it was refused a file it was to write. It
/// blames files of root's, and tells to `chown` them, whatever refused.
fn npm_may_not_write(output: &Output) -> bool {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("npm "))
        .filter_map(|said| said.split_once(" code "))
        .any(|(_, code)| ["EPERM", "EACCES", "EROFS"].contains(&code.trim()))
}

/// The folder in `temp` for npm to keep what it fetches for `start` in.
/// It is of the one version `start` names: npm finds no newer one than a
/// cache it prefers knows of.
fn cache_of(temp: &Path, start: Start<'_>) -> PathBuf {
    let package = start.before.last().unwrap_or(&start.program);
    let package = package.rsplit('/').next().unwrap_or(package);
    // SAFETY: `getuid` has no preconditions and cannot fail.
    let me = unsafe { libc::getuid() };
    temp.join(format!("cox-{package}-{me}"))
}

/// The npm cache `folder`, made unless it is there. What it holds is
/// run, so one that others may write, as one another user put there
/// first, is refused.
fn made(folder: PathBuf) -> Result<PathBuf, String> {
    // SAFETY: `getuid` has no preconditions and cannot fail.
    let me = unsafe { libc::getuid() };
    let told = |error: io::Error| format!("{}: {error}", folder.display());
    match DirBuilder::new().mode(0o700).create(&folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(told(error)),
        _ => {}
    }
    let found = std::fs::symlink_metadata(&folder).map_err(told)?;
    if found.is_dir() && found.uid() == me && found.mode() & 0o022 == 0 {
        Ok(folder)
    } else {
        Err(format!(
            "{}, for npm's cache, is no folder that only you may write: take it away",
            folder.display()
        ))
    }
}

/// A folder of one run of the model among the system's temporary files,
/// taken away with all in it when it is dropped.
struct Scratch(PathBuf);

/// How many of them this process made.
static MADE: AtomicU64 = AtomicU64::new(0);

impl Scratch {
    fn new() -> io::Result<Self> {
        loop {
            let nth = MADE.fetch_add(1, Ordering::Relaxed);
            let folder =
                std::env::temp_dir().join(format!("cox-model-{}-{nth}", std::process::id()));
            // One that is there was left by a process that had this id.
            match DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => {
                    let made = Self(folder);
                    // `npx` runs a package of the nearest project above
                    // before its own: this makes that one here, and not
                    // what another user may have put among the system's
                    // temporary files.
                    std::fs::write(made.0.join("package.json"), "{ \"private\": true }\n")?;
                    return Ok(made);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl fmt::Display for Modelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "the model of the contract {}:", self.contract)?;
        let width = self.searched.iter().map(|searched| searched.target.len());
        let width = width.max().unwrap_or(0);
        for searched in &self.searched {
            let found = if searched.breaks {
                "breaks".to_owned()
            } else {
                format!("no break found in {}", Tried::ASKED)
            };
            write!(f, "  {:width$}  {found}", searched.target)?;
            match &searched.trace {
                Some(trace) => writeln!(f, ": {trace}")?,
                None => writeln!(f, ", and no run in which it happened and was answered")?,
            }
        }
        let width = self.vals.iter().map(|(id, ran)| id.len() + ran.val.len());
        let width = width.max().unwrap_or(0) + 3;
        for (id, ran) in &self.vals {
            let name = format!("{id} ({})", ran.val);
            write!(f, "  {name:width$}  ")?;
            if ran.breaks {
                let steps = ran.steps.len().saturating_sub(1);
                let s = if steps == 1 { "" } else { "s" };
                writeln!(f, "breaks, in {steps} step{s}")?;
                for (nth, step) in ran.steps.iter().enumerate().skip(1) {
                    writeln!(f, "    {nth}. {step}")?;
                }
            } else {
                writeln!(f, "no break found in {}", ran.tried)?;
            }
        }
        for (id, ran) in &self.vals {
            let steps = ran.steps.iter().enumerate().skip(1);
            let unnamed = steps.filter(|(_, step)| !step.is_named());
            let unnamed: Vec<String> = unnamed.map(|(nth, _)| nth.to_string()).collect();
            if unnamed.is_empty() {
                continue;
            }
            let (s, has) = if unnamed.len() == 1 {
                ("", "has")
            } else {
                ("s", "have")
            };
            writeln!(
                f,
                "warning: {id} ({}): step{s} {} {has} no action name, so what plays the run in \
                 the code cannot tell what to do there. Quint names no action that is an `any \
                 {{ … }}` itself: make each of its branches an action of its own name.",
                ran.val,
                unnamed.join(", ")
            )?;
        }
        for wrote in &self.wrote {
            writeln!(f, "{wrote}")?;
        }
        for gone in &self.gone {
            writeln!(
                f,
                "deleted {gone}: an earlier run of the model made it, and this one did not"
            )?;
        }
        writeln!(
            f,
            "The model is made from the contract alone and shows nothing of the code, so no \
             evidence was written."
        )
    }
}
