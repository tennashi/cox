//! An object of a contract as it is read: each key is taken once, by
//! what has a use for it, and every problem is told with where it is, so
//! that one reading tells them all.

use std::cell::RefCell;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::contracts::contract::Deadline;

/// Every problem found so far, each with its place.
#[derive(Debug, Default)]
pub(super) struct Problems(RefCell<Vec<String>>);

impl Problems {
    pub fn push(&self, problem: String) {
        self.0.borrow_mut().push(problem);
    }

    pub fn none(&self) -> bool {
        self.0.borrow().is_empty()
    }

    pub fn into_all(self) -> Vec<String> {
        self.0.into_inner()
    }
}

/// An object, and the keys of it nobody took yet.
pub(super) struct Fields<'p> {
    /// Where it is, as `world.client`: empty for the contract itself.
    place: String,
    left: Map<String, Value>,
    problems: &'p Problems,
}

impl<'p> Fields<'p> {
    /// The contract itself, with every key it has.
    pub fn whole(left: Map<String, Value>, problems: &'p Problems) -> Self {
        Self {
            place: String::new(),
            left,
            problems,
        }
    }

    /// `value`, which is at `place`, when it is an object.
    pub fn of(place: String, value: Value, problems: &'p Problems) -> Option<Self> {
        match value {
            Value::Object(left) => Some(Self {
                place,
                left,
                problems,
            }),
            other => {
                problems.push(format!("{place} is `{other}`: write an object"));
                None
            }
        }
    }

    /// Where `key` is.
    pub fn at(&self, key: &str) -> String {
        if self.place.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.place)
        }
    }

    /// Says `why` of `key`, right after its name.
    pub fn wrong(&self, key: &str, why: &str) {
        self.problems.push(format!("{}{why}", self.at(key)));
    }

    /// Whether `key` says anything.
    pub fn has(&self, key: &str) -> bool {
        self.left.get(key).is_some_and(|value| !value.is_null())
    }

    /// What `key` says, as it is written.
    pub fn take(&mut self, key: &str) -> Option<Value> {
        self.left.remove(key).filter(|value| !value.is_null())
    }

    /// [`Self::take`], which says with `say` what to write when there is
    /// none.
    pub fn taken(&mut self, key: &str, say: &str) -> Option<Value> {
        let value = self.take(key);
        if value.is_none() {
            self.wrong(key, &format!(" is missing: {say}"));
        }
        value
    }

    /// What `key` says, if it says something of the kind asked for.
    pub fn may<T: DeserializeOwned>(&mut self, key: &str) -> Option<T> {
        let value = self.take(key)?;
        read(&self.at(key), value, self.problems)
    }

    /// [`Self::may`], which has to be there.
    pub fn need<T: DeserializeOwned>(&mut self, key: &str, say: &str) -> Option<T> {
        let value = self.taken(key, say)?;
        read(&self.at(key), value, self.problems)
    }

    /// The text `key` has to say.
    pub fn text(&mut self, key: &str, say: &str) -> Option<String> {
        let text: String = self.need(key, say)?;
        if text.trim().is_empty() {
            self.wrong(key, &format!(" is empty: {say}"));
            return None;
        }
        Some(text)
    }

    /// The one of `all` that `key` has to say.
    pub fn word<T: Copy>(&mut self, key: &str, all: &[(&str, T)], say: &str) -> Option<T> {
        let word = self.taken(key, say)?;
        one_of(&self.at(key), &word, all, self.problems)
    }

    /// The object `key` has to say.
    pub fn object(&mut self, key: &str, say: &str) -> Option<Self> {
        let value = self.taken(key, say)?;
        Self::of(self.at(key), value, self.problems)
    }

    /// The objects `key` lists, none when it says nothing.
    pub fn objects(&mut self, key: &str) -> Vec<Self> {
        let Some(all) = self.may::<Vec<Value>>(key) else {
            return Vec::new();
        };
        let all = all.into_iter().enumerate();
        all.filter_map(|(index, value)| {
            let place = format!("{}[{index}]", self.at(key));
            Self::of(place, value, self.problems)
        })
        .collect()
    }

    /// Every key nobody took is one the object has no use for.
    pub fn done(self) {
        for key in self.left.keys() {
            self.problems.push(match self.place.as_str() {
                "" => format!("{key}: a contract of this pattern has no such key"),
                place => format!("{place}: it has no `{key}`"),
            });
        }
    }

    pub fn problems(&self) -> &'p Problems {
        self.problems
    }
}

/// `value`, which is at `place`, as what is asked for.
pub(super) fn read<T: DeserializeOwned>(
    place: &str,
    value: Value,
    problems: &Problems,
) -> Option<T> {
    match serde_json::from_value(value) {
        Ok(read) => Some(read),
        Err(error) => {
            problems.push(format!("{place}: {error}"));
            None
        }
    }
}

/// The one of `all` that `said`, at `place`, is the word of.
pub(super) fn one_of<T: Copy>(
    place: &str,
    said: &Value,
    all: &[(&str, T)],
    problems: &Problems,
) -> Option<T> {
    let found = all.iter().find(|(word, _)| said.as_str() == Some(*word));
    if found.is_none() {
        let words: Vec<String> = all.iter().map(|(word, _)| format!("`{word}`")).collect();
        let said = said
            .as_str()
            .map_or_else(|| said.to_string(), str::to_owned);
        problems.push(format!("{place} is `{said}`: one of {}", words.join(", ")));
    }
    found.map(|(_, of)| *of)
}

/// How long `said`, at `place`, lasts.
pub(super) fn lasts(place: &str, said: &str, problems: &Problems) -> Option<Deadline> {
    match Deadline::parse(said) {
        Ok(lasts) if lasts.millis == 0 => {
            problems.push(format!("{place} is `{said}`: it lasts no time"));
            None
        }
        Ok(lasts) => Some(lasts),
        Err(why) => {
            problems.push(format!("{place} is {why}"));
            None
        }
    }
}

/// The word of `of` in `all`.
pub(super) fn word_of<T: Copy + PartialEq>(all: &[(&'static str, T)], of: T) -> &'static str {
    all.iter()
        .find(|(_, one)| *one == of)
        .map_or("", |(word, _)| word)
}
