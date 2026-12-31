//! What each name in a Quint specification is: the types it declares,
//! and, of every definition, the type of each name its body reads, so
//! that a field is told with the type of records that has it. Nothing
//! here checks the specification: a name whose type is not found has
//! none, and what does not read as Quint has fewer names.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::Serialize;

use tree_sitter::Node;

use super::quint::{Def, File, Kind, Piece, Spec, body};
use super::syntax::{Syntax, Word, each, parts};

/// How far in one another types and expressions are read. A call is one
/// further in than the one it is made on, as in `a.f().g()`.
const DEEP: usize = 256;

/// A type, as far as its text is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Type {
    Named(String),
    Set(Box<Type>),
    List(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Tuple(Vec<Type>),
    Record(Vec<(String, Type)>),
    Unknown,
}

impl Type {
    fn named(name: &str) -> Self {
        Self::Named(name.to_owned())
    }

    /// The type that `node` says.
    pub fn of(node: Node<'_>, syntax: &Syntax) -> Self {
        Self::read(node, syntax, 0)
    }

    fn read(node: Node<'_>, syntax: &Syntax, deep: usize) -> Self {
        let read = |node| Self::read(node, syntax, deep + 1);
        let of = |field: &str| node.child_by_field_name(field).map_or(Self::Unknown, read);
        match node.kind() {
            _ if deep > DEEP => Self::Unknown,
            "primitive_type" | "type_variable" | "named_type" => Self::named(syntax.text(node)),
            "set_type" => Self::Set(Box::new(of("element"))),
            "list_type" => Self::List(Box::new(of("element"))),
            "function_type" => Self::Map(Box::new(of("parameter")), Box::new(of("result"))),
            "parenthesized_type" => of("type"),
            "tuple_type" | "unit_type" => {
                Self::Tuple(each(node, "element").into_iter().map(read).collect())
            }
            "record_type" => {
                let fields = fields(node).into_iter();
                let fields = fields.map(|(name, is)| (syntax.text(name).to_owned(), read(is)));
                Self::Record(fields.collect())
            }
            _ => Self::Unknown,
        }
    }

    /// Puts the types it names in `names`, each once.
    fn names(&self, names: &mut Vec<String>) {
        match self {
            Self::Named(name) if !names.contains(name) => names.push(name.clone()),
            Self::Set(of) | Self::List(of) => of.names(names),
            Self::Map(key, value) => {
                key.names(names);
                value.names(names);
            }
            Self::Tuple(parts) => parts.iter().for_each(|part| part.names(names)),
            Self::Record(fields) => fields.iter().for_each(|(_, is)| is.names(names)),
            Self::Named(_) | Self::Unknown => {}
        }
    }

    /// As it is written, when all of it is known.
    pub fn text(&self) -> Option<String> {
        let all = |parts: &[Self]| {
            let parts: Option<Vec<String>> = parts.iter().map(Self::text).collect();
            parts.map(|parts| parts.join(", "))
        };
        Some(match self {
            Self::Named(name) => name.clone(),
            Self::Set(of) => format!("Set[{}]", of.text()?),
            Self::List(of) => format!("List[{}]", of.text()?),
            Self::Map(key, value) => format!("{} -> {}", key.text()?, value.text()?),
            Self::Tuple(parts) => format!("({})", all(parts)?),
            Self::Record(fields) => {
                let fields = fields
                    .iter()
                    .map(|(name, is)| Some(format!("{name}: {}", is.text()?)));
                let fields: Option<Vec<String>> = fields.collect();
                format!("{{ {} }}", fields?.join(", "))
            }
            Self::Unknown => return None,
        })
    }
}

/// What a method of Quint's own binds the names of the operator it is
/// given to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Binds {
    Nothing,
    /// One of what it is called on.
    Each,
    /// What is gathered so far, then one of what it is called on.
    SoFarAndEach,
    EachAndSoFar,
    /// What a map has for a key.
    Value,
}

/// What a method of Quint's own gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gives {
    /// What it is called on.
    Same,
    Each,
    Bool,
    Int,
    Keys,
    Value,
    /// What it is called on, of what its operator gives.
    Mapped,
    /// A map from each to what its operator gives.
    MapBy,
    /// What its first argument is.
    First,
    SetOf,
    ListOf,
    Ints,
}

/// What a method does with the records it is given, or called on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Nothing,
    Adds,
    Removes,
    /// It is made of them: what is around it decides.
    Holds,
}

/// The methods of Quint's own that a type is read through. One that is
/// called as `f(a, b)` is `a.f(b)`.
const METHODS: [(&str, Binds, Gives, Does); 37] = [
    ("forall", Binds::Each, Gives::Bool, Does::Nothing),
    ("exists", Binds::Each, Gives::Bool, Does::Nothing),
    ("filter", Binds::Each, Gives::Same, Does::Removes),
    ("select", Binds::Each, Gives::Same, Does::Removes),
    ("exclude", Binds::Nothing, Gives::Same, Does::Removes),
    ("map", Binds::Each, Gives::Mapped, Does::Nothing),
    ("mapBy", Binds::Each, Gives::MapBy, Does::Nothing),
    ("fold", Binds::SoFarAndEach, Gives::First, Does::Nothing),
    ("foldl", Binds::SoFarAndEach, Gives::First, Does::Nothing),
    ("foldr", Binds::EachAndSoFar, Gives::First, Does::Nothing),
    ("union", Binds::Nothing, Gives::Same, Does::Adds),
    ("intersect", Binds::Nothing, Gives::Same, Does::Nothing),
    ("size", Binds::Nothing, Gives::Int, Does::Nothing),
    ("length", Binds::Nothing, Gives::Int, Does::Nothing),
    ("contains", Binds::Nothing, Gives::Bool, Does::Nothing),
    ("in", Binds::Nothing, Gives::Bool, Does::Nothing),
    ("subseteq", Binds::Nothing, Gives::Bool, Does::Nothing),
    ("oneOf", Binds::Nothing, Gives::Each, Does::Nothing),
    ("chooseSome", Binds::Nothing, Gives::Each, Does::Nothing),
    ("getOnlyElement", Binds::Nothing, Gives::Each, Does::Nothing),
    ("keys", Binds::Nothing, Gives::Keys, Does::Nothing),
    ("get", Binds::Nothing, Gives::Value, Does::Nothing),
    ("set", Binds::Nothing, Gives::Same, Does::Nothing),
    ("setBy", Binds::Value, Gives::Same, Does::Nothing),
    ("put", Binds::Nothing, Gives::Same, Does::Adds),
    ("append", Binds::Nothing, Gives::Same, Does::Adds),
    ("concat", Binds::Nothing, Gives::Same, Does::Adds),
    ("replaceAt", Binds::Nothing, Gives::Same, Does::Nothing),
    ("head", Binds::Nothing, Gives::Each, Does::Nothing),
    ("nth", Binds::Nothing, Gives::Each, Does::Nothing),
    ("tail", Binds::Nothing, Gives::Same, Does::Removes),
    ("slice", Binds::Nothing, Gives::Same, Does::Removes),
    ("indices", Binds::Nothing, Gives::Ints, Does::Nothing),
    ("to", Binds::Nothing, Gives::Ints, Does::Nothing),
    ("not", Binds::Nothing, Gives::Bool, Does::Nothing),
    ("Set", Binds::Nothing, Gives::SetOf, Does::Holds),
    ("List", Binds::Nothing, Gives::ListOf, Does::Holds),
];

fn method(name: &str) -> Option<(Binds, Gives, Does)> {
    let found = METHODS.iter().find(|(named, ..)| *named == name);
    found.map(|&(_, binds, gives, does)| (binds, gives, does))
}

/// The marks between two expressions that make a number of them.
const COUNTS: [&str; 6] = ["+", "-", "*", "/", "%", "^"];

/// A type that the specification declares.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shape {
    /// Its fields, each with its type as it is written.
    Record(Vec<(String, String, Type)>),
    /// What each of its kinds is named.
    Enum(Vec<String>),
    Other(Type),
}

/// A definition before its body.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Head {
    kind: Kind,
    gives: Type,
}

/// What a word of a definition's body is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub kind: &'static str,
    pub is: Type,
    /// The type of records it is of.
    pub of: Option<String>,
    /// Of a field: `Order.intent`.
    pub field: Option<String>,
    /// The field is given a value here, and not read.
    pub written: bool,
}

/// What an expression does with a record, at the word `at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Made {
    /// A record as another, but for `fields`: `{ ...order, paid: true }`.
    Spread {
        at: usize,
        of: String,
        fields: Vec<String>,
    },
    /// A record with all of its fields, put among others when `added`.
    Whole { at: usize, of: String, added: bool },
    /// Some are taken away from those of a type.
    Removes { at: usize, of: String },
}

impl Made {
    pub fn at(&self) -> usize {
        match self {
            Self::Spread { at, .. } | Self::Whole { at, .. } | Self::Removes { at, .. } => *at,
        }
    }
}

/// A definition, word by word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reading<'s> {
    pub syntax: &'s Syntax,
    pub node: Node<'s>,
    pub words: Vec<Word<'s>>,
    /// What each word is, by its place among them: nothing of a
    /// definition that is read with no types.
    pub notes: Vec<Option<Note>>,
    pub made: Vec<Made>,
    /// Where its body begins among the words.
    pub body: usize,
}

impl<'s> Reading<'s> {
    pub fn of(file: &'s File, def: &Def) -> Self {
        Self::read(&file.syntax, file.node(def), &def.body)
    }

    /// The definition `node`, whose body is at `body`.
    fn read(syntax: &'s Syntax, node: Node<'s>, body: &Range<usize>) -> Self {
        let words = syntax.words(node.start_byte().min(body.start)..body.end);
        Self {
            syntax,
            node,
            body: words.partition_point(|word| word.at < body.start),
            words,
            notes: Vec::new(),
            made: Vec::new(),
        }
    }

    pub fn text_is(&self, at: usize, text: &str) -> bool {
        self.words.get(at).is_some_and(|word| word.text == text)
    }

    pub fn text_of(&self, node: Node<'_>) -> &'s str {
        &self.syntax.text[node.byte_range()]
    }

    /// Whether the word at `at` is an action of the specification.
    pub fn is_action(&self, at: usize) -> bool {
        let note = self.notes.get(at).and_then(Option::as_ref);
        note.is_some_and(|note| note.kind == "action")
    }

    /// The place of the first word of `node`, and the one after its last.
    pub fn span(&self, node: Node<'_>) -> (usize, usize) {
        let place = |at: usize| self.words.partition_point(|word| word.at < at);
        (place(node.start_byte()), place(node.end_byte()))
    }

    /// What it is given, in order: `a` and `b` of `def f(a: int, b)`.
    pub fn params(&self) -> impl Iterator<Item = &'s str> {
        let params = each(self.node, "parameter").into_iter();
        let names = params.filter_map(|param| param.child_by_field_name("name"));
        names.map(|name| self.text_of(name))
    }

    /// Where among the words those of `text` are first, whatever is
    /// between them.
    pub fn found(&self, text: &str) -> Option<(usize, usize)> {
        (0..self.words.len()).find_map(|from| {
            let (mut left, mut to) = (text.trim(), from);
            while !left.is_empty() {
                left = left.strip_prefix(self.words.get(to)?.text)?.trim_start();
                to += 1;
            }
            (from < to).then_some((from, to))
        })
    }

    /// The words `from..to` on one line.
    pub fn text(&self, from: usize, to: usize) -> String {
        let words = self.words.get(from..to.min(self.words.len()));
        let mut text = String::new();
        let mut end = 0;
        for (nth, word) in words.unwrap_or_default().iter().enumerate() {
            if nth > 0 && word.at > end {
                text.push(' ');
            }
            end = word.at + word.text.len();
            text.push_str(word.text);
        }
        text
    }

    /// The names of the specification that the words `from..to` read, each
    /// once, in their order.
    pub fn uses(&self, from: usize, to: usize) -> Vec<&'s str> {
        let mut uses = Vec::new();
        for nth in from..to.min(self.words.len()) {
            let note = self.notes.get(nth).and_then(Option::as_ref);
            let of_spec = note.is_some_and(|note| {
                ["def", "action", "val", "const", "state"].contains(&note.kind)
            });
            if of_spec && !uses.contains(&self.words[nth].text) {
                uses.push(self.words[nth].text);
            }
        }
        uses
    }
}

/// A type of the specification, as a page is told it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Declared {
    pub name: String,
    /// `record`, `enum`, or `other`.
    pub kind: &'static str,
    pub file: usize,
    pub from: usize,
    pub to: usize,
    /// The comment above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Field {
    pub name: String,
    /// Its type, as it is written.
    pub is: String,
    /// The types of the specification that its type names.
    pub names: Vec<String>,
}

/// A specification with the type of what each definition reads.
pub(super) struct Typed<'s> {
    pub spec: &'s Spec,
    shapes: BTreeMap<&'s str, Shape>,
    heads: BTreeMap<&'s str, Head>,
    readings: BTreeMap<&'s str, Reading<'s>>,
}

impl<'s> Typed<'s> {
    pub fn of(spec: &'s Spec) -> Self {
        let mut typed = Self {
            spec,
            shapes: BTreeMap::new(),
            heads: BTreeMap::new(),
            readings: BTreeMap::new(),
        };
        let mut defs = Vec::new();
        for (place, def) in spec.all() {
            let name = def.name.as_str();
            if spec
                .def(name)
                .is_none_or(|(_, first)| !std::ptr::eq(first, def))
            {
                continue;
            }
            let file = &spec.files[place];
            let node = file.node(def);
            if def.kind == Kind::Type {
                typed.shapes.insert(name, shape(node, &file.syntax));
                continue;
            }
            let said = match def.kind {
                Kind::Var | Kind::Const => body(node),
                _ => said(node),
            };
            typed.heads.insert(
                name,
                Head {
                    kind: def.kind,
                    gives: said.map_or(Type::Unknown, |said| Type::of(said, &file.syntax)),
                },
            );
            defs.push((name, Reading::of(file, def)));
        }
        // A `val` of no written type is of what its body gives: each is
        // read once, after those above it.
        for (name, read) in defs {
            let mut reader = Reader::new(&typed, read);
            let gives = match reader.typed.heads.get(name).map(|head| head.kind) {
                Some(Kind::Def | Kind::Val | Kind::Action) => reader.definition(reader.read.node),
                _ => Type::Unknown,
            };
            let read = reader.read;
            if let Some(head) = typed.heads.get_mut(name)
                && head.gives == Type::Unknown
            {
                head.gives = gives;
            }
            typed.readings.insert(name, read);
        }
        typed
    }

    /// The definition `name`, word by word.
    pub fn reading(&self, name: &str) -> Option<&Reading<'s>> {
        self.readings.get(name)
    }

    /// The kind of the definition `name`, as a piece says it.
    pub fn kind(&self, name: &str) -> Option<&'static str> {
        self.heads.get(name).map(|head| kind(head.kind))
    }

    /// The type of the variable or constant `name`, or what the
    /// definition `name` gives.
    pub fn gives(&self, name: &str) -> &Type {
        self.heads
            .get(name)
            .map_or(&Type::Unknown, |head| &head.gives)
    }

    /// Whether `name` is a type of records.
    pub fn is_record(&self, name: &str) -> bool {
        matches!(self.shapes.get(name), Some(Shape::Record(_)))
    }

    /// The fields of the type of records `name`, each with its type.
    pub fn fields(&self, name: &str) -> impl Iterator<Item = (&str, &str, &Type)> {
        let fields = match self.shapes.get(name) {
            Some(Shape::Record(fields)) => fields.as_slice(),
            _ => &[],
        };
        fields
            .iter()
            .map(|(name, said, is)| (name.as_str(), said.as_str(), is))
    }

    /// What the type `name` may be, when it is one of several.
    pub fn variants(&self, name: &str) -> Option<&[String]> {
        match self.shapes.get(name)? {
            Shape::Enum(variants) => Some(variants),
            _ => None,
        }
    }

    /// The types of the specification, in the order of the files.
    pub fn types(&self) -> Vec<Declared> {
        let types = self.spec.all().filter(|(_, def)| def.kind == Kind::Type);
        let told = types.filter_map(|(place, def)| {
            let shape = self.shapes.get(def.name.as_str())?;
            let (kind, fields, variants) = match shape {
                Shape::Record(fields) => {
                    let fields = fields.iter().map(|(name, said, is)| {
                        let mut names = Vec::new();
                        is.names(&mut names);
                        names.retain(|name| self.shapes.contains_key(name.as_str()));
                        Field {
                            name: name.clone(),
                            is: said.clone(),
                            names,
                        }
                    });
                    ("record", fields.collect(), Vec::new())
                }
                Shape::Enum(variants) => ("enum", Vec::new(), variants.clone()),
                Shape::Other(_) => ("other", Vec::new(), Vec::new()),
            };
            Some(Declared {
                name: def.name.clone(),
                kind,
                file: place,
                from: def.from,
                to: def.to,
                says: self.spec.files[place].above(def),
                fields,
                variants,
            })
        });
        told.collect()
    }

    /// `ty`, with the type it is another name of in its place.
    pub fn plain(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        for _ in 0..DEEP {
            let Type::Named(name) = &ty else { break };
            let Some(Shape::Other(other)) = self.shapes.get(name.as_str()) else {
                break;
            };
            ty = other.clone();
        }
        ty
    }

    fn each(&self, ty: &Type) -> Type {
        match self.plain(ty) {
            Type::Set(each) | Type::List(each) => *each,
            _ => Type::Unknown,
        }
    }

    /// The types of records that a value of `ty` is, or is made of, but
    /// for what its records have in their fields.
    pub fn holds(&self, ty: &Type) -> Vec<String> {
        let mut holds = Vec::new();
        self.held(ty, &mut holds, 0);
        holds
    }

    fn held(&self, ty: &Type, holds: &mut Vec<String>, deep: usize) {
        if deep > DEEP {
            return;
        }
        match self.plain(ty) {
            Type::Named(name) => {
                if self.is_record(&name) && !holds.contains(&name) {
                    holds.push(name);
                }
            }
            Type::Set(each) | Type::List(each) => self.held(&each, holds, deep + 1),
            Type::Map(key, value) => {
                self.held(&key, holds, deep + 1);
                self.held(&value, holds, deep + 1);
            }
            Type::Tuple(parts) => {
                for part in &parts {
                    self.held(part, holds, deep + 1);
                }
            }
            Type::Record(_) | Type::Unknown => {}
        }
    }

    /// The type of the field `name` of a value of `ty`, and the type of
    /// records that has it.
    fn field(&self, ty: &Type, name: &str) -> (Option<String>, Type) {
        match self.plain(ty) {
            Type::Named(of) => {
                let mut fields = self.fields(&of);
                let found = fields.find(|(field, ..)| *field == name);
                match found {
                    Some((.., is)) => (Some(of.clone()), is.clone()),
                    None => (None, Type::Unknown),
                }
            }
            Type::Record(fields) => {
                let found = fields.into_iter().find(|(field, _)| field == name);
                (None, found.map_or(Type::Unknown, |(_, is)| is))
            }
            Type::Tuple(parts) => {
                let nth = name
                    .strip_prefix('_')
                    .and_then(|nth| nth.parse::<usize>().ok());
                let part = nth.and_then(|nth| parts.get(nth.checked_sub(1)?).cloned());
                (None, part.unwrap_or(Type::Unknown))
            }
            _ => (None, Type::Unknown),
        }
    }

    /// The one type of records that has the fields `names`, and no other.
    fn of_fields(&self, names: &BTreeSet<&str>) -> Option<&'s str> {
        let mut found = self.shapes.iter().filter(|(_, shape)| match shape {
            Shape::Record(fields) => {
                let fields: BTreeSet<&str> = fields.iter().map(|(name, ..)| &**name).collect();
                fields == *names
            }
            _ => false,
        });
        let (first, _) = found.next()?;
        found.next().is_none().then_some(*first)
    }

    /// The type that has `name` for one of its kinds.
    fn variant(&self, name: &str) -> Option<&'s str> {
        let mut enums = self.shapes.iter();
        let found = enums.find(|(_, shape)| match shape {
            Shape::Enum(variants) => variants.iter().any(|variant| variant == name),
            _ => false,
        });
        found.map(|(of, _)| *of)
    }

    /// The words `from..to` of `read`, in pieces.
    pub fn pieces(
        &self,
        read: &Reading<'_>,
        (from, to): (usize, usize),
        fields: &BTreeSet<&str>,
    ) -> Vec<Piece> {
        let to = to.min(read.words.len());
        let from = from.min(to);
        (self.spec).pieces_of(&read.words[from..to], &read.notes[from..to], fields)
    }

    /// The same without each constant that the module that is run gives
    /// `true`, where what follows is said to hold only with it
    /// (`CHECKED implies …`), and the first such constant: none when
    /// there is no such constant.
    pub fn shown(
        &self,
        read: &Reading<'_>,
        (from, to): (usize, usize),
        fields: &BTreeSet<&str>,
    ) -> Option<(Vec<Piece>, String)> {
        let to = to.min(read.words.len());
        let is_switch = |nth: usize| {
            let begins = nth == from || ["{", "(", ","].contains(&read.words[nth - 1].text);
            let is_const = (read.notes[nth].as_ref()).is_some_and(|note| note.kind == "const");
            begins && is_const && read.text_is(nth + 1, "implies") && nth + 2 < to
        };
        let switches: Vec<usize> = (from..to)
            .filter(|nth| is_switch(*nth) && self.spec.is_on(read.words[*nth].text))
            .collect();
        let first = read.words.get(*switches.first()?)?.text.to_owned();
        let kept = (from..to).filter(|nth| {
            !switches.contains(nth)
                && !nth
                    .checked_sub(1)
                    .is_some_and(|one| switches.contains(&one))
        });
        let (words, notes): (Vec<Word<'_>>, Vec<Option<Note>>) = kept
            .map(|nth| (read.words[nth], read.notes[nth].clone()))
            .unzip();
        Some((self.spec.pieces_of(&words, &notes, fields), first))
    }

    /// The expression `text`, which is of no definition, in pieces.
    pub fn expression(&self, text: &str, fields: &BTreeSet<&str>) -> Vec<Piece> {
        let text = text.trim();
        let (syntax, at) = Syntax::part(text);
        let all = at..at + text.len();
        let mut reader = Reader::new(self, Reading::read(&syntax, syntax.node(all.clone()), &all));
        reader.walk(reader.read.node);
        let read = reader.read;
        self.pieces(&read, (read.body, read.words.len()), fields)
    }
}

fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Var => "state",
        Kind::Const => "const",
        Kind::Val => "val",
        Kind::Action => "action",
        Kind::Type => "type",
        Kind::Def | Kind::Run | Kind::Module => "def",
    }
}

/// The type that the definition `node` says it gives.
fn said(node: Node<'_>) -> Option<Node<'_>> {
    let said = node.child_by_field_name("type");
    said.or_else(|| node.child_by_field_name("return_type"))
}

/// The fields of the type of records `node`: the name of each, and its
/// type.
fn fields<'t>(node: Node<'t>) -> Vec<(Node<'t>, Node<'t>)> {
    let all = parts(node).into_iter();
    let field = |one: Node<'t>, field| one.child_by_field_name(field);
    all.filter_map(|one| field(one, "name").zip(field(one, "type")))
        .collect()
}

/// What the type that `node` declares is.
fn shape(node: Node<'_>, syntax: &Syntax) -> Shape {
    let Some(said) = body(node) else {
        return Shape::Other(Type::Unknown);
    };
    match said.kind() {
        "record_type" => {
            let fields = fields(said).into_iter().map(|(name, is)| {
                let written: Vec<&str> = syntax.text(is).split_whitespace().collect();
                (
                    syntax.text(name).to_owned(),
                    written.join(" "),
                    Type::of(is, syntax),
                )
            });
            Shape::Record(fields.collect())
        }
        "sum_type" => {
            let variants = syntax.variants(said).into_iter();
            Shape::Enum(variants.map(str::to_owned).collect())
        }
        _ => Shape::Other(Type::of(said, syntax)),
    }
}

/// Reads a definition, and keeps what each word of it is.
struct Reader<'t, 's> {
    typed: &'t Typed<'s>,
    read: Reading<'s>,
    /// The names bound where the reader is, the innermost last.
    scope: Vec<(&'s str, Type)>,
    /// What is read is put among others.
    adding: bool,
    deep: usize,
}

impl<'t, 's> Reader<'t, 's> {
    fn new(typed: &'t Typed<'s>, mut read: Reading<'s>) -> Self {
        read.notes = vec![None; read.words.len()];
        Self {
            typed,
            read,
            scope: Vec::new(),
            adding: false,
            deep: 0,
        }
    }

    /// Reads the body of the definition `node`, with what it is given
    /// bound, and answers the type of what it comes to.
    fn definition(&mut self, node: Node<'s>) -> Type {
        let bound = self.scope.len();
        for param in each(node, "parameter") {
            let is = param.child_by_field_name("type");
            let is = is.map_or(Type::Unknown, |is| Type::of(is, self.read.syntax));
            let name = param.child_by_field_name("name").unwrap_or(param);
            self.scope.push((self.read.text_of(name), is));
        }
        let gives = body(node).map_or(Type::Unknown, |body| self.walk(body));
        self.scope.truncate(bound);
        gives
    }

    fn keep(&mut self, name: Node<'s>, note: Note) {
        let (at, to) = self.read.span(name);
        if at < to {
            self.read.notes[at] = Some(note);
        }
    }

    fn note(&mut self, name: Node<'s>, kind: &'static str, is: &Type) {
        let note = Note {
            kind,
            is: is.clone(),
            of: self.typed.holds(is).into_iter().next(),
            field: None,
            written: false,
        };
        self.keep(name, note);
    }

    /// Reads the expression `node`, and answers its type.
    fn walk(&mut self, node: Node<'s>) -> Type {
        let is = self.part(node);
        let is_whole = [
            "name_reference",
            "namespace_access_expression",
            "call_expression",
        ];
        if self.adding
            && is_whole.contains(&node.kind())
            && let Some(of) = self.record_of(&is)
        {
            self.read.made.push(Made::Whole {
                at: self.read.span(node).0,
                of,
                added: true,
            });
        }
        is
    }

    /// [`Self::walk`] of what something else is read of, or called on: a
    /// record there is not what is added.
    fn part(&mut self, node: Node<'s>) -> Type {
        if self.deep > DEEP {
            return Type::Unknown;
        }
        self.deep += 1;
        let of = |field: &str| node.child_by_field_name(field);
        let is = match node.kind() {
            "integer_literal" => Type::named("int"),
            "boolean_literal" => Type::named("bool"),
            "string_literal" => Type::named("str"),
            "name_reference" | "identifier" | "named_type" => self.named(node),
            "namespace_access_expression" => self.known(last(node)).unwrap_or(Type::Unknown),
            "call_expression" => self.called(node),
            "ufcs_call_expression" => {
                let on = of("receiver").map_or(Type::Unknown, |on| self.part(on));
                let name = of("method").unwrap_or(node);
                self.method(name, Some(on), each(node, "argument"))
            }
            "field_access_expression" => {
                let on = of("object").map_or(Type::Unknown, |on| self.part(on));
                of("field").map_or(Type::Unknown, |name| self.field(name, &on, false))
            }
            "index_expression" => {
                let on = of("collection").map_or(Type::Unknown, |on| self.part(on));
                self.all(each(node, "index"));
                self.typed.each(&on)
            }
            "record_literal" | "record_type" => self.record(node),
            "tuple_literal" | "unit_literal" => Type::Tuple(self.all(each(node, "element"))),
            "block_expression" | "nested_definition_expression" => {
                let bound = self.scope.len();
                for one in [each(node, "binding"), each(node, "definition")].concat() {
                    self.bind(one);
                }
                let gives = of("expression").or_else(|| of("body"));
                let gives = gives.map_or(Type::Unknown, |gives| self.walk(gives));
                self.scope.truncate(bound);
                gives
            }
            "if_expression" => {
                self.all(each(node, "condition"));
                let gives = of("consequence").map_or(Type::Unknown, |then| self.walk(then));
                self.all(each(node, "alternative"));
                gives
            }
            "binary_expression" => {
                self.all([each(node, "left"), each(node, "right")].concat());
                let counts = of("operator").is_some_and(|mark| COUNTS.contains(&mark.kind()));
                Type::named(if counts { "int" } else { "bool" })
            }
            "all_expression"
            | "any_expression"
            | "and_block_expression"
            | "or_block_expression"
            | "assignment_expression" => {
                self.all(parts(node));
                Type::named("bool")
            }
            "list_literal" => {
                self.all(parts(node));
                Type::Unknown
            }
            // What is one of what it is made of, or does not read.
            _ => {
                let all = self.all(parts(node));
                all.into_iter().next().unwrap_or(Type::Unknown)
            }
        };
        self.deep -= 1;
        is
    }

    /// The type of each of `nodes`, read in turn.
    fn all(&mut self, nodes: Vec<Node<'s>>) -> Vec<Type> {
        nodes.into_iter().map(|node| self.walk(node)).collect()
    }

    fn is_bound(&self, name: &str) -> bool {
        self.scope.iter().any(|(bound, _)| *bound == name)
    }

    /// Reads the `val` or `nondet` that `node` is, and binds its name
    /// until what it is in ends.
    fn bind(&mut self, node: Node<'s>) {
        let adding = std::mem::replace(&mut self.adding, false);
        let given = self.definition(node);
        self.adding = adding;
        let name = node.child_by_field_name("name");
        let name = name.filter(|name| name.kind() == "identifier");
        if let Some(name) = name.filter(|_| node.child_by_field_name("parameter").is_none()) {
            let is = said(node).map_or(given, |said| Type::of(said, self.read.syntax));
            self.note(name, "var", &is);
            self.scope.push((self.read.text_of(name), is));
        }
    }

    /// The type of records that a value of `is` is one of.
    fn record_of(&self, is: &Type) -> Option<String> {
        match self.typed.plain(is) {
            Type::Named(name) if self.typed.is_record(&name) => Some(name),
            _ => None,
        }
    }

    /// The field `name` of a value of `on`, which is given a value here
    /// if `written`.
    fn field(&mut self, name: Node<'s>, on: &Type, written: bool) -> Type {
        let named = self.read.text_of(name);
        let (of, is) = self.typed.field(on, named);
        if let Some(of) = of {
            let note = Note {
                kind: "field",
                is: is.clone(),
                field: Some(format!("{of}.{named}")),
                of: Some(of),
                written,
            };
            self.keep(name, note);
        }
        is
    }

    /// The name `node`, which is not called.
    fn named(&mut self, node: Node<'s>) -> Type {
        let name = self.read.text_of(node);
        let bound = self.scope.iter().rev().find(|(bound, _)| *bound == name);
        if let Some((_, is)) = bound {
            let is = is.clone();
            self.note(node, "var", &is);
            return is;
        }
        if let Some(is) = self.known(node) {
            return is;
        }
        if self.typed.shapes.contains_key(name) {
            self.note(node, "type", &Type::Unknown);
        }
        Type::Unknown
    }

    /// What `node` names of the specification's definitions and of the
    /// kinds of its types.
    fn known(&mut self, node: Node<'s>) -> Option<Type> {
        let name = self.read.text_of(node);
        let (kind, is) = match self.typed.heads.get(name) {
            Some(head) => (kind(head.kind), head.gives.clone()),
            None => ("variant", Type::named(self.typed.variant(name)?)),
        };
        self.note(node, kind, &is);
        Some(is)
    }

    /// The call `node` of what is named before what it is given.
    fn called(&mut self, node: Node<'s>) -> Type {
        let args = each(node, "argument");
        let Some(name) = node.child_by_field_name("function").map(last) else {
            return Type::Unknown;
        };
        let text = self.read.text_of(name);
        if name.kind() == "reserved_operator" {
            self.all(args);
            return Type::named("bool");
        }
        if !self.is_bound(text) {
            if let Some(is) = self.known(name) {
                self.given(args);
                return is;
            }
            if method(text).is_some() {
                return self.method(name, None, args);
            }
        }
        self.given(args);
        Type::Unknown
    }

    /// Reads what a definition of the specification is called with.
    fn given(&mut self, args: Vec<Node<'s>>) {
        let adding = std::mem::replace(&mut self.adding, false);
        self.all(args);
        self.adding = adding;
    }

    /// The method `name`, called on a value of `on`, or else on the first
    /// of `args`.
    fn method(&mut self, name: Node<'s>, on: Option<Type>, args: Vec<Node<'s>>) -> Type {
        let text = self.read.text_of(name);
        let Some((binds, gives, does)) = method(text) else {
            let is = self
                .typed
                .heads
                .get(text)
                .map(|head| (kind(head.kind), head.gives.clone()));
            if let Some((kind, is)) = &is {
                self.note(name, kind, is);
            }
            self.given(args);
            return is.map_or(Type::Unknown, |(_, is)| is);
        };
        let was = self.adding;
        self.adding = match does {
            Does::Adds => true,
            Does::Holds => was,
            Does::Nothing | Does::Removes => false,
        };
        let mut nodes = args.into_iter();
        let on = match on {
            Some(on) => on,
            None => nodes.next().map_or(Type::Unknown, |on| self.walk(on)),
        };
        if does == Does::Removes
            && let Some(of) = self.typed.holds(&on).into_iter().next()
        {
            let (at, _) = self.read.span(name);
            self.read.made.push(Made::Removes { at, of });
        }
        let mut args: Vec<Type> = Vec::new();
        for node in nodes {
            if node.kind() != "lambda_expression" {
                args.push(self.walk(node));
                continue;
            }
            let each_of = self.typed.each(&on);
            let so_far = args.first().cloned().unwrap_or(Type::Unknown);
            let bound: Vec<Type> = match binds {
                Binds::Each => vec![each_of],
                Binds::SoFarAndEach => vec![so_far, each_of],
                Binds::EachAndSoFar => vec![each_of, so_far],
                Binds::Value => match self.typed.plain(&on) {
                    Type::Map(_, value) => vec![*value],
                    _ => Vec::new(),
                },
                Binds::Nothing => Vec::new(),
            };
            args.push(self.operator(node, bound));
        }
        self.adding = was;
        let last = || args.last().cloned().unwrap_or(Type::Unknown);
        match gives {
            Gives::Same => on,
            Gives::Each => self.typed.each(&on),
            Gives::Bool => Type::named("bool"),
            Gives::Int => Type::named("int"),
            Gives::Ints => Type::Set(Box::new(Type::named("int"))),
            Gives::Keys => match self.typed.plain(&on) {
                Type::Map(key, _) => Type::Set(key),
                _ => Type::Unknown,
            },
            Gives::Value => match self.typed.plain(&on) {
                Type::Map(_, value) => *value,
                _ => Type::Unknown,
            },
            Gives::Mapped => match self.typed.plain(&on) {
                Type::Set(_) => Type::Set(Box::new(last())),
                Type::List(_) => Type::List(Box::new(last())),
                _ => Type::Unknown,
            },
            Gives::MapBy => Type::Map(Box::new(self.typed.each(&on)), Box::new(last())),
            Gives::First => match args.first() {
                Some(Type::Unknown) | None => last(),
                Some(first) => first.clone(),
            },
            Gives::SetOf => Type::Set(Box::new(on)),
            Gives::ListOf => Type::List(Box::new(on)),
        }
    }

    /// Reads the operator `node`, as `x => …` or `(x, y) => …`, whose names
    /// are bound to values of `bound`, and answers what its body gives.
    fn operator(&mut self, node: Node<'s>, bound: Vec<Type>) -> Type {
        let before = self.scope.len();
        let mut bound = bound.into_iter();
        for param in each(node, "parameter") {
            let is = bound.next().unwrap_or(Type::Unknown);
            if param.kind() != "tuple_pattern" {
                self.note(param, "var", &is);
                self.scope.push((self.read.text_of(param), is));
            }
        }
        let adding = std::mem::replace(&mut self.adding, false);
        let gives = node.child_by_field_name("body");
        let gives = gives.map_or(Type::Unknown, |gives| self.walk(gives));
        self.adding = adding;
        self.scope.truncate(before);
        gives
    }

    /// The record that `node` makes.
    fn record(&mut self, node: Node<'s>) -> Type {
        let adding = std::mem::replace(&mut self.adding, false);
        let mut base = None;
        let mut fields: Vec<(Node<'s>, Type)> = Vec::new();
        for part in parts(node) {
            let value = part.child_by_field_name("value");
            let Some(value) = value.or_else(|| part.child_by_field_name("type")) else {
                continue;
            };
            let is = self.walk(value);
            match part.child_by_field_name("name") {
                Some(name) => fields.push((name, is)),
                None => base = Some(is),
            }
        }
        self.adding = adding;
        let names = fields.iter().map(|(name, _)| self.read.text_of(*name));
        let of = if let Some(base) = &base {
            self.record_of(base)
        } else {
            let names: BTreeSet<&str> = names.clone().collect();
            self.typed.of_fields(&names).map(str::to_owned)
        };
        let names: Vec<String> = names.map(str::to_owned).collect();
        let Some(of) = of else {
            let fields = names.into_iter().zip(fields.into_iter().map(|(_, is)| is));
            return base.unwrap_or_else(|| Type::Record(fields.collect()));
        };
        let gives = Type::Named(of.clone());
        for (name, _) in fields {
            self.field(name, &gives, true);
        }
        let (at, _) = self.read.span(node);
        self.read.made.push(match base {
            Some(_) => Made::Spread {
                at,
                of,
                fields: names,
            },
            None => Made::Whole {
                at,
                of,
                added: adding,
            },
        });
        gives
    }
}

/// The name at the end of `node`: `f` of `m::f`.
pub(super) fn last(node: Node<'_>) -> Node<'_> {
    each(node, "member").pop().unwrap_or(node)
}
