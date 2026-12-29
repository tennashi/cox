//! What each driver sets working: of the whole map, what is reached
//! from a node that starts the project working, as a person who uses it
//! or a system that calls it (see [`Boxes`]' `top.drivers`).
//!
//! A driver's walk has two kinds of step. A line between boxes is
//! followed from the end that starts it: into a box, to the parts the
//! level inside draws it on to, or, when it draws it on to none, to all
//! of the box; out of a box, unless the level inside draws it on from its
//! parts, whose line it then is. The code is followed the way it goes,
//! each reference of the index once, outside tests: from a type to what
//! its functions call and name and to what its fields hold, and on
//! through the functions that are of no type, each on its own, so that
//! one helper called does not bring in its box's others, nor all they
//! name.
//!
//! The walk goes twice. First along the lines alone, from the driver,
//! through the people and systems around, and on from a box only once it
//! has come to all of it: that gives the types the driver comes in at,
//! its way in. Then with the code too, where a line that leaves a box
//! that owns code is followed once the code has come into the box, as
//! from one process to the next; a box of boxes' line is the part's that
//! the level inside draws it on from, and else is followed only where
//! the walk comes to all of the box. And where it comes to another
//! driver's way in, it shows that and goes no further from it: what
//! happens from there is the other's. So a type several drivers reach is
//! in each one's slice, and a driver's slice is not all of the map only
//! because the code is joined up somewhere.
//!
//! A box that several boxes hold is one box to the walk, with one code:
//! a type of it is reached or not, whichever holds it. What the walk
//! keeps apart is the holders it came into the box from: along a line a
//! holder's level draws to it, or from code that a box inside that
//! holder owns, or that the walk came to from there. A slice shows the
//! box under those holders alone, and only under them does the walk
//! follow the lines that leave the box in the levels they are drawn in.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use super::code::{Role, SymbolId};
use super::{Levels, Map, layout};
use crate::boxes::{self, Boxes, Opened, Sits};
use crate::generated::{By, Line};
use crate::scip::role;

/// What a driver sets working, before it is placed.
pub(super) struct Driven {
    pub driver: String,
    /// Every node its slice shows: what the walk came to, the boxes
    /// those are inside of, the center and the driver.
    pub shown: BTreeSet<String>,
    /// The holders the walk came from into each box that several boxes
    /// hold, by the box: the slice shows the box, and what is inside it,
    /// under those alone.
    pub came: BTreeMap<String, BTreeSet<String>>,
    /// The nodes the walk ended at, shown and not gone into.
    pub ends: BTreeSet<String>,
}

/// A line between boxes, as the walk follows it.
struct Wire<'m> {
    from: &'m str,
    to: &'m str,
    /// The level that draws it, if not the top.
    within: Option<Opened<'m>>,
    /// Where it leaves a box that several boxes hold, or a box inside
    /// one, in a level under one of the holders, that box and the
    /// holder: the walk follows it once it came into the box from there.
    under: Option<Held<'m>>,
}

/// A box that several boxes hold, and one that holds it.
type Held<'m> = (&'m str, &'m str);

/// What a walk comes to: a node of the map, as a type, a function, a box, or a
/// person or a system around; or a function that has no card of its own, as
/// one inside another, which the code calls on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum At<'m> {
    Node(&'m str),
    Function(SymbolId),
}

/// What the walks go over: the map's levels, its lines that are not the
/// code's, and the code between its types.
struct Ground<'m> {
    levels: &'m Levels,
    /// Where each node sits, a type too: in every level that places it.
    sits: Sits<'m>,
    outside: BTreeSet<&'m str>,
    wires: Vec<Wire<'m>>,
    /// The wires that leave each node, by their place among `wires`: not
    /// those the level inside the node draws on from its parts.
    leaving: HashMap<&'m str, Vec<usize>>,
    /// The wires each level draws.
    drawn: HashMap<Opened<'m>, Vec<usize>>,
    /// What the code of each card, of each function that has none, and of
    /// each box's modules themselves, calls, names and holds.
    code: HashMap<At<'m>, BTreeSet<At<'m>>>,
    /// The box that owns each function that has no card, and each box's.
    owner: HashMap<SymbolId, &'m str>,
    functions: HashMap<&'m str, Vec<SymbolId>>,
    /// The code that comes into a box that several boxes hold, from
    /// outside it: what names something of the box, and the box.
    into_held: Vec<(At<'m>, &'m str)>,
    /// The code that comes to what sits in no level, which tells of
    /// itself no holder it is under: what names it, and it.
    to_unplaced: Vec<(At<'m>, At<'m>)>,
}

impl<'m> Ground<'m> {
    fn new(map: &'m Map<'_, '_>, levels: &'m Levels, top: &'m [Line]) -> Self {
        let nodes = map.boxes.nodes.iter();
        let outside = nodes.filter(|(_, node)| node.outside);
        let outside = outside.map(|(id, _)| id.as_str()).collect();
        let mut ground = Ground {
            levels,
            sits: Sits::new(levels.placed(), map.sits.held().clone()),
            outside,
            wires: Vec::new(),
            leaving: HashMap::new(),
            drawn: HashMap::new(),
            code: HashMap::new(),
            owner: HashMap::new(),
            functions: HashMap::new(),
            into_held: Vec::new(),
            to_unplaced: Vec::new(),
        };
        // A line with an end at the level's own box is one the box kept
        // as it opened, which the level above has.
        let lines =
            top.iter()
                .map(|line| (None, line))
                .chain(levels.iter().flat_map(|(opened, level)| {
                    level.lines.iter().map(move |line| (Some(opened), line))
                }));
        for (within, line) in lines {
            let kept = |opened: Opened| line.from == opened.node || line.to == opened.node;
            if line.by == By::Code || within.is_some_and(kept) {
                continue;
            }
            if let Some(opened) = within {
                let drawn = ground.drawn.entry(opened).or_default();
                drawn.push(ground.wires.len());
            }
            let from = ground.sits.seen(&line.from, within);
            ground.wires.push(Wire {
                from: &line.from,
                to: &line.to,
                within,
                under: ground.sits.held_at(from),
            });
        }
        for (at, wire) in ground.wires.iter().enumerate() {
            let from = ground.sits.seen(wire.from, wire.within);
            let drawn_on = levels.get(from).is_some_and(|inside| {
                ground.drawn.get(&from).is_some_and(|inner| {
                    inner.iter().any(|&other| {
                        let other = &ground.wires[other];
                        inside.parts.contains_key(other.from) && ground.same_end(other.to, wire.to)
                    })
                })
            });
            if !drawn_on {
                ground.leaving.entry(wire.from).or_default().push(at);
            }
        }
        ground.read_code(map);
        ground.read_ways_into_held();
        ground
    }

    /// Reads, of the code, what the walk tells the holders of a box by:
    /// each reference that comes into a box that several boxes hold from
    /// outside it, and each to what sits in no level.
    fn read_ways_into_held(&mut self) {
        if self.sits.held().is_empty() {
            return;
        }
        for (&from, named) in &self.code {
            let from_held = self.node(from).and_then(|node| self.held(node));
            for &to in named {
                let Some(node) = self.node(to) else {
                    continue;
                };
                match self.held(node) {
                    Some(held) if from_held != Some(held) => self.into_held.push((from, held)),
                    None if self.sits.of(node).is_empty() => self.to_unplaced.push((from, to)),
                    _ => {}
                }
            }
        }
    }

    /// The box that several boxes hold which `node` is, or is inside of.
    fn held(&self, node: &'m str) -> Option<&'m str> {
        let around = self.sits.around(node);
        around.into_iter().find(|id| self.sits.held().contains(id))
    }

    /// `node`, and the boxes it is inside of where a walk `came`: a box
    /// that several boxes hold, and what is inside it, under the holders
    /// the walk came into it from.
    fn around(&self, node: &'m str, came: &BTreeSet<Held<'m>>) -> BTreeSet<&'m str> {
        let mut around = BTreeSet::new();
        let mut next = vec![node];
        while let Some(node) = next.pop() {
            if !around.insert(node) {
                continue;
            }
            for &within in self.sits.of(node) {
                let opened = self.sits.opens(node, within);
                let held = self.sits.held_at(opened);
                if held.is_none_or(|held| came.contains(&held)) {
                    next.push(within.node);
                }
            }
        }
        around
    }

    /// Reads the code between the cards of `map`, each reference once,
    /// outside tests and imports: from the card whose function or
    /// declaration names something, or the function without a card that
    /// does, or the box whose module calls it, to the card it names, or a member of, or the function
    /// without one that it calls.
    fn read_code(&mut self, map: &'m Map<'_, '_>) {
        let code = map.code;
        // What a symbol is to the walk.
        let node = |id: SymbolId| -> Option<At<'m>> {
            if let Some(card) = map.card_of(id) {
                return Some(At::Node(map.cards[card].id.as_str()));
            }
            (code.symbols[id].role == Some(Role::Function)).then_some(At::Function(id))
        };
        for (id, sym) in code.symbols.iter().enumerate() {
            if sym.own
                && sym.role == Some(Role::Function)
                && sym.definition.is_some()
                && map.key(id).is_none()
                && let Some((owner, _)) = map
                    .box_of_symbol(id)
                    .and_then(|owner| map.boxes.nodes.get_key_value(owner))
            {
                self.owner.insert(id, owner.as_str());
                self.functions.entry(owner.as_str()).or_default().push(id);
            }
        }
        for (document, doc) in code.documents.iter().enumerate() {
            for occurrence in &doc.occurrences {
                let Some(id) = occurrence.symbol else {
                    continue;
                };
                if occurrence.roles & role::DEFINITION != 0 || !code.symbols[id].own {
                    continue;
                }
                let line = occurrence.span.start_line;
                // What a module's own code calls, or hands on, as it is
                // loaded, is its box's.
                let module = || {
                    let calls = code.symbols[id].role == Some(Role::Function);
                    let owner = map.box_of_file(doc.path).filter(|_| calls)?;
                    let (owner, _) = map.boxes.nodes.get_key_value(owner)?;
                    Some(At::Node(owner.as_str()))
                };
                for function in code.owners(document, &occurrence.span) {
                    if code.is_test(document, function, Some(line))
                        || occurrence.roles & role::TEST != 0
                        || (function.is_none() && code.passes_on(document, occurrence))
                    {
                        continue;
                    }
                    let from = match (function, map.inner(&doc.types, line)) {
                        (Some(function), _) => node(function),
                        (None, Some(ty)) => map
                            .type_symbols
                            .get(&ty)
                            .map(|&ty| At::Node(map.cards[ty].id.as_str())),
                        (None, None) => module(),
                    };
                    if let Some((from, to)) = from.zip(node(id))
                        && from != to
                    {
                        self.code.entry(from).or_default().insert(to);
                    }
                }
            }
        }
    }

    /// The node of the map `at` is, or is a function of.
    fn node(&self, at: At<'m>) -> Option<&'m str> {
        match at {
            At::Node(id) => Some(id),
            At::Function(id) => self.owner.get(&id).copied(),
        }
    }

    /// Whether two ends of lines are of one: the same node, or one
    /// inside the other, as a level tells the end of a line it draws on
    /// by a box the level above shows.
    fn same_end(&self, a: &'m str, b: &'m str) -> bool {
        self.sits.around(a).contains(b) || self.sits.around(b).contains(a)
    }

    /// What `driver` reaches: along the lines alone, or the code too,
    /// going no further from those of `theirs` that are not its `own`.
    fn walk(
        &self,
        driver: &'m str,
        code: bool,
        theirs: &BTreeSet<At<'m>>,
        own: &BTreeSet<At<'m>>,
    ) -> Walk<'_, 'm> {
        let mut walk = Walk {
            ground: self,
            code,
            theirs: theirs.clone(),
            own: own.clone(),
            reached: BTreeSet::new(),
            ends: BTreeSet::new(),
            came: BTreeSet::new(),
            under: HashMap::new(),
            touched: BTreeSet::new(),
            followed: HashSet::new(),
            fired: VecDeque::new(),
            named: VecDeque::new(),
        };
        walk.reach(At::Node(driver));
        loop {
            if let Some(wire) = walk.fired.pop_front() {
                let wire = &self.wires[wire];
                walk.enter(wire.to, wire.from, wire.within);
            } else if let Some(from) = walk.named.pop_front() {
                for &to in self.code.get(&from).into_iter().flatten() {
                    walk.reach(to);
                }
            } else if !walk.come_on() {
                break;
            }
        }
        walk
    }
}

/// A driver's walk, as far as it has come.
struct Walk<'g, 'm> {
    ground: &'g Ground<'m>,
    /// Whether it follows the code.
    code: bool,
    /// The other drivers' ways in, which it goes no further from, and
    /// its own, which it does.
    theirs: BTreeSet<At<'m>>,
    own: BTreeSet<At<'m>>,
    /// What it came to and went on from.
    reached: BTreeSet<At<'m>>,
    /// What it came to and went no further from.
    ends: BTreeSet<At<'m>>,
    /// The boxes that several boxes hold which it came into, each with
    /// a holder it came into it from.
    came: BTreeSet<Held<'m>>,
    /// The boxes it was under as its code came to each thing that sits
    /// in no level.
    under: HashMap<At<'m>, BTreeSet<&'m str>>,
    /// The nodes whose lines it follows, and the wires it has.
    touched: BTreeSet<&'m str>,
    followed: HashSet<usize>,
    /// The wires to follow, and what to follow the code of.
    fired: VecDeque<usize>,
    named: VecDeque<At<'m>>,
}

impl<'m> Walk<'_, 'm> {
    /// Comes to `at`, and goes on from it: along the wires that leave
    /// its node and the boxes that is inside of, and along its code.
    fn reach(&mut self, at: At<'m>) {
        if self.reached.contains(&at) {
            return;
        }
        if self.theirs.contains(&at) && !self.own.contains(&at) {
            self.ends.insert(at);
            return;
        }
        self.ends.remove(&at);
        self.reached.insert(at);
        // The lines that leave what it came to: its own node's; and,
        // with the code, those of the box that owns the type or the
        // function, which the code has come into. A box of boxes' are
        // followed where the walk comes to the box itself, as to all of
        // it: from one part, only what the level inside draws on from it.
        let ground = self.ground;
        let nodes = match ground.node(at) {
            Some(node) if at == At::Node(node) => {
                let types = ground.sits.of(node).first().filter(|within| {
                    let level = ground.levels.get(**within);
                    self.code && level.is_some_and(|level| level.size.is_some())
                });
                let owner = types.map(|within| within.node);
                std::iter::once(node).chain(owner).collect()
            }
            Some(owner) if self.code => vec![owner],
            _ => Vec::new(),
        };
        for node in nodes {
            if self.touched.insert(node) {
                self.follow(node);
            }
        }
        if self.code {
            self.named.push_back(at);
        }
    }

    /// Has the wires that leave `node` followed, each once: one that
    /// leaves a box that several boxes hold in a level under a holder,
    /// only where the walk came into the box from that holder.
    fn follow(&mut self, node: &'m str) {
        let ground = self.ground;
        for &wire in ground.leaving.get(node).into_iter().flatten() {
            let came = |held| self.came.contains(&held);
            if ground.wires[wire].under.is_none_or(came) && self.followed.insert(wire) {
                self.fired.push_back(wire);
            }
        }
    }

    /// Goes on where nothing is left to follow: tells the holders its
    /// code came from into each box that several boxes hold, and has the
    /// wires followed that leave such a box under a holder it has come
    /// from since it touched them. Says whether there is more to follow.
    fn come_on(&mut self) -> bool {
        if self.code {
            self.come_by_code();
        }
        for node in self.touched.clone() {
            self.follow(node);
        }
        !self.fired.is_empty()
    }

    /// Tells, of the code it followed, the holders it came from into
    /// each box that several boxes hold: those it was under where the
    /// code that names something of the box is.
    fn come_by_code(&mut self) {
        let ground = self.ground;
        loop {
            let mut more = false;
            for &(from, to) in &ground.to_unplaced {
                if self.reached.contains(&from) {
                    let under = self.under(from);
                    let carried = self.under.entry(to).or_default();
                    let before = carried.len();
                    carried.extend(under);
                    more |= carried.len() > before;
                }
            }
            for &(from, held) in &ground.into_held {
                if self.reached.contains(&from) {
                    let under = self.under(from);
                    let holds = |holder: &&str| {
                        let mut sits = ground.sits.of(held).iter();
                        sits.any(|within| within.holder.is_none() && within.node == *holder)
                    };
                    for holder in under.into_iter().filter(holds) {
                        more |= self.came.insert((held, holder));
                    }
                }
            }
            if !more {
                break;
            }
        }
    }

    /// The boxes the walk is under at `at`: those its box is inside of;
    /// in a box that several boxes hold, the holders the walk came into
    /// it from; and of what sits in no level, those the walk was under
    /// where the code that led to it is.
    fn under(&self, at: At<'m>) -> BTreeSet<&'m str> {
        let ground = self.ground;
        let Some(node) = ground.node(at) else {
            return BTreeSet::new();
        };
        if let Some(held) = ground.held(node) {
            let came = self.came.iter().filter(|(into, _)| *into == held);
            came.map(|&(_, holder)| holder).collect()
        } else if ground.sits.of(node).is_empty() {
            self.under.get(&at).cloned().unwrap_or_default()
        } else {
            ground.sits.around(node)
        }
    }

    /// Comes into the level `opened`: where that is of a box that
    /// several boxes hold, or of a box inside one, from its holder
    /// there.
    fn come(&mut self, opened: Opened<'m>) {
        if let Some(held) = self.ground.sits.held_at(opened) {
            self.came.insert(held);
        }
    }

    /// Follows a wire that the level `within` draws, or the top, from
    /// `from` into `to`: to the parts the level inside `to` draws it on
    /// to, from `from` or a box it is inside of, or else to all of it.
    fn enter(&mut self, to: &'m str, from: &'m str, within: Option<Opened<'m>>) {
        let ground = self.ground;
        if ground.outside.contains(to) {
            self.reach(At::Node(to));
            return;
        }
        let opened = ground.sits.seen(to, within);
        self.come(opened);
        let above = ground.sits.around(from);
        let on: Vec<&Wire<'m>> = ground
            .levels
            .get(opened)
            .into_iter()
            .flat_map(|level| {
                ground
                    .drawn
                    .get(&opened)
                    .into_iter()
                    .flatten()
                    .map(|&wire| &ground.wires[wire])
                    .filter(|wire| above.contains(wire.from) && level.parts.contains_key(wire.to))
            })
            .collect();
        if on.is_empty() {
            self.all(to, opened);
        }
        for wire in on {
            self.enter(wire.to, from, Some(opened));
        }
    }

    /// Comes to all of the box `id`, whose level is `opened` where the
    /// walk comes to it: every card inside it, and every function without
    /// one that it owns.
    fn all(&mut self, id: &'m str, opened: Opened<'m>) {
        let ground = self.ground;
        self.come(opened);
        self.reach(At::Node(id));
        for &function in ground.functions.get(id).into_iter().flatten() {
            self.reach(At::Function(function));
        }
        let level = ground.levels.get(opened).into_iter();
        for part in level.flat_map(|level| level.parts.keys()) {
            self.all(part, ground.sits.opens(part, opened));
        }
    }
}

impl Map<'_, '_> {
    /// What each driver of the top sets working, in the top's order, on
    /// the map whose `levels` and `top` lines are drawn whole.
    pub(super) fn driven(&self, levels: &Levels, top: &[Line]) -> Vec<Driven> {
        let boxes = self.boxes;
        let drivers = &boxes.top.drivers;
        if drivers.is_empty() {
            return Vec::new();
        }
        let ground = Ground::new(self, levels, top);
        let none = BTreeSet::new();
        // Each driver's way in: the types and the functions that the lines
        // alone bring it to.
        let ways_in: Vec<BTreeSet<At>> = drivers
            .iter()
            .map(|driver| {
                let walk = ground.walk(driver, false, &none, &none);
                walk.reached
                    .into_iter()
                    .filter(|at| match at {
                        At::Node(id) => self.card_ids.contains_key(*id),
                        At::Function(_) => true,
                    })
                    .collect()
            })
            .collect();
        drivers
            .iter()
            .enumerate()
            .map(|(at, driver)| {
                let theirs: BTreeSet<At> = ways_in
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != at)
                    .flat_map(|(_, way_in)| way_in.iter().copied())
                    .collect();
                let walk = ground.walk(driver, true, &theirs, &ways_in[at]);
                let mut shown: BTreeSet<String> = [driver.clone(), boxes.top.center.clone()].into();
                // What the walk went on from, and the boxes that is in:
                // a box the walk is inside of is no end of it.
                let mut inside: BTreeSet<&str> = BTreeSet::new();
                for &at in &walk.reached {
                    if let Some(node) = ground.node(at) {
                        inside.extend(ground.around(node, &walk.came));
                    }
                }
                for &at in walk.reached.iter().chain(&walk.ends) {
                    if let Some(node) = ground.node(at) {
                        let around = ground.around(node, &walk.came);
                        shown.extend(around.into_iter().map(str::to_owned));
                    }
                }
                let mut came: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                for &(held, holder) in &walk.came {
                    let from = came.entry(held.to_owned()).or_default();
                    from.insert(holder.to_owned());
                }
                Driven {
                    driver: driver.clone(),
                    shown,
                    came,
                    ends: walk
                        .ends
                        .iter()
                        .filter_map(|at| match at {
                            At::Node(id) if !inside.contains(id) => Some((*id).to_owned()),
                            _ => None,
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

impl Driven {
    /// The boxes with what the driver does not reach left out: the top's
    /// nodes and each level's parts that it shows, each level's parts
    /// closed up over those left out, and the lines between what is
    /// left. A box that several boxes hold, and what is inside it, it
    /// shows in the levels under the holders the walk came into the box
    /// from, as `sits`, where the boxes of `all` sit, tells them. Every
    /// node stays, placed or not, as each owns its code whoever drives.
    pub(super) fn cut(&self, all: &Boxes, sits: &Sits<'_>) -> Boxes {
        let shown = |id: &String| self.shown.contains(id);
        let came = |opened: Opened<'_>| {
            let came = |(held, holder)| self.came.get(held)?.get(holder);
            sits.held_at(opened).is_none_or(|held| came(held).is_some())
        };
        let cut = |opened: Opened<'_>, level: &boxes::Level| {
            let here = |id: &String| shown(id) && came(sits.seen(id, Some(opened)));
            let open = self.shown.contains(opened.node) && came(opened);
            (open && level.parts.keys().any(here)).then(|| {
                let mut level = layout::closed_up(all, level, &here);
                level
                    .lines
                    .retain(|line| here(&line.from) && here(&line.to));
                level
            })
        };
        let top = &all.top;
        let levels = all.levels.iter().filter_map(|(node, level)| {
            let opened = Opened { node, holder: None };
            Some((node.clone(), cut(opened, level)?))
        });
        let shared = all.shared.iter().filter_map(|(node, under)| {
            let under: BTreeMap<String, boxes::Level> = (under.iter())
                .filter_map(|(holder, level)| {
                    let holder = Some(holder.as_str());
                    let level = cut(Opened { node, holder }, level)?;
                    Some((holder?.to_owned(), level))
                })
                .collect();
            (!under.is_empty()).then(|| (node.clone(), under))
        });
        let kept = |lines: &[boxes::Line]| -> Vec<boxes::Line> {
            lines
                .iter()
                .filter(|line| shown(&line.from) && shown(&line.to))
                .cloned()
                .collect()
        };
        Boxes {
            nodes: all.nodes.clone(),
            top: boxes::Top {
                center: top.center.clone(),
                drivers: std::iter::once(&self.driver)
                    .chain(
                        top.drivers
                            .iter()
                            .filter(|id| **id != self.driver && shown(id)),
                    )
                    .cloned()
                    .collect(),
                left: top.left.iter().filter(|id| shown(id)).cloned().collect(),
                right: top.right.iter().filter(|id| shown(id)).cloned().collect(),
                lines: kept(&top.lines),
            },
            levels: levels.collect(),
            shared: shared.collect(),
        }
    }
}
