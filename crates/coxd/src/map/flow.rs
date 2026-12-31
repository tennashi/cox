//! What a function of the map calls and which fields it writes, in the
//! order its code names them, and the same of what it calls, for a page
//! to draw as a sequence between the cards that stand for them.
//!
//! It is read from the names the index has in each function's code (see
//! [`cox_map::generated::Written`]), so that it needs no contract, and
//! tells what the code may do, not what a run did: each branch of it is
//! told, and a call through a trait or an interface leads to the trait's
//! function. A page is told a graph, each function once, and follows it
//! as far as its boxes are open: a call that comes back to a function it
//! is in is an edge like another here.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cox_map::generated::{Card, Function, Generated, Type};
use serde::Serialize;

use super::Told;
use super::code;

/// The most functions a page is told at once, the nearest first. One it
/// comes to that is not among them it asks for as it did for the first.
const FUNCTIONS_MOST: usize = 400;

/// What a page is told of what follows from a function, or from the code
/// at some places.
#[derive(Serialize)]
pub(super) struct Answer<'m> {
    /// The tag of the map the functions are of.
    tag: Option<&'m str>,
    /// What each that was asked for leads to, in the order asked.
    roots: Vec<Root<'m>>,
    /// The functions reached, by key.
    functions: BTreeMap<&'m str, Flow<'m>>,
}

/// What is at a key or a place that was asked for: neither a function nor
/// a card where the map has nothing there.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Root<'m> {
    asked: String,
    /// The function, by key.
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<&'m str>,
    /// The card it is on, or that the place declares.
    #[serde(skip_serializing_if = "Option::is_none")]
    node: Option<&'m str>,
}

/// A function, with the steps it takes itself.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Flow<'m> {
    node: &'m str,
    name: &'m str,
    file: &'m str,
    line: usize,
    /// The types of the map its signature takes, by id, in its order: what
    /// is handed to it, where another names one of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    takes: Vec<&'m str>,
    /// The types of the map its code names, by id, and the variants of
    /// those that are enums, by key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    names: Vec<&'m str>,
    steps: Vec<Step<'m>>,
}

/// A call, or a write of a field, by the member it names.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Step<'m> {
    key: &'m str,
    node: &'m str,
    name: &'m str,
    /// Its line as the index has it, from 1.
    line: u32,
    /// Its place among the names of the function's code, as the page is
    /// told each name there too (see [`code`]).
    nth: usize,
    /// Whether it writes a field, and calls nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    writes: bool,
}

/// What follows from each of `keys`, functions of the map `told` has, and
/// from the code at each of `places`, a file from the project's folder
/// and a line of it as it is on disk now, as `src/cart.ts:12`.
pub(super) fn of<'m>(told: &'m Told, keys: &[String], places: &[String]) -> Answer<'m> {
    let Some(map) = told.map.as_ref() else {
        return Answer {
            tag: None,
            roots: Vec::new(),
            functions: BTreeMap::new(),
        };
    };
    let by_key = keys.iter().map(|key| {
        let found = function(map, key);
        Root {
            asked: key.clone(),
            key: found.map(|(_, function)| function.key.as_str()),
            node: found.map(|(card, _)| card.id()),
        }
    });
    let mut back: BTreeMap<&str, Vec<code::Hunk>> = BTreeMap::new();
    let by_place = places.iter().map(|place| {
        let (key, node) = placed(place).map_or((None, None), |(file, line)| {
            let back = back.entry(file).or_insert_with(|| {
                let commit = told.commits.get(file);
                commit.map_or_else(Vec::new, |commit| code::back_to(&told.root, file, commit))
            });
            at(map, file, code::indexed(back, line))
        });
        Root {
            asked: place.clone(),
            key,
            node,
        }
    });
    let roots: Vec<Root<'m>> = by_key.chain(by_place).collect();
    let functions = reached(map, roots.iter().filter_map(|root| root.key));
    Answer {
        tag: told.tag.as_deref(),
        roots,
        functions,
    }
}

/// The functions that `from` lead to, themselves too, the nearest first
/// up to [`FUNCTIONS_MOST`].
fn reached<'m>(
    map: &'m Generated,
    from: impl Iterator<Item = &'m str>,
) -> BTreeMap<&'m str, Flow<'m>> {
    let mut queue: VecDeque<&str> = from.collect();
    let mut met: BTreeSet<&str> = queue.iter().copied().collect();
    let mut functions = BTreeMap::new();
    while let Some(key) = queue.pop_front() {
        if functions.len() == FUNCTIONS_MOST {
            break;
        }
        let Some((card, function)) = function(map, key) else {
            continue;
        };
        let steps = steps(map, function);
        let calls = steps.iter().filter(|step| !step.writes);
        queue.extend(calls.map(|step| step.key).filter(|key| met.insert(key)));
        functions.insert(
            function.key.as_str(),
            Flow {
                node: card.id(),
                name: &function.name,
                file: &function.file,
                line: function.line,
                takes: takes(map, card, function),
                names: names(map, card, function),
                steps,
            },
        );
    }
    functions
}

/// What `function` calls and writes itself, in the order of its code. A
/// field it only reads, and a type it names, are no step.
fn steps<'m>(map: &'m Generated, function: &'m Function) -> Vec<Step<'m>> {
    let names = function.code.iter().flat_map(|code| &code.names);
    let steps = names.enumerate().filter_map(|(nth, name)| {
        let (node, said) = if name.writes {
            let card = map.member_card(&name.key)?;
            let field = card.fields().iter().find(|field| field.key == *name.key)?;
            (card.id(), field.name.as_str())
        } else {
            let (card, called) = self::function(map, &name.key)?;
            (card.id(), called.name.as_str())
        };
        Some(Step {
            key: &name.key,
            node,
            name: said,
            line: name.line,
            nth,
            writes: name.writes,
        })
    });
    steps.collect()
}

/// The types of the map the code of `function` names but for its own, that
/// of `card`, each once.
fn types<'m>(
    map: &'m Generated,
    card: Card<'m>,
    function: &'m Function,
) -> impl Iterator<Item = (&'m str, &'m Type)> {
    let mut met = BTreeSet::new();
    let names = function.code.iter().flat_map(|code| &code.names);
    names.filter_map(move |name| {
        let ty = map.types.get(&*name.key).or_else(|| {
            let (of, _) = map.field(&name.key)?;
            map.types.get(of.id()).filter(|ty| ty.kind == "enum")
        })?;
        (ty.id != card.id() && met.insert(&*name.key)).then_some((&*name.key, ty))
    })
}

fn names<'m>(map: &'m Generated, card: Card<'m>, function: &'m Function) -> Vec<&'m str> {
    types(map, card, function).map(|(key, _)| key).collect()
}

/// Those of them that stand between the parentheses of its signature.
fn takes<'m>(map: &'m Generated, card: Card<'m>, function: &'m Function) -> Vec<&'m str> {
    let taken = parameters(&function.sig, &function.name);
    let words: Vec<&str> = taken
        .split(|at: char| !at.is_alphanumeric() && at != '_' && at != '$')
        .collect();
    let named = types(map, card, function).filter(|(key, ty)| *key == ty.id);
    let mut found: Vec<(usize, &str)> = named
        .filter_map(|(_, ty)| Some((words.iter().position(|word| *word == ty.name)?, &*ty.id)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, id)| id).collect()
}

/// `sig` past the angle brackets it starts with, if it does.
fn past_generics(sig: &str) -> &str {
    if !sig.starts_with('<') {
        return sig;
    }
    let mut deep = 0_usize;
    let mut before = ' ';
    for (at, one) in sig.char_indices() {
        match one {
            '<' => deep += 1,
            // An arrow closes nothing.
            '>' if !matches!(before, '-' | '=') => deep -= 1,
            _ => {}
        }
        if deep == 0 {
            return &sig[at + 1..];
        }
        before = one;
    }
    ""
}

/// What the signature `sig` has in the parentheses of its parameters, or
/// all after they open where it was cut: the first after the `name` and
/// what it is generic over, or, as of a constructor, which has another name
/// there, the first that say neither what kind it is nor who sees it.
fn parameters<'s>(sig: &'s str, name: &str) -> &'s str {
    let named = sig.match_indices(name).find_map(|(at, _)| {
        let apart = !sig[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let after = &sig[at + name.len()..];
        (apart && !name.is_empty()).then(|| past_generics(after).strip_prefix('('))?
    });
    let first = || {
        sig.match_indices('(').find_map(|(at, _)| {
            let before = &sig[..at];
            (!before.is_empty() && !before.ends_with("pub")).then_some(&sig[at + 1..])
        })
    };
    let Some(after) = named.or_else(first) else {
        return "";
    };
    let mut deep = 1_usize;
    let end = after.char_indices().find_map(|(at, one)| {
        match one {
            '(' => deep += 1,
            ')' => deep -= 1,
            _ => {}
        }
        (deep == 0).then_some(at)
    });
    end.map_or(after, |end| &after[..end])
}

/// The function keyed `key`, and the card it is on.
fn function<'m>(map: &'m Generated, key: &str) -> Option<(Card<'m>, &'m Function)> {
    let function = map.function(key)?;
    let card = map.card(key).or_else(|| map.member_card(key))?;
    Some((card, function))
}

/// The file and the line `place` is, as `src/cart.ts:12`.
fn placed(place: &str) -> Option<(&str, usize)> {
    let (file, line) = place.rsplit_once(':')?;
    Some((file, line.parse().ok()?))
}

/// The function whose code the line `line` of `file` is in, as the index
/// has them, the innermost, and its card; or else the card of the type
/// whose declaration it is in, up to its last field.
fn at<'m>(map: &'m Generated, file: &str, line: usize) -> (Option<&'m str>, Option<&'m str>) {
    let types = map.types.values().map(Card::Type);
    let cards = types.chain(map.functions.values().map(Card::Function));
    let functions = cards.flat_map(|card| card.functions().map(move |one| (card, one)));
    let around = functions.filter_map(|(card, function)| {
        let code = function.code.as_ref().filter(|_| function.file == file)?;
        let (from, to) = (lined(code.from), lined(code.to));
        (from <= line && line <= to).then_some((to - from, card, function))
    });
    if let Some((_, card, function)) =
        around.min_by_key(|(lines, _, one)| (*lines, one.key.as_str()))
    {
        return (Some(&function.key), Some(card.id()));
    }
    let declared = map.types.values().filter(|ty| {
        let last = ty.fields.iter().map(|field| field.line).max();
        ty.file == file && ty.line <= line && line <= last.unwrap_or(ty.line).max(ty.line)
    });
    let declared = declared.max_by_key(|ty| (ty.line, ty.id.as_str()));
    (None, declared.map(|ty| ty.id.as_str()))
}

fn lined(line: u32) -> usize {
    usize::try_from(line).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cox_map::generated::{Field, Name, Top, Written};

    use super::*;

    fn function_of(key: &str, sig: &str, names: &[&str]) -> Function {
        let name = |(line, key): (u32, &&str)| Name {
            line,
            from: 0,
            to: 1,
            key: Arc::from(*key),
            writes: false,
        };
        Function {
            key: key.to_owned(),
            name: key.rsplit("::").next().unwrap().to_owned(),
            implements: None,
            sig: sig.to_owned(),
            file: "src/shop.rs".to_owned(),
            line: 1,
            doc: String::new(),
            uses: Vec::new(),
            calls: Vec::new(),
            code: Some(Written {
                from: 1,
                to: 9,
                names: (1..).zip(names).map(name).collect(),
            }),
        }
    }

    fn type_of(id: &str, kind: &str, fields: &[&str], functions: Vec<Function>) -> (String, Type) {
        let field = |name: &&str| Field {
            key: format!("{id}.{name}"),
            name: (*name).to_owned(),
            sig: String::new(),
            file: None,
            line: 1,
            doc: String::new(),
            uses: Vec::new(),
            to: Vec::new(),
        };
        let ty = Type {
            id: id.to_owned(),
            name: id.rsplit('/').next().unwrap().to_owned(),
            module: "shop".to_owned(),
            owner: "shop".to_owned(),
            kind: kind.to_owned(),
            file: "src/shop.rs".to_owned(),
            line: 1,
            doc: String::new(),
            fields: fields.iter().map(field).collect(),
            functions,
            uses: Vec::new(),
            code: Vec::new(),
        };
        (id.to_owned(), ty)
    }

    /// A till that sends an order, and a worker that takes it.
    fn shop() -> Generated {
        let sends = function_of(
            "shop/Till::send",
            "fn send(&self, cart: Cart)",
            &[
                "shop/Cart",
                "shop/Order.Ship",
                "shop/Cart.items",
                "shop/Order.Ship",
                "shop/Till",
            ],
        );
        let takes = function_of(
            "shop/Worker::take",
            "pub(crate) fn take(&mut self, (to, order): (Desk, Order), then: impl Fn(Cart)) -> Receipt",
            &[
                "shop/Receipt",
                "shop/Cart",
                "shop/Order",
                "shop/Desk",
                "shop/Order.Drop",
            ],
        );
        let types = [
            type_of("shop/Cart", "struct", &["items"], Vec::new()),
            type_of("shop/Desk", "struct", &[], Vec::new()),
            type_of("shop/Order", "enum", &["Ship", "Drop"], Vec::new()),
            type_of("shop/Receipt", "struct", &[], Vec::new()),
            type_of("shop/Till", "struct", &[], vec![sends]),
            type_of("shop/Worker", "struct", &[], vec![takes]),
        ];
        Generated {
            says: String::new(),
            places: BTreeMap::new(),
            nodes: BTreeMap::new(),
            top: Top {
                center: "shop".to_owned(),
                drivers: Vec::new(),
                left: Vec::new(),
                rows: BTreeMap::new(),
                right: Vec::new(),
                lines: Vec::new(),
            },
            levels: BTreeMap::new(),
            shared: BTreeMap::new(),
            types: BTreeMap::from(types),
            functions: BTreeMap::new(),
            drift: Vec::new(),
            grain: Vec::new(),
            files: BTreeMap::new(),
            slices: Vec::new(),
            states: Vec::new(),
        }
    }

    #[test]
    fn a_function_tells_the_types_it_takes_and_what_its_code_names_of_types_and_variants() {
        let map = shop();
        let flows = reached(&map, ["shop/Till::send", "shop/Worker::take"].into_iter());
        let sends = &flows["shop/Till::send"];
        assert_eq!(sends.takes, ["shop/Cart"]);
        assert_eq!(
            sends.names,
            ["shop/Cart", "shop/Order.Ship"],
            "no field, nor its own type"
        );
        let takes = &flows["shop/Worker::take"];
        assert_eq!(
            takes.takes,
            ["shop/Desk", "shop/Order", "shop/Cart"],
            "in the order of the signature, and not what it answers"
        );
    }

    #[test]
    fn the_parameters_are_those_after_the_name_whatever_parentheses_come_before() {
        let taken = |sig: &'static str| parameters(sig, "take");
        assert_eq!(
            taken("fn take((a, b): (A, B), f: fn(C)) -> D"),
            "(a, b): (A, B), f: fn(C)"
        );
        assert_eq!(taken("pub(crate) fn take(a: A)"), "a: A");
        assert_eq!(taken("pub(in crate::intake) async fn take(a: A)"), "a: A");
        assert_eq!(taken("(method) Shop.take(a: A): void"), "a: A");
        assert_eq!(
            taken("fn take<F: Fn(A) -> Vec<B>>(f: F, c: C)"),
            "f: F, c: C"
        );
        assert_eq!(taken("fn mistake(b: B, take: fn(A))"), "b: B, take: fn(A)");
        assert_eq!(taken("fn take(a: A, b"), "a: A, b");
        assert_eq!(taken("const LIMIT: usize"), "");
        assert_eq!(
            parameters("constructor Shop(a: A)", "<constructor>"),
            "a: A"
        );
    }
}
