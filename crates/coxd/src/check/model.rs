//! Trying the model of a contract of a pattern (`cox --check <contract>
//! --model`, and the agent's `check_model`), and writing the pattern's
//! test helper (`--test-helper`). What the simulator is asked, and how
//! what it answers reads, is [`crate::pattern`]'s; Quint, a program of
//! its own, is run here.
//!
//! The model is made from the contract alone, so that its runs show
//! nothing of the code: they are traces to look at, and no evidence is
//! written. A refusal writes nothing, and the same contract tried again
//! changes no file, as each search begins from the same seed.

use std::fmt;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::{Refused, Wrote, text_of, tidy, unbound, write};
use crate::contract::{OfPattern, Patternless, of_pattern};
use crate::named::Project;
use crate::pattern::{ALL, Finds, Itf, STEPS, Search, asks, is_helper, tried};
use crate::process::{Output, run_with_deadline};
use crate::trace::{FOLDER, of_the_model, of_the_models};

/// How long one run of Quint may take: the first may have to be fetched.
const DEADLINE: Duration = Duration::from_mins(5);

/// The ways to start Quint, the one to try first before the other: the
/// human's own, or the one npm has.
const QUINTS: [Quint; 2] = [
    Quint {
        program: "quint",
        before: &[],
    },
    Quint {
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
    pub wrote: Vec<Wrote>,
    /// The traces an earlier run of the model left, and this one did
    /// not make again.
    left: Vec<String>,
    /// What no run of the model has in it, in a sentence.
    leaves_out: Option<String>,
}

/// What was found of one fault, or of every one together.
#[derive(Debug)]
struct Searched {
    /// The fault, as the contract lists it.
    fault: &'static str,
    breaks: bool,
    /// The run to look at, as `show_trace` names it, if there is one.
    trace: Option<String>,
}

impl Modelled {
    /// The first trace in which the server does the work more than once,
    /// as `show_trace` names it, if a fault breaks the contract.
    #[must_use]
    pub fn breaks(&self) -> Option<&str> {
        let broken = self.searched.iter().find(|searched| searched.breaks);
        broken?.trace.as_deref()
    }
}

/// What one search came to: the text of the run to look at.
enum Found {
    Break(String),
    /// None, and a run of the fault, if there was one that ended well.
    NoBreak(Option<String>),
}

/// Runs the simulator in a folder with these arguments, and answers how
/// it ended, for when the file it was told to write is not there: it
/// fails when it finds a run too.
pub(super) type Simulates<'s> = dyn Fn(&Path, &[String]) -> io::Result<String> + Sync + 's;

/// Tries the model of the contract `contract` of the project in `folder`:
/// each fault it lists alone, then all of them together when none broke
/// it, and writes a run of each as a trace.
///
/// # Errors
///
/// [`Refused`], with nothing written.
pub fn model(folder: &Path, contract: &str) -> Result<Modelled, Refused> {
    let project = Project::of(folder);
    let of = named(&project, contract)?;
    let quint = Quint::found().map_err(not_tried)?;
    tried_by(&project, &of, &|within, args| {
        quint.run(within, args).map(|output| quint.ended(&output))
    })
}

fn not_tried(problem: String) -> Refused {
    Refused::Model { problem }
}

/// The contract of a pattern that a chat in `project` names `contract`.
pub(super) fn named(project: &Project, contract: &str) -> Result<OfPattern, Refused> {
    of_pattern(project, contract, project.directory.as_deref()).map_err(|why| match why {
        Patternless::Unbound(why) => unbound(why),
        Patternless::Plain { file } => Refused::Asked {
            problems: vec![format!(
                "{file} names no `pattern`: only a contract of one has a model and a test helper"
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
    let traces = of.within.join(FOLDER);
    let alone = of.pattern.searches();
    let together = of.pattern.together();
    // Told before the minutes a model may take.
    for search in alone.iter().chain(&together) {
        file_of(project, &traces, &search.trace(&of.stem))?;
    }
    let scratch = Scratch::new().map_err(|error| not_tried(error.to_string()))?;
    let look = |search: &Search<'_>| looked(search, &of.stem, &scratch.0, simulates);
    let found = std::thread::scope(|scope| {
        let searches = alone.iter().map(|search| scope.spawn(|| look(search)));
        let searches: Vec<_> = searches.collect();
        let found = searches.into_iter().map(|search| {
            let found = search.join();
            found.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });
        found.collect::<Result<Vec<_>, _>>()
    });
    let mut all: Vec<(&Search<'_>, Found)> = alone.iter().zip(found.map_err(not_tried)?).collect();
    let none_broke = all.iter().all(|(_, it)| matches!(it, Found::NoBreak(_)));
    if let Some(search) = together.as_ref().filter(|_| none_broke) {
        all.push((search, look(search).map_err(not_tried)?));
    }
    written(project, of, &traces, all)
}

/// Looks for a run that breaks the contract, and else for one to show,
/// in a folder of its own in `scratch`.
fn looked(
    search: &Search<'_>,
    contract: &str,
    scratch: &Path,
    simulates: &Simulates<'_>,
) -> Result<Found, String> {
    let within = scratch.join(search.word());
    let files = || -> io::Result<()> {
        std::fs::create_dir(&within)?;
        let mut files = search.files().into_iter();
        files.try_for_each(|(name, text)| std::fs::write(within.join(name), text))
    };
    files().map_err(|error| format!("{}: {error}", within.display()))?;
    let run = |finds: Finds| {
        shortest(finds, &within, simulates)?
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
fn shortest(finds: Finds, within: &Path, simulates: &Simulates<'_>) -> Result<Option<Itf>, String> {
    let mut found = None;
    let mut steps = STEPS;
    while steps > 0 {
        let out = format!("{}-{steps}.itf.json", finds.invariant());
        let ended = simulates(within, &asks(finds, steps, &out))
            .map_err(|error| format!("Quint does not start: {error}"))?;
        let text = std::fs::read_to_string(within.join(&out)).map_err(|_| ended)?;
        let itf =
            Itf::read(&text).map_err(|error| format!("Quint's run does not read: {error}"))?;
        if !itf.breaks() {
            break;
        }
        // Fewer each time, whatever the simulator answers.
        steps = itf.steps().min(steps) - 1;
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
    let mut left = of_the_models(traces, &of.stem);
    let mut wrote = Vec::new();
    let mut searched = Vec::new();
    for (search, found) in all {
        let breaks = matches!(found, Found::Break(_));
        let (Found::Break(text) | Found::NoBreak(Some(text))) = found else {
            searched.push(Searched {
                fault: search.word(),
                breaks,
                trace: None,
            });
            continue;
        };
        let stem = search.trace(&of.stem);
        let file = file_of(project, traces, &stem)?;
        wrote.push(Wrote {
            file: project.shown(&file),
            changed: write::file(&file, &text).map_err(super::io(project, &file))?,
            records: None,
        });
        left.retain(|left| *left != stem);
        searched.push(Searched {
            fault: search.word(),
            breaks,
            trace: Some(search.trace(&of.name)),
        });
    }
    let left = left.into_iter();
    Ok(Modelled {
        contract: of.name.clone(),
        leaves_out: of.pattern.leaves_out(),
        searched,
        wrote,
        left: left
            .map(|stem| project.shown(&traces.join(format!("{stem}.json"))))
            .collect(),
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
        changed: write::file(&file, &of.pattern.helper(&of.stem))
            .map_err(super::io(&project, &file))?,
        records: None,
    })
}

/// Quint, as it is started.
#[derive(Debug)]
struct Quint {
    program: &'static str,
    before: &'static [&'static str],
}

impl Quint {
    /// The first of [`QUINTS`] there is, once it answered: npm fetches it
    /// here, before several are started at once.
    fn found() -> Result<&'static Self, String> {
        let scratch = Scratch::new().map_err(|error| error.to_string())?;
        for quint in &QUINTS {
            match quint.run(&scratch.0, &["--version".to_owned()]) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{} does not start: {error}", quint.program)),
                Ok(output) if output.success() => return Ok(quint),
                Ok(output) => return Err(quint.ended(&output)),
            }
        }
        Err(
            "it needs Quint: put `quint` on the PATH, or Node.js, whose `npx` fetches it"
                .to_owned(),
        )
    }

    fn run(&self, within: &Path, args: &[String]) -> io::Result<Output> {
        let mut command = Command::new(self.program);
        command.args(self.before).args(args).current_dir(within);
        run_with_deadline(&mut command, None, DEADLINE, |_| {})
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
        format!("{} ended with {how}:\n{}", self.program, said.trim())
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
        let word = |searched: &Searched| match searched.fault {
            ALL => "all of them together",
            fault => fault,
        };
        let width = self.searched.iter().map(|searched| word(searched).len());
        let width = width.max().unwrap_or(0);
        for searched in &self.searched {
            let found = if searched.breaks {
                "breaks".to_owned()
            } else {
                format!("no break found in {}", tried())
            };
            write!(f, "  {:width$}  {found}", word(searched))?;
            match &searched.trace {
                Some(trace) => writeln!(f, ": {trace}")?,
                None => writeln!(f, ", and no run in which it happened and was answered")?,
            }
        }
        if self.searched.is_empty() {
            writeln!(f, "  nothing was tried: the contract lists no fault")?;
        } else if let Some(granted) = &self.leaves_out {
            writeln!(f, "  Taken for granted in each: {granted}")?;
        }
        for wrote in &self.wrote {
            writeln!(f, "{wrote}")?;
        }
        for left in &self.left {
            writeln!(
                f,
                "{left} is from an earlier run of the model, and this one did not make it again: \
                 it can go"
            )?;
        }
        writeln!(
            f,
            "The model is made from the contract alone and shows nothing of the code, so no \
             evidence was written."
        )
    }
}
