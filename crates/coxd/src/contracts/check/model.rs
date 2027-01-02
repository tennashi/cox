//! Trying the model of a contract of a pattern (`cox --check <contract>
//! --model`, and the agent's `check_contract`), and writing the pattern's
//! test helper (`--test-helper`). What the simulator is asked, and how
//! what it answers reads, is [`crate::contracts::pattern`]'s; Quint, a program of
//! its own, is run here.
//!
//! A contract with a specification of its own has each `val` that it
//! names a property by tried too, as the specification has it, and what
//! was found is kept in its folder `model`, in `vals.jsonl`, with each
//! run that breaks one as Quint wrote it, in `model/itf`. Where a
//! property holds, a run is looked for that comes to each state the
//! contract says it speaks of (`model.reaches`), and is kept there too:
//! with none, the property may hold of nothing, which is told and breaks
//! nothing. A state listed for one scene is looked for in that module
//! alone, whether the property holds there or not. And each module is
//! run once more for each switch it gives `true` (a constant that
//! something holds only with, as `CHECKED implies …`), with that switch
//! given `false`, for the properties that hold in it: a switch that none
//! of them breaks without may guard nothing, which is told and breaks
//! nothing either. A property that breaks without a switch in one module
//! is not kept of the modules after it, and is not looked for there once
//! that is known: one run tells that the switch guards it.
//!
//! Then a run is looked for that takes each action the modules choose
//! among as they step ([`takes_by`]), so that one the model can never
//! take is known. One that a run found before took is that run up to it.
//! An action none takes is told, and breaks nothing.
//!
//! The model is made from the contract alone, so that its runs show
//! nothing of the code: they are traces to look at, in the contract's
//! folder `model`, and no evidence is written. What is there of an
//! earlier run of the model, and is not made again, is deleted. A refusal
//! writes and deletes nothing, and the same contract tried again changes
//! no file, as each search begins from the same seed.

use std::collections::VecDeque;
use std::fmt;
use std::fs::DirBuilder;
use std::io;
use std::num::NonZero;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::tlc;
use super::{Refused, Wrote, text_of, tidy, unbound, write};
use crate::contracts::contract::{
    ModelChecker, ModelEnding, ModelModule, ModelPlainFlag, ModelReach, ModelSpec, ModelSwitch,
    ModelTakes, OfModel, OfPattern, Patternless, SwitchCell, SwitchOff, Switched, TAKEN,
    TAKES_INIT, TAKES_STEP, VAL_RUN, ValIs, ValRan, ValSeeks, model_checker_of, model_computed_of,
    model_temporal_of, of_model, of_pattern, plain_flags_of, switch_judged, switches_of, takes_of,
    val_runs_of, vals_of, vals_written,
};
use crate::contracts::named::Project;
use crate::contracts::pattern::{Finds, Itf, Runs, STEPS, Search, Step, Tried, asks, is_helper};
use crate::contracts::shelf::MODEL;
use crate::contracts::trace::{made_in, of_the_model};
use crate::programs::process::{Output, run_with_deadline};

/// How long one run of Quint may take: the first may have to be fetched.
const DEADLINE: Duration = Duration::from_mins(5);

/// How long searches for a run that takes each action are begun, of all
/// the modules together: such a run is only to be looked at, and what a
/// contract claims is not to wait for it without an end.
const TAKES_WITHIN: Duration = Duration::from_mins(15);

/// How many runs of Quint go at once: each takes a core for as long as
/// it finds nothing, and a contract may ask for far more than there are.
pub(super) const AT_ONCE: usize = 8;

/// What Quint prints before the name of an invariant that a run breaks.
const BROKE: &str = "❌";

/// What trying the model of a contract found and wrote. Its `Display` is
/// what the command line prints and the agent is answered.
#[derive(Debug)]
pub struct Modelled {
    /// The contract, as `show_contract` names it.
    pub contract: String,
    searched: Vec<Searched>,
    /// What was found of the `val`s of its own specification.
    vals: OfVals,
    pub wrote: Vec<Wrote>,
    /// The traces of an earlier run of the model that this one did not
    /// make again, and their checks, deleted.
    gone: Vec<String>,
    /// What was found of its second model, one level in, if it has one.
    inside: Option<Box<Modelled>>,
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
    /// Whether a property does not hold. One that breaks with a switch
    /// off alone holds: that is what the switch is for.
    #[must_use]
    pub fn breaks(&self) -> bool {
        self.searched.iter().any(|searched| searched.breaks)
            || (self.vals.ran.iter()).any(|ran| ran.breaks && ran.off.is_none())
            || self.inside.as_ref().is_some_and(|inside| inside.breaks())
    }

    /// The first trace in which a property does not hold, as `show_trace`
    /// names it, if there is one.
    #[must_use]
    pub fn shows(&self) -> Option<&str> {
        let broken = self.searched.iter().find(|searched| searched.breaks);
        let own = broken.and_then(|broken| broken.trace.as_deref());
        own.or_else(|| self.inside.as_ref()?.shows())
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
/// each as a trace. Its second model, if it has one, is tried after it.
///
/// # Errors
///
/// [`Refused`], with nothing written, or, when it is the second model that
/// is not tried, with what was found of the first written.
pub fn model(folder: &Path, contract: &str) -> Result<Modelled, Refused> {
    let quints = crate::programs::tools::quints();
    let quints: Vec<Start<'_>> = quints
        .iter()
        .map(|quint| Start {
            program: &quint.program,
            before: quint.before,
        })
        .collect();
    model_by(folder, contract, &quints)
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
    let inner = own.as_ref().and_then(|own| own.inner.clone());
    let quint = Quint::found(quints, &std::env::temp_dir()).map_err(not_tried)?;
    let simulates =
        |within: &Path, args: &[String]| quint.run(within, args).map(|output| quint.ended(&output));
    let asked = AtomicU64::new(0);
    let checks = |within: &Path, ask: &tlc::Ask<'_>| {
        let nth = asked.fetch_add(1, Ordering::Relaxed);
        tlc::checks(&quint, within, ask, nth)
    };
    // First, as a specification that does not read is told at once.
    let vals = own
        .as_ref()
        .map(|own| {
            let (mut vals, taken) = if every_state(own) {
                let vals = vals_by_tlc(own, &checks)?;
                let taken = takes_by(own, &vals, &|look| taken_by_tlc(own, look, &checks));
                (vals, taken)
            } else {
                let vals = vals_by(own, &simulates)?;
                let taken = takes_by(own, &vals, &|look| taken_by_sim(look, &simulates));
                (vals, taken)
            };
            vals.extend(taken.found);
            Ok::<_, Refused>((vals, taken.untried))
        })
        .transpose()?;
    let modelled = match &of {
        Some(of) => tried_by(&project, of, &simulates)?,
        None => Modelled::of(own.as_ref().map_or(contract, |own| &own.name)),
    };
    let mut modelled = match (own, vals) {
        (Some(own), Some((vals, untried))) => {
            let mut modelled = modelled.with_vals(&project, &own, vals)?;
            modelled.vals.untried = untried;
            modelled
        }
        _ => modelled,
    };
    if let Some(inner) = inner {
        modelled.inside = Some(Box::new(model_by(folder, &inner, quints)?));
    }
    Ok(modelled)
}

impl Modelled {
    /// Of the contract `name`, with nothing tried yet.
    pub(super) fn of(name: &str) -> Self {
        Self {
            contract: name.to_owned(),
            searched: Vec::new(),
            vals: OfVals::default(),
            wrote: Vec::new(),
            gone: Vec::new(),
            inside: None,
        }
    }

    /// With what was found of each `val` of the contract `own`, kept in
    /// its folder.
    pub(super) fn with_vals(
        mut self,
        project: &Project,
        own: &OfModel,
        vals: Vec<Looked>,
    ) -> Result<Self, Refused> {
        let kept = kept(project, own, &vals)?;
        self.wrote.extend(kept.wrote);
        self.gone.extend(kept.gone);
        let properties = own.said.properties.iter();
        let modules = own.said.modules();
        let names: Vec<&str> = modules.iter().map(|module| module.name).collect();
        let files = own.files.as_ref().ok();
        let modules = modules.into_iter();
        self.vals = OfVals {
            switches: files.map_or_else(Vec::new, |files| switches_of(&files.all, &names)),
            flags: files.map_or_else(Vec::new, |files| plain_flags_of(&files.all, &names)),
            properties: properties
                .map(|(id, val)| Property {
                    id: id.clone(),
                    val: val.clone(),
                    reaches: own.said.reaches_of(id).to_vec(),
                })
                .collect(),
            modules: modules
                .map(|module| Module {
                    name: module.name.to_owned(),
                    says: module.scene.map(|scene| scene.says().to_owned()),
                })
                .collect(),
            ran: vals.into_iter().map(|looked| looked.ran).collect(),
            untried: Vec::new(),
        };
        Ok(self)
    }
}

/// What was found of the `val`s of a contract's own specification: of
/// each, in each module that was run.
#[derive(Debug, Default)]
struct OfVals {
    properties: Vec<Property>,
    /// The main module, then the scenes.
    modules: Vec<Module>,
    /// The switches of the specification.
    switches: Vec<ModelSwitch>,
    /// The `bool` constants that are `true` and used, and no switch.
    flags: Vec<ModelPlainFlag>,
    ran: Vec<ValRan>,
    /// Why a run was not looked for that takes each action of a module,
    /// of each that has some left.
    untried: Vec<String>,
}

/// A property, with its `val` and the states to reach.
#[derive(Debug)]
struct Property {
    id: String,
    val: String,
    reaches: Vec<ModelReach>,
}

impl Property {
    fn named(&self) -> String {
        format!("{} ({})", self.id, self.val)
    }
}

#[derive(Debug)]
struct Module {
    name: String,
    /// What happens in it, of a scene.
    says: Option<String>,
}

impl OfVals {
    /// What was found of `val` in the module at `nth`.
    fn of(&self, nth: usize, val: &str) -> Option<&ValRan> {
        self.line(ValSeeks::Break, nth, val)
    }

    fn line(&self, seeks: ValSeeks, nth: usize, val: &str) -> Option<&ValRan> {
        // The main module's is of no scene.
        let scene = (nth > 0).then(|| self.modules[nth].name.as_str());
        let mut ran = self.ran.iter().filter(|ran| ran.off.is_none());
        ran.find(|ran| ran.seeks == seeks && ran.val == val && ran.scene.as_deref() == scene)
    }

    /// What was found of each `val` of a property in each module that
    /// `switch` is turned off in.
    fn cells<'o>(&'o self, switch: &'o ModelSwitch) -> Vec<SwitchCell<'o>> {
        let mut vals: Vec<&str> = Vec::new();
        for property in &self.properties {
            if !vals.contains(&property.val.as_str()) {
                vals.push(&property.val);
            }
        }
        let nth = |module: &str| self.modules.iter().position(|one| one.name == module);
        let on = |module: &str, val: &str| match nth(module).and_then(|nth| self.of(nth, val)) {
            Some(ran) if ran.breaks => ValIs::Breaks,
            Some(_) => ValIs::Holds,
            None => ValIs::NotRun,
        };
        let off = |module: &str, val: &str| {
            let scene = nth(module).filter(|nth| *nth > 0).map(|_| module);
            let mut ran = self.ran.iter();
            ran.find(|ran| {
                ran.off.as_deref() == Some(&switch.name)
                    && ran.val == val
                    && ran.scene.as_deref() == scene
            })
        };
        switch.cells(&vals, &on, &off)
    }

    /// The searches for a run that comes to `reach`, each with the
    /// module it was of: one for each module that `property` holds in,
    /// or the one of the scene it is listed for.
    fn reaches<'o>(
        &'o self,
        property: &Property,
        reach: &ModelReach,
    ) -> Vec<(&'o Module, &'o ValRan)> {
        let modules = self.modules.iter().enumerate();
        let reaches = modules.filter_map(|(nth, module)| {
            let held = !self.of(nth, &property.val)?.breaks;
            let ran = self.line(ValSeeks::Reach, nth, reach.val())?;
            (reach.sought_in(&module.name, held)).then_some((module, ran))
        });
        reaches.collect()
    }
}

/// What was found of a `val`: what is kept of it, and the run that breaks
/// it, or reaches it, as its file is to say it.
#[derive(Clone, Debug)]
pub(super) struct Looked {
    pub ran: ValRan,
    run: Option<String>,
}

/// A search of the `val`s of a specification in one of its modules.
enum Look<'v> {
    /// For a run that breaks any of `vals`, which tells that none
    /// breaks with one run of Quint, where each alone takes as long.
    /// `module` is the place of the module among those that are run.
    Together {
        module: usize,
        vals: Vec<&'v str>,
        /// How many searches of the module came before it.
        nth: usize,
    },
    /// For the shortest run that breaks `val`, from the one a search of
    /// several found, if one did.
    Alone {
        module: usize,
        val: &'v str,
        from: Option<Itf>,
    },
}

/// The run that breaks `val` in a module, if there is one.
struct Broke<'v> {
    module: usize,
    val: &'v str,
    run: Option<Itf>,
}

/// Tries each `val` that the contract `of` names a property by, in the
/// specification it has of its own: in its main module, and in each
/// scene, so that what breaks a property in one is found beside what
/// breaks it in another.
pub(super) fn vals_by(of: &OfModel, simulates: &Simulates<'_>) -> Result<Vec<Looked>, Refused> {
    let file = &of.said.file;
    let files = of.files.as_ref().map_err(|why| not_tried(why.clone()))?;
    let vals = named_vals(of)?;
    // The simulator follows runs of some length: none of them breaks
    // what is to come to be.
    let temporal = model_temporal_of(&of.said, &files.all);
    if !temporal.is_empty() {
        let named: Vec<&str> = temporal.into_iter().collect();
        return Err(Refused::Asked {
            problems: vec![format!(
                "model.checker is `sim`, and {} is a `temporal`, which the simulator cannot \
                 break: leave `checker` out, or say `tlc`",
                named.join(", ")
            )],
        });
    }
    let modules = of.said.modules();
    let names: Vec<&str> = modules.iter().map(|module| module.name).collect();
    let switches = switches_of(&files.all, &names);
    let offs = offs_of(&switches, &names);
    // What is run: the modules, then those made of them.
    let mains = names.iter().copied();
    let mains: Vec<&str> = (mains.chain(offs.iter().map(|off| off.of.main.as_str()))).collect();
    let scratch = Scratch::new().map_err(|error| not_tried(error.to_string()))?;
    let within = files.copied(&scratch.0);
    let within = within.map_err(|error| not_tried(error.to_string()))?;
    let runs = |module: usize| Runs {
        file,
        main: mains[module],
        by: None,
    };
    let look = |look| searched(look, &runs, None, &within, simulates);
    let first = (0..modules.len()).map(|module| Look::Together {
        module,
        vals: vals.clone(),
        nth: 0,
    });
    let mut found = pooled(first.collect(), AT_ONCE, &look).map_err(not_tried)?;
    let mut looked = Vec::new();
    for (nth, module) in modules.iter().enumerate() {
        for val in &vals {
            let mut at = found.iter();
            let at = at.position(|broke| broke.module == nth && broke.val == *val);
            let run = at.and_then(|at| found.swap_remove(at).run);
            looked.push(broke(&files.all, module, None, val, run.as_ref()));
        }
    }
    // A state that two properties speak of is looked for once in a module.
    let mut to_reach: Vec<(usize, &str)> = Vec::new();
    for (nth, module) in modules.iter().enumerate() {
        for (id, val) in &of.said.properties {
            let at = nth * vals.len() + vals.iter().position(|one| one == val).unwrap_or(0);
            let held = !looked[at].ran.breaks;
            for reach in of.said.reaches_of(id) {
                let sought = (nth, reach.val());
                if reach.sought_in(module.name, held) && !to_reach.contains(&sought) {
                    to_reach.push(sought);
                }
            }
        }
    }
    let reach = |job: usize| {
        let (module, val) = to_reach[job];
        // A run that breaks "never so" is one that comes to it.
        let never = format!("not({val})");
        let run = shortest(runs(module), &never, None, &within, simulates)?;
        Ok(Done::found((job, run)))
    };
    let jobs = (0..to_reach.len()).collect();
    let mut reached = pooled(jobs, AT_ONCE, &reach).map_err(not_tried)?;
    for (job, &(nth, val)) in to_reach.iter().enumerate() {
        let module = &modules[nth];
        let at = reached.iter().position(|(of, _)| *of == job);
        let run = at.and_then(|at| reached.swap_remove(at).1);
        looked.push(Looked {
            ran: ValRan {
                val: val.to_owned(),
                scene: module.kept().map(str::to_owned),
                off: None,
                seeks: ValSeeks::Reach,
                of: ValRan::sum(&files.all, module.name),
                breaks: false,
                reached: run.is_some(),
                tried: Tried::ASKED,
                steps: run.as_ref().map_or_else(Vec::new, Itf::walk),
                itf: run.as_ref().map(|_| ValRan::kept_as(module.name, val)),
                ending: None,
                distinct_states: None,
                checker: None,
            },
            run: run.as_ref().map(Itf::kept),
        });
    }
    let on = On {
        files: &files.all,
        modules: &modules,
        vals: &vals,
        looked: &looked,
    };
    let look_off =
        |guarded: &Guarded<'_>, look| searched(look, &runs, Some(guarded), &within, simulates);
    let off = turned_off(&on, &offs, &within, &look_off)?;
    looked.extend(off);
    Ok(looked)
}

/// The `val`s that the contract `of` names its properties by, each once,
/// as two properties may be one `val`.
fn named_vals(of: &OfModel) -> Result<Vec<&str>, Refused> {
    if of.said.properties.is_empty() {
        return Err(Refused::Asked {
            problems: vec![
                "model.properties names no `val`: say which one each invariant is".to_owned(),
            ],
        });
    }
    let mut vals: Vec<&str> = Vec::new();
    for val in of.said.properties.values() {
        if !vals.contains(&val.as_str()) {
            vals.push(val);
        }
    }
    Ok(vals)
}

/// What a search of every state found of `val` in `module`, with the
/// switch `off` if one is: whether it holds of all of them, and the run
/// that breaks it else.
fn searched_all(
    files: &[(String, String)],
    module: &ModelModule<'_>,
    off: Option<&str>,
    val: &str,
    checked: tlc::Checked,
) -> Looked {
    let (steps, ending) = match checked.run {
        Some(run) => (run.steps, Some(run.ending)),
        None => (Vec::new(), None),
    };
    Looked {
        ran: ValRan {
            val: val.to_owned(),
            scene: module.kept().map(str::to_owned),
            off: off.map(str::to_owned),
            seeks: ValSeeks::Break,
            of: ValRan::sum(files, module.name),
            breaks: ending.is_some(),
            reached: false,
            tried: Tried::EVERY_STATE,
            steps,
            itf: None,
            ending,
            distinct_states: Some(checked.distinct),
            checker: Some(ModelChecker::Tlc),
        },
        run: None,
    }
}

/// Whether the `val`s of `of` are tried in every state the model comes
/// to, and not by the simulator.
pub(super) fn every_state(of: &OfModel) -> bool {
    let files = of.files.as_ref();
    files.is_ok_and(|files| model_checker_of(&of.said, &files.all) == ModelChecker::Tlc)
}

/// [`vals_by`], by a search of every state: of each `val` in each module,
/// whether it holds of all of them, with the shortest run that breaks it
/// else, and how that run ends; a `temporal` among them too. Each state
/// to reach, and each switch off, is asked the same way. Several searches
/// go at once, and what is answered is in the order they are asked in.
pub(super) fn vals_by_tlc(of: &OfModel, checks: &tlc::Checks<'_>) -> Result<Vec<Looked>, Refused> {
    let file = &of.said.file;
    let files = of.files.as_ref().map_err(|why| not_tried(why.clone()))?;
    let vals = named_vals(of)?;
    let temporal = model_temporal_of(&of.said, &files.all);
    let modules = of.said.modules();
    let names: Vec<&str> = modules.iter().map(|module| module.name).collect();
    let switches = switches_of(&files.all, &names);
    let offs = offs_of(&switches, &names);
    let mains = names.iter().copied();
    let mains: Vec<&str> = (mains.chain(offs.iter().map(|off| off.of.main.as_str()))).collect();
    let scratch = Scratch::new().map_err(|error| not_tried(error.to_string()))?;
    let within = files.copied(&scratch.0);
    let within = within.map_err(|error| not_tried(error.to_string()))?;
    for off in &offs {
        let file = within.join(&off.of.file);
        let ended = || -> io::Result<()> {
            let text = std::fs::read_to_string(&file)?;
            std::fs::write(&file, format!("{text}\n{}\n", off.of.text))
        };
        ended().map_err(|error| not_tried(format!("{}: {error}", off.of.file)))?;
    }
    let told = tlc::Names::of(&files.all).keeping(of.said.part_modules());
    let seen = model_computed_of(&of.said, &files.all);
    let ask = |module: usize, holds: &str, temporal: bool| {
        let ask = tlc::Ask {
            file,
            main: mains[module],
            holds,
            temporal,
            by: None,
            names: &told,
            seen: &seen,
        };
        checks(&within, &ask)
    };
    let found = |module: &ModelModule<'_>, off: Option<&str>, val: &str, checked| {
        searched_all(&files.all, module, off, val, checked)
    };
    let each = (0..modules.len()).flat_map(|nth| vals.iter().map(move |val| (nth, *val)));
    let mut looked = in_order(&each.collect::<Vec<_>>(), &|(nth, val)| {
        let checked = ask(nth, val, temporal.contains(&val))?;
        Ok(found(&modules[nth], None, val, checked))
    })?;
    let mut to_reach: Vec<(usize, &str)> = Vec::new();
    for (nth, module) in modules.iter().enumerate() {
        for (id, val) in &of.said.properties {
            let at = nth * vals.len() + vals.iter().position(|one| one == val).unwrap_or(0);
            let held = !looked[at].ran.breaks;
            for reach in of.said.reaches_of(id) {
                let sought = (nth, reach.val());
                if reach.sought_in(module.name, held) && !to_reach.contains(&sought) {
                    to_reach.push(sought);
                }
            }
        }
    }
    let on = looked.len();
    looked.extend(in_order(&to_reach, &|(nth, val)| {
        // A run that breaks "never so" is one that comes to it.
        let checked = ask(nth, &format!("not({val})"), false)?;
        let mut reached = found(&modules[nth], None, val, checked);
        reached.ran.seeks = ValSeeks::Reach;
        reached.ran.reached = reached.ran.breaks;
        reached.ran.breaks = false;
        reached.ran.ending = None;
        Ok(reached)
    })?);
    // Of each switch, a `val` in each module up to the first it breaks in.
    let mut guards: Vec<(&str, usize)> = Vec::new();
    for off in &offs {
        for at in 0..vals.len() {
            if !guards.contains(&(off.switch, at)) {
                guards.push((off.switch, at));
            }
        }
    }
    let on = &looked[..on];
    let off = in_order(&guards, &|(switch, at)| {
        let mut of = Vec::new();
        for (nth, off) in offs.iter().enumerate() {
            let held = || !on[off.module * vals.len() + at].ran.breaks;
            if off.switch != switch || !held() {
                continue;
            }
            let checked = ask(modules.len() + nth, vals[at], temporal.contains(&vals[at]))?;
            let breaks = checked.run.is_some();
            let module = &modules[off.module];
            let looked = found(module, Some(switch), vals[at], checked);
            of.push(((nth, at), looked));
            if breaks {
                break;
            }
        }
        Ok(of)
    })?;
    let mut off: Vec<_> = off.into_iter().flatten().collect();
    off.sort_by_key(|(place, _)| *place);
    looked.extend(off.into_iter().map(|(_, looked)| looked));
    Ok(looked)
}

/// How many searches of every state go at once: each takes a processor
/// of its own, and a Java beside it as Quint writes the module.
fn tlc_at_once() -> usize {
    let processors = std::thread::available_parallelism().map_or(1, NonZero::get);
    (processors / 2).clamp(1, 6)
}

/// Does `work` for each of `jobs`, several at once, and answers what each
/// came to in the order of the jobs.
fn in_order<J: Copy + Send + Sync, R: Send>(
    jobs: &[J],
    work: &(dyn Fn(J) -> Result<R, String> + Sync),
) -> Result<Vec<R>, Refused> {
    let one = |nth: usize| Ok(Done::found((nth, work(jobs[nth])?)));
    let found = pooled((0..jobs.len()).collect(), tlc_at_once(), &one);
    let mut found = found.map_err(not_tried)?;
    found.sort_by_key(|(nth, _)| *nth);
    Ok(found.into_iter().map(|(_, found)| found).collect())
}

/// What looking for a run that takes each action came to.
#[derive(Debug, Default)]
pub(super) struct TakenRuns {
    pub found: Vec<Looked>,
    /// Why some were not looked for in a module, of each such one.
    pub untried: Vec<String>,
}

/// The copy of a module that tells the action each step took, in a
/// folder, and the actions of it to look for, by their places.
pub(super) struct LookTaken<'l> {
    within: &'l Path,
    takes: &'l ModelTakes,
    sought: &'l [usize],
    /// When no other search is to begin.
    until: Instant,
}

impl LookTaken<'_> {
    /// Looks with `one` for each action, some `at_once`, up to the first
    /// search that fails and for as long as there is time: what the
    /// others found is kept.
    fn each(
        &self,
        at_once: usize,
        one: &(dyn Fn(usize) -> Result<TakenRun, String> + Sync),
    ) -> SoughtRuns {
        let failed = Mutex::new(None);
        let locked = || failed.lock().unwrap_or_else(PoisonError::into_inner);
        let look = |nth: usize| {
            if locked().is_some() {
                return Ok(Done::next(Vec::new()));
            }
            let run = if Instant::now() < self.until {
                one(nth)
            } else {
                Err(format!(
                    "the searches took more than {} minutes",
                    TAKES_WITHIN.as_secs() / 60
                ))
            };
            Ok(match run {
                Ok(run) => Done::found(run),
                Err(why) => {
                    locked().get_or_insert(why);
                    Done::next(Vec::new())
                }
            })
        };
        let found = pooled(self.sought.to_vec(), at_once, &look).unwrap_or_default();
        let failed = failed.into_inner().unwrap_or_else(PoisonError::into_inner);
        SoughtRuns { found, failed }
    }
}

/// What the searches of a module's copy found, and why they ended before
/// the last, if they did.
#[derive(Debug, Default)]
pub(super) struct SoughtRuns {
    pub found: Vec<TakenRun>,
    pub failed: Option<String>,
}

/// The run that takes the action at a place, if there is one, and how
/// many states were searched, of a search of them all.
type TakenRun = (usize, Option<Vec<Step>>, Option<u64>);

/// Finds a run that takes each action the modules of `of` choose among,
/// in the first module it is taken in. What was found of the `val`s,
/// `looked`, is asked first, and `looks` for the rest. The copies of the
/// modules are in folders of their own, and what goes wrong with one is
/// told and leaves what was found of the `val`s as it is: a run to look
/// at is no part of what the contract claims.
pub(super) fn takes_by(
    of: &OfModel,
    looked: &[Looked],
    looks: &dyn Fn(&LookTaken<'_>) -> SoughtRuns,
) -> TakenRuns {
    let mut taken = TakenRuns::default();
    let Ok(files) = of.files.as_ref() else {
        return taken;
    };
    let until = Instant::now() + TAKES_WITHIN;
    let spec = ModelSpec::read(&files.all, None);
    let mut known: Vec<String> = Vec::new();
    for module in of.said.modules() {
        let asked = match takes_of(&spec, module.name) {
            Ok(Some(asked)) => asked,
            Ok(None) => continue,
            Err(why) => {
                taken.untried.push(format!("{}: {why}", module.name));
                continue;
            }
        };
        let sum = ValRan::sum(&files.all, module.name);
        let line =
            |action: &str, like: Option<&ValRan>, steps: Option<Vec<Step>>, distinct| Looked {
                ran: ValRan {
                    val: action.to_owned(),
                    scene: module.kept().map(str::to_owned),
                    off: None,
                    seeks: ValSeeks::Take,
                    of: sum.clone(),
                    breaks: false,
                    reached: steps.is_some(),
                    tried: match (like, distinct) {
                        (Some(like), _) => like.tried,
                        (None, Some(_)) => Tried::EVERY_STATE,
                        (None, None) => Tried::ASKED,
                    },
                    steps: steps.unwrap_or_default(),
                    itf: None,
                    ending: None,
                    distinct_states: like.map_or(distinct, |like| like.distinct_states),
                    checker: like.map_or(distinct.map(|_| ModelChecker::Tlc), |like| like.checker),
                },
                run: None,
            };
        let mut sought = Vec::new();
        for (nth, action) in asked.actions.iter().enumerate() {
            if known.contains(action) {
                continue;
            }
            match shortest_taking(looked, module.kept(), action) {
                Some((ran, steps)) => {
                    known.push(action.clone());
                    taken.found.push(line(action, Some(ran), Some(steps), None));
                }
                None => sought.push(nth),
            }
        }
        if sought.is_empty() {
            continue;
        }
        let copied = || -> io::Result<(Scratch, PathBuf)> {
            let scratch = Scratch::new()?;
            let within = files.copied(&scratch.0)?;
            let file = within.join(&asked.file);
            let text = std::fs::read_to_string(&file)?;
            std::fs::write(&file, format!("{text}\n{}\n", asked.text))?;
            Ok((scratch, within))
        };
        let mut sought_runs = match copied() {
            Ok((_scratch, within)) => looks(&LookTaken {
                within: &within,
                takes: &asked,
                sought: &sought,
                until,
            }),
            Err(error) => SoughtRuns {
                found: Vec::new(),
                failed: Some(error.to_string()),
            },
        };
        sought_runs.found.sort_by_key(|(nth, _, _)| *nth);
        for (nth, steps, distinct) in sought_runs.found {
            let action = &asked.actions[nth];
            if steps.is_some() {
                known.push(action.clone());
            }
            taken.found.push(line(action, None, steps, distinct));
        }
        if let Some(why) = sought_runs.failed {
            taken.untried.push(format!("{}: {why}", module.name));
        }
    }
    taken
}

/// The shortest beginning of a run of `looked` that ends as it takes
/// `action`, of those of the module that `scene` is, as it is written.
fn shortest_taking<'l>(
    looked: &'l [Looked],
    scene: Option<&str>,
    action: &str,
) -> Option<(&'l ValRan, Vec<Step>)> {
    let runs = looked.iter().map(|one| &one.ran);
    let runs = runs.filter(|ran| ran.off.is_none() && ran.scene.as_deref() == scene);
    let taking = runs.filter_map(|ran| {
        let mut steps = ran.steps.iter().enumerate().skip(1);
        let (nth, _) = steps.find(|(_, step)| step.action == action)?;
        Some((nth, ran))
    });
    let (nth, ran) = taking.min_by_key(|(nth, _)| *nth)?;
    Some((ran, ran.steps[..=nth].to_vec()))
}

/// How a copy that tells the action each step took is begun, and goes on.
const TELLS: Option<(&str, &str)> = Some((TAKES_INIT, TAKES_STEP));

/// Looks for the runs of `look` with the simulator, several at once.
pub(super) fn taken_by_sim(look: &LookTaken<'_>, simulates: &Simulates<'_>) -> SoughtRuns {
    let of = Runs {
        file: &look.takes.file,
        main: &look.takes.main,
        by: TELLS,
    };
    let one = |nth: usize| {
        let never = format!("not({})", ModelTakes::took(nth));
        let run = shortest(of, &never, None, look.within, simulates)?;
        let steps = run.map(|run| as_taken(run.walk()));
        Ok((nth, steps, None))
    };
    look.each(AT_ONCE, &one)
}

/// The same with a search of every state for each.
pub(super) fn taken_by_tlc(
    of: &OfModel,
    look: &LookTaken<'_>,
    checks: &tlc::Checks<'_>,
) -> SoughtRuns {
    let Ok(files) = of.files.as_ref() else {
        return SoughtRuns::default();
    };
    let names = tlc::Names::of(&files.all).keeping(of.said.part_modules());
    let seen = model_computed_of(&of.said, &files.all);
    let one = |nth: usize| {
        let never = format!("not({})", ModelTakes::took(nth));
        let ask = tlc::Ask {
            file: &look.takes.file,
            main: &look.takes.main,
            holds: &never,
            temporal: false,
            by: TELLS,
            names: &names,
            seen: &seen,
        };
        let checked = checks(look.within, &ask)?;
        let steps = checked.run.map(|run| as_taken(run.steps));
        Ok((nth, steps, Some(checked.distinct)))
    };
    look.each(tlc_at_once(), &one)
}

/// The steps of a run of a copy that tells the action each step took, as
/// those of the module it is of: each named after what it took, which is
/// no variable of the specification.
fn as_taken(mut steps: Vec<Step>) -> Vec<Step> {
    for (nth, step) in steps.iter_mut().enumerate() {
        let changed = step.changes.remove(TAKEN);
        let taken = step.state.remove(TAKEN).or(changed);
        if nth == 0 {
            "init".clone_into(&mut step.action);
        } else if let Some(taken) = taken.filter(|taken| taken != "\"\"") {
            taken.trim_matches('"').clone_into(&mut step.action);
        } else if step.action == TAKES_STEP {
            step.action.clear();
        }
    }
    steps
}

/// A module that is run with a switch off.
struct OffIn<'s> {
    /// The place of the module, as it is written, among those run.
    module: usize,
    switch: &'s str,
    of: &'s SwitchOff,
}

/// Each module of `names` that is run with a switch of `switches` off.
fn offs_of<'s>(switches: &'s [ModelSwitch], names: &[&str]) -> Vec<OffIn<'s>> {
    let offs = switches.iter().flat_map(|switch| {
        switch.off.iter().filter_map(|of| {
            Some(OffIn {
                module: names.iter().position(|name| *name == of.module)?,
                switch: &switch.name,
                of,
            })
        })
    });
    offs.collect()
}

/// What was found of `val` in `module`, of the specification of `files`,
/// with the switch `off` off, if one is: `run` breaks it.
fn broke(
    files: &[(String, String)],
    module: &ModelModule<'_>,
    off: Option<&str>,
    val: &str,
    run: Option<&Itf>,
) -> Looked {
    Looked {
        ran: ValRan {
            val: val.to_owned(),
            scene: module.kept().map(str::to_owned),
            off: off.map(str::to_owned),
            seeks: ValSeeks::Break,
            of: ValRan::sum(files, module.name),
            breaks: run.is_some(),
            reached: false,
            tried: Tried::ASKED,
            steps: run.map_or_else(Vec::new, Itf::walk),
            itf: run.map(|_| match off {
                Some(switch) => ValRan::kept_as_off(module.name, switch, val),
                None => ValRan::kept_as(module.name, val),
            }),
            ending: None,
            distinct_states: None,
            checker: None,
        },
        run: run.map(Itf::kept),
    }
}

/// What was found of the `val`s in the modules as they are written.
struct On<'o, 'v> {
    /// The specification's files, each its name and its text.
    files: &'o [(String, String)],
    /// The modules that are run.
    modules: &'o [ModelModule<'o>],
    vals: &'o [&'v str],
    /// Of each module, of each of `vals`.
    looked: &'o [Looked],
}

/// The `val`s that are known to break with a switch off, each with the
/// first module, of those the switch is off in, that a run was found to
/// break it in so far. One run tells that a switch guards a `val`, so a
/// module after that one need not look for another: what it would find
/// is not kept. Which searches that spares depends on which ends first,
/// and what is kept does not.
struct Guarded<'s> {
    /// How many modules are run as they are written, before those made
    /// of them.
    written: usize,
    offs: &'s [OffIn<'s>],
    /// Each `val` with the place in `offs` of that module, whose
    /// switch it breaks without.
    broke: Mutex<Vec<(String, usize)>>,
}

impl Guarded<'_> {
    /// The module at `module`, of those that are run, as one of `offs`.
    fn off(&self, module: usize) -> Option<(usize, &OffIn<'_>)> {
        let nth = module.checked_sub(self.written)?;
        Some((nth, self.offs.get(nth)?))
    }

    /// Whether `val` is known to break without the switch of the module
    /// at `module` in a module before that one.
    fn before(&self, module: usize, val: &str) -> bool {
        let Some((nth, off)) = self.off(module) else {
            return false;
        };
        let broke = self.broke.lock().unwrap_or_else(PoisonError::into_inner);
        let mut broke = broke.iter();
        broke.any(|(one, at)| self.offs[*at].switch == off.switch && one == val && *at < nth)
    }

    /// Tells that a run breaks `val` in the module at `module`, and
    /// answers whether none is known to in a module before it.
    fn breaks(&self, module: usize, val: &str) -> bool {
        let Some((nth, off)) = self.off(module) else {
            return true;
        };
        let mut broke = self.broke.lock().unwrap_or_else(PoisonError::into_inner);
        let known = broke.iter_mut();
        let mut known = known.filter(|(one, at)| self.offs[*at].switch == off.switch && one == val);
        match known.next() {
            Some((_, at)) if *at < nth => false,
            Some((_, at)) => {
                *at = nth;
                true
            }
            None => {
                broke.push((val.to_owned(), nth));
                true
            }
        }
    }
}

/// A search of a module that is run with a switch off, by what is known
/// to break without a switch.
type LooksOff<'l, 'v> =
    dyn Fn(&Guarded<'_>, Look<'v>) -> Result<Done<Look<'v>, Broke<'v>>, String> + Sync + 'l;

/// Tries each module of `offs` for the `val`s that hold in it as it is
/// written, which `on` has: a switch is turned off for what holds with
/// it on. A `val` that breaks without a switch in a module is not tried
/// without it in the modules after, in the order they are run: that run
/// tells that the switch guards it, and one more for each module tells
/// no more of the switch. The copy of the specification in `within`
/// ends with the modules only now, with every run of those it has done,
/// so that none reads a file as it grows.
fn turned_off<'v>(
    on: &On<'_, 'v>,
    offs: &[OffIn<'_>],
    within: &Path,
    look: &LooksOff<'_, 'v>,
) -> Result<Vec<Looked>, Refused> {
    for off in offs {
        let file = within.join(&off.of.file);
        let ended = || -> io::Result<()> {
            let text = std::fs::read_to_string(&file)?;
            std::fs::write(&file, format!("{text}\n{}\n", off.of.text))
        };
        ended().map_err(|error| not_tried(format!("{}: {error}", off.of.file)))?;
    }
    let held = |off: &OffIn<'_>| -> Vec<&'v str> {
        let of = on.looked[off.module * on.vals.len()..][..on.vals.len()].iter();
        let held = of.zip(on.vals).filter(|(looked, _)| !looked.ran.breaks);
        held.map(|(_, val)| *val).collect()
    };
    let held: Vec<Vec<&'v str>> = offs.iter().map(held).collect();
    let guarded = Guarded {
        written: on.modules.len(),
        offs,
        broke: Mutex::new(Vec::new()),
    };
    // The modules that are run first begin first, so that what breaks in
    // one is known by the time those after it begin.
    let mut first: Vec<usize> = (0..offs.len())
        .filter(|nth| !held[*nth].is_empty())
        .collect();
    first.sort_by_key(|nth| offs[*nth].module);
    let first = first.into_iter().map(|nth| Look::Together {
        module: on.modules.len() + nth,
        vals: held[nth].clone(),
        nth: 0,
    });
    let look = |job| look(&guarded, job);
    let mut found = pooled(first.collect(), AT_ONCE, &look).map_err(not_tried)?;
    // What is kept is the same whichever search ended first: of each
    // switch, a `val` in each module up to the first it breaks in.
    let mut broke_in: Vec<(&str, &'v str)> = Vec::new();
    let mut looked = Vec::new();
    for (nth, off) in offs.iter().enumerate() {
        for val in &held[nth] {
            if broke_in.contains(&(off.switch, *val)) {
                continue;
            }
            let at = on.modules.len() + nth;
            let mut of = found.iter();
            let of = of.position(|broke| broke.module == at && broke.val == *val);
            let Some(of) = of else {
                let module = on.modules[off.module].name;
                return Err(not_tried(format!(
                    "{val} was not looked for in {module} with {} off",
                    off.switch
                )));
            };
            let run = found.swap_remove(of).run;
            if run.is_some() {
                broke_in.push((off.switch, *val));
            }
            let module = &on.modules[off.module];
            looked.push(broke(on.files, module, Some(off.switch), val, run.as_ref()));
        }
    }
    Ok(looked)
}

/// Does the search `look`. With a switch off, `guarded` has what is
/// known to break without one: a `val` that breaks in a module before
/// is not looked for, and nothing is found of it.
fn searched<'v>(
    look: Look<'v>,
    runs: &dyn Fn(usize) -> Runs<'v>,
    guarded: Option<&Guarded<'_>>,
    within: &Path,
    simulates: &Simulates<'_>,
) -> Result<Done<Look<'v>, Broke<'v>>, String> {
    let spared = |module: usize, val: &str| guarded.is_some_and(|all| all.before(module, val));
    match look {
        Look::Alone { module, val, .. } if spared(module, val) => Ok(Done::next(Vec::new())),
        Look::Alone { module, val, from } => {
            let run = shortest(runs(module), val, from, within, simulates)?;
            if let (Some(_), Some(guarded)) = (&run, guarded) {
                guarded.breaks(module, val);
            }
            Ok(Done::found(Broke { module, val, run }))
        }
        Look::Together { module, vals, nth } => {
            let vals: Vec<&str> = vals
                .into_iter()
                .filter(|val| !spared(module, val))
                .collect();
            let first = |val: &str| guarded.is_none_or(|all| all.breaks(module, val));
            together(runs(module), module, vals, nth, &first, within, simulates)
        }
    }
}

/// Looks for a run of `of`, the module at `module`, that breaks any of
/// `vals`. With none, each holds. With one, Quint prints which it
/// breaks: those are searched alone from that run, which is the first
/// that breaks them, and the rest together again. Where what it prints
/// names none of them, each is searched alone, as if never together.
/// One that it breaks is searched alone only if `first` says so of it.
fn together<'v>(
    of: Runs<'_>,
    module: usize,
    vals: Vec<&'v str>,
    nth: usize,
    first: &dyn Fn(&str) -> bool,
    within: &Path,
    simulates: &Simulates<'_>,
) -> Result<Done<Look<'v>, Broke<'v>>, String> {
    let alone = |val, from| Look::Alone { module, val, from };
    if vals.is_empty() {
        return Ok(Done::next(Vec::new()));
    }
    if let [val] = vals[..] {
        return Ok(Done::next(vec![alone(val, None)]));
    }
    let out = format!("{}.together.{nth}.itf.json", of.main);
    let (ended, text) = asked(of, &vals, STEPS, &out, within, simulates)?;
    if !read(&text)?.breaks() {
        let held = vals.into_iter().map(|val| Broke {
            module,
            val,
            run: None,
        });
        return Ok(Done {
            next: Vec::new(),
            found: held.collect(),
        });
    }
    let named: Vec<&str> = ended
        .lines()
        .filter_map(|line| line.trim().strip_prefix(BROKE))
        .map(str::trim)
        .collect();
    let (broke, rest): (Vec<&str>, Vec<&str>) = vals.iter().partition(|val| named.contains(*val));
    if broke.is_empty() {
        let each = rest.into_iter().map(|val| alone(val, None));
        return Ok(Done::next(each.collect()));
    }
    let mut next = Vec::new();
    for val in broke.into_iter().filter(|val| first(val)) {
        next.push(alone(val, Some(read(&text)?)));
    }
    if !rest.is_empty() {
        next.push(Look::Together {
            module,
            vals: rest,
            nth: nth + 1,
        });
    }
    Ok(Done::next(next))
}

/// What a job of [`pooled`] came to: what it found, and the jobs that
/// are to be done after it.
pub(super) struct Done<J, R> {
    pub next: Vec<J>,
    pub found: Vec<R>,
}

impl<J, R> Done<J, R> {
    pub(super) fn found(one: R) -> Self {
        Self {
            next: Vec::new(),
            found: vec![one],
        }
    }

    pub(super) fn next(next: Vec<J>) -> Self {
        Self {
            next,
            found: Vec::new(),
        }
    }
}

/// The jobs that wait, and what those done found.
struct Queue<J, R> {
    waiting: VecDeque<J>,
    /// How many are being done, each of which may ask for more.
    doing: usize,
    found: Vec<R>,
    failed: Option<String>,
    panicked: Option<Box<dyn std::any::Any + Send>>,
}

/// Does the jobs `first`, and those each asks for once it is done, on
/// `at_once` threads, and answers all that they found, in no order. The
/// first that fails ends it, once those being done are done.
pub(super) fn pooled<J: Send, R: Send>(
    first: Vec<J>,
    at_once: usize,
    work: &(dyn Fn(J) -> Result<Done<J, R>, String> + Sync),
) -> Result<Vec<R>, String> {
    let queue = Mutex::new(Queue {
        waiting: first.into(),
        doing: 0,
        found: Vec::new(),
        failed: None,
        panicked: None,
    });
    let changed = Condvar::new();
    let locked = || queue.lock().unwrap_or_else(PoisonError::into_inner);
    let worker = || {
        loop {
            let job = {
                let mut queue = locked();
                loop {
                    if queue.failed.is_some() || queue.panicked.is_some() {
                        return;
                    }
                    if let Some(job) = queue.waiting.pop_front() {
                        queue.doing += 1;
                        break job;
                    }
                    if queue.doing == 0 {
                        return;
                    }
                    queue = changed.wait(queue).unwrap_or_else(PoisonError::into_inner);
                }
            };
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(job)));
            let mut queue = locked();
            queue.doing -= 1;
            match done {
                Ok(Ok(done)) => {
                    queue.waiting.extend(done.next);
                    queue.found.extend(done.found);
                }
                Ok(Err(why)) => {
                    queue.failed.get_or_insert(why);
                }
                Err(panic) => {
                    queue.panicked.get_or_insert(panic);
                }
            }
            drop(queue);
            changed.notify_all();
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(worker);
        }
    });
    let queue = queue.into_inner().unwrap_or_else(PoisonError::into_inner);
    if let Some(panic) = queue.panicked {
        std::panic::resume_unwind(panic);
    }
    match queue.failed {
        Some(why) => Err(why),
        None => Ok(queue.found),
    }
}

/// What keeping what was found of the `val`s wrote, and the runs of an
/// earlier time that it deleted.
pub(super) struct Kept {
    pub wrote: Vec<Wrote>,
    pub gone: Vec<String>,
}

/// Keeps `vals` in the folder of the contract `of`: what was found of
/// each, and the run that breaks it, or reaches it. A run kept before that none of
/// `vals` is of now is deleted.
pub(super) fn kept(project: &Project, of: &OfModel, vals: &[Looked]) -> Result<Kept, Refused> {
    let home = of.home.folder();
    let _lock = write::lock(&home).map_err(super::io(project, &home))?;
    let folder = val_runs_of(&home);
    let runs = vals.iter().filter_map(|one| {
        let file = folder.join(format!("{}{VAL_RUN}", one.ran.itf.as_ref()?));
        Some((file, one.run.as_ref()?))
    });
    let runs: Vec<(PathBuf, &String)> = runs.collect();
    // Before any is written, as a disk may take two names for one.
    let gone: Vec<PathBuf> = (runs_in(project, &folder)?.into_iter())
        .filter(|before| runs.iter().all(|(file, _)| file != before))
        .collect();
    let gone = super::deleted(project, &gone)?;
    let found: Vec<ValRan> = vals.iter().map(|one| one.ran.clone()).collect();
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
    let look_at = |searches: &[Search<'_>]| {
        let look = |nth: usize| {
            let found = looked(&searches[nth], &of.home.stem, &scratch.0, simulates)?;
            Ok(Done::found((nth, found)))
        };
        let first = (0..searches.len()).collect();
        let mut found = pooled(first, AT_ONCE, &look).map_err(not_tried)?;
        found.sort_by_key(|(nth, _)| *nth);
        Ok::<_, Refused>(
            found
                .into_iter()
                .map(|(_, found)| found)
                .collect::<Vec<_>>(),
        )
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
        shortest(
            Runs::INSTANCE,
            search.invariant(finds),
            None,
            &within,
            simulates,
        )?
        .map(|itf| search.run(contract, finds, &itf))
        .transpose()
    };
    Ok(match run(Finds::Break)? {
        Some(text) => Found::Break(text),
        None => Found::NoBreak(run(Finds::Witness)?),
    })
}

/// A run that is what is looked for, if there is one: the first one
/// found, which is `from` where a search of several found it, then one
/// of fewer steps for as long as there is one, as a random run wanders,
/// and a person is to read it.
fn shortest(
    of: Runs<'_>,
    invariant: &str,
    from: Option<Itf>,
    within: &Path,
    simulates: &Simulates<'_>,
) -> Result<Option<Itf>, String> {
    // Fewer each time, whatever the simulator answers.
    let fewer = |itf: &Itf, steps: usize| itf.steps().min(steps).saturating_sub(1);
    let mut steps = from.as_ref().map_or(STEPS, |itf| fewer(itf, STEPS));
    let mut found = from;
    while steps > 0 {
        let out = format!("{}.{invariant}-{steps}.itf.json", of.main);
        let (_, text) = asked(of, &[invariant], steps, &out, within, simulates)?;
        let itf = read(&text)?;
        if !itf.breaks() {
            break;
        }
        steps = fewer(&itf, steps);
        found = Some(itf);
    }
    Ok(found)
}

/// Asks the simulator for a run of up to `steps` steps of `of` that
/// breaks one of `invariants`, and answers how it ended and the run it
/// wrote to `out`.
fn asked(
    of: Runs<'_>,
    invariants: &[&str],
    steps: usize,
    out: &str,
    within: &Path,
    simulates: &Simulates<'_>,
) -> Result<(String, String), String> {
    let ended = simulates(within, &asks(of, invariants, steps, out))
        .map_err(|error| format!("Quint does not start: {error}"))?;
    match std::fs::read_to_string(within.join(out)) {
        Ok(text) => Ok((ended, text)),
        Err(_) => Err(ended),
    }
}

fn read(text: &str) -> Result<Itf, String> {
    Itf::read(text).map_err(|error| format!("Quint's run does not read: {error}"))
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
        vals: OfVals::default(),
        wrote,
        gone,
        inside: None,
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

/// A way to start Quint (see [`crate::programs::tools::quints`]).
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
    pub(super) fn ended(&self, output: &Output) -> String {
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
        self.vals.fmt(f)?;
        // The runs that are as they were are many, and tell one thing.
        let is_same_run = |wrote: &&Wrote| !wrote.changed && wrote.file.ends_with(VAL_RUN);
        let same: Vec<&Wrote> = self.wrote.iter().filter(is_same_run).collect();
        let folder = same.first().and_then(|wrote| wrote.file.rsplit_once('/'));
        let together = folder.filter(|_| same.len() > 1);
        for wrote in &self.wrote {
            if together.is_none() || !is_same_run(&wrote) {
                writeln!(f, "{wrote}")?;
            }
        }
        if let Some((folder, _)) = together {
            writeln!(f, "{folder}/: {} files as they were", same.len())?;
        }
        for gone in &self.gone {
            writeln!(
                f,
                "deleted {gone}: an earlier run of the model made it, and this one did not"
            )?;
        }
        if let Some(inside) = &self.inside {
            return write!(f, "\n{inside}");
        }
        writeln!(
            f,
            "The model is made from the contract alone and shows nothing of the code, so no \
             evidence was written."
        )
    }
}

/// The steps of the run `ran` that breaks a `val`, each on a line of
/// its own after `indent`.
fn walked(f: &mut fmt::Formatter<'_>, ran: &ValRan, indent: &str) -> fmt::Result {
    for (nth, step) in ran.steps.iter().enumerate().skip(1) {
        writeln!(f, "{indent}{nth}. {step}")?;
    }
    Ok(())
}

/// In how many steps `ran` breaks its `val`.
fn in_steps(ran: &ValRan) -> String {
    let steps = ran.steps.len().saturating_sub(1);
    let s = if steps == 1 { "" } else { "s" };
    let ends = match ran.ending {
        Some(ModelEnding::Stuttering) => ", after which nothing more happens",
        Some(ModelEnding::LoopTo(_)) => ", the last of which leads back",
        Some(ModelEnding::Violation) | None => "",
    };
    let back = match ran.ending {
        Some(ModelEnding::LoopTo(to)) => format!(" to the state after step {to}, forever"),
        _ => String::new(),
    };
    format!("breaks, in {steps} step{s}{ends}{back}")
}

/// The actions of the run `ran`, after its first state, on one line.
fn taken(ran: &ValRan) -> String {
    let steps = ran.steps.iter().skip(1).map(ToString::to_string);
    steps.collect::<Vec<_>>().join(" → ")
}

/// `count` steps, as it is said.
fn steps_of(count: usize) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} step{s}")
}

impl fmt::Display for OfVals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = self.properties.iter().map(|one| one.named().len());
        let width = width.max().unwrap_or(0);
        if self.modules.len() > 1 {
            self.by_scene(f, width)?;
        } else {
            for property in &self.properties {
                let Some(ran) = self.of(0, &property.val) else {
                    continue;
                };
                write!(f, "  {:width$}  ", property.named())?;
                if ran.breaks {
                    writeln!(f, "{}", in_steps(ran))?;
                    walked(f, ran, "    ")?;
                } else {
                    writeln!(f, "no break found in {}", ran.sought())?;
                }
                self.reached(f, property)?;
            }
        }
        self.switched(f)?;
        let within = |module: &Module| {
            if self.modules.len() > 1 {
                format!(" in {}", module.name)
            } else {
                String::new()
            }
        };
        for property in &self.properties {
            for (nth, module) in self.modules.iter().enumerate() {
                if let Some(ran) = self.of(nth, &property.val) {
                    unnamed(f, &format!("{}{}", property.named(), within(module)), ran)?;
                }
            }
        }
        // A run that reaches a state is played in the code too, and two
        // properties may speak of one state.
        let mut told: Vec<(&str, &str)> = Vec::new();
        for property in &self.properties {
            for reach in &property.reaches {
                for (module, ran) in self.reaches(property, reach) {
                    let one = (module.name.as_str(), reach.val());
                    if !told.contains(&one) {
                        told.push(one);
                        let of = format!("the run that reaches {}{}", one.1, within(module));
                        unnamed(f, &of, ran)?;
                    }
                }
            }
        }
        self.taken(f)?;
        self.unreached(f)?;
        self.idle(f)?;
        self.flagged(f)
    }
}

/// A warning of the steps of the run `ran`, which is `of`, that have no
/// action name.
fn unnamed(f: &mut fmt::Formatter<'_>, of: &str, ran: &ValRan) -> fmt::Result {
    let steps = ran.steps.iter().enumerate().skip(1);
    let unnamed = steps.filter(|(_, step)| !step.is_named());
    let unnamed: Vec<String> = unnamed.map(|(nth, _)| nth.to_string()).collect();
    if unnamed.is_empty() {
        return Ok(());
    }
    let (s, has) = if unnamed.len() == 1 {
        ("", "has")
    } else {
        ("s", "have")
    };
    writeln!(
        f,
        "warning: {of}: step{s} {} {has} no action name, so what plays the run in the code \
         cannot tell what to do there. Quint names no action that is an `any {{ … }}` itself: \
         make each of its branches an action of its own name.",
        unnamed.join(", ")
    )
}

impl OfVals {
    /// Under a property, each state it speaks of with the runs that come
    /// to it where one was looked for.
    fn reached(&self, f: &mut fmt::Formatter<'_>, property: &Property) -> fmt::Result {
        let scenes = self.modules.len() > 1;
        for reach in &property.reaches {
            let val = reach.val();
            let all = self.reaches(property, reach);
            let (to, not): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, ran)| ran.reached);
            let within = |(module, ran): &(&Module, &ValRan)| {
                let steps = steps_of(ran.steps.len().saturating_sub(1));
                format!("{} ({steps})", module.name)
            };
            let names = |all: &[(&Module, &ValRan)]| -> String {
                let names = all.iter().map(|(module, _)| module.name.as_str());
                names.collect::<Vec<_>>().join(", ")
            };
            match (to.as_slice(), not.as_slice()) {
                ([], []) => {}
                ([(_, ran)], []) if !scenes => {
                    let steps = steps_of(ran.steps.len().saturating_sub(1));
                    let taken = taken(ran);
                    let colon = if taken.is_empty() { "" } else { ": " };
                    writeln!(f, "    reaches {val}, in {steps}{colon}{taken}")?;
                }
                ([], [_]) if !scenes => writeln!(f, "    does not reach {val}")?,
                (to, []) => {
                    let to: Vec<String> = to.iter().map(within).collect();
                    writeln!(f, "    reaches {val} in {}", to.join(", "))?;
                }
                ([], not) => writeln!(f, "    does not reach {val} in {}", names(not))?,
                (to, not) => {
                    let to: Vec<String> = to.iter().map(within).collect();
                    writeln!(
                        f,
                        "    reaches {val} in {}, and not in {}",
                        to.join(", "),
                        names(not)
                    )?;
                }
            }
        }
        Ok(())
    }

    /// How many of the actions a run takes, and which none does.
    fn taken(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let runs = self.ran.iter().filter(|ran| ran.seeks == ValSeeks::Take);
        let mut actions: Vec<(&str, bool)> = Vec::new();
        for ran in runs {
            match actions.iter_mut().find(|(action, _)| *action == ran.val) {
                Some((_, taken)) => *taken |= ran.reached,
                None => actions.push((&ran.val, ran.reached)),
            }
        }
        if !actions.is_empty() {
            let never: Vec<&str> = (actions.iter())
                .filter(|(_, taken)| !taken)
                .map(|(action, _)| *action)
                .collect();
            write!(
                f,
                "  a run takes {} of its {} actions",
                actions.len() - never.len(),
                actions.len()
            )?;
            if never.is_empty() {
                writeln!(f)?;
            } else {
                writeln!(f, ": none takes {}", never.join(", "))?;
            }
        }
        for why in &self.untried {
            writeln!(
                f,
                "warning: a run was not looked for that takes each action of {why}"
            )?;
        }
        Ok(())
    }

    /// A warning of each property that holds, and of which a state it
    /// speaks of was come to in no module it holds in, and of each state
    /// that no run came to in the scene it is listed for.
    fn unreached(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for property in &self.properties {
            for reach in &property.reaches {
                let val = reach.val();
                let all = self.reaches(property, reach);
                let Some((_, ran)) = all.first() else {
                    continue;
                };
                if all.iter().any(|(_, ran)| ran.reached) {
                    continue;
                }
                if let Some(scene) = reach.scene() {
                    writeln!(
                        f,
                        "warning: no run reaches {val} in {scene}, which {} lists it for, in \
                         {}: nothing shows there what the property speaks of. It is a warning, \
                         and no break.",
                        property.named(),
                        ran.sought()
                    )?;
                    continue;
                }
                let within = match all.len() {
                    _ if self.modules.len() == 1 => String::new(),
                    1 => format!(" in {}, the one module it holds in", all[0].0.name),
                    count => format!(" in any of the {count} modules it holds in"),
                };
                writeln!(
                    f,
                    "warning: {} holds, but no run reaches {val}{within}, in {}: it may hold \
                     only because what it speaks of never happens. It is a warning, and no \
                     break.",
                    property.named(),
                    ran.sought()
                )?;
            }
        }
        Ok(())
    }
}

impl OfVals {
    /// Each switch with what turning it off alone came to: the
    /// properties that break without it, each with where and in how
    /// many steps.
    fn switched(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.switches.is_empty() {
            return Ok(());
        }
        writeln!(
            f,
            "  with one switch off, in each module that gives it `true`, of what holds there:"
        )?;
        let width = self.switches.iter().map(|switch| switch.name.len());
        let width = width.max().unwrap_or(0);
        for switch in &self.switches {
            let cells = self.cells(switch);
            let (is, broke) = switch_judged(&cells);
            let said = match is {
                Switched::Guards => {
                    for property in &self.properties {
                        let within = broke.iter().filter(|cell| cell.val == property.val);
                        let within: Vec<String> = within
                            .filter_map(|cell| {
                                let ran = cell.off?;
                                Some(if self.modules.len() > 1 {
                                    let steps = steps_of(ran.steps.len().saturating_sub(1));
                                    format!("{} ({steps})", cell.module)
                                } else {
                                    in_steps(ran)
                                })
                            })
                            .collect();
                        let named = property.named();
                        match within.as_slice() {
                            [] => {}
                            [breaks] if self.modules.len() == 1 => {
                                writeln!(
                                    f,
                                    "    {:width$}  guards {named}: {breaks}",
                                    switch.name
                                )?;
                            }
                            within => writeln!(
                                f,
                                "    {:width$}  guards {named}: breaks in {}",
                                switch.name,
                                within.join(", ")
                            )?,
                        }
                    }
                    continue;
                }
                Switched::Idle => "no property breaks without it",
                Switched::Undecided if cells.is_empty() => {
                    "not decided: no module that is run gives it `true`"
                }
                Switched::Undecided => "not decided: no property holds with it on",
                Switched::NotRun => "not tried",
            };
            writeln!(f, "    {:width$}  {said}", switch.name)?;
        }
        Ok(())
    }

    /// A warning of each switch that no property breaks without.
    fn idle(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for switch in &self.switches {
            let cells = self.cells(switch);
            if switch_judged(&cells).0 != Switched::Idle {
                continue;
            }
            let Some(ran) = cells.iter().find_map(|cell| cell.off) else {
                continue;
            };
            let within = if self.modules.len() == 1 {
                String::new()
            } else {
                let count = switch.off.len();
                let s = if count == 1 { "" } else { "s" };
                format!(
                    " in the {count} module{s} that give{} it `true`",
                    if count == 1 { "s" } else { "" }
                )
            };
            writeln!(
                f,
                "warning: no property breaks with {} off{within}, in {}: it may guard nothing \
                 that a property says. It is a warning, and no break.",
                switch.name,
                ran.sought()
            )?;
        }
        Ok(())
    }

    /// A note of each `bool` constant that is `true` and used, and that
    /// nothing is said to hold only with: it is never turned off alone,
    /// which may be meant, as of one that makes something go wrong.
    fn flagged(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for flag in &self.flags {
            let name = &flag.name;
            let within = if self.modules.len() == 1 {
                String::new()
            } else {
                format!(" in {}", flag.on.join(", "))
            };
            writeln!(
                f,
                "note: {name} is `true`{within} and the model uses it, but before no \
                 `implies`: it is no switch, so no run turns it off alone, and nothing tells \
                 what it guards. Write what holds only with it as `{name} implies …`, or leave \
                 it if it is no check."
            )?;
        }
        Ok(())
    }

    /// Of a contract with scenes: each property with the modules it
    /// breaks in, then each module with the runs that break one in it.
    fn by_scene(&self, f: &mut fmt::Formatter<'_>, width: usize) -> fmt::Result {
        let all = self.modules.len();
        for property in &self.properties {
            let ran = (0..all).filter_map(|nth| Some((nth, self.of(nth, &property.val)?)));
            let (broke, held): (Vec<_>, Vec<_>) = ran.partition(|(_, ran)| ran.breaks);
            write!(f, "  {:width$}  ", property.named())?;
            if let Some((_, ran)) = held.first().filter(|_| broke.is_empty()) {
                writeln!(f, "no break found in {all} modules, each {}", ran.sought())?;
            } else {
                let names = broke
                    .iter()
                    .map(|(nth, _)| self.modules[*nth].name.as_str());
                let names: Vec<&str> = names.collect();
                writeln!(
                    f,
                    "breaks in {} of {all}: {}",
                    names.len(),
                    names.join(", ")
                )?;
            }
            self.reached(f, property)?;
        }
        for (nth, module) in self.modules.iter().enumerate() {
            let broke = self.properties.iter().filter_map(|property| {
                let ran = self.of(nth, &property.val)?;
                ran.breaks.then_some((property, ran))
            });
            let broke: Vec<_> = broke.collect();
            if broke.is_empty() {
                continue;
            }
            match &module.says {
                None => writeln!(f, "  in {}, the main module:", module.name)?,
                Some(says) if *says == module.name => writeln!(f, "  in {}:", module.name)?,
                Some(says) => writeln!(f, "  in {}: {says}", module.name)?,
            }
            for (property, ran) in broke {
                writeln!(f, "    {:width$}  {}", property.named(), in_steps(ran))?;
                walked(f, ran, "      ")?;
            }
        }
        Ok(())
    }
}
