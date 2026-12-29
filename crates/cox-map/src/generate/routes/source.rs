//! The files of an index as a syntax tree reads them, for what the index
//! has no symbol of: each name in a tree with the symbols the index has
//! there, so that a name is followed by what it is and not by its text.

use std::cell::OnceCell;
use std::collections::HashMap;

use tree_sitter::{Language, Node, Parser, Point, Tree};

use crate::scip::symbol::{self, Suffix};
use crate::scip::{Document, Index, Span, SymbolInformation, role};

/// A name's place in a file: its line, and the characters it is from and
/// to, as the index counts them.
type At = (usize, usize, usize);

/// The files of an index, each parsed once something asks for it.
pub(in crate::generate) struct Files<'a> {
    pub index: &'a Index,
    parsed: Vec<OnceCell<Option<File<'a>>>>,
    /// The file each symbol is defined in, by its place in the index.
    homes: OnceCell<HashMap<&'a str, usize>>,
    /// What the index says of each symbol, but the local ones.
    information: OnceCell<HashMap<&'a str, &'a SymbolInformation>>,
}

/// A file, parsed.
pub(in crate::generate) struct File<'a> {
    /// Its place in the index.
    pub at: usize,
    pub document: &'a Document,
    /// Its text, without the mark of its encoding it may start with, which
    /// an index counts no character for.
    pub text: &'a str,
    pub tree: Tree,
    lines: Vec<Line<'a>>,
    symbols: HashMap<At, Vec<&'a str>>,
    /// Where each symbol the file defines is.
    defined: HashMap<&'a str, At>,
}

struct Line<'a> {
    text: &'a str,
    /// Whether each of its bytes is a character, however they are counted.
    plain: bool,
}

/// The grammar of the file at `path`, by its extension, if it is of
/// TypeScript or JavaScript. JavaScript may have JSX in any file.
pub(in crate::generate) fn grammar(path: &str) -> Option<Language> {
    match path.rsplit_once('.')?.1 {
        "ts" | "mts" | "cts" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "tsx" | "jsx" | "js" | "mjs" | "cjs" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        _ => None,
    }
}

impl<'a> Files<'a> {
    pub fn of(index: &'a Index) -> Self {
        Self {
            index,
            parsed: index.documents.iter().map(|_| OnceCell::new()).collect(),
            homes: OnceCell::new(),
            information: OnceCell::new(),
        }
    }

    /// The file at `at` of the index, if it has a text a grammar reads.
    pub fn get(&self, at: usize) -> Option<&File<'a>> {
        let parsed = self.parsed[at].get_or_init(|| File::parse(at, &self.index.documents[at]));
        parsed.as_ref()
    }

    /// What declares the name `name` of `file`, in that file or another
    /// one of the index, and the file.
    pub fn declaration<'f>(
        &'f self,
        file: &'f File<'a>,
        name: Node<'_>,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        self.found(file, name, File::declared)
    }

    /// What writes the property `name` names in an object, in `file` or
    /// another one of the index, and the file: a pair, a method, or the
    /// name alone that stands for both.
    pub fn property<'f>(
        &'f self,
        file: &'f File<'a>,
        name: Node<'_>,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        self.found(file, name, File::written)
    }

    fn found<'f>(
        &'f self,
        file: &'f File<'a>,
        name: Node<'_>,
        find: impl Fn(&'f File<'a>, &str) -> Option<Node<'f>>,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        let symbols = file.named(name);
        let here = symbols.iter().find_map(|symbol| find(file, symbol));
        let there = || {
            symbols.iter().find_map(|symbol| {
                let home = self.get(self.home(symbol)?)?;
                Some((home, find(home, symbol)?))
            })
        };
        here.map(|here| (file, here)).or_else(there)
    }

    /// The file that defines `symbol`, by its place in the index.
    pub fn home(&self, symbol: &str) -> Option<usize> {
        self.homes().get(symbol).copied()
    }

    /// What the index says of `symbol`, which `file` names.
    pub fn information(&self, file: &File<'a>, symbol: &str) -> Option<&'a SymbolInformation> {
        if is_local(symbol) {
            let mut own = file.document.symbols.iter();
            return own.find(|information| information.symbol == symbol);
        }
        let all = self.information.get_or_init(|| {
            let documents = self.index.documents.iter();
            let all = documents.flat_map(|document| &document.symbols);
            all.filter(|information| !is_local(&information.symbol))
                .map(|information| (information.symbol.as_str(), information))
                .collect()
        });
        all.get(symbol).copied()
    }

    fn homes(&self) -> &HashMap<&'a str, usize> {
        self.homes.get_or_init(|| {
            let mut homes = HashMap::new();
            for (at, document) in self.index.documents.iter().enumerate() {
                if grammar(&document.relative_path).is_none() {
                    continue;
                }
                for occurrence in &document.occurrences {
                    if occurrence.is(role::DEFINITION) && !is_local(&occurrence.symbol) {
                        homes.entry(occurrence.symbol.as_str()).or_insert(at);
                    }
                }
            }
            homes
        })
    }
}

/// Whether `symbol` is one of its file alone, as `local 7`.
pub(in crate::generate) fn is_local(symbol: &str) -> bool {
    symbol.starts_with("local ")
}

/// Whether `symbol` is a property of an object, or a member of a type.
fn is_member(symbol: &str) -> bool {
    symbol::parse(symbol).is_some_and(|parsed| {
        let mut of = parsed.descriptors.iter().rev();
        let own = of.next().is_some_and(|own| own.suffix == Suffix::Meta);
        own || of.any(|of| of.suffix == Suffix::Type)
    })
}

/// The start of the symbols of what `document` itself defines, up to its
/// own namespaces: the shortest of those it defines in some.
pub(in crate::generate) fn namespace(document: &Document) -> Option<&str> {
    let defined = document.occurrences.iter();
    let defined = defined.filter(|occurrence| occurrence.is(role::DEFINITION));
    let namespaces = defined.filter_map(|occurrence| {
        let parsed = symbol::parse(&occurrence.symbol)?;
        let mut namespaces = parsed.descriptors.iter();
        let own = namespaces
            .by_ref()
            .take_while(|descriptor| descriptor.suffix == Suffix::Namespace)
            .last()?;
        Some(&occurrence.symbol[..own.end])
    });
    namespaces.min_by_key(|namespace| namespace.len())
}

impl<'a> File<'a> {
    fn parse(at: usize, document: &'a Document) -> Option<Self> {
        let text = &document.text;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        if text.is_empty() {
            return None;
        }
        let mut parser = Parser::new();
        parser
            .set_language(&grammar(&document.relative_path)?)
            .ok()?;
        let tree = parser.parse(text, None)?;
        let mut symbols: HashMap<At, Vec<&str>> = HashMap::new();
        let mut defined = HashMap::new();
        for occurrence in &document.occurrences {
            let Some(span) = occurrence
                .span()
                .filter(|span| span.start_line == span.end_line && !occurrence.symbol.is_empty())
            else {
                continue;
            };
            let at = (span.start_line, span.start_character, span.end_character);
            let symbol = occurrence.symbol.as_str();
            symbols.entry(at).or_default().push(symbol);
            if occurrence.is(role::DEFINITION) {
                defined.entry(symbol).or_insert(at);
            }
        }
        Some(Self {
            at,
            document,
            text,
            tree,
            lines: (text.split('\n'))
                .map(|text| Line {
                    text,
                    plain: text.is_ascii(),
                })
                .collect(),
            symbols,
            defined,
        })
    }

    pub fn text_of(&self, node: Node<'_>) -> &'a str {
        &self.text[node.byte_range()]
    }

    /// Where `point` of the tree is, as the index counts: its line and its
    /// character.
    pub fn place(&self, point: Point) -> (usize, usize) {
        let character = match self.lines.get(point.row) {
            Some(line) if !line.plain => {
                (self.document.encoding()).character(line.text, point.column)
            }
            _ => point.column,
        };
        (point.row, character)
    }

    pub fn span(&self, node: Node<'_>) -> Span {
        Span::between(
            self.place(node.start_position()),
            self.place(node.end_position()),
        )
    }

    /// The symbols the index has where `name` is.
    pub fn symbols(&self, name: Node<'_>) -> &[&'a str] {
        let span = self.span(name);
        let at = (span.start_line, span.start_character, span.end_character);
        self.symbols.get(&at).map_or(&[], Vec::as_slice)
    }

    /// The symbols of what `name` names: of one that stands alone in an
    /// object, as `{ list }`, not the property's, nor that of a type the
    /// object is to be of.
    fn named(&self, name: Node<'_>) -> Vec<&'a str> {
        let alone = name.kind() == "shorthand_property_identifier";
        let symbols = self.symbols(name).iter().copied();
        symbols
            .filter(|symbol| !(alone && is_member(symbol)))
            .collect()
    }

    /// What declares the name `name`, if this file does.
    pub fn declaration(&self, name: Node<'_>) -> Option<Node<'_>> {
        let mut symbols = self.symbols(name).iter();
        symbols.find_map(|symbol| self.declared(symbol))
    }

    /// What declares `symbol` in this file: what it is the name of, as a
    /// variable, a parameter, a function or a type.
    fn declared(&self, symbol: &str) -> Option<Node<'_>> {
        let name = self.definition(symbol)?;
        let around = name.parent()?;
        let names = |field| around.child_by_field_name(field) == Some(name);
        (names("name") || names("pattern")).then_some(around)
    }

    /// What writes the property `symbol` in an object of this file (see
    /// [`Files::property`]).
    fn written(&self, symbol: &str) -> Option<Node<'_>> {
        let name = self.definition(symbol)?;
        let around = name.parent()?;
        match (name.kind(), around.kind()) {
            ("shorthand_property_identifier", _) => Some(name),
            (_, "pair" | "method_definition") => Some(around),
            _ => None,
        }
    }

    /// Where this file defines `symbol`: the name.
    pub(in crate::generate) fn definition(&self, symbol: &str) -> Option<Node<'_>> {
        let &(line, start, end) = self.defined.get(symbol)?;
        let line_of = self.lines.get(line)?;
        let point = |character| Point {
            row: line,
            column: self.document.encoding().byte(line_of.text, character),
        };
        let root = self.tree.root_node();
        root.descendant_for_point_range(point(start), point(end))
    }

    /// The `JSDoc` comment right above `statement`, up to its tags.
    pub fn documentation(&self, statement: Node<'_>) -> Option<String> {
        let above = statement.prev_sibling()?;
        if above.kind() != "comment"
            || above.end_position().row + 1 != statement.start_position().row
        {
            return None;
        }
        let comment = self.text_of(above).strip_prefix("/**")?;
        let lines = comment.trim_end_matches("*/").lines();
        let lines = lines.map(|line| line.trim_start().trim_start_matches('*').trim());
        let lines: Vec<&str> = lines.take_while(|line| !line.starts_with('@')).collect();
        Some(lines.join("\n"))
    }

    /// Goes to each node of the tree, one before those inside it.
    pub fn each<'t>(&'t self, mut visit: impl FnMut(Node<'t>)) {
        let mut cursor = self.tree.walk();
        loop {
            visit(cursor.node());
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }
}

/// The nodes right inside `node` that have a name in the grammar, without
/// the comments.
pub(in crate::generate) fn inside(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    let inside = node.named_children(&mut cursor);
    inside.filter(|node| !node.is_extra()).collect()
}

/// The expression `node` is, without the parentheses around it and what
/// TypeScript alone reads of it, as `as const`.
pub(in crate::generate) fn bare(mut node: Node<'_>) -> Node<'_> {
    loop {
        let within = match node.kind() {
            "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression" => inside(node).first().copied(),
            "type_assertion" => inside(node).last().copied(),
            _ => None,
        };
        let Some(within) = within else {
            return node;
        };
        node = within;
    }
}

/// Whether `node` is a function written where it is, without a name of a
/// module's.
pub(in crate::generate) fn is_function(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    )
}

/// A call of a method, as `app.get("/", list)`.
#[derive(Clone, Copy)]
pub(in crate::generate) struct Call<'t> {
    pub receiver: Node<'t>,
    /// The method's name.
    pub method: Node<'t>,
    pub arguments: Node<'t>,
}

impl<'t> Call<'t> {
    pub fn of(node: Node<'t>) -> Option<Self> {
        let function = node.child_by_field_name("function")?;
        let arguments = node.child_by_field_name("arguments")?;
        let method = function.child_by_field_name("property")?;
        (arguments.kind() == "arguments").then_some(Self {
            receiver: function.child_by_field_name("object")?,
            method,
            arguments,
        })
    }
}
