//! `show_map`: shows the human a map of the project on the stage, opens
//! it where the agent talks of, and tells the agent what is there, how
//! the indexes of the code stand, and the map's drift, what `ael check`
//! found of its specification and where the indexes show the code laid
//! out otherwise than that tells, for the agent to talk it through with
//! the human (see [`crate::map`]). Apart from the drift, it tells the
//! code's grain: where the specification shows the code as it is, and the
//! code itself mixes what is apart. It also tells the places the boxes run in, the
//! lines with an effect, and each state the boxes share with who writes
//! it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use cox_map::EVERYTHING;
use cox_map::generated::Effect;
use cox_map::generated::found::{Drift, DriftKind, Finding};
use cox_map::generated::{
    CallKind, Card, Field, Function, Generated, Level, Line, Slice, Top, Use, Writer,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

pub(super) mod draft;

use super::ask;
use crate::agent::mcp::{ChatRequest, ToolRequest};
use crate::chats::workflow;
use crate::map::{Changed, IndexState, Indexed, State, Told};

pub(super) const SHOW_MAP: &str = "show_map";

/// How the files of a C4 map are written, as the agent is told it when
/// it is to make one: `.ael/`, which `ael` reads, and `.cox/`, which
/// holds what Cox adds, by the schemas of the package `kcl/cox`.
pub(super) const C4_FORMAT: &str = include_str!("map/c4.md");

/// The prompt that has the agent make the C4 map of a repository with
/// the human, as the agent's client offers it, as a slash command; its
/// text is [`workflow::MAP_MAKE`], with `{around}` for its argument.
pub(super) const MAKE_MAP: &str = "make_map";
const TO_SETTLE: &str = "for us to settle together";

/// The prompt `make_map`, as `prompts/list` lists it.
pub(super) fn prompt() -> Value {
    json!({
        "name": MAKE_MAP,
        "title": "Make the C4 map of the repository",
        "description": "Has the agent survey the repository, settle with you the system, who \
            uses it and what is around it, write its containers in `.ael/` and `.cox/`, and \
            fix what the map finds wrong.",
        "arguments": [
            {
                "name": "around",
                "description": "Who uses the system and what is around it, as you know it \
                    already, as \"store staff, customers, the card network\"; settled with \
                    you when not given.",
            },
        ],
    })
}

/// The prompt `make_map`, as `prompts/get` answers it, with its
/// `arguments` filled in, and how the files of a C4 map are written
/// after it.
pub(super) fn make_map(arguments: &Value, cwd: &Path) -> Result<Value, String> {
    make_map_in(Some(crate::settings::workflow().as_path()), arguments, cwd)
}

/// As [`make_map`], with the human's workflow in `workflow`.
pub(super) fn make_map_in(
    workflow: Option<&Path>,
    arguments: &Value,
    cwd: &Path,
) -> Result<Value, String> {
    let around = super::argument(arguments, "around", TO_SETTLE)?;
    let text = workflow::MAP_MAKE.say_in(workflow, &[("around", around)]);
    let text = format!(
        "{}\n\n{}\n\n{}",
        text.trim_end(),
        C4_FORMAT.trim_end(),
        ael_told(cwd)
    );
    Ok(json!({
        "description": "Make the C4 map of the repository",
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text },
        }],
    }))
}

/// Where the AEL of the repository a chat in `cwd` works in is, or, of a
/// chat in a project's folder, of each of its repositories (see
/// [`crate::contracts::named::Project::ael_told`]). It is said after the texts that
/// tell how a specification is written, and never in them, so that it
/// holds under a text the human keeps in their place.
pub(super) fn ael_told(cwd: &Path) -> String {
    let repositories = crate::project::repositories::of(cwd);
    let of_a_project = repositories.iter().any(|(name, _)| name.is_some());
    let folder = if of_a_project {
        cwd
    } else {
        draft::repository(cwd).unwrap_or(cwd)
    };
    crate::contracts::named::Project::of(folder).ael_told()
}

/// How many places in the code something found is told with, at most.
const SITES: usize = 3;

/// How many items of drift and of the code's grain the agent is told
/// of, at most, in all, those on what the map shows first: the Map tab
/// lists all.
const DRIFT_TOLD: usize = 15;

/// How many of a card's fields, and of its functions, the agent is told
/// of, at most; and of a function's callers, and of what it calls.
const MEMBERS_TOLD: usize = 40;
const CALLERS_TOLD: usize = 20;
const CALLS_TOLD: usize = 30;

/// The tool that shows the map of the project, as the agent learns of it.
pub(super) fn tool() -> Value {
    json!(
    {
        "name": SHOW_MAP,
        "description": "Shows the human a map of the project on a tab of the stage beside \
            the conversation: its parts as boxes, from the few things it is among at the top, \
            through what is inside each, down to the types of the code each box owns, with \
            their fields and functions, and the functions of no type beside them, each HTTP route \
            registered with Hono by itself, as `GET /brands`, and each name a module binds to \
            what holds functions, with the members a function or such a name hands out, where each \
            is used and what each calls, and what changed since the last commit on the boxes it falls in. The map is the C4 map a \
            repository of the project declares: its components, interfaces and states in \
            `.ael/`, and what each is in C4's words in `.cox/` beside it; Cox reads the types \
            and functions from an index of the code of each commit. Use it to show the human where what you \
            talk of is in the project, before you talk it through or show the diff: open it \
            at the box, the type or the function you talk of. Answers what the map shows there, how the \
            indexes of the code stand, and the drift, where the specification and the code \
            disagree: what `ael check` found of the specification, and where the indexes show \
            the code laid out otherwise than it tells, as modules no box shows and \
            dependencies no line says, each by its id, to talk through with the human: to fix \
            the specification or change the code. Apart from the drift, it answers the code's \
            grain: where the specification shows the code as it is, and the code itself \
            mixes what is apart, as a level whose components hang together or one module of \
            several responsibilities, which is for the code to change first. Each box of a level is told with how many of each \
            are on it or inside it. It also answers the places the boxes run in, as processes and devices, \
            the lines that cannot be taken back, and each state the boxes share, with every \
            box that writes it and the drivers that reach it. A map whose top names drivers, \
            who starts the project working, is shown for one of them at a time, what that \
            driver sets working: name it as `driver`. When the project has no map, draft one \
            with the tool `draft_map`, which the human can start with the prompt of that \
            name, or write its specification with the human by the prompt `make_map`; shown \
            with none, or with one that does not read, the tool says how.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "map": {
                    "type": "string",
                    "description": "Which map to open, by its name: `ael`, after its \
                        repository's name and `/` when a repository of the project declares \
                        it, as `app/ael`; the project's first when not given.",
                },
                "driver": {
                    "type": "string",
                    "description": "Whose slice of the map to open, when the map's top names \
                        drivers, the people and systems that start the project working: a \
                        driver's id, as \"user\", for what that driver sets working alone, \
                        or \"*\" for all of the map, whoever starts it. When not given, the \
                        first driver's slice that shows what `at` names, or, with no `at`, \
                        the drivers alone, each with how much of the map it sets working.",
                },
                "at": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Where to open the map, by the ids the map gives its \
                        nodes: the boxes to open, from the top down, as [\"app\", \
                        \"server\"], and last, if you will, a type to choose, as \
                        \"app/server/Server\", or a function, of one, as \
                        \"app/server/Server::run\", or of none, by its module, as \
                        \"app/server::serve\", or a route, as \
                        \"app/server::GET /brands\", or a member of any of them, by the \
                        key the map gives it, as \"app/shop::useShop::orders.useAll\", \
                        whose detail the page shows. The last \
                        alone will do: the boxes above it open for it. A box that opens is \
                        opened, one that does not is chosen. The top when empty or not \
                        given.",
                },
            },
        },
    })
}

/// Asks coxd for the map of the project `arguments` name, or its first,
/// asks the chat's stage to show it where they say, and answers what is
/// there; or, when the project has no map, how to make one.
pub(super) async fn show_map(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let at: Vec<String> = match arguments.get("at") {
        None | Some(Value::Null) => Vec::new(),
        Some(at) => at
            .as_array()
            .ok_or("at is to be a list of ids, as strings")?
            .iter()
            .map(|id| {
                id.as_str()
                    .map(str::to_owned)
                    .ok_or("at is to be a list of ids, as strings")
            })
            .collect::<Result<_, _>>()?,
    };
    let text = |argument: &str, what: &str| match arguments.get(argument) {
        None | Some(Value::Null) => Ok(None),
        Some(given) => given
            .as_str()
            .map(|given| Some(given.to_owned()))
            .ok_or(format!("{argument} is to be {what}, as a string")),
    };
    let name = text("map", "a map's name")?;
    let driver = text("driver", "a driver's id")?;
    let (answer, drawn) = oneshot::channel();
    chats
        .send(ChatRequest::Map {
            folder: cwd.to_owned(),
            name: name.clone(),
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    let told = drawn
        .await
        .map_err(|_| "the chat closed before the map was drawn".to_owned())??;
    let (at, text) = told_at(&told, name.as_deref(), driver.as_deref(), &at, cwd)?;
    // The stage draws the project's maps, whatever folder the chat works
    // in: it knows the map by the name the project has it under, not by
    // the one the chat gave.
    let map = name.and(told.name.clone());
    ask(requests, ToolRequest::ShowMap { map, at })?;
    Ok(text)
}

/// What of a map is shown: all of it, or what one of its drivers sets
/// working, whose top and levels are its own.
#[derive(Clone, Copy)]
struct View<'m> {
    top: &'m Top,
    levels: &'m BTreeMap<String, Level>,
    /// The levels of each library and of each box inside one, by the
    /// box, then by the box that holds the library.
    shared: &'m BTreeMap<String, BTreeMap<String, Level>>,
    slice: Option<&'m Slice>,
}

impl<'m> View<'m> {
    fn whole(map: &'m Generated) -> Self {
        Self {
            top: &map.top,
            levels: &map.levels,
            shared: &map.shared,
            slice: None,
        }
    }

    fn of(slice: &'m Slice) -> Self {
        Self {
            top: &slice.top,
            levels: &slice.levels,
            shared: &slice.shared,
            slice: Some(slice),
        }
    }

    /// Each level it has, with the node that opens it and, of a level
    /// that is drawn once for each holder of a library, the holder.
    fn all(self) -> impl Iterator<Item = (&'m str, Option<&'m str>, &'m Level)> {
        let own = self.levels.iter();
        let own = own.map(|(opens, level)| (opens.as_str(), None, level));
        let shared = self.shared.iter().flat_map(|(opens, under)| {
            let under = under.iter();
            under.map(move |(holder, level)| (opens.as_str(), Some(holder.as_str()), level))
        });
        own.chain(shared)
    }

    /// Whether the node `id` opens on a level.
    fn opens(self, id: &str) -> bool {
        self.levels.contains_key(id) || self.shared.contains_key(id)
    }

    /// The level inside `opens`, as it is drawn on `way`, the nodes
    /// opened down to it: of a library, or of a box inside one, under the
    /// holder on the way, or else under its first.
    fn level(self, opens: &str, way: &[String]) -> Option<&'m Level> {
        if let Some(level) = self.levels.get(opens) {
            return Some(level);
        }
        let under = self.shared.get(opens)?;
        let on_the_way = way.iter().find_map(|on| under.get(on));
        on_the_way.or_else(|| under.values().next())
    }

    /// Whether it shows the node `id`: at its top, or in a level.
    fn shows(self, id: &str) -> bool {
        let top = self.top;
        top.center == id
            || top.left.iter().chain(&top.right).any(|at| at == id)
            || self.all().any(|(_, _, level)| level.parts.contains_key(id))
    }
}

/// What of `map` is shown for `driver`, with what the page is told to
/// draw it for, a driver's id or [`EVERYTHING`]: the driver's slice, or
/// all of the map; with no driver given, the first slice that shows what
/// `at` names, or all of it when none does. Nothing for a map with
/// drivers when neither is given: its drivers alone are shown.
fn viewed<'m>(
    map: &'m Generated,
    driver: Option<&str>,
    at: &[String],
) -> Result<Option<(View<'m>, Option<&'m str>)>, String> {
    let whole = View::whole(map);
    let of = View::of;
    let drivers = || {
        map.slices
            .iter()
            .map(|slice| format!("`{}`", slice.driver))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match driver {
        Some(_) if map.slices.is_empty() => Err(
            "the map's top names no drivers, so it is shown whole: leave `driver` out".to_owned(),
        ),
        Some(EVERYTHING) => Ok(Some((whole, Some(EVERYTHING)))),
        Some(driver) => match map.slices.iter().find(|slice| slice.driver == driver) {
            Some(slice) => Ok(Some((of(slice), Some(slice.driver.as_str())))),
            None => Err(format!(
                "the map has no driver `{driver}`; its drivers are: {}, and `{EVERYTHING}` \
                 is all of it",
                drivers()
            )),
        },
        None if map.slices.is_empty() => Ok(Some((whole, None))),
        None => {
            let Some(last) = at.last() else {
                return Ok(None);
            };
            let node = map.member_card(last).map_or(last.as_str(), Card::id);
            let shows = |slice: &&Slice| View::of(slice).shows(node);
            Ok(Some(match map.slices.iter().find(shows) {
                Some(slice) => (of(slice), Some(slice.driver.as_str())),
                None => (whole, Some(EVERYTHING)),
            }))
        }
    }
}

/// The drivers of `map`, as the agent is told them where none is chosen:
/// each with how much of the map it sets working.
fn drivers_told(map: &Generated) -> String {
    let mut text = String::from(
        "\nIts top names who starts the project working, and the map is shown for one of \
         them at a time, what that driver sets working. Show it again with `driver`:",
    );
    for slice in &map.slices {
        let name = map
            .nodes
            .get(&slice.driver)
            .map_or(slice.driver.as_str(), |node| node.name.as_str());
        let _ = write!(
            text,
            "\n`{}` {name}: {}, {}, {} of them its own",
            slice.driver,
            boxes(slice.boxes),
            code_told(map, slice),
            slice.own.len()
        );
    }
    let _ = write!(text, "\n`{EVERYTHING}`: all of the map, whoever starts it");
    text
}

/// How much of the code of `map` is in `slice`: of its types, and, where
/// it has any, of its functions of no type.
fn code_told(map: &Generated, slice: &Slice) -> String {
    let types = format!("{} of {}", slice.types, counted(map.types.len(), "type"));
    if map.functions.is_empty() {
        return types;
    }
    let functions = counted(map.functions.len(), "function");
    format!("{types} and {} of {functions} of no type", slice.functions)
}

/// Whose slice of `map` is shown, as the agent is told it: how much of
/// the map the driver sets working, and the map's other drivers.
fn slice_told(map: &Generated, slice: &Slice) -> String {
    format!(
        "\nIt is shown as `{}` sets it working: {}, {}, {} of them its own. The map's \
         other drivers: {}; `{EVERYTHING}` is all of it.",
        slice.driver,
        boxes(slice.boxes),
        code_told(map, slice),
        slice.own.len(),
        map.slices
            .iter()
            .filter(|other| other.driver != slice.driver)
            .map(|other| format!("`{}`", other.driver))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Where the map `told`, asked for as `name`, opens `at`, from the top
/// down, as `driver` sets it working, and what the agent is told of it
/// there; or why it cannot open there, as when it has no node `at`
/// names. What it opens at starts with whose slice it is, for a map
/// with drivers.
fn told_at(
    told: &Told,
    name: Option<&str>,
    driver: Option<&str>,
    at: &[String],
    cwd: &Path,
) -> Result<(Vec<String>, String), String> {
    let (Some(named), Some(file)) = (&told.name, &told.file) else {
        if let Some(name) = name
            && !told.maps.is_empty()
        {
            let names: Vec<&str> = told.maps.iter().map(|map| map.name.as_str()).collect();
            return Err(format!(
                "the project has no map `{name}`; it has: {}",
                names.join(", ")
            ));
        }
        return Ok((
            Vec::new(),
            format!(
                "The project has no map yet: the Map tab on the stage says so. A map is what \
                 a repository of the project declares in `.ael/` and `.cox/`. Draft one with \
                 the tool `draft_map`, which reads what the repository's files say is there \
                 and writes both itself, and show it again; the human can start that with the \
                 prompt `draft_map`, or have you write the specification with them by the \
                 prompt `make_map`. {}",
                ael_told(cwd)
            ),
        ));
    };
    let which = if told.maps.len() > 1 {
        format!("The map `{named}` of the project")
    } else {
        "The map of the project".to_owned()
    };
    let file = file.strip_prefix(&told.root).unwrap_or(file).display();
    let Some(map) = told.map.as_ref().filter(|_| told.state != State::Invalid) else {
        return Ok((
            Vec::new(),
            unread(&which, &file.to_string(), &told.problems, cwd),
        ));
    };
    let viewed = viewed(map, driver, at)?;
    let at = match viewed {
        Some((view, _)) => opened(map, view, at).map_err(|why| {
            if told.state == State::Ready {
                why
            } else {
                format!(
                    "{why}; not all the code is indexed yet, so its types and functions may be \
                     missing"
                )
            }
        })?,
        None => Vec::new(),
    };
    let mut text = format!(
        "{which} is on the stage, open at {}, for the human to see where things are.",
        where_(map, &at)
    );
    if !map.says.is_empty() {
        let _ = write!(text, "\nIt shows: {}", map.says);
    }
    let _ = write!(text, "{}", indexes(told));
    let shown = if let Some((view, _)) = viewed {
        if let Some(slice) = view.slice {
            let _ = write!(text, "{}", slice_told(map, slice));
        }
        let _ = write!(text, "\n{}", there(map, view, &told.changed, &at));
        shown(map, view, &at)
    } else {
        let _ = write!(text, "{}", drivers_told(map));
        map.top.left.iter().map(String::as_str).collect()
    };
    let _ = write!(
        text,
        "{}{}{}",
        places_told(map),
        effects_told(map),
        states_told(map)
    );
    let _ = write!(text, "{}", drift(map, &file.to_string(), &shown));
    let _ = write!(text, "{}", unused(&told.problems));
    let at: Vec<String> = viewed
        .and_then(|(_, driver)| driver)
        .map(str::to_owned)
        .into_iter()
        .chain(at)
        .collect();
    let others: Vec<_> = told
        .maps
        .iter()
        .filter(|other| other.name != *named)
        .collect();
    if !others.is_empty() {
        let _ = write!(text, "\nThe project's other maps, which `map` shows:");
        for other in others {
            let _ = write!(text, "\n`{}`", other.name);
            if !other.says.is_empty() {
                let _ = write!(text, ": {}", other.says);
            }
        }
    }
    Ok((at, text))
}

/// The ways down to the node `node` in `view`, each from the top: the
/// nodes that open, one inside the other, and then `node`. There is one,
/// but to a library and to what is inside it, which has one through each
/// box that holds the library, in the order of their ids. `under` is the
/// holder the way goes through, where what is below `node` on it says so,
/// and `below` what is below it.
fn ways(
    view: View<'_>,
    node: &str,
    under: Option<&str>,
    below: &mut Vec<String>,
) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    // A node inside itself, through whatever levels, is on no way twice.
    if !below.iter().any(|on| on == node) {
        below.push(node.to_owned());
        for (opens, holder, level) in view.all() {
            let through = match (holder, under) {
                _ if !level.parts.contains_key(node) => continue,
                (Some(holder), Some(under)) if holder != under => continue,
                (None, Some(under)) if opens != under => continue,
                (holder, _) => holder,
            };
            for mut way in ways(view, opens, through, below) {
                way.push(node.to_owned());
                found.push(way);
            }
        }
        below.pop();
    }
    if found.is_empty() {
        found.push(vec![node.to_owned()]);
    }
    found
}

/// The level `card` is shown in, by the node that opens it, as the page
/// shows it: the one inside the box that owns it, or of a box that does
/// not open, the one that box is in; none at the top.
fn level_of(view: View<'_>, card: Card<'_>) -> Option<String> {
    let owner = card.owner();
    if view.opens(owner) {
        return Some(owner.to_owned());
    }
    let mut way = ways(view, owner, None, &mut Vec::new()).swap_remove(0);
    way.pop();
    way.pop()
}

/// Where `at` opens `map`, as `view` shows it: the nodes from the top
/// down to the last it names, each opening the level the next is in, and
/// then the last; or why it does not, as when the map has no node of the
/// last, the view leaves it out, or the others are not on the way to it.
fn opened(map: &Generated, view: View<'_>, at: &[String]) -> Result<Vec<String>, String> {
    let Some(last) = at.last() else {
        return Ok(Vec::new());
    };
    let (node, member) = if map.nodes.contains_key(last) {
        (last.as_str(), None)
    } else if let Some(card) = map.member_card(last) {
        (card.id(), Some(last.clone()))
    } else {
        let boxes: Vec<&str> = map
            .nodes
            .iter()
            .filter(|(_, node)| !node.kind.is_code())
            .map(|(id, _)| id.as_str())
            .collect();
        return Err(format!(
            "the map has no node or function `{last}`; its boxes are: {}",
            boxes.join(", ")
        ));
    };
    if let Some(slice) = view.slice
        && !view.shows(node)
    {
        let others: Vec<String> = map
            .slices
            .iter()
            .filter(|other| {
                let mut levels = View::of(other).all();
                levels.any(|(_, _, level)| level.parts.contains_key(node))
            })
            .map(|other| format!("`{}`", other.driver))
            .collect();
        let elsewhere = if others.is_empty() {
            format!("no driver's slice has it: show it with the driver `{EVERYTHING}`")
        } else {
            format!("it is in what {} sets working", others.join(", "))
        };
        return Err(format!(
            "`{node}` is not in what `{}` sets working; {elsewhere}",
            slice.driver
        ));
    }
    let mut all = ways(view, node, None, &mut Vec::new());
    // What is in no level is on the way through the level it is shown in.
    if all[0].len() == 1
        && let Some(level) = map.card(node).and_then(|card| level_of(view, card))
    {
        all = ways(view, &level, None, &mut Vec::new());
        for way in &mut all {
            way.push(node.to_owned());
        }
    }
    // The ids given on the way are on it, in order: of the ways to what
    // several boxes hold, the first they are on.
    let given = &at[..at.len() - 1];
    let off = |way: &Vec<String>| {
        let mut rest = way.iter();
        given.iter().find(|id| !rest.any(|on| on == *id))
    };
    let Some(mut way) = all.iter().find(|way| off(way).is_none()).cloned() else {
        let told = |way: &Vec<String>| {
            let way: Vec<String> = way.iter().map(|on| format!("`{on}`")).collect();
            way.join(" › ")
        };
        let id = off(&all[0]).unwrap_or(last);
        let opens: Vec<String> = all.iter().map(told).collect();
        return Err(format!(
            "`{id}` is not on the way to `{last}`, which opens at {}",
            opens.join(", or at ")
        ));
    };
    way.extend(member);
    Ok(way)
}

/// The nodes the map shows where `at` opens it, in `view`: those of the
/// level it shows, and the one chosen.
fn shown<'a>(map: &'a Generated, view: View<'a>, at: &'a [String]) -> BTreeSet<&'a str> {
    let top = view.top;
    let Some(last) = at.last() else {
        return top
            .left
            .iter()
            .chain([&top.center])
            .chain(&top.right)
            .map(String::as_str)
            .collect();
    };
    let card = map.card(last).or_else(|| map.member_card(last));
    // The level it is in is on the way to it, which `at` is.
    let level = match card {
        Some(card) => level_of(view, card).and_then(|level| at.iter().find(|on| **on == level)),
        None if view.opens(last) => Some(last),
        None => at.len().checked_sub(2).map(|parent| &at[parent]),
    };
    let inside = level.and_then(|level| Some((level, view.level(level, at)?)));
    let mut shown: BTreeSet<&str> = match inside {
        Some((level, inside)) => inside
            .parts
            .keys()
            .map(String::as_str)
            .chain([level.as_str()])
            .collect(),
        None => [top.center.as_str()].into(),
    };
    shown.insert(last);
    shown.extend(card.map(Card::id));
    shown
}

/// Says in `told` how many of `all` were left out, past the first
/// `shown`, if any were.
fn and_more(told: &mut String, all: usize, shown: usize, what: &str) {
    if all > shown {
        let _ = write!(told, "\n- and {} more", counted(all - shown, what));
    }
}

/// The place `at` names, as the agent reads it.
fn where_(map: &Generated, at: &[String]) -> String {
    if at.is_empty() {
        return "its top".to_owned();
    }
    at.iter()
        .map(|id| match map.nodes.get(id) {
            Some(node) => format!("`{id}` {}", node.name),
            None => format!("`{id}`"),
        })
        .collect::<Vec<_>>()
        .join(" › ")
}

/// How the indexes the map is drawn from stand, a line for each that
/// is not ready.
fn indexes(told: &Told) -> String {
    let mut text = String::new();
    for indexed in &told.indexes {
        let Some(line) = index_line(indexed) else {
            continue;
        };
        let _ = write!(text, "\n{line}");
    }
    text
}

/// How `indexed` stands, as the agent is told, unless it is ready.
fn index_line(indexed: &Indexed) -> Option<String> {
    let code = match (&indexed.language, indexed.directory.as_str()) {
        (Some(language), "") => format!("The {language} code"),
        (Some(language), directory) => format!("The {language} code of {directory}"),
        (None, "") => "The code".to_owned(),
        (None, directory) => format!("The code of {directory}"),
    };
    let tool = indexed.indexer.as_deref().unwrap_or("its indexer");
    let commit = indexed.commit.as_deref().map_or("", short);
    let mut line = match &indexed.state {
        IndexState::Ready => return None,
        IndexState::Indexing { .. } => {
            let meanwhile = match &indexed.drawn {
                Some(drawn) => format!("the map is drawn from {} meanwhile", short(drawn)),
                None => "its boxes show no types or functions until it is done".to_owned(),
            };
            format!("{code} at {commit} is being indexed by {tool}: {meanwhile}.")
        }
        IndexState::Failed { reason } => format!(
            "{code} at {commit} could not be indexed by {tool}, which the Map tab tries \
             again: {reason}"
        ),
        IndexState::Missing { how } => format!("{code} is not in the map: {how}"),
        IndexState::Unknown { known } => format!(
            "{code} is not in the map: Cox indexes code of {} only.",
            known.join(", ")
        ),
        IndexState::Uncommitted { why } => format!("{code} is not in the map: {why}"),
    };
    if let Some(note) = &indexed.note {
        let _ = write!(line, " {note}");
    }
    Some(line)
}

/// `count` of `what`, as `1 type` or `3 types`.
fn counted(count: usize, what: &str) -> String {
    if count == 1 {
        format!("1 {what}")
    } else {
        format!("{count} {what}s")
    }
}

/// `count` boxes, as `1 box` or `3 boxes`.
fn boxes(count: usize) -> String {
    if count == 1 {
        "1 box".to_owned()
    } else {
        format!("{count} boxes")
    }
}

/// A commit, by the first characters of its name, as Git shortens it.
fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// The top of `map`, as `view` shows it and the agent is told it: its
/// nodes, then its lines.
fn top_told(map: &Generated, view: View<'_>, changed: &BTreeMap<String, Changed>) -> String {
    let top = view.top;
    let mut text = String::from("At the top:");
    for id in top.left.iter().chain([&top.center]).chain(&top.right) {
        text.push_str(&node_line(map, view, changed, id, &[]));
    }
    text.push_str(&lines_told(&top.lines));
    text
}

/// What the map shows at `at`, in `view`, node by node, with what
/// `changed` in each.
fn there(
    map: &Generated,
    view: View<'_>,
    changed: &BTreeMap<String, Changed>,
    at: &[String],
) -> String {
    let Some(last) = at.last() else {
        return top_told(map, view, changed);
    };
    let around = |card: Card| match level_of(view, card) {
        Some(level) => level_told(map, view, changed, &level, at),
        None => top_told(map, view, changed),
    };
    if let Some(card) = map.card(last) {
        return format!("{}\nChosen: {}", around(card), card_told(map, card));
    }
    if let Some(card) = map.member_card(last) {
        let mut text = format!("{}\nChosen: {}", around(card), card_told(map, card));
        if let Some(function) = card.functions().find(|function| function.key == *last) {
            let _ = write!(text, "\n{}", function_told(map, function));
        }
        if let Some(field) = card.fields().iter().find(|field| field.key == *last) {
            let _ = write!(text, "\n{}", field_told(card, field));
        }
        return text;
    }
    if view.opens(last) {
        return level_told(map, view, changed, last, at);
    }
    let parent = at.len().checked_sub(2).map(|parent| at[parent].as_str());
    let mut text = parent.map_or_else(
        || {
            let mut text = String::from("At the top:");
            text.push_str(&node_line(map, view, changed, &view.top.center, &[]));
            text
        },
        |parent| level_told(map, view, changed, parent, at),
    );
    let _ = write!(text, "\nChosen:{}", node_line(map, view, changed, last, at));
    text
}

/// The boxes of `map` that hold the node `id`, each in its own level, if
/// it is a library: a box several hold, or one whose own level is drawn
/// once for each.
fn holders<'m>(map: &'m Generated, id: &str) -> Vec<&'m str> {
    let levels = map.levels.iter();
    let holds = levels.filter(|(_, level)| level.parts.contains_key(id));
    let holders: Vec<&str> = holds.map(|(opens, _)| opens.as_str()).collect();
    if holders.len() > 1 || map.shared.contains_key(id) {
        holders
    } else {
        Vec::new()
    }
}

/// The level inside `opens`, as `view` shows it on `way`, the nodes
/// opened down to it, and the agent is told it: its nodes, then its
/// lines.
fn level_told(
    map: &Generated,
    view: View<'_>,
    changed: &BTreeMap<String, Changed>,
    opens: &str,
    way: &[String],
) -> String {
    let name = map
        .nodes
        .get(opens)
        .map_or(opens, |node| node.name.as_str());
    let mut text = format!("Inside `{opens}` {name}");
    // What is around a library's level is its holder's, so its lines
    // are told as they are drawn under one.
    let under = view.shared.get(opens);
    let under = under.and_then(|under| way.iter().find(|on| under.contains_key(*on)));
    let first = || view.shared.get(opens)?.keys().next();
    if let Some(holder) = under.or_else(first) {
        let _ = write!(text, ", as `{holder}` holds it");
    }
    text.push(':');
    let Some(level) = view.level(opens, way) else {
        return text;
    };
    let ends = |id: &String| view.slice.is_some_and(|slice| slice.ends.contains(id));
    let mut parts: Vec<(&String, &[i32; 2])> = level.parts.iter().collect();
    // As the page draws them, from the top left.
    parts.sort_by_key(|(_, [x, y])| (*y, *x));
    for (id, _) in parts {
        let Some(card) = map.card(id) else {
            text.push_str(&node_line(map, view, changed, id, way));
            continue;
        };
        text.push_str(&card_line(map, card));
        if ends(id) {
            text.push_str("; another driver starts here, and the slice goes no further");
        }
        text.push_str(&changed_told(changed.get(id.as_str())));
    }
    text.push_str(&lines_told(&level.lines));
    text
}

/// A type or a function of `map`, on a line of its own, as its card is
/// told.
fn card_line(map: &Generated, card: Card<'_>) -> String {
    let members = |fields: usize, functions: usize| {
        let fields = counted(fields, "field");
        format!("{fields}, {}", counted(functions, "function"))
    };
    let (mut line, doc) = match card {
        Card::Type(ty) => {
            let members = members(ty.fields.len(), ty.functions.len());
            let line = format!("\n`{}` {} {}: {members}", ty.id, ty.kind, ty.name);
            (line, &ty.doc)
        }
        Card::Function(free) => {
            let Function { key, name, doc, .. } = &free.function;
            let used = free.function.uses.iter().filter(|used| !used.test);
            let used = counted(used.count(), "place");
            let kind = map.function_kind(key);
            let mut line = format!("\n`{key}` {kind} {name}: used in {used}");
            let (fields, functions) = (free.fields.len(), free.functions.len());
            if fields + functions > 0 {
                let _ = write!(line, ", {}", members(fields, functions));
            }
            (line, doc)
        }
    };
    if !doc.is_empty() {
        let _ = write!(line, "; {doc}");
    }
    line
}

/// A node of `map`, on a line of its own, as `view` shows it on `way`,
/// the nodes opened down to where it is told, and the agent is told it.
fn node_line(
    map: &Generated,
    view: View<'_>,
    changed: &BTreeMap<String, Changed>,
    id: &str,
    way: &[String],
) -> String {
    let Some(node) = map.nodes.get(id) else {
        return format!("\n`{id}`: not in the map");
    };
    let mut line = format!("\n`{id}` {}", node.name);
    if let Some(code) = &node.code {
        let _ = write!(line, " ({code})");
    }
    let holders = holders(map, id);
    if !holders.is_empty() {
        let holders: Vec<String> = holders.iter().map(|at| format!("`{at}`")).collect();
        let _ = write!(
            line,
            "; a library, the same box in {}: put one of them before it in `at` to open it \
             there",
            holders.join(", ")
        );
    }
    if let Some(level) = view.level(id, way) {
        if level.size.is_some() {
            let parts = level.parts.keys();
            let types = parts.filter(|part| map.types.contains_key(*part)).count();
            let functions = level.parts.len() - types;
            let on: Vec<String> = [(types, "type"), (functions, "function")]
                .into_iter()
                .filter(|(count, _)| *count > 0)
                .map(|(count, what)| counted(count, what))
                .collect();
            let _ = write!(line, "; opens on its {}", on.join(" and "));
        } else {
            line.push_str("; opens");
        }
    }
    if view
        .slice
        .is_some_and(|slice| slice.ends.iter().any(|end| end == id))
    {
        line.push_str("; what the driver sets working ends here");
    }
    line.push_str(&changed_told(changed.get(id)));
    let within = within(map, id);
    let drift = on(&map.drift, &within);
    if drift > 0 {
        let _ = write!(line, "; drift: {drift}");
    }
    let grain = on(&map.grain, &within);
    if grain > 0 {
        let _ = write!(line, "; code grain: {grain}");
    }
    line
}

/// The node `id` of `map` and all inside it, down its levels: a box
/// that is closed tells what is found inside it, to be followed down.
fn within<'m>(map: &'m Generated, id: &'m str) -> BTreeSet<&'m str> {
    let mut within = BTreeSet::new();
    let mut open = vec![id];
    while let Some(id) = open.pop() {
        if !within.insert(id) {
            continue;
        }
        let shared = map.shared.get(id).into_iter().flat_map(BTreeMap::values);
        let levels = map.levels.get(id).into_iter().chain(shared);
        open.extend(levels.flat_map(|level| level.parts.keys().map(String::as_str)));
    }
    within
}

/// How many of `found` are on a node of `nodes`.
fn on<K>(found: &[Finding<K>], nodes: &BTreeSet<&str>) -> usize {
    let on = |found: &&Finding<K>| found.nodes.iter().any(|node| nodes.contains(node.as_str()));
    found.iter().filter(on).count()
}

/// What changed in a node, if anything did.
fn changed_told(changed: Option<&Changed>) -> String {
    changed.map_or_else(String::new, |changed| {
        format!(
            "; changed: +{} -{} in {}",
            changed.added,
            changed.removed,
            counted(changed.files, "file")
        )
    })
}

/// `lines`, as the agent is told them.
fn lines_told(lines: &[Line]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let told: Vec<String> = lines
        .iter()
        .map(|line| {
            let arrow = if line.both { "↔" } else { "→" };
            let weak = if line.weak { ", weak" } else { "" };
            let effect = line
                .effect
                .map_or_else(String::new, |effect| format!(", {}", effect_word(effect)));
            format!("`{}` {arrow} `{}`{weak}{effect}", line.from, line.to)
        })
        .collect();
    format!("\nLines: {}", told.join(", "))
}

/// An effect, in a word.
fn effect_word(effect: Effect) -> &'static str {
    match effect {
        Effect::Irreversible => "irreversible",
    }
}

/// A node of `map`, by its id and its name.
fn named(map: &Generated, id: &str) -> String {
    match map.nodes.get(id) {
        Some(node) => format!("`{id}` {}", node.name),
        None => format!("`{id}`"),
    }
}

/// The places of `map`, where its boxes run, as the agent is told them:
/// each with the nodes in it that are not inside another node in it.
fn places_told(map: &Generated) -> String {
    if map.places.is_empty() {
        return String::new();
    }
    let mut inside: BTreeMap<&str, &str> = BTreeMap::new();
    for (opens, level) in &map.levels {
        for part in level.parts.keys() {
            inside.entry(part.as_str()).or_insert(opens.as_str());
        }
    }
    let place = |id: &str| map.nodes.get(id).and_then(|node| node.place.as_deref());
    let mut text = String::from(
        "\nPlaces, where the boxes run, each a process, a device or a service that fails as \
         one, with the nodes in it, and all inside them:",
    );
    for (id, named) in &map.places {
        let nodes: Vec<String> = map
            .nodes
            .iter()
            .filter(|(node, drawn)| {
                !drawn.kind.is_code()
                    && drawn.place.as_deref() == Some(id.as_str())
                    && inside
                        .get(node.as_str())
                        .is_none_or(|around| place(around) != Some(id.as_str()))
            })
            .map(|(node, _)| format!("`{node}`"))
            .collect();
        let _ = write!(
            text,
            "\n- `{id}` {}: {}",
            named.name,
            if nodes.is_empty() {
                "nothing".to_owned()
            } else {
                nodes.join(", ")
            }
        );
    }
    text
}

/// The lines of `map` with an effect, as the agent is told them: those
/// of the top and of the levels a person placed, each with the cards a
/// rule draws it on to.
fn effects_told(map: &Generated) -> String {
    // A library's level has the same lines under each box that holds
    // it, but for those to the holder's own boxes.
    let all = View::whole(map).all();
    let placed = all
        .filter(|(_, _, level)| level.area.is_some())
        .flat_map(|(opens, _, level)| level.lines.iter().map(move |line| (Some(opens), line)));
    let mut lines: Vec<(Option<&str>, &Line, Effect)> = Vec::new();
    for (opens, line) in map.top.lines.iter().map(|line| (None, line)).chain(placed) {
        let Some(effect) = line.effect else {
            continue;
        };
        // A line a box keeps as it opens is the level above's.
        let kept = opens.is_some_and(|opens| line.from == opens || line.to == opens);
        let told = |(at, other, _): &(Option<&str>, &Line, Effect)| {
            *at == opens && other.from == line.from && other.to == line.to
        };
        if !kept && !lines.iter().any(told) {
            lines.push((opens, line, effect));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut text = String::from(
        "\nLines with an effect, what is done once the line's `to` has taken what it carries: \
         `irreversible`, outside the project and not to be taken back:",
    );
    for (opens, line, effect) in lines {
        let within = opens.map_or_else(
            || "at the top".to_owned(),
            |opens| format!("inside `{opens}`"),
        );
        let _ = write!(
            text,
            "\n- `{}` → `{}`, {within}: {}",
            line.from,
            line.to,
            effect_word(effect)
        );
        let mut types: Vec<&str> = View::whole(map)
            .all()
            .filter(|(_, _, level)| level.size.is_some())
            .flat_map(|(_, _, level)| &level.lines)
            .filter(|on| on.effect == Some(effect))
            .filter_map(|on| {
                if on.to == line.to && map.card(&on.from).is_some() {
                    Some(on.from.as_str())
                } else if on.from == line.from && map.card(&on.to).is_some() {
                    Some(on.to.as_str())
                } else {
                    None
                }
            })
            .collect();
        types.sort_unstable();
        types.dedup();
        if !types.is_empty() {
            let shown: Vec<String> = types
                .iter()
                .take(SITES)
                .map(|id| format!("`{id}`"))
                .collect();
            let _ = write!(text, "; by {}", shown.join(", "));
            if types.len() > SITES {
                let _ = write!(text, " and {} more", types.len() - SITES);
            }
        }
    }
    text
}

/// The states of `map`, what its boxes share, as the agent is told
/// them: each with where it is kept, who its specification lists to
/// write it, and every box that does, with whether it is listed and the
/// drivers that reach it.
fn states_told(map: &Generated) -> String {
    if map.states.is_empty() {
        return String::new();
    }
    let mut text = String::from(
        "\nStates, what the boxes share and change, each with every box whose code writes \
         it: a place outside the state's own code that writes a field of its types, or calls \
         a function that changes it.",
    );
    for state in &map.states {
        let _ = write!(
            text,
            "\n- `{}` {}, kept in {}",
            state.id,
            state.name,
            named(map, &state.node)
        );
        if let Some(rule) = &state.rule {
            let _ = write!(text, " ({rule})");
        }
        let _ = write!(
            text,
            ": {}, changed by {}",
            counted(state.types.len(), "type"),
            counted(state.changing.len(), "function")
        );
        let allowed: Vec<String> = state
            .allowed
            .iter()
            .map(|allowed| match &allowed.rule {
                Some(rule) => format!("`{}` ({rule})", allowed.node),
                None => format!("`{}`", allowed.node),
            })
            .collect();
        let _ = write!(
            text,
            "; writers listed: {}",
            if allowed.is_empty() {
                "none".to_owned()
            } else {
                allowed.join(", ")
            }
        );
        if let Some(drivers) = &state.drivers {
            let drivers: Vec<String> = drivers.iter().map(|id| format!("`{id}`")).collect();
            let _ = write!(
                text,
                "; drivers listed: {}",
                if drivers.is_empty() {
                    "none".to_owned()
                } else {
                    drivers.join(", ")
                }
            );
        }
        let mut by_box: BTreeMap<&str, Vec<&Writer>> = BTreeMap::new();
        for writer in &state.writers {
            by_box
                .entry(writer.owner.as_deref().unwrap_or(&writer.node))
                .or_default()
                .push(writer);
        }
        if by_box.is_empty() {
            text.push_str("\n  - no code outside its own writes it");
        }
        for (owner, writers) in by_box {
            text.push_str(&writers_told(map, owner, &writers));
        }
    }
    text
}

/// The code of the box `owner`, or of the module no box owns, that
/// writes a state, as the agent is told it: its `writers`, node by
/// node.
fn writers_told(map: &Generated, owner: &str, writers: &[&Writer]) -> String {
    let places: usize = writers.iter().map(|writer| writer.sites.len()).sum();
    let unlisted: Vec<&&Writer> = writers.iter().filter(|writer| !writer.listed).collect();
    let listed = if unlisted.is_empty() {
        "listed".to_owned()
    } else if unlisted.len() == writers.len() {
        "not listed".to_owned()
    } else {
        let nodes: Vec<String> = unlisted
            .iter()
            .take(SITES)
            .map(|writer| format!("`{}`", writer.node))
            .collect();
        format!("listed, but for {}", nodes.join(", "))
    };
    let mut drivers: Vec<&str> = Vec::new();
    for driver in writers.iter().flat_map(|writer| &writer.drivers) {
        if !drivers.contains(&driver.as_str()) {
            drivers.push(driver);
        }
    }
    let mut text = format!(
        "\n  - {}: {} in {}, {listed}",
        if map.nodes.contains_key(owner) {
            named(map, owner)
        } else {
            format!("`{owner}`, which no box owns")
        },
        counted(places, "place"),
        counted(writers.len(), "node"),
    );
    if !map.slices.is_empty() {
        let drivers: Vec<String> = drivers.iter().map(|id| format!("`{id}`")).collect();
        let _ = write!(
            text,
            "; reached by {}",
            if drivers.is_empty() {
                "no driver".to_owned()
            } else {
                drivers.join(", ")
            }
        );
    }
    text
}

/// A card of `map`, as the agent is told it once chosen: a type, by what
/// it is and where, or a function (see [`function_told`]), and its
/// members.
fn card_told(map: &Generated, card: Card<'_>) -> String {
    match card {
        Card::Type(ty) => {
            let mut text = format!(
                "`{}` {} {}, at {}:{}",
                ty.id, ty.kind, ty.name, ty.file, ty.line
            );
            if !ty.doc.is_empty() {
                let _ = write!(text, ": {}", ty.doc);
            }
            text.push_str(&members_told(&ty.fields, &ty.functions));
            text
        }
        Card::Function(free) => {
            let mut text = function_told(map, &free.function);
            text.push_str(&members_told(&free.fields, &free.functions));
            text
        }
    }
}

/// The members of a card, each on a line of its own.
fn members_told(fields: &[Field], functions: &[Function]) -> String {
    let mut text = String::new();
    let used = |uses: &[Use]| uses.iter().filter(|used| !used.test).count();
    for field in fields.iter().take(MEMBERS_TOLD) {
        let writes = field
            .uses
            .iter()
            .filter(|used| used.writes && !used.test)
            .count();
        let _ = write!(
            text,
            "\n- field `{}`: {}; used in {}, written in {writes}",
            field.name,
            field
                .sig
                .strip_prefix(&format!("{}: ", field.name))
                .unwrap_or(&field.sig),
            counted(used(&field.uses), "place")
        );
    }
    and_more(&mut text, fields.len(), MEMBERS_TOLD, "field");
    for function in functions.iter().take(MEMBERS_TOLD) {
        let _ = write!(
            text,
            "\n- function `{}`: {}; called from {}, calls {}",
            function.name,
            function.sig,
            counted(used(&function.uses), "place"),
            function.calls.len()
        );
    }
    and_more(&mut text, functions.len(), MEMBERS_TOLD, "function");
    text
}

/// The field `field` of `card`, as the agent is told it once chosen: where
/// it is, and what uses it.
fn field_told(card: Card<'_>, field: &Field) -> String {
    let own = match card {
        Card::Type(ty) => &ty.file,
        Card::Function(free) => &free.function.file,
    };
    let mut text = format!(
        "The field `{}`: {}, at {}:{}",
        field.key,
        field.sig,
        field.file.as_ref().unwrap_or(own),
        field.line
    );
    if !field.doc.is_empty() {
        let _ = write!(text, "; {}", field.doc);
    }
    let _ = write!(text, "\nUsed from: {}", callers(&field.uses));
    text
}

/// A function, as the agent is told it once chosen: where it is called
/// from, what it calls, and the fields it uses.
fn function_told(map: &Generated, function: &Function) -> String {
    let mut text = format!(
        "The {} `{}`: {}, at {}:{}",
        map.function_kind(&function.key),
        function.key,
        function.sig,
        function.file,
        function.line
    );
    if !function.doc.is_empty() {
        let _ = write!(text, "; {}", function.doc);
    }
    let _ = write!(text, "\nCalled from: {}", callers(&function.uses));
    for (kind, said) in [
        (CallKind::Function, "Calls"),
        (CallKind::Field, "Uses fields"),
    ] {
        let all = function
            .calls
            .iter()
            .filter(|call| call.kind == kind)
            .count();
        let mut calls: Vec<String> = function
            .calls
            .iter()
            .filter(|call| call.kind == kind)
            .take(CALLS_TOLD)
            .map(|call| {
                let on = call
                    .node
                    .as_ref()
                    .filter(|node| map.card(node).is_none())
                    .map_or_else(String::new, |node| format!(" in `{node}`"));
                let writes = if call.writes { ", writes" } else { "" };
                format!("{}{on}{writes}", call.name)
            })
            .collect();
        if all > calls.len() {
            calls.push(format!("and {} more", all - calls.len()));
        }
        let _ = write!(
            text,
            "\n{said}: {}",
            if calls.is_empty() {
                "none".to_owned()
            } else {
                calls.join(", ")
            }
        );
    }
    text
}

/// Where `uses` call a function from, outside tests, a function once
/// with how often it calls, and how many places in tests do.
fn callers(uses: &[Use]) -> String {
    let mut by: Vec<(String, &Use, usize)> = Vec::new();
    for used in uses.iter().filter(|used| !used.test) {
        let key = used
            .function
            .clone()
            .unwrap_or_else(|| format!("{}|{}", used.module, used.within));
        match by.iter_mut().find(|(known, _, _)| *known == key) {
            Some((_, _, count)) => *count += 1,
            None => by.push((key, used, 1)),
        }
    }
    let tests = uses.iter().filter(|used| used.test).count();
    let mut told: Vec<String> = by
        .iter()
        .take(CALLERS_TOLD)
        .map(|(_, used, count)| {
            let times = if *count > 1 {
                format!(" ({count} times)")
            } else {
                String::new()
            };
            format!("{} at {}:{}{times}", used.within, used.file, used.line)
        })
        .collect();
    if by.len() > told.len() {
        told.push(format!(
            "and {} more",
            counted(by.len() - told.len(), "function")
        ));
    }
    match (told.is_empty(), tests) {
        (true, 0) => "nowhere".to_owned(),
        (true, _) => format!("tests alone, in {}", counted(tests, "place")),
        (false, 0) => told.join(", "),
        (false, _) => format!(
            "{}; and {} in tests",
            told.join(", "),
            counted(tests, "place")
        ),
    }
}

/// What an agent of a chat in `cwd` is told of the map `which` names,
/// whose specification `file` does not read for `problems`.
fn unread(which: &str, file: &str, problems: &[String], cwd: &Path) -> String {
    format!(
        "{which} is on the stage, but the specification it is drawn from, {file}, does not \
         read, as the Map tab says too:\n{}\nFix it, and show it again. {DECLARED} {}",
        problems.join("\n"),
        ael_told(cwd)
    )
}

/// What Cox left out of a map it drew all the same, as the agent is told
/// it: what `.cox/` says of an entity `.ael/` has none of, or says twice,
/// and the types of its code, when they could not be put on it.
fn unused(problems: &[String]) -> String {
    if problems.is_empty() {
        return String::new();
    }
    let mut text = format!(
        "\nWhat Cox left out of the map, {}: fix each where it is said, and show the map again.",
        problems.len()
    );
    for problem in problems.iter().take(DRIFT_TOLD) {
        let _ = write!(text, "\n- {problem}");
    }
    and_more(&mut text, problems.len(), DRIFT_TOLD, "problem");
    text
}

/// What an agent is told a map is drawn from.
const DECLARED: &str = "The map is drawn from the repository's AEL specification: its \
     components, interfaces and states, as `ael` reads them, and beside them the `cox.C4Role` \
     and `cox.BoundaryProfile` objects in `.cox/`, a KCL package beside `.ael/` whose schemas \
     are those of the package `cox` it depends on (`kcl/cox` of github.com/tennashi/cox). A \
     repository without `.cox/kcl.mod` has them in `.ael/cox/`, by the schemas in \
     `.ael/ext/cox.k`.";

/// The drift of `map`, whose specification is `file`, and the grain of
/// its code, as the agent is told them to talk through with the human,
/// each in a paragraph of its own: what `ael check` found, then the
/// drift the indexes show, then the code's grain (see
/// [`crate::map::ael::structure`]), how many of each kind; of each,
/// that on the nodes `shown` first, as many as [`DRIFT_TOLD`] in all.
fn drift(map: &Generated, file: &str, shown: &BTreeSet<&str>) -> String {
    let (checked, laid): (Vec<&Drift>, Vec<&Drift>) =
        (map.drift.iter()).partition(|drift| drift.kind == DriftKind::Spec);
    let mut text = if checked.is_empty() {
        format!("\n`ael check` found nothing wrong with the specification, {file}.")
    } else {
        format!(
            "\nWhat `ael check` found of the specification, {file}, {}: talk each through \
             with the human, then fix the specification or change the code.",
            checked.len()
        )
    };
    let mut left = DRIFT_TOLD;
    text.push_str(&items(checked, shown, &mut left));
    if !laid.is_empty() {
        let _ = write!(
            text,
            "\nDrift, where the indexes show `.ael/` and the code disagree, {}: {}. None of it \
             fails a check: talk each through with the human, then say it in the \
             specification or move the code.",
            laid.len(),
            kinds(&laid)
        );
    }
    text.push_str(&items(laid, shown, &mut left));
    let grain: Vec<_> = map.grain.iter().collect();
    if !grain.is_empty() {
        let _ = write!(
            text,
            "\nCode grain, {}: {}. This is no drift: `.ael/` shows the code as it is, and the \
             code itself mixes what is apart there. Change the code, then the specification with \
             it, if the human wants it finer.",
            grain.len(),
            kinds(&grain)
        );
    }
    text.push_str(&items(grain, shown, &mut left));
    let more = map.drift.len() + map.grain.len() - (DRIFT_TOLD - left);
    if more > 0 {
        let _ = write!(
            text,
            "\n- and {more} more, in the Map tab's Drift and Grain lists, as the next \
             show_map at the boxes they are on tells"
        );
    }
    text
}

/// How many of `found` there are of each kind, as their ids start, in
/// the order they are found in.
fn kinds<K>(found: &[&Finding<K>]) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for found in found {
        let kind = found.id.split(':').next().unwrap_or_default();
        match kinds.iter_mut().find(|(seen, _)| *seen == kind) {
            Some((_, count)) => *count += 1,
            None => kinds.push((kind, 1)),
        }
    }
    let kinds: Vec<String> = kinds
        .iter()
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect();
    kinds.join(", ")
}

/// The first of `found`, those on the nodes `shown` first, as many as
/// are `left` to tell, which it takes them from.
fn items<K>(mut found: Vec<&Finding<K>>, shown: &BTreeSet<&str>, left: &mut usize) -> String {
    found.sort_by_key(|found| !found.nodes.iter().any(|node| shown.contains(node.as_str())));
    let told = found.len().min(*left);
    *left -= told;
    found[..told].iter().map(|found| item(found)).collect()
}

/// Something found, as the agent is told it: with its first places, as
/// many as [`SITES`].
fn item<K>(found: &Finding<K>) -> String {
    let mut text = format!("\n- `{}`: {}", found.id, found.text);
    let sites: Vec<String> = found
        .at
        .iter()
        .take(SITES)
        .map(|site| {
            if site.within.is_empty() {
                format!("{}:{}", site.file, site.line)
            } else {
                format!("{}:{} in {}", site.file, site.line, site.within)
            }
        })
        .collect();
    if !sites.is_empty() {
        let _ = write!(text, "; at {}", sites.join(", "));
    }
    text
}

#[cfg(test)]
mod tests;
