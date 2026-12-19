//! The actions of a Quint specification as operations: what each asks
//! for before it is taken, and what it changes, clause by clause. An
//! action that only calls another is an entry of that one, and one that
//! others call is a part of them, whose changes count for them.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::quint::{Is, Kind, Piece};
use super::typed::{Made, Reading, Typed};

/// How far actions that call each other are followed.
const DEEP: usize = 16;

/// A part of an action that is to hold as one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Clause {
    /// `pre`, what is asked for, or `post`, what is changed.
    pub kind: &'static str,
    /// As it is written, on one line.
    pub expr: Vec<Piece>,
    /// The same without the constant that switches it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Vec<Piece>>,
    /// That constant, which the module that is run gives `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<String>,
    /// The branch of an `if` it is in: its condition, or `else`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// The variables it gives a new value.
    pub vars: Vec<String>,
    /// The action it calls, whose changes are its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calls: Option<String>,
    pub objects: Vec<String>,
    /// The fields it gives a value, as `Order.intent`.
    pub writes: Vec<String>,
    pub creates: Vec<String>,
    pub removes: Vec<String>,
    pub file: usize,
    /// Its first and its last line, from 1.
    pub line: usize,
    pub until: usize,
}

/// An action that only calls another, with what it asks for itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    /// The call, as it is written.
    pub call: Vec<Piece>,
    pub clauses: Vec<Clause>,
}

/// An operation of the specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Action {
    pub name: String,
    /// The comment above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// The pair of the contract that has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair: Option<String>,
    /// The module it is written in, told of a model that says its
    /// actors, each a module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    pub file: usize,
    pub from: usize,
    pub to: usize,
    pub head: String,
    pub entries: Vec<Entry>,
    pub clauses: Vec<Clause>,
}

/// A clause by where it is among the words of its action.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Raw<'s> {
    from: usize,
    to: usize,
    when: Option<String>,
    /// The variable it gives a new value.
    var: Option<&'s str>,
    calls: Option<&'s str>,
}

/// What a clause does with the records of each type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Effects {
    pub creates: Vec<String>,
    pub removes: Vec<String>,
    /// The fields given a value, as `Order.intent`.
    pub writes: Vec<String>,
    /// The types a record of which is given all of its fields.
    pub wholes: Vec<String>,
    /// The types it is of only as their variable is given a value.
    pub others: Vec<String>,
}

impl Effects {
    /// The types it is of, in the order of `records`.
    pub fn objects(&self, records: &[String]) -> Vec<String> {
        let owners = self.writes.iter().filter_map(|field| field.split_once('.'));
        let owners: Vec<&str> = owners.map(|(of, _)| of).collect();
        let lists = [&self.creates, &self.removes, &self.wholes, &self.others];
        let is_of = |name: &String| {
            owners.contains(&name.as_str()) || lists.iter().any(|list| list.contains(name))
        };
        records.iter().filter(|name| is_of(name)).cloned().collect()
    }
}

/// The actions of a specification, read.
pub(super) struct Acts<'t, 's> {
    typed: &'t Typed<'s>,
    /// The types of records that are kept, in the order of the files.
    records: &'t [String],
    read: BTreeMap<&'s str, (Vec<Raw<'s>>, bool)>,
    /// Each action that only calls another, with that one.
    wrappers: BTreeMap<&'s str, &'s str>,
    helpers: BTreeSet<&'s str>,
    /// In the order of the files.
    names: Vec<&'s str>,
}

impl<'t, 's> Acts<'t, 's> {
    pub fn read(typed: &'t Typed<'s>, records: &'t [String]) -> Self {
        let mut acts = Self {
            typed,
            records,
            read: BTreeMap::new(),
            wrappers: BTreeMap::new(),
            helpers: BTreeSet::new(),
            names: Vec::new(),
        };
        let actions = typed.spec.all().filter(|(_, def)| def.kind == Kind::Action);
        for (_, def) in actions {
            let name = def.name.as_str();
            let Some(read) = typed.reading(name) else {
                continue;
            };
            if acts.read.contains_key(name) {
                continue;
            }
            let mut raws = Vec::new();
            let mut binds = false;
            clauses(
                read,
                (read.body, read.words.len()),
                None,
                &mut raws,
                &mut binds,
                0,
            );
            acts.read.insert(name, (raws, binds));
            acts.names.push(name);
        }
        let own = |name: &&str| !["init", "step"].contains(name);
        for name in acts.names.iter().filter(|name| own(name)) {
            let (raws, binds) = &acts.read[name];
            let mut calls = raws.iter().filter_map(|raw| raw.calls);
            let assigns = raws.iter().any(|raw| raw.var.is_some());
            if let (false, false, Some(called), None) =
                (*binds, assigns, calls.next(), calls.next())
            {
                acts.wrappers.insert(name, called);
            }
        }
        for name in acts.names.iter().filter(|name| own(name)) {
            if acts.wrappers.contains_key(name) {
                continue;
            }
            let calls = acts.read[name].0.iter().filter_map(|raw| raw.calls);
            acts.helpers.extend(calls);
        }
        acts
    }

    /// The action that `name` comes to, through those that only call
    /// another.
    fn target(&self, name: &'s str) -> &'s str {
        let mut name = name;
        for _ in 0..DEEP {
            match self.wrappers.get(name) {
                Some(called) => name = called,
                None => break,
            }
        }
        name
    }

    /// The actions that only call `name`, in the order of the files.
    fn entries(&self, name: &str) -> Vec<&'s str> {
        let all = self.names.iter().copied();
        all.filter(|one| self.wrappers.contains_key(one) && self.target(one) == name)
            .collect()
    }

    /// The operations, in the order of the files: every action but the
    /// one that begins a run, the one that chooses among the others,
    /// those that only call another, and those that others are made of.
    pub fn operations(&self) -> Vec<&'s str> {
        let all = self.names.iter().copied();
        all.filter(|name| {
            let is_part = self.helpers.contains(name) && self.entries(name).is_empty();
            !["init", "step"].contains(name) && !self.wrappers.contains_key(name) && !is_part
        })
        .collect()
    }

    /// The variables that `name` gives a new value, through the actions
    /// it calls too.
    pub fn changes(&self, name: &str) -> Vec<&'s str> {
        let mut changes = Vec::new();
        self.changed(name, &mut changes, 0);
        changes
    }

    fn changed(&self, name: &str, changes: &mut Vec<&'s str>, deep: usize) {
        let Some((raws, _)) = self.read.get(name).filter(|_| deep < DEEP) else {
            return;
        };
        for raw in raws {
            if let Some(var) = raw.var.filter(|var| !changes.contains(var)) {
                changes.push(var);
            }
            if let Some(called) = raw.calls {
                self.changed(called, changes, deep + 1);
            }
        }
    }

    /// The clauses of `name` that change something, each with what it
    /// does.
    pub fn effects(&self, name: &str) -> Vec<Effects> {
        let raws = self.read.get(name).map(|(raws, _)| raws.as_slice());
        let posts = raws
            .unwrap_or_default()
            .iter()
            .filter(|raw| self.is_post(raw));
        posts.map(|raw| self.effect(name, raw)).collect()
    }

    fn is_post(&self, raw: &Raw<'_>) -> bool {
        raw.var.is_some()
            || raw
                .calls
                .is_some_and(|called| !self.changes(called).is_empty())
    }

    /// Whether a clause is to be told: not a call of an action that
    /// changes nothing.
    fn is_told(&self, raw: &Raw<'_>) -> bool {
        raw.calls.is_none() || self.is_post(raw)
    }

    fn made(&self, name: &str, raw: &Raw<'_>, made: &mut Vec<Made>, deep: usize) {
        let Some(read) = self.typed.reading(name).filter(|_| deep < DEEP) else {
            return;
        };
        let within = read
            .made
            .iter()
            .filter(|one| (raw.from..raw.to).contains(&one.at()));
        made.extend(within.cloned());
        let Some(called) = raw.calls else {
            return;
        };
        let raws = self.read.get(called).map(|(raws, _)| raws.as_slice());
        for raw in raws.unwrap_or_default() {
            if self.is_post(raw) {
                self.made(called, raw, made, deep + 1);
            }
        }
    }

    fn effect(&self, name: &str, raw: &Raw<'_>) -> Effects {
        let mut made = Vec::new();
        self.made(name, raw, &mut made, 0);
        let kept = |of: &String| self.records.contains(of);
        let mut effects = Effects::default();
        let push = |list: &mut Vec<String>, one: String| {
            if !list.contains(&one) {
                list.push(one);
            }
        };
        for one in &made {
            match one {
                Made::Whole { of, added, .. } if kept(of) => {
                    let list = if *added {
                        &mut effects.creates
                    } else {
                        &mut effects.wholes
                    };
                    push(list, of.clone());
                }
                Made::Removes { of, .. } if kept(of) => push(&mut effects.removes, of.clone()),
                _ => {}
            }
        }
        let spreads = made.iter().filter_map(|one| match one {
            Made::Spread { of, fields, .. } if kept(of) => Some((of, fields)),
            _ => None,
        });
        for (of, fields) in spreads {
            for field in fields {
                // A field that holds the records of another type is that
                // type's, where the clause says what it does with them.
                let held = self.held_by(of, field);
                let is_theirs = held.iter().any(|held| {
                    made.iter().any(|one| match one {
                        Made::Spread { of, .. }
                        | Made::Whole { of, .. }
                        | Made::Removes { of, .. } => of == held,
                    })
                });
                if !is_theirs {
                    push(&mut effects.writes, format!("{of}.{field}"));
                }
            }
        }
        let touched = |effects: &Effects, of: &String| {
            let written = effects
                .writes
                .iter()
                .any(|field| field.split_once('.').is_some_and(|(owner, _)| owner == of));
            written || effects.creates.contains(of) || effects.wholes.contains(of)
        };
        let removes = std::mem::take(&mut effects.removes);
        effects.removes = (removes.into_iter())
            .filter(|of| !touched(&effects, of))
            .collect();
        let creates = effects.creates.clone();
        effects.wholes.retain(|of| !creates.contains(of));
        if effects.objects(self.records).is_empty() {
            let vars = match raw.calls {
                Some(called) => self.changes(called),
                None => raw.var.into_iter().collect(),
            };
            for var in vars {
                for of in self.typed.holds(self.typed.gives(var)) {
                    if kept(&of) {
                        push(&mut effects.others, of);
                    }
                }
            }
        }
        effects
    }

    /// The kept types of records that the field `field` of `of` holds,
    /// but its own.
    fn held_by(&self, of: &str, field: &str) -> Vec<String> {
        let mut fields = self.typed.fields(of);
        let is = fields.find(|(name, ..)| *name == field).map(|(.., is)| is);
        let held = is.map_or_default(|is| self.typed.holds(is));
        held.into_iter()
            .filter(|held| held != of && self.records.contains(held))
            .collect()
    }

    /// The operation `name` as a page is told it. `states` are the
    /// variables it is of, each an object by itself.
    pub fn told(&self, name: &str, states: &[String], fields: &BTreeSet<&str>) -> Option<Action> {
        let (file, def) = self.typed.spec.def(name)?;
        let entries = self.entries(name).into_iter().filter_map(|entry| {
            let (raws, _) = self.read.get(entry)?;
            let read = self.typed.reading(entry)?;
            let call = raws.iter().find(|raw| raw.calls.is_some())?;
            Some(Entry {
                name: entry.to_owned(),
                call: self.typed.pieces(read, (call.from, call.to), fields),
                clauses: self.clauses_of(entry, &[], fields, true),
            })
        });
        Some(Action {
            name: name.to_owned(),
            says: self.typed.spec.files[file].above(def),
            pair: None,
            module: None,
            file,
            from: def.from,
            to: def.to,
            head: def.says.clone(),
            entries: entries.collect(),
            clauses: self.clauses_of(name, states, fields, false),
        })
    }

    /// The clauses of the action `name`: of one that only calls another,
    /// those `before` its call.
    fn clauses_of(
        &self,
        name: &str,
        states: &[String],
        fields: &BTreeSet<&str>,
        before: bool,
    ) -> Vec<Clause> {
        let Some((file, _)) = self.typed.spec.def(name) else {
            return Vec::new();
        };
        let (Some((raws, _)), Some(read)) = (self.read.get(name), self.typed.reading(name)) else {
            return Vec::new();
        };
        let told = raws.iter().filter(|raw| self.is_told(raw));
        let told = told.filter(|raw| !(before && raw.calls.is_some()));
        let clauses = told.map(|raw| {
            let is_post = self.is_post(raw);
            let effects = if is_post {
                self.effect(name, raw)
            } else {
                Effects::default()
            };
            let vars: Vec<String> = match raw.calls.filter(|_| is_post) {
                Some(called) => self
                    .changes(called)
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                None => raw.var.map(str::to_owned).into_iter().collect(),
            };
            let mut objects = effects.objects(self.records);
            objects.extend(states.iter().filter(|state| vars.contains(state)).cloned());
            let within = (raw.from, raw.to);
            let (shown, switch) = self.typed.shown(read, within, fields).unzip();
            let line = |at: usize| {
                let word = read.words.get(at.min(read.words.len().saturating_sub(1)));
                read.line + word.map_or(1, |word| word.line) - 1
            };
            Clause {
                kind: if is_post { "post" } else { "pre" },
                expr: self.typed.pieces(read, within, fields),
                shown,
                switch,
                when: raw.when.clone(),
                vars,
                calls: raw.calls.filter(|_| is_post).map(str::to_owned),
                objects,
                writes: effects.writes,
                creates: effects.creates,
                removes: effects.removes,
                file,
                line: line(raw.from),
                until: line(raw.to.saturating_sub(1)),
            }
        });
        clauses.collect()
    }
}

/// `when`, and then `more`.
fn and(when: Option<&str>, more: &str) -> String {
    match when {
        Some(when) => format!("{when} and {more}"),
        None => more.to_owned(),
    }
}

/// Reads the words `from..to` of an action into clauses: what is bound
/// first is none, `all { … }` and `any { … }` are each of theirs, and an
/// `if` whose branches change something is those of each branch.
fn clauses<'s>(
    read: &Reading<'s>,
    (from, to): (usize, usize),
    when: Option<&str>,
    raws: &mut Vec<Raw<'s>>,
    binds: &mut bool,
    deep: usize,
) {
    let to = to.min(read.words.len());
    if deep > DEEP * 4 {
        return;
    }
    let mut at = from;
    loop {
        let word = at + usize::from(read.text_is(at, "pure"));
        let is_bound = (read.text_is(word, "val") || read.text_is(word, "nondet"))
            && (read.text_is(word + 2, "=") || read.text_is(word + 2, ":"));
        if !is_bound || word + 2 >= to {
            break;
        }
        let mut equals = word + 2;
        while equals < to && !read.text_is(equals, "=") {
            equals += 1;
        }
        *binds = true;
        at = read.after(equals + 1, to).max(equals + 1);
    }
    if at >= to {
        return;
    }
    let last = to - 1;
    let text = read.words[at].text;
    let mut inner = |within: (usize, usize), when: Option<&str>| {
        clauses(read, within, when, raws, binds, deep + 1);
    };
    if matches!(text, "all" | "any") && read.text_is(at + 1, "{") && read.close(at + 1, to) == last
    {
        for (nth, part) in read.parts(at + 2, last).into_iter().enumerate() {
            if text == "any" {
                inner(part, Some(&and(when, &format!("any {}", nth + 1))));
            } else {
                inner(part, when);
            }
        }
        return;
    }
    if text == "{" && read.close(at, to) == last && !read.is_record(at, last) {
        inner((at + 1, last), when);
        return;
    }
    if text == "if" && read.text_is(at + 1, "(") {
        let close = read.close(at + 1, to);
        let then = close + 1;
        let changes = (then..to).any(|nth| {
            let is_action = (read.notes[nth].as_ref()).is_some_and(|note| note.kind == "action");
            let is_all =
                matches!(read.words[nth].text, "all" | "any") && read.text_is(nth + 1, "{");
            read.text_is(nth, "'") || is_action || is_all
        });
        if changes && then < to {
            let ends = if read.text_is(then, "{") {
                read.close(then, to) + 1
            } else {
                otherwise(read, then, to)
            };
            let condition = read.text(at + 2, close);
            inner((then, ends.min(to)), Some(&and(when, &condition)));
            if read.text_is(ends, "else") && ends + 1 < to {
                if read.text_is(ends + 1, "if") {
                    inner((ends + 1, to), when);
                } else {
                    inner((ends + 1, to), Some(&and(when, "else")));
                }
            }
            return;
        }
    }
    let name = read.words[at];
    let assigns = name.is == Is::Name && read.text_is(at + 1, "'") && read.text_is(at + 2, "=");
    if assigns && at + 4 == to && read.text_is(at + 3, name.text) {
        return;
    }
    let is_action = (read.notes[at].as_ref()).is_some_and(|note| note.kind == "action");
    let calls = is_action && read.after_chain(at, to) == to;
    raws.push(Raw {
        from: at,
        to,
        when: when.map(str::to_owned),
        var: assigns.then_some(name.text),
        calls: calls.then_some(name.text),
    });
}

/// Where the `else` of the `if` whose first branch begins at `from` is,
/// or `to`.
fn otherwise(read: &Reading<'_>, from: usize, to: usize) -> usize {
    let (mut depth, mut ifs) = (0_usize, 0_usize);
    for (nth, word) in read.words.iter().enumerate().take(to).skip(from) {
        match word.text {
            "(" | "[" | "{" if word.is == Is::Mark => depth += 1,
            ")" | "]" | "}" if word.is == Is::Mark => depth = depth.saturating_sub(1),
            "if" if depth == 0 => ifs += 1,
            "else" if depth == 0 && ifs == 0 => return nth,
            "else" if depth == 0 => ifs -= 1,
            _ => {}
        }
    }
    to
}
