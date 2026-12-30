//! What a simulator found of each `val` of a contract's own
//! specification, as `cox --check <contract> --model` keeps it in the
//! contract's folder: a line for each, which is of the specification as
//! it was then.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::said::Checker;
use crate::contracts::pattern::{Step, Tried};
use crate::contracts::shelf::{CONTRACTS, MODEL};

/// The file's name. It is no trace, and ends as none does.
pub(crate) const FILE: &str = "vals.jsonl";
/// The folder, in the contract's folder `model`, of the runs that break
/// a `val`, each as Quint wrote it. They are in a folder of their own,
/// as `model` itself holds the traces of a pattern's model, by their
/// names.
pub(crate) const RUNS: &str = "itf";
/// What the name of a file there ends with.
pub(crate) const RUN: &str = ".itf.json";

/// What a run was looked for to do to a `val`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Seeks {
    /// To break it, as every line did before a run was looked for that
    /// reaches one.
    #[default]
    Break,
    /// To come to a state in which it is true.
    Reach,
    /// To take the action it names as its last step. A Cox before there
    /// were such lines does not read one, and passes over it.
    Take,
}

impl Seeks {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde asks it of a reference"
    )]
    fn is_break(&self) -> bool {
        *self == Self::Break
    }
}

/// How a run that breaks a property ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// In a state that breaks what is always to hold.
    Violation,
    /// With nothing more happening, forever, before what was to come.
    Stuttering,
    /// Its last step leads back to the state after the step of this
    /// number, and those after that one are taken again, forever.
    LoopTo(usize),
}

/// What was found of a `val`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Ran {
    pub val: String,
    #[serde(default, skip_serializing_if = "Seeks::is_break")]
    pub seeks: Seeks,
    /// The scene it was found in, by its module; none of the main
    /// module, as before there were scenes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The switch that was off as it was looked for, in a module made
    /// of that one with the switch given `false`; none of the module as
    /// it is written, as every line was before a switch was turned off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
    /// What it was found of (see [`Ran::sum`]).
    pub of: String,
    pub breaks: bool,
    /// Of a search for a run that reaches it, or takes it, whether one was
    /// found.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reached: bool,
    pub tried: Tried,
    /// A run that breaks it, or reaches it, its first state too. A line
    /// whose steps are not these is of a Cox before, and does not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// That run as Quint wrote it, by its file's name in [`RUNS`]
    /// without [`RUN`], for what plays it in the code to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub itf: Option<String>,
    /// How the run that breaks it ends; none of a line of before runs
    /// were told apart so, and of what holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    /// How many states the model comes to, of a search of them all: with
    /// it, `tried` counts nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distinct_states: Option<u64>,
    /// What looked; none of a line of before there were two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker: Option<Checker>,
}

impl Ran {
    /// How it was looked for, as a page says it.
    pub fn sought(&self) -> String {
        match self.distinct_states {
            Some(states) => Tried::every(states),
            None => self.tried.to_string(),
        }
    }

    /// What the run of the module `module` that breaks `val` is kept as
    /// (see [`Ran::itf`]).
    pub fn kept_as(module: &str, val: &str) -> String {
        format!("{module}.{val}")
    }

    /// What the run that breaks `val` in the module `module` with the
    /// switch `switch` off is kept as. No module has such a name.
    pub fn kept_as_off(module: &str, switch: &str, val: &str) -> String {
        format!("{module}.off-{switch}.{val}")
    }

    /// The sum of the specification of `files`, each its name and its
    /// text, run as `main`: another once any of them changes.
    pub fn sum(files: &[(String, String)], main: &str) -> String {
        let mut sum = Sha256::new();
        sum.update(main);
        sum.update([0]);
        // The first by its text alone, as when a specification was one
        // file: what was found of such a one before still counts.
        for (nth, (name, text)) in files.iter().enumerate() {
            if nth > 0 {
                sum.update([0]);
                sum.update(name);
                sum.update([0]);
            }
            sum.update(text);
        }
        format!("{:x}", sum.finalize())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Vals(Vec<Ran>);

/// What is known of a `val`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Found {
    pub is: Is,
    /// How many ways were tried.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tried: Option<String>,
    /// The run that breaks it, its first state too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// Each state it speaks of that a run was to come to here, as the
    /// contract lists them: of one that breaks, those listed for this
    /// module alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reaches: Vec<Reach>,
    /// How the run that breaks it ends, where what found it tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    /// How many states the model comes to, of a search of them all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distinct_states: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checker: Option<Checker>,
}

/// An action that a module's `step` chooses among, and a run that takes
/// it as its last step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Take {
    pub action: String,
    /// The module whose run it is: of an action no run takes, the first
    /// that has it.
    pub module: String,
    pub is: Arrived,
    /// The run, its first state too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// A state a property speaks of, by its `val`, and whether a run of the
/// module came to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reach {
    pub val: String,
    pub is: Arrived,
    /// The run that comes to it, its first state too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrived {
    Reached,
    /// No run that was tried came to it: the property may hold only
    /// because what it speaks of never happened.
    Unreached,
    /// Not looked for, or for a specification that is another now.
    NotRun,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Is {
    Breaks,
    Holds,
    #[default]
    NotRun,
    /// The specification is another than the one it was run on.
    Stale,
}

/// The file of the contract's folder `home`.
pub(crate) fn file_of(home: &Path) -> PathBuf {
    home.join(MODEL).join(FILE)
}

/// Whether `file`, from the folder that holds the contracts, is a run
/// kept in a contract's [`RUNS`].
pub(crate) fn is_run(file: &str) -> bool {
    let parts: Vec<&str> = file.split('/').collect();
    matches!(parts.as_slice(), [CONTRACTS, _, MODEL, RUNS, name] if name.ends_with(RUN))
}

/// The folder of the runs, in the contract's folder `home`.
pub(crate) fn runs_of(home: &Path) -> PathBuf {
    home.join(MODEL).join(RUNS)
}

impl Vals {
    /// What is kept in the contract's folder `home`. A line that does not
    /// read is one of another Cox, and tells nothing.
    pub fn read(home: &Path) -> Self {
        let text = std::fs::read_to_string(file_of(home)).unwrap_or_default();
        Self(
            text.lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect(),
        )
    }

    /// What is known of `val` in the module `module`, which is the scene
    /// `scene`, or the main one.
    pub fn of(
        &self,
        val: &str,
        scene: Option<&str>,
        module: &str,
        files: &[(String, String)],
    ) -> Found {
        let Some(ran) = self.line(Seeks::Break, None, val, scene) else {
            return Found::default();
        };
        if ran.of != Ran::sum(files, module) {
            return Found {
                is: Is::Stale,
                ..Found::default()
            };
        }
        Found {
            is: if ran.breaks { Is::Breaks } else { Is::Holds },
            tried: Some(ran.sought()),
            steps: ran.steps.clone(),
            reaches: Vec::new(),
            ending: ran.ending,
            distinct_states: ran.distinct_states,
            checker: ran.checker,
        }
    }

    /// Whether a run came to each of `vals` in the module `module`, which
    /// is the scene `scene`, or the main one.
    pub fn reaches(
        &self,
        vals: &[&str],
        scene: Option<&str>,
        module: &str,
        files: &[(String, String)],
    ) -> Vec<Reach> {
        self.sought(Seeks::Reach, vals, scene, &Ran::sum(files, module))
    }

    fn sought(&self, seeks: Seeks, vals: &[&str], scene: Option<&str>, sum: &str) -> Vec<Reach> {
        let reach = |val: &&str| {
            let ran = self.line(seeks, None, val, scene);
            let ran = ran.filter(|ran| ran.of == sum);
            Reach {
                val: (*val).to_owned(),
                is: match ran {
                    Some(ran) if ran.reached => Arrived::Reached,
                    Some(_) => Arrived::Unreached,
                    None => Arrived::NotRun,
                },
                steps: ran.map_or_else(Vec::new, |ran| ran.steps.clone()),
            }
        };
        vals.iter().map(reach).collect()
    }

    /// What is known of `action` in the module `module`, which is the
    /// scene `scene`, or the main one, and has the sum `sum` as it is.
    pub fn take(&self, action: &str, scene: Option<&str>, module: &str, sum: &str) -> Take {
        let reached = self.sought(Seeks::Take, &[action], scene, sum);
        let (is, steps) = (reached.into_iter().next())
            .map_or((Arrived::NotRun, Vec::new()), |one| (one.is, one.steps));
        Take {
            action: action.to_owned(),
            module: module.to_owned(),
            is,
            steps,
        }
    }

    /// What was found of `val` with the switch `switch` off in the
    /// module `module`, which is the scene `scene`, or the main one:
    /// none where it was not looked for, or for a specification that is
    /// another now.
    pub fn off(
        &self,
        switch: &str,
        val: &str,
        scene: Option<&str>,
        module: &str,
        files: &[(String, String)],
    ) -> Option<&Ran> {
        let ran = self.line(Seeks::Break, Some(switch), val, scene)?;
        (ran.of == Ran::sum(files, module)).then_some(ran)
    }

    fn line(
        &self,
        seeks: Seeks,
        off: Option<&str>,
        val: &str,
        scene: Option<&str>,
    ) -> Option<&Ran> {
        let mut all = self.0.iter();
        all.find(|ran| {
            ran.seeks == seeks
                && ran.off.as_deref() == off
                && ran.val == val
                && ran.scene.as_deref() == scene
        })
    }
}

/// `all` as the file keeps them.
pub(crate) fn written(all: &[Ran]) -> String {
    let lines = all.iter().filter_map(|ran| serde_json::to_string(ran).ok());
    lines.map(|line| line + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_of_one_file_is_as_it_was_of_its_text() {
        let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let one = [file("orders.qnt", "module now { }\n")];
        let before = crate::contracts::trace::sha256(b"now\0module now { }\n");
        assert_eq!(Ran::sum(&one, "now"), before);
        let two = [one[0].clone(), file("lib/types.qnt", "")];
        assert_ne!(Ran::sum(&two, "now"), before);
    }

    /// The lines of `kept`, read from a contract's folder, as what is
    /// known of the `val` each is of.
    fn read_back(kept: &[serde_json::Value]) -> Vec<Found> {
        let home = crate::testing::TempDir::new();
        let lines: Vec<String> = kept.iter().map(ToString::to_string).collect();
        let lines = lines.join("\n");
        std::fs::create_dir_all(home.join(MODEL)).unwrap();
        std::fs::write(file_of(&home), lines).unwrap();
        let files = [("orders.qnt".to_owned(), "module now { }\n".to_owned())];
        let vals = Vals::read(&home);
        let found = kept.iter().map(|line| {
            let val = line["val"].as_str().unwrap();
            vals.of(val, line["scene"].as_str(), "now", &files)
        });
        found.collect()
    }

    fn line(val: &str, breaks: bool, steps: serde_json::Value) -> serde_json::Value {
        let files = [("orders.qnt".to_owned(), "module now { }\n".to_owned())];
        let mut line = serde_json::json!({
            "val": val, "of": Ran::sum(&files, "now"), "breaks": breaks,
            "tried": { "runs": 10, "steps": 5 },
        });
        if steps != serde_json::Value::Null {
            line["steps"] = steps;
        }
        line
    }

    #[test]
    fn a_line_tells_the_action_of_each_step() {
        use serde_json::json;
        let steps = json!([
            { "action": "init", "changes": { "seated": "Set()" } },
            { "action": "seat", "picks": { "t": "2" }, "changes": { "seated": "Set(2)" } },
            { "action": "" },
        ]);
        let found = read_back(&[line("one", true, steps.clone())]);
        assert_eq!(found[0].is, Is::Breaks);
        assert_eq!(serde_json::to_value(&found[0].steps).unwrap(), steps);
        let said: Vec<String> = found[0].steps.iter().map(ToString::to_string).collect();
        assert_eq!(said, ["init", "seat(t = 2)", "(unnamed)"]);
    }

    /// The steps were the variables that changed alone: such a line is
    /// to be found again, and one beside it still counts.
    #[test]
    fn a_line_of_a_cox_before_is_as_if_the_val_was_not_run() {
        use serde_json::json;
        let before = json!([{ "seated": "Set()", "clock": "0" }, { "seated": "Set(2)" }, {}]);
        let found = read_back(&[
            line("one", true, before),
            line("action", true, json!([{ "action": "Idle", "clock": "0" }])),
            line("told", false, serde_json::Value::Null),
        ]);
        let is: Vec<Is> = found.iter().map(|found| found.is).collect();
        assert_eq!(is, [Is::NotRun, Is::NotRun, Is::Holds]);
    }

    /// A line with no scene is of the main module, as every line was
    /// before there were scenes, and one of a scene is of that scene's
    /// module alone.
    #[test]
    fn a_line_is_of_the_main_module_or_of_its_scene() {
        use serde_json::json;
        let home = crate::testing::TempDir::new();
        let files = [("orders.qnt".to_owned(), "module now { }\n".to_owned())];
        let ran = |scene: Option<&str>, module: &str, breaks| Ran {
            val: "one".to_owned(),
            scene: scene.map(str::to_owned),
            off: None,
            of: Ran::sum(&files, module),
            breaks,
            tried: Tried { runs: 10, steps: 5 },
            steps: Vec::new(),
            itf: None,
            seeks: Seeks::Break,
            reached: false,
            ending: None,
            distinct_states: None,
            checker: None,
        };
        let all = [ran(None, "now", false), ran(Some("lost"), "lost", true)];
        let text = written(&all);
        let lines: Vec<serde_json::Value> = (text.lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            lines[0],
            json!({ "val": "one", "of": Ran::sum(&files, "now"), "breaks": false,
                    "tried": { "runs": 10, "steps": 5 } })
        );
        assert_eq!(lines[1]["scene"], "lost");
        assert_ne!(lines[1]["of"], lines[0]["of"]);

        std::fs::create_dir_all(home.join(MODEL)).unwrap();
        std::fs::write(file_of(&home), text).unwrap();
        let vals = Vals::read(&home);
        let is = |scene: Option<&str>, module: &str| vals.of("one", scene, module, &files).is;
        assert_eq!(is(None, "now"), Is::Holds);
        assert_eq!(is(Some("lost"), "lost"), Is::Breaks);
        assert_eq!(is(Some("late"), "late"), Is::NotRun);
        // The scene's module is another than the one it was run as.
        assert_eq!(is(Some("lost"), "other"), Is::Stale);
    }

    /// A line of a search for a run that reaches a `val` is no line of
    /// what breaks it, and a file with none of them reads as it did.
    #[test]
    fn a_line_of_a_state_to_reach_is_kept_beside_those_of_what_breaks() {
        use serde_json::json;
        let home = crate::testing::TempDir::new();
        let files = [("orders.qnt".to_owned(), "module now { }\n".to_owned())];
        let walk: Vec<Step> = serde_json::from_value(json!([
            { "action": "init", "changes": { "seated": "Set()" } },
            { "action": "seat", "picks": { "t": "2" }, "changes": { "seated": "Set(2)" } },
        ]))
        .unwrap();
        let ran = |val: &str, scene: Option<&str>, reached: Option<bool>| Ran {
            val: val.to_owned(),
            seeks: if reached.is_some() {
                Seeks::Reach
            } else {
                Seeks::Break
            },
            scene: scene.map(str::to_owned),
            off: None,
            of: Ran::sum(&files, scene.unwrap_or("now")),
            breaks: false,
            reached: reached == Some(true),
            tried: Tried { runs: 10, steps: 5 },
            steps: if reached == Some(true) {
                walk.clone()
            } else {
                Vec::new()
            },
            itf: (reached == Some(true)).then(|| Ran::kept_as(scene.unwrap_or("now"), val)),
            ending: None,
            distinct_states: None,
            checker: None,
        };
        let all = [
            ran("one", None, None),
            ran("seated", None, Some(true)),
            ran("never", None, Some(false)),
            ran("seated", Some("lost"), Some(false)),
        ];
        let text = written(&all);
        let lines: Vec<serde_json::Value> = (text.lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0].get("seeks"), None);
        assert_eq!(lines[0].get("reached"), None);
        assert_eq!(
            lines[1],
            json!({ "val": "seated", "seeks": "reach", "of": Ran::sum(&files, "now"),
                    "breaks": false, "reached": true, "tried": { "runs": 10, "steps": 5 },
                    "steps": serde_json::to_value(&walk).unwrap(), "itf": "now.seated" })
        );
        assert_eq!(lines[2]["seeks"], "reach");
        assert_eq!(lines[2].get("reached"), None);

        std::fs::create_dir_all(home.join(MODEL)).unwrap();
        std::fs::write(file_of(&home), text).unwrap();
        let vals = Vals::read(&home);
        // A state to reach is not what was found of a property's `val`.
        assert_eq!(vals.of("seated", None, "now", &files).is, Is::NotRun);
        assert_eq!(vals.of("one", None, "now", &files).is, Is::Holds);
        let named = ["seated", "never", "other"];
        let reaches = vals.reaches(&named, None, "now", &files);
        let is: Vec<Arrived> = reaches.iter().map(|reach| reach.is).collect();
        assert_eq!(is, [Arrived::Reached, Arrived::Unreached, Arrived::NotRun]);
        assert_eq!(reaches[0].steps, walk);
        let in_lost = vals.reaches(&named[..1], Some("lost"), "lost", &files);
        assert_eq!(in_lost[0].is, Arrived::Unreached);
        // Of the specification as it was: not known of the one it is now.
        let edited = [(
            "orders.qnt".to_owned(),
            "module now { var x: int }\n".to_owned(),
        )];
        assert_eq!(
            vals.reaches(&named[..1], None, "now", &edited)[0].is,
            Arrived::NotRun
        );
    }

    /// A line of what was found with a switch off is no line of what
    /// was found of the module as it is written, and a file with none
    /// of them is written as it was.
    #[test]
    fn a_line_of_a_switch_turned_off_is_kept_beside_those_of_the_module_as_written() {
        use serde_json::json;
        let home = crate::testing::TempDir::new();
        let files = [("orders.qnt".to_owned(), "module now { }\n".to_owned())];
        let ran = |scene: Option<&str>, off: Option<&str>, breaks| Ran {
            val: "one".to_owned(),
            seeks: Seeks::Break,
            scene: scene.map(str::to_owned),
            off: off.map(str::to_owned),
            of: Ran::sum(&files, scene.unwrap_or("now")),
            breaks,
            reached: false,
            tried: Tried { runs: 10, steps: 5 },
            steps: Vec::new(),
            itf: breaks.then(|| Ran::kept_as_off(scene.unwrap_or("now"), "DEDUP", "one")),
            ending: None,
            distinct_states: None,
            checker: None,
        };
        let all = [
            ran(None, Some("DEDUP"), true),
            ran(None, None, false),
            ran(Some("lost"), Some("DEDUP"), false),
        ];
        let text = written(&all);
        let lines: Vec<serde_json::Value> = (text.lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            lines[0],
            json!({ "val": "one", "off": "DEDUP", "of": Ran::sum(&files, "now"), "breaks": true,
                    "tried": { "runs": 10, "steps": 5 }, "itf": "now.off-DEDUP.one" })
        );
        assert_eq!(lines[1].get("off"), None);
        assert_eq!(
            written(&all[1..2]),
            format!(
                "{{\"val\":\"one\",\"of\":\"{}\",\"breaks\":false,\"tried\":{{\"runs\":10,\"steps\":5}}}}\n",
                Ran::sum(&files, "now")
            ),
            "a line of no switch is as it was before one was turned off"
        );

        std::fs::create_dir_all(home.join(MODEL)).unwrap();
        std::fs::write(file_of(&home), text).unwrap();
        let vals = Vals::read(&home);
        // It breaks with the switch off alone.
        assert_eq!(vals.of("one", None, "now", &files).is, Is::Holds);
        assert_eq!(vals.of("one", Some("lost"), "lost", &files).is, Is::NotRun);
        let off = |switch: &str, scene: Option<&str>| {
            let ran = vals.off(switch, "one", scene, scene.unwrap_or("now"), &files);
            ran.map(|ran| ran.breaks)
        };
        assert_eq!(off("DEDUP", None), Some(true));
        assert_eq!(off("DEDUP", Some("lost")), Some(false));
        assert_eq!(off("OTHER", None), None);
        let edited = [(
            "orders.qnt".to_owned(),
            "module now { var x: int }\n".to_owned(),
        )];
        assert_eq!(vals.off("DEDUP", "one", None, "now", &edited), None);
    }

    #[test]
    fn a_run_is_known_by_its_place_in_the_contracts_folder() {
        assert!(is_run("contracts/orders/model/itf/now.one.itf.json"));
        assert!(!is_run("contracts/orders/model/itf/notes.md"));
        assert!(!is_run("contracts/orders/runs/itf/now.one.itf.json"));
        assert!(!is_run("src/model/itf/now.one.itf.json"));
    }
}
