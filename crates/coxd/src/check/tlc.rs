//! A search of every state a contract's model comes to, by TLC, for what
//! the simulator cannot tell: that a property holds of all of them, and
//! that something comes to be (a `temporal`), which no run of some length
//! breaks.
//!
//! Quint writes the module that is run as TLA+ (`quint compile
//! --target=tlaplus`), with the property as `q_inv` or `q_temporalProps`,
//! among the lines of the Apalache server it asks; TLC, which is in the
//! `apalache.jar` Quint fetches, checks that module, and writes the run
//! that breaks the property as JSON. How that run reads is here: TLC
//! names each variable and action by its module, with `_` between, writes
//! a set, a list and a map of 1, 2, … all as an array, and ends a run
//! that goes on forever with an edge back to a state it was in.
//!
//! TLC is asked with the same fingerprint and seed each time, as it
//! picks them at random else, and finds another run of the same model.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{Map, Value};

use super::model::Quint;
use crate::contract::ModelEnding as Ending;
use crate::pattern::Step;
use crate::process::run_with_deadline;

/// How long one search may take.
const DEADLINE: Duration = Duration::from_mins(5);

/// Where TLC is to write the run that breaks the property.
const TRACE: &str = "trace.json";

/// The variable that names Apalache's jar, where it is not the one Quint
/// fetched.
pub(super) const JAR: &str = "COX_APALACHE_JAR";

/// What is asked of a module: whether `holds` holds of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ask<'a> {
    /// The specification's file, in the folder it is run in.
    pub file: &'a str,
    pub main: &'a str,
    /// A `val`, an expression of them, or a `temporal`.
    pub holds: &'a str,
    /// It is a `temporal`, of a whole run.
    pub temporal: bool,
    /// What the specification's names are told apart by.
    pub names: &'a Names,
    /// What is computed of a state and is no variable, as a run names
    /// it, to tell the value of in each state of a run too.
    pub seen: &'a [String],
}

/// What a search of every state came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Checked {
    /// How many states the model came to: all of them where nothing
    /// breaks, and those up to the first that does else.
    pub distinct: u64,
    /// The run that breaks what was asked, if one does.
    pub run: Option<Run>,
}

/// A run that breaks a property, its first state too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub steps: Vec<Step>,
    pub ending: Ending,
}

/// Searches every state of a module in a folder that holds the
/// specification.
pub(super) type Checks<'c> = dyn Fn(&Path, &Ask<'_>) -> Result<Checked, String> + Sync + 'c;

/// How Quint is asked for the module `ask` is of as TLA+: the arguments
/// after its name.
pub(super) fn compiles(ask: &Ask<'_>) -> Vec<String> {
    let property = if ask.temporal {
        "temporal"
    } else {
        "invariant"
    };
    vec![
        "compile".to_owned(),
        "--target=tlaplus".to_owned(),
        format!("--main={}", ask.main),
        format!("--{property}={}", ask.holds),
        ask.file.to_owned(),
    ]
}

/// The module in what Quint printed: from its heading to the line that
/// ends it, without what the Apalache server said around it.
pub(super) fn module_of(printed: &str) -> Option<String> {
    let heads = |line: &str| line.starts_with("----") && line.contains(" MODULE ");
    let ends = |line: &str| line.len() >= 4 && line.bytes().all(|byte| byte == b'=');
    let mut lines = printed.lines().skip_while(|line| !heads(line)).peekable();
    lines.peek()?;
    let mut module = String::new();
    for line in lines {
        module.push_str(line);
        module.push('\n');
        if ends(line) {
            return Some(module);
        }
    }
    None
}

/// What TLC is told to check of that module: the property as Quint
/// names it there. A state nothing goes on from is no fault of a model
/// whose every action has a guard.
pub(super) fn config(temporal: bool, alias: bool) -> String {
    let property = if temporal {
        "PROPERTY q_temporalProps"
    } else {
        "INVARIANT q_inv"
    };
    let alias = if alias { "ALIAS q_alias\n" } else { "" };
    format!("INIT q_init\nNEXT q_step\n{property}\nCHECK_DEADLOCK FALSE\n{alias}")
}

/// What TLC is to print of each state of a run in place of its
/// variables.
const ALIAS: &str = "q_alias";

/// What a module computes of a state that a run is to tell: each by its
/// name in TLA+, as a run names it, and what it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Alias(Vec<(String, String, Type)>);

impl Alias {
    /// Those of `seen` that the module `tla`, run as `main`, defines
    /// with no argument. What Quint left out of the module, as nothing
    /// of the property uses it, is not told.
    pub fn of(tla: &str, seen: &[String], names: &Names, main: &str) -> Self {
        let mut all: Vec<(String, String, Type)> = Vec::new();
        if seen.is_empty() {
            return Self(all);
        }
        let lines: Vec<&str> = tla.lines().collect();
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        for (at, line) in lines.iter().enumerate() {
            // `Oes_alerted ==`, with what it is below, or all of it on
            // the one line. What takes an argument, as `accounted(s) ==`,
            // is none.
            let defined = line.split_once(" ==").map(|(name, _)| name);
            let Some(name) = defined.filter(|name| !name.is_empty() && name.chars().all(is_name))
            else {
                continue;
            };
            let said = names.said(name, main);
            // What it is, is said in a comment that ends above it.
            let above = lines[at.saturating_sub(3)..at].iter().rev();
            let gives = above
                .filter_map(|line| line.trim().strip_prefix("@type: (() => "))
                .find_map(|kind| kind.strip_suffix(");"));
            let known = all.iter().any(|(_, known, _)| *known == said);
            if let Some(kind) = gives.filter(|_| seen.contains(&said) && !known) {
                all.push((name.to_owned(), said, Words { rest: kind }.kind()));
            }
        }
        Self(all)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The module `tla` with what TLC is to tell of a state defined in
    /// it, before the line that ends it: every variable, and with them
    /// what is computed. TLC writes a run that breaks an invariant by
    /// this, and one that breaks a `temporal` by its variables alone.
    fn defined_in(&self, tla: &str) -> String {
        let variables = types_of(tla).into_keys();
        let fields: Vec<String> = (variables.chain(self.0.iter().map(|(name, _, _)| name.clone())))
            .map(|name| format!("{name} |-> {name}"))
            .collect();
        let alias = format!("{ALIAS} ==\n  [{}]\n\n", fields.join(",\n   "));
        let body = tla.trim_end();
        match body.rfind('\n') {
            Some(last) if body[last + 1..].bytes().all(|byte| byte == b'=') => {
                format!("{}\n{alias}{}\n", &body[..last], &body[last + 1..])
            }
            _ => format!("{tla}\n{alias}"),
        }
    }

    /// What `name` of a state TLC wrote is computed as, by its name as
    /// a run says it.
    fn of_name(&self, name: &str) -> Option<(&str, &Type)> {
        let mut all = self.0.iter();
        let (_, said, kind) = all.find(|(tla, _, _)| tla == name)?;
        Some((said, kind))
    }

    /// What TLC `printed` of each state of the run it found, by the
    /// state's number: each value in Quint, by its name as a run says it.
    fn seen_in(&self, printed: &str) -> Seen {
        let mut seen = Seen::new();
        let mut state = None;
        let mut lines = printed.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(after) = line.strip_prefix("State ") {
                let number = after.split(':').next().and_then(|n| n.trim().parse().ok());
                state = number;
                continue;
            }
            let Some(number) = state else { continue };
            let said = line.strip_prefix("/\\ ").unwrap_or(line);
            let Some((name, value)) = said.split_once(" = ") else {
                continue;
            };
            let Some((said, kind)) = self.of_name(name) else {
                continue;
            };
            // A value goes on over the lines below it, up to the next
            // one or the line that ends the state.
            let mut value = value.to_owned();
            while let Some(more) = lines.next_if(|next| {
                !next.is_empty() && !next.starts_with("/\\ ") && !next.starts_with("State ")
            }) {
                value.push(' ');
                value.push_str(more.trim());
            }
            if let Some(value) = (Printed { rest: &value }).value() {
                let of_state: &mut BTreeMap<String, String> = seen.entry(number).or_default();
                of_state.insert(said.to_owned(), quint(&value, kind));
            }
        }
        seen
    }
}

/// What is computed of each state of a run, by the state's number.
pub(super) type Seen = BTreeMap<u64, BTreeMap<String, String>>;

/// A value as TLC prints it, read as TLC writes the same in JSON: a set
/// and a tuple as an array, a record as an object, and a function as an
/// object by its arguments.
struct Printed<'t> {
    rest: &'t str,
}

impl Printed<'_> {
    fn takes(&mut self, mark: &str) -> bool {
        let rest = self.rest.trim_start();
        let is = rest.starts_with(mark);
        if is {
            self.rest = &rest[mark.len()..];
        }
        is
    }

    /// The values up to `close`, with `between` between them.
    fn all(&mut self, between: &str, close: &str) -> Option<Vec<Value>> {
        let mut all = Vec::new();
        while !self.takes(close) {
            if !all.is_empty() && !self.takes(between) {
                return None;
            }
            all.push(self.value()?);
        }
        Some(all)
    }

    fn value(&mut self) -> Option<Value> {
        if self.takes("<<") {
            return self.all(",", ">>").map(Value::Array);
        }
        if self.takes("{") {
            return self.all(",", "}").map(Value::Array);
        }
        if self.takes("[") {
            let mut fields = Map::new();
            while !self.takes("]") {
                if !fields.is_empty() && !self.takes(",") {
                    return None;
                }
                let rest = self.rest.trim_start();
                let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
                let name = rest[..end].to_owned();
                self.rest = &rest[end..];
                if !self.takes("|->") {
                    return None;
                }
                fields.insert(name, self.value()?);
            }
            return Some(Value::Object(fields));
        }
        if self.takes("(") {
            let mut pairs = Map::new();
            while !self.takes(")") {
                if !pairs.is_empty() && !self.takes("@@") {
                    return None;
                }
                let key = self.value()?;
                if !self.takes(":>") {
                    return None;
                }
                let key = key.as_str().map_or_else(|| key.to_string(), str::to_owned);
                pairs.insert(key, self.value()?);
            }
            return Some(Value::Object(pairs));
        }
        let rest = self.rest.trim_start();
        if let Some(text) = rest.strip_prefix('"') {
            let end = text.find('"')?;
            self.rest = &text[end + 1..];
            return Some(Value::String(text[..end].to_owned()));
        }
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let end = rest.find(|c: char| !is_word(c)).unwrap_or(rest.len());
        let word = &rest[..end];
        self.rest = &rest[end..];
        match word {
            "" => None,
            "TRUE" => Some(Value::Bool(true)),
            "FALSE" => Some(Value::Bool(false)),
            word => Some(
                word.parse::<i64>()
                    .map_or_else(|_| word.into(), Value::from),
            ),
        }
    }
}

/// How many distinct states TLC says it found, last.
pub(super) fn distinct(log: &str) -> Option<u64> {
    let said = log.lines().rev().find_map(|line| {
        let (_, after) = line.split_once(" states generated, ")?;
        after.split_once(" distinct states found")
    });
    let digits: String = said?.0.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// What the names of a specification are told apart by, in TLA+, where
/// `Oes::slips` is `Oes_slips`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Names {
    /// The modules.
    modules: BTreeSet<String>,
    /// What a name may be said to be of: the modules, and what an
    /// `import … as` calls one.
    qualifiers: BTreeSet<String>,
    /// The module that an `import … as` calls by another name, be it
    /// the module itself or a copy of it with constants of its own.
    aliases: BTreeMap<String, String>,
    /// The names of copies that a contract tells apart: each is said by
    /// its own name, as two copies of one module are two parts.
    kept: BTreeSet<String>,
}

impl Names {
    /// Of the specification of `files`, each its name and its text.
    pub fn of(files: &[(String, String)]) -> Self {
        let mut names = Self::default();
        for (_, text) in files {
            let code = text
                .lines()
                .map(|line| line.split("//").next().unwrap_or(""));
            let code = code.collect::<Vec<_>>().join("\n");
            let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let mut words = code
                .split(|c: char| !is_name(c))
                .filter(|word| !word.is_empty());
            let mut before = "";
            for word in &mut words {
                match before {
                    "module" => {
                        names.modules.insert(word.to_owned());
                        names.qualifiers.insert(word.to_owned());
                    }
                    "as" => {
                        names.qualifiers.insert(word.to_owned());
                    }
                    _ => {}
                }
                before = word;
            }
            // `import Wire as W`, and `import Wire(N = 1) as W`, whose
            // constants may go over several lines.
            for (at, _) in code.match_indices("import") {
                fn name(text: &str) -> (&str, &str) {
                    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
                    text.split_at(text.find(|c: char| !is_name(c)).unwrap_or(text.len()))
                }
                let bounded = !code[..at].ends_with(is_name);
                let (module, rest) = name(code[at + "import".len()..].trim_start());
                let Some(rest) = after_constants(rest.trim_start()) else {
                    continue;
                };
                let rest = rest.trim_start();
                let Some(after) = rest.strip_prefix("as").filter(|_| bounded) else {
                    continue;
                };
                let (alias, _) = name(after.trim_start());
                if after.starts_with(char::is_whitespace) && !module.is_empty() && !alias.is_empty()
                {
                    names.aliases.insert(alias.to_owned(), module.to_owned());
                }
            }
        }
        names
    }

    /// With `names` kept as they are said, but those that are modules:
    /// what a contract says its actors and its boundaries are.
    pub fn keeping<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let names = names.into_iter();
        let copies = names.filter(|name| !self.modules.contains(*name));
        self.kept.extend(copies.map(str::to_owned));
        self
    }

    /// The name `tla` of the module `main` as a page says it: without
    /// what it is of, but the module that has it where that is not the
    /// one that is run, as `Oes::slips`, by the module's own name where
    /// an import calls it by another, unless that name is kept.
    pub fn said(&self, tla: &str, main: &str) -> String {
        let mut rest = tla;
        let mut of = None;
        loop {
            // The module that is run may be one made for the search,
            // which no file names.
            let qualifiers = self.qualifiers.iter().map(String::as_str);
            let peeled = (qualifiers.chain([main]))
                .filter(|one| {
                    rest.strip_prefix(one)
                        .and_then(|after| after.strip_prefix('_'))
                        .is_some_and(|after| !after.is_empty())
                })
                .max_by_key(|one| one.len());
            let Some(one) = peeled else { break };
            of = Some(one);
            rest = &rest[one.len() + 1..];
        }
        let module = of.and_then(|of| {
            let module = if self.modules.contains(of) || self.kept.contains(of) {
                Some(of)
            } else {
                self.aliases.get(of).map(String::as_str)
            };
            module.filter(|module| *module != main)
        });
        match module {
            Some(module) => format!("{module}::{rest}"),
            None => rest.to_owned(),
        }
    }
}

/// What of `text` comes after the constants an import gives a module,
/// `(…)`, where it begins with them: all of it where it does not, and
/// nothing where they do not end. A bracket in a string is none.
fn after_constants(text: &str) -> Option<&str> {
    if !text.starts_with('(') {
        return Some(text);
    }
    let mut open = 0_usize;
    let mut quoted = false;
    for (at, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => open += 1,
            ')' if !quoted => {
                open -= 1;
                if open == 0 {
                    return Some(&text[at + 1..]);
                }
            }
            _ => {}
        }
    }
    None
}

/// What a variable is, as Apalache's `@type` says it, as far as it tells
/// how TLC's JSON is to be read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Type {
    Set(Box<Type>),
    List(Box<Type>),
    /// A map, from what to what.
    Map(Box<Type>, Box<Type>),
    Tuple(Vec<Type>),
    Record(BTreeMap<String, Type>),
    /// One of several, each with what it carries.
    Variant(BTreeMap<String, Type>),
    Str,
    /// A number, a boolean, or what is not read.
    Plain,
}

/// The words of a type.
struct Words<'t> {
    rest: &'t str,
}

impl<'t> Words<'t> {
    fn peek(&self) -> &'t str {
        let rest = self.rest.trim_start();
        let marks = ["->", "=>", "<<", ">>"];
        if let Some(mark) = marks.iter().find(|mark| rest.starts_with(**mark)) {
            return &rest[..mark.len()];
        }
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let end = rest.find(|c: char| !is_name(c)).unwrap_or(rest.len());
        let end = if end == 0 {
            rest.chars().next().map_or(0, char::len_utf8)
        } else {
            end
        };
        &rest[..end]
    }

    fn next(&mut self) -> &'t str {
        let word = self.peek();
        let rest = self.rest.trim_start();
        self.rest = &rest[word.len()..];
        word
    }

    fn takes(&mut self, word: &str) -> bool {
        let is = self.peek() == word;
        if is {
            self.next();
        }
        is
    }

    /// A type, and the map it is from, if `->` follows.
    fn kind(&mut self) -> Type {
        let from = self.one();
        if self.takes("->") {
            let to = self.kind();
            return Type::Map(Box::new(from), Box::new(to));
        }
        from
    }

    fn one(&mut self) -> Type {
        let word = self.next();
        match word {
            "(" => {
                let inner = self.kind();
                while self.takes(",") {
                    self.kind();
                }
                self.takes(")");
                // Of an operator, which no variable is.
                if self.takes("=>") {
                    self.kind();
                    return Type::Plain;
                }
                inner
            }
            "<<" => {
                let mut all = Vec::new();
                while !self.takes(">>") && !self.peek().is_empty() {
                    all.push(self.kind());
                    self.takes(",");
                }
                Type::Tuple(all)
            }
            "{" => {
                let mut fields = BTreeMap::new();
                while !self.takes("}") && !self.peek().is_empty() {
                    let name = self.next();
                    if self.takes(":") {
                        fields.insert(name.to_owned(), self.kind());
                    }
                    self.takes(",");
                }
                Type::Record(fields)
            }
            "Set" | "Seq" if self.takes("(") => {
                let of = Box::new(self.kind());
                self.takes(")");
                if word == "Set" {
                    Type::Set(of)
                } else {
                    Type::List(of)
                }
            }
            "Str" => Type::Str,
            tag if self.peek() == "(" => {
                let mut options = BTreeMap::new();
                let mut tag = tag;
                loop {
                    self.takes("(");
                    options.insert(tag.to_owned(), self.kind());
                    self.takes(")");
                    if !self.takes("|") {
                        break;
                    }
                    tag = self.next();
                }
                Type::Variant(options)
            }
            _ => Type::Plain,
        }
    }
}

/// What each variable of the module `tla` is, by its name there.
fn types_of(tla: &str) -> BTreeMap<String, Type> {
    let mut types = BTreeMap::new();
    for declared in tla.split("\nVARIABLE").skip(1) {
        let Some((_, after)) = declared.split_once("@type:") else {
            continue;
        };
        let Some((kind, after)) = after.split_once(';') else {
            continue;
        };
        let Some((_, after)) = after.split_once("*)") else {
            continue;
        };
        let Some(name) = after.split_whitespace().next() else {
            continue;
        };
        types.insert(name.to_owned(), Words { rest: kind }.kind());
    }
    types
}

/// `value`, as TLC writes one of `kind`, in Quint, as the simulator's
/// runs are said.
fn quint(value: &Value, kind: &Type) -> String {
    let all = |values: &[Value], of: &Type| {
        let all: Vec<String> = values.iter().map(|value| quint(value, of)).collect();
        all.join(", ")
    };
    match (kind, value) {
        (Type::Set(of), Value::Array(values)) => format!("Set({})", all(values, of)),
        (Type::List(of), Value::Array(values)) => format!("[{}]", all(values, of)),
        // A map of 1, 2, … is written as a list is.
        (Type::Map(_, to), Value::Array(values)) => {
            let pairs = values.iter().enumerate();
            let pairs = pairs.map(|(nth, value)| format!("{} -> {}", nth + 1, quint(value, to)));
            format!("Map({})", pairs.collect::<Vec<_>>().join(", "))
        }
        (Type::Map(from, to), Value::Object(pairs)) => {
            let pairs = pairs.iter().map(|(key, value)| {
                let key = if **from == Type::Str {
                    format!("{key:?}")
                } else {
                    key.clone()
                };
                format!("{key} -> {}", quint(value, to))
            });
            format!("Map({})", pairs.collect::<Vec<_>>().join(", "))
        }
        (Type::Tuple(of), Value::Array(values)) => {
            let each = values.iter().enumerate();
            let each = each.map(|(nth, value)| quint(value, of.get(nth).unwrap_or(&Type::Plain)));
            format!("({})", each.collect::<Vec<_>>().join(", "))
        }
        (Type::Record(of), Value::Object(fields)) => record(fields, of),
        (Type::Variant(of), Value::Object(fields)) if fields.len() == 1 => {
            let (tag, carried) = fields.iter().next().unwrap_or_else(|| unreachable!());
            variant(tag, carried, of.get(tag).unwrap_or(&Type::Plain))
        }
        (_, Value::Array(values)) => format!("[{}]", all(values, &Type::Plain)),
        (_, Value::Object(fields)) => match fields.iter().next() {
            Some((tag, carried)) if fields.len() == 1 && is_unit(carried) => {
                variant(tag, carried, &Type::Plain)
            }
            _ => record(fields, &BTreeMap::new()),
        },
        (_, other) => other.to_string(),
    }
}

fn record(fields: &Map<String, Value>, of: &BTreeMap<String, Type>) -> String {
    let fields = fields.iter().map(|(name, value)| {
        let kind = of.get(name).unwrap_or(&Type::Plain);
        format!("{name}: {}", quint(value, kind))
    });
    format!("{{ {} }}", fields.collect::<Vec<_>>().join(", "))
}

/// Whether `value` is what one of several carries that carries nothing.
fn is_unit(value: &Value) -> bool {
    let fields = value.as_object();
    fields.is_some_and(|fields| fields.len() == 1 && fields.get("tag") == Some(&"UNIT".into()))
}

fn variant(tag: &str, carried: &Value, kind: &Type) -> String {
    if is_unit(carried) {
        tag.to_owned()
    } else {
        format!("{tag}({})", quint(carried, kind))
    }
}

/// The run that TLC wrote as `trace`, which breaks a property of the
/// module `tla` that is run as `main`: `temporal`, if it is of a whole
/// run.
///
/// # Errors
///
/// When it is no run as TLC writes one.
pub(super) fn read(
    trace: &str,
    tla: &str,
    names: &Names,
    main: &str,
    alias: &Alias,
    seen: &Seen,
) -> Result<Run, String> {
    // A state as it is written: its variables, and what is computed of
    // it, where TLC wrote that with them.
    type State = BTreeMap<String, String>;
    let whole: Value = serde_json::from_str(trace).map_err(|error| error.to_string())?;
    let run = &whole["counterexample"];
    let numbered = |one: &Value| -> Option<(u64, Map<String, Value>)> {
        Some((one.get(0)?.as_u64()?, one.get(1)?.as_object()?.clone()))
    };
    let lacks = |what: &str| format!("TLC's run has no {what}");
    let types = types_of(tla);
    let said = |state: &Map<String, Value>| -> (State, State) {
        let (mut vars, mut computed) = (State::new(), State::new());
        for (name, value) in state {
            let seen = alias.of_name(name).filter(|_| !types.contains_key(name));
            if let Some((said, kind)) = seen {
                computed.insert(said.to_owned(), quint(value, kind));
            } else {
                let kind = types.get(name).unwrap_or(&Type::Plain);
                vars.insert(names.said(name, main), quint(value, kind));
            }
        }
        (vars, computed)
    };
    let mut states: BTreeMap<u64, (State, State)> = BTreeMap::new();
    for state in run["state"].as_array().into_iter().flatten() {
        let (nth, state) = numbered(state).ok_or_else(|| lacks("number of a state"))?;
        states.insert(nth, said(&state));
    }
    let edges = run["action"].as_array().ok_or_else(|| lacks("actions"))?;
    for edge in edges {
        for end in [0, 2] {
            let (nth, state) = edge
                .get(end)
                .and_then(numbered)
                .ok_or_else(|| lacks("state of an action"))?;
            states.entry(nth).or_insert_with(|| said(&state));
        }
    }
    let first = states.get(&1).ok_or_else(|| lacks("first state"))?;
    // What is computed of a state is told with it, and is no change: a
    // step changes variables.
    let empty = (State::new(), State::new());
    let step = |action: &str, before: &(State, State), now: &(State, State), number: u64| {
        let changes = (now.0.iter()).filter(|(name, value)| before.0.get(*name) != Some(value));
        let mut state = now.0.clone();
        state.extend(now.1.clone());
        state.extend(seen.get(&number).cloned().unwrap_or_default());
        Step {
            action: action.to_owned(),
            picks: BTreeMap::new(),
            changes: changes
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            state,
        }
    };
    let mut steps = vec![step("init", &empty, first, 1)];
    let mut ending = Ending::Violation;
    let mut at = 1;
    for edge in edges {
        let end = |nth: usize| {
            edge.get(nth)
                .and_then(|one| one.get(0))
                .and_then(Value::as_u64)
        };
        let (Some(from), Some(to)) = (end(0), end(2)) else {
            return Err(lacks("state of an action"));
        };
        let action = edge[1]["name"]
            .as_str()
            .ok_or_else(|| lacks("name of an action"))?;
        let (Some(before), Some(now)) = (states.get(&from), states.get(&to)) else {
            return Err(lacks("state of an action"));
        };
        if from != at {
            return Err(format!(
                "TLC's run goes on from state {from} after state {at}"
            ));
        }
        // The edge of a run that stops is from its last state to that
        // state, and is named after an action that was not taken.
        if to == from {
            ending = Ending::Stuttering;
            break;
        }
        steps.push(step(&names.said(action, main), before, now, to));
        if to < from {
            let back = usize::try_from(to - 1).map_err(|error| error.to_string())?;
            ending = Ending::LoopTo(back);
            break;
        }
        at = to;
    }
    Ok(Run { steps, ending })
}

/// TLC, as it is started.
#[derive(Debug)]
struct Tlc {
    java: PathBuf,
    jar: PathBuf,
}

impl Tlc {
    /// With Java, and Apalache's jar, which has TLC in it.
    ///
    fn found() -> Result<Self, String> {
        let home = std::env::var_os("JAVA_HOME").map(PathBuf::from);
        let java = home
            .map(|home| home.join("bin/java"))
            .filter(|java| java.is_file());
        Ok(Self {
            java: java.unwrap_or_else(|| PathBuf::from("java")),
            jar: jar()?,
        })
    }

    /// Checks the module `tla`, which is `main`, in the folder `within`
    /// of its own, and answers what TLC printed, and the run it wrote,
    /// if it did.
    fn run(
        &self,
        within: &Path,
        main: &str,
        tla: &str,
        temporal: bool,
        alias: bool,
    ) -> Result<(String, Option<String>), String> {
        let told = |error: std::io::Error| format!("{}: {error}", within.display());
        std::fs::create_dir_all(within).map_err(told)?;
        std::fs::write(within.join(format!("{main}.tla")), tla).map_err(told)?;
        let config = config(temporal, alias);
        std::fs::write(within.join(format!("{main}.cfg")), config).map_err(told)?;
        let mut command = Command::new(&self.java);
        command.arg("-XX:+UseParallelGC").arg("-cp").arg(&self.jar);
        command.args([
            "tlc2.TLC",
            "-workers",
            "1",
            "-fp",
            "0",
            "-seed",
            "0",
            "-deadlock",
        ]);
        command.args([
            "-noGenerateSpecTE",
            "-dumpTrace",
            "json",
            TRACE,
            "-metadir",
            "states",
        ]);
        command.args(["-config", &format!("{main}.cfg"), &format!("{main}.tla")]);
        let output = run_with_deadline(command.current_dir(within), None, DEADLINE, |_| {})
            .map_err(|error| {
                format!(
                    "Java does not start ({}): {error}: TLC needs it",
                    self.java.display()
                )
            })?;
        let printed = [&output.stdout, &output.stderr]
            .map(|said| String::from_utf8_lossy(said).trim().to_owned())
            .join("\n");
        if output.status.is_none() {
            return Err(format!(
                "TLC gave no answer after {} minutes: the model may come to too many states",
                DEADLINE.as_secs() / 60
            ));
        }
        let trace = std::fs::read_to_string(within.join(TRACE)).ok();
        if trace.is_none() && !output.success() {
            // What TLC reads before it starts is many lines, and tells
            // nothing of why it ended.
            let said = printed.lines().filter(|line| {
                !["Parsing file ", "Semantic processing ", "Linting of "]
                    .iter()
                    .any(|read| line.starts_with(read))
            });
            return Err(format!(
                "TLC ended badly:\n{}",
                said.collect::<Vec<_>>().join("\n")
            ));
        }
        Ok((printed, trace))
    }
}

/// What [`Checks`] is: has `quint` write the module of `ask` as TLA+ in
/// `within`, and has TLC check it in a folder of its own there, the
/// `nth` of them. TLC is looked for after Quint wrote the module, as
/// Quint fetches the jar it is in the first time it is asked for one.
pub(super) fn checks(
    quint: &Quint<'_>,
    within: &Path,
    ask: &Ask<'_>,
    nth: u64,
) -> Result<Checked, String> {
    let output = quint
        .run(within, &compiles(ask))
        .map_err(|error| format!("Quint does not start: {error}"))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    let Some(tla) = module_of(&printed).filter(|_| output.success()) else {
        return Err(quint.ended(&output));
    };
    let folder = within.join(format!("tlc-{nth}"));
    // TLC prints what is computed of each state of the run it found, and
    // writes only the variables into the run's file.
    let alias = Alias::of(&tla, ask.seen, ask.names, ask.main);
    let asked = if alias.is_empty() {
        tla.clone()
    } else {
        alias.defined_in(&tla)
    };
    let tlc = Tlc::found()?;
    let (printed, trace) = tlc.run(&folder, ask.main, &asked, ask.temporal, !alias.is_empty())?;
    let distinct =
        distinct(&printed).ok_or_else(|| format!("TLC said no count of states:\n{printed}"))?;
    let seen = alias.seen_in(&printed);
    let run = trace
        .map(|trace| read(&trace, &tla, ask.names, ask.main, &alias, &seen))
        .transpose()
        .map_err(|error| format!("TLC's run does not read: {error}"))?;
    Ok(Checked { distinct, run })
}

/// Apalache's jar: the one [`JAR`] names, or the newest Quint fetched.
fn jar() -> Result<PathBuf, String> {
    if let Some(named) = std::env::var_os(JAR).map(PathBuf::from) {
        return if named.is_file() {
            Ok(named)
        } else {
            Err(format!("{JAR} is {}, which is no file", named.display()))
        };
    }
    let home = std::env::var_os("QUINT_HOME").map(PathBuf::from);
    let home = home.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".quint")));
    let fetched = home.as_deref().map_or_default(fetched_in);
    fetched.ok_or_else(|| {
        format!(
            "it needs Apalache's jar, which has TLC: Quint fetches it into ~/.quint the first \
             time, or name one in {JAR}"
        )
    })
}

/// The jar of the newest Apalache in Quint's folder `home`.
fn fetched_in(home: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(home).ok()?;
    let mut jars: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("apalache-dist-")
        })
        .map(|entry| entry.path().join("apalache/lib/apalache.jar"))
        .filter(|jar| jar.is_file())
        .collect();
    jars.sort();
    jars.pop()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::check) const SPEC: &str = include_str!("fixtures/tlc/print.qnt");
    /// What `quint compile --target=tlaplus --main=NoTimeout
    /// --temporal=livenessA` printed.
    pub(in crate::check) const COMPILED: &str = include_str!("fixtures/tlc/NoTimeout.compiled.txt");
    /// The runs TLC wrote of the scenes of [`SPEC`].
    pub(in crate::check) const VIOLATION: &str = include_str!("fixtures/tlc/violation.trace.json");
    pub(in crate::check) const STUTTERING: &str =
        include_str!("fixtures/tlc/stuttering.trace.json");
    pub(in crate::check) const LOOP: &str = include_str!("fixtures/tlc/loop.trace.json");
    /// Of a property that the first state breaks.
    pub(in crate::check) const FIRST: &str = include_str!("fixtures/tlc/first-state.trace.json");

    pub(in crate::check) fn names() -> Names {
        Names::of(&[("print.qnt".to_owned(), SPEC.to_owned())])
    }

    pub(in crate::check) fn run_of(trace: &str, main: &str) -> Run {
        read(
            trace,
            &module_of(COMPILED).unwrap(),
            &names(),
            main,
            &Alias::default(),
            &Seen::new(),
        )
        .unwrap()
    }

    fn actions(run: &Run) -> Vec<&str> {
        run.steps.iter().map(|step| step.action.as_str()).collect()
    }

    #[test]
    fn the_module_is_what_quint_printed_between_its_heading_and_its_end() {
        let module = module_of(COMPILED).unwrap();
        assert!(
            module.starts_with("----")
                && module
                    .lines()
                    .next()
                    .unwrap()
                    .contains(" MODULE NoTimeout ")
        );
        assert!(module.ends_with("q_step == step\n\n================================================================================\n"));
        assert!(!module.contains("APALACHE"), "{module}");
        assert!(COMPILED.contains("The Apalache server is running"));
        assert_eq!(module_of("error: parsing failed\n"), None);
        assert_eq!(module_of("---- MODULE cut ----\nVARIABLE x\n"), None);
    }

    #[test]
    fn tlc_is_told_the_property_as_quint_names_it() {
        assert_eq!(
            config(false, false),
            "INIT q_init\nNEXT q_step\nINVARIANT q_inv\nCHECK_DEADLOCK FALSE\n"
        );
        assert_eq!(
            config(true, false),
            "INIT q_init\nNEXT q_step\nPROPERTY q_temporalProps\nCHECK_DEADLOCK FALSE\n"
        );
        let names = names();
        let ask = |holds, temporal| Ask {
            file: "print.qnt",
            main: "System",
            holds,
            temporal,
            names: &names,
            seen: &[],
        };
        assert_eq!(
            compiles(&ask("not(allAccounted)", false)),
            [
                "compile",
                "--target=tlaplus",
                "--main=System",
                "--invariant=not(allAccounted)",
                "print.qnt"
            ]
        );
        assert_eq!(compiles(&ask("livenessA", true))[3], "--temporal=livenessA");
    }

    #[test]
    fn the_count_of_states_is_the_last_tlc_says() {
        let log = "Progress(17) at 2026-12-20 01:38:10: 12,847 states generated, 5,403 distinct \
                   states found, 0 states left on queue.\nModel checking completed. No error has \
                   been found.\n12847 states generated, 5403 distinct states found, 0 states left \
                   on queue.\nThe depth of the complete state graph search is 17.\n";
        assert_eq!(distinct(log), Some(5403));
        assert_eq!(distinct(&log[..log.find("\nModel").unwrap()]), Some(5403));
        assert_eq!(distinct("Error: parsing failed"), None);
    }

    #[test]
    fn a_name_is_said_by_its_module_unless_that_is_the_one_run() {
        let names = names();
        assert_eq!(names.said("Oes_slips", "System"), "Oes::slips");
        assert_eq!(names.said("Printer_paper", "NoTimeout"), "Printer::paper");
        assert_eq!(names.said("replies", "System"), "replies");
        assert_eq!(names.said("requestPrint", "System"), "requestPrint");
        // The module that is run names its own by nothing.
        assert_eq!(names.said("System_replies", "System"), "replies");
        assert_eq!(names.said("NoTimeout_Oes_slips", "NoTimeout"), "Oes::slips");
        // What an import calls a module is the module, and what a
        // comment says is nothing.
        let aliased = [(
            "a.qnt".to_owned(),
            "module spec { var rows: int }\nmodule now1 {\n  import spec(N = 1) as s // as rows\n}\n"
                .to_owned(),
        )];
        let names = Names::of(&aliased);
        assert_eq!(names.said("now1_s_rows", "now1"), "spec::rows");
        assert_eq!(names.said("now1_spec_rows", "now1"), "spec::rows");
        assert_eq!(names.said("rows_left", "now1"), "rows_left");
    }

    #[test]
    fn a_name_of_a_module_imported_by_another_name_is_said_by_the_modules_own() {
        let files = [
            (
                "wire.qnt".to_owned(),
                "module AsyncBoundary {\n  var outbound: Set[int]\n}\n".to_owned(),
            ),
            (
                "slip.qnt".to_owned(),
                "module OesSlip { var slips: int }\nmodule Slip {\n  import OesSlip as Oes\n  \
                 import AsyncBoundary as Boundary from \"./wire\"\n  import OesSlip.*\n}\n\
                 module Twice {\n  import Slip(N = 2) as two\n  // import Slip as never\n  \
                 val reimport = 1\n}\n"
                    .to_owned(),
            ),
        ];
        let names = Names::of(&files);
        assert_eq!(
            names.said("Boundary_outbound", "Slip"),
            "AsyncBoundary::outbound"
        );
        assert_eq!(names.said("Oes_slips", "Slip"), "OesSlip::slips");
        assert_eq!(
            names.said("Twice_Boundary_send", "Twice"),
            "AsyncBoundary::send"
        );
        // A copy with constants of its own is named by its module too,
        // and what a comment says is no name.
        assert_eq!(names.said("two_Oes_slips", "Twice"), "OesSlip::slips");
        assert_eq!(names.said("two_step", "Twice"), "Slip::step");
        assert_eq!(names.said("never_step", "Twice"), "never_step");
        // The module that is run names its own by nothing, by another
        // name too.
        assert_eq!(names.said("Oes_slips", "OesSlip"), "slips");
    }

    #[test]
    fn a_copy_of_a_module_with_constants_of_its_own_is_said_by_the_modules_name() {
        let files = [(
            "verify.qnt".to_owned(),
            "module OesImpl {\n  const GUARD: bool\n  const NAME: str\n  var bill: int\n}\n             module Wire { var sent: int }\n             module Verify {\n  import OesImpl(GUARD = true) as Impl from \"./oes_impl\"\n               import OesImpl(\n    GUARD = (1 + 1) > 1, // as Never\n    NAME = \"a) as Quoted\",\n               ) as Late\n  import Wire(N = 1).*\n  import Wire(N = (2) as Open\n}\n"
                .to_owned(),
        )];
        let names = Names::of(&files);
        assert_eq!(names.said("Impl_bill", "Verify"), "OesImpl::bill");
        assert_eq!(names.said("Verify_Impl_bill", "Verify"), "OesImpl::bill");
        assert_eq!(names.said("Late_bill", "Verify"), "OesImpl::bill");
        // The module that is run names its own by nothing, as a copy too.
        assert_eq!(names.said("Impl_bill", "OesImpl"), "bill");
        // What is in the constants, or after constants that do not end,
        // is no name of a module.
        for none in ["Never", "Quoted", "Open"] {
            assert!(!names.aliases.contains_key(none), "{none}");
        }
        assert_eq!(names.aliases.len(), 2, "{:?}", names.aliases);
    }

    fn wired(imports: &str) -> Names {
        let text = format!(
            "module Wire {{\n  const NAME: str\n  var outbound: Set[int]\n}}\n\
             module OesImpl {{ var visits: int }}\n\
             module Verify {{\n  import OesImpl(GUARD = true) as Impl\n{imports}}}\n"
        );
        Names::of(&[("verify.qnt".to_owned(), text)])
    }

    #[test]
    fn two_copies_of_a_module_that_a_contract_tells_apart_are_said_by_their_own_names() {
        let names = wired(
            "  import Wire(NAME = \"handy\") as HandyWire\n  \
             import Wire(NAME = \"printer\") as PrinterWire\n",
        )
        .keeping(["HandyWire", "PrinterWire", "OesImpl"]);
        assert_eq!(
            names.said("Verify_HandyWire_outbound", "Verify"),
            "HandyWire::outbound"
        );
        assert_eq!(
            names.said("Verify_PrinterWire_outbound", "Verify"),
            "PrinterWire::outbound"
        );
        assert_eq!(
            names.said("HandyWire_dropOutbound", "Verify"),
            "HandyWire::dropOutbound"
        );
        // A copy the contract names by its module is said by the module.
        assert_eq!(
            names.said("Verify_Impl_visits", "Verify"),
            "OesImpl::visits"
        );
    }

    #[test]
    fn one_copy_of_a_module_that_a_contract_names_is_said_by_its_own_name() {
        let names =
            wired("  import Wire(NAME = \"printer\") as PrinterWire\n").keeping(["PrinterWire"]);
        assert_eq!(
            names.said("Verify_PrinterWire_outbound", "Verify"),
            "PrinterWire::outbound"
        );
        assert_eq!(
            names.said("PrinterWire_outbound", "Verify"),
            "PrinterWire::outbound"
        );
    }

    #[test]
    fn a_copy_that_no_contract_names_is_said_by_its_module() {
        let imports = "  import Wire(NAME = \"handy\") as HandyWire\n  \
                       import Wire(NAME = \"printer\") as PrinterWire\n";
        let names = wired(imports).keeping(["PrinterWire"]);
        assert_eq!(
            names.said("Verify_HandyWire_outbound", "Verify"),
            "Wire::outbound"
        );
        assert_eq!(
            names.said("Verify_PrinterWire_outbound", "Verify"),
            "PrinterWire::outbound"
        );
        // A module is no copy to keep, and nothing kept is as it was.
        assert_eq!(wired(imports).keeping(["Wire", "OesImpl"]), wired(imports));
        assert_eq!(
            wired(imports).said("Verify_PrinterWire_outbound", "Verify"),
            "Wire::outbound"
        );
    }

    #[test]
    fn a_name_of_a_module_made_for_a_search_is_said_without_that_module() {
        let names = wired("  import Wire(NAME = \"handy\") as HandyWire\n").keeping(["HandyWire"]);
        let off = "__cox_off_Verify_GUARD";
        assert_eq!(
            names.said("__cox_off_Verify_GUARD_OesImpl_visits", off),
            "OesImpl::visits"
        );
        assert_eq!(
            names.said("__cox_off_Verify_GUARD_Impl_visits", off),
            "OesImpl::visits"
        );
        assert_eq!(
            names.said("__cox_off_Verify_GUARD_HandyWire_outbound", off),
            "HandyWire::outbound"
        );
        assert_eq!(names.said("__cox_off_Verify_GUARD_step", off), "step");
        // Of another run, it is no module to leave out.
        assert_eq!(
            names.said("__cox_off_Verify_GUARD_step", "Verify"),
            "__cox_off_Verify_GUARD_step"
        );
    }

    #[test]
    fn what_is_computed_on_one_line_is_told_as_what_goes_over_several() {
        let tla = "(*\n  @type: (() => Int);\n*)\nOes_billTotal == Oes_bill[\"total\"]\n\n\
                   (*\n  @type: (() => Set(Int));\n*)\nOes_alerted ==\n  {\n    s \\in DOMAIN \
                   Oes_slips:\n      Oes_slips[s] == Oes_Failed\n  }\n\n\
                   (*\n  @type: ((Int) => Bool);\n*)\nOes_accounted(s_1) == s_1 \\in \
                   Oes_alerted\n\n\
                   (*\n  @type: (() => Bool);\n*)\nOes_unseen == TRUE\n";
        let seen = ["billTotal", "alerted", "accounted"].map(|name| format!("Oes::{name}"));
        let alias = Alias::of(tla, &seen, &names(), "NoTimeout");
        assert_eq!(
            alias,
            Alias(vec![
                ("Oes_billTotal".to_owned(), seen[0].clone(), Type::Plain),
                (
                    "Oes_alerted".to_owned(),
                    seen[1].clone(),
                    Words { rest: "Set(Int)" }.kind()
                ),
            ])
        );
    }

    fn alerted() -> (String, Alias) {
        let module = module_of(COMPILED).unwrap();
        let seen = [
            "Oes::alerted".to_owned(),
            // A variable, an action that takes a slip, and what the
            // module has none of.
            "Oes::slips".to_owned(),
            "Oes::onOk".to_owned(),
            "Oes::nowhere".to_owned(),
        ];
        let alias = Alias::of(&module, &seen, &names(), "NoTimeout");
        (module, alias)
    }

    #[test]
    fn what_a_module_computes_of_a_state_is_told_by_an_alias_of_its_variables_and_that() {
        let (module, alias) = alerted();
        let kind = Words { rest: "Set(Int)" }.kind();
        assert_eq!(
            alias,
            Alias(vec![(
                "Oes_alerted".to_owned(),
                "Oes::alerted".to_owned(),
                kind
            )])
        );
        assert!(Alias::of(&module, &[], &names(), "NoTimeout").is_empty());
        assert_eq!(
            config(true, true),
            "INIT q_init\nNEXT q_step\nPROPERTY q_temporalProps\nCHECK_DEADLOCK FALSE\nALIAS \
             q_alias\n"
        );
        let defined = alias.defined_in(&module);
        let (before, after) = defined.split_once("q_alias ==\n").unwrap();
        assert!(module.starts_with(before) && before.ends_with("q_step == step\n\n"));
        assert_eq!(
            after,
            "  [Oes_nextAttempt |-> Oes_nextAttempt,\n   Oes_slips |-> Oes_slips,\n   \
             Printer_jobs |-> Printer_jobs,\n   Printer_paper |-> Printer_paper,\n   replies |-> \
             replies,\n   Oes_alerted |-> Oes_alerted]\n\n\
             ================================================================================\n"
        );
    }

    #[test]
    fn a_value_tlc_prints_reads_as_the_one_it_writes() {
        let read = |printed: &str| Printed { rest: printed }.value();
        let json = |text: &str| serde_json::from_str::<Value>(text).ok();
        assert_eq!(read("{}"), json("[]"));
        assert_eq!(read("{1, 2}"), json("[1, 2]"));
        assert_eq!(read("<<1, \"a\">>"), json(r#"[1, "a"]"#));
        assert_eq!(read("TRUE"), json("true"));
        assert_eq!(read("-3"), json("-3"));
        assert_eq!(
            read("[state |-> [tag |-> \"Queued\", value |-> [tag |-> \"UNIT\"]], attempt |-> 0]"),
            json(r#"{"state": {"tag": "Queued", "value": {"tag": "UNIT"}}, "attempt": 0}"#)
        );
        assert_eq!(
            read("(1 :> {2} @@ 2 :> {})"),
            json(r#"{"1": [2], "2": []}"#)
        );
        assert_eq!(read("(\"a\" :> FALSE)"), json(r#"{"a": false}"#));
        assert_eq!(read("{1, 2"), None);
        assert_eq!(read("[a 1]"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn a_run_tells_what_is_computed_of_each_state_and_changes_variables_alone() {
        let (module, alias) = alerted();
        // A run that breaks a `temporal` is written by its variables, and
        // what is computed is in what TLC prints alone.
        let printed = "Error: Temporal properties were violated.\n\nError: The following behavior \
                       constitutes a counter-example:\n\nState 1: <Initial predicate>\n/\\ \
                       Oes_slips = << >>\n/\\ Oes_alerted = {}\n/\\ replies = << >>\n\nState 2: \
                       <issue line 1, col 1 of module NoTimeout>\n/\\ Oes_alerted = { 1,\n  2 \
                       }\n/\\ Oes_nextAttempt = 1\n\nState 3: Stuttering\nFinished in 01s\n";
        let seen = alias.seen_in(printed);
        let of = |state: u64| seen[&state].clone().into_iter().collect::<Vec<_>>();
        assert_eq!(of(1), [("Oes::alerted".to_owned(), "Set()".to_owned())]);
        assert_eq!(of(2), [("Oes::alerted".to_owned(), "Set(1, 2)".to_owned())]);
        assert_eq!(seen.len(), 2);
        let run = read(STUTTERING, &module, &names(), "NoTimeout", &alias, &seen).unwrap();
        let plain = run_of(STUTTERING, "NoTimeout");
        assert_eq!(run.steps[0].state["Oes::alerted"], "Set()");
        assert_eq!(run.steps[1].state["Oes::alerted"], "Set(1, 2)");
        assert_eq!(run.steps[2].state.get("Oes::alerted"), None);
        for (step, plain) in run.steps.iter().zip(&plain.steps) {
            assert_eq!(step.changes, plain.changes);
            assert!(!step.changes.contains_key("Oes::alerted"));
        }

        // One that breaks an invariant is written by the alias itself.
        let mut whole: Value = serde_json::from_str(VIOLATION).unwrap();
        let with = |state: &mut Value| {
            let slips = state[1]["Oes_slips"].as_array().map_or(0, Vec::len);
            state[1]["Oes_alerted"] = (1..slips).collect::<Vec<_>>().into();
        };
        let run = &mut whole["counterexample"];
        run["state"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .for_each(with);
        for edge in run["action"].as_array_mut().unwrap() {
            with(&mut edge[0]);
            with(&mut edge[2]);
        }
        let told = read(
            &whole.to_string(),
            &module,
            &names(),
            "RetryOnTimeout",
            &alias,
            &Seen::new(),
        )
        .unwrap();
        let plain = run_of(VIOLATION, "RetryOnTimeout");
        assert_eq!(told.steps.len(), plain.steps.len());
        for (step, plain) in told.steps.iter().zip(&plain.steps) {
            assert_eq!(step.changes, plain.changes);
            let mut state = step.state.clone();
            assert!(
                state
                    .remove("Oes::alerted")
                    .is_some_and(|said| said.starts_with("Set("))
            );
            assert_eq!(state, plain.state);
        }
        assert_eq!(told.steps[0].state["Oes::alerted"], "Set()");
    }

    #[test]
    fn a_value_reads_as_its_type_says_where_tlc_writes_all_as_arrays() {
        let kind = |said: &str| Words { rest: said }.kind();
        let quint = |value: &str, said: &str| {
            super::quint(&serde_json::from_str(value).unwrap(), &kind(said))
        };
        assert_eq!(quint("[]", "(Int -> Int)"), "Map()");
        assert_eq!(quint("[0, 2]", "(Int -> Int)"), "Map(1 -> 0, 2 -> 2)");
        assert_eq!(quint(r#"{"3": 0}"#, "(Int -> Int)"), "Map(3 -> 0)");
        assert_eq!(quint(r#"{"a": 1}"#, "(Str -> Int)"), r#"Map("a" -> 1)"#);
        assert_eq!(quint("[1, 2]", "Set(Int)"), "Set(1, 2)");
        assert_eq!(quint("[1, 2]", "Seq(Int)"), "[1, 2]");
        assert_eq!(quint(r#"[1, "a"]"#, "<<Int, Str>>"), r#"(1, "a")"#);
        assert_eq!(quint("true", "Bool"), "true");
        let slips = "(Int -> { attempt: Int, state: Failed({ tag: Str }) | Queued({ tag: Str }) })";
        assert_eq!(
            quint(
                r#"[{"state": {"Failed": {"tag": "UNIT"}}, "attempt": 0}]"#,
                slips
            ),
            "Map(1 -> { state: Failed, attempt: 0 })"
        );
        // A record's fields are in the order TLC wrote them.
        assert_eq!(
            quint(r#"{"Some": 3}"#, "None({ tag: Str }) | Some(Int)"),
            "Some(3)"
        );
        // What has no type that reads is said as it is written.
        assert_eq!(quint(r#"{"Failed": {"tag": "UNIT"}}"#, "a"), "Failed");
        assert_eq!(quint(r#"[{"n": 1}]"#, "a"), "[{ n: 1 }]");
        let types = types_of(&module_of(COMPILED).unwrap());
        let named: Vec<&str> = types.keys().map(String::as_str).collect();
        assert_eq!(
            named,
            [
                "Oes_nextAttempt",
                "Oes_slips",
                "Printer_jobs",
                "Printer_paper",
                "replies"
            ]
        );
        assert_eq!(types["Oes_nextAttempt"], Type::Plain);
        assert!(matches!(&types["replies"], Type::Map(_, to) if matches!(**to, Type::Variant(_))));
    }

    #[test]
    fn a_run_that_breaks_what_always_holds_ends_where_it_breaks() {
        let run = run_of(VIOLATION, "RetryOnTimeout");
        assert_eq!(run.ending, Ending::Violation);
        assert_eq!(
            actions(&run),
            [
                "init",
                "issue",
                "requestPrint",
                "timeout",
                "requestPrint",
                "emitPaper",
                "emitPaper"
            ]
        );
        let first = &run.steps[0];
        assert_eq!(first.changes, first.state);
        assert_eq!(first.state["Oes::slips"], "Map()");
        let last = run.steps.last().unwrap();
        let changed: Vec<&str> = last.changes.keys().map(String::as_str).collect();
        assert_eq!(changed, ["Printer::jobs", "Printer::paper"]);
        assert_eq!(last.changes["Printer::paper"], "Map(1 -> 2)");
        assert_eq!(last.state.len(), 5);
        assert_eq!(last.state["Oes::nextAttempt"], "3");
        assert_eq!(last.state["replies"], "Map()");
    }

    #[test]
    fn a_run_that_stops_ends_stuttering_without_the_edge_tlc_names_wrongly() {
        let run = run_of(STUTTERING, "NoTimeout");
        assert_eq!(run.ending, Ending::Stuttering);
        // TLC names the edge from the last state to itself `dropSilent`
        // again, which was not taken twice.
        assert_eq!(
            actions(&run),
            [
                "init",
                "issue",
                "requestPrint",
                "issue",
                "failQueued",
                "dropSilent"
            ]
        );
        let last = run.steps.last().unwrap();
        assert_eq!(
            last.changes["Printer::jobs"],
            "Map(1 -> { state: JobClosed, slip: 1 })"
        );
    }

    #[test]
    fn a_run_that_goes_round_ends_with_the_step_back_into_the_loop() {
        let run = run_of(LOOP, "RetryForever");
        assert_eq!(run.ending, Ending::LoopTo(6));
        assert_eq!(
            actions(&run),
            [
                "init",
                "issue",
                "issue",
                "requestPrint",
                "reject",
                "requestPrint",
                "reject",
                "receiveNack",
                "requestPrint",
                "reject"
            ]
        );
        // The last step leads to the state after step 6.
        assert_eq!(run.steps[9].state, run.steps[6].state);
        assert_ne!(run.steps[8].state, run.steps[6].state);
        assert!(!run.steps[9].changes.is_empty());
    }

    #[test]
    fn a_run_of_the_first_state_alone_has_no_action() {
        let run = run_of(FIRST, "System");
        assert_eq!(actions(&run), ["init"]);
        assert_eq!(run.ending, Ending::Violation);
    }

    #[test]
    fn what_is_no_run_of_tlc_is_told() {
        let tla = module_of(COMPILED).unwrap();
        let read = |trace: &str| {
            read(
                trace,
                &tla,
                &names(),
                "System",
                &Alias::default(),
                &Seen::new(),
            )
            .unwrap_err()
        };
        assert!(read("{").contains("EOF"), "{}", read("{"));
        assert_eq!(read("{}"), "TLC's run has no actions");
        assert_eq!(
            read(r#"{"counterexample": {"state": [], "action": []}}"#),
            "TLC's run has no first state"
        );
        let skips = r#"{"counterexample": {"state": [[1, {}], [2, {}], [3, {}]],
            "action": [[[2, {}], {"name": "a"}, [3, {}]]]}}"#;
        assert_eq!(read(skips), "TLC's run goes on from state 2 after state 1");
    }

    #[test]
    fn the_jar_is_the_newest_quint_fetched() {
        let home = crate::testing::TempDir::new();
        assert_eq!(fetched_in(&home), None);
        for version in ["0.47.2", "0.62.4"] {
            let lib = home.join(format!("apalache-dist-{version}/apalache/lib"));
            std::fs::create_dir_all(&lib).unwrap();
            std::fs::write(lib.join("apalache.jar"), "").unwrap();
        }
        std::fs::create_dir_all(home.join("apalache-dist-0.99.0")).unwrap();
        assert_eq!(
            fetched_in(&home),
            Some(home.join("apalache-dist-0.62.4/apalache/lib/apalache.jar"))
        );
    }
}
