//! Whether a box, or a level of boxes, is to be split: by what uses
//! what in it, and never by how much it holds.
//!
//! A box with none inside it is, when its types and functions are of
//! several responsibilities (see [`responsibilities`]). A schema of a
//! hundred types is of one. A level is, when its boxes are no peers but
//! hang together (see [`crowding`]). A catalog of a hundred boxes is
//! none.
//!
//! The numbers here say from when on there is enough to tell a structure
//! by. None is a limit of how large something may be: nothing is found
//! of what passes them alone.

use std::collections::{BTreeMap, BTreeSet};

use cox_map::generated::found::Crowding;
use cox_map::generated::{Card, Generated, ROUTE, Use};

use super::graph::{Graph, Groups};

/// How many cards make a responsibility, at least, rather than a helper
/// or two.
pub(super) const CARDS_LEAST: usize = 5;

/// The same of a hundred cards of the box: what is a smaller share of it
/// is beside what the box is for.
const SHARE_LEAST: usize = 15;

/// How many boxes a level has, at least, before what is between them is
/// more than is followed at a look.
const LEVEL_LEAST: usize = 10;

/// How many boxes of a level make a group, at least, that a box of its
/// own would be worth.
const GROUP_LEAST: usize = 3;

/// What one box has its types and functions for, as what uses what
/// tells it.
pub(super) struct Responsibility<'m> {
    /// Its types and functions, the one the most other boxes use first.
    pub(super) cards: Vec<Card<'m>>,
    /// The other boxes whose code uses it, those that use it alone
    /// first, then those that name it most.
    pub(super) callers: Vec<&'m str>,
    /// The other boxes its code uses, in the same order.
    pub(super) uses: Vec<&'m str>,
}

/// How often what is around the box names cards of it, or is named.
type Around<'m> = BTreeMap<&'m str, usize>;

/// What is around a card, or a group of them, in other boxes.
#[derive(Clone, Default)]
struct Reach<'m> {
    callers: Around<'m>,
    uses: Around<'m>,
    /// Whether one of them is a route, which is called from outside the
    /// code.
    route: bool,
}

impl Reach<'_> {
    /// Whether something outside the box starts at it.
    fn entered(&self) -> bool {
        self.route || !self.callers.is_empty()
    }

    /// Whether the two are for the same: half of the boxes that call the
    /// one with fewer call the other too. Of two of which one is called
    /// by no box, as routes, the boxes they use tell it.
    fn alike(&self, other: &Self) -> bool {
        let called = !self.callers.is_empty() && !other.callers.is_empty();
        let (one, other) = if called {
            (&self.callers, &other.callers)
        } else {
            (&self.uses, &other.uses)
        };
        let both = one.keys().filter(|id| other.contains_key(*id)).count();
        both > 0 && 2 * both >= one.len().min(other.len())
    }

    /// Whether the two, with a line between them, are of one
    /// responsibility, however few the lines: they are for the same, or
    /// one is entered by nothing outside the box, and is the other's
    /// helper.
    fn joins(&self, other: &Self) -> bool {
        self.alike(other) || !(self.entered() && other.entered())
    }

    fn absorb(&mut self, other: Self) {
        self.route |= other.route;
        for (all, more) in [
            (&mut self.callers, other.callers),
            (&mut self.uses, other.uses),
        ] {
            for (id, times) in more {
                *all.entry(id).or_default() += times;
            }
        }
    }
}

/// The boxes' types and functions, by the box that owns them, with what
/// uses what among them.
pub(super) struct Cards<'m> {
    map: &'m Generated,
    /// The cards of each box, in the order of their ids.
    owned: BTreeMap<&'m str, Vec<Card<'m>>>,
    /// The cards of the same box that use one, by the one used.
    lines: BTreeSet<(&'m str, &'m str)>,
    /// What is around each card in other boxes, by its id.
    reach: BTreeMap<&'m str, Reach<'m>>,
    /// The types, by their file and name, as a use in a declaration
    /// tells the one it is in.
    declared: BTreeMap<(&'m str, &'m str), Card<'m>>,
}

impl<'m> Cards<'m> {
    /// Those of `map`, tests apart. `part` answers the box of an id, by
    /// that id, if it is a component of the system.
    pub(super) fn of(map: &'m Generated, part: impl Fn(&str) -> Option<&'m str>) -> Self {
        let types = map.types.values().map(Card::Type);
        let cards = types.chain(map.functions.values().map(Card::Function));
        let mut all = Self {
            map,
            owned: BTreeMap::new(),
            lines: BTreeSet::new(),
            reach: BTreeMap::new(),
            declared: (map.types.values())
                .map(|ty| ((ty.file.as_str(), ty.name.as_str()), Card::Type(ty)))
                .collect(),
        };
        for card in cards {
            let owned = all.owned.entry(card.owner()).or_default();
            owned.push(card);
            let route = map.function_kind(card.id()) == ROUTE;
            all.reach.entry(card.id()).or_default().route = route;
            let own = match card {
                Card::Type(ty) => ty.uses.as_slice(),
                Card::Function(_) => &[],
            };
            let functions = card.functions().flat_map(|function| &function.uses);
            let fields = card.fields().iter().flat_map(|field| &field.uses);
            for used in own.iter().chain(functions).chain(fields) {
                if !used.test {
                    all.named(used, card, &part);
                }
            }
        }
        all
    }

    /// Has the code that names `card` at `by` use it: that of a card, by
    /// its node, or by its declaration, or else that of a box.
    fn named(&mut self, by: &'m Use, card: Card<'m>, part: &impl Fn(&str) -> Option<&'m str>) {
        let Some(node) = by.node.as_deref() else {
            return;
        };
        let declaring = || {
            let ty = by.within.split('.').next().filter(|_| by.declaration)?;
            self.declared.get(&(by.file.as_str(), ty)).copied()
        };
        let from = self.map.card(node).or_else(declaring);
        if let Some(from) = from.filter(|from| from.owner() == card.owner()) {
            self.lines.insert((from.id(), card.id()));
            return;
        }
        let Some(caller) = part(from.map_or(node, Card::owner)) else {
            return;
        };
        if caller == card.owner() {
            return;
        }
        let callers = &mut self.reach.entry(card.id()).or_default().callers;
        *callers.entry(caller).or_default() += 1;
        if let (Some(from), Some(to)) = (from, part(card.owner())) {
            let uses = &mut self.reach.entry(from.id()).or_default().uses;
            *uses.entry(to).or_default() += 1;
        }
    }

    /// The boxes that own some.
    pub(super) fn owners(&self) -> impl Iterator<Item = &'m str> + '_ {
        self.owned.keys().copied()
    }

    /// What the types and functions of the box `id` are for, where that
    /// is more than one thing, that of the most of them first: none of a
    /// box that is of one responsibility.
    ///
    /// They are grouped by what uses what (see [`Groups`]). Two groups
    /// are one while they are coupled, one is built on the other, both
    /// are for the same boxes, or one is the other's helper
    /// ([`Reach::joins`]). What is left is a
    /// responsibility when something outside the box starts at it, it
    /// does more than it holds, with more functions, those of its types
    /// too, than types, as a schema is what others speak in, and it is
    /// more than a helper ([`CARDS_LEAST`], [`SHARE_LEAST`]).
    pub(super) fn responsibilities(&self, id: &str) -> Vec<Responsibility<'m>> {
        let cards = self.owned.get(id).map_or(&[][..], Vec::as_slice);
        if cards.len() < 2 * CARDS_LEAST {
            return Vec::new();
        }
        let places: BTreeMap<&str, usize> = (cards.iter().enumerate())
            .map(|(at, card)| (card.id(), at))
            .collect();
        let place = |(from, to): &(&str, &str)| Some((*places.get(from)?, *places.get(to)?));
        let graph = Graph::new(cards.len(), self.lines.iter().filter_map(place));
        let mut reach: Vec<Reach<'m>> = (cards.iter())
            .map(|card| self.reach.get(card.id()).cloned().unwrap_or_default())
            .collect();
        let mut groups = Groups::of(&graph);
        for (at, members) in groups.members() {
            for other in members.iter().filter(|other| **other != at) {
                let other = std::mem::take(&mut reach[*other]);
                reach[at].absorb(other);
            }
        }
        loop {
            while let Some((one, other)) =
                groups.coupled(|one, other| reach[one].joins(&reach[other]))
            {
                groups.merge(one, other);
                let other = std::mem::take(&mut reach[other]);
                reach[one].absorb(other);
            }
            // Of those with no line between them, each with all that are
            // for the same.
            let places: Vec<usize> = groups.members().map(|(at, _)| at).collect();
            let mut gone = BTreeSet::new();
            for (at, one) in places.iter().enumerate() {
                for other in places.iter().skip(at + 1) {
                    if gone.contains(one) || gone.contains(other) {
                        continue;
                    }
                    if reach[*one].alike(&reach[*other]) {
                        groups.merge(*one, *other);
                        let absorbed = std::mem::take(&mut reach[*other]);
                        reach[*one].absorb(absorbed);
                        gone.insert(*other);
                    }
                }
            }
            if gone.is_empty() {
                break;
            }
        }
        let mut found: Vec<(Vec<usize>, &Reach<'m>)> = (groups.members())
            .map(|(at, members)| (members.to_vec(), &reach[at]))
            .filter(|(members, reach)| {
                let of = || members.iter().map(|at| cards[*at]);
                let types = of().filter(|card| matches!(card, Card::Type(_)));
                let functions = of().map(|card| card.functions().count()).sum::<usize>();
                members.len() >= CARDS_LEAST
                    && members.len() * 100 >= cards.len() * SHARE_LEAST
                    && reach.entered()
                    && functions > types.count()
            })
            .collect();
        if found.len() < 2 {
            return Vec::new();
        }
        found.sort_by_key(|(members, _)| std::cmp::Reverse(members.len()));
        let used = graph.used();
        let told = |(at, (members, reach)): (usize, &(Vec<usize>, &Reach<'m>))| {
            let others = || (found.iter().enumerate()).filter(move |(other, _)| *other != at);
            let mut members = members.clone();
            members.sort_by_key(|at| {
                let around = self.reach.get(cards[*at].id());
                let callers = around.map_or(0, |around| around.callers.len());
                (std::cmp::Reverse((callers, used[*at])), *at)
            });
            let first = |of: for<'r> fn(&'r Reach<'m>) -> &'r Around<'m>| {
                let mut ids: Vec<(&'m str, usize)> =
                    of(reach).iter().map(|(id, times)| (*id, *times)).collect();
                let shared = |id| others().any(|(_, (_, other))| of(other).contains_key(id));
                ids.sort_by_key(|(id, times)| (shared(*id), std::cmp::Reverse(*times), *id));
                ids.into_iter().map(|(id, _)| id).collect()
            };
            Responsibility {
                cards: members.into_iter().map(|at| cards[at]).collect(),
                callers: first(|reach| &reach.callers),
                uses: first(|reach| &reach.uses),
            }
        };
        found.iter().enumerate().map(told).collect()
    }
}

/// What makes the boxes `parts` of a level hang together, `lines` being
/// which of them uses which: none of a level of few boxes, or of peers,
/// however many.
///
/// - More than half of them are in one ring: none of those is read, or
///   changed, without the rest ([`Crowding::Ring`]).
/// - Beside the boxes that a third of the level uses, as what all of it
///   stands on, and those that use a third of it, as what puts it
///   together, there are more than two lines for each of the others
///   ([`Crowding::Lateral`]). Where that would leave out more than half
///   of the level, only what it stands on is left out: a box that puts
///   together what most of the level does is one of many.
/// - There are as many of those lines as boxes, and they gather two
///   thirds of the boxes in groups with little between them
///   ([`Crowding::Groups`]).
pub(crate) fn crowding<'p>(
    parts: &[&'p str],
    lines: impl IntoIterator<Item = (&'p str, &'p str)>,
) -> Vec<Crowding> {
    if parts.len() < LEVEL_LEAST {
        return Vec::new();
    }
    let place = |id: &str| parts.iter().position(|part| *part == id);
    let lines = lines.into_iter();
    let lines = lines.filter_map(|(from, to)| Some((place(from)?, place(to)?)));
    let graph = Graph::new(parts.len(), lines);
    let named = |places: &mut dyn Iterator<Item = usize>| -> Vec<String> {
        places.map(|at| parts[at].to_owned()).collect()
    };
    let mut found = Vec::new();
    if let Some(ring) = graph.ring().filter(|ring| 2 * ring.len() > parts.len()) {
        found.push(Crowding::Ring {
            parts: named(&mut ring.into_iter()),
        });
    }
    let (used, using) = (graph.used(), graph.using());
    let third = |count: usize| 3 * count >= parts.len();
    let most = |at: usize| third(used[at]) || third(using[at]);
    let few = 2 * (0..parts.len()).filter(|at| most(*at)).count() <= parts.len();
    let shared = |at: usize| most(at) && (few || !third(using[at]));
    let beside: Vec<usize> = (0..parts.len()).filter(|at| !shared(*at)).collect();
    let lateral = graph.only(|at| !shared(at));
    let lines = lateral.lines().len();
    if lines > 2 * beside.len() {
        found.push(Crowding::Lateral {
            lines,
            among: beside.len(),
            shared: named(&mut (0..parts.len()).filter(|at| shared(*at))),
        });
    }
    if lines >= beside.len() {
        let mut groups = Groups::of(&lateral);
        while let Some((one, other)) = groups.coupled(|_, _| false) {
            groups.merge(one, other);
        }
        let mut groups: Vec<&[usize]> = (groups.members())
            .map(|(_, members)| members)
            .filter(|members| members.len() >= GROUP_LEAST)
            .collect();
        groups.sort_by_key(|members| std::cmp::Reverse(members.len()));
        let gathered: usize = groups.iter().map(|members| members.len()).sum();
        if groups.len() > 1 && 3 * gathered >= 2 * beside.len() {
            let group = |members: &&[usize]| {
                let members: BTreeSet<usize> = members.iter().copied().collect();
                named(&mut members.into_iter())
            };
            found.push(Crowding::Groups {
                groups: groups.iter().map(group).collect(),
            });
        }
    }
    found
}
