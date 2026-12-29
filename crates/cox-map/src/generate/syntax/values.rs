//! What a value written in a file is to the map, as its syntax tells it
//! beside the index: whether it is a function or holds some, as what
//! `memo(..)` answers or an object of operations does; and the record it
//! is or gives, whose properties are the members of the card that holds
//! it. It is told by what is written and what the names in it are, by
//! their symbols, and never by what a function that wraps another is
//! called.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use tree_sitter::Node;

use crate::generate::routes::Registered;
use crate::generate::routes::source::{File, Files, bare, inside, is_function};
use crate::generate::text::{LONGEST, LONGEST_ALONE, doc_of, sig_of};
use crate::generated::{BINDING, OBJECT};
use crate::scip::symbol::{self, Suffix};
use crate::scip::{Span, innermost};

/// How many functions and names, one told by the next, are followed to the
/// record a value is.
const FOLLOWED: usize = 16;
/// The most members a card is told with: functions that answer objects of
/// functions that do can come to any number.
const MOST: usize = 500;
/// The most values looked at for one card, for each may be what several
/// functions answer, and each of those what several others do.
const LOOKED_AT: usize = 4000;

/// What a value that has functions is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// A function, or what a call makes of the one it is given, as a
    /// component is of `memo(..)`.
    Function,
    /// What has some: an object, or what any other call that is given some
    /// answers, as `z.string().refine(..)` or `queryOptions({..})`.
    Others,
}

/// The values of the files of an index.
pub(super) struct Values<'f, 'a> {
    files: &'f Files<'a>,
    /// What each file registers, in the order of the index.
    registered: &'f [Registered],
    /// What each value asked for holds, by its file and its node.
    known: RefCell<HashMap<Step, Option<Holds>>>,
    /// How many values are still looked at for the card being read.
    left: Cell<usize>,
}

/// A node of a file, by the file's place in the index and its own id.
type Step = (usize, usize);

/// An object written in a file, and the functions and names followed to it.
struct Given<'f, 'a> {
    file: &'f File<'a>,
    object: Node<'f>,
    trail: Vec<Step>,
}

/// A property of an object: a pair, a method, or a name alone.
struct Property<'f, 'a> {
    file: &'f File<'a>,
    node: Node<'f>,
    key: Node<'f>,
    name: String,
    trail: Vec<Step>,
}

/// A property of the record a card holds or hands out.
#[derive(Debug)]
pub(crate) struct Member<'a> {
    /// Its name in the record, as `getDetail.useExecute`, and of what a
    /// function of the record answers, as `use().getDetail`.
    pub name: String,
    pub function: bool,
    /// Whether it is a type, which only a package may hand on.
    pub is_type: bool,
    /// The symbols the index has of it, where it is written.
    pub symbols: Vec<&'a str>,
    /// The file it is written in, by its place in the index, and where.
    pub at: usize,
    pub written: Span,
    pub signature: String,
    pub documentation: String,
    /// The code of a function: what is written as its value.
    pub code: Option<Span>,
}

/// The members of a record, each name once: of several records one value
/// may be, a name they share is one member.
#[derive(Default)]
struct Members<'a> {
    all: Vec<Member<'a>>,
    places: HashMap<String, usize>,
}

impl<'a> Members<'a> {
    fn add(&mut self, member: Member<'a>) {
        if let Some(&place) = self.places.get(&member.name) {
            let known = &mut self.all[place].symbols;
            for symbol in member.symbols {
                if !known.contains(&symbol) {
                    known.push(symbol);
                }
            }
        } else if self.all.len() < MOST {
            self.places.insert(member.name.clone(), self.all.len());
            self.all.push(member);
        }
    }

    fn has_function(&self) -> bool {
        self.all.iter().any(|member| member.function)
    }
}

impl<'f, 'a> Values<'f, 'a> {
    pub fn new(files: &'f Files<'a>, registered: &'f [Registered]) -> Self {
        Self {
            files,
            registered,
            known: RefCell::default(),
            left: Cell::new(LOOKED_AT),
        }
    }

    /// What a card of `value`, which a name of the module `file` is bound
    /// to, says it is: a binding, of what a call answers that is given
    /// functions or answers an object of some, or an object. None of a value
    /// that holds no function but those of its routes, which have
    /// cards of their own.
    pub fn card(&self, file: &'f File<'a>, value: Node<'f>) -> Option<&'static str> {
        let value = bare(value);
        let kind = match value.kind() {
            "call_expression" | "new_expression" => BINDING,
            "object" => OBJECT,
            _ => return None,
        };
        self.left.set(LOOKED_AT);
        let answers = |given: &Given<'f, 'a>| self.has(given.file, given.object);
        let holds = self.holds(file, value).is_some()
            || (value.kind() == "call_expression"
                && self.objects(file, value, &[]).iter().any(answers));
        holds.then_some(kind)
    }

    /// What `value` holds, where it is written.
    fn holds(&self, file: &'f File<'a>, value: Node<'f>) -> Option<Holds> {
        let value = bare(value);
        let step = (file.at, value.id());
        if let Some(&known) = self.known.borrow().get(&step) {
            return known;
        }
        // A name that leads back to it tells nothing of it.
        self.known.borrow_mut().insert(step, None);
        let holds = match value.kind() {
            "class" => Some(Holds::Function),
            _ if is_function(value) => Some(Holds::Function),
            "call_expression" if self.makes_function(file, value) => Some(Holds::Function),
            "object" | "call_expression" | "new_expression" => {
                self.has(file, value).then_some(Holds::Others)
            }
            _ if is_name(value) => self.named(file, value),
            _ => None,
        };
        self.known.borrow_mut().insert(step, holds);
        holds
    }

    /// What the name `name`, or the member it ends in, is.
    fn named(&self, file: &'f File<'a>, name: Node<'f>) -> Option<Holds> {
        let name = name.child_by_field_name("property").unwrap_or(name);
        let mut symbols = file.symbols(name).iter();
        if symbols.any(|symbol| self.is_function_symbol(file, symbol)) {
            return Some(Holds::Function);
        }
        if let Some((home, declared)) = self.files.declaration(file, name) {
            return match declared.kind() {
                "function_declaration"
                | "generator_function_declaration"
                | "function_signature"
                | "method_definition"
                | "class_declaration"
                | "abstract_class_declaration" => Some(Holds::Function),
                "variable_declarator" => {
                    let value = bare(declared.child_by_field_name("value")?);
                    let whole = is_function(value) || is_name(value) || value.kind() == "class";
                    (whole || is_constant_of_module(declared)).then(|| self.holds(home, value))?
                }
                _ => None,
            };
        }
        let (home, written) = self.files.property(file, name)?;
        match written.kind() {
            "pair" => self.holds(home, written.child_by_field_name("value")?),
            "method_definition" => Some(Holds::Function),
            _ => self.holds(home, written),
        }
    }

    /// Whether `node` has a function that is no route's, written in it or
    /// named: of a call, in what it is given, and in the calls its answer
    /// is made on.
    fn has(&self, file: &'f File<'a>, node: Node<'f>) -> bool {
        let node = bare(node);
        let any = |nodes: Vec<Node<'f>>| nodes.into_iter().any(|node| self.has(file, node));
        match node.kind() {
            "object" | "array" | "arguments" | "spread_element" | "await_expression" => {
                any(inside(node))
            }
            "pair" => {
                (node.child_by_field_name("value")).is_some_and(|value| self.has(file, value))
            }
            "call_expression" | "new_expression" => {
                let given = node.child_by_field_name("arguments");
                given.is_some_and(|given| self.has(file, given))
                    || made_on(node).is_some_and(|call| self.has(file, call))
            }
            "ternary_expression" | "binary_expression" => any(either(file, node)),
            "method_definition" => !self.is_of_a_route(file, node),
            _ if is_function(node) || is_name(node) || node.kind() == "class" => {
                !self.is_of_a_route(file, node) && self.holds(file, node).is_some()
            }
            _ => false,
        }
    }

    /// Whether the call `node` is given a function to make one of: as one of
    /// what it is given, not in an object there, by a function that stands
    /// alone or is of a module or a global, as `memo(..)`, `React.memo(..)`
    /// and `Object.assign(..)` are. A method of what the code has, as
    /// `rows.map(..)`, or of what another call answers, as
    /// `z.string().refine(..)`, makes something else.
    fn makes_function(&self, file: &'f File<'a>, node: Node<'f>) -> bool {
        let called = node.child_by_field_name("function").map(bare);
        let of = called.and_then(|called| called.child_by_field_name("object"));
        if of.is_some_and(|of| of.kind() != "identifier" || self.is_of_the_code(file, of)) {
            return false;
        }
        let given = node.child_by_field_name("arguments").map(inside);
        let mut given = given.into_iter().flatten();
        given.any(|given| {
            !self.is_of_a_route(file, given) && self.holds(file, given) == Some(Holds::Function)
        })
    }

    /// Whether the code of the project declares the name `name` of `file`,
    /// and does not only import it from outside.
    fn is_of_the_code(&self, file: &'f File<'a>, name: Node<'f>) -> bool {
        let here = |symbol: &&str| {
            let mut around = file.definition(symbol);
            while let Some(node) = around.filter(|node| node.kind() != "import_statement") {
                around = node.parent();
                if around.is_none() {
                    return true;
                }
            }
            false
        };
        file.symbols(name).iter().any(here) || self.files.declaration(file, name).is_some()
    }

    fn is_of_a_route(&self, file: &File<'a>, node: Node<'_>) -> bool {
        let routes = self.registered[file.at].routes.iter();
        innermost(routes.map(|route| &route.code), &file.span(node)).is_some()
    }

    /// Whether the index tells that `symbol`, which `file` names, is a
    /// function: by what it is, or by its type.
    pub fn is_function_symbol(&self, file: &File<'a>, symbol: &str) -> bool {
        let is_method = || {
            let parsed = symbol::parse(symbol)?;
            Some(parsed.descriptors.last()?.suffix == Suffix::Method)
        };
        is_method().unwrap_or(false) || is_function_type(&self.said(file, symbol))
    }

    /// The type the index tells of the variable or the property `symbol`,
    /// which `file` names: what comes after its name, as in
    /// `const limit: 100`. Empty where it tells none.
    pub fn said(&self, file: &File<'a>, symbol: &str) -> String {
        let information = self.files.information(file, symbol);
        let said = sig_of(information, &[], 0, LONGEST_ALONE);
        let said = said.split_once(": ").map(|(_, said)| said.to_owned());
        said.unwrap_or_default()
    }

    /// The members of what a card is bound to: of the object `value` is,
    /// or, of a call, of what the function of the project it is of answers,
    /// or else of the objects written in what it is given.
    pub fn members_of_value(&self, file: &'f File<'a>, value: Node<'f>) -> Vec<Member<'a>> {
        self.left.set(LOOKED_AT);
        let mut members = Members::default();
        self.read(self.objects(file, value, &[]), "", &mut members);
        if !members.has_function() {
            members = Members::default();
            let given = given_objects(value).into_iter();
            let given = given.map(|object| Given {
                file,
                object,
                trail: Vec::new(),
            });
            self.read(given.collect(), "", &mut members);
        }
        members.all
    }

    /// The members of what the function `function` answers: none where
    /// it is plain data.
    pub fn members_of_answer(&self, file: &'f File<'a>, function: Node<'f>) -> Vec<Member<'a>> {
        self.left.set(LOOKED_AT);
        let mut members = Members::default();
        self.read(self.answers(file, function, &[]), "", &mut members);
        if members.has_function() {
            members.all
        } else {
            Vec::new()
        }
    }

    /// Reads the properties of `given`, whose names come after `before`,
    /// into `members`: each, then those of the object it is, or of what it
    /// answers, where it is a function that answers some.
    fn read(&self, given: Vec<Given<'f, 'a>>, before: &str, members: &mut Members<'a>) {
        for given in given {
            for property in self.properties(given) {
                if members.all.len() >= MOST {
                    return;
                }
                let name = format!("{before}{}", property.name);
                let (file, value) = (property.file, property.value());
                members.add(self.member(&property, name.clone()));
                if value.kind() == "object" {
                    let given = Given {
                        file,
                        object: value,
                        trail: property.trail,
                    };
                    self.read(vec![given], &format!("{name}."), members);
                } else if is_function(value) || value.kind() == "method_definition" {
                    let mut answered = Members::default();
                    let answers = self.answers(file, value, &property.trail);
                    self.read(answers, &format!("{name}()."), &mut answered);
                    if answered.has_function() {
                        answered
                            .all
                            .into_iter()
                            .for_each(|member| members.add(member));
                    }
                }
            }
        }
    }

    fn member(&self, property: &Property<'f, 'a>, name: String) -> Member<'a> {
        let Property {
            file, node, key, ..
        } = *property;
        let value = property.value();
        let symbols = file.symbols(key);
        let own = |symbol: &&&str| {
            let parsed = symbol::parse(symbol);
            let last = parsed.and_then(|parsed| Some(parsed.descriptors.last()?.suffix));
            last == Some(Suffix::Meta)
        };
        let mut said = symbols.iter().map(|symbol| self.said(file, symbol));
        let function = match value.kind() {
            "method_definition" => !is_accessor(value),
            "class" => true,
            _ if is_function(value) => true,
            _ if symbols
                .iter()
                .any(|symbol| self.is_function_symbol(file, symbol)) =>
            {
                true
            }
            _ if said.any(|said| is_plain_type(&said)) => false,
            _ => self.holds(file, value) == Some(Holds::Function),
        };
        let mut information = (symbols.iter().filter(own).chain(symbols))
            .filter_map(|symbol| self.files.information(file, symbol));
        let information = information.next();
        let said = if value.kind() == "object" {
            shown(file, value)
        } else {
            sig_of(information, &[], 0, LONGEST)
        };
        Member {
            name,
            function,
            is_type: false,
            symbols: symbols.iter().filter(own).copied().collect(),
            at: file.at,
            written: Span::between(file.span(key).start(), file.span(node).end()),
            signature: if said.is_empty() {
                head(file, node)
            } else {
                said
            },
            documentation: doc_of(information),
            code: function.then(|| file.span(value)),
        }
    }

    /// The properties of the object `given`, in their order, with those of
    /// each object it spreads that is known, the last of a name alone.
    fn properties(&self, given: Given<'f, 'a>) -> Vec<Property<'f, 'a>> {
        let Given {
            file,
            object,
            trail,
        } = given;
        let mut found: Vec<Property<'f, 'a>> = Vec::new();
        for node in inside(object) {
            let named = match node.kind() {
                "spread_element" => {
                    let spread = inside(node).first().copied();
                    let spread = spread.map(|spread| self.objects(file, spread, &trail));
                    let spread = spread.into_iter().flatten();
                    spread.flat_map(|spread| self.properties(spread)).collect()
                }
                _ => Property::of(file, node, &trail)
                    .into_iter()
                    .collect::<Vec<_>>(),
            };
            for property in named {
                found.retain(|before| before.name != property.name);
                found.push(property);
            }
        }
        found
    }

    /// The objects `node` may be, as it is written, or as what it names is
    /// or what it calls answers, following none of `trail`.
    fn objects(&self, file: &'f File<'a>, node: Node<'f>, trail: &[Step]) -> Vec<Given<'f, 'a>> {
        let Some(left) = self.left.get().checked_sub(1) else {
            return Vec::new();
        };
        self.left.set(left);
        let node = bare(node);
        let follow = |to: Node<'f>| {
            let step = (file.at, node.id());
            let go = trail.len() < FOLLOWED && !trail.contains(&step);
            go.then(|| [trail, &[step]].concat())
                .map(|trail| (to, trail))
        };
        match node.kind() {
            "object" => vec![Given {
                file,
                object: node,
                trail: trail.to_vec(),
            }],
            "ternary_expression" | "binary_expression" => (either(file, node).into_iter())
                .flat_map(|node| self.objects(file, node, trail))
                .collect(),
            "await_expression" => (inside(node).into_iter())
                .flat_map(|node| self.objects(file, node, trail))
                .collect(),
            "call_expression" => {
                let called = node.child_by_field_name("function");
                let function = called.and_then(|called| self.function(file, called, FOLLOWED));
                function.map_or_else(Vec::new, |(home, function)| {
                    self.answers(home, function, trail)
                })
            }
            _ if is_name(node) => follow(node)
                .and_then(|(name, trail)| {
                    let (home, value) = self.value(file, name)?;
                    Some(self.objects(home, value, &trail))
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The objects the function `function` answers, following none of
    /// `trail`.
    fn answers(
        &self,
        file: &'f File<'a>,
        function: Node<'f>,
        trail: &[Step],
    ) -> Vec<Given<'f, 'a>> {
        let step = (file.at, function.id());
        if trail.len() >= FOLLOWED || trail.contains(&step) {
            return Vec::new();
        }
        let trail = [trail, &[step]].concat();
        let answered = answered(function).into_iter();
        answered
            .flat_map(|answered| self.objects(file, answered, &trail))
            .collect()
    }

    /// What the variable or the property `name` names is given.
    fn value(&self, file: &'f File<'a>, name: Node<'f>) -> Option<(&'f File<'a>, Node<'f>)> {
        let name = name.child_by_field_name("property").unwrap_or(name);
        let declared = self.files.declaration(file, name);
        let (home, of) = declared.or_else(|| self.files.property(file, name))?;
        match of.kind() {
            "variable_declarator" | "pair" => Some((home, of.child_by_field_name("value")?)),
            "shorthand_property_identifier" => Some((home, of)),
            _ => None,
        }
    }

    /// The function `node` is, or names, in at most `left` steps from one
    /// name to the next.
    fn function(
        &self,
        file: &'f File<'a>,
        node: Node<'f>,
        left: usize,
    ) -> Option<(&'f File<'a>, Node<'f>)> {
        let node = bare(node);
        if is_function(node) {
            return Some((file, node));
        }
        let left = left.checked_sub(1).filter(|_| is_name(node))?;
        if let Some((home, value)) = self.value(file, node) {
            return self.function(home, value, left);
        }
        let name = node.child_by_field_name("property").unwrap_or(node);
        let (home, declared) = self.files.declaration(file, name)?;
        let has_code = matches!(
            declared.kind(),
            "function_declaration" | "generator_function_declaration" | "method_definition"
        );
        has_code.then_some((home, declared))
    }
}

impl<'f, 'a> Property<'f, 'a> {
    /// `node`, right in an object of `file`, as a property, if its name is
    /// written.
    fn of(file: &'f File<'a>, node: Node<'f>, trail: &[Step]) -> Option<Self> {
        let key = match node.kind() {
            "pair" => node.child_by_field_name("key")?,
            "method_definition" => node.child_by_field_name("name")?,
            "shorthand_property_identifier" => node,
            _ => return None,
        };
        let name = file.text_of(key).trim_matches(['"', '\'']);
        (key.kind() != "computed_property_name").then(|| Self {
            file,
            node,
            key,
            name: name.to_owned(),
            trail: trail.to_vec(),
        })
    }

    /// What it is: what it is given, or, of a method or a name alone, it.
    fn value(&self) -> Node<'f> {
        let value = self.node.child_by_field_name("value");
        value.map_or(self.node, bare)
    }
}

/// Whether `node` is a name, or a member of what one names.
fn is_name(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "identifier" | "shorthand_property_identifier" | "member_expression"
    )
}

/// Whether `declared`, a variable, is a constant right in its module.
fn is_constant_of_module(declared: Node<'_>) -> bool {
    let constants = declared.parent();
    let kind = constants.and_then(|constants| constants.child_by_field_name("kind"));
    let around = constants.and_then(|constants| constants.parent());
    kind.is_some_and(|kind| kind.kind() == "const")
        && around.is_some_and(|around| matches!(around.kind(), "program" | "export_statement"))
}

/// Whether the method `method` is read or written as a field.
fn is_accessor(method: Node<'_>) -> bool {
    let mut cursor = method.walk();
    let mut words = method.children(&mut cursor);
    words.any(|word| matches!(word.kind(), "get" | "set"))
}

/// The call whose answer the call `node` is made on, as `create(..)` of
/// `create(..)({..})` and of `create(..).with({..})`.
fn made_on(node: Node<'_>) -> Option<Node<'_>> {
    let called = node.child_by_field_name("function");
    let called = bare(called.or_else(|| node.child_by_field_name("constructor"))?);
    let of = called.child_by_field_name("object").map_or(called, bare);
    matches!(of.kind(), "call_expression" | "new_expression").then_some(of)
}

/// The two that `node`, a choice between them, may be: none where it is no
/// choice, as a sum.
fn either<'t>(file: &File<'_>, node: Node<'t>) -> Vec<Node<'t>> {
    let fields = if node.kind() == "ternary_expression" {
        ["consequence", "alternative"]
    } else {
        ["left", "right"]
    };
    let operator = node.child_by_field_name("operator");
    let is_choice =
        operator.is_none_or(|operator| matches!(file.text_of(operator), "??" | "||" | "&&"));
    let two = fields.iter().filter(|_| is_choice);
    two.filter_map(|field| node.child_by_field_name(field))
        .collect()
}

/// The objects written in what the call `value` is given, and what the calls
/// its answer is made on are, in the order they are written in; or `value`,
/// where it is one.
fn given_objects(value: Node<'_>) -> Vec<Node<'_>> {
    let value = bare(value);
    if value.kind() == "object" {
        return vec![value];
    }
    let mut objects = made_on(value).map_or_else(Vec::new, given_objects);
    let given = value.child_by_field_name("arguments").map(inside);
    objects.extend(given.into_iter().flatten().flat_map(given_objects));
    objects
}

/// What the function `function` itself answers, and none of those inside
/// it: what it is, or what each of its `return`s has.
fn answered(function: Node<'_>) -> Vec<Node<'_>> {
    let Some(body) = function.child_by_field_name("body") else {
        return Vec::new();
    };
    if body.kind() != "statement_block" {
        return vec![body];
    }
    let mut answered = Vec::new();
    let mut next = vec![body];
    while let Some(node) = next.pop() {
        if node.kind() == "return_statement" {
            answered.extend(inside(node).first());
            continue;
        }
        let is_statement = |node: &Node<'_>| {
            let kind = node.kind();
            kind.ends_with("_statement")
                || kind.ends_with("_clause")
                || matches!(
                    kind,
                    "statement_block" | "switch_body" | "switch_case" | "switch_default"
                )
        };
        next.extend(inside(node).into_iter().rev().filter(is_statement));
    }
    answered
}

/// `value` as a card shows it, in short: a call by what it is of and the
/// names of what it is given, and an object by the names it has.
pub(super) fn shown(file: &File<'_>, value: Node<'_>) -> String {
    let mut shown = brief(file, value);
    if let Some((end, _)) = shown.char_indices().nth(LONGEST) {
        shown.truncate(end);
    }
    shown
}

fn brief(file: &File<'_>, node: Node<'_>) -> String {
    /// The most letters of a text or a name that is shown as it is.
    const SHORT: usize = 60;
    let node = bare(node);
    let field = |field| node.child_by_field_name(field);
    match node.kind() {
        "object" => {
            let names = inside(node).into_iter().map(|node| {
                let property = Property::of(file, node, &[]);
                property.map_or_else(|| "...".to_owned(), |property| property.name)
            });
            let names: Vec<String> = names.collect();
            if names.is_empty() {
                "{}".to_owned()
            } else {
                format!("{{ {} }}", names.join(", "))
            }
        }
        "call_expression" | "new_expression" => {
            let new = if node.kind() == "new_expression" {
                "new "
            } else {
                ""
            };
            let called = field("function").or_else(|| field("constructor"));
            let called = called.map_or_else(String::new, |called| brief(file, called));
            let given = field("arguments").map_or_else(Vec::new, inside).into_iter();
            let given: Vec<String> = given.map(|given| brief(file, given)).collect();
            format!("{new}{called}({})", given.join(", "))
        }
        "member_expression" => {
            let of = field("object").map_or_else(String::new, |of| brief(file, of));
            let name = field("property").map_or("", |name| file.text_of(name));
            format!("{of}.{name}")
        }
        "identifier" | "string" | "number" | "true" | "false" | "null" | "this"
            if node.byte_range().len() <= SHORT =>
        {
            file.text_of(node).to_owned()
        }
        _ => "...".to_owned(),
    }
}

/// The property `node` up to its code, or all of it: its signature, where
/// the index has none.
fn head(file: &File<'_>, node: Node<'_>) -> String {
    let value = node.child_by_field_name("value").map_or(node, bare);
    let end = value.child_by_field_name("body");
    let end = end.map_or(node.end_byte(), |body| body.start_byte());
    let words = file.text[node.start_byte()..end].split_whitespace();
    let words = words.collect::<Vec<_>>().join(" ");
    words.chars().take(LONGEST).collect()
}

/// Whether the type `said`, as TypeScript writes it, is a function's, as
/// `(id: number) => void`, or of one that may be left out, or has
/// properties, as `(() => void) | undefined` and `(() => void) & {..}`.
fn is_function_type(said: &str) -> bool {
    let said = said.trim_start();
    let said = if said.starts_with('<') {
        parted(said).map_or("", |(_, after)| after.trim_start())
    } else {
        said
    };
    let Some((within, after)) = said.starts_with('(').then(|| parted(said)).flatten() else {
        return false;
    };
    let after = after.trim_start();
    after.starts_with("=>")
        || ((after.is_empty() || after.starts_with(['|', '&'])) && is_function_type(within))
}

/// Whether the type `said`, that of no function, is one TypeScript has
/// itself, as `string` or `Item[]`, or writes out, as `{ id: number; }`: a
/// type with a name of its own may be a component's, as may one the index
/// does not know.
fn is_plain_type(said: &str) -> bool {
    let first = said.chars().next();
    let is_named = first.is_some_and(char::is_uppercase) && !said.ends_with("[]");
    let is_unknown = matches!(said, "" | "any" | "unknown");
    !is_named && !is_unknown && !said.starts_with("typeof ") && !said.starts_with("{ (")
}

/// What is within the brackets `said` starts with, and what is after them.
fn parted(said: &str) -> Option<(&str, &str)> {
    let mut depth = 0_usize;
    let mut before = ' ';
    for (at, letter) in said.char_indices() {
        match letter {
            '(' | '<' | '[' | '{' => depth += 1,
            // Not that of an arrow.
            '>' if before == '=' => {}
            ')' | '>' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some((&said[1..at], &said[at + 1..]));
                }
            }
            _ => {}
        }
        before = letter;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_is_a_functions_by_its_arrow() {
        for said in [
            "() => void",
            "(id: number) => { a: string; }",
            "<T extends (a: T) => void>(of: T) => T",
            "(() => void) | undefined",
            "((of: Props) => any) & { Root: any; }",
            "({ state, ...query }: Query & { state?: (\"a\" | \"b\")[]; }) => Promise<void>",
        ] {
            assert!(is_function_type(said), "{said}");
        }
        for said in [
            "any",
            "{ use: () => void; }",
            "(string | number)[]",
            "(\"a\" | \"b\") | undefined",
            "Dispatch<() => void>",
            "(unclosed",
        ] {
            assert!(!is_function_type(said), "{said}");
        }
    }

    #[test]
    fn a_type_with_a_name_of_its_own_may_be_a_components() {
        for said in [
            "string",
            "readonly [\"a\"]",
            "Item[]",
            "{ id: number; }",
            "\"a\"",
        ] {
            assert!(is_plain_type(said), "{said}");
        }
        for said in [
            "any",
            "",
            "MemoExoticComponent<Props>",
            "typeof Card",
            "{ (): void; }",
        ] {
            assert!(!is_plain_type(said), "{said}");
        }
    }
}
