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

use super::quint::{Def, Is, Kind, Spec, Word, words};
use super::said::{Kept, Moves, Said, Stands, StateDecl};
use super::typed::Declared;

/// How far a type that names another, and a `val` that names another,
/// are followed.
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
    file: usize,
    defs: Vec<&'s Def>,
    /// The module that each name it may say something is of stands for.
    aliases: BTreeMap<String, String>,
    /// The modules whose names it says as its own (`import m.*`).
    opened: Vec<String>,
}

/// A type, as far as it tells what a card is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ty {
    Set(Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>),
    Int,
    Bool,
    Enum(String),
    Record(String),
    Other,
}

/// A specification, module by module.
pub(super) struct Scope<'s> {
    spec: &'s Spec,
    types: &'s [Declared],
    modules: Vec<Module<'s>>,
    /// The names of copies that are told apart from their module.
    kept: BTreeSet<String>,
}

/// A definition, word by word, with where its body begins.
struct Read<'s> {
    /// The text the words are of.
    whole: &'s str,
    words: Vec<Word<'s>>,
    body: usize,
}

impl Read<'_> {
    /// The text from the word at `from` up to the word at `to`, with one
    /// space for each run of them.
    fn text(&self, from: usize, to: usize) -> String {
        let last = &self.words[to - 1];
        let text = &self.whole[self.words[from].at..last.at + last.text.len()];
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The names it is said of, in order: `a` and `b` of `def f(a: int, b)`.
    fn params(&self) -> Vec<&str> {
        let head = &self.words[..self.body];
        let Some(open) = head.iter().position(|word| word.text == "(") else {
            return Vec::new();
        };
        let close = closing(head, open).unwrap_or(open);
        let firsts = listed(head, open, close)
            .into_iter()
            .map(|(from, _)| head[from]);
        firsts
            .filter(|word| word.is == Is::Name)
            .map(|word| word.text)
            .collect()
    }
}

/// A variable given a new value: its name, and the words of the value.
struct Assign<'s> {
    var: &'s str,
    from: usize,
    to: usize,
}

impl<'s> Scope<'s> {
    pub fn of(spec: &'s Spec, types: &'s [Declared]) -> Self {
        let mut modules = Vec::new();
        for (place, file) in spec.files.iter().enumerate() {
            let heads = file.defs.iter().filter(|def| def.kind == Kind::Module);
            for head in heads {
                let inside = |def: &&Def| {
                    def.kind != Kind::Module && head.from <= def.from && def.to <= head.to
                };
                let lines = &file.lines[head.from - 1..head.to.min(file.lines.len())];
                let (aliases, opened) = imports(&lines.join("\n"));
                modules.push(Module {
                    name: &head.name,
                    file: place,
                    defs: file.defs.iter().filter(inside).collect(),
                    aliases,
                    opened,
                });
            }
        }
        Self {
            spec,
            types,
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
        let alias = self.modules[within].aliases.get(named);
        let module = self.module(alias.map_or(named, String::as_str))?;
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
        let opened = self.modules[within].opened.iter();
        let mut opened = opened.filter_map(|module| self.module(module));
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

    /// The file the module at `module` is in, by its place.
    pub fn file_of(&self, module: usize) -> usize {
        self.modules[module].file
    }

    /// What `def`, of the module at `module`, is.
    pub fn body(&self, module: usize, def: &Def) -> &'s str {
        self.spec.files[self.modules[module].file].body(def)
    }

    /// Whether the module at `module` has a variable.
    pub fn keeps_state(&self, module: usize) -> bool {
        (self.modules[module].defs.iter()).any(|def| def.kind == Kind::Var)
    }

    /// The lines of the module at `module`.
    pub fn text(&self, module: usize) -> String {
        let of = &self.modules[module];
        let file = &self.spec.files[of.file];
        let mut heads = file.defs.iter();
        let head = heads.find(|def| def.kind == Kind::Module && def.name == of.name);
        head.map_or_else(String::new, |head| {
            file.lines[head.from - 1..head.to.min(file.lines.len())].join("\n")
        })
    }

    /// [`Self::found`] in a module read as `within`: what is its own is
    /// of the same copy.
    fn found_in<'a>(&self, within: Of<'a>, name: &str) -> Option<(Of<'a>, &'s Def)> {
        let (module, def) = self.found(within.0, name)?;
        Some(((module, within.1.filter(|_| module == within.0)), def))
    }

    fn read(&self, module: usize, def: &Def) -> Read<'s> {
        let (whole, body) = self.spec.files[self.modules[module].file].whole(def);
        let words = words(whole);
        let body = words.iter().position(|word| word.at >= body);
        Read {
            whole,
            body: body.unwrap_or(words.len()),
            words,
        }
    }

    fn says(&self, module: usize, def: &Def) -> Option<String> {
        self.spec.files[self.modules[module].file].above(def)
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

    /// The type that `name` is declared as, with the text it is another
    /// name of, when it is neither records nor one of several.
    fn declared(&self, name: &str) -> Option<(&'s Declared, Option<String>)> {
        let declared = self.types.iter().find(|one| one.name == name)?;
        let other = (declared.kind == "other").then(|| {
            let file = &self.spec.files[declared.file];
            let def = file.defs.iter().find(|def| {
                def.kind == Kind::Type && def.name == name && def.from == declared.from
            })?;
            Some(file.body(def).trim().to_owned())
        });
        Some((declared, other.flatten()))
    }

    fn ty(&self, text: &str, deep: usize) -> Ty {
        let text = text.trim();
        if deep > DEEP {
            return Ty::Other;
        }
        if let Some((_, to)) = arrow(text) {
            return Ty::Map(Box::new(self.ty(to, deep + 1)));
        }
        let of = |open: &str| {
            let inner = text.strip_prefix(open)?.strip_suffix(']')?;
            Some(Box::new(self.ty(inner, deep + 1)))
        };
        if let Some(of) = of("Set[") {
            return Ty::Set(of);
        }
        if let Some(of) = of("List[") {
            return Ty::List(of);
        }
        if let Some(inner) = text
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return self.ty(inner, deep + 1);
        }
        match text {
            "int" => Ty::Int,
            "bool" => Ty::Bool,
            name => match self.declared(name) {
                Some((declared, _)) if declared.kind == "enum" => Ty::Enum(name.to_owned()),
                Some((declared, _)) if declared.kind == "record" => Ty::Record(name.to_owned()),
                Some((_, Some(other))) => self.ty(&other, deep + 1),
                _ => Ty::Other,
            },
        }
    }

    /// The type of states that `ty` keeps one of, with the field of its
    /// records that holds it.
    fn machine(&self, ty: &Ty) -> Option<(String, Option<String>)> {
        match ty {
            Ty::Enum(name) => Some((name.clone(), None)),
            Ty::Record(name) => {
                let (declared, _) = self.declared(name)?;
                declared
                    .fields
                    .iter()
                    .find_map(|field| match self.ty(&field.is, 0) {
                        Ty::Enum(of) => Some((of, Some(field.name.clone()))),
                        _ => None,
                    })
            }
            Ty::Map(of) | Ty::Set(of) | Ty::List(of) => self.machine(of),
            _ => None,
        }
    }

    /// The actions of `module`, but the one that begins a run.
    fn actions(&self, module: usize) -> impl Iterator<Item = &'s Def> + '_ {
        let defs = self.modules[module].defs.iter().copied();
        defs.filter(|def| def.kind == Kind::Action && def.name != "init")
    }

    /// The machine that the actions of `module` make of the variable
    /// `var`, which keeps one of the states `of` in `field`: none where
    /// no action names a state it comes to.
    fn fsm(&self, module: usize, var: &str, of: &str, field: Option<&str>) -> Option<Fsm> {
        let nodes = self.declared(of)?.0.variants.clone();
        let vars: Vec<&str> = (self.modules[module].defs.iter())
            .filter(|def| def.kind == Kind::Var)
            .map(|def| def.name.as_str())
            .collect();
        // Whether no other variable of the module keeps a state in a
        // field of this name: then a guard on that field is of this one.
        let alone = !vars.iter().any(|other| {
            *other != var
                && self.def(module, other).is_some_and(|def| {
                    let ty = self.ty(type_of(def), 0);
                    self.machine(&ty)
                        .is_some_and(|(_, other)| other.as_deref() == field)
                })
        });
        let mut edges: Vec<Edge> = Vec::new();
        for action in self.actions(module) {
            let read = self.read(module, action);
            let assigns = assigns(&read);
            let Some(assign) = assigns.iter().find(|assign| assign.var == var) else {
                continue;
            };
            let machine = Machine {
                read: &read,
                var,
                vars: &vars,
                field,
                nodes: &nodes,
                alone,
            };
            let outside = |at: usize| !assigns.iter().any(|one| one.from <= at && at < one.to);
            let asked = machine.guards(read.body, read.words.len(), &outside);
            for (at, to) in machine.targets(assign) {
                let within = machine.branch(assign, at);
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
            let assigns = assigns(&read);
            let Some(assign) = assigns.iter().find(|assign| assign.var == var) else {
                continue;
            };
            let value: Vec<&str> = (read.words[assign.from..assign.to].iter())
                .map(|word| word.text)
                .collect();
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
        read: &Read<'s>,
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
        let text = |at: usize| read.words.get(at).map_or("", |word| word.text);
        let mut at = read.body;
        while at < read.words.len() {
            let stays = text(at + 1) == "'" && text(at + 2) == "=" && text(at + 3) == text(at);
            let called = (self.named_at((module, None), &read, at))
                .filter(|(_, called)| called.kind == Kind::Action);
            at += match (text(at), called) {
                ("all" | "{" | "}" | ",", _) => 1,
                (_, _) if stays => 4,
                (_, _) if text(at + 1) == "::" => 2,
                (_, Some((of, called))) if !self.acts(of.0, called, seen) => 1,
                _ => return true,
            };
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
            let chooses = read
                .words
                .get(read.body)
                .is_some_and(|word| word.text == "any");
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
    pub fn cards(&self, said: &Said) -> Cards {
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
                match self.card(said, part, own, state) {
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
        part: &str,
        own: Option<&str>,
        state: &StateDecl,
    ) -> Option<StateCard> {
        let (of, def) = self.variable(state.var(), own, &said.main)?;
        let module = of.0;
        if def.kind != Kind::Var {
            return None;
        }
        let typed = type_of(def);
        let ty = self.ty(typed, 0);
        let machine = self.machine(&ty);
        let fsm =
            machine.and_then(|(of, field)| self.fsm(module, &def.name, &of, field.as_deref()));
        let kind = match (&fsm, &ty) {
            (Some(_), _) => Card::Fsm,
            (None, Ty::Set(_)) => Card::Set,
            (None, Ty::Int) => Card::Counter,
            (None, Ty::Map(to)) if **to == Ty::Int => Card::Counter,
            (None, Ty::Bool) => Card::Flag,
            (None, _) => Card::Value,
        };
        let whole = state.said();
        Some(StateCard {
            part: part.to_owned(),
            var: self.named(of, def, &said.main),
            name: def.name.clone(),
            module: Some(self.name_of(of).to_owned()),
            typed: Some(typed.to_owned()),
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
            let text = |at: usize| read.words.get(at).map_or("", |word| word.text);
            let given: Vec<&str> = (1..read.body)
                .filter(|&at| text(at + 1) == ":" && read.words[at].is == Is::Name)
                .map(text)
                .collect();
            let mut at = read.body;
            while at < read.words.len() {
                let fair = ["weakFair", "strongFair"].contains(&text(at)) && text(at + 1) == "(";
                let close = fair.then(|| closing(&read.words, at + 1)).flatten();
                // Of what is taken to go on happening, the action, and
                // not the variables it is said over.
                let until = close.map_or(at + 1, |close| {
                    let comma = (at + 2..close).find(|&at| text(at) == ",");
                    comma.unwrap_or(close)
                });
                for at in at..until {
                    let Some((of, named)) = self.named_at(module, &read, at) else {
                        continue;
                    };
                    let role = match named.kind {
                        Kind::Action if close.is_some() => TermRole::Fairness,
                        Kind::Def if !wired.contains(&of.0) => TermRole::Contract,
                        Kind::Def | Kind::Val => TermRole::Binding,
                        _ => continue,
                    };
                    if of == module && given.contains(&named.name.as_str()) {
                        continue;
                    }
                    let calls = role == TermRole::Contract && !promised && text(at + 1) == "(";
                    if let Some(end) = calls.then(|| closing(&read.words, at + 1)).flatten() {
                        let args = listed(&read.words, at + 1, end).into_iter();
                        let args = args.map(|(from, to)| {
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
                at = close.map_or(until, |close| close + 1);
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
                let empty = read.params().into_iter().map(|param| PropertyBinding {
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
        let file = &self.spec.files[self.modules[module.0].file];
        let (whole, body) = file.whole(def);
        let head = whole.get(..body).unwrap_or_default().trim();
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

/// What reads the states of one variable of one action.
struct Machine<'r, 's> {
    read: &'r Read<'s>,
    var: &'r str,
    /// The variables of the module.
    vars: &'r [&'s str],
    field: Option<&'r str>,
    nodes: &'r [String],
    alone: bool,
}

impl Machine<'_, '_> {
    fn text(&self, at: usize) -> &str {
        self.read.words.get(at).map_or("", |word| word.text)
    }

    fn node(&self, at: usize) -> Option<&String> {
        self.nodes.iter().find(|node| *node == self.text(at))
    }

    /// Whether what the name at `at` begins is of this variable: itself,
    /// a `val` of the action that is made from it, or, where no other
    /// variable has such a state, anything that is no variable.
    fn ours(&self, at: usize) -> bool {
        let mut name = self.text(at);
        for _ in 0..DEEP {
            if name == self.var {
                return true;
            }
            if self.vars.contains(&name) {
                return false;
            }
            let words = &self.read.words;
            let bound = (2..words.len().saturating_sub(1)).find(|&at| {
                words[at].text == "="
                    && words[at - 1].text == name
                    && ["val", "nondet"].contains(&words[at - 2].text)
            });
            match bound {
                Some(equals) => name = self.text(equals + 1),
                None => break,
            }
        }
        self.alone
    }

    /// Where what ends before the `.` at `dot` begins: `cur` of
    /// `cur.state`, and `slips` of `slips.get(s).state`.
    fn root(&self, dot: usize) -> Option<usize> {
        let words = &self.read.words;
        let mut at = dot.checked_sub(1)?;
        loop {
            if words[at].text == ")" {
                let mut depth = 0_usize;
                let open = (0..=at).rev().find(|&back| {
                    match words[back].text {
                        ")" | "]" | "}" => depth += 1,
                        "(" | "[" | "{" => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })?;
                at = open.checked_sub(1)?;
            }
            if words[at].is != Is::Name {
                return None;
            }
            if at >= 2 && words[at - 1].text == "." {
                at -= 2;
            } else {
                return Some(at);
            }
        }
    }

    /// The states that the words `from..to`, where `counts` says so, ask
    /// this variable to be in: `cur.state == Queued`, and every other
    /// state of `cur.state != Queued`.
    fn guards(&self, from: usize, to: usize, counts: &dyn Fn(usize) -> bool) -> Vec<String> {
        let mut asked: Vec<String> = Vec::new();
        for at in from..to.saturating_sub(1) {
            let same = match self.text(at) {
                "==" => true,
                "!=" => false,
                _ => continue,
            };
            let Some(node) = self.node(at + 1) else {
                continue;
            };
            let subject = match self.field {
                Some(field)
                    if at >= 2 && self.text(at - 1) == field && self.text(at - 2) == "." =>
                {
                    self.root(at - 2)
                }
                None if at >= 1 && self.text(at - 1) == self.var => Some(at - 1),
                _ => None,
            };
            if !counts(at) || !subject.is_some_and(|subject| self.ours(subject)) {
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

    /// The states the value of `assign` names for this variable, each
    /// with where: `state: Printing` in a record, and of a variable that
    /// is the state itself, a state that is not compared with.
    fn targets(&self, assign: &Assign<'_>) -> Vec<(usize, String)> {
        let mut targets = Vec::new();
        for at in assign.from..assign.to {
            let Some(node) = self.node(at) else {
                continue;
            };
            let before = |back: usize| at.checked_sub(back).map_or("", |at| self.text(at));
            let named = match self.field {
                Some(field) => before(1) == ":" && before(2) == field,
                None => !["==", "!=", ".", "::"].contains(&before(1)),
            };
            if named {
                targets.push((at, node.clone()));
            }
        }
        targets
    }

    /// The states that the `if` around the word `at` of the value of
    /// `assign` asks for, where the word is in what holds then: the
    /// nearest that asks for one.
    fn branch(&self, assign: &Assign<'_>, at: usize) -> Vec<String> {
        let words = &self.read.words;
        let ifs = (assign.from..at)
            .rev()
            .filter(|&back| words[back].text == "if");
        for start in ifs {
            let Some(close) = closing(words, start + 1) else {
                continue;
            };
            let then_ends = else_of(words, close + 1, assign.to);
            if !(close < at && at < then_ends) {
                continue;
            }
            let asked = self.guards(start + 1, close, &|_| true);
            if !asked.is_empty() {
                return asked;
            }
        }
        Vec::new()
    }
}

/// The word that closes what the word at `open` opens.
fn closing(words: &[Word<'_>], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, word) in words.iter().enumerate().skip(open) {
        match word.text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

/// What is between the word at `open` and the one at `close` that closes
/// it, cut at each `,` that is inside nothing more: each run that has a
/// word, from its first word up to the word after its last.
fn listed(words: &[Word<'_>], open: usize, close: usize) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    let mut depth = 0_usize;
    let mut from = open + 1;
    for (at, word) in words.iter().enumerate().take(close + 1).skip(open + 1) {
        match word.text {
            _ if at == close => {}
            "," if depth == 0 => {}
            "(" | "[" | "{" => {
                depth += 1;
                continue;
            }
            ")" | "]" | "}" => {
                depth = depth.saturating_sub(1);
                continue;
            }
            _ => continue,
        }
        if from < at {
            all.push((from, at));
        }
        from = at + 1;
    }
    all
}

/// Where the `else` is of an `if` whose condition ends before `from`,
/// or `to` with none before it.
fn else_of(words: &[Word<'_>], from: usize, to: usize) -> usize {
    let mut depth = 0_usize;
    let mut ifs = 0_usize;
    for (at, word) in words.iter().enumerate().take(to).skip(from) {
        match word.text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => match depth.checked_sub(1) {
                Some(less) => depth = less,
                None => return at,
            },
            "if" if depth == 0 => ifs += 1,
            "else" if depth == 0 && ifs == 0 => return at,
            "else" if depth == 0 => ifs -= 1,
            _ => {}
        }
    }
    to
}

/// The variables that the action of `read` gives a new value, each with
/// the words of that value: not one that is said to stay as it is.
fn assigns<'s>(read: &Read<'s>) -> Vec<Assign<'s>> {
    let words = &read.words;
    let mut all = Vec::new();
    for at in read.body..words.len().saturating_sub(3) {
        let [name, prime, equals] = &words[at..at + 3] else {
            continue;
        };
        if name.is != Is::Name || prime.text != "'" || equals.text != "=" {
            continue;
        }
        let from = at + 3;
        let mut depth = 0_usize;
        let end = (from..words.len()).find(|&at| match words[at].text {
            "(" | "[" | "{" => {
                depth += 1;
                false
            }
            ")" | "]" | "}" => match depth.checked_sub(1) {
                Some(less) => {
                    depth = less;
                    false
                }
                None => true,
            },
            "," => depth == 0,
            _ => false,
        });
        let to = end.unwrap_or(words.len());
        let stays = to == from + 1 && words[from].text == name.text;
        if !stays {
            all.push(Assign {
                var: name.text,
                from,
                to,
            });
        }
    }
    all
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

/// The type of the variable `def`, as it is written.
fn type_of(def: &Def) -> &str {
    def.says
        .split_once(':')
        .map_or("", |(_, typed)| typed.trim())
}

/// The two sides of a type of maps, `a -> b`.
fn arrow(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0_usize;
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'-' if depth == 0 && bytes.get(at + 1) == Some(&b'>') => {
                return Some((&text[..at], &text[at + 2..]));
            }
            _ => {}
        }
    }
    None
}

/// What the module of the text `text` imports: the module that each
/// name it may say something is of stands for, and the modules whose
/// names it says as its own.
fn imports(text: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let words = words(text);
    let mut aliases = BTreeMap::new();
    let mut opened = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let Some(module) = words.get(at + 1).filter(|_| word.text == "import") else {
            continue;
        };
        if module.is != Is::Name {
            continue;
        }
        let mut next = at + 2;
        if words.get(next).is_some_and(|word| word.text == "(") {
            next = closing(&words, next).map_or(words.len(), |close| close + 1);
        }
        let text_at = |at: usize| words.get(at).map_or("", |word| word.text);
        match (text_at(next), text_at(next + 1)) {
            ("as", alias) if !alias.is_empty() => {
                aliases.insert(alias.to_owned(), module.text.to_owned());
            }
            (".", "*") => opened.push(module.text.to_owned()),
            _ => {
                aliases.insert(module.text.to_owned(), module.text.to_owned());
            }
        }
    }
    (aliases, opened)
}
