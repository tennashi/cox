//! A Quint specification by its objects: each type of records that a
//! variable keeps, and each variable that is changed by itself, with the
//! operations on it and the definitions that read it. All of it is read
//! from the specification alone; what the contract says of an object is
//! added where the model is told.

use std::collections::BTreeSet;

use serde::Serialize;

use super::acts::{Action, Acts, Effects};
use super::quint::{Kind, Piece};
use super::typed::{Declared, Typed};

/// What is kept, and changed by operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Object {
    pub name: String,
    /// `type`, a type of records, or `state`, a variable.
    pub kind: &'static str,
    /// What the contract calls it, or else the comment above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// The pair of the contract that has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair: Option<String>,
    /// The variables, and the fields of other objects, that hold it.
    pub held: Vec<Held>,
    pub operations: Vec<Operation>,
    /// The definitions that read it.
    pub references: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Held {
    /// A variable, or a field as `Visit.orders`.
    pub name: String,
    #[serde(rename = "is")]
    pub typed: String,
}

/// An operation on an object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Operation {
    pub action: String,
    /// `create`, `update`, `remove`, or `other`.
    pub role: &'static str,
    /// What the contract calls it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The object is the first that the action is of.
    pub primary: bool,
    /// The fields of the object it gives a value: none when it gives all,
    /// or when which is not read.
    pub writes: Vec<String>,
}

/// A definition that is no action and no type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Defined {
    pub name: String,
    /// `def`, `val`, `const`, or `state`, a variable.
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair: Option<String>,
    pub file: usize,
    pub from: usize,
    pub to: usize,
    pub head: String,
    pub body: Vec<Piece>,
    /// The body without the constants that switch parts of it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Vec<Piece>>,
    /// The fields it reads, itself and through what it uses.
    pub reads: Vec<String>,
    pub objects: Vec<String>,
}

/// What a `val` reads, and the operations it stands against.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stands {
    pub reads: Vec<String>,
    pub objects: Vec<String>,
    pub defs: Vec<String>,
    pub operations: Vec<String>,
}

/// What a definition reads, through what it uses too.
#[derive(Clone, Debug, Default)]
struct Reads {
    fields: Vec<String>,
    /// The types and the variables it is of.
    of: BTreeSet<String>,
}

/// What an operation changes.
#[derive(Clone, Debug)]
struct Changed {
    action: String,
    effects: Vec<Effects>,
    /// The variables it is of, each an object by itself.
    states: Vec<String>,
}

/// All that is read of a specification.
#[derive(Clone, Debug, Default)]
pub(super) struct Derived {
    pub types: Vec<Declared>,
    pub objects: Vec<Object>,
    pub actions: Vec<Action>,
    pub defs: Vec<Defined>,
    changed: Vec<Changed>,
    /// Each field that holds the records of another object, with that
    /// object.
    holders: Vec<(String, String)>,
}

/// The types of records that a variable keeps, by itself or in the fields
/// of those it keeps, in the order of the files.
fn records(typed: &Typed<'_>) -> Vec<String> {
    let vars = typed.spec.all().filter(|(_, def)| def.kind == Kind::Var);
    let mut left: Vec<String> = vars
        .flat_map(|(_, def)| typed.holds(typed.gives(&def.name)))
        .collect();
    let mut kept = BTreeSet::new();
    while let Some(name) = left.pop() {
        if kept.insert(name.clone()) {
            left.extend(typed.fields(&name).flat_map(|(.., is)| typed.holds(is)));
        }
    }
    let declared = typed.spec.all().filter(|(_, def)| def.kind == Kind::Type);
    let mut records: Vec<String> = Vec::new();
    for (_, def) in declared {
        if kept.contains(&def.name) && !records.contains(&def.name) {
            records.push(def.name.clone());
        }
    }
    records
}

fn push(list: &mut Vec<String>, one: &str) {
    if !list.iter().any(|has| has == one) {
        list.push(one.to_owned());
    }
}

impl Derived {
    /// Reads `typed`; `fields` are the fields that the contract's pairs
    /// are of.
    pub fn of(typed: &Typed<'_>, fields: &BTreeSet<&str>) -> Self {
        let records = records(typed);
        let acts = Acts::read(typed, &records);
        let operations = acts.operations();
        let vars: Vec<&str> = (typed.spec.all())
            .filter(|(_, def)| def.kind == Kind::Var)
            .map(|(_, def)| def.name.as_str())
            .collect();
        let is_plain = |var: &str| {
            let holds = typed.holds(typed.gives(var));
            !holds.iter().any(|held| records.contains(held))
        };
        // What every operation changes, as a clock that ticks, is of none
        // of them.
        let all: Vec<Vec<&str>> = operations.iter().map(|name| acts.changes(name)).collect();
        let ticks = |var: &str| all.len() > 1 && all.iter().all(|changes| changes.contains(&var));
        let mut changed: Vec<Changed> = Vec::new();
        for (name, changes) in operations.iter().zip(&all) {
            let effects = acts.effects(name);
            let of_none = effects.iter().all(|one| one.objects(&records).is_empty());
            // A variable of no records is an object where an operation
            // changes it alone, or is of nothing else.
            let states = changes.iter().filter(|var| {
                let alone = changes.len() == 1 || of_none && !ticks(var);
                alone && is_plain(var)
            });
            changed.push(Changed {
                action: (*name).to_owned(),
                states: states.map(|var| (*var).to_owned()).collect(),
                effects,
            });
        }
        let states: Vec<&str> = (vars.iter().copied())
            .filter(|var| {
                changed
                    .iter()
                    .any(|one| one.states.iter().any(|state| state == var))
            })
            .collect();
        let mut holders = Vec::new();
        for of in &records {
            for (field, _, is) in typed.fields(of) {
                for held in typed.holds(is) {
                    if records.contains(&held) {
                        holders.push((format!("{of}.{field}"), held));
                    }
                }
            }
        }
        let mut derived = Self {
            types: typed.types(),
            actions: (changed.iter())
                .filter_map(|one| acts.told(&one.action, &one.states, fields))
                .collect(),
            changed,
            holders,
            ..Self::default()
        };
        let names: Vec<(&str, &'static str)> = (records.iter())
            .map(|name| (name.as_str(), "type"))
            .chain(states.iter().map(|name| (*name, "state")))
            .collect();
        let all: Vec<&str> = names.iter().map(|(name, _)| *name).collect();
        derived.defs = defs(typed, &all, fields);
        for (name, kind) in names {
            let object = derived.object(typed, name, kind, &vars);
            derived.objects.push(object);
        }
        derived
    }

    fn object(&self, typed: &Typed<'_>, name: &str, kind: &'static str, vars: &[&str]) -> Object {
        let (place, def) = typed.spec.def(name).unzip();
        let written = |def: &super::quint::Def| {
            let said = def.says.split_once(':').map(|(_, is)| is.trim().to_owned());
            said.unwrap_or_default()
        };
        let mut held = Vec::new();
        if kind == "state" {
            held.extend(def.map(|def| Held {
                name: name.to_owned(),
                typed: written(def),
            }));
        } else {
            for var in vars {
                let holds = typed.holds(typed.gives(var));
                let def = typed
                    .spec
                    .def(var)
                    .filter(|_| holds.iter().any(|one| one == name));
                held.extend(def.map(|(_, def)| Held {
                    name: (*var).to_owned(),
                    typed: written(def),
                }));
            }
            for (field, _) in self.holders.iter().filter(|(_, of)| of == name) {
                let (owner, short) = field.split_once('.').unwrap_or_default();
                let mut fields = typed.fields(owner);
                let said = fields
                    .find(|(one, ..)| *one == short)
                    .map(|(_, said, _)| said);
                held.push(Held {
                    name: field.clone(),
                    typed: said.unwrap_or_default().to_owned(),
                });
            }
        }
        let operations = self.changed.iter().filter_map(|one| {
            if kind == "state" {
                return one
                    .states
                    .iter()
                    .any(|state| state == name)
                    .then(|| Operation {
                        action: one.action.clone(),
                        role: "update",
                        label: None,
                        primary: self.first_of(one) == Some(name),
                        writes: Vec::new(),
                    });
            }
            let has = |list: fn(&Effects) -> &Vec<String>| {
                one.effects
                    .iter()
                    .any(|effects| list(effects).iter().any(|of| of == name))
            };
            let mut writes = Vec::new();
            for field in one.effects.iter().flat_map(|effects| &effects.writes) {
                if field.split_once('.').is_some_and(|(of, _)| of == name) {
                    push(&mut writes, field);
                }
            }
            let role = if has(|effects| &effects.creates) {
                "create"
            } else if has(|effects| &effects.removes) {
                "remove"
            } else if !writes.is_empty() || has(|effects| &effects.wholes) {
                "update"
            } else if has(|effects| &effects.others) {
                "other"
            } else {
                return None;
            };
            Some(Operation {
                action: one.action.clone(),
                role,
                label: None,
                primary: self.first_of(one) == Some(name),
                writes,
            })
        });
        let reads = self
            .defs
            .iter()
            .filter(|def| def.objects.iter().any(|of| of == name));
        Object {
            name: name.to_owned(),
            kind,
            says: place
                .zip(def)
                .and_then(|(place, def)| typed.spec.files[place].above(def)),
            pair: None,
            held,
            operations: operations.collect(),
            references: reads.map(|def| def.name.clone()).collect(),
        }
    }

    /// The first object that an operation is of: a type of records in the
    /// order of the files, or else a variable.
    fn first_of<'c>(&self, one: &'c Changed) -> Option<&'c str> {
        let types = self.types.iter().map(|declared| declared.name.as_str());
        let mut types = types.filter_map(|name| {
            let of = one.effects.iter().flat_map(|effects| {
                let owners = effects
                    .writes
                    .iter()
                    .filter_map(|field| field.split_once('.'));
                let owners = owners.map(|(of, _)| of);
                let lists = [
                    &effects.creates,
                    &effects.removes,
                    &effects.wholes,
                    &effects.others,
                ];
                owners.chain(lists.into_iter().flatten().map(String::as_str))
            });
            of.into_iter().find(|of| *of == name)
        });
        types.next().or(one.states.first().map(String::as_str))
    }

    /// What the `val` `name` reads, and the operations that may make it
    /// another: those that create or remove one of its objects, give all
    /// the fields of one, or give a field it reads.
    pub fn stands(&self, typed: &Typed<'_>, name: &str) -> Stands {
        let Some(def) = self.defs.iter().find(|def| def.name == name) else {
            return Stands::default();
        };
        let used = typed
            .reading(name)
            .map(|read| read.uses(read.body, read.words.len()));
        let used = used.unwrap_or_default().into_iter();
        let defs = used.filter(|used| self.defs.iter().any(|def| def.name == *used));
        let touches = |one: &Changed| {
            let of_state = one.states.iter().any(|state| def.objects.contains(state));
            of_state
                || one.effects.iter().any(|effects| {
                    let made = effects.creates.iter().chain(&effects.removes);
                    let all = made.clone().chain(&effects.wholes).chain(&effects.others);
                    let held = self
                        .holders
                        .iter()
                        .filter(|(_, held)| made.clone().any(|of| of == held));
                    let mut fields = effects.writes.iter().chain(held.map(|(field, _)| field));
                    all.clone().any(|of| def.objects.contains(of))
                        || fields.any(|field| def.reads.contains(field))
                })
        };
        Stands {
            reads: def.reads.clone(),
            objects: def.objects.clone(),
            defs: defs.map(str::to_owned).collect(),
            operations: (self.changed.iter())
                .filter(|one| touches(one))
                .map(|one| one.action.clone())
                .collect(),
        }
    }
}

/// Every definition that is no action and no type, with what it reads of
/// the objects `objects`.
fn defs(typed: &Typed<'_>, objects: &[&str], fields: &BTreeSet<&str>) -> Vec<Defined> {
    let all = typed
        .spec
        .all()
        .filter(|(_, def)| matches!(def.kind, Kind::Def | Kind::Val | Kind::Const | Kind::Var));
    let all: Vec<_> = all
        .filter(|(_, def)| {
            typed
                .spec
                .def(&def.name)
                .is_some_and(|(_, first)| std::ptr::eq(first, *def))
        })
        .collect();
    let told = all.iter().map(|(place, def)| {
        let name = def.name.as_str();
        let mut reads = Reads::default();
        reads_of(typed, name, &mut reads, &mut BTreeSet::new());
        let reading = typed.reading(name);
        let body = reading.map(|read| (read.body, read.words.len()));
        let has_body = matches!(def.kind, Kind::Def | Kind::Val);
        let body = body.filter(|_| has_body);
        let shown = body.and_then(|body| typed.shown(reading?, body, fields));
        let owners = reads
            .fields
            .iter()
            .filter_map(|field| field.split_once('.'));
        let owners: BTreeSet<&str> = owners.map(|(of, _)| of).collect();
        let of = |object: &&&str| owners.contains(**object) || reads.of.contains(**object);
        Defined {
            name: name.to_owned(),
            kind: typed.kind(name).unwrap_or("def"),
            says: typed.spec.files[*place].above(def),
            pair: None,
            file: *place,
            from: def.from,
            to: def.to,
            head: def.says.clone(),
            body: body
                .and_then(|body| Some(typed.pieces(reading?, body, fields)))
                .unwrap_or_default(),
            shown: shown.map(|(shown, _)| shown),
            objects: objects
                .iter()
                .filter(of)
                .map(|name| (*name).to_owned())
                .collect(),
            reads: reads.fields.clone(),
        }
    });
    told.collect()
}

/// Gathers in `reads` what the definition `name` reads, through every
/// definition it uses that is no action.
fn reads_of<'s>(typed: &Typed<'s>, name: &'s str, reads: &mut Reads, seen: &mut BTreeSet<&'s str>) {
    if !seen.insert(name) || typed.kind(name) == Some("action") {
        return;
    }
    if typed.kind(name) == Some("state") {
        reads.of.insert(name.to_owned());
    }
    if matches!(typed.kind(name), Some("state" | "const")) {
        reads.of.extend(typed.holds(typed.gives(name)));
    }
    let Some(read) = typed.reading(name) else {
        return;
    };
    for note in read.notes.iter().skip(read.body).flatten() {
        reads.of.extend(note.of.clone());
        if let Some(field) = note.field.as_ref().filter(|_| !note.written) {
            push(&mut reads.fields, field);
        }
    }
    for used in read.uses(read.body, read.words.len()) {
        reads_of(typed, used, reads, seen);
    }
}
