//! The code, as the map reads it from an index: each symbol once, with
//! what it is; each file's occurrences; and where in each file the
//! functions, types and tests are, as spans of lines.

use std::collections::{HashMap, HashSet};

use prost::Message;

use super::conventions::{self, Language};
use super::handed::Handed;
use super::routes::Route;
use super::syntax::Binding;
use super::syntax::Told;
use crate::scip::symbol::{self, Descriptor, Suffix, Symbol};
use crate::scip::{Document, Encoding, Index, Span, SymbolInformation, innermost, kind, role};

/// A symbol, by its place in [`Code::symbols`].
pub(super) type SymbolId = usize;

/// What a symbol is to the map, beyond what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Function,
    Field,
}

pub(super) struct Code<'a> {
    /// The files, by path.
    pub documents: Vec<Doc<'a>>,
    pub symbols: Vec<Sym<'a>>,
    /// The members of each card that holds or hands out some, by the
    /// card's symbol.
    pub handed: HashMap<SymbolId, Vec<Handed<'a>>>,
    ids: HashMap<&'a str, SymbolId>,
}

pub(super) struct Doc<'a> {
    pub path: &'a str,
    /// Its lines, if the index holds its text.
    pub lines: Vec<String>,
    pub language: Option<Language>,
    /// Whether the indexer that wrote it marks writes and imports by their
    /// roles; where it does not, conventions stand in. An index can hold
    /// several indexers' documents, each telling it its own way.
    pub writes_by_role: bool,
    pub imports_by_role: bool,
    pub encoding: Encoding,
    pub occurrences: Vec<Occ>,
    /// The functions, and the terms code runs in, by the lines they span,
    /// but those inside another, whose code they are: a method of a type
    /// is its type's, wherever that is.
    pub functions: Vec<Spanned>,
    /// The routes it registers, each by the lines from where it is
    /// registered to the end of its code.
    pub routes: Vec<Spanned>,
    /// The same routes, in the same order, as the syntax tells them.
    pub registered: &'a [Route],
    /// What it binds that has a card though it is no function by the
    /// index (see [`super::bindings`]).
    pub bindings: Vec<(SymbolId, &'a Binding)>,
    /// The code of the routes, of the functions they share, and of the
    /// bindings, which is theirs, whatever function its lines are in.
    parts: Vec<Part>,
    /// The lines that only pass names on (see [`super::syntax`]).
    passes: &'a [Span],
    pub types: Vec<Spanned>,
    /// The lines of the namespaces that are tests', as `mod tests`, and
    /// of what is marked as tests'.
    pub tests: Vec<(usize, usize)>,
    /// The module most of its definitions are in.
    pub module: String,
    /// The line of its first definition of a thing, before which every
    /// reference is taken for an import.
    pub first_definition: Option<usize>,
}

impl Doc<'_> {
    /// Whether `id` is a route it registers, which has its own part of the
    /// function it is in, not lines.
    fn is_route(&self, id: SymbolId) -> bool {
        self.routes.iter().any(|route| route.symbol == id)
    }

    /// Whether `id` is what it binds (see [`Self::bindings`]).
    pub fn binds(&self, id: SymbolId) -> bool {
        self.bindings.iter().any(|&(binding, _)| binding == id)
    }
}

/// An occurrence that reads.
pub(super) struct Occ {
    /// Its symbol, unless a local one.
    pub symbol: Option<SymbolId>,
    pub span: Span,
    pub enclosing: Option<Span>,
    pub roles: i32,
}

/// Lines from `start` to `end`, both in, that a symbol's definition spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spanned {
    pub start: usize,
    pub end: usize,
    pub symbol: SymbolId,
}

/// A part of a file whose code its lines alone do not tell whose it is.
struct Part {
    code: Span,
    /// Whose it is, none being the code of the file's own.
    owners: Vec<Option<SymbolId>>,
}

pub(super) struct Sym<'a> {
    pub text: &'a str,
    pub parsed: Option<Symbol<'a>>,
    /// Its module: the package's name, then the namespaces it starts with.
    pub module: String,
    pub info: Option<&'a SymbolInformation>,
    pub kind: i32,
    /// Whether the project defines it, not a dependency.
    pub own: bool,
    pub is_type: bool,
    pub role: Option<Role>,
    /// Whether it is in a namespace that is tests'.
    pub in_tests: bool,
    /// Where it is defined first: the document and the occurrence.
    pub definition: Option<(usize, usize)>,
}

impl<'a> Sym<'a> {
    pub fn last(&self) -> Option<&Descriptor<'a>> {
        self.parsed.as_ref()?.descriptors.last()
    }

    /// Its name: the last descriptor's.
    pub fn name(&self) -> &str {
        self.last().map_or("", |last| last.name.as_ref())
    }

    /// Whether it is a function, or a method, by its kind or its suffix.
    pub fn function_like(&self) -> bool {
        self.role == Some(Role::Function)
            || self
                .last()
                .is_some_and(|last| last.suffix == Suffix::Method)
    }

    /// The package it is of, as the manager and the name.
    pub fn package(&self) -> Option<(&str, &str)> {
        let parsed = self.parsed.as_ref()?;
        Some((parsed.manager.as_ref(), parsed.package.as_ref()))
    }
}

/// What kind of type a symbol of this kind is, by name, if it is one.
pub(super) fn type_kind(kind: i32) -> Option<&'static str> {
    Some(match kind {
        kind::CLASS => "class",
        kind::ENUM => "enum",
        kind::INTERFACE => "interface",
        kind::STRUCT => "struct",
        kind::TRAIT => "trait",
        kind::PROTOCOL => "protocol",
        kind::UNION => "union",
        kind::TYPE_ALIAS => "type alias",
        kind::TYPE => "type",
        kind::OBJECT => "object",
        kind::SINGLETON_CLASS => "singleton class",
        kind::CONTRACT => "contract",
        kind::MIXIN => "mixin",
        kind::TYPE_CLASS => "type class",
        _ => return None,
    })
}

fn field_kind(kind: i32) -> bool {
    matches!(
        kind,
        kind::FIELD
            | kind::PROPERTY
            | kind::ENUM_MEMBER
            | kind::STATIC_FIELD
            | kind::STATIC_PROPERTY
            | kind::CONSTANT
            | kind::STATIC_DATA_MEMBER
            | kind::EVENT
            | kind::STATIC_EVENT
    )
}

fn function_kind(kind: i32) -> bool {
    matches!(
        kind,
        kind::METHOD
            | kind::FUNCTION
            | kind::STATIC_METHOD
            | kind::TRAIT_METHOD
            | kind::ABSTRACT_METHOD
            | kind::METHOD_SPECIFICATION
            | kind::PROTOCOL_METHOD
            | kind::PURE_VIRTUAL_METHOD
            | kind::TYPE_CLASS_METHOD
            | kind::CONSTRUCTOR
            | kind::GETTER
            | kind::SETTER
            | kind::ACCESSOR
            | kind::SINGLETON_METHOD
            | kind::METHOD_ALIAS
    )
}

/// Whether `module` is `outer` or in it: its namespaces start with
/// those of `outer`, whichever of `/`, `.` and `:` parts them.
pub(super) fn under(module: &str, outer: &str) -> bool {
    module == outer
        || (module.starts_with(outer)
            && matches!(module.as_bytes()[outer.len()], b'/' | b'.' | b':'))
}

/// The parts of a module's id, as `cox/daemon` has `cox` and `daemon`.
pub(super) fn module_parts(module: &str) -> impl Iterator<Item = &str> {
    module
        .split(['/', '.', ':'])
        .filter(|part| !part.is_empty())
}

/// The namespaces a symbol's descriptors start with.
fn namespaces<'s>(parsed: &'s Symbol<'_>) -> Vec<&'s str> {
    parsed
        .descriptors
        .iter()
        .take_while(|descriptor| descriptor.suffix == Suffix::Namespace)
        .map(|descriptor| descriptor.name.as_ref())
        .collect()
}

/// A symbol's module: by its package and the namespaces its descriptors
/// start with, but for the library target it names first, when its
/// package's symbols all name their targets, `names_targets` (see
/// [`conventions::module_id`] and [`conventions::modules`]).
fn module_of(parsed: &Symbol<'_>, names_targets: bool) -> String {
    conventions::module_id(
        &parsed.package,
        conventions::modules(names_targets, &namespaces(parsed)),
    )
}

/// The packages, by their scheme, manager and name, whose symbols that
/// start with a namespace all name the Cargo target they are of first,
/// as rust-analyzer's newer releases write them, of `symbols` (see
/// [`conventions::names_target`]).
fn naming_targets<'s>(symbols: &'s [Sym<'_>]) -> HashSet<(&'s str, &'s str, &'s str)> {
    let mut packages: HashMap<(&str, &str, &str), bool> = HashMap::new();
    for parsed in symbols.iter().filter_map(|sym| sym.parsed.as_ref()) {
        let namespaces = namespaces(parsed);
        if namespaces.is_empty() {
            continue;
        }
        let names = conventions::names_target(&parsed.scheme, &namespaces);
        packages
            .entry((&parsed.scheme, &parsed.manager, &parsed.package))
            .and_modify(|all| *all &= names)
            .or_insert(names);
    }
    packages
        .into_iter()
        .filter_map(|(package, all)| all.then_some(package))
        .collect()
}

impl<'a> Code<'a> {
    /// The code `index` has, with what the syntax of each of its documents
    /// tells beside it, `told`, in the order of the documents: each route a
    /// function defined where it is registered, and named there, so that
    /// what registers it calls it; each binding a function too; and each
    /// name of what a card hands out, one of that card's member.
    pub fn read(index: &'a Index, told: &'a [Told<'a>]) -> Self {
        let mut documents: Vec<(usize, &Document)> = index.documents.iter().enumerate().collect();
        // By path, and two of one path by all they hold, so that the order
        // the indexer wrote them in makes no difference.
        documents.sort_by(|(_, a), (_, b)| {
            a.relative_path
                .cmp(&b.relative_path)
                .then_with(|| a.encode_to_vec().cmp(&b.encode_to_vec()))
        });
        // The place here of each document of the index.
        let mut places = vec![0; documents.len()];
        for (place, &(at, _)) in documents.iter().enumerate() {
            places[at] = place;
        }
        let documents: Vec<(&Document, &Told<'a>)> = (documents.into_iter())
            .map(|(at, document)| (document, &told[at]))
            .collect();
        let mut code = Code {
            documents: Vec::new(),
            symbols: Vec::new(),
            handed: HashMap::new(),
            ids: HashMap::new(),
        };
        for (document, told) in &documents {
            let routes = told.registered.routes.iter();
            let routes = routes.map(|route| &route.information);
            let made = told.bindings.iter();
            let made = made.filter_map(|binding| binding.made.as_ref());
            for information in document.symbols.iter().chain(routes).chain(made) {
                let id = code.intern(&information.symbol);
                code.symbols[id].info.get_or_insert(information);
            }
            for (symbol, _) in told.records.iter().flat_map(|record| &record.members) {
                code.intern(symbol);
            }
        }
        // What a type implements may be named nowhere else, as an
        // interface of Go's a type satisfies.
        for (document, _) in &documents {
            for information in &document.symbols {
                for relationship in &information.relationships {
                    code.intern(&relationship.symbol);
                }
            }
        }
        for (document, told) in &documents {
            let mut occurrences: Vec<Occ> = document
                .occurrences
                .iter()
                .filter_map(|occurrence| {
                    let symbol = occurrence.symbol.as_str();
                    let symbol = told.renamed.get(symbol).map_or(symbol, String::as_str);
                    Some(Occ {
                        symbol: (!symbol.is_empty()).then(|| code.intern(symbol)),
                        span: occurrence.span()?,
                        enclosing: occurrence.enclosing(),
                        roles: occurrence.symbol_roles,
                    })
                })
                .collect();
            let mut routes = Vec::new();
            for route in &told.registered.routes {
                let symbol = code.intern(&route.symbol);
                routes.push(Spanned {
                    start: route.registered.start_line,
                    end: route.code.end_line,
                    symbol,
                });
                occurrences.extend([role::DEFINITION, 0].map(|roles| Occ {
                    symbol: Some(symbol),
                    span: route.registered,
                    enclosing: None,
                    roles,
                }));
            }
            code.documents.push(Doc {
                path: &document.relative_path,
                lines: lines(document),
                language: None,
                writes_by_role: false,
                imports_by_role: false,
                encoding: document.encoding(),
                occurrences,
                functions: Vec::new(),
                routes,
                registered: &told.registered.routes,
                bindings: Vec::new(),
                parts: Vec::new(),
                passes: &told.passes,
                types: Vec::new(),
                tests: Vec::new(),
                module: String::new(),
                first_definition: None,
            });
        }
        code.know_symbols();
        code.know_indexers(&documents);
        code.know_function_values();
        code.span_documents();
        code.know_bindings(&documents);
        code.part_documents(&documents);
        code.hand_out(&documents, &places);
        code
    }

    /// Makes a function of each name bound to what holds some, with none
    /// of its own inside it, whose code is the binding's.
    fn know_bindings(&mut self, documents: &[(&Document, &'a Told<'a>)]) {
        for (at, (_, told)) in documents.iter().enumerate() {
            for binding in &told.bindings {
                let id = self.intern(&binding.symbol);
                let sym = &mut self.symbols[id];
                sym.role = Some(Role::Function);
                let document = &mut self.documents[at];
                document.bindings.push((id, binding));
                document.functions.retain(|function| function.symbol != id);
                if binding.made.is_some() {
                    (sym.definition).get_or_insert((at, document.occurrences.len()));
                    document.occurrences.push(Occ {
                        symbol: Some(id),
                        span: binding.named,
                        enclosing: None,
                        roles: role::DEFINITION,
                    });
                }
                if let Some(code) = &binding.code {
                    // By where each is named, for one may stand beside the
                    // binding on its line.
                    let named = document.occurrences.iter();
                    let named = named.filter(|occurrence| {
                        occurrence.roles & role::DEFINITION != 0 && code.holds(&occurrence.span)
                    });
                    let inside: HashSet<SymbolId> =
                        named.filter_map(|occurrence| occurrence.symbol).collect();
                    (document.functions).retain(|function| !inside.contains(&function.symbol));
                }
            }
        }
    }

    /// Tells in each document whose the code of its bindings and its routes
    /// is, and of the functions the routes share.
    fn part_documents(&mut self, documents: &[(&Document, &'a Told<'a>)]) {
        for (at, (_, told)) in documents.iter().enumerate() {
            let registered = &told.registered;
            let document = &self.documents[at];
            let mut bindings: Vec<Part> = Vec::new();
            for (symbol, binding) in &document.bindings {
                let Some(code) = binding.code else {
                    continue;
                };
                // Several names may be bound to parts of one value.
                match bindings.iter_mut().find(|part| part.code == code) {
                    Some(part) => part.owners.push(Some(*symbol)),
                    None => bindings.push(Part {
                        code,
                        owners: vec![Some(*symbol)],
                    }),
                }
            }
            let route = |route: usize| Some(document.routes[route].symbol);
            let routes = registered.routes.iter().enumerate();
            let routes = routes.map(|(at, registered)| Part {
                code: registered.code,
                owners: vec![route(at)],
            });
            let shared = registered.shared.iter().map(|shared| {
                let around = || {
                    let binding = innermost(bindings.iter().map(|part| &part.code), &shared.code);
                    let binding = binding.and_then(|binding| bindings[binding].owners[0]);
                    binding.or_else(|| self.inner(&document.functions, shared.code.start_line))
                };
                let routes = shared.routes.iter().map(|&at| route(at));
                Part {
                    code: shared.code,
                    owners: routes.chain(shared.around.then(around)).collect(),
                }
            });
            let mut parts: Vec<Part> = routes.chain(shared).collect();
            parts.extend(bindings);
            self.documents[at].parts = parts;
        }
    }

    /// Finds each document's language, and whether the indexer that wrote
    /// it, by the scheme of its symbols, marks writes and imports.
    fn know_indexers(&mut self, documents: &[(&Document, &'a Told<'a>)]) {
        let schemes: Vec<Option<&str>> = self
            .documents
            .iter()
            .map(|document| {
                document.occurrences.iter().find_map(|occurrence| {
                    let parsed = self.symbols[occurrence.symbol?].parsed.as_ref()?;
                    Some(parsed.scheme.as_ref())
                })
            })
            .collect();
        let mut roles: HashMap<Option<&str>, i32> = HashMap::new();
        for (document, &scheme) in self.documents.iter().zip(&schemes) {
            let marked = document
                .occurrences
                .iter()
                .fold(0, |roles, occurrence| roles | occurrence.roles);
            *roles.entry(scheme).or_default() |= marked;
        }
        let known: Vec<(Option<Language>, i32)> = documents
            .iter()
            .zip(&schemes)
            .map(|((document, _), &scheme)| {
                (Language::of(&document.language, scheme), roles[&scheme])
            })
            .collect();
        for (document, (language, roles)) in self.documents.iter_mut().zip(known) {
            document.language = language;
            document.writes_by_role = roles & role::WRITE_ACCESS != 0;
            document.imports_by_role = roles & role::IMPORT != 0;
        }
    }

    /// Makes a function of each term that is one by its value (see
    /// [`conventions::holds_function`]), so that whatever asks what a
    /// function is gets one answer.
    fn know_function_values(&mut self) {
        for sym in &mut self.symbols {
            let Some((document, occurrence)) = sym.definition else {
                continue;
            };
            let document = &self.documents[document];
            if sym.last().is_some_and(|last| last.suffix == Suffix::Term)
                && conventions::holds_function(
                    document.language,
                    document.occurrences[occurrence].enclosing.is_some(),
                )
            {
                sym.role = Some(Role::Function);
            }
        }
    }

    pub fn intern(&mut self, text: &'a str) -> SymbolId {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = self.symbols.len();
        self.symbols.push(Sym {
            text,
            parsed: None,
            module: String::new(),
            info: None,
            kind: 0,
            own: false,
            is_type: false,
            role: None,
            in_tests: false,
            definition: None,
        });
        self.ids.insert(text, id);
        id
    }

    /// The symbol whose text is `text`, if the index has it.
    pub fn id(&self, text: &str) -> Option<SymbolId> {
        self.ids.get(text).copied()
    }

    /// Reads each symbol, and finds which are the project's own: those of
    /// the packages its files define symbols of.
    fn know_symbols(&mut self) {
        for sym in &mut self.symbols {
            sym.parsed = symbol::parse(sym.text);
            sym.kind = sym.info.map_or(0, |info| info.kind);
        }
        let modules: Vec<String> = {
            let naming = naming_targets(&self.symbols);
            self.symbols
                .iter()
                .map(|sym| {
                    sym.parsed.as_ref().map_or_default(|parsed| {
                        let package = (&*parsed.scheme, &*parsed.manager, &*parsed.package);
                        module_of(parsed, naming.contains(&package))
                    })
                })
                .collect()
        };
        for (sym, module) in self.symbols.iter_mut().zip(modules) {
            if let Some(parsed) = &sym.parsed {
                sym.module = module;
                sym.is_type = is_type(parsed, sym.kind);
                sym.role = role_of(parsed, sym.kind);
                sym.in_tests = parsed.descriptors.iter().any(|descriptor| {
                    descriptor.suffix == Suffix::Namespace
                        && conventions::test_namespace(&descriptor.name)
                });
            }
        }
        let mut own: HashSet<(String, String)> = HashSet::new();
        for (at, document) in self.documents.iter().enumerate() {
            for (index, occurrence) in document.occurrences.iter().enumerate() {
                let Some(id) = occurrence.symbol else {
                    continue;
                };
                if occurrence.roles & role::DEFINITION == 0 {
                    continue;
                }
                let sym = &mut self.symbols[id];
                if let Some((manager, package)) = sym.package() {
                    own.insert((manager.to_owned(), package.to_owned()));
                    sym.definition.get_or_insert((at, index));
                }
            }
        }
        for sym in &mut self.symbols {
            sym.own = sym.package().is_some_and(|(manager, package)| {
                own.contains(&(manager.to_owned(), package.to_owned()))
            });
        }
    }

    /// Finds in each document where its functions, types and tests are,
    /// the module it is, and where its imports end.
    fn span_documents(&mut self) {
        for at in 0..self.documents.len() {
            let document = &self.documents[at];
            let mut definitions: Vec<(usize, SymbolId, Option<Span>)> = document
                .occurrences
                .iter()
                .filter(|occurrence| occurrence.roles & role::DEFINITION != 0)
                .filter_map(|occurrence| {
                    let id = occurrence.symbol?;
                    self.symbols[id].parsed.as_ref()?;
                    Some((occurrence.span.start_line, id, occurrence.enclosing))
                })
                .collect();
            definitions.sort_by_key(|&(line, _, _)| line);
            let marks: Vec<usize> = definitions
                .iter()
                .filter(|&&(_, id, _)| self.symbols[id].function_like() || self.symbols[id].is_type)
                .filter(|&&(_, id, _)| !document.is_route(id))
                .map(|&(line, _, _)| line)
                .collect();
            let last_line = if document.lines.is_empty() {
                definitions
                    .iter()
                    .map(|&(line, _, _)| line)
                    .max()
                    .unwrap_or(0)
            } else {
                document.lines.len() - 1
            };
            let (mut functions, mut types, mut tests) = (Vec::new(), Vec::new(), Vec::new());
            // The functions whose lines the index gives, not a guess.
            let mut told = Vec::new();
            for &(line, id, enclosing) in &definitions {
                let sym = &self.symbols[id];
                let (start, end) = match enclosing {
                    Some(span) if span.one_line => (span.start_line, span.start_line),
                    Some(span) => (span.start_line, span.end_line.max(span.start_line)),
                    // Without its enclosing range, a definition is taken to
                    // run up to the next function or type.
                    None => (
                        line,
                        marks
                            .iter()
                            .find(|&&mark| mark > line)
                            .map_or(last_line, |&next| next - 1),
                    ),
                };
                let spanned = Spanned {
                    start,
                    end,
                    symbol: id,
                };
                if let Some(before) = document.lines.get(start..=line)
                    && conventions::marked_test(document.language, before)
                {
                    tests.push((start, end));
                }
                let last = sym.last().map(|last| last.suffix);
                if enclosing.is_some() && last == Some(Suffix::Namespace) && sym.in_tests {
                    tests.push((start, end));
                }
                if sym.function_like() && !document.is_route(id) {
                    functions.push(spanned);
                    told.extend(enclosing.map(|_| spanned));
                } else if sym.is_type {
                    types.push(spanned);
                } else if enclosing.is_some()
                    && last == Some(Suffix::Term)
                    && conventions::runs_code(sym.kind, start, end)
                {
                    functions.push(spanned);
                    told.push(spanned);
                }
            }
            let functions = self.outermost(functions, &told);
            let module = most_common(
                definitions
                    .iter()
                    .filter(|&&(_, id, _)| self.symbols[id].own)
                    .map(|&(_, id, _)| self.symbols[id].module.as_str()),
            );
            let first_definition = definitions
                .iter()
                .filter(|&&(_, id, _)| {
                    let sym = &self.symbols[id];
                    !matches!(
                        sym.last().map(|last| last.suffix),
                        Some(Suffix::Namespace | Suffix::Meta)
                    ) && !matches!(
                        sym.kind,
                        kind::MODULE | kind::FILE | kind::NAMESPACE | kind::PACKAGE
                    )
                })
                .map(|&(line, _, _)| line)
                .min();
            let document = &mut self.documents[at];
            document.functions = functions;
            document.types = types;
            document.tests = tests;
            document.module = module;
            document.first_definition = first_definition;
        }
    }

    /// Those of `functions`, all of one document, that are in none of
    /// `told`, those of them whose lines the index gives.
    fn outermost(&self, mut functions: Vec<Spanned>, told: &[Spanned]) -> Vec<Spanned> {
        let of_a_type = |spanned: &Spanned| {
            let parsed = self.symbols[spanned.symbol].parsed.as_ref();
            let before = parsed.and_then(|parsed| parsed.descriptors.iter().rev().nth(1));
            before
                .is_some_and(|before| matches!(before.suffix, Suffix::Type | Suffix::TypeParameter))
        };
        let inside = |one: &Spanned| {
            told.iter().any(|around| {
                around.start <= one.start
                    && one.end <= around.end
                    && one.end - one.start < around.end - around.start
            })
        };
        functions.retain(|spanned| of_a_type(spanned) || !inside(spanned));
        functions
    }

    /// Whose code the place `at` of `document` is: a route's, where it is
    /// in what the route is given; in a function that routes reach and
    /// that is inside another, each of those routes', and that other's
    /// too, where that reaches it itself; or else the function's whose
    /// lines it is in. None, once, where it is no function's.
    pub fn owners(
        &self,
        document: usize,
        at: &Span,
    ) -> impl Iterator<Item = Option<SymbolId>> + use<'_, 'a> {
        let document = &self.documents[document];
        let part = innermost(document.parts.iter().map(|part| &part.code), at);
        let part = part.map(|part| &document.parts[part].owners);
        let line = at.start_line;
        let by_line = part
            .is_none()
            .then(|| self.inner(&document.functions, line));
        part.into_iter().flatten().copied().chain(by_line)
    }

    /// The innermost of `spans` around `line`: the shortest, then the
    /// last to start.
    pub fn inner(&self, spans: &[Spanned], line: usize) -> Option<SymbolId> {
        spans
            .iter()
            .filter(|spanned| spanned.start <= line && line <= spanned.end)
            .min_by(|a, b| {
                (a.end - a.start)
                    .cmp(&(b.end - b.start))
                    .then(b.start.cmp(&a.start))
                    .then(self.symbols[a.symbol].text.cmp(self.symbols[b.symbol].text))
            })
            .map(|spanned| spanned.symbol)
    }

    /// Whether the line `line` of `document`, and `symbol` if given, is
    /// tests': its file, its symbol's namespace, or a namespace of tests
    /// around it.
    pub fn is_test(&self, document: usize, symbol: Option<SymbolId>, line: Option<usize>) -> bool {
        let document = &self.documents[document];
        conventions::test_path(document.path)
            || symbol.is_some_and(|id| self.symbols[id].in_tests)
            || line.is_some_and(|line| {
                document
                    .tests
                    .iter()
                    .any(|&(start, end)| start <= line && line <= end)
            })
    }

    /// Whether `occurrence` of `document` is an import: by its role, if
    /// its indexer marks them, or else by convention.
    pub fn is_import(&self, document: usize, occurrence: &Occ) -> bool {
        let document = &self.documents[document];
        if document.imports_by_role {
            occurrence.roles & role::IMPORT != 0
        } else {
            conventions::imported(occurrence.span.start_line, document.first_definition)
        }
    }

    /// Whether `occurrence` of `document` only passes on what it names, or
    /// brings it in: it is on a line that does no more, or, where no syntax
    /// tells that, is an import.
    pub fn passes_on(&self, document: usize, occurrence: &Occ) -> bool {
        let passes = self.documents[document].passes.iter();
        innermost(passes, &occurrence.span).is_some() || self.is_import(document, occurrence)
    }

    /// The text of a line of `document` after a reference at `span`, for
    /// telling whether it writes; nothing when the reference spans lines.
    pub fn after<'d>(&'d self, document: usize, span: &Span) -> Option<&'d str> {
        let document = &self.documents[document];
        if !span.one_line {
            return None;
        }
        let line = document.lines.get(span.start_line)?;
        Some(&line[document.encoding.byte(line, span.end_character)..])
    }

    /// Whether a reference at `occurrence` of `document` writes what it
    /// names: by its role, if the index marks writes, or else by the text
    /// after it.
    pub fn writes(&self, document: usize, occurrence: &Occ, after: Option<&str>) -> bool {
        let document = &self.documents[document];
        if document.writes_by_role {
            return occurrence.roles & role::WRITE_ACCESS != 0;
        }
        match (document.language, after) {
            (Some(language), Some(after)) => language.writes(after),
            _ => false,
        }
    }
}

/// A document's lines, by its text in the index: none where it holds
/// none.
fn lines(document: &Document) -> Vec<String> {
    if document.text.is_empty() {
        return Vec::new();
    }
    document.text.split('\n').map(str::to_owned).collect()
}

/// Whether a symbol is a type of the code: a type, in namespaces and
/// types alone, not in a function, of a type's kind or of none.
fn is_type(parsed: &Symbol<'_>, kind: i32) -> bool {
    parsed
        .descriptors
        .last()
        .is_some_and(|last| last.suffix == Suffix::Type)
        && parsed
            .descriptors
            .iter()
            .all(|descriptor| matches!(descriptor.suffix, Suffix::Namespace | Suffix::Type))
        && (kind == 0 || type_kind(kind).is_some())
}

/// Whether a symbol is a function or a field: by its kind, if the index
/// gives one, or else by its suffix.
fn role_of(parsed: &Symbol<'_>, kind: i32) -> Option<Role> {
    let last = parsed.descriptors.last()?;
    if matches!(
        last.suffix,
        Suffix::Parameter
            | Suffix::TypeParameter
            | Suffix::Meta
            | Suffix::Macro
            | Suffix::Namespace
    ) {
        return None;
    }
    if function_kind(kind) {
        return Some(Role::Function);
    }
    if field_kind(kind) {
        return Some(Role::Field);
    }
    if kind != 0 {
        return None;
    }
    match last.suffix {
        Suffix::Method => Some(Role::Function),
        Suffix::Term => Some(Role::Field),
        _ => None,
    }
}

/// The item most of `items` are, the first of those as many as it.
fn most_common<'s>(items: impl Iterator<Item = &'s str>) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for item in items {
        match counts.iter_mut().find(|(seen, _)| *seen == item) {
            Some((_, count)) => *count += 1,
            None => counts.push((item, 1)),
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for (item, count) in counts {
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((item, count));
        }
    }
    best.map_or_else(String::new, |(item, _)| item.to_owned())
}
