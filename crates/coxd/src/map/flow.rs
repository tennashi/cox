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

use cox_map::generated::{Card, Function, Generated};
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
