//! A Quint specification as a page shows it: where each definition is,
//! what it is made of, and what it changes. It is read from its tree
//! ([`syntax`]), and what does not read as Quint has fewer definitions,
//! and no error.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use cox_editor::language::Language;
use serde::Serialize;
use tree_sitter::Node;

use super::syntax::{Is, Syntax, Word, first, parts, within};
use super::typed::Note;
use crate::reading::colors;

/// What a definition is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Module,
    Const,
    Type,
    Var,
    Val,
    Def,
    Action,
    /// A test of the specification itself.
    Run,
}

impl Kind {
    const ALL: [(&'static str, Self); 10] = [
        ("const", Self::Const),
        ("type", Self::Type),
        ("var", Self::Var),
        ("val", Self::Val),
        ("def", Self::Def),
        ("action", Self::Action),
        ("temporal", Self::Val),
        ("invariant", Self::Val),
        ("observation", Self::Val),
        ("run", Self::Run),
    ];

    /// Whether it says what is done, and not what there is.
    pub fn is_rule(self) -> bool {
        matches!(self, Self::Def | Self::Action | Self::Run)
    }

    fn of(word: &str) -> Option<Self> {
        let found = Self::ALL.iter().find(|(named, _)| *named == word);
        found.map(|(_, kind)| *kind)
    }
}

/// A definition, with the lines it is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Def {
    pub name: String,
    pub kind: Kind,
    /// Its lines, from 1, the last one too.
    pub from: usize,
    pub to: usize,
    /// What it is before its body: `orders: Set[Order]`.
    pub says: String,
    /// What the module that is run gives a constant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// It is a `temporal`: it speaks of a whole run, as that something
    /// comes to be, and no one state breaks it.
    #[serde(skip)]
    pub temporal: bool,
    /// Where its first word begins in the text.
    #[serde(skip)]
    at: usize,
    /// Its body, or a constant's and a variable's type, or what comes
    /// after a module's name, by its place in the text.
    #[serde(skip)]
    pub(super) body: Range<usize>,
    /// The names in it, but its own.
    #[serde(skip)]
    uses: BTreeSet<String>,
    /// The variables it gives a new value itself.
    #[serde(skip)]
    changes: BTreeSet<String>,
    /// Of a type of records, its fields.
    #[serde(skip)]
    fields: BTreeSet<String>,
    /// Of a type that is one of several, what each is named.
    #[serde(skip)]
    variants: BTreeSet<String>,
}

impl Def {
    /// Whether `other` is in it.
    pub(super) fn has(&self, other: &Self) -> bool {
        self.at <= other.at && other.body.end <= self.body.end
    }

    /// The type of a constant or of a variable, as it is written.
    pub(super) fn typed(&self) -> &str {
        let typed = self.says.split_once(':');
        typed.map_or("", |(_, typed)| typed.trim())
    }
}

/// Definitions that belong together, with the comment that heads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Section {
    pub title: String,
    pub from: usize,
    pub to: usize,
}

/// A file of the specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct File {
    pub name: String,
    pub lines: Vec<String>,
    /// The colors of `lines`, once a page is told of them (see
    /// [`Self::colored`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<colors::Line>>,
    pub sections: Vec<Section>,
    pub defs: Vec<Def>,
    #[serde(skip)]
    pub(super) syntax: Arc<Syntax>,
    #[serde(skip)]
    pub(super) imports: Vec<Import>,
}

/// An `import` of a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Import {
    /// The module it is in.
    pub within: String,
    /// The module it imports.
    pub module: String,
    pub named: Named,
    /// What it gives the constants of the module it imports.
    pub given: Vec<Given>,
    /// The file it takes that module from, as it is written.
    pub file: Option<String>,
    /// As it is written.
    pub says: String,
}

/// What the names of a module are where it is imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Named {
    /// The names of the module it is imported in too (`import m.*`).
    Own,
    /// Of this, as `m::name`.
    Of(String),
}

/// What an import gives a constant of the module it imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Given {
    name: String,
    value: String,
    /// Where the value begins in the text.
    at: usize,
}

/// A piece of an expression, and what it names of the specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// What the name is: `var`, a name bound where it is read, `field`,
    /// or a definition by its kind (`def`, `action`, `val`, `const`,
    /// `state`, `type`, `variant`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    /// Its type, where that is known.
    #[serde(rename = "is", skip_serializing_if = "Option::is_none")]
    pub typed: Option<String>,
    /// The type of records it is of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// Of a field, the type that has it and its name: `Order.intent`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

impl Piece {
    fn plain(text: String) -> Self {
        Self {
            text,
            symbol: None,
            kind: None,
            typed: None,
            of: None,
            field: None,
        }
    }
}

/// Where a text is in a file: its line, from 1, and where in the line, by
/// the units a page counts a string in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Token {
    /// The file, by its place among those told.
    pub file: usize,
    pub line: usize,
    pub from: usize,
    pub to: usize,
    /// The last line of what the text begins, when it is more than its
    /// own line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<usize>,
}

impl Token {
    /// The bytes `from..to` of `line`, which is the line `number`.
    pub fn in_line(file: usize, number: usize, line: &str, from: usize, to: usize) -> Self {
        let units = |text: &str| text.encode_utf16().count();
        Self {
            file,
            line: number,
            from: units(&line[..from]),
            to: units(&line[..to]),
            until: None,
        }
    }
}

impl File {
    pub fn read(name: &str, text: &str) -> Self {
        let syntax = Syntax::of(text);
        let mut file = Self {
            name: name.to_owned(),
            lines: text.lines().map(str::to_owned).collect(),
            colors: None,
            sections: Vec::new(),
            defs: Vec::new(),
            imports: imports(&syntax),
            syntax: syntax.clone(),
        };
        for module in declared(syntax.root()) {
            file.module(module);
        }
        file.sections = file.sections();
        file
    }

    /// The same file, with the colors of its lines.
    pub fn colored(self) -> Self {
        let language = Language::of_path(Path::new(&self.name));
        let colors = colors::of_lines(language, &self.lines.join("\n"), 0..self.lines.len());
        Self { colors, ..self }
    }

    fn module(&mut self, module: Node<'_>) {
        let Some(name) = module_name(module) else {
            return;
        };
        let named = self.syntax.text(name).to_owned();
        self.defs.push(Def {
            kind: Kind::Module,
            from: module.start_position().row + 1,
            to: module.end_position().row + 1,
            says: format!("module {named}"),
            name: named,
            value: None,
            temporal: false,
            at: module.start_byte(),
            body: name.end_byte()..module.end_byte(),
            uses: BTreeSet::new(),
            changes: BTreeSet::new(),
            fields: BTreeSet::new(),
            variants: BTreeSet::new(),
        });
        for one in declared(module) {
            self.defs.extend(self.def(one));
        }
    }

    /// The definition that `node` is.
    fn def(&self, node: Node<'_>) -> Option<Def> {
        let words = self.syntax.words(node.byte_range());
        let head = usize::from(words.first()?.text == "pure");
        let kind = Kind::of(words.get(head)?.text)?;
        let name = node.child_by_field_name("name")?;
        let last = words.last()?;
        let end = last.at + last.text.len();
        let whole = self.syntax.text[name.start_byte()..end].trim();
        let short = !whole.contains('\n') && whole.chars().count() <= SHORT;
        let says = match first(node, "=") {
            Some(equals) if !(short && matches!(kind, Kind::Val | Kind::Type)) => {
                &self.syntax.text[name.start_byte()..equals.start_byte()]
            }
            _ => whole,
        };
        let body = body(node);
        // A field, and what is given a type, is no use of its name.
        let is_field = |nth: usize| words.get(nth + 1).is_some_and(|next| next.text == ":");
        let names = (head + 2..words.len()).filter(|nth| words[*nth].is == Is::Name);
        let (fields, uses): (Vec<usize>, Vec<usize>) = names.partition(|nth| is_field(*nth));
        let set = |all: Vec<usize>| all.iter().map(|nth| words[*nth].text.to_owned()).collect();
        let changes = body.into_iter().flat_map(|body| self.syntax.changes(body));
        Some(Def {
            name: self.syntax.text(name).to_owned(),
            kind,
            from: words[0].line,
            to: last.line + last.text.matches('\n').count(),
            says: says.split_whitespace().collect::<Vec<_>>().join(" "),
            value: None,
            temporal: words[head].text == "temporal",
            at: words[0].at,
            body: body.map_or(end, |body| body.start_byte())..end,
            uses: set(uses),
            changes: changes.map(|(name, _)| name.to_owned()).collect(),
            fields: if kind == Kind::Type {
                set(fields)
            } else {
                BTreeSet::new()
            },
            variants: body.map_or_default(|body| {
                let variants = self.syntax.variants(body).into_iter();
                variants.map(str::to_owned).collect()
            }),
        })
    }

    /// The definitions by what each comment between them heads: one with
    /// no comment, of the kind of the one before it, is in its section.
    fn sections(&self) -> Vec<Section> {
        let mut sections: Vec<Section> = Vec::new();
        let mut before = None;
        for def in &self.defs {
            let above = self.lines[..def.from - 1].iter().rev();
            let comment = above.take_while(|line| line.trim().starts_with("//"));
            let comments = comment.clone().count();
            match sections.last_mut() {
                Some(section) if comments == 0 && before == Some(def.kind) => section.to = def.to,
                _ => sections.push(Section {
                    title: comment.last().map_or_else(String::new, |line| {
                        line.trim().trim_start_matches('/').trim().to_owned()
                    }),
                    from: def.from - comments,
                    to: if def.kind == Kind::Module {
                        def.from
                    } else {
                        def.to
                    },
                }),
            }
            before = Some(def.kind);
        }
        sections
    }

    /// The text of the body of `def`.
    pub fn body(&self, def: &Def) -> &str {
        &self.syntax.text[def.body.clone()]
    }

    /// What `def` is before its body, from its first word.
    pub(super) fn head(&self, def: &Def) -> &str {
        &self.syntax.text[def.at..def.body.start]
    }

    pub(super) fn node(&self, def: &Def) -> Node<'_> {
        self.syntax.node(def.at..def.body.end)
    }

    /// The comment above `def`, on one line.
    pub(super) fn above(&self, def: &Def) -> Option<String> {
        let above = self.lines.get(..def.from.saturating_sub(1))?.iter().rev();
        let comment = above.take_while(|line| line.trim().starts_with("//"));
        let mut said: Vec<&str> = comment
            .map(|line| line.trim().trim_start_matches('/').trim())
            .collect();
        said.reverse();
        let said = said.join(" ");
        (!said.is_empty()).then_some(said)
    }
}

/// A definition of at most this many letters is told whole.
const SHORT: usize = 72;

/// Where `has` is in `line` with no letter of a longer name beside it.
pub(super) fn whole_words<'l>(line: &'l str, has: &'l str) -> impl Iterator<Item = usize> + 'l {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let begins = has.starts_with(is_name);
    let ends = has.ends_with(is_name);
    line.match_indices(has).filter_map(move |(at, _)| {
        let before = line[..at].chars().next_back().is_some_and(is_name);
        let after = line[at + has.len()..].chars().next().is_some_and(is_name);
        (!(begins && before || ends && after)).then_some(at)
    })
}

/// What a module, or a file, declares: also what comes after what does
/// not read.
fn declared(node: Node<'_>) -> Vec<Node<'_>> {
    let all = parts(node).into_iter();
    all.flat_map(|one| match one.kind() {
        "ERROR" => parts(one),
        _ => vec![one],
    })
    .collect()
}

/// The name of the module that `node` is.
fn module_name(node: Node<'_>) -> Option<Node<'_>> {
    let is_module = node.kind() == "module_definition";
    is_module.then(|| node.child_by_field_name("name"))?
}

/// What each module of a file imports, in the order it is written.
pub(super) fn imports(syntax: &Syntax) -> Vec<Import> {
    let mut all = Vec::new();
    for module in declared(syntax.root()) {
        let Some(within) = module_name(module) else {
            continue;
        };
        let within = syntax.text(within);
        let read = declared(module).into_iter();
        all.extend(read.filter_map(|node| import(syntax, within, node)));
    }
    all
}

/// The import that `node` is, in the module `within`.
fn import(syntax: &Syntax, within: &str, node: Node<'_>) -> Option<Import> {
    first(node, "import")?;
    let text = |of: Node<'_>| syntax.text(of).to_owned();
    let of = |field: &str| node.child_by_field_name(field).map(text);
    let module = of("module")?;
    let given = parts(node).into_iter().filter_map(|one| {
        let value = one.child_by_field_name("value")?;
        Some(Given {
            name: text(one.child_by_field_name("name")?),
            value: text(value),
            at: value.start_byte(),
        })
    });
    Some(Import {
        within: within.to_owned(),
        given: given.collect(),
        named: if first(node, "*").is_some() {
            Named::Own
        } else {
            Named::Of(of("alias").unwrap_or_else(|| module.clone()))
        },
        module,
        file: of("source").map(|file| file.trim_matches('"').to_owned()),
        says: text(node).trim().to_owned(),
    })
}

/// The body of the definition that `node` is, or a constant's and a
/// variable's type.
pub(super) fn body(node: Node<'_>) -> Option<Node<'_>> {
    let field = match node.kind() {
        "constant_declaration" | "variable_declaration" => "type",
        "operator_definition" => "body",
        _ => "value",
    };
    node.child_by_field_name(field)
}

/// What the assignment `node` gives a value.
fn target(node: Node<'_>) -> Option<Node<'_>> {
    // Most nodes are none, and a field is looked for by its name.
    let assigns = node.kind() == "assignment_expression";
    let primed = assigns.then(|| node.child_by_field_name("target"));
    primed.flatten()?.child_by_field_name("name")
}

impl Syntax {
    /// What the type that `node` says may be, when it is one of several.
    pub(super) fn variants(&self, node: Node<'_>) -> Vec<&str> {
        let variants = parts(node).into_iter();
        let variants = variants.filter(|one| one.kind() == "sum_type_variant");
        let names = variants.filter_map(|one| one.child_by_field_name("name"));
        names.map(|name| self.text(name)).collect()
    }

    /// The variables that `node` gives a new value, each with that value,
    /// as `orders' = orders.union(more)`: not one that is said to stay.
    pub(super) fn changes<'t>(
        &'t self,
        node: Node<'t>,
    ) -> impl Iterator<Item = (&'t str, Node<'t>)> {
        let all = within(node).filter_map(|one| Some((one, self.assigned(one)?)));
        all.filter(|(one, _)| !self.stays(*one))
            .map(|(_, assigned)| assigned)
    }

    /// The variable that `node` itself gives a value, with the value.
    pub(super) fn assigned<'t>(&'t self, node: Node<'t>) -> Option<(&'t str, Node<'t>)> {
        let name = target(node)?;
        // `m::orders'` is of the module `m`.
        let name = name.child_by_field_name("name").unwrap_or(name);
        Some((self.text(name), node.child_by_field_name("value")?))
    }

    /// Whether `node` says that a variable stays as it is: `now' = now`.
    pub(super) fn stays(&self, node: Node<'_>) -> bool {
        let value = node.child_by_field_name("value");
        let both = target(node).zip(value);
        both.is_some_and(|(name, value)| self.text(name) == self.text(value))
    }
}

/// All the files of a specification, read as one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spec {
    pub files: Vec<File>,
    /// Where each definition is, but a module, by its name: its file, and
    /// its place among those of the file.
    defs: BTreeMap<String, (usize, usize)>,
    modules: BTreeMap<String, (usize, usize)>,
    /// The type that each variant is of.
    variants: BTreeMap<String, (usize, usize)>,
    /// What the actions that change each variable are made of. The one
    /// that begins a run and the one that chooses among the others say
    /// nothing of one variable.
    changed_by: BTreeMap<String, BTreeSet<String>>,
}

impl Spec {
    /// `files`, each its name and its text, as the module `main` runs
    /// them.
    pub fn read(files: &[(String, String)], main: Option<&str>) -> Self {
        let files = files.iter().map(|(name, text)| File::read(name, text));
        let mut spec = Self {
            files: files.collect(),
            ..Self::default()
        };
        let imports = spec.files.iter().flat_map(|file| &file.imports);
        let imports = imports.filter(|one| main.is_none_or(|main| main == one.within));
        let given = imports.flat_map(|import| &import.given);
        let given: BTreeMap<String, String> = given
            .map(|given| (given.name.clone(), given.value.clone()))
            .collect();
        for (place, file) in spec.files.iter_mut().enumerate() {
            for (nth, def) in file.defs.iter_mut().enumerate() {
                if def.kind == Kind::Const {
                    def.value = given.get(&def.name).cloned();
                }
                let named = if def.kind == Kind::Module {
                    &mut spec.modules
                } else {
                    &mut spec.defs
                };
                named.entry(def.name.clone()).or_insert((place, nth));
                for variant in &def.variants {
                    (spec.variants.entry(variant.clone())).or_insert((place, nth));
                }
            }
        }
        spec.changed_by = spec.changed_by();
        spec
    }

    fn changed_by(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut changed_by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let defs = self.files.iter().flat_map(|file| &file.defs);
        for action in defs {
            if action.kind != Kind::Action || ["init", "step"].contains(&&*action.name) {
                continue;
            }
            let made_of = self.made_of(&action.name);
            let parts = made_of.iter().filter_map(|part| self.def(part));
            for variable in parts.flat_map(|(_, part)| &part.changes) {
                let by = changed_by.entry(variable.clone()).or_default();
                by.extend(made_of.iter().map(|part| (*part).to_owned()));
            }
        }
        changed_by
    }

    fn at(&self, at: Option<&(usize, usize)>) -> Option<(usize, &Def)> {
        at.map(|&(place, nth)| (place, &self.files[place].defs[nth]))
    }

    /// The definition `name`, with the place of its file.
    pub fn def(&self, name: &str) -> Option<(usize, &Def)> {
        self.at(self.defs.get(name))
    }

    /// Whether `name` is a `temporal`, which a search of single states
    /// cannot break.
    pub fn is_temporal(&self, name: &str) -> bool {
        self.def(name).is_some_and(|(_, def)| def.temporal)
    }

    /// What has the lines of `name`: a definition, or else a module.
    pub fn within(&self, name: &str) -> Option<(usize, &Def)> {
        self.def(name).or_else(|| self.at(self.modules.get(name)))
    }

    /// What `symbol` is of: a definition, the type that has it for one of
    /// its kinds, or the one that has it for a field, written
    /// `Order.intent`.
    pub fn symbol(&self, symbol: &str) -> Option<(usize, &Def)> {
        let Some((of, field)) = symbol.split_once('.') else {
            return (self.def(symbol)).or_else(|| self.at(self.variants.get(symbol)));
        };
        let (place, def) = self.def(of)?;
        def.fields.contains(field).then_some((place, def))
    }

    /// The body of `def`, of the file at `place`, in pieces.
    pub fn pieces(&self, (place, def): (usize, &Def), fields: &BTreeSet<&str>) -> Vec<Piece> {
        let words = self.files[place].syntax.words(def.body.clone());
        self.pieces_of(&words, &[], fields)
    }

    /// `words` in pieces, each name of the specification on its own, with
    /// what `notes` has of it; a field by the one of `fields`, written
    /// `Order.intent`, that is of its name. They come on one line, without
    /// the comments between them.
    pub(super) fn pieces_of(
        &self,
        words: &[Word<'_>],
        notes: &[Option<Note>],
        fields: &BTreeSet<&str>,
    ) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut plain = String::new();
        let mut end = 0;
        for (nth, word) in words.iter().enumerate() {
            if nth > 0 && word.at > end {
                plain.push(' ');
            }
            end = word.at + word.text.len();
            let of_record = nth > 0 && words[nth - 1].text == ".";
            let field = || {
                let mut fields = fields.iter().filter_map(|field| field.split_once('.'));
                let field = fields.find(|(_, name)| *name == word.text);
                field.map(|(of, name)| format!("{of}.{name}"))
            };
            // `orders.unique()` is `unique(orders)`.
            let is_called = words.get(nth + 1).is_some_and(|next| next.text == "(");
            let name = || self.symbol(word.text).map(|_| word.text.to_owned());
            let symbol = match (word.is, of_record) {
                (Is::Name, false) => name(),
                (Is::Name, true) if is_called => name(),
                (Is::Name, true) => field(),
                _ => None,
            };
            let note = notes.get(nth).and_then(Option::as_ref);
            if symbol.is_none() && note.is_none() {
                plain.push_str(word.text);
                continue;
            }
            if !plain.is_empty() {
                pieces.push(Piece::plain(std::mem::take(&mut plain)));
            }
            pieces.push(Piece {
                text: word.text.to_owned(),
                symbol,
                kind: note.map(|note| note.kind),
                typed: note.and_then(|note| note.is.text()),
                of: note.and_then(|note| note.of.clone()),
                field: note.and_then(|note| note.field.clone()),
            });
        }
        if !plain.is_empty() {
            pieces.push(Piece::plain(plain));
        }
        pieces
    }

    /// The constant `name`, when the module that is run gives it `true`.
    pub(super) fn is_on(&self, name: &str) -> bool {
        let constant = self.def(name).filter(|(_, def)| def.kind == Kind::Const);
        constant.is_some_and(|(_, def)| def.value.as_deref() == Some("true"))
    }

    /// The constants that something is said to hold only with, as
    /// `CHECKED implies …`, anywhere in a file: the switches, each once,
    /// in the order they are declared.
    pub(super) fn switches(&self) -> Vec<&str> {
        let mut guards = BTreeSet::new();
        for file in &self.files {
            let words = file.syntax.words(0..file.syntax.text.len());
            let guard = words.windows(2).filter_map(|pair| {
                let is = pair[0].is == Is::Name && pair[1].is == Is::Name;
                (is && pair[1].text == "implies").then_some(pair[0].text)
            });
            guards.extend(guard);
        }
        let mut switches = Vec::new();
        for (_, def) in self.all() {
            let name = def.name.as_str();
            if def.kind == Kind::Const && guards.contains(name) && !switches.contains(&name) {
                switches.push(name);
            }
        }
        switches
    }

    /// The `bool` constants that a definition uses and that are before
    /// no `implies`, each with those of `modules` that give it `true`,
    /// in the order they are declared: nothing is said to hold only
    /// with such a one, so no run turns it off alone.
    pub(super) fn plain_flags<'s>(&'s self, modules: &[&'s str]) -> Vec<(&'s str, Vec<&'s str>)> {
        let switches = self.switches();
        let gives_true = |module: &str, constant: &str| {
            let mut given = self.given(module);
            given.any(|(_, given)| given.name == constant && given.value == "true")
        };
        let mut flags: Vec<(&str, Vec<&str>)> = Vec::new();
        for (_, def) in self.all() {
            let name = def.name.as_str();
            let is_flag = def.kind == Kind::Const && def.typed() == "bool";
            if !is_flag || switches.contains(&name) || flags.iter().any(|(one, _)| *one == name) {
                continue;
            }
            if !self.all().any(|(_, other)| other.uses.contains(name)) {
                continue;
            }
            let on = modules.iter().copied();
            let on: Vec<&str> = on.filter(|module| gives_true(module, name)).collect();
            if !on.is_empty() {
                flags.push((name, on));
            }
        }
        flags
    }

    /// What the imports of the module `module` give, each with the place
    /// of its file.
    fn given(&self, module: &str) -> impl Iterator<Item = (usize, &Given)> {
        let place = self.modules.get(module).map(|&(place, _)| place);
        place.into_iter().flat_map(move |place| {
            let imports = self.files[place].imports.iter();
            let imports = imports.filter(move |import| import.within == module);
            imports.flat_map(move |import| import.given.iter().map(move |given| (place, given)))
        })
    }

    /// The module `module` once more, as `named`, with `false` where it
    /// gives `constant` the value `true`, and all else as it is written;
    /// with the place of its file. None of a module that does not give
    /// the constant `true`.
    pub(super) fn off(&self, module: &str, constant: &str, named: &str) -> Option<(usize, String)> {
        let mut all = self
            .given(module)
            .filter(|(_, given)| given.name == constant);
        // Of one given more than once, no one text turns it off.
        let (Some((place, given)), None) = (all.next(), all.next()) else {
            return None;
        };
        if given.value != "true" {
            return None;
        }
        let (_, whole) = self.at(self.modules.get(module))?;
        let text = &self.files[place].syntax.text;
        let (before, after) = (
            &text[whole.body.start..given.at],
            &text[given.at + given.value.len()..whole.body.end],
        );
        Some((place, format!("module {named}{before}false{after}")))
    }

    /// The module `module` once more, as `named`, with `added` after all
    /// that is in it; with the place of its file.
    pub(super) fn ending_with(
        &self,
        module: &str,
        named: &str,
        added: &str,
    ) -> Option<(usize, String)> {
        let (place, whole) = self.at(self.modules.get(module))?;
        let inside = self.files[place].body(whole).strip_suffix('}')?;
        Some((place, format!("module {named}{inside}{added}}}")))
    }

    /// Every definition but the modules, in the order of the files.
    pub(super) fn all(&self) -> impl Iterator<Item = (usize, &Def)> {
        let files = self.files.iter().enumerate();
        files.flat_map(|(place, file)| {
            let defs = file.defs.iter().filter(|def| def.kind != Kind::Module);
            defs.map(move |def| (place, def))
        })
    }

    /// All that `name` is made of, itself too, through every definition
    /// it uses.
    pub(super) fn made_of<'s>(&'s self, name: &'s str) -> BTreeSet<&'s str> {
        let mut all = BTreeSet::new();
        let mut left = vec![name];
        while let Some(name) = left.pop() {
            if let Some((_, def)) = self.def(name) {
                if all.insert(name) {
                    left.extend(def.uses.iter().map(String::as_str));
                }
            } else if self.variants.contains_key(name) {
                all.insert(name);
            }
        }
        all
    }

    /// All that has a say in what `name` is: what it is made of, and what
    /// the actions are made of that change a variable of that.
    pub fn behind<'s>(&'s self, name: &'s str) -> BTreeSet<&'s str> {
        let mut all = self.made_of(name);
        let changed_by = all.iter().filter_map(|part| self.changed_by.get(*part));
        let changed_by: Vec<&str> = changed_by.flatten().map(String::as_str).collect();
        all.extend(changed_by);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = r#"// Orders.
module orders {
  // What our code decides
  const WITHIN: int
  const FAULTS: Set[str]

  type Order = { id: int, intent: int }
  type Message =
    | Request({ n: int })
    | Answer(int)
  pure val INTENTS = Set(1, 2)
  var orders: Set[Order]
  var clock: int
  // Whether an answer is given again.
  pure def isOld(at: int, now: int): bool = and {
    at >= now - WITHIN, // not "isOld"
  }
  action rests = all { orders' = orders }
  action receive = {
    nondet i = INTENTS.oneOf()
    val now = clock + 1
    all { not(isOld(0, now)), orders' = orders.union(Set({ id: 1, intent: i })), clock' = now }
  }
  action tick = all { "late".in(FAULTS), clock' = clock + 1, rests }
  action step = any { receive, tick }
  // To keep
  val one = INTENTS.forall(i => orders.filter(o => o.intent == i).size() <= 1)
}
module now { import orders(WITHIN = 30, FAULTS = Set("late", "lost")).* }
"#;

    fn spec() -> Spec {
        Spec::read(&[("orders.qnt".to_owned(), SPEC.to_owned())], Some("now"))
    }

    #[test]
    fn each_definition_is_found_with_its_lines_and_its_head() {
        let spec = spec();
        let defs: Vec<_> = (spec.files[0].defs.iter())
            .map(|def| (def.says.as_str(), def.from, def.to, def.value.as_deref()))
            .collect();
        assert_eq!(
            defs,
            [
                ("module orders", 2, 28, None),
                ("WITHIN: int", 4, 4, Some("30")),
                ("FAULTS: Set[str]", 5, 5, Some("Set(\"late\", \"lost\")")),
                ("Order = { id: int, intent: int }", 7, 7, None),
                ("Message", 8, 10, None),
                ("INTENTS = Set(1, 2)", 11, 11, None),
                ("orders: Set[Order]", 12, 12, None),
                ("clock: int", 13, 13, None),
                ("isOld(at: int, now: int): bool", 15, 17, None),
                ("rests", 18, 18, None),
                ("receive", 19, 23, None),
                ("tick", 24, 24, None),
                ("step", 25, 25, None),
                (
                    "one = INTENTS.forall(i => orders.filter(o => o.intent == i).size() <= 1)",
                    27,
                    27,
                    None,
                ),
                ("module now", 29, 29, None),
            ]
        );
    }

    #[test]
    fn a_property_is_told_in_pieces_by_what_each_names() {
        let spec = spec();
        let (file, def) = spec.def("one").unwrap();
        let pieces = spec.pieces((file, def), &BTreeSet::from(["Order.intent"]));
        let named: Vec<_> = pieces
            .iter()
            .filter_map(|one| one.symbol.as_deref())
            .collect();
        assert_eq!(named, ["INTENTS", "orders", "Order.intent"]);
        let whole: String = pieces.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(whole, spec.files[file].body(def));
    }

    #[test]
    fn what_a_variable_goes_by_is_found_through_the_actions_that_change_it() {
        let spec = spec();
        let behind = spec.behind("orders");
        for name in ["WITHIN", "isOld", "receive", "clock"] {
            assert!(behind.contains(name), "{name}");
        }
        // `tick` says that the orders stay, and only `step` has both.
        for name in ["FAULTS", "tick", "rests", "step"] {
            assert!(!behind.contains(name), "{name}");
        }
        assert!(spec.behind("clock").contains("FAULTS"));
    }

    fn read(text: &str) -> Spec {
        Spec::read(&[("a.qnt".to_owned(), text.to_owned())], None)
    }
    fn names(text: &str) -> Vec<(String, usize, usize)> {
        let spec = read(text);
        let defs = spec.files[0].defs.iter().skip(1);
        defs.map(|def| (def.name.clone(), def.from, def.to))
            .collect()
    }

    #[test]
    fn what_a_definition_has_before_its_body_is_no_definition_of_the_module() {
        let text = "module bank {
  action step = {
    nondet x = Set(1, 2).oneOf()
    val more = b + x
    b' = more
  }
  invariant noNeg = b >= 0
  pure def twice(x: int): int =
    pure val y = x + 1
    y * 2
  def next(x) = val y = x + 1 y
  val small = b < 3
}
";
        let of = |name: &str, from, to| (name.to_owned(), from, to);
        assert_eq!(
            names(text),
            [
                of("step", 2, 6),
                of("noNeg", 7, 7),
                of("twice", 8, 10),
                of("next", 11, 11),
                of("small", 12, 12),
            ]
        );
    }

    #[test]
    fn a_comment_in_a_val_hides_none_of_its_names() {
        let spec = read(
            "module bank {
  var b: int
  def isSmall(n) = n < 3
  val noNeg = and {
    // never below zero
    b >= 0, b.isSmall(),
  }
}
",
        );
        let pieces = spec.pieces(spec.def("noNeg").unwrap(), &BTreeSet::new());
        let whole: String = pieces.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(whole, "and { b >= 0, b.isSmall(), }");
        let named: Vec<_> = pieces
            .iter()
            .filter_map(|one| one.symbol.as_deref())
            .collect();
        assert_eq!(named, ["b", "b", "isSmall"]);
    }

    #[test]
    fn a_definition_goes_by_what_changes_the_variables_it_is_made_of() {
        let text = "module bank {
  const LATE: Set[str]
  const MOST: int
  var b: int
  var clock: int
  action add = all { b' = b + MOST, clock' = clock }
  action tick = all { \"late\".in(LATE), clock' = clock + 1, b' = b }
  def left = MOST - b
  run aTest = init.then(add).then(tick)
}
";
        let spec = read(text);
        let behind = spec.behind("left");
        assert!(behind.contains("add"));
        assert!(!behind.contains("LATE") && !behind.contains("aTest"));
    }

    #[test]
    fn the_file_of_each_import_is_told_as_it_is_written() {
        let file = File::read(
            "a.qnt",
            "module a {
  import types.* from \"./lib/types\"
  import retry(MOST = 2) as r from \"../shared/retry\"
  import b.*
  val from = \"not/a/file\"
  import invariant.* from \"./invariant\"
  import spec.last from \"spec\" // the last
}
",
        );
        let from = file.imports.iter().filter_map(|one| one.file.as_deref());
        assert_eq!(
            from.collect::<Vec<_>>(),
            ["./lib/types", "../shared/retry", "./invariant", "spec"]
        );
        let most = file.defs.iter().map(|def| def.name.as_str());
        assert_eq!(most.collect::<Vec<_>>(), ["a", "from"]);
    }

    #[test]
    fn a_module_is_made_again_with_one_constant_it_gives_true_given_false() {
        let spec = read(
            "module orders {
  const DEDUP: bool
  const KEEPS: bool
  const WITHIN: int
}
// What our code does.
module now {
  import orders(
    DEDUP = true, // looks first
    KEEPS = true, WITHIN = 30
  ).*
  val truth = true
}
module twice {
  import orders(DEDUP = true, KEEPS = false, WITHIN = 1) as a
  import orders(DEDUP = true, KEEPS = false, WITHIN = 2) as b
}
module open { import orders(DEDUP = true",
        );
        let (file, text) = spec.off("now", "KEEPS", "now_bare").unwrap();
        assert_eq!(file, 0);
        assert_eq!(
            text,
            "module now_bare {
  import orders(
    DEDUP = true, // looks first
    KEEPS = false, WITHIN = 30
  ).*
  val truth = true
}"
        );
        let (_, text) = spec.off("now", "DEDUP", "m").unwrap();
        assert!(text.contains("DEDUP = false, // looks first\n    KEEPS = true,"));
        assert!(text.ends_with("val truth = true\n}"), "{text}");
        for (module, constant) in [
            ("now", "WITHIN"),
            ("twice", "DEDUP"),
            ("twice", "KEEPS"),
            ("orders", "DEDUP"),
            ("open", "DEDUP"),
            ("gone", "DEDUP"),
        ] {
            assert_eq!(spec.off(module, constant, "m"), None, "{module} {constant}");
        }
    }

    #[test]
    fn what_is_no_quint_is_read_without_a_definition() {
        for text in [
            "",
            "module",
            "module {",
            "module a { const",
            "}{)(",
            "module a { val x = \"a",
        ] {
            let _ = Spec::read(&[("a.qnt".to_owned(), text.to_owned())], None);
        }
    }
}
