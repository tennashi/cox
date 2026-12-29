//! How the code is laid out, as the index tells it, whatever boxes a map
//! has: the module each file is, which files are tests', and which file
//! names what another defines. What tells a map is checked against it:
//! whether a box owns one tree of modules, and whether a line is said
//! between two boxes of which one names the other's code.
//!
//! A module is told by the namespaces of the symbols a file defines, as
//! SCIP writes them for every language, and not by the file's path: so a
//! Rust `chat.rs` beside `chat/turn.rs` is `app/chat` above
//! `app/chat/turn`, a Go package is one module whatever its files, and a
//! TypeScript file is a module of its own under its folders.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::code::{Code, Doc, SymbolId, module_parts};
use super::conventions;
use crate::scip::role;
use crate::scip::symbol::Suffix;

/// How the code an index has is laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    /// The files of the index, in the order of their paths.
    pub files: Vec<File>,
    /// What the code of one file names of another's, outside tests and
    /// imports: one for each two files, in the order of their places in
    /// `files`.
    pub references: Vec<Reference>,
}

/// A file of the code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    /// Its path, as the index has it.
    pub path: String,
    /// The indexer that wrote it, by the scheme of its symbols, as
    /// `rust-analyzer`: one for each language.
    pub indexer: String,
    /// The package most of what it defines is of, by name.
    pub package: String,
    /// The module most of what it defines is in, by its parts, as `app`
    /// and `chat` of `app/chat`. Empty of a file that defines nothing
    /// outside tests.
    pub module: Vec<String>,
    /// Whether it is tests': by its path, or as all it defines is.
    pub test: bool,
}

/// The code of one file naming what another defines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The file that names, and the one that defines, by their places
    /// in [`Structure::files`].
    pub from: usize,
    pub to: usize,
    /// How many times.
    pub count: usize,
    /// The first of them: its line, from 1, the function or the type it
    /// is in, if any, and what it names.
    pub line: usize,
    pub within: String,
    pub name: String,
}

impl Structure {
    /// How the code `index` has is laid out.
    #[cfg(test)]
    pub(super) fn of(index: &crate::scip::Index) -> Self {
        Self::read(&Code::read(index, &super::syntax::read(index)))
    }

    pub(super) fn read(code: &Code<'_>) -> Self {
        let files: Vec<File> = (code.documents.iter())
            .map(|document| file(code, document))
            .collect();
        let mut references: BTreeMap<(usize, usize), Reference> = BTreeMap::new();
        for (from, document) in code.documents.iter().enumerate() {
            if files[from].test {
                continue;
            }
            for occurrence in &document.occurrences {
                let Some(id) = occurrence.symbol else {
                    continue;
                };
                let symbol = &code.symbols[id];
                let Some((to, _)) = symbol.definition.filter(|_| symbol.own) else {
                    continue;
                };
                let named = symbol.last().is_some_and(|last| {
                    !matches!(
                        last.suffix,
                        Suffix::Namespace
                            | Suffix::Meta
                            | Suffix::Parameter
                            | Suffix::TypeParameter
                    )
                });
                if occurrence.roles & (role::DEFINITION | role::TEST) != 0
                    || !named
                    || to == from
                    || files[to].test
                    || symbol.in_tests
                {
                    continue;
                }
                let line = occurrence.span.start_line;
                // Once, whoever's code it is: the first's.
                let function = code.owners(from, &occurrence.span).next().flatten();
                // What it binds is no function by the index.
                let is_bound = function.is_none_or(|function| document.binds(function));
                if code.is_test(from, function, Some(line))
                    || (is_bound && code.is_import(from, occurrence))
                {
                    continue;
                }
                let around = function.or_else(|| code.inner(&document.types, line));
                let within = around.map_or("", |around| code.symbols[around].name());
                let first = (line + 1, within, symbol.name());
                let reference = references.entry((from, to)).or_insert_with(|| Reference {
                    from,
                    to,
                    count: 0,
                    line: usize::MAX,
                    within: String::new(),
                    name: String::new(),
                });
                reference.count += 1;
                let seen = (
                    reference.line,
                    reference.within.as_str(),
                    reference.name.as_str(),
                );
                if first < seen {
                    reference.line = first.0;
                    first.1.clone_into(&mut reference.within);
                    first.2.clone_into(&mut reference.name);
                }
            }
        }
        Self {
            files,
            references: references.into_values().collect(),
        }
    }
}

/// `document`, as the code is laid out: its module is the one most of
/// what it defines outside tests is in, the shortest of those as many
/// are in. A namespace it defines tells its module only where it
/// defines nothing else, the shortest of them then: an indexer defines
/// a module in the file that declares it or in the module's own, and
/// either way the file's own module is above the others.
///
/// Not the module all it defines is in: an indexer puts what a file
/// declares of another language, as the functions of an `extern` block,
/// right in the package, which would make the file the package's root.
fn file(code: &Code<'_>, document: &Doc<'_>) -> File {
    let mut homes: BTreeMap<&str, (usize, SymbolId)> = BTreeMap::new();
    let mut namespaces: BTreeMap<&str, (usize, SymbolId)> = BTreeMap::new();
    let mut tests = false;
    for occurrence in &document.occurrences {
        let Some(id) = occurrence.symbol else {
            continue;
        };
        let symbol = &code.symbols[id];
        let module = symbol.module.as_str();
        if occurrence.roles & role::DEFINITION == 0 || !symbol.own || module.is_empty() {
            continue;
        }
        if symbol.in_tests {
            tests = true;
            continue;
        }
        let namespace = (symbol.last()).is_some_and(|last| last.suffix == Suffix::Namespace);
        let homes = if namespace {
            &mut namespaces
        } else {
            &mut homes
        };
        homes.entry(module).or_insert((0, id)).0 += 1;
    }
    // Each namespace once, so that the shortest of them is the module.
    for (count, _) in namespaces.values_mut() {
        *count = 1;
    }
    let homes = if homes.is_empty() { namespaces } else { homes };
    let home = (homes.iter()).max_by_key(|(module, (count, _))| (*count, Reverse(module.len())));
    let Some((module, (_, id))) = home else {
        return File {
            path: document.path.to_owned(),
            test: tests || conventions::test_path(document.path),
            ..File::default()
        };
    };
    let parsed = code.symbols[*id].parsed.as_ref();
    File {
        path: document.path.to_owned(),
        indexer: parsed.map_or_default(|parsed| parsed.scheme.to_string()),
        package: parsed.map_or_default(|parsed| parsed.package.to_string()),
        module: module_parts(module).map(str::to_owned).collect(),
        test: conventions::test_path(document.path) || conventions::test_namespace(module),
    }
}
