//! The HTTP routes a program registers on a web framework's router, as
//! `app.get("/brands", async (c) => {...})`, each with its code. An index
//! has no symbol of one, nor any of the function without a name it is
//! given, so what it has is all of the function that registers them; and
//! where the framework's types did not resolve, it has no word of the call
//! at all. The syntax of the file tells them, beside the symbols the index
//! has of its names.
//!
//! A route is made a symbol of the file's own, as the index would write
//! it, so that the map reads it as any function's (see
//! [`super::code::Code::read`]).

mod source;

use std::collections::{BTreeSet, HashMap, HashSet};

use tree_sitter::Node;

use self::source::{Call, File, Files, bare, grammar, inside, is_local};
use super::conventions;
use crate::scip::symbol::{self, Suffix};
use crate::scip::{Document, Index, Signature, Span, SymbolInformation, innermost, kind, role};

/// A web framework whose routes are found, by its router: the type whose
/// methods register them, each answering the router itself.
struct Framework {
    /// Its package of npm.
    package: &'static str,
    router: &'static str,
    /// The methods that register a route, given its path and what handles
    /// it, each with the HTTP method a route's name tells it by.
    verbs: &'static [(&'static str, &'static str)],
    /// The one that is given the HTTP methods too, before the path.
    on: &'static str,
    /// The one that puts a path before those registered on its answer.
    base: &'static str,
    /// Its other methods, which register no route.
    others: &'static [&'static str],
}

const FRAMEWORKS: &[Framework] = &[Framework {
    package: "hono",
    router: "Hono",
    verbs: &[
        ("get", "GET"),
        ("post", "POST"),
        ("put", "PUT"),
        ("delete", "DELETE"),
        ("patch", "PATCH"),
        ("options", "OPTIONS"),
        ("all", "ALL"),
    ],
    on: "on",
    base: "basePath",
    others: &["use", "route", "onError", "notFound", "mount"],
}];

/// How many names, one told by the next, are followed to what a path or a
/// router is.
const FOLLOWED: usize = 16;

/// What a file registers.
#[derive(Default)]
pub(super) struct Registered {
    /// Its routes, in the order they are written in.
    pub routes: Vec<Route>,
    pub shared: Vec<Shared>,
}

/// A route.
pub(super) struct Route {
    /// Its symbol, whose name is as `GET /brands`.
    pub symbol: String,
    pub information: SymbolInformation,
    /// Where it is registered: the method's name in the call.
    pub registered: Span,
    /// Its code: what the call is given, the path, what stands before the
    /// handler, and the handler.
    pub code: Span,
}

/// A function declared inside another that routes reach, on their own or
/// through others of these: its code is theirs.
pub(super) struct Shared {
    pub code: Span,
    /// The routes, by their places among the file's.
    pub routes: Vec<usize>,
    /// Whether the code around that is no route's reaches it too.
    pub around: bool,
}

/// What each file of `index` registers, in the order of its documents.
pub(super) fn find(index: &Index) -> Vec<Registered> {
    let files = Files::of(index);
    (0..index.documents.len())
        .map(|at| registered(&files, at).unwrap_or_default())
        .collect()
}

fn registered(files: &Files<'_>, at: usize) -> Option<Registered> {
    let document = &files.index.documents[at];
    let path = &document.relative_path;
    if grammar(path).is_none() || conventions::test_path(path) {
        return None;
    }
    let frameworks: Vec<&Framework> = FRAMEWORKS
        .iter()
        .filter(|framework| framework.is_named_in(document))
        .collect();
    if frameworks.is_empty() {
        return None;
    }
    let file = files.get(at)?;
    let namespace = namespace(document)?;
    let mut found: Vec<Found> = frameworks
        .into_iter()
        .flat_map(|framework| Reader::new(files, file, framework).routes())
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_by_key(|route| {
        let at = route.registered;
        (at.start_line, at.start_character)
    });
    let mut named: HashMap<String, usize> = HashMap::new();
    let routes: Vec<Route> = found
        .into_iter()
        .map(|found| {
            let count = named.entry(found.name.clone()).or_default();
            let route = found.route(namespace, *count);
            *count += 1;
            route
        })
        .collect();
    let shared = shared(file, &routes);
    Some(Registered { routes, shared })
}

/// The start of the symbols of what `document` itself defines, up to its
/// own namespaces: the shortest of those it defines in some.
fn namespace(document: &Document) -> Option<&str> {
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

/// A route as its file tells it, before it is a symbol.
struct Found {
    name: String,
    signature: String,
    documentation: Option<String>,
    registered: Span,
    code: Span,
}

impl Found {
    /// It as a symbol in `namespace`, after `before` others of its name.
    fn route(self, namespace: &str, before: usize) -> Route {
        let name = self.name.replace('`', "``");
        let which = if before == 0 {
            String::new()
        } else {
            format!("+{before}")
        };
        let symbol = format!("{namespace}`{name}`({which}).");
        Route {
            information: SymbolInformation {
                symbol: symbol.clone(),
                kind: kind::FUNCTION,
                documentation: self.documentation.into_iter().collect(),
                signature_documentation: Some(Signature {
                    text: self.signature,
                }),
                ..SymbolInformation::default()
            },
            symbol,
            registered: self.registered,
            code: self.code,
        }
    }
}

impl Framework {
    /// Whether `document` may name it: it names a symbol of the package, or
    /// its text the package.
    fn is_named_in(&self, document: &Document) -> bool {
        let package = format!(" npm {} ", self.package);
        let mut quoted = ['"', '\'']
            .iter()
            .map(|quote| format!("{quote}{}", self.package));
        quoted.any(|named| document.text.contains(&named))
            || (document.occurrences.iter()).any(|occurrence| occurrence.symbol.contains(&package))
    }

    /// Whether the package has `symbol`, of the router or a member of it.
    fn has(&self, symbol: &str) -> bool {
        symbol::parse(symbol).is_some_and(|parsed| {
            let mut types = parsed.descriptors.iter().rev();
            let of = types.find(|descriptor| descriptor.suffix == Suffix::Type);
            parsed.manager == "npm"
                && parsed.package == self.package
                && of.is_some_and(|of| of.name == self.router)
        })
    }

    /// Whether `method` answers the router it is called on, or one made
    /// from it.
    fn answers(&self, method: &str) -> bool {
        method == self.on
            || method == self.base
            || self.others.contains(&method)
            || self.verbs.iter().any(|(verb, _)| *verb == method)
    }
}

/// A piece of a text the code puts together.
enum Piece {
    /// Its letters, where the code tells them.
    Told(String),
    /// Or the code that gives them as it runs.
    Code(String),
}

/// `pieces` as one text, the code of each that is code in it as a template
/// has it, as `${prefix}/items`.
fn said(pieces: &[Piece]) -> String {
    let said = pieces.iter().map(|piece| match piece {
        Piece::Told(text) => text.clone(),
        Piece::Code(code) => format!("${{{code}}}"),
    });
    said.collect()
}

fn is_told(piece: &Piece) -> bool {
    matches!(piece, Piece::Told(_))
}

/// What a call is made on.
#[derive(Default)]
struct Receiver {
    /// Whether the file tells that it is the framework's router.
    router: bool,
    /// The path put before those registered on it, where the file tells
    /// of one.
    base: Option<String>,
}

/// A file as it is read for the routes of one framework.
struct Reader<'f, 'a> {
    files: &'f Files<'a>,
    file: &'f File<'a>,
    framework: &'f Framework,
    /// The names the file imports the router by.
    imported: Vec<Node<'f>>,
}

impl<'f, 'a> Reader<'f, 'a> {
    fn new(files: &'f Files<'a>, file: &'f File<'a>, framework: &'f Framework) -> Self {
        let imports = inside(file.tree.root_node());
        let imports = imports.into_iter().filter(|import| {
            let from = import.child_by_field_name("source");
            import.kind() == "import_statement"
                && from.is_some_and(|from| {
                    let from = file.text_of(from).trim_matches(['"', '\'']);
                    let entry = from.strip_prefix(framework.package);
                    entry.is_some_and(|entry| entry.is_empty() || entry.starts_with('/'))
                })
        });
        let named = imports.flat_map(inside).flat_map(inside).flat_map(inside);
        let imported = named.filter_map(|named| {
            let name = named.child_by_field_name("name")?;
            let alias = named.child_by_field_name("alias");
            (file.text_of(name) == framework.router).then_some(alias.unwrap_or(name))
        });
        Self {
            files,
            file,
            framework,
            imported: imported.collect(),
        }
    }

    fn routes(&self) -> Vec<Found> {
        let mut found = Vec::new();
        // The statement last come to, and the calls of the chain it is.
        let mut statement = None;
        let mut chain = HashSet::new();
        self.file.each(|node| match node.kind() {
            "expression_statement" => {
                statement = Some(node);
                chain = chained(node);
            }
            "call_expression" => {
                let statement = statement.filter(|_| chain.contains(&node.id()));
                let route = Call::of(node).and_then(|call| self.route(node, call, statement));
                found.extend(route);
            }
            _ => {}
        });
        found
    }

    /// The route `node`, the call `call`, registers, if it is one: a call
    /// that registers what a table lists, whose path or method the code
    /// alone gives, is of many, and none. `statement` is the one that is
    /// the chain the call is of, if one is.
    fn route(&self, node: Node<'f>, call: Call<'f>, statement: Option<Node<'f>>) -> Option<Found> {
        let method = self.file.text_of(call.method);
        let mut verbs = self.framework.verbs.iter();
        let verb = verbs.find(|(verb, _)| *verb == method);
        if verb.is_none() && method != self.framework.on {
            return None;
        }
        let symbols = self.file.symbols(call.method);
        let receiver = self.receiver(call.receiver, FOLLOWED);
        // Where the index knows the method, it knows whose it is.
        let is_router = if symbols.is_empty() {
            receiver.router
        } else {
            symbols.iter().any(|symbol| self.framework.has(symbol))
        };
        if !is_router {
            return None;
        }
        let given = inside(call.arguments);
        let (methods, paths, handlers) = if let Some((_, verb)) = verb {
            let (path, handlers) = given.split_first()?;
            (vec![(*verb).to_owned()], vec![self.path(*path)?], handlers)
        } else {
            let [methods, paths, handlers @ ..] = &given[..] else {
                return None;
            };
            let methods = each_of(*methods).into_iter().map(|method| {
                let method = self.text_of(self.file, method, FOLLOWED);
                let told = method.iter().all(is_told);
                told.then(|| said(&method).to_uppercase())
            });
            let paths = each_of(*paths).into_iter().map(|path| self.path(path));
            let paths: Option<Vec<String>> = paths.collect();
            (methods.collect::<Option<Vec<String>>>()?, paths?, handlers)
        };
        let handler = *handlers.last()?;
        let paths = paths.into_iter().map(|path| match &receiver.base {
            Some(base) => joined(base, &path),
            None => rooted(path),
        });
        let paths: Vec<String> = paths.collect();
        let name = format!("{} {}", methods.join("|"), paths.join("|"));
        let (open, close) = (
            call.arguments.start_position(),
            call.arguments.end_position(),
        );
        let (line, open) = self.file.place(open);
        let (end, close) = self.file.place(close);
        Some(Found {
            name: name.split_whitespace().collect::<Vec<_>>().join(" "),
            signature: self.signature(node, call, handler),
            documentation: statement.and_then(|statement| self.documentation(statement)),
            registered: self.file.span(call.method),
            code: Span::between((line, open + 1), (end, close.saturating_sub(1))),
        })
    }

    /// The path `node` gives, if the code tells any of it.
    fn path(&self, node: Node<'f>) -> Option<String> {
        let pieces = self.text_of(self.file, node, FOLLOWED);
        pieces.iter().any(is_told).then(|| said(&pieces))
    }

    /// The text `node` of `file` gives: a string's or a template's, that of
    /// a constant with one, or of several put together, in at most `left`
    /// steps from one to the next.
    fn text_of(&self, file: &'f File<'a>, node: Node<'f>, left: usize) -> Vec<Piece> {
        let node = bare(node);
        let code = || {
            let code = file.text_of(node).split_whitespace();
            vec![Piece::Code(code.collect::<Vec<_>>().join(" "))]
        };
        let Some(left) = left.checked_sub(1) else {
            return code();
        };
        let told = |from: usize, to: usize| Piece::Told(cooked(&file.text[from..to]));
        match node.kind() {
            "string" | "template_string" => {
                let Some((mut from, end)) = between_quotes(node) else {
                    return code();
                };
                let mut pieces = Vec::new();
                let given = inside(node).into_iter();
                for given in given.filter(|given| given.kind() == "template_substitution") {
                    if from < given.start_byte() {
                        pieces.push(told(from, given.start_byte()));
                    }
                    for given in inside(given) {
                        pieces.extend(self.text_of(file, given, left));
                    }
                    from = given.end_byte();
                }
                if from < end || pieces.is_empty() {
                    pieces.push(told(from, end));
                }
                pieces
            }
            "binary_expression" => {
                let part = |field| node.child_by_field_name(field);
                let (Some(one), Some(other)) = (part("left"), part("right")) else {
                    return code();
                };
                if part("operator").is_none_or(|operator| file.text_of(operator) != "+") {
                    return code();
                }
                let mut pieces = self.text_of(file, one, left);
                pieces.extend(self.text_of(file, other, left));
                pieces
            }
            "identifier" | "member_expression" => {
                let constant = || {
                    let (home, value) = self.constant(file, node, left)?;
                    let pieces = self.text_of(home, value, left);
                    pieces.iter().any(is_told).then_some(pieces)
                };
                constant().unwrap_or_else(code)
            }
            _ => code(),
        }
    }

    /// What the constant `node` of `file` names is made of, and the file
    /// that has it: the value of a `const`, or that of a member of one that
    /// is an object, or of an enum, which it answers itself where `node`
    /// names all of it.
    fn constant(
        &self,
        file: &'f File<'a>,
        node: Node<'f>,
        left: usize,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        let left = left.checked_sub(1)?;
        if node.kind() == "identifier" {
            let (home, declared) = self.files.declaration(file, node)?;
            if declared.kind() == "enum_declaration" {
                return Some((home, declared.child_by_field_name("body")?));
            }
            let kind = declared.parent()?.child_by_field_name("kind")?;
            let value = bare(declared.child_by_field_name("value")?);
            return (home.text_of(kind) == "const").then_some((home, value));
        }
        let object = bare(node.child_by_field_name("object")?);
        let name = file.text_of(node.child_by_field_name("property")?);
        let (mut home, mut of) = self.constant(file, object, left)?;
        if of.kind() == "identifier" {
            (home, of) = self.constant(home, of, left)?;
        }
        let mut members = inside(of).into_iter().rev();
        members.find_map(|member| {
            let field = match member.kind() {
                "pair" => "key",
                "enum_assignment" => "name",
                _ => return None,
            };
            let named = home.text_of(member.child_by_field_name(field)?);
            let value = bare(member.child_by_field_name("value")?);
            (named.trim_matches(['"', '\'']) == name).then_some((home, value))
        })
    }

    /// What the receiver `node` of a call is, following at most `left`
    /// names: down the calls the router answers itself from, to one made
    /// there, or to what this file declares as one: a name, or what a
    /// function of it answers.
    fn receiver(&self, node: Node<'f>, left: usize) -> Receiver {
        let mut node = bare(node);
        let mut bases = Vec::new();
        while let Some(call) = Call::of(node) {
            let method = self.file.text_of(call.method);
            if !self.framework.answers(method) {
                break;
            }
            if method == self.framework.base {
                let base = inside(call.arguments).first().copied();
                bases.extend(base.map(|base| said(&self.text_of(self.file, base, FOLLOWED))));
            }
            node = bare(call.receiver);
        }
        let mut receiver = match node.kind() {
            "new_expression" => Receiver {
                router: (node.child_by_field_name("constructor"))
                    .is_some_and(|made| self.is_router(made)),
                base: None,
            },
            "identifier" => self.declared(node, left),
            "member_expression" => (node.child_by_field_name("property"))
                .map_or_else(Receiver::default, |name| self.declared(name, left)),
            "call_expression" => Receiver {
                router: self.answers_router(node, left),
                base: None,
            },
            _ => Receiver::default(),
        };
        for base in bases.iter().rev() {
            receiver.base = Some(match &receiver.base {
                Some(before) => joined(before, base),
                None => rooted(base.clone()),
            });
        }
        receiver
    }

    /// What the name `name` is as a receiver, as its declaration in this
    /// file tells it: by its value, or the type it is said to have.
    fn declared(&self, name: Node<'f>, left: usize) -> Receiver {
        let Some((declared, left)) = self.file.declaration(name).zip(left.checked_sub(1)) else {
            return Receiver::default();
        };
        let value = declared.child_by_field_name("value");
        let value = value.map_or_else(Receiver::default, |value| self.receiver(value, left));
        let said = declared.child_by_field_name("type");
        Receiver {
            router: value.router || said.is_some_and(|said| self.is_router_type(said, left)),
            base: value.base,
        }
    }

    /// Whether the call `node` is of a function this file declares to
    /// answer the router.
    fn answers_router(&self, node: Node<'f>, left: usize) -> bool {
        let answered = || {
            let function = bare(node.child_by_field_name("function")?);
            let declared = self.file.declaration(function)?;
            let value = declared.child_by_field_name("value");
            let function = value.map_or(declared, bare);
            function.child_by_field_name("return_type")
        };
        answered().is_some_and(|said| self.is_router_type(said, left))
    }

    /// Whether the type `said` is the router's, one of several it may be,
    /// or another name this file gives it.
    fn is_router_type(&self, said: Node<'f>, left: usize) -> bool {
        let Some(left) = left.checked_sub(1) else {
            return false;
        };
        if matches!(
            said.kind(),
            "type_annotation" | "union_type" | "intersection_type" | "parenthesized_type"
        ) {
            let mut said = inside(said).into_iter();
            return said.any(|said| self.is_router_type(said, left));
        }
        let name = said.child_by_field_name("name").unwrap_or(said);
        let alias = || {
            let declared = self.file.declaration(name)?;
            let is_alias = declared.kind() == "type_alias_declaration";
            is_alias.then(|| declared.child_by_field_name("value"))?
        };
        self.is_router(name) || alias().is_some_and(|said| self.is_router_type(said, left))
    }

    /// Whether `name`, of a class or a type, is the framework's router: by
    /// the index, or as the file imports it, where the index has not the
    /// package.
    fn is_router(&self, name: Node<'f>) -> bool {
        let symbols = self.file.symbols(name);
        if symbols.is_empty() {
            let mut imported = self.imported.iter();
            return imported.any(|router| self.file.text_of(*router) == self.file.text_of(name));
        }
        let imported = |symbol| {
            let mut imported = self.imported.iter();
            imported.any(|router| self.file.symbols(*router).contains(symbol))
        };
        symbols
            .iter()
            .any(|symbol| self.framework.has(symbol) || imported(symbol))
    }

    /// The call `node` as a signature: from what it is called on, or, on
    /// another call's answer, from there on, to the end of what `handler`,
    /// the last it is given, is given itself; all of it where that is no
    /// function written there.
    fn signature(&self, node: Node<'f>, call: Call<'f>, handler: Node<'f>) -> String {
        let receiver = if bare(call.receiver).kind() == "call_expression" {
            ""
        } else {
            self.file.text_of(call.receiver)
        };
        // What is between the two may be a comment.
        let dot = call.method.prev_sibling();
        let start = dot.map_or(call.method.start_byte(), |dot| dot.start_byte());
        let end = given_to(handler).unwrap_or(node.end_byte());
        format!("{receiver}{}", self.file.text[start..end].trim_end())
    }

    /// The `JSDoc` comment right above `statement`, up to its tags.
    fn documentation(&self, statement: Node<'f>) -> Option<String> {
        let above = statement.prev_sibling()?;
        if above.kind() != "comment"
            || above.end_position().row + 1 != statement.start_position().row
        {
            return None;
        }
        let comment = self.file.text_of(above).strip_prefix("/**")?;
        let lines = comment.trim_end_matches("*/").lines();
        let lines = lines.map(|line| line.trim_start().trim_start_matches('*').trim());
        let lines: Vec<&str> = lines.take_while(|line| !line.starts_with('@')).collect();
        Some(lines.join("\n"))
    }
}

/// The calls `statement` is a chain of, by their nodes' ids.
fn chained(statement: Node<'_>) -> HashSet<usize> {
    let mut calls = HashSet::new();
    let mut next = inside(statement).first().copied();
    while let Some(node) = next {
        if node.kind() == "call_expression" {
            calls.insert(node.id());
        }
        next =
            (node.child_by_field_name("function")).or_else(|| node.child_by_field_name("object"));
    }
    calls
}

/// Where in its file's text what is between the quotes of the string or
/// the template `node` starts and ends.
fn between_quotes(node: Node<'_>) -> Option<(usize, usize)> {
    let mut cursor = node.walk();
    let mut quotes = node.children(&mut cursor).filter(|node| !node.is_named());
    let (open, close) = (quotes.next()?, quotes.last()?);
    Some((open.end_byte(), close.start_byte()))
}

/// The expressions `node` lists, or it itself, where it is no list.
fn each_of(node: Node<'_>) -> Vec<Node<'_>> {
    let node = bare(node);
    if node.kind() == "array" {
        inside(node)
    } else {
        vec![node]
    }
}

/// Where what the function `handler` is given ends, `=>` too: of the
/// last a call is given, where `handler` is what a call makes of one.
fn given_to(handler: Node<'_>) -> Option<usize> {
    let mut handler = bare(handler);
    while let Some(arguments) = handler.child_by_field_name("arguments") {
        handler = bare(*inside(arguments).last()?);
    }
    let body = handler.child_by_field_name("body")?;
    is_function(handler).then_some(body.prev_sibling()?.end_byte())
}

fn is_function(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    )
}

/// `path` from the root, as Hono puts it there, unless code gives how it
/// starts.
fn rooted(path: String) -> String {
    if path.starts_with('/') || path.starts_with("${") {
        path
    } else {
        format!("/{path}")
    }
}

/// The path `path` after `base`, with one `/` between them, as Hono puts
/// them together.
fn joined(base: &str, path: &str) -> String {
    if path == "/" {
        return base.to_owned();
    }
    let base = base.strip_suffix('/').unwrap_or(base);
    format!("{base}/{}", path.strip_prefix('/').unwrap_or(path))
}

/// The letters `raw`, the source of a string, gives: each escape the
/// letter after its `\`, but one by a number, which stays as it is
/// written.
fn cooked(raw: &str) -> String {
    let mut out = String::new();
    let mut letters = raw.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some(by @ ('u' | 'x')) => out.extend(['\\', by]),
                Some('n' | 'r' | 't') => out.push(' '),
                Some(letter) => out.push(letter),
                None => {}
            },
            letter => out.push(letter),
        }
    }
    out
}

/// The functions declared inside others of `file` that `routes` reach,
/// each with those it is of.
fn shared(file: &File<'_>, routes: &[Route]) -> Vec<Shared> {
    let mut locals: HashMap<&str, usize> = HashMap::new();
    let mut codes: Vec<Span> = Vec::new();
    file.each(|node| {
        let function = match node.kind() {
            "function_declaration" | "generator_function_declaration" => true,
            "variable_declarator" => {
                let value = node.child_by_field_name("value");
                value.is_some_and(|value| is_function(bare(value)))
            }
            _ => false,
        };
        let name = node.child_by_field_name("name").filter(|_| function);
        let symbols = name.map_or(&[][..], |name| file.symbols(name));
        if let Some(local) = symbols.iter().find(|symbol| is_local(symbol)) {
            locals.insert(local, codes.len());
            codes.push(file.span(node));
        }
    });
    // Which of them the code of each names: of a route, of one of them, or
    // of neither.
    let all = || routes.iter().map(|route| &route.code).chain(&codes);
    let mut names: HashMap<Option<usize>, BTreeSet<usize>> = HashMap::new();
    for occurrence in &file.document.occurrences {
        let Some(&local) = locals.get(occurrence.symbol.as_str()) else {
            continue;
        };
        if let Some(at) = occurrence
            .span()
            .filter(|_| !occurrence.is(role::DEFINITION))
        {
            names
                .entry(innermost(all(), &at))
                .or_default()
                .insert(local);
        }
    }
    // One declared in the code of another is of its code, named or not.
    let nowhere = Span::between((0, 0), (0, 0));
    for (local, code) in codes.iter().enumerate() {
        let others = all().map(|span| if span == code { &nowhere } else { span });
        if let around @ Some(_) = innermost(others, code) {
            names.entry(around).or_default().insert(local);
        }
    }
    let reached = |from: Vec<Option<usize>>| -> HashSet<usize> {
        let mut reached = HashSet::new();
        let mut next = from;
        while let Some(from) = next.pop() {
            for &local in names.get(&from).into_iter().flatten() {
                if reached.insert(local) {
                    next.push(Some(routes.len() + local));
                }
            }
        }
        reached
    };
    let by_route: Vec<HashSet<usize>> = (0..routes.len())
        .map(|route| reached(vec![Some(route)]))
        .collect();
    let of = |local: usize| -> Vec<usize> {
        let routes = by_route.iter().enumerate();
        let routes = routes.filter(|(_, reached)| reached.contains(&local));
        routes.map(|(route, _)| route).collect()
    };
    let of: Vec<Vec<usize>> = (0..codes.len()).map(of).collect();
    // The code around has what no route reaches.
    let unreached = (0..codes.len()).filter(|&local| of[local].is_empty());
    let around = unreached.map(|local| Some(routes.len() + local));
    let around = reached(std::iter::once(None).chain(around).collect());
    let shared = codes.into_iter().zip(of).enumerate();
    shared
        .filter(|(_, (_, routes))| !routes.is_empty())
        .map(|(local, (code, routes))| Shared {
            code,
            routes,
            around: around.contains(&local),
        })
        .collect()
}
