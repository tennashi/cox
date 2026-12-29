//! The names a file binds, right in its module, to what holds functions
//! and is none itself: to what a call that is given some answers, as
//! `memo(..)`, or to an object of them; and what it exports by default
//! without a name. An index has a constant of the first, and no symbol of
//! the last, so that the code in them is of no function it tells of. The
//! map has a card of each, as of a function (see
//! [`crate::generate::code::Code::read`]), and their code is theirs.
//!
//! What each holds, and what each function of the file hands out, are its
//! members (see [`Values`]).

use std::collections::HashMap;

use tree_sitter::Node;

use super::values::{Member, Values, shown};
use crate::generate::conventions;
use crate::generate::routes::source::{
    File, Files, bare, inside, is_function, is_local, namespace,
};
use crate::generated::{BINDING, FUNCTION};
use crate::scip::{Signature, Span, SymbolInformation, kind};

/// What a file binds of its own that the map has a card of.
#[derive(Default)]
pub(super) struct Bound<'a> {
    pub bindings: Vec<Binding>,
    pub records: Vec<Record<'a>>,
    /// The symbols made for what the index has none of that other files can
    /// name, by the names they have it by.
    pub made: HashMap<&'a str, String>,
    /// The same by the symbols the index has of them in this file alone.
    pub renamed: HashMap<&'a str, String>,
}

/// A card the index has no function for.
pub(crate) struct Binding {
    /// Its symbol: the index's own, or, where it has none, one made as the
    /// index would write it.
    pub symbol: String,
    /// What its card says it is.
    pub kind: &'static str,
    /// Where it is named, or stands without a name.
    pub named: Span,
    /// Its code: its value.
    pub code: Option<Span>,
    pub signature: String,
    /// What its symbol is, of one that was made.
    pub made: Option<SymbolInformation>,
}

/// The members of a card: of a binding, or of a function that hands some
/// out.
pub(crate) struct Record<'a> {
    /// The card's symbol.
    pub symbol: String,
    /// Each member, with a symbol made for it.
    pub members: Vec<(String, Member<'a>)>,
}

impl<'a> Record<'a> {
    /// None where it has no members.
    pub fn of(symbol: &str, members: Vec<Member<'a>>) -> Option<Self> {
        let made = |member: Member<'a>| (made(symbol, &member.name), member);
        (!members.is_empty()).then(|| Self {
            symbol: symbol.to_owned(),
            members: members.into_iter().map(made).collect(),
        })
    }
}

/// A symbol made for `name` of what `of` is the symbol of: one that no
/// index has, whose suffix is of none of the code's own.
pub(super) fn made(of: &str, name: &str) -> String {
    format!("{of}`{}`:", name.replace('`', "``"))
}

/// What the file at `at` of the index binds.
pub(super) fn find<'f, 'a>(
    files: &'f Files<'a>,
    values: &Values<'f, 'a>,
    at: usize,
) -> Option<Bound<'a>> {
    if conventions::test_path(&files.index.documents[at].relative_path) {
        return None;
    }
    let file = files.get(at)?;
    let mut found = Bound::default();
    for statement in inside(file.tree.root_node()) {
        let declared = statement.child_by_field_name("declaration");
        let declared = declared.unwrap_or(statement);
        match declared.kind() {
            "lexical_declaration" | "variable_declaration" => {
                let kind = declared.child_by_field_name("kind");
                let constant = kind.is_some_and(|kind| kind.kind() == "const");
                for name in inside(declared) {
                    found.variable(file, values, name, constant);
                }
            }
            "function_declaration" | "generator_function_declaration" => {
                let name = declared.child_by_field_name("name");
                if let Some(symbol) = name.and_then(|name| symbol(file, name)) {
                    let members = values.members_of_answer(file, declared);
                    found.records.extend(Record::of(symbol, members));
                }
            }
            "export_statement" => {
                if let Some(value) = declared.child_by_field_name("value") {
                    found.exported(file, values, statement, bare(value));
                }
            }
            _ => {}
        }
    }
    Some(found)
}

impl<'a> Bound<'a> {
    /// Reads the variable `declared`, right in the module `file`.
    fn variable<'f>(
        &mut self,
        file: &'f File<'a>,
        values: &Values<'f, 'a>,
        declared: Node<'f>,
        constant: bool,
    ) {
        let part = |field| declared.child_by_field_name(field);
        let Some((name, value)) = part("name").zip(part("value").map(bare)) else {
            return;
        };
        if matches!(name.kind(), "object_pattern" | "array_pattern") {
            if constant && values.card(file, value).is_some() {
                self.parts(file, name, value);
            }
            return;
        }
        let Some(symbol) = symbol(file, name) else {
            return;
        };
        if is_function(value) {
            let members = values.members_of_answer(file, value);
            self.records.extend(Record::of(symbol, members));
        } else if constant && let Some(kind) = values.card(file, value) {
            let said = values.said(file, symbol);
            self.bindings.push(Binding {
                symbol: symbol.to_owned(),
                kind,
                named: file.span(name),
                code: Some(file.span(value)),
                signature: signature(file, value, &said),
                made: None,
            });
            let members = values.members_of_value(file, value);
            self.records.extend(Record::of(symbol, members));
        }
    }

    /// Reads the names that `pattern`, right in the module `file`, binds to
    /// parts of what the call `value` answers, as `const { useForm } =
    /// create(..)`. The code of the call is that of each, and an index may
    /// have them as the file's alone.
    fn parts<'f>(&mut self, file: &'f File<'a>, pattern: Node<'f>, value: Node<'f>) {
        let Some(namespace) = namespace(file.document) else {
            return;
        };
        for name in named(pattern) {
            let text = file.text_of(name);
            let known = symbol(file, name).map(str::to_owned);
            let is_made = known.is_none();
            let symbol = known.unwrap_or_else(|| format!("{namespace}{text}."));
            let signature = shown(file, value);
            if is_made {
                self.made.insert(text, symbol.clone());
                let local = file.symbols(name).iter();
                (self.renamed).extend(local.map(|local| (*local, symbol.clone())));
            }
            self.bindings.push(Binding {
                kind: BINDING,
                named: file.span(name),
                code: Some(file.span(value)),
                made: is_made.then(|| SymbolInformation {
                    symbol: symbol.clone(),
                    kind: kind::FUNCTION,
                    signature_documentation: Some(Signature {
                        text: signature.clone(),
                    }),
                    ..SymbolInformation::default()
                }),
                signature,
                symbol,
            });
        }
    }

    /// Reads `value`, which `statement` exports from `file` by default: a
    /// name's own card is that of what it names.
    fn exported<'f>(
        &mut self,
        file: &'f File<'a>,
        values: &Values<'f, 'a>,
        statement: Node<'f>,
        value: Node<'f>,
    ) {
        let function = is_function(value).then_some(FUNCTION);
        let kind = function.or_else(|| values.card(file, value));
        let Some((kind, namespace)) = kind.zip(namespace(file.document)) else {
            return;
        };
        let mut cursor = statement.walk();
        let mut words = statement.children(&mut cursor);
        let word = words.find(|word| word.kind() == "default");
        let symbol = format!("{namespace}default().");
        let (signature, members) = if kind == FUNCTION {
            let body = value.child_by_field_name("body");
            let end = body.map_or(value.end_byte(), |body| body.start_byte());
            let head = file.text[value.start_byte()..end].trim_end().to_owned();
            (head, values.members_of_answer(file, value))
        } else {
            let members = values.members_of_value(file, value);
            (signature(file, value, ""), members)
        };
        self.made.insert("default", symbol.clone());
        self.records.extend(Record::of(&symbol, members));
        self.bindings.push(Binding {
            kind,
            named: file.span(word.unwrap_or(statement)),
            code: Some(file.span(value)),
            made: Some(SymbolInformation {
                symbol: symbol.clone(),
                kind: kind::FUNCTION,
                documentation: file.documentation(statement).into_iter().collect(),
                signature_documentation: Some(Signature {
                    text: signature.clone(),
                }),
                ..SymbolInformation::default()
            }),
            symbol,
            signature,
        });
    }
}

/// The names `pattern` binds, in the order they are written in.
fn named(pattern: Node<'_>) -> Vec<Node<'_>> {
    match pattern.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => vec![pattern],
        "pair_pattern" => (pattern.child_by_field_name("value")).map_or_else(Vec::new, named),
        "assignment_pattern" | "object_assignment_pattern" => {
            (pattern.child_by_field_name("left")).map_or_else(Vec::new, named)
        }
        "object_pattern" | "array_pattern" | "rest_pattern" => {
            inside(pattern).into_iter().flat_map(named).collect()
        }
        _ => Vec::new(),
    }
}

/// The symbol the index has of the variable or the function `name`, right
/// in a module.
fn symbol<'a>(file: &File<'a>, name: Node<'_>) -> Option<&'a str> {
    let mut symbols = file.symbols(name).iter().copied();
    symbols.find(|symbol| !is_local(symbol))
}

/// The signature of what is bound to `value`: `value` in short, and its
/// type, `said`, where that is known and tells in a few words more than
/// the value does.
fn signature(file: &File<'_>, value: Node<'_>, said: &str) -> String {
    /// The most letters of such a type.
    const SHORT: usize = 80;
    let value = shown(file, value);
    let told = !said.is_empty() && said != "any" && !said.starts_with('{');
    if told && said.chars().count() <= SHORT {
        format!("{value}: {said}")
    } else {
        value
    }
}
