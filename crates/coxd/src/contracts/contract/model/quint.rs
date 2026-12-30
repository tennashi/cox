//! A Quint specification as a page shows it: where each definition is,
//! what it is made of, and what it changes. It is read by its words
//! alone, and nothing here runs it or checks that it is right: what does
//! not read as Quint has fewer definitions, and no error.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::typed::Note;

/// A run of letters, digits and `_`, a string, or a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Word<'t> {
    pub text: &'t str,
    /// Where it begins in the text, its line, from 1, and where in that.
    pub at: usize,
    pub line: usize,
    pub column: usize,
    pub is: Is,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Is {
    Name,
    Text,
    Mark,
}

/// The marks of more than one character, the longest first.
const MARKS: [&str; 7] = ["==", "!=", "=>", "->", "<=", ">=", "::"];

pub(super) fn words(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let (mut at, mut line, mut begins) = (0, 1, 0);
    while let Some(next) = text[at..].chars().next() {
        let rest = &text[at..];
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let (len, is) = if next.is_whitespace() {
            (next.len_utf8(), None)
        } else if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if rest.starts_with("/*") {
            (rest.find("*/").map_or(rest.len(), |end| end + 2), None)
        } else if next == '"' {
            let end = rest[1..].find('"').map_or(rest.len(), |end| end + 2);
            (end, Some(Is::Text))
        } else if is_name(next) {
            let end = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
            (end, Some(Is::Name))
        } else {
            let mark = MARKS.iter().find(|mark| rest.starts_with(**mark));
            (
                mark.map_or(next.len_utf8(), |mark| mark.len()),
                Some(Is::Mark),
            )
        };
        let text = &rest[..len];
        words.extend(is.map(|is| Word {
            text,
            at,
            line,
            column: at - begins,
            is,
        }));
        line += text.matches('\n').count();
        if let Some(last) = text.rfind('\n') {
            begins = at + last + 1;
        }
        at += len;
    }
    words
}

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
    /// Its body, or a constant's and a variable's type, by its place in
    /// the text.
    #[serde(skip)]
    body: (usize, usize),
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
    pub sections: Vec<Section>,
    pub defs: Vec<Def>,
    #[serde(skip)]
    text: String,
    /// What each constant is given where a module is imported, in the
    /// module it is imported in.
    #[serde(skip)]
    given: Vec<Given>,
    /// Where each module is in the text.
    #[serde(skip)]
    modules: Vec<Whole>,
    /// The file that each `import … from "…"` names, as it is written.
    #[serde(skip)]
    pub(super) imports: Vec<String>,
}

/// What an import gives a constant of the module it imports.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Given {
    /// The module the import is in.
    within: String,
    name: String,
    value: String,
    /// Where the value begins in the text.
    at: usize,
}

/// A module that is closed, by where in the text its name ends and it
/// ends itself.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Whole {
    name: String,
    named: usize,
    end: usize,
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
        let words = words(text);
        let mut file = Self {
            name: name.to_owned(),
            lines: text.lines().map(str::to_owned).collect(),
            sections: Vec::new(),
            defs: Vec::new(),
            text: text.to_owned(),
            given: Vec::new(),
            modules: Vec::new(),
            imports: Vec::new(),
        };
        let mut next = 0;
        while next < words.len() {
            next = if words[next].text == "module" {
                file.module(&words, next)
            } else {
                next + 1
            };
        }
        file.sections = file.sections();
        file
    }

    /// Reads the module that begins at the word `at`, and answers where
    /// what is after it begins.
    fn module(&mut self, words: &[Word<'_>], at: usize) -> usize {
        let Some(name) = words.get(at + 1).filter(|word| word.is == Is::Name) else {
            return at + 1;
        };
        let end = closing(words, at + 2);
        if let Some(closes) = words.get(end) {
            self.modules.push(Whole {
                name: name.text.to_owned(),
                named: name.at + name.text.len(),
                end: closes.at + closes.text.len(),
            });
        }
        self.defs.push(Def {
            name: name.text.to_owned(),
            kind: Kind::Module,
            from: words[at].line,
            to: words[end.min(words.len() - 1)].line,
            says: format!("module {}", name.text),
            value: None,
            temporal: false,
            at: words[at].at,
            body: (words[at].at, words[at].at),
            uses: BTreeSet::new(),
            changes: BTreeSet::new(),
            fields: BTreeSet::new(),
            variants: BTreeSet::new(),
        });
        let inside = &words[(at + 3).min(end)..end];
        let starts = starts(inside);
        for (nth, &from) in starts.iter().enumerate() {
            let to = starts.get(nth + 1).copied().unwrap_or(inside.len());
            let of_it = &inside[from..to];
            if of_it[0].text == "import" {
                self.imported(name.text, of_it);
            } else {
                self.defs.extend(self.def(of_it));
            }
        }
        end + 1
    }

    /// The definition that `words` are.
    fn def(&self, words: &[Word<'_>]) -> Option<Def> {
        let head = usize::from(words[0].text == "pure");
        let kind = Kind::of(words.get(head)?.text)?;
        let name = words.get(head + 1).filter(|word| word.is == Is::Name)?;
        let last = words.last()?;
        let end = last.at + last.text.len();
        let mut depth = 0_usize;
        let equals = words.iter().position(|word| {
            deeper(&mut depth, word);
            depth == 0 && word.text == "="
        });
        let body = match equals {
            Some(equals) => words.get(equals + 1)?.at,
            None => words.get(head + 3).map_or(end, |word| word.at),
        };
        let whole = self.text[name.at..end].trim();
        let short = !whole.contains('\n') && whole.chars().count() <= SHORT;
        let says = match equals {
            Some(equals) if !(short && matches!(kind, Kind::Val | Kind::Type)) => {
                self.text[name.at..words[equals].at].trim()
            }
            _ => whole,
        };
        let is_field = |nth: usize| {
            words[nth].is == Is::Name && words.get(nth + 1).is_some_and(|next| next.text == ":")
        };
        let rest = head + 2..words.len();
        let names = rest.clone().filter(|nth| words[*nth].is == Is::Name);
        Some(Def {
            name: name.text.to_owned(),
            kind,
            from: words[0].line,
            to: last.line + last.text.matches('\n').count(),
            says: says.split_whitespace().collect::<Vec<_>>().join(" "),
            value: None,
            temporal: words[head].text == "temporal",
            at: words[0].at,
            body: (body, end),
            uses: (names.clone().filter(|nth| !is_field(*nth)))
                .map(|nth| words[nth].text.to_owned())
                .collect(),
            changes: rest.filter_map(|nth| changed(&words[nth..])).collect(),
            fields: if kind == Kind::Type {
                names
                    .filter(|nth| is_field(*nth))
                    .map(|nth| words[nth].text.to_owned())
                    .collect()
            } else {
                BTreeSet::new()
            },
            variants: match equals {
                Some(equals) if kind == Kind::Type => variants(&words[equals + 1..]),
                _ => BTreeSet::new(),
            },
        })
    }

    /// What the import `words` in the module `within` gives the constants
    /// of the module it imports, and the file it takes that module from.
    fn imported(&mut self, within: &str, words: &[Word<'_>]) {
        if let [.., from, file] = words
            && from.text == "from"
            && file.is == Is::Text
        {
            self.imports.push(file.text.trim_matches('"').to_owned());
        }
        let Some(open) = words.iter().position(|word| word.text == "(") else {
            return;
        };
        let end = closing(words, open);
        let mut depth = 0_usize;
        let mut from = open + 1;
        for nth in open + 1..=end.min(words.len() - 1) {
            if nth < end {
                deeper(&mut depth, &words[nth]);
            }
            if nth < end && (depth > 0 || words[nth].text != ",") {
                continue;
            }
            if let [name, equals, value, ..] = &words[from..nth]
                && equals.text == "="
            {
                let last = &words[nth - 1];
                self.given.push(Given {
                    within: within.to_owned(),
                    name: name.text.to_owned(),
                    value: self.text[value.at..last.at + last.text.len()].to_owned(),
                    at: value.at,
                });
            }
            from = nth + 1;
        }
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
        &self.text[def.body.0..def.body.1]
    }

    /// All of `def`, from its first word, and where in that its body
    /// begins.
    pub(super) fn whole(&self, def: &Def) -> (&str, usize) {
        let whole = self.text.get(def.at..def.body.1).unwrap_or_default();
        (whole, def.body.0.saturating_sub(def.at))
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

pub(super) fn deeper(depth: &mut usize, word: &Word<'_>) {
    if word.is == Is::Mark {
        match word.text {
            "(" | "[" | "{" => *depth += 1,
            ")" | "]" | "}" => *depth = depth.saturating_sub(1),
            _ => {}
        }
    }
}

/// The place of the word that closes what the word at `open` opens, or
/// the end.
fn closing(words: &[Word<'_>], open: usize) -> usize {
    let mut depth = 0_usize;
    for (nth, word) in words.iter().enumerate().skip(open) {
        deeper(&mut depth, word);
        if depth == 0 {
            return nth;
        }
    }
    words.len()
}

/// Where each definition and import of a module begins, `words` being all
/// in it.
fn starts(words: &[Word<'_>]) -> Vec<usize> {
    let mut depth = 0_usize;
    let mut starts = Vec::new();
    for (nth, word) in words.iter().enumerate() {
        let before = nth.checked_sub(1).map_or("", |before| words[before].text);
        let after_pure = before == "pure";
        // A module may have the name of a kind, as `import invariant.*`.
        let is_named = ["import", "export", "as", "."].contains(&before);
        let begins = word.is == Is::Name
            && depth == 0
            && !after_pure
            && !is_named
            && (Kind::of(word.text).is_some()
                || ["pure", "import", "export", "assume"].contains(&word.text));
        // What a definition has before its body with no braces, as
        // `val later = now + 1`, follows its `=`, or is further in on a
        // line below.
        let within = starts.last().is_some_and(|&from: &usize| {
            let head = from + usize::from(words[from].text == "pure");
            let has_body = matches!(
                Kind::of(words[head].text),
                Some(Kind::Val | Kind::Def | Kind::Action | Kind::Run)
            );
            let further_in = word.line > words[from].line && word.column > words[from].column;
            has_body && (words[nth - 1].text == "=" || further_in)
        });
        if begins && !within {
            starts.push(nth);
        }
        deeper(&mut depth, word);
    }
    starts
}

/// What a type of `words` may be, when it is one of several.
fn variants(words: &[Word<'_>]) -> BTreeSet<String> {
    let mut depth = 0_usize;
    let mut named = BTreeSet::new();
    let mut bars = 0;
    for (nth, word) in words.iter().enumerate() {
        let bar = depth == 0 && word.text == "|";
        bars += usize::from(bar);
        let begins = nth == 0 || depth == 0 && words[nth - 1].text == "|";
        if begins && word.is == Is::Name {
            named.insert(word.text.to_owned());
        }
        deeper(&mut depth, word);
    }
    if bars > 0 { named } else { BTreeSet::new() }
}

/// The variable that the beginning of `words` gives a new value, as
/// `orders' = orders.union(more)`: not one that is said to stay.
fn changed(words: &[Word<'_>]) -> Option<String> {
    let [name, prime, equals, value, rest @ ..] = words else {
        return None;
    };
    if name.is != Is::Name || prime.text != "'" || equals.text != "=" {
        return None;
    }
    let ends = rest.first().is_none_or(|next| {
        [",", "}", ")"].contains(&next.text) || next.line > value.line && next.text != "."
    });
    (!(value.text == name.text && ends)).then(|| name.text.to_owned())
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
        let given = spec.files.iter().flat_map(|file| &file.given);
        let given = given.filter(|given| main.is_none_or(|main| main == given.within));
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

    /// The expression `text` in pieces, each name of the specification on
    /// its own; a field by the one of `fields`, written `Order.intent`,
    /// that is of its name. It comes on one line, without its comments.
    pub fn pieces(&self, text: &str, fields: &BTreeSet<&str>) -> Vec<Piece> {
        self.pieces_of(&words(text), &[], fields)
    }

    /// [`Self::pieces`] of `words`, each with what `notes` has of it.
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
            let words = words(&file.text);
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
            let place = self.modules.get(module).map(|&(place, _)| place);
            let given = place.into_iter().flat_map(|place| &self.files[place].given);
            let mut given = given.filter(|given| given.within == module && given.name == constant);
            given.any(|given| given.value == "true")
        };
        let mut flags: Vec<(&str, Vec<&str>)> = Vec::new();
        for (_, def) in self.all() {
            let name = def.name.as_str();
            let typed = def.says.rsplit_once(':').map(|(_, typed)| typed.trim());
            let is_flag = def.kind == Kind::Const && typed == Some("bool");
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

    /// The import of the module `module` that gives `constant` the value
    /// `true`, with the place of its file: none where the module gives
    /// it more than once, as then no one text turns it off.
    fn turned_on(&self, module: &str, constant: &str) -> Option<(usize, &Given)> {
        let &(place, _) = self.modules.get(module)?;
        let given = self.files[place].given.iter();
        let mut given = given.filter(|given| given.within == module && given.name == constant);
        let one = given.next().filter(|given| given.value == "true")?;
        given.next().is_none().then_some((place, one))
    }

    /// The module `module` once more, as `named`, with `false` where it
    /// gives `constant` the value `true`, and all else as it is written;
    /// with the place of its file. None of a module that does not give
    /// the constant `true`.
    pub(super) fn off(&self, module: &str, constant: &str, named: &str) -> Option<(usize, String)> {
        let (place, given) = self.turned_on(module, constant)?;
        let file = &self.files[place];
        let whole = file.modules.iter().find(|whole| whole.name == module)?;
        let (before, after) = (
            file.text.get(whole.named..given.at)?,
            file.text.get(given.at + given.value.len()..whole.end)?,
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
        let mut files = self.files.iter().enumerate();
        files.find_map(|(place, file)| {
            let whole = file.modules.iter().find(|whole| whole.name == module)?;
            let inside = file.text.get(whole.named..whole.end)?.strip_suffix('}')?;
            Some((place, format!("module {named}{inside}{added}}}")))
        })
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
        let body = spec.files[file].body(def);
        let pieces = spec.pieces(body, &BTreeSet::from(["Order.intent"]));
        let named: Vec<_> = pieces
            .iter()
            .filter_map(|one| one.symbol.as_deref())
            .collect();
        assert_eq!(named, ["INTENTS", "orders", "Order.intent"]);
        let whole: String = pieces.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(whole, body);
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
        let (file, def) = spec.def("noNeg").unwrap();
        let pieces = spec.pieces(spec.files[file].body(def), &BTreeSet::new());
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
  import spec.run as run from \"spec\" // the last
}
",
        );
        assert_eq!(
            file.imports,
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
