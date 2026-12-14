//! Who writes each state the vocabulary declares: what several boxes
//! share and change, as a store's rows (see [`vocabulary::State`]).
//!
//! A state's code is the functions of its types, and, for a state kept
//! in a box rather than picked by a rule, the functions of no type that
//! the box, or a box inside it, owns. A function of that code changes
//! the state when it writes a field of one of the state's types, names
//! one of the names the vocabulary says change it, or calls a function
//! of the state's code that changes it. A write is a reference outside
//! the state's code, outside tests and imports, that writes a field of
//! one of the state's types, or names a function that changes it; a
//! call of a function that only reads is none.
//!
//! The index is read once for all the states: every reference to a
//! field or a function of some state's code, or to a name that changes
//! one. What a reference is told by is what every index of the code
//! has, the same for every language; whether it writes a field is the
//! index's role for it, or the convention of `conventions.rs`. A call
//! through a trait or an interface names the trait's function, not what
//! implements it, so a write made that way is not found.
//!
//! The writers the vocabulary does not list, the drivers it does not
//! list that reach a writer, and what it names that the code no longer
//! has, are drift.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::code::{Role, SymbolId, module_parts};
use super::rules::ends_in;
use super::slices::Driven;
use super::{Map, drift};
use crate::map::generated::{Allowed, Drift, DriftKind, Site, State, Write, Writer};
use crate::map::vocabulary::{self, End};
use crate::scip::{kind, role};

/// How many places in the code a drift shows.
const SITES: usize = 3;

/// A state as the vocabulary declares it, with its code.
struct Kept<'c> {
    id: &'c str,
    declared: &'c vocabulary::State,
    /// Its types, by their place in the map's.
    types: BTreeSet<usize>,
    /// The fields of its types, and the functions of its code.
    fields: HashSet<SymbolId>,
    functions: HashSet<SymbolId>,
    /// The symbols each of its `changes` names.
    named: Vec<HashSet<SymbolId>>,
    /// The types each of its `writers` picks, of those that are rules.
    picked: Vec<Option<BTreeSet<usize>>>,
}

/// A reference to something of a state's: a field or a function of its
/// code, or a name that changes it.
struct Named {
    document: usize,
    line: usize,
    /// The function it is in, if any.
    function: Option<SymbolId>,
    symbol: SymbolId,
    /// Whether it writes what it names.
    writes: bool,
    /// Whether it is in tests, or an import.
    aside: bool,
}

/// The code of one node that writes a state, as it is found.
#[derive(Default)]
struct Writing {
    sites: BTreeSet<Write>,
    /// The functions of no type of the map that write, and whether some
    /// write is in no function.
    functions: BTreeSet<SymbolId>,
    loose: bool,
}

/// The code that writes a state, by the box that owns it, if one does,
/// and the node it is in.
type Found<'c> = BTreeMap<(Option<&'c str>, String), Writing>;

impl Kept<'_> {
    /// The functions of its code that change it, by the references
    /// `all`, and which of its `changes` its code names.
    fn changing(&self, all: &[Named]) -> (HashSet<SymbolId>, Vec<bool>) {
        let mut changing: HashSet<SymbolId> = HashSet::new();
        let mut used = vec![false; self.named.len()];
        let mut calls: Vec<(SymbolId, SymbolId)> = Vec::new();
        for named in all {
            let Some(function) = named.function.filter(|id| self.functions.contains(id)) else {
                continue;
            };
            if named.aside {
                continue;
            }
            if self.fields.contains(&named.symbol) && named.writes {
                changing.insert(function);
            }
            for (at, names) in self.named.iter().enumerate() {
                if names.contains(&named.symbol) {
                    used[at] = true;
                    changing.insert(function);
                }
            }
            if self.functions.contains(&named.symbol) && named.symbol != function {
                calls.push((function, named.symbol));
            }
        }
        loop {
            let before = changing.len();
            for &(caller, called) in &calls {
                if changing.contains(&called) {
                    changing.insert(caller);
                }
            }
            if changing.len() == before {
                break;
            }
        }
        (changing, used)
    }
}

impl<'c> Map<'c, '_> {
    /// Each state the vocabulary declares, in the order of their ids,
    /// with who writes it; and the drift between the declarations and
    /// the code. `driven` is what each driver of the top sets working.
    pub(super) fn states(&self, driven: &[Driven]) -> (Vec<State>, Vec<Drift>) {
        let vocabulary: &'c vocabulary::Vocabulary = self.vocabulary;
        if vocabulary.states.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let free = self.functions_of_no_type();
        let kept: Vec<Kept<'c>> = self.kept(&free);
        let all = self.named(&kept);
        let mut states = Vec::new();
        let mut drift = Vec::new();
        for kept in &kept {
            let (state, found) = self.state(kept, &all, driven);
            states.push(state);
            drift.extend(found);
        }
        (states, drift)
    }

    /// The functions that are of no type of the map, outside tests, each
    /// with the box that owns it.
    fn functions_of_no_type(&self) -> HashMap<SymbolId, &'c str> {
        let code = self.code;
        let mut free = HashMap::new();
        for (id, sym) in code.symbols.iter().enumerate() {
            let Some((document, occurrence)) = sym.definition else {
                continue;
            };
            let line = code.documents[document].occurrences[occurrence]
                .span
                .start_line;
            if sym.own
                && sym.role == Some(Role::Function)
                && self.key(id).is_none()
                && !code.is_test(document, Some(id), Some(line))
                && let Some(owner) = self.box_of_symbol(id)
            {
                free.insert(id, owner);
            }
        }
        free
    }

    /// The states, each with its code: its types, their fields and
    /// functions, the functions of no type of the box it is kept in, and
    /// the symbols its `changes` name.
    fn kept(&self, free: &HashMap<SymbolId, &'c str>) -> Vec<Kept<'c>> {
        let vocabulary: &'c vocabulary::Vocabulary = self.vocabulary;
        let mut kept: Vec<Kept<'c>> = vocabulary
            .states
            .iter()
            .map(|(id, declared)| {
                let node = declared.within.node.as_str();
                let types: BTreeSet<usize> = self.types_at(&declared.within);
                let mut functions: HashSet<SymbolId> = types
                    .iter()
                    .flat_map(|&index| &self.types[index].functions)
                    .map(|function| function.symbol)
                    .collect();
                if declared.within.rule.is_none() {
                    functions.extend(
                        free.iter()
                            .filter(|(_, owner)| self.and_around(owner).contains(&node))
                            .map(|(&id, _)| id),
                    );
                }
                Kept {
                    id,
                    declared,
                    // A variant of an enum is no field to write: naming
                    // one, as a `match` does, changes nothing.
                    fields: types
                        .iter()
                        .flat_map(|&index| &self.types[index].fields)
                        .map(|field| field.symbol)
                        .filter(|&id| self.code.symbols[id].kind != kind::ENUM_MEMBER)
                        .collect(),
                    types,
                    functions,
                    named: vec![HashSet::new(); declared.changes.len()],
                    picked: declared
                        .writers
                        .iter()
                        .map(|writer| writer.rule.as_ref().map(|_| self.types_at(writer)))
                        .collect(),
                }
            })
            .collect();
        let wanted: Vec<Vec<Vec<&str>>> = kept
            .iter()
            .map(|kept| {
                let changes = &kept.declared.changes;
                changes
                    .iter()
                    .map(|name| module_parts(name).collect())
                    .collect()
            })
            .collect();
        if wanted.iter().any(|names| !names.is_empty()) {
            for (id, sym) in self.code.symbols.iter().enumerate() {
                let names = sym.names();
                for (kept, wanted) in kept.iter_mut().zip(&wanted) {
                    for (named, wanted) in kept.named.iter_mut().zip(wanted) {
                        if ends_in(&names, wanted) {
                            named.insert(id);
                        }
                    }
                }
            }
        }
        kept
    }

    /// The types an end is of: all those of its box and the boxes inside
    /// it, or those its rule picks there.
    fn types_at(&self, end: &End) -> BTreeSet<usize> {
        match &end.rule {
            Some(rule) => self
                .picked(&end.node, rule)
                .into_iter()
                .map(|(index, _)| index)
                .collect(),
            None => (0..self.types.len())
                .filter(|&index| {
                    self.and_around(self.types[index].owner)
                        .contains(&end.node.as_str())
                })
                .collect(),
        }
    }

    /// Every reference of the index to something of one of `kept`: read
    /// once, for all of them.
    fn named(&self, kept: &[Kept<'_>]) -> Vec<Named> {
        let code = self.code;
        let wanted: HashSet<SymbolId> = kept
            .iter()
            .flat_map(|kept| {
                kept.fields
                    .iter()
                    .chain(&kept.functions)
                    .chain(kept.named.iter().flatten())
            })
            .copied()
            .collect();
        let mut named = Vec::new();
        for (document, doc) in code.documents.iter().enumerate() {
            for occurrence in &doc.occurrences {
                let Some(symbol) = occurrence.symbol.filter(|id| wanted.contains(id)) else {
                    continue;
                };
                if occurrence.roles & role::DEFINITION != 0 {
                    continue;
                }
                let line = occurrence.span.start_line;
                let function = self.inner(&doc.functions, line);
                named.push(Named {
                    document,
                    line,
                    function,
                    symbol,
                    writes: code.writes(
                        document,
                        occurrence,
                        code.after(document, &occurrence.span),
                    ),
                    aside: code.is_test(document, function, Some(line))
                        || occurrence.roles & role::TEST != 0
                        || (function.is_none() && code.is_import(document, occurrence)),
                });
            }
        }
        named
    }

    /// The state `kept` is, with who writes it, by the references
    /// `all`, and the drift between its declaration and the code.
    fn state(&self, kept: &Kept<'c>, all: &[Named], driven: &[Driven]) -> (State, Vec<Drift>) {
        let declared = kept.declared;
        let (changing, used) = kept.changing(all);
        let writers: Vec<Writer> = self
            .writing(kept, all, &changing)
            .into_iter()
            .map(|((owner, at), writing)| self.writer(kept, owner, at, writing, driven))
            .collect();
        let changing: BTreeSet<String> = changing
            .iter()
            .map(|&id| {
                self.member_keys
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| self.short(id, true))
            })
            .collect();
        let types: BTreeSet<String> = kept
            .types
            .iter()
            .map(|&index| self.types[index].id.clone())
            .collect();
        let mut drift = self.unlisted_writes(kept, &writers);
        drift.extend(self.unlisted_drivers(kept, &writers));
        drift.extend(self.stale(kept, &used));
        let state = State {
            id: kept.id.to_owned(),
            name: declared.name.clone(),
            node: declared.within.node.clone(),
            rule: declared.within.rule.as_ref().map(ToString::to_string),
            types: types.into_iter().collect(),
            changing: changing.into_iter().collect(),
            allowed: declared
                .writers
                .iter()
                .map(|end| Allowed {
                    node: end.node.clone(),
                    rule: end.rule.as_ref().map(ToString::to_string),
                })
                .collect(),
            drivers: declared.drivers.clone(),
            writers,
        };
        (state, drift)
    }

    /// The code that writes the state `kept`: of the references `all`,
    /// those outside its code, outside tests and imports, that write a
    /// field of its types, or name a function of `changing`.
    fn writing(&self, kept: &Kept<'c>, all: &[Named], changing: &HashSet<SymbolId>) -> Found<'c> {
        let code = self.code;
        let node = kept.declared.within.node.as_str();
        let mut found: Found<'c> = BTreeMap::new();
        for named in all {
            let field = kept.fields.contains(&named.symbol);
            if named.aside
                || named
                    .function
                    .is_some_and(|id| kept.functions.contains(&id))
                || !((field && named.writes) || changing.contains(&named.symbol))
            {
                continue;
            }
            let doc = &code.documents[named.document];
            let module = named.function.map_or(doc.module.as_str(), |function| {
                code.symbols[function].module.as_str()
            });
            let owner = self.box_of_site(named.document, module);
            let of_type = match named.function {
                Some(function) => self
                    .member_keys
                    .get(&function)
                    .and_then(|key| self.functions.get(key))
                    .map(|&(index, _)| index),
                None => self
                    .inner(&doc.types, named.line)
                    .and_then(|ty| self.type_symbols.get(&ty).copied()),
            };
            // The state's own code, in no function: a declaration of one
            // of its types, or its box's.
            if named.function.is_none()
                && (of_type.is_some_and(|index| kept.types.contains(&index))
                    || (kept.declared.within.rule.is_none()
                        && owner.is_some_and(|owner| self.and_around(owner).contains(&node))))
            {
                continue;
            }
            let at = match of_type {
                Some(index) => self.types[index].id.clone(),
                None => owner.unwrap_or(module).to_owned(),
            };
            let writing = found.entry((owner, at)).or_default();
            writing.sites.insert(self.site(named));
            match named.function {
                Some(function) if of_type.is_none() => {
                    writing.functions.insert(function);
                }
                Some(_) => {}
                None => writing.loose = true,
            }
        }
        found
    }

    /// The place in the code the reference `named` is, and what it
    /// writes.
    fn site(&self, named: &Named) -> Write {
        let code = self.code;
        let (within, function) = self
            .within(named.document, named.line, named.function)
            .map_or((String::new(), None), |(within, _, key)| (within, key));
        let is_function = code.symbols[named.symbol].role == Some(Role::Function);
        let of = if is_function {
            None
        } else {
            self.owner(named.symbol).map(|(index, _)| index)
        };
        let call = self.call(named.symbol, is_function, of, named.line);
        Write {
            file: code.documents[named.document].path.to_owned(),
            line: named.line + 1,
            within,
            function,
            writes: call.name,
            key: call.key,
        }
    }

    /// The writer of the state `kept` that the code `writing` is, of the
    /// box `owner`, in the node `at`: whether the state's declaration
    /// lists it, and the drivers of `driven` that reach it.
    fn writer(
        &self,
        kept: &Kept<'_>,
        owner: Option<&str>,
        at: String,
        writing: Writing,
        driven: &[Driven],
    ) -> Writer {
        let of_type = self.type_ids.get(&at).copied();
        let listed =
            kept.declared
                .writers
                .iter()
                .zip(&kept.picked)
                .any(|(end, picked)| match picked {
                    Some(picked) => of_type.is_some_and(|index| picked.contains(&index)),
                    None => owner
                        .is_some_and(|owner| self.and_around(owner).contains(&end.node.as_str())),
                });
        let drivers = driven
            .iter()
            .filter(|driven| {
                if of_type.is_some() {
                    driven.shown.contains(&at)
                } else {
                    writing
                        .functions
                        .iter()
                        .any(|function| driven.functions.contains(function))
                        || (writing.loose && driven.shown.contains(&at))
                }
            })
            .map(|driven| driven.driver.clone())
            .collect();
        Writer {
            node: at,
            owner: owner.map(str::to_owned),
            listed,
            drivers,
            sites: writing.sites.into_iter().collect(),
        }
    }

    /// The `writers` of the state `kept` that its declaration does not
    /// list, as drift: one for each box that owns some, or module no box
    /// owns.
    fn unlisted_writes(&self, kept: &Kept<'_>, writers: &[Writer]) -> Vec<Drift> {
        let declared = kept.declared;
        let lists = if declared.writers.is_empty() {
            "its declaration lists no writer".to_owned()
        } else {
            let listed: Vec<String> = declared.writers.iter().map(|end| self.end(end)).collect();
            format!("its declaration lists only {}", listed.join(", "))
        };
        let mut unlisted: BTreeMap<&str, Vec<&Writer>> = BTreeMap::new();
        for writer in writers.iter().filter(|writer| !writer.listed) {
            unlisted
                .entry(writer.owner.as_deref().unwrap_or(&writer.node))
                .or_default()
                .push(writer);
        }
        unlisted
            .into_iter()
            .map(|(owner, writers)| {
                let count: usize = writers.iter().map(|writer| writer.sites.len()).sum();
                let mut nodes = Vec::new();
                if self.vocabulary.nodes.contains_key(owner) {
                    nodes.push(owner.to_owned());
                }
                nodes.push(declared.within.node.clone());
                Drift {
                    id: format!("unlisted-write:{}|{owner}", kept.id),
                    kind: DriftKind::UnlistedWrite,
                    nodes,
                    text: format!(
                        "{} writes {} in {count} {}, but {lists}",
                        drift::name(self, owner),
                        declared.name,
                        if count == 1 { "place" } else { "places" },
                    ),
                    count: Some(count),
                    at: sites(&writers),
                    agreed: None,
                }
            })
            .collect()
    }

    /// The drivers that reach some of the `writers` of the state `kept`,
    /// and that its declaration, which lists drivers, does not list, as
    /// drift.
    fn unlisted_drivers(&self, kept: &Kept<'_>, writers: &[Writer]) -> Vec<Drift> {
        let declared = kept.declared;
        let Some(drivers) = &declared.drivers else {
            return Vec::new();
        };
        let listed: Vec<&str> = drivers
            .iter()
            .map(|driver| drift::name(self, driver))
            .collect();
        let lists = if listed.is_empty() {
            "no driver".to_owned()
        } else {
            format!("only {}", listed.join(", "))
        };
        let mut drift = Vec::new();
        for driver in &self.vocabulary.top.drivers {
            let reached: Vec<&Writer> = writers
                .iter()
                .filter(|writer| writer.drivers.contains(driver))
                .collect();
            if drivers.contains(driver) || reached.is_empty() {
                continue;
            }
            drift.push(Drift {
                id: format!("unlisted-driver:{}|{driver}", kept.id),
                kind: DriftKind::UnlistedDriver,
                nodes: vec![driver.clone(), declared.within.node.clone()],
                text: format!(
                    "{} reaches {} of the writers of {}, but its declaration lists {lists}",
                    drift::name(self, driver),
                    reached.len(),
                    declared.name,
                ),
                count: Some(reached.len()),
                at: sites(&reached),
                agreed: None,
            });
        }
        drift
    }

    /// What the declaration of the state `kept` names that the code no
    /// longer has, as drift: where it is kept, when no code is there;
    /// each of its `changes` its code does not name, by `used`; and each
    /// writer's rule that picks no type.
    fn stale(&self, kept: &Kept<'_>, used: &[bool]) -> Vec<Drift> {
        let declared = kept.declared;
        let name = declared.name.as_str();
        let mut gone: Vec<(String, String)> = Vec::new();
        if kept.types.is_empty() && kept.functions.is_empty() {
            gone.push((
                "in".to_owned(),
                format!(
                    "{name} is kept in {}, which has no type and no function of the code",
                    self.end(&declared.within)
                ),
            ));
        }
        for (change, _) in declared
            .changes
            .iter()
            .zip(used)
            .filter(|(_, used)| !**used)
        {
            gone.push((
                format!("changes|{change}"),
                format!(
                    "No function of the code {name} is kept in names {change}, said to change it"
                ),
            ));
        }
        for (end, _) in declared
            .writers
            .iter()
            .zip(&kept.picked)
            .filter(|(_, picked)| picked.as_ref().is_some_and(BTreeSet::is_empty))
        {
            gone.push((
                format!("writers|{end}"),
                format!(
                    "No type inside {}, listed as a writer of {name}",
                    self.end(end)
                ),
            ));
        }
        gone.into_iter()
            .map(|(what, text)| Drift {
                id: format!("state-stale:{}|{what}", kept.id),
                kind: DriftKind::StateStale,
                nodes: vec![declared.within.node.clone()],
                text,
                count: None,
                at: Vec::new(),
                agreed: None,
            })
            .collect()
    }

    /// An end, to read: its node's name, and its rule.
    fn end(&self, end: &End) -> String {
        let name = drift::name(self, &end.node);
        match &end.rule {
            Some(rule) => format!("{name} ({rule})"),
            None => name.to_owned(),
        }
    }
}

/// The first few places `writers` write at.
fn sites(writers: &[&Writer]) -> Vec<Site> {
    let mut sites: Vec<Site> = writers
        .iter()
        .flat_map(|writer| &writer.sites)
        .map(|site| Site {
            file: site.file.clone(),
            line: site.line,
            within: site.within.clone(),
        })
        .collect();
    sites.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    sites.truncate(SITES);
    sites
}
