//! What a simulator found of each `val` of a contract's own
//! specification, as `cox --check <contract> --model` keeps it in the
//! contract's folder: a line for each, which is of the specification as
//! it was then.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::japanese::Phrase;
use crate::pattern::{Step, Tried};
use crate::shelf::{CONTRACTS, MODEL};

/// The file's name. It is no trace, and ends as none does.
pub(crate) const FILE: &str = "vals.jsonl";
/// The folder, in the contract's folder `model`, of the runs that break
/// a `val`, each as Quint wrote it. They are in a folder of their own,
/// as `model` itself holds the traces of a pattern's model, by their
/// names.
pub(crate) const RUNS: &str = "itf";
/// What the name of a file there ends with.
pub(crate) const RUN: &str = ".itf.json";

/// What was found of a `val`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Ran {
    pub val: String,
    /// The scene it was found in, by its module; none of the main
    /// module, as before there were scenes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// What it was found of (see [`Ran::sum`]).
    pub of: String,
    pub breaks: bool,
    pub tried: Tried,
    /// A run that breaks it, its first state too. A line whose steps
    /// are not these is of a Cox before, and does not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// That run as Quint wrote it, by its file's name in [`RUNS`]
    /// without [`RUN`], for what plays it in the code to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub itf: Option<String>,
}

impl Ran {
    /// What the run of the module `module` that breaks `val` is kept as
    /// (see [`Ran::itf`]).
    pub fn kept_as(module: &str, val: &str) -> String {
        format!("{module}.{val}")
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
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "Phrase::any_for_the_page"
    )]
    pub tried: Option<Phrase>,
    /// The run that breaks it, its first state too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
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
        let mut all = self.0.iter();
        let Some(ran) = all.find(|ran| ran.val == val && ran.scene.as_deref() == scene) else {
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
            tried: Some(ran.tried.says()),
            steps: ran.steps.clone(),
        }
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
        let before = crate::trace::sha256(b"now\0module now { }\n");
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
            of: Ran::sum(&files, module),
            breaks,
            tried: Tried { runs: 10, steps: 5 },
            steps: Vec::new(),
            itf: None,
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

    #[test]
    fn a_run_is_known_by_its_place_in_the_contracts_folder() {
        assert!(is_run("contracts/orders/model/itf/now.one.itf.json"));
        assert!(!is_run("contracts/orders/model/itf/notes.md"));
        assert!(!is_run("contracts/orders/runs/itf/now.one.itf.json"));
        assert!(!is_run("src/model/itf/now.one.itf.json"));
    }
}
