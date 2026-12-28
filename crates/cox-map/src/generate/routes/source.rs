//! The files of an index as a syntax tree reads them, for what the index
//! has no symbol of: each name in a tree with the symbols the index has
//! there, so that a name is followed by what it is and not by its text.

use std::cell::OnceCell;
use std::collections::HashMap;

use tree_sitter::{Language, Node, Parser, Point, Tree};

use crate::scip::{Document, Index, Span, role};

/// A name's place in a file: its line, and the characters it is from and
/// to, as the index counts them.
type At = (usize, usize, usize);

/// The files of an index, each parsed once something asks for it.
pub(super) struct Files<'a> {
    pub index: &'a Index,
    parsed: Vec<OnceCell<Option<File<'a>>>>,
    /// The file each symbol is defined in, by its place in the index.
    homes: OnceCell<HashMap<&'a str, usize>>,
}

/// A file, parsed.
pub(super) struct File<'a> {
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
pub(super) fn grammar(path: &str) -> Option<Language> {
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
        }
    }

    /// The file at `at` of the index, if it has a text a grammar reads.
    pub fn get(&self, at: usize) -> Option<&File<'a>> {
        let parsed = self.parsed[at].get_or_init(|| File::parse(&self.index.documents[at]));
        parsed.as_ref()
    }

    /// What declares the name `name` of `file`, in that file or another
    /// one of the index, and the file.
    pub fn declaration<'f>(
        &'f self,
        file: &'f File<'a>,
        name: Node<'_>,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        if let Some(here) = file.declaration(name) {
            return Some((file, here));
        }
        let mut symbols = file.symbols(name).iter();
        let home = symbols.find_map(|symbol| self.homes().get(symbol))?;
        let home = self.get(*home)?;
        let mut symbols = file.symbols(name).iter();
        let there = symbols.find_map(|symbol| home.declared(symbol))?;
        Some((home, there))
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
pub(super) fn is_local(symbol: &str) -> bool {
    symbol.starts_with("local ")
}

impl<'a> File<'a> {
    fn parse(document: &'a Document) -> Option<Self> {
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

    /// What declares the name `name`, if this file does.
    pub fn declaration(&self, name: Node<'_>) -> Option<Node<'_>> {
        let mut symbols = self.symbols(name).iter();
        symbols.find_map(|symbol| self.declared(symbol))
    }

    /// What declares `symbol` in this file: what it is the name of, as a
    /// variable, a parameter, a function or a type.
    fn declared(&self, symbol: &str) -> Option<Node<'_>> {
        let &(line, start, end) = self.defined.get(symbol)?;
        let line_of = self.lines.get(line)?;
        let point = |character| Point {
            row: line,
            column: self.document.encoding().byte(line_of.text, character),
        };
        let root = self.tree.root_node();
        let name = root.descendant_for_point_range(point(start), point(end))?;
        let around = name.parent()?;
        let names = |field| around.child_by_field_name(field) == Some(name);
        (names("name") || names("pattern")).then_some(around)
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
pub(super) fn inside(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    let inside = node.named_children(&mut cursor);
    inside.filter(|node| !node.is_extra()).collect()
}

/// The expression `node` is, without the parentheses around it and what
/// TypeScript alone reads of it, as `as const`.
pub(super) fn bare(mut node: Node<'_>) -> Node<'_> {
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

/// A call of a method, as `app.get("/", list)`.
#[derive(Clone, Copy)]
pub(super) struct Call<'t> {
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
