//! What each name in a Quint specification is: the types it declares,
//! and, of every definition, the type of each name its body reads, so
//! that a field is told with the type of records that has it. Nothing
//! here checks the specification: a name whose type is not found has
//! none, and what does not read as Quint has fewer names.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::quint::{Is, Kind, Piece, Spec, Word, deeper, words};

/// How far in brackets a text is read.
const DEEP: usize = 64;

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

    /// The type that `words` say.
    fn read(words: &[Word<'_>]) -> Self {
        let mut at = 0;
        let read = Self::arrow(words, &mut at, 0);
        if at == words.len() {
            read
        } else {
            Self::Unknown
        }
    }

    fn arrow(words: &[Word<'_>], at: &mut usize, deep: usize) -> Self {
        let left = Self::atom(words, at, deep);
        if words.get(*at).is_some_and(|word| word.text == "->") {
            *at += 1;
            let right = Self::arrow(words, at, deep + 1);
            return Self::Map(Box::new(left), Box::new(right));
        }
        left
    }

    fn atom(words: &[Word<'_>], at: &mut usize, deep: usize) -> Self {
        let is = |at: usize, text: &str| words.get(at).is_some_and(|word| word.text == text);
        let Some(word) = words.get(*at).filter(|_| deep < DEEP) else {
            *at = words.len() + 1;
            return Self::Unknown;
        };
        *at += 1;
        match (word.is, word.text) {
            (Is::Name, "Set" | "List") if is(*at, "[") => {
                *at += 1;
                let inner = Box::new(Self::arrow(words, at, deep + 1));
                if !is(*at, "]") {
                    *at = words.len() + 1;
                    return Self::Unknown;
                }
                *at += 1;
                if word.text == "Set" {
                    Self::Set(inner)
                } else {
                    Self::List(inner)
                }
            }
            (Is::Name, name) if !is(*at, "[") => Self::named(name),
            (Is::Mark, "(") => {
                let mut parts = Vec::new();
                while !is(*at, ")") {
                    parts.push(Self::arrow(words, at, deep + 1));
                    if is(*at, ",") {
                        *at += 1;
                    } else if !is(*at, ")") {
                        *at = words.len() + 1;
                        return Self::Unknown;
                    }
                }
                *at += 1;
                match parts.len() {
                    1 => parts.remove(0),
                    _ => Self::Tuple(parts),
                }
            }
            (Is::Mark, "{") => {
                let mut fields = Vec::new();
                while !is(*at, "}") {
                    let name = words.get(*at).filter(|word| word.is == Is::Name);
                    let (Some(name), true) = (name, is(*at + 1, ":")) else {
                        *at = words.len() + 1;
                        return Self::Unknown;
                    };
                    *at += 2;
                    fields.push((name.text.to_owned(), Self::arrow(words, at, deep + 1)));
                    if is(*at, ",") {
                        *at += 1;
                    } else if !is(*at, "}") {
                        *at = words.len() + 1;
                        return Self::Unknown;
                    }
                }
                *at += 1;
                Self::Record(fields)
            }
            _ => {
                *at = words.len() + 1;
                Self::Unknown
            }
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

/// The words between two expressions that make one of them.
const BETWEEN: [&str; 17] = [
    "+", "-", "*", "/", "%", "^", "==", "!=", "<", ">", "<=", ">=", "and", "or", "implies", "iff",
    "=>",
];
/// Those of them that give a number.
const COUNTS: [&str; 6] = ["+", "-", "*", "/", "%", "^"];
/// The words that are no name of the specification's.
const KEYWORDS: [&str; 12] = [
    "if", "else", "and", "or", "implies", "iff", "all", "any", "match", "pure", "val", "nondet",
];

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
    params: Vec<(String, Type)>,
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Reading<'s> {
    pub words: Vec<Word<'s>>,
    /// What each word is, by its place among them.
    pub notes: Vec<Option<Note>>,
    pub made: Vec<Made>,
    /// Where its body begins among the words.
    pub body: usize,
    /// The line of its first word, from 1.
    pub line: usize,
}

impl<'s> Reading<'s> {
    pub fn text_is(&self, at: usize, text: &str) -> bool {
        self.words.get(at).is_some_and(|word| word.text == text)
    }

    pub fn is_name(&self, at: usize) -> bool {
        self.words.get(at).is_some_and(|word| word.is == Is::Name)
    }

    /// The place of the word that closes what the word at `open` opens,
    /// before `to`, or `to`.
    pub fn close(&self, open: usize, to: usize) -> usize {
        let to = to.min(self.words.len());
        let mut depth = 0_usize;
        for (nth, word) in self.words.iter().enumerate().take(to).skip(open) {
            deeper(&mut depth, word);
            if depth == 0 {
                return nth;
            }
        }
        to
    }

    /// The parts of `from..to` that a `,` outside any bracket divides.
    pub fn parts(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let to = to.min(self.words.len());
        let mut parts = Vec::new();
        let (mut depth, mut begins) = (0_usize, from);
        for (nth, word) in self.words.iter().enumerate().take(to).skip(from) {
            if depth == 0 && word.text == "," {
                parts.push((begins, nth));
                begins = nth + 1;
            }
            deeper(&mut depth, word);
        }
        parts.push((begins, to));
        parts.retain(|(from, to)| from < to);
        parts
    }

    /// Where the expression that begins at `at` ends, before `to`.
    pub fn after(&self, at: usize, to: usize) -> usize {
        self.after_deep(at, to, 0)
    }

    fn after_deep(&self, mut at: usize, to: usize, deep: usize) -> usize {
        let to = to.min(self.words.len());
        if deep > DEEP {
            return to;
        }
        while at < to {
            let opens = |at: usize| self.text_is(at, "{") || self.text_is(at, "(");
            at = match self.words[at].text {
                "if" => {
                    let mut next = at + 1;
                    if self.text_is(next, "(") {
                        next = self.close(next, to) + 1;
                    }
                    next = self.after_deep(next, to, deep + 1);
                    if next < to && self.text_is(next, "else") {
                        next = self.after_deep(next + 1, to, deep + 1);
                    }
                    next
                }
                "match" => {
                    let next = self.after_chain(at + 1, to);
                    if next < to && self.text_is(next, "{") {
                        self.close(next, to) + 1
                    } else {
                        next
                    }
                }
                "and" | "or" | "all" | "any" if opens(at + 1) => self.close(at + 1, to) + 1,
                _ => self.after_chain(at, to),
            };
            if at < to && BETWEEN.contains(&self.words[at].text) {
                at += 1;
            } else {
                break;
            }
        }
        at.min(to)
    }

    /// Where the name, text or bracket at `at` ends, with what is called
    /// or read of it.
    pub fn after_chain(&self, at: usize, to: usize) -> usize {
        let Some(first) = self.words.get(at).filter(|_| at < to) else {
            return to;
        };
        let opens = |at: usize| ["(", "[", "{"].iter().any(|open| self.text_is(at, open));
        let mut next = if first.is == Is::Mark && opens(at) {
            self.close(at, to) + 1
        } else if first.is == Is::Name && self.text_is(at + 1, "(") {
            self.close(at + 1, to) + 1
        } else {
            at + 1
        };
        while next < to {
            if self.text_is(next, ".") && self.is_name(next + 1) {
                next += 2;
                if next < to && self.text_is(next, "(") {
                    next = self.close(next, to) + 1;
                }
            } else if self.text_is(next, "[") {
                next = self.close(next, to) + 1;
            } else {
                break;
            }
        }
        next.min(to)
    }

    /// Whether the `{` at `open`, closed at `close`, makes a record.
    pub fn is_record(&self, open: usize, close: usize) -> bool {
        let spreads = (1..=3).all(|nth| self.text_is(open + nth, "."));
        let names = self.is_name(open + 1) && self.text_is(open + 2, ":");
        open + 1 < close && (spreads || names)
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
            let of_spec = self.notes[nth].as_ref().is_some_and(|note| {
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
        let mut bodies = Vec::new();
        for (place, def) in spec.all() {
            let name = def.name.as_str();
            if spec
                .def(name)
                .is_none_or(|(_, first)| !std::ptr::eq(first, def))
            {
                continue;
            }
            let (whole, body) = spec.files[place].whole(def);
            let words = words(whole);
            let body = words.iter().position(|word| word.at >= body);
            let body = body.unwrap_or(words.len());
            if def.kind == Kind::Type {
                typed.shapes.insert(name, shape(&words, whole));
                continue;
            }
            typed.heads.insert(name, head(def.kind, &words, body));
            bodies.push((def, words, body));
        }
        // A `val` of no written type is of what its body gives: each is
        // read once, after those above it.
        for (def, words, body) in bodies {
            let name = def.name.as_str();
            let has_body = !matches!(def.kind, Kind::Var | Kind::Const | Kind::Run);
            let mut reader = Reader::new(&typed, words, body, def.from);
            if has_body {
                reader.params(name);
                let gives = reader.walk(body, reader.read.words.len());
                let head = typed.heads.get(name);
                if head.is_some_and(|head| head.gives == Type::Unknown) {
                    let read = reader.read;
                    typed
                        .heads
                        .entry(name)
                        .and_modify(|head| head.gives = gives);
                    typed.readings.insert(name, read);
                    continue;
                }
            }
            let read = reader.read;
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

    /// The types of the specification, in the order of the files.
    pub fn types(&self) -> Vec<Declared> {
        let types = self.spec.all().filter(|(_, def)| def.kind == Kind::Type);
        let told = types.filter_map(|(place, def)| {
            let shape = self.shapes.get(def.name.as_str())?;
            let is_type = |name: &str| self.shapes.contains_key(name);
            let (kind, fields, variants) = match shape {
                Shape::Record(fields) => {
                    let fields = fields.iter().map(|(name, said, _)| Field {
                        name: name.clone(),
                        is: said.clone(),
                        names: names(said, &is_type),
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
    fn plain(&self, ty: &Type) -> Type {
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
        let words = words(text);
        let mut reader = Reader::new(self, words, 0, 1);
        reader.walk(0, reader.read.words.len());
        let read = reader.read;
        self.pieces(&read, (0, read.words.len()), fields)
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

/// The names in `text` that `is_type` knows, each once.
fn names(text: &str, is_type: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for word in words(text) {
        if word.is == Is::Name && is_type(word.text) && !names.iter().any(|one| one == word.text) {
            names.push(word.text.to_owned());
        }
    }
    names
}

/// Where the first `=` outside any bracket is among `words`.
fn equals(words: &[Word<'_>]) -> Option<usize> {
    let mut depth = 0_usize;
    words.iter().position(|word| {
        deeper(&mut depth, word);
        depth == 0 && word.text == "="
    })
}

/// What the type that `words`, of the text `whole`, declare is.
fn shape(words: &[Word<'_>], whole: &str) -> Shape {
    let said = equals(words).and_then(|equals| words.get(equals + 1..));
    let said = said.unwrap_or_default();
    let read = Reading {
        words: said.to_vec(),
        ..Reading::default()
    };
    let last = said.len().saturating_sub(1);
    if read.text_is(0, "{") && read.close(0, said.len()) == last && said.len() > 1 {
        let fields = read.parts(1, last).into_iter().filter_map(|(from, to)| {
            let name = said.get(from).filter(|word| word.is == Is::Name)?;
            let of = said
                .get(from + 2..to)
                .filter(|_| read.text_is(from + 1, ":"))?;
            let (first, end) = (of.first()?, of.last()?);
            let written = whole.get(first.at..end.at + end.text.len())?;
            let written = written.split_whitespace().collect::<Vec<_>>().join(" ");
            Some((name.text.to_owned(), written, Type::read(of)))
        });
        return Shape::Record(fields.collect());
    }
    let mut depth = 0_usize;
    let mut variants = Vec::new();
    let mut bars = 0;
    for (nth, word) in said.iter().enumerate() {
        bars += usize::from(depth == 0 && word.text == "|");
        let begins = nth == 0 || depth == 0 && said[nth - 1].text == "|";
        if begins && word.is == Is::Name {
            variants.push(word.text.to_owned());
        }
        deeper(&mut depth, word);
    }
    if bars > 0 {
        Shape::Enum(variants)
    } else {
        Shape::Other(Type::read(said))
    }
}

/// What the definition of `words` is before its body, which begins at
/// `body`.
fn head(kind: Kind, words: &[Word<'_>], body: usize) -> Head {
    let read = Reading {
        words: words.to_vec(),
        ..Reading::default()
    };
    let name = usize::from(read.text_is(0, "pure")) + 1;
    let mut next = name + 1;
    let mut params = Vec::new();
    if read.text_is(next, "(") && matches!(kind, Kind::Def | Kind::Action | Kind::Val) {
        let close = read.close(next, words.len());
        for (from, to) in read.parts(next + 1, close) {
            let of = words
                .get(from + 2..to)
                .filter(|_| read.text_is(from + 1, ":"));
            let is = of.map_or(Type::Unknown, Type::read);
            params.push((words[from].text.to_owned(), is));
        }
        next = close + 1;
    }
    let ends = match kind {
        Kind::Var | Kind::Const => words.len(),
        _ => equals(words).unwrap_or(body).min(words.len()),
    };
    let said = words
        .get(next + 1..ends)
        .filter(|_| read.text_is(next, ":"));
    Head {
        kind,
        params,
        gives: said.map_or(Type::Unknown, Type::read),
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
    fn new(typed: &'t Typed<'s>, words: Vec<Word<'s>>, body: usize, line: usize) -> Self {
        Self {
            typed,
            read: Reading {
                notes: vec![None; words.len()],
                words,
                made: Vec::new(),
                body,
                line,
            },
            scope: Vec::new(),
            adding: false,
            deep: 0,
        }
    }

    /// Binds what the definition `name` is given.
    fn params(&mut self, name: &'s str) {
        let params = self.typed.heads.get(name).map(|head| &head.params);
        for (param, is) in params.into_iter().flatten() {
            let word = self.read.words[..self.read.body]
                .iter()
                .position(|word| word.text == param);
            if let Some(word) = word {
                self.scope.push((self.read.words[word].text, is.clone()));
            }
        }
    }

    fn note(&mut self, at: usize, kind: &'static str, is: &Type) {
        let of = self.typed.holds(is).into_iter().next();
        self.read.notes[at] = Some(Note {
            kind,
            is: is.clone(),
            of,
            field: None,
            written: false,
        });
    }

    /// Reads `from..to`, what is bound in it and what follows, and
    /// answers the type of what it comes to.
    fn walk(&mut self, from: usize, to: usize) -> Type {
        let to = to.min(self.read.words.len());
        if self.deep > DEEP {
            return Type::Unknown;
        }
        self.deep += 1;
        let bound = self.scope.len();
        let mut gives: Option<Type> = None;
        let mut at = from;
        while at < to {
            let word = self.read.words[at];
            let opens = |at: usize| self.read.text_is(at, "{") || self.read.text_is(at, "(");
            let binds = matches!(word.text, "val" | "nondet")
                && self.read.is_name(at + 1)
                && (self.read.text_is(at + 2, "=") || self.read.text_is(at + 2, ":"));
            if word.is == Is::Name && binds {
                at = self.bind(at, to);
                gives = None;
            } else if word.is == Is::Name && word.text == "if" {
                at += 1;
                if self.read.text_is(at, "(") {
                    let close = self.read.close(at, to);
                    self.walk(at + 1, close);
                    at = close + 1;
                }
            } else if word.is == Is::Name
                && matches!(word.text, "and" | "or" | "all" | "any")
                && opens(at + 1)
            {
                let close = self.read.close(at + 1, to);
                self.walk(at + 2, close);
                gives.get_or_insert(Type::named("bool"));
                at = close + 1;
            } else if BETWEEN.contains(&word.text) && word.text != "=>" {
                if gives.is_some() {
                    let counts = COUNTS.contains(&word.text);
                    gives = Some(Type::named(if counts { "int" } else { "bool" }));
                }
                at += 1;
            } else if word.is == Is::Name
                && KEYWORDS.contains(&word.text)
                && !self.is_bound(word.text)
                || word.is == Is::Mark && !["(", "{", "["].contains(&word.text)
            {
                at += 1;
            } else {
                let (is, next) = self.chain(at, to);
                gives.get_or_insert(is);
                at = next.max(at + 1);
            }
        }
        self.scope.truncate(bound);
        self.deep -= 1;
        gives.unwrap_or(Type::Unknown)
    }

    fn is_bound(&self, name: &str) -> bool {
        self.scope.iter().any(|(bound, _)| *bound == name)
    }

    /// Binds the name that the `val` or `nondet` at `at` gives a value,
    /// until what it is in ends, and answers where what follows begins.
    fn bind(&mut self, at: usize, to: usize) -> usize {
        let name = self.read.words[at + 1].text;
        let mut equals = at + 2;
        while equals < to && !self.read.text_is(equals, "=") {
            equals += 1;
        }
        let said = self
            .read
            .words
            .get(at + 3..equals)
            .filter(|said| !said.is_empty());
        let said = said.map(Type::read);
        let end = self.read.after(equals + 1, to);
        let adding = std::mem::replace(&mut self.adding, false);
        let given = self.walk(equals + 1, end);
        self.adding = adding;
        let is = said.unwrap_or(given);
        self.note(at + 1, "var", &is);
        self.scope.push((name, is));
        end.max(equals + 1)
    }

    /// Reads the name, text or bracket at `at`, with what is called or
    /// read of it, and answers its type and where what follows begins.
    fn chain(&mut self, at: usize, to: usize) -> (Type, usize) {
        if self.deep > DEEP {
            return (Type::Unknown, to);
        }
        self.deep += 1;
        let word = self.read.words[at];
        let mut whole = false;
        let (mut is, mut next) = match (word.is, word.text) {
            (Is::Text, _) => (Type::named("str"), at + 1),
            (Is::Mark, "(") => {
                let close = self.read.close(at, to);
                let parts = self.read.parts(at + 1, close);
                let mut parts: Vec<Type> = (parts.into_iter())
                    .map(|(from, to)| self.walk(from, to))
                    .collect();
                let is = match parts.len() {
                    1 => parts.remove(0),
                    _ => Type::Tuple(parts),
                };
                (is, close + 1)
            }
            (Is::Mark, "{") => {
                let close = self.read.close(at, to);
                if self.read.is_record(at, close) {
                    (self.record(at, close), close + 1)
                } else {
                    (self.walk(at + 1, close), close + 1)
                }
            }
            (Is::Mark, "[") => {
                let close = self.read.close(at, to);
                self.walk(at + 1, close);
                (Type::Unknown, close + 1)
            }
            (Is::Mark, _) => (Type::Unknown, at + 1),
            (Is::Name, name) if name.starts_with(|c: char| c.is_ascii_digit()) => {
                (Type::named("int"), at + 1)
            }
            (Is::Name, "true" | "false") => (Type::named("bool"), at + 1),
            (Is::Name, name) if self.read.text_is(at + 1, "(") && at + 1 < to => {
                let close = self.read.close(at + 1, to);
                whole = true;
                (self.called(name, at, close), close + 1)
            }
            (Is::Name, name) => {
                whole = true;
                (self.named(name, at), at + 1)
            }
        };
        while next < to {
            if self.read.text_is(next, ".") && self.read.is_name(next + 1) && next + 1 < to {
                whole = false;
                let name = self.read.words[next + 1].text;
                if self.read.text_is(next + 2, "(") && next + 2 < to {
                    let close = self.read.close(next + 2, to);
                    is = self.method(name, &is, next + 1, close, false);
                    next = close + 1;
                } else {
                    let (of, field) = self.typed.field(&is, name);
                    if let Some(of) = of {
                        self.read.notes[next + 1] = Some(Note {
                            kind: "field",
                            is: field.clone(),
                            field: Some(format!("{of}.{name}")),
                            of: Some(of),
                            written: false,
                        });
                    }
                    is = field;
                    next += 2;
                }
            } else if self.read.text_is(next, "[") {
                whole = false;
                let close = self.read.close(next, to);
                self.walk(next + 1, close);
                is = self.typed.each(&is);
                next = close + 1;
            } else {
                break;
            }
        }
        if let (true, true, Some(of)) = (whole, self.adding, self.record_of(&is)) {
            self.read.made.push(Made::Whole {
                at,
                of,
                added: true,
            });
        }
        self.deep -= 1;
        (is, next.min(to).max(at + 1))
    }

    /// The type of records that a value of `is` is one of.
    fn record_of(&self, is: &Type) -> Option<String> {
        match self.typed.plain(is) {
            Type::Named(name) if self.typed.is_record(&name) => Some(name),
            _ => None,
        }
    }

    /// The name at `at`, which is not called.
    fn named(&mut self, name: &'s str, at: usize) -> Type {
        let bound = self.scope.iter().rev().find(|(bound, _)| *bound == name);
        if let Some((_, is)) = bound {
            let is = is.clone();
            self.note(at, "var", &is);
            return is;
        }
        if let Some(head) = self.typed.heads.get(name) {
            let is = head.gives.clone();
            self.note(at, kind(head.kind), &is);
            return is;
        }
        if let Some(of) = self.typed.variant(name) {
            let is = Type::named(of);
            self.note(at, "variant", &is);
            return is;
        }
        if self.typed.shapes.contains_key(name) {
            self.note(at, "type", &Type::Unknown);
        }
        Type::Unknown
    }

    /// The name at `at`, called with what is before `close`.
    fn called(&mut self, name: &'s str, at: usize, close: usize) -> Type {
        let is_bound = self.scope.iter().any(|(bound, _)| *bound == name);
        let head = self.typed.heads.get(name).filter(|_| !is_bound);
        if let Some(head) = head {
            let is = head.gives.clone();
            self.note(at, kind(head.kind), &is);
            self.given(at + 2, close);
            return is;
        }
        if let Some(of) = self.typed.variant(name).filter(|_| !is_bound) {
            let is = Type::named(of);
            self.note(at, "variant", &is);
            self.given(at + 2, close);
            return is;
        }
        if method(name).is_some() && !is_bound {
            return self.method(name, &Type::Unknown, at, close, true);
        }
        self.given(at + 2, close);
        Type::Unknown
    }

    /// Reads what a definition of the specification is called with.
    fn given(&mut self, from: usize, close: usize) {
        let adding = std::mem::replace(&mut self.adding, false);
        for (from, to) in self.read.parts(from, close) {
            self.walk(from, to);
        }
        self.adding = adding;
    }

    /// The method at `name`, called on a value of `on` with what is
    /// before `close`: or, when it is `plain`, on the first of that.
    fn method(&mut self, text: &'s str, on: &Type, name: usize, close: usize, plain: bool) -> Type {
        let Some((binds, gives, does)) = method(text) else {
            if let Some(head) = self.typed.heads.get(text) {
                let is = head.gives.clone();
                self.note(name, kind(head.kind), &is);
                self.given(name + 2, close);
                return is;
            }
            self.given(name + 2, close);
            return Type::Unknown;
        };
        let was = self.adding;
        self.adding = match does {
            Does::Adds => true,
            Does::Holds => was,
            Does::Nothing | Does::Removes => false,
        };
        let mut parts = self.read.parts(name + 2, close).into_iter();
        let first = if plain { parts.next() } else { None };
        let on = match first {
            Some((from, to)) => self.walk(from, to),
            None => on.clone(),
        };
        if does == Does::Removes
            && let Some(of) = self.typed.holds(&on).into_iter().next()
        {
            self.read.made.push(Made::Removes { at: name, of });
        }
        let mut args: Vec<Type> = Vec::new();
        for (from, to) in parts {
            let Some((params, body)) = self.operator(from, to) else {
                args.push(self.walk(from, to));
                continue;
            };
            let each = self.typed.each(&on);
            let so_far = args.first().cloned().unwrap_or(Type::Unknown);
            let bound: Vec<Type> = match binds {
                Binds::Each => vec![each],
                Binds::SoFarAndEach => vec![so_far, each],
                Binds::EachAndSoFar => vec![each, so_far],
                Binds::Value => match self.typed.plain(&on) {
                    Type::Map(_, value) => vec![*value],
                    _ => Vec::new(),
                },
                Binds::Nothing => Vec::new(),
            };
            let before = self.scope.len();
            for (nth, param) in params.into_iter().enumerate() {
                let is = bound.get(nth).cloned().unwrap_or(Type::Unknown);
                self.note(param, "var", &is);
                self.scope.push((self.read.words[param].text, is));
            }
            let adding = std::mem::replace(&mut self.adding, false);
            args.push(self.walk(body, to));
            self.adding = adding;
            self.scope.truncate(before);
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

    /// The names that the operator in `from..to` binds, by their places,
    /// and where its body begins: `x => …`, or `(x, y) => …`.
    fn operator(&self, from: usize, to: usize) -> Option<(Vec<usize>, usize)> {
        if self.read.is_name(from) && self.read.text_is(from + 1, "=>") && from + 1 < to {
            return Some((vec![from], from + 2));
        }
        if !self.read.text_is(from, "(") {
            return None;
        }
        let close = self.read.close(from, to);
        if !self.read.text_is(close + 1, "=>") || close + 1 >= to {
            return None;
        }
        let names: Vec<usize> = (from + 1..close)
            .filter(|at| !self.read.text_is(*at, ","))
            .collect();
        (names.iter().all(|at| self.read.is_name(*at))).then_some((names, close + 2))
    }

    /// The record that the `{` at `open` makes, closed at `close`.
    fn record(&mut self, open: usize, close: usize) -> Type {
        let adding = std::mem::replace(&mut self.adding, false);
        let mut base = None;
        let mut fields: Vec<(usize, Type)> = Vec::new();
        for (from, to) in self.read.parts(open + 1, close) {
            if (0..3).all(|nth| self.read.text_is(from + nth, ".")) {
                base = Some(self.walk(from + 3, to));
            } else if self.read.is_name(from) && self.read.text_is(from + 1, ":") {
                fields.push((from, self.walk(from + 2, to)));
            } else {
                self.walk(from, to);
            }
        }
        self.adding = adding;
        let names = |read: &Reading<'s>| -> Vec<&'s str> {
            fields.iter().map(|(at, _)| read.words[*at].text).collect()
        };
        let of = if let Some(base) = &base {
            self.record_of(base)
        } else {
            let names: BTreeSet<&str> = names(&self.read).into_iter().collect();
            self.typed.of_fields(&names).map(str::to_owned)
        };
        let Some(of) = of else {
            let fields = fields.into_iter();
            let fields = fields.map(|(at, is)| (self.read.words[at].text.to_owned(), is));
            return base.unwrap_or_else(|| Type::Record(fields.collect()));
        };
        for (at, _) in &fields {
            let name = self.read.words[*at].text;
            let (_, is) = self.typed.field(&Type::named(&of), name);
            self.read.notes[*at] = Some(Note {
                kind: "field",
                is,
                of: Some(of.clone()),
                field: Some(format!("{of}.{name}")),
                written: true,
            });
        }
        self.read.made.push(match base {
            Some(_) => Made::Spread {
                at: open,
                of: of.clone(),
                fields: names(&self.read).into_iter().map(str::to_owned).collect(),
            },
            None => Made::Whole {
                at: open,
                of: of.clone(),
                added: adding,
            },
        });
        Type::Named(of)
    }
}
