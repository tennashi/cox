//! What a simulator found of each `val` of a contract's own
//! specification, as `cox --check <contract> --model` keeps it in the
//! contract's folder: a line for each, which is of the specification as
//! it was then.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::japanese::Phrase;
use crate::pattern::Tried;
use crate::shelf::MODEL;
use crate::trace::sha256;

/// The file's name. It is no trace, and ends as none does.
pub(crate) const FILE: &str = "vals.jsonl";

/// What was found of a `val`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Ran {
    pub val: String,
    /// What it was found of (see [`Ran::sum`]).
    pub of: String,
    pub breaks: bool,
    pub tried: Tried,
    /// A run that breaks it: in each step, the variables that changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<BTreeMap<String, String>>,
}

impl Ran {
    /// The sum of the specification `text`, run as `main`.
    pub fn sum(text: &str, main: &str) -> String {
        sha256(format!("{main}\0{text}").as_bytes())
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<BTreeMap<String, String>>,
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

    pub fn of(&self, val: &str, main: &str, text: &str) -> Found {
        let Some(ran) = self.0.iter().find(|ran| ran.val == val) else {
            return Found::default();
        };
        if ran.of != Ran::sum(text, main) {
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
