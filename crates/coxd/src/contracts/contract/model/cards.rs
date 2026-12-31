//! The states of a model's actors and boundaries as cards, read from the
//! specification module by module: a variable that keeps one of several
//! named states as the machine its module's actions make of it, any other
//! by the actions that change it; which actions of its parts each action
//! of a module that is run calls; which actors and boundaries a property
//! reads; and what a property is made of, the promise apart from what it
//! is said of.
//!
//! A name is read here in the module it is written in, as `init` of one
//! module is not `init` of another, and what an `import … as` calls a
//! module is told by the module's own name. A copy that the contract
//! says a part is, by the name the import gives it, is told by that
//! name: two copies of one module are two parts.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use tree_sitter::Node;

use super::quint::{Def, File, Import, Kind, Named, Spec, body};
use super::said::{Kept, Moves, Said, Stands, StateDecl};
use super::syntax::{Is, each, parts, within};
use super::typed::{Reading, Type, Typed, last};

/// How far a type that is made of another, and a `val` that names
/// another, are followed.
const DEEP: usize = 8;

/// A state of an actor or of a boundary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StateCard {
    /// The actor or the boundary whose state it is, by id.
    pub part: String,
    /// The variable, as the contract names it.
    pub var: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// Its type, as it is written.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub typed: Option<String>,
    pub kind: Card,
    /// What it is to the one that keeps it, as the contract says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Kept>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fsm: Option<Fsm>,
    /// The actions that change it, of one that is no machine.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mutations: Vec<Mutation>,
}

/// What a card is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Card {
    /// One of several named states, with the actions between them.
    Fsm,
    Set,
    /// A number, or a number of each of something.
    Counter,
    Flag,
    Value,
}

/// The machine a variable is: the states of its type, and the actions
/// that take it from one to another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fsm {
    /// The type that names the states.
    pub of: String,
    /// The field that holds the state, of a variable that keeps records.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The states, in the order they are declared.
    pub nodes: Vec<String>,
    pub edges: Vec<Edge>,
    /// The states nothing leads on from.
    pub terminal: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Edge {
    /// The state it leaves: none of one that makes what it is of, or
    /// that asks for no state.
    pub from: Option<String>,
    pub to: String,
    /// The action, by its name in its module.
    pub op: String,
    /// The comment above the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// The fault it is, by the fault's id, or else its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
}

/// An action that changes a variable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mutation {
    pub op: String,
    /// What it does to it: `add`, `remove`, `clear`, `change`, `inc`,
    /// `dec`, `on`, `off`, `toggle` or `set`.
    pub tag: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
}

/// What is read of a specification for the page of a model that says its
/// actors.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cards {
    /// Each state the contract names, as the specification has it: a
    /// machine of named states, or what is kept with the actions that
    /// change it.
    #[serde(rename = "state_cards", skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateCard>,
    /// The actions of its parts that each action of the main module
    /// calls, as `Oes::startPrint`, but those that change nothing.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub action_calls: BTreeMap<String, Vec<String>>,
    /// The same of each scene, where it is not as the main module's.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub scene_calls: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// Each state the contract names that is no variable, with the part
    /// it is said of.
    #[serde(skip)]
    pub missing: Vec<(String, String)>,
}

impl Cards {
    /// What is wrong with the states the model of `file` names.
    pub fn problems(&self, file: &str) -> Vec<String> {
        let said = self.missing.iter().map(|(part, var)| {
            format!("{file} has no variable `{var}`, which the model says is a state of {part}")
        });
        said.collect()
    }
}

/// What a part of a property is to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TermRole {
    /// What is promised, said of what is seen from outside alone.
    Contract,
    /// What the promise is said of, counted from the actors and the
    /// boundaries.
    Binding,
    /// What is taken to go on happening.
    Fairness,
}

/// A definition that a property is made of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PropertyTerm {
    pub role: TermRole,
    /// As a run of the main module names it.
    pub name: String,
    pub module: String,
    /// What it is before its body: `pure def atMost(a: int, b: int): bool`.
    pub head: String,
    pub body: String,
    /// The comment above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    pub file: String,
    /// The line it begins on, from 1.
    pub line: usize,
}

/// What a property gives a promise for one of the names it is said of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PropertyBinding {
    /// The name the promise is said of: `pressedOrders`.
    pub param: String,
    /// The promise, as its term names it.
    pub of: String,
    /// What it is given for that name, wherever the property calls it,
    /// each once: `pressed(AddOrder)`.
    pub args: Vec<String>,
    /// The terms of the property that those name, themselves or through
    /// what they name, by name and each once.
    pub uses: Vec<String>,
}

/// A promise called, with what each name of it is given, in order: the
/// text, and the `def`s and the `val`s the text names.
struct Called<'a, 's> {
    of: (Of<'a>, &'s Def),
    given: Vec<(String, Vec<(Of<'a>, &'s Def)>)>,
}

/// The module a definition is read in: its place among the modules, and
/// the name of the copy of it that is kept, where it is read as one.
type Of<'a> = (usize, Option<&'a str>);

/// A module, with what is defined in it.
struct Module<'s> {
    name: &'s str,
    file: &'s File,
    defs: Vec<&'s Def>,
    imports: Vec<&'s Import>,
}

/// A specification, module by module.
pub(super) struct Scope<'s> {
    modules: Vec<Module<'s>>,
    /// The names of copies that are told apart from their module.
    kept: BTreeSet<String>,
}

impl<'s> Scope<'s> {
    pub fn of(spec: &'s Spec) -> Self {
        let mut modules = Vec::new();
        for file in &spec.files {
            let heads = file.defs.iter().filter(|def| def.kind == Kind::Module);
            for head in heads {
                let inside = |def: &&Def| def.kind != Kind::Module && head.has(def);
                let imports = file.imports.iter();
                modules.push(Module {
                    name: &head.name,
                    file,
                    defs: file.defs.iter().filter(inside).collect(),
                    imports: imports.filter(|one| one.within == head.name).collect(),
                });
            }
        }
        Self {
            modules,
            kept: BTreeSet::new(),
        }
    }

    /// With `names` kept as they are said, but those that are modules:
    /// what a contract says its actors and its boundaries are.
    pub fn keeping<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let names = names.into_iter();
        let copies = names.filter(|name| self.module(name).is_none());
        let copies: Vec<String> = copies.map(str::to_owned).collect();
        self.kept.extend(copies);
        self
    }

    pub fn module(&self, name: &str) -> Option<usize> {
        self.modules.iter().position(|module| module.name == name)
    }

    /// Whether `name` is a module, or what `main` calls one.
    pub fn is_module_in(&self, main: &str, name: &str) -> bool {
        let called = || self.module_in(self.module(main)?, name);
        self.module(name).is_some() || called().is_some()
    }

    /// The module that `named` is in `within`: one it imports by that
    /// name, or the module of that name.
    fn module_in(&self, within: usize, named: &str) -> Option<Of<'_>> {
        let mut imports = self.modules[within].imports.iter().rev();
        let import = imports.find(|one| matches!(&one.named, Named::Of(name) if name == named));
        let module = self.module(import.map_or(named, |one| &one.module))?;
        Some((module, self.kept.get(named).map(String::as_str)))
    }

    /// The module that `named` is in a run of `main`: the module of
    /// that name, or one that `main` imports by it.
    fn module_run(&self, main: Option<usize>, named: &str) -> Option<Of<'_>> {
        let own = self.module(named).map(|module| (module, None));
        own.or_else(|| self.module_in(main?, named))
    }

    /// What a run names the module `of` by.
    fn name_of<'a>(&'a self, of: Of<'a>) -> &'a str {
        of.1.unwrap_or(self.modules[of.0].name)
    }

    fn def(&self, module: usize, name: &str) -> Option<&'s Def> {
        let defs = &self.modules[module].defs;
        defs.iter().copied().find(|def| def.name == name)
    }

    /// The definition `name` as it is said in `within`: its own, or one
    /// of a module it says the names of as its own.
    fn found(&self, within: usize, name: &str) -> Option<(usize, &'s Def)> {
        if let Some(def) = self.def(within, name) {
            return Some((within, def));
        }
        let imports = self.modules[within].imports.iter();
        let opened = imports.filter(|one| one.named == Named::Own);
        let mut opened = opened.filter_map(|one| self.module(&one.module));
        opened.find_map(|module| Some((module, self.def(module, name)?)))
    }

    /// The definition `name` as it is said in `within`, of what `of` calls
    /// a module there: with the module it is written in.
    pub fn said_in(&self, within: usize, of: Option<&str>, name: &str) -> Option<(usize, &'s Def)> {
        let module = match of {
            Some(of) => self.module_in(within, of)?.0,
            None => within,
        };
        self.found(module, name)
    }

    /// The file the module at `module` is in.
    pub fn file(&self, module: usize) -> &'s File {
        self.modules[module].file
    }

    /// What the module at `module` imports.
    pub fn imports(&self, module: usize) -> &[&'s Import] {
        &self.modules[module].imports
    }

    /// Whether `name`, a module or what `main` calls one, has a variable.
    pub fn keeps_state_in(&self, main: &str, name: &str) -> bool {
        let of = self.module_run(self.module(main), name);
        of.is_some_and(|(module, _)| self.keeps_state(module))
    }

    /// Whether the module at `module` has a variable.
    pub fn keeps_state(&self, module: usize) -> bool {
        (self.modules[module].defs.iter()).any(|def| def.kind == Kind::Var)
    }

    /// The modules that keep a state in a run of one of `runs`, each once
    /// as the module that imports it calls it, with its own name: not
    /// those that are run themselves.
    pub fn keepers(&self, runs: &[&str]) -> BTreeSet<(&str, &str)> {
        let mut keepers = BTreeSet::new();
        let mut left: Vec<usize> = runs.iter().filter_map(|run| self.module(run)).collect();
        let mut seen: BTreeSet<usize> = left.iter().copied().collect();
        while let Some(module) = left.pop() {
            for import in self.imports(module) {
                let Some(of) = self.module(&import.module) else {
                    continue;
                };
                if self.keeps_state(of) && !runs.contains(&import.module.as_str()) {
                    let own = import.module.as_str();
                    let called = match &import.named {
                        Named::Of(name) => name.as_str(),
                        Named::Own => own,
                    };
                    keepers.insert((called, own));
                }
                if seen.insert(of) {
                    left.push(of);
                }
            }
        }
        keepers
    }

    /// [`Self::found`] in a module read as `within`: what is its own is
    /// of the same copy.
    fn found_in<'a>(&self, within: Of<'a>, name: &str) -> Option<(Of<'a>, &'s Def)> {
        let (module, def) = self.found(within.0, name)?;
        Some(((module, within.1.filter(|_| module == within.0)), def))
    }

    fn read(&self, module: usize, def: &Def) -> Reading<'s> {
        Reading::of(self.file(module), def)
    }

    fn says(&self, module: usize, def: &Def) -> Option<String> {
        self.file(module).above(def)
    }

    /// The variable `said`, as `Oes::slips`, or `slips` of the module
    /// `own` or else of `main`: its module and its definition.
    fn variable(&self, said: &str, own: Option<&str>, main: &str) -> Option<(Of<'_>, &'s Def)> {
        let (module, name) = match said.rsplit_once("::") {
            Some((module, name)) => (Some(module), name),
            None => (own, said),
        };
        let main = self.module(main);
        let named = |module: &str| self.module_run(main, module);
        // A part whose module is not there is told of as that: its
        // states are looked for in the module that is run.
        let module = match said.rsplit_once("::") {
            Some(_) => named(module?)?,
            None => (module.and_then(named)).or(main.map(|main| (main, None)))?,
        };
        self.found_in(module, name)
    }

    /// The definition `def` of `module` as a run of `main` names it: by
    /// its module's own name, or the name its copy is kept by, but for
    /// one of the module that is run.
    fn named(&self, module: Of<'_>, def: &Def, main: &str) -> String {
        self.named_as(module, &def.name, main)
    }

    fn named_as(&self, module: Of<'_>, name: &str, main: &str) -> String {
        let of = self.name_of(module);
        if of == main {
            name.to_owned()
        } else {
            format!("{of}::{name}")
        }
    }

    /// The variable or the `val` that `said` names, as a run of `main`
    /// names it, where the specification has it.
    pub fn canonical(&self, said: &str, own: Option<&str>, main: &str) -> Option<String> {
        let (module, def) = self.variable(said, own, main)?;
        Some(self.named(module, def, main))
    }

    /// The type of the variable `def` of `module`.
    fn ty(&self, module: usize, def: &Def) -> Type {
        let file = self.file(module);
        body(file.node(def)).map_or(Type::Unknown, |said| Type::of(said, &file.syntax))
    }

    /// The actions of `module`, but the one that begins a run.
    fn actions(&self, module: usize) -> impl Iterator<Item = &'s Def> + '_ {
        let defs = self.modules[module].defs.iter().copied();
        defs.filter(|def| def.kind == Kind::Action && def.name != "init")
    }

    /// The machine that the actions of `module` make of the variable
    /// `var`, which keeps one of the states `of` in `field`: none where
    /// no action names a state it comes to.
    fn fsm(
        &self,
        typed: &Typed<'_>,
        module: usize,
        var: &str,
        (of, field): (&str, Option<&str>),
    ) -> Option<Fsm> {
        let nodes = typed.variants(of)?.to_vec();
        let vars: Vec<&str> = (self.modules[module].defs.iter())
            .filter(|def| def.kind == Kind::Var)
            .map(|def| def.name.as_str())
            .collect();
        // Whether no other variable of the module keeps a state in a
        // field of this name: then a guard on that field is of this one.
        let alone = !vars.iter().any(|other| {
            *other != var
                && self.def(module, other).is_some_and(|def| {
                    machine(typed, &self.ty(module, def), 0)
                        .is_some_and(|(_, other)| other.as_deref() == field)
                })
        });
        let mut edges: Vec<Edge> = Vec::new();
        for action in self.actions(module) {
            let read = self.read(module, action);
            let changes = changes(&read);
            let machine = Machine {
                read: &read,
                var,
                vars: &vars,
                field,
                nodes: &nodes,
                alone,
            };
            let is_given = |at: usize| {
                let mut values = changes.iter().map(|(_, value)| value.byte_range());
                values.any(|value| value.contains(&at))
            };
            let asked = machine.guards(read.node, &|at| !is_given(at));
            let values = changes.iter().filter(|(name, _)| *name == var);
            let targets = values.flat_map(|(_, value)| machine.targets(*value));
            for (within, to) in targets {
                let from = if within.is_empty() { &asked } else { &within };
                let mut push = |from: Option<String>| {
                    let edge = Edge {
                        from,
                        to: to.clone(),
                        op: action.name.clone(),
                        says: self.says(module, action),
                        fault: None,
                    };
                    if !edges.contains(&edge) {
                        edges.push(edge);
                    }
                };
                if from.is_empty() {
                    push(None);
                }
                for from in from {
                    push(Some(from.clone()));
                }
            }
        }
        if edges.is_empty() {
            return None;
        }
        let leaves = |node: &String| {
            let mut from = edges.iter().filter(|edge| edge.from.as_ref() == Some(node));
            from.any(|edge| edge.to != *node)
        };
        let reached = |node: &String| edges.iter().any(|edge| edge.to == *node);
        Some(Fsm {
            of: of.to_owned(),
            field: field.map(str::to_owned),
            terminal: (nodes.iter())
                .filter(|node| reached(node) && !leaves(node))
                .cloned()
                .collect(),
            nodes,
            edges,
        })
    }

    /// The actions of `module` that change the variable `var`, which is
    /// drawn as `kind`, each with what it does to it.
    fn mutations(&self, module: usize, var: &str, kind: Card) -> Vec<Mutation> {
        let mut all = Vec::new();
        for action in self.actions(module) {
            let read = self.read(module, action);
            let changes = changes(&read).into_iter().filter(|(name, _)| *name == var);
            let words = changes.flat_map(|(_, value)| read.syntax.words(value.byte_range()));
            let value: Vec<&str> = words.map(|word| word.text).collect();
            if value.is_empty() {
                continue;
            }
            let has = |text: &str| value.contains(&text);
            let tag = match kind {
                Card::Set if value == ["Set", "(", ")"] => "clear",
                Card::Set => match (has("union"), has("exclude") || has("filter")) {
                    (true, true) => "change",
                    (true, false) => "add",
                    (false, true) => "remove",
                    (false, false) => "set",
                },
                Card::Counter if has("+") => "inc",
                Card::Counter if has("-") => "dec",
                Card::Flag if value == ["true"] => "on",
                Card::Flag if value == ["false"] => "off",
                Card::Flag if has("not") => "toggle",
                _ => "set",
            };
            all.push(Mutation {
                op: action.name.clone(),
                tag,
                says: self.says(module, action),
                fault: None,
            });
        }
        all
    }

    /// What the name at `at` of `read`, which is of `module`, is the
    /// definition of: one of the module named before it, or one the
    /// module says as its own. A module's name, and a field of a record,
    /// are none.
    fn named_at<'a>(
        &'a self,
        module: Of<'a>,
        read: &Reading<'s>,
        at: usize,
    ) -> Option<(Of<'a>, &'s Def)> {
        let word = &read.words[at];
        let next = read.words.get(at + 1).map(|next| next.text);
        if word.is != Is::Name || next == Some("::") {
            return None;
        }
        let before = |back: usize| at.checked_sub(back).map(|at| read.words[at].text);
        match (before(1), before(2)) {
            (Some("::"), Some(of)) => {
                let of = self.module_in(module.0, of)?;
                Some((of, self.def(of.0, word.text)?))
            }
            (Some("."), _) if next != Some("(") => None,
            _ => self.found_in(module, word.text),
        }
    }

    /// Whether the action `def` of `module` does more than leave every
    /// variable as it is: it gives one a new value, asks for something,
    /// or calls an action that does.
    fn acts(&self, module: usize, def: &'s Def, seen: &mut BTreeSet<(usize, &'s str)>) -> bool {
        if def.name == "unchanged" || !seen.insert((module, def.name.as_str())) {
            return false;
        }
        let read = self.read(module, def);
        let mut left = Vec::from_iter(body(read.node));
        while let Some(node) = left.pop() {
            let is_name = ["name_reference", "namespace_access_expression"].contains(&node.kind());
            let named =
                is_name.then(|| self.named_at((module, None), &read, read.span(node).1 - 1));
            match (node.kind(), named.flatten()) {
                ("all_expression" | "block_expression", _) => left.extend(parts(node)),
                (_, Some((of, called)))
                    if called.kind == Kind::Action && !self.acts(of.0, called, seen) => {}
                _ if read.syntax.stays(node) => {}
                _ => return true,
            }
        }
        false
    }

    /// The actions of other modules that the action `def` of `module`
    /// calls by their module, as `Oes::startPrint`, itself or through
    /// the actions of its own module it calls, each once and by its
    /// module's own name, or the name its copy is kept by, but those
    /// that leave everything as it is. One that only chooses among
    /// others calls none itself.
    fn calls(&self, module: usize, def: &'s Def) -> Vec<String> {
        let mut calls = Vec::new();
        let mut seen = BTreeSet::new();
        let mut left = vec![def];
        while let Some(def) = left.pop() {
            let read = self.read(module, def);
            let chooses = body(read.node).is_some_and(|body| body.kind() == "any_expression");
            if chooses || !seen.insert(def.name.as_str()) {
                continue;
            }
            // What it calls of its own module is read after it, in the
            // order it is called.
            let mut own = Vec::new();
            for at in read.body..read.words.len() {
                let Some((of, called)) = self.named_at((module, None), &read, at) else {
                    continue;
                };
                if called.kind != Kind::Action {
                    continue;
                }
                if of.0 == module {
                    own.push(called);
                    continue;
                }
                let called_as = format!("{}::{}", self.name_of(of), called.name);
                if !calls.contains(&called_as) && self.acts(of.0, called, &mut BTreeSet::new()) {
                    calls.push(called_as);
                }
            }
            left.extend(own.into_iter().rev());
        }
        calls
    }

    /// [`Self::calls`] of each action of the module `name`.
    fn calls_in(&self, name: &str) -> BTreeMap<String, Vec<String>> {
        let Some(module) = self.module(name) else {
            return BTreeMap::new();
        };
        let actions = self.actions(module);
        let calls = actions.map(|action| (action.name.clone(), self.calls(module, action)));
        calls.filter(|(_, calls)| !calls.is_empty()).collect()
    }

    /// The cards of the states that `said` names, and what its actions
    /// call.
    pub fn cards(&self, said: &Said, typed: &Typed<'_>) -> Cards {
        let mut cards = Cards {
            action_calls: self.calls_in(&said.main),
            ..Cards::default()
        };
        for scene in &said.scenes {
            let mut calls = self.calls_in(&scene.module);
            calls.retain(|action, calls| cards.action_calls.get(action) != Some(calls));
            if !calls.is_empty() {
                cards.scene_calls.insert(scene.module.clone(), calls);
            }
        }
        let actors = said.actors.iter().map(|actor| {
            let role = (actor.role != Stands::Person).then_some(());
            (&actor.id, role.and(actor.module.as_deref()), &actor.states)
        });
        let boundaries = said
            .boundaries
            .iter()
            .map(|boundary| (&boundary.id, boundary.module.as_deref(), &boundary.states));
        for (part, own, states) in actors.chain(boundaries) {
            for state in states {
                match self.card(said, typed, part, own, state) {
                    Some(card) => cards.states.push(card),
                    None => cards.missing.push((part.clone(), state.var().to_owned())),
                }
            }
        }
        let faults = Faults::of(said, &cards);
        for card in &mut cards.states {
            let module = card.module.clone().unwrap_or_default();
            let edges = card.fsm.iter_mut().flat_map(|fsm| &mut fsm.edges);
            for edge in edges {
                edge.fault = faults.fault_of(&module, &edge.op);
            }
            for mutation in &mut card.mutations {
                mutation.fault = faults.fault_of(&module, &mutation.op);
            }
        }
        cards
    }

    fn card(
        &self,
        said: &Said,
        typed: &Typed<'_>,
        part: &str,
        own: Option<&str>,
        state: &StateDecl,
    ) -> Option<StateCard> {
        let (of, def) = self.variable(state.var(), own, &said.main)?;
        let module = of.0;
        if def.kind != Kind::Var {
            return None;
        }
        let ty = typed.plain(&self.ty(module, def));
        let fsm = machine(typed, &ty, 0)
            .and_then(|(of, field)| self.fsm(typed, module, &def.name, (&of, field.as_deref())));
        let is = |ty: &Type, name: &str| typed.plain(ty) == Type::Named(name.to_owned());
        let kind = match &ty {
            _ if fsm.is_some() => Card::Fsm,
            Type::Set(_) => Card::Set,
            Type::Map(_, to) if is(to, "int") => Card::Counter,
            ty if is(ty, "int") => Card::Counter,
            ty if is(ty, "bool") => Card::Flag,
            _ => Card::Value,
        };
        let whole = state.said();
        Some(StateCard {
            part: part.to_owned(),
            var: self.named(of, def, &said.main),
            name: def.name.clone(),
            module: Some(self.name_of(of).to_owned()),
            typed: Some(def.typed().to_owned()),
            kind,
            role: whole.and_then(|said| said.kind),
            badge: whole.and_then(|said| said.badge.clone()),
            says: (whole.and_then(|said| said.says.clone())).or_else(|| self.says(module, def)),
            note: whole.and_then(|said| said.note.clone()),
            mutations: if fsm.is_some() {
                Vec::new()
            } else {
                self.mutations(module, &def.name, kind)
            },
            fsm,
        })
    }

    /// All that the definition `def` of `module` is made of, through
    /// every definition it names, each by its module.
    fn made_of<'a>(&'a self, module: Of<'a>, def: &'s Def) -> BTreeSet<(Of<'a>, &'s str)> {
        let mut all = BTreeSet::new();
        let mut left = vec![(module, def)];
        while let Some((module, def)) = left.pop() {
            if !all.insert((module, def.name.as_str())) {
                continue;
            }
            let read = self.read(module.0, def);
            let names = read.body..read.words.len();
            left.extend(names.filter_map(|at| self.named_at(module, &read, at)));
        }
        all
    }

    /// The actors and the boundaries of `said` that the `val` named
    /// `val` reads, by id, the actors first: an actor a definition of
    /// whose module it names, or what is seen of which it names, and a
    /// boundary whose own module it names, or both ends of which it
    /// reads.
    pub fn reads_parts(&self, said: &Said, val: &str) -> Vec<String> {
        let Some(main) = self.module(&said.main) else {
            return Vec::new();
        };
        let Some((module, def)) = self.found_in((main, None), val) else {
            return Vec::new();
        };
        let made_of = self.made_of(module, def);
        let of_module = |name: Option<&str>| {
            let module = name.and_then(|name| self.module_run(Some(main), name));
            module.is_some_and(|module| made_of.iter().any(|(of, _)| *of == module))
        };
        let names = |var: &str, own: Option<&str>| {
            let found = self.variable(var, own, &said.main);
            found.is_some_and(|(module, def)| made_of.contains(&(module, def.name.as_str())))
        };
        let mut read: Vec<&str> = Vec::new();
        for actor in &said.actors {
            let own = actor.module.as_deref();
            let seen = actor
                .observes
                .iter()
                .filter_map(|seen| seen.variable.as_deref());
            let states = actor.states.iter().map(StateDecl::var);
            let person = actor.role == Stands::Person;
            if !person && of_module(own) || seen.chain(states).any(|var| names(var, own)) {
                read.push(&actor.id);
            }
        }
        for boundary in &said.boundaries {
            let own = boundary.module.as_deref();
            let mut states = boundary.states.iter().map(StateDecl::var);
            let ends =
                read.contains(&boundary.from.as_str()) && read.contains(&boundary.to.as_str());
            if ends || of_module(own) || states.any(|var| names(var, own)) {
                read.push(&boundary.id);
            }
        }
        read.into_iter().map(str::to_owned).collect()
    }

    /// What the property `val` of `said` is made of, through every
    /// definition it names, each once: what is promised, the definitions
    /// of a module that is neither run nor an actor or a boundary, those
    /// the property names itself first; then what the promise is said
    /// of; then the actions taken to go on happening, which are not
    /// looked into. With them, what each promise is given for each name
    /// it is said of, where the property or what the promise is said of
    /// calls it, the promises in the order they are first called: a
    /// promise that another calls is given nothing.
    pub fn property_made_of(
        &self,
        said: &Said,
        val: &str,
    ) -> (Vec<PropertyTerm>, Vec<PropertyBinding>) {
        let Some(main) = self.module(&said.main) else {
            return Default::default();
        };
        let Some(root) = self.found_in((main, None), val) else {
            return Default::default();
        };
        let run = said.scenes.iter().map(|scene| scene.module.as_str());
        let actors = said.actors.iter().filter_map(|one| one.module.as_deref());
        let boundaries = (said.boundaries.iter()).filter_map(|one| one.module.as_deref());
        let wired: BTreeSet<usize> = (run.chain(actors).chain(boundaries))
            .filter_map(|name| Some(self.module_run(Some(main), name)?.0))
            .chain([main])
            .collect();
        let mut seen = BTreeSet::from([(root.0, root.1.name.as_str())]);
        let mut terms = Vec::new();
        let mut called = Vec::new();
        let mut left = std::collections::VecDeque::from([(root.0, root.1, false)]);
        while let Some((module, def, promised)) = left.pop_front() {
            let read = self.read(module.0, def);
            let given: Vec<&str> = read.params().collect();
            // What is called, by the place of its name.
            let calls = within(read.node).filter_map(|call| {
                let named = match call.kind() {
                    "call_expression" => last(call.child_by_field_name("function")?),
                    "ufcs_call_expression" => call.child_by_field_name("method")?,
                    _ => return None,
                };
                Some((read.span(named).0, each(call, "argument")))
            });
            let calls: BTreeMap<usize, Vec<Node<'_>>> = calls.collect();
            let mut at = read.body;
            while at < read.words.len() {
                let fair = ["weakFair", "strongFair"].contains(&read.words[at].text);
                let args = calls.get(&at).filter(|args| fair && !args.is_empty());
                // Of what is taken to go on happening, the action, and
                // not the variables it is said over.
                let (places, next) = args.map_or((at..at + 1, at + 1), |args| {
                    let (from, to) = read.span(args[0]);
                    (from..to, read.span(args[args.len() - 1]).1)
                });
                for at in places {
                    let Some((of, named)) = self.named_at(module, &read, at) else {
                        continue;
                    };
                    let role = match named.kind {
                        Kind::Action if args.is_some() => TermRole::Fairness,
                        Kind::Def if !wired.contains(&of.0) => TermRole::Contract,
                        Kind::Def | Kind::Val => TermRole::Binding,
                        _ => continue,
                    };
                    if of == module && given.contains(&named.name.as_str()) {
                        continue;
                    }
                    let promises = role == TermRole::Contract && !promised;
                    if let Some(args) = calls.get(&at).filter(|_| promises) {
                        let args = args.iter().map(|arg| {
                            let (from, to) = read.span(*arg);
                            let said = (from..to).filter_map(|at| self.named_at(module, &read, at));
                            let said =
                                said.filter(|(_, def)| matches!(def.kind, Kind::Def | Kind::Val));
                            (read.text(from, to), said.collect())
                        });
                        called.push(Called {
                            of: (of, named),
                            given: args.collect(),
                        });
                    }
                    if !seen.insert((of, named.name.as_str())) {
                        continue;
                    }
                    terms.push(self.term(role, of, named, &said.main));
                    if role != TermRole::Fairness {
                        left.push_back((of, named, role == TermRole::Contract));
                    }
                }
                at = next;
            }
        }
        terms.sort_by_key(|term| term.role);
        let bindings = self.bindings(&called, &terms, &said.main);
        (terms, bindings)
    }

    /// What the promises `called` are given, one for each name of each
    /// promise that is given anything, of a property made of `terms`.
    fn bindings(
        &self,
        called: &[Called<'_, 's>],
        terms: &[PropertyTerm],
        main: &str,
    ) -> Vec<PropertyBinding> {
        let mut promises: Vec<((Of<'_>, &str), Vec<PropertyBinding>)> = Vec::new();
        for call in called {
            let (module, def) = call.of;
            let key = (module, def.name.as_str());
            let known = promises.iter().position(|(of, _)| *of == key);
            let place = known.unwrap_or_else(|| {
                let of = self.named(module, def, main);
                let read = self.read(module.0, def);
                let empty = read.params().map(|param| PropertyBinding {
                    param: param.to_owned(),
                    of: of.clone(),
                    args: Vec::new(),
                    uses: Vec::new(),
                });
                promises.push((key, empty.collect()));
                promises.len() - 1
            });
            for (binding, (text, names)) in promises[place].1.iter_mut().zip(&call.given) {
                if !binding.args.contains(text) {
                    binding.args.push(text.clone());
                }
                for (of, named) in names {
                    let made_of: BTreeSet<String> = (self.made_of(*of, named).into_iter())
                        .map(|(module, name)| self.named_as(module, name, main))
                        .collect();
                    let itself = self.named(*of, named, main);
                    let names = terms.iter().map(|term| &term.name);
                    let mut used: Vec<&String> =
                        names.filter(|name| made_of.contains(*name)).collect();
                    used.sort_by_key(|name| **name != itself);
                    for name in used {
                        if !binding.uses.contains(name) {
                            binding.uses.push(name.clone());
                        }
                    }
                }
            }
        }
        let all = promises.into_iter().flat_map(|(_, bindings)| bindings);
        all.filter(|binding| !binding.args.is_empty()).collect()
    }

    fn term(&self, role: TermRole, module: Of<'_>, def: &Def, main: &str) -> PropertyTerm {
        let file = self.file(module.0);
        let head = file.head(def).trim();
        let head = head.strip_suffix('=').unwrap_or(head);
        PropertyTerm {
            role,
            name: self.named(module, def, main),
            module: self.name_of(module).to_owned(),
            head: head.split_whitespace().collect::<Vec<_>>().join(" "),
            body: outdented(file.body(def)),
            says: file.above(def),
            file: file.name.clone(),
            line: def.from,
        }
    }

    /// Those of `named` that are computed in a run of `main` and are no
    /// variable, each once, as such a run names it: what a search is to
    /// tell the value of beside the variables.
    pub fn computed<'n>(&self, main: &str, named: impl Iterator<Item = &'n str>) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for said in named {
            let Some((module, def)) = self.variable(said, None, main) else {
                continue;
            };
            let name = self.named(module, def, main);
            if def.kind == Kind::Val && !all.contains(&name) {
                all.push(name);
            }
        }
        all
    }
}

/// The faults of a model, each with the actions a step of which is it.
struct Faults<'s> {
    /// Each fault's key, and the actions the contract says are it.
    said: Vec<(&'s str, &'s [String])>,
    said_of: &'s Said,
    /// Every action of a module that is run, with what it calls.
    calls: Vec<(String, Vec<String>)>,
}

impl<'s> Faults<'s> {
    fn of(said: &'s Said, cards: &Cards) -> Self {
        let of_boundaries = said.boundaries.iter().flat_map(|one| &one.faults);
        let of_actors = said.actors.iter().flat_map(|one| &one.faults);
        let scenes = cards.scene_calls.values().flatten();
        let calls = cards.action_calls.iter().chain(scenes);
        Self {
            said: (of_boundaries.chain(of_actors))
                .map(|fault| (fault.key(), fault.actions.as_slice()))
                .collect(),
            said_of: said,
            calls: calls
                .map(|(action, calls)| (action.clone(), calls.clone()))
                .collect(),
        }
    }

    /// The fault that the action `name` is said to be.
    fn named(&self, name: &str) -> Option<String> {
        let listed = self
            .said
            .iter()
            .find(|(_, actions)| actions.iter().any(|one| one == name));
        if let Some((key, _)) = listed {
            return Some((*key).to_owned());
        }
        let said = self.said_of.actions.get(name)?;
        let as_fault = (said.role == Some(Moves::Fault)).then(|| name.to_owned());
        said.fault.clone().or(as_fault)
    }

    /// The fault that the action `op` of `module` is: one that names
    /// it, or the one that every action that calls it is.
    fn fault_of(&self, module: &str, op: &str) -> Option<String> {
        let whole = format!("{module}::{op}");
        if let Some(key) = self.named(&whole) {
            return Some(key);
        }
        let callers = self
            .calls
            .iter()
            .filter(|(_, calls)| calls.contains(&whole));
        let mut faults = callers.map(|(action, _)| self.named(action));
        let first = faults.next()??;
        faults.all(|fault| fault.is_some()).then_some(first)
    }
}

/// The type of states that `ty` keeps one of, with the field of its
/// records that holds it.
fn machine(typed: &Typed<'_>, ty: &Type, deep: usize) -> Option<(String, Option<String>)> {
    let states = |ty: Type| match ty {
        Type::Named(name) if typed.variants(&name).is_some() => Some(name),
        _ => None,
    };
    match typed.plain(ty) {
        Type::Map(_, of) | Type::Set(of) | Type::List(of) if deep < DEEP => {
            machine(typed, &of, deep + 1)
        }
        Type::Named(name) if typed.is_record(&name) => {
            let mut fields = typed.fields(&name);
            fields
                .find_map(|(field, _, is)| Some((states(typed.plain(is))?, Some(field.to_owned()))))
        }
        ty => Some((states(ty)?, None)),
    }
}

/// The variables that the action `read` gives a new value, each with that
/// value.
fn changes<'s>(read: &Reading<'s>) -> Vec<(&'s str, Node<'s>)> {
    let body = body(read.node).into_iter();
    body.flat_map(|body| read.syntax.changes(body)).collect()
}

/// What reads the states of one variable of one action.
struct Machine<'r, 's> {
    read: &'r Reading<'s>,
    var: &'r str,
    /// The variables of the module.
    vars: &'r [&'s str],
    field: Option<&'r str>,
    nodes: &'r [String],
    alone: bool,
}

impl<'s> Machine<'_, 's> {
    /// The first word of `node`.
    fn first(&self, node: Node<'_>) -> &'s str {
        let word = self.read.words.get(self.read.span(node).0);
        word.map_or("", |word| word.text)
    }

    /// Whether what `name` begins is of this variable: itself, a `val` of
    /// the action that is made from it, or, where no other variable has
    /// such a state, anything that is no variable.
    fn ours(&self, mut name: &'s str) -> bool {
        for _ in 0..DEEP {
            if name == self.var {
                return true;
            }
            if self.vars.contains(&name) {
                return false;
            }
            let mut bound = within(self.read.node).filter(|node| {
                ["value_definition", "nondet_binding"].contains(&node.kind())
                    && (node.child_by_field_name("name"))
                        .is_some_and(|named| self.read.text_of(named) == name)
            });
            match bound.next().and_then(body) {
                Some(value) => name = self.first(value),
                None => break,
            }
        }
        self.alone
    }

    /// The states that what is compared in `node`, where `counts` says so
    /// of its place in the text, asks this variable to be in:
    /// `cur.state == Queued`, and every other state of
    /// `cur.state != Queued`.
    fn guards(&self, node: Node<'s>, counts: &dyn Fn(usize) -> bool) -> Vec<String> {
        let mut asked: Vec<String> = Vec::new();
        for one in within(node).filter(|one| one.kind() == "binary_expression") {
            let of = |field: &str| one.child_by_field_name(field);
            let (Some(left), Some(mark), Some(right)) = (of("left"), of("operator"), of("right"))
            else {
                continue;
            };
            let same = mark.kind() == "==";
            let node = self.first(right);
            let subject = match self.field {
                Some(field) => (left.child_by_field_name("field"))
                    .filter(|named| self.read.text_of(*named) == field)
                    .and_then(|_| root(left)),
                None => Some(left).filter(|left| self.read.text_of(*left) == self.var),
            };
            if !same && mark.kind() != "!="
                || !self.nodes.iter().any(|one| one == node)
                || !counts(one.start_byte())
                || !subject.is_some_and(|subject| self.ours(self.read.text_of(subject)))
            {
                continue;
            }
            let nodes = self.nodes.iter();
            let named = nodes.filter(|one| (*one == node) == same);
            for one in named {
                if !asked.contains(one) {
                    asked.push(one.clone());
                }
            }
        }
        asked
    }

    /// The states that `value` names for this variable, each with those
    /// the `if`s around it ask for: `state: Printing` in a record, and of
    /// a variable that is the state itself, a state that is not compared
    /// with.
    fn targets(&self, value: Node<'s>) -> Vec<(Vec<String>, String)> {
        let words = &self.read.words;
        let (from, to) = self.read.span(value);
        let targets = (from..to).filter_map(|at| {
            let node = self.nodes.iter().find(|node| *node == words[at].text)?;
            let before = |back: usize| at.checked_sub(back).map_or("", |at| words[at].text);
            let named = match self.field {
                Some(field) => before(1) == ":" && before(2) == field,
                None => !["==", "!=", ".", "::"].contains(&before(1)),
            };
            named.then(|| (self.branch(value, words[at].at), node.clone()))
        });
        targets.collect()
    }

    /// The states that the `if` around what is at `at` of `value` asks
    /// for, where that is in what holds then: the nearest that asks for
    /// one.
    fn branch(&self, value: Node<'s>, at: usize) -> Vec<String> {
        let mut node = self.read.syntax.node(at..at + 1);
        while node != value
            && let Some(around) = node.parent()
        {
            let asks = around.child_by_field_name("condition");
            let asks = asks.filter(|_| around.child_by_field_name("consequence") == Some(node));
            let asked = asks.map(|asks| self.guards(asks, &|_| true));
            if let Some(asked) = asked.filter(|asked| !asked.is_empty()) {
                return asked;
            }
            node = around;
        }
        Vec::new()
    }
}

/// The name that `node` is read of, or is called on: `cur` of
/// `cur.state`, and `slips` of `slips.get(s).state`.
fn root(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() != "name_reference" {
        let mut on = ["object", "receiver", "function"].into_iter();
        node = on.find_map(|field| node.child_by_field_name(field))?;
    }
    Some(node)
}

/// `text` without what is around it, its lines after the first as far
/// in as they are beyond the least of them.
fn outdented(text: &str) -> String {
    let mut lines = text.trim().lines();
    let first = lines.next().unwrap_or_default();
    let depth = |line: &str| line.len() - line.trim_start().len();
    let rest = lines.clone().filter(|line| !line.trim().is_empty());
    let least = rest.map(depth).min().unwrap_or(0);
    let rest = lines.map(|line| line.get(least.min(depth(line))..).unwrap_or_default());
    std::iter::once(first)
        .chain(rest)
        .collect::<Vec<_>>()
        .join("\n")
}
