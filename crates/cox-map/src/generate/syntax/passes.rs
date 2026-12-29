//! The lines of a file that only pass names on, as `import { X } from`
//! and `export { X } from` do: naming `X` there is no use of it. And the
//! barrels, the files that are nothing but such lines: what one passes on
//! of a package outside the project has no other place in the project, so
//! the map has a card of it there, for what the project takes of the
//! package.
//!
//! Where the index has not the package, it has a symbol of its own for
//! such a name in each file that names it, which tells nothing of the
//! others. So a name a file imports is followed here, by the files its
//! imports are of, through each barrel to the one that has it from the
//! package.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::bindings::{Binding, Record, made};
use super::values::{Member, Values};
use crate::generate::conventions;
use crate::generate::routes::source::{File, Files, inside, namespace};
use crate::generate::text::LONGEST;
use crate::generated::RE_EXPORTS;
use crate::scip::symbol;
use crate::scip::{Span, SymbolInformation, kind};

/// What a file passes on.
#[derive(Default)]
pub(super) struct Passes<'a> {
    /// The lines that do.
    pub spans: Vec<Span>,
    /// Of a barrel, a card for each package outside the project it passes
    /// names of on, and its members, the names.
    pub packages: Vec<(Binding, Option<Record<'a>>)>,
    /// The symbols of the names the file imports that are none of the
    /// project's, each with the one made for what it names.
    pub renamed: HashMap<&'a str, String>,
}

/// A name a statement brings into its file, or passes on.
#[derive(Clone, Copy)]
struct Named<'f, 'a> {
    /// Its name from there on: `*` for all that a module has.
    name: &'a str,
    /// Its name in the module it is from: `default` for what that exports
    /// by default, and none for the module itself, or all it has.
    of: Option<&'a str>,
    /// The module it is from, as it is written, if it is not the file's.
    source: Option<Node<'f>>,
    written: Node<'f>,
    /// Whether it is said to be a type.
    is_type: bool,
}

/// Where a name that a barrel passes on is from.
enum From<'a> {
    /// Another file of the index, by its place in it, and its name there.
    File(usize, Option<&'a str>),
    /// A package outside the project: the symbol made for it.
    Package(String),
}

/// What names stand for in the files that others import them from.
struct Names<'d, 'a> {
    /// The names each barrel passes on.
    barrels: HashMap<usize, Vec<(&'a str, From<'a>)>>,
    /// The symbols made for what a file binds, by the names it has there.
    bound: &'d HashMap<usize, HashMap<&'a str, String>>,
}

/// Reads what each file passes on, in the order of the index. `bound` has
/// the symbols made for what a file binds that the index has none of, by
/// the file and the name: `default` of what is exported without one.
pub(super) fn find<'a>(
    files: &Files<'a>,
    values: &Values<'_, 'a>,
    bound: &HashMap<usize, HashMap<&'a str, String>>,
) -> Vec<Passes<'a>> {
    let documents = &files.index.documents;
    let own: HashSet<String> = (documents.iter())
        .filter_map(|document| Some(symbol::parse(namespace(document)?)?.package.into_owned()))
        .collect();
    let mut names = Names {
        barrels: HashMap::new(),
        bound,
    };
    let mut found: Vec<Passes<'a>> = Vec::new();
    for at in 0..documents.len() {
        let mut passes = Passes::default();
        if let Some(file) = files.get(at) {
            let statements = inside(file.tree.root_node());
            let passing = statements.iter().filter(|statement| passes_on(**statement));
            passes.spans = passing.map(|passing| file.span(*passing)).collect();
            if is_barrel(file, &statements) {
                let handed = handed(file, &statements);
                let from = |named: &Named<'_, 'a>| {
                    let from = from(files, &own, file, named)?;
                    Some((named.name, from))
                };
                (names.barrels).insert(at, handed.iter().filter_map(from).collect());
                passes.packages = packages(files, values, &own, file, &handed);
            }
        }
        found.push(passes);
    }
    // The files whose names may stand for something made.
    let homes: HashSet<&str> = (names.barrels.keys().chain(bound.keys()))
        .filter_map(|&at| namespace(&documents[at]))
        .collect();
    for (at, document) in documents.iter().enumerate() {
        let mut occurrences = document.occurrences.iter();
        if occurrences.any(|occurrence| homes.contains(occurrence.symbol.as_str()))
            && let Some(file) = files.get(at)
        {
            found[at].renamed = names.imported(files, file);
        }
    }
    found
}

/// Whether `statement`, right in a module, only brings names in or passes
/// them on.
fn passes_on(statement: Node<'_>) -> bool {
    match statement.kind() {
        "import_statement" => true,
        "export_statement" => {
            let value = statement.child_by_field_name("value");
            statement.child_by_field_name("source").is_some()
                || value.is_some_and(|value| value.kind() == "identifier")
                || (inside(statement).iter()).any(|within| within.kind() == "export_clause")
        }
        _ => false,
    }
}

/// Whether `file`, no test's, is nothing but such statements, some of them
/// exports, and directives, as `"use client"`.
fn is_barrel(file: &File<'_>, statements: &[Node<'_>]) -> bool {
    let is_directive = |statement: Node<'_>| {
        let said = inside(statement);
        statement.kind() == "expression_statement"
            && matches!(said[..], [said] if said.kind() == "string")
    };
    let mut kinds = statements.iter().map(Node::kind);
    let mut all = statements.iter();
    !conventions::test_path(&file.document.relative_path)
        && kinds.any(|kind| kind == "export_statement")
        && all.all(|statement| passes_on(*statement) || is_directive(*statement))
}

/// The names the barrel `file` passes on, by its `statements`, each with
/// the module it is from: that of its import, where another line has that.
fn handed<'f, 'a>(file: &'f File<'a>, statements: &[Node<'f>]) -> Vec<Named<'f, 'a>> {
    let of = |kind| {
        let statements = statements.iter().filter(move |of| of.kind() == kind);
        statements.flat_map(|statement| named(file, *statement))
    };
    let imported: HashMap<&str, Named<'f, 'a>> = of("import_statement")
        .map(|named| (named.name, named))
        .collect();
    let handed = of("export_statement").filter_map(|named| {
        if named.source.is_some() {
            return Some(named);
        }
        let imported = imported.get(named.of?)?;
        Some(Named {
            of: imported.of,
            source: imported.source,
            is_type: named.is_type || imported.is_type,
            ..named
        })
    });
    handed.collect()
}

/// The names `statement` brings in or passes on.
fn named<'f, 'a>(file: &'f File<'a>, statement: Node<'f>) -> Vec<Named<'f, 'a>> {
    let source = statement.child_by_field_name("source");
    let types = is_said_type(statement);
    let text = |node| unquoted(file, node);
    let mut found = Vec::new();
    let mut next = inside(statement);
    while let Some(node) = next.pop() {
        let (of, written) = match node.kind() {
            "export_specifier" | "import_specifier" => {
                let alias = node.child_by_field_name("alias");
                let Some(name) = node.child_by_field_name("name") else {
                    continue;
                };
                (Some(text(name)), alias.unwrap_or(name))
            }
            "namespace_export" | "namespace_import" => {
                let Some(name) = inside(node).first().copied() else {
                    continue;
                };
                (None, name)
            }
            "identifier" => (Some("default"), node),
            "export_clause" | "import_clause" | "named_imports" => {
                next.extend(inside(node));
                continue;
            }
            _ => continue,
        };
        found.push(Named {
            name: text(written),
            of,
            source,
            written,
            is_type: types || is_said_type(node),
        });
    }
    found.sort_by_key(|named| named.written.start_byte());
    // `export * from "./y"`, which has no name in it.
    if found.is_empty() && statement.kind() == "export_statement" {
        found.extend(source.map(|_| Named {
            name: "*",
            of: None,
            source,
            written: statement,
            is_type: types,
        }));
    }
    found
}

/// Whether `node` has the word `type` before its names.
fn is_said_type(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let mut words = node.children(&mut cursor);
    words.any(|word| word.kind() == "type")
}

/// The text of `node`, without the quotes of a string.
fn unquoted<'a>(file: &File<'a>, node: Node<'_>) -> &'a str {
    file.text_of(node).trim_matches(['"', '\''])
}

/// The file of the index that `source`, which `file` imports from, is.
fn file_at(files: &Files<'_>, file: &File<'_>, source: Node<'_>) -> Option<usize> {
    let mut symbols = file.symbols(source).iter();
    symbols.find_map(|symbol| files.home(symbol))
}

/// The package outside the project, whose own are `own`, that `named` is
/// from, as `@scope/name` of `@scope/name/button`: none where what it is
/// from is said by a path, or an alias of one, or is a file of the index.
fn package<'a>(
    files: &Files<'a>,
    own: &HashSet<String>,
    file: &File<'a>,
    named: &Named<'_, 'a>,
) -> Option<&'a str> {
    let source = named.source?;
    let said = unquoted(file, source);
    let is_path = said.starts_with(['.', '/', '~', '#']) || said.starts_with("@/");
    // One of no package's name is an alias too, or an address.
    let is_none = said.starts_with('$') || (said.contains(':') && !said.starts_with("node:"));
    if is_path || is_none || said.is_empty() || file_at(files, file, source).is_some() {
        return None;
    }
    let last = usize::from(said.starts_with('@'));
    let end = said.match_indices('/').nth(last);
    let package = end.map_or(said, |(end, _)| &said[..end]);
    (!own.contains(package)).then_some(package)
}

/// The symbol of the card of `package` that the barrel `file` has.
fn card(file: &File<'_>, package: &str) -> Option<String> {
    Some(made(namespace(file.document)?, package))
}

/// Where `named`, which the barrel `file` passes on, is from.
fn from<'a>(
    files: &Files<'a>,
    own: &HashSet<String>,
    file: &File<'a>,
    named: &Named<'_, 'a>,
) -> Option<From<'a>> {
    if let Some(at) = file_at(files, file, named.source?) {
        return Some(From::File(at, named.of));
    }
    let card = card(file, package(files, own, file, named)?)?;
    Some(From::Package(made(&card, named.name)))
}

/// The cards of the packages outside the project that the barrel `file`
/// passes some of `handed` on of, in the order it first names them.
fn packages<'a>(
    files: &Files<'a>,
    values: &Values<'_, 'a>,
    own: &HashSet<String>,
    file: &File<'a>,
    handed: &[Named<'_, 'a>],
) -> Vec<(Binding, Option<Record<'a>>)> {
    let mut found: Vec<(&str, Span, Vec<Member<'a>>)> = Vec::new();
    for named in handed {
        let Some((package, source)) = package(files, own, file, named).zip(named.source) else {
            continue;
        };
        let member = member(values, file, named);
        match found.iter_mut().find(|(of, ..)| *of == package) {
            Some((.., members)) => members.push(member),
            None => found.push((package, file.span(source), vec![member])),
        }
    }
    let cards = found.into_iter().filter_map(|(package, named, members)| {
        let symbol = card(file, package)?;
        let record = Record::of(&symbol, members);
        let binding = Binding {
            kind: RE_EXPORTS,
            named,
            code: None,
            signature: format!("export ... from \"{package}\""),
            made: Some(SymbolInformation {
                symbol: symbol.clone(),
                kind: kind::PACKAGE,
                ..SymbolInformation::default()
            }),
            symbol,
        };
        Some((binding, record))
    });
    cards.collect()
}

/// `named`, which the barrel `file` passes on, as a member of the card of
/// its package: a function where the index tells that it is one.
fn member<'a>(values: &Values<'_, 'a>, file: &File<'a>, named: &Named<'_, 'a>) -> Member<'a> {
    let name = named.name;
    let symbols = file.symbols(named.written);
    let mut functions = symbols.iter();
    let function = functions.any(|symbol| values.is_function_symbol(file, symbol));
    let said = symbols.iter().map(|symbol| values.said(file, symbol));
    let said = said
        .into_iter()
        .find(|said| !said.is_empty() && said != "any");
    let signature = match said {
        _ if named.is_type => format!("type {name}"),
        Some(said) => format!("{name}: {said}"),
        None => name.to_owned(),
    };
    Member {
        name: name.to_owned(),
        function: function && !named.is_type,
        is_type: named.is_type,
        symbols: Vec::new(),
        at: file.at,
        written: file.span(named.written),
        signature: signature.chars().take(LONGEST).collect(),
        documentation: String::new(),
        code: None,
    }
}

impl<'a> Names<'_, 'a> {
    /// The symbols of the names `file` imports, those that are none of the
    /// project's, by the ones made for what they stand for.
    fn imported(&self, files: &Files<'a>, file: &File<'a>) -> HashMap<&'a str, String> {
        let statements = inside(file.tree.root_node()).into_iter();
        let imports = statements.filter(|statement| statement.kind() == "import_statement");
        let mut renamed = HashMap::new();
        for named in imports.flat_map(|import| named(file, import)) {
            let from = named.source.and_then(|source| file_at(files, file, source));
            let made = from.and_then(|from| self.made(from, named.of?, &mut HashSet::new()));
            let symbols = file.symbols(named.written).iter();
            let unknown = symbols.filter(|symbol| files.home(symbol).is_none());
            if let Some(made) = made {
                renamed.extend(unknown.map(|symbol| (*symbol, made.to_owned())));
            }
        }
        renamed
    }

    /// The symbol made for what the file at `at` has as `name`, through the
    /// barrels that pass it on, each asked for a name once, as `seen` tells:
    /// barrels may pass on all of each other.
    fn made<'n>(
        &'n self,
        at: usize,
        name: &'n str,
        seen: &mut HashSet<(usize, &'n str)>,
    ) -> Option<&'n str> {
        if !seen.insert((at, name)) {
            return None;
        }
        let Some(barrel) = self.barrels.get(&at) else {
            return self.bound.get(&at)?.get(name).map(String::as_str);
        };
        let mut follow = |from: &'n From<'a>, name: Option<&'n str>| match from {
            From::File(at, of) => self.made(*at, name.or(*of)?, seen),
            From::Package(made) => Some(made.as_str()),
        };
        let mut named = barrel.iter().filter(|(passed, _)| *passed == name);
        let mut all = barrel.iter().filter(|(passed, _)| *passed == "*");
        (named.find_map(|(_, from)| follow(from, None)))
            .or_else(|| all.find_map(|(_, from)| follow(from, Some(name))))
    }
}
