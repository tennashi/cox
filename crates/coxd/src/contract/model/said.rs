//! What a contract says of its Quint model: which definitions stand for
//! which lines of the code, what the model takes for granted, and how a
//! test sees what it speaks of. A contract with a specification of its
//! own writes it as `model`; one of a pattern alone has it made of its
//! switches, in the same form, so that a page is told both alike.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::super::table::path_wrong;
use crate::refs::Ref;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Said {
    /// The specification, in the contract's folder.
    pub file: String,
    /// The module that is run: the one that gives every constant a value.
    pub main: String,
    /// Which `val` says each invariant of the contract, by its id.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// Our own code.
    #[serde(default)]
    pub pairs: Vec<Pair>,
    /// What is taken for granted of libraries and of what is around.
    #[serde(default)]
    pub assumptions: Vec<Pair>,
    #[serde(default)]
    pub observed: Vec<Observed>,
}

/// Definitions of the specification, and the code they stand for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pair {
    pub id: String,
    /// The definitions, or a field of a type, as `Order.intent`.
    pub symbols: Vec<String>,
    /// What the code calls it.
    #[serde(default)]
    pub code: Option<Named>,
    #[serde(default)]
    pub says: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    /// Where it is on the Map.
    #[serde(default)]
    pub see: Vec<Ref>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// The switches of the pattern it decides.
    #[serde(default)]
    pub switches: Vec<String>,
    /// The scenarios of the pattern it decides, beside those of its
    /// switches.
    #[serde(default)]
    pub scenarios: Vec<String>,
    /// Of an assumption, why no change of the code tells that it fails.
    #[serde(default)]
    pub state: Option<Taken>,
    /// How a test has it.
    #[serde(default)]
    pub test: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub name: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taken {
    /// Nobody tried it on the real thing.
    Unconfirmed,
    /// A test puts something else in its place.
    Substituted,
}

/// One thing, as the specification and as the code say it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Link {
    pub says: String,
    #[serde(default)]
    pub quint: Vec<Spot>,
    #[serde(default)]
    pub code: Vec<Place>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    /// The code has nothing for it.
    #[serde(default)]
    pub gap: bool,
    /// What of the pair it is of, when not all.
    #[serde(default)]
    pub symbols: Vec<String>,
}

/// A text of the specification that is once in a definition, or once in
/// all of the file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Spot {
    Text(String),
    In(In),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct In {
    #[serde(rename = "in")]
    pub within: String,
    pub has: String,
}

/// A text of a file of the code. Which line it is on is looked up, so
/// that it is followed as the file changes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    /// A file, with the lines to look in first, if the text is in it
    /// more than once: `src/rules.ts`, or `src/rules.ts:22-26`.
    pub code: String,
    #[serde(default)]
    pub has: Option<String>,
    /// It is a comment, which no run follows.
    #[serde(default)]
    pub comment: bool,
}

/// What a test sees of the model.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observed {
    pub id: String,
    /// The expression of the specification that it is.
    pub quint: String,
    /// Where a test reads it.
    pub by: String,
    #[serde(default)]
    pub says: Option<String>,
}

impl Place {
    /// The file, and the lines to look in, from 1.
    pub fn parts(&self) -> (&str, Option<(usize, usize)>) {
        let lines = |lines: &str| {
            let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
            let lines: (usize, usize) = (from.parse().ok()?, to.parse().ok()?);
            (lines.0 > 0 && lines.0 <= lines.1).then_some(lines)
        };
        let split = self.code.rsplit_once(':');
        match split.and_then(|(file, said)| Some((file, lines(said)?))) {
            Some((file, lines)) => (file, Some(lines)),
            None => (&self.code, None),
        }
    }
}

impl Said {
    pub fn all(&self) -> impl Iterator<Item = &Pair> {
        self.pairs.iter().chain(&self.assumptions)
    }

    /// Every file of the code it names.
    pub fn files(&self) -> BTreeSet<&str> {
        let links = self.all().flat_map(|pair| &pair.links);
        let places = links.flat_map(|link| &link.code);
        places.map(|place| place.parts().0).collect()
    }

    /// What is wrong with it by itself, each with where it is; `invariants`
    /// are the contract's.
    pub fn problems(&self, invariants: &BTreeSet<&str>) -> Vec<String> {
        let mut problems = Vec::new();
        let plain = |file: &str| !file.contains(['/', '\\']) && !file.starts_with('.');
        let is_qnt = std::path::Path::new(&self.file)
            .extension()
            .is_some_and(|extension| extension == "qnt");
        if !is_qnt || !plain(&self.file) {
            problems.push(format!(
                "model.file is `{}`: name a `.qnt` file of the contract's own folder",
                self.file
            ));
        }
        let name = |name: &str| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !name(&self.main) {
            problems.push(format!("model.main is `{}`: name a module", self.main));
        }
        for (id, val) in &self.properties {
            if !invariants.contains(id.as_str()) {
                problems.push(format!(
                    "model.properties names `{id}`, which is no invariant of the contract"
                ));
            }
            if !name(val) {
                problems.push(format!("model.properties.{id} is `{val}`: name a `val`"));
            }
        }
        let mut ids = BTreeSet::new();
        let lists = [("pairs", &self.pairs), ("assumptions", &self.assumptions)];
        for (list, pairs) in lists {
            for (nth, pair) in pairs.iter().enumerate() {
                let place = format!("model.{list}[{nth}] ({})", pair.id);
                if !ids.insert(&pair.id) {
                    problems.push(format!("{place}: another has the id `{}` too", pair.id));
                }
                if pair.symbols.is_empty() {
                    problems.push(format!(
                        "{place}: symbols is empty: name the definitions it is of"
                    ));
                }
                if list == "pairs" && pair.state.is_some() {
                    problems.push(format!(
                        "{place}: state is of an assumption: leave it out, or write it in \
                         `assumptions`"
                    ));
                }
                for (nth, link) in pair.links.iter().enumerate() {
                    problems.extend(
                        link.problem()
                            .map(|why| format!("{place}.links[{nth}]: {why}")),
                    );
                }
            }
        }
        problems
    }
}

impl Link {
    fn problem(&self) -> Option<String> {
        if self.gap && !self.code.is_empty() {
            return Some(
                "`gap` says that the code has nothing for it, and `code` names some".into(),
            );
        }
        self.code.iter().find_map(|place| {
            let (file, lines) = place.parts();
            if let Some(why) = path_wrong(file) {
                return Some(format!("code: `{file}` {why}"));
            }
            (lines.is_none() && place.has.is_none()).then(|| {
                format!("code: say a text of `{file}` in `has`, or lines, as `{file}:22-26`")
            })
        })
    }
}
