//! What uses what among a few things of one box, as its cards or the
//! boxes of a level: which of them hold together, and which are in a
//! ring.

use std::collections::{BTreeMap, BTreeSet};

/// How much of the lines of the smaller of two groups go between the
/// two, from which on they are one group: of what the lines count for,
/// and of the lines themselves, where it is built on the other (see
/// [`Lines`]).
const COUPLED: f64 = 0.1;
const BUILT_ON: f64 = 0.25;

/// Things by their places, `0..count`, and which uses which.
pub(super) struct Graph {
    count: usize,
    lines: BTreeSet<(usize, usize)>,
}

impl Graph {
    /// Of `lines`, those of a thing to itself are none.
    pub(super) fn new(count: usize, lines: impl IntoIterator<Item = (usize, usize)>) -> Self {
        let lines = lines.into_iter().filter(|(from, to)| from != to).collect();
        Self { count, lines }
    }

    pub(super) fn lines(&self) -> &BTreeSet<(usize, usize)> {
        &self.lines
    }

    /// The graph with the lines alone whose ends `keeps` both keeps.
    pub(super) fn only(&self, keeps: impl Fn(usize) -> bool) -> Self {
        let lines = self.lines.iter().copied();
        Self::new(
            self.count,
            lines.filter(|(from, to)| keeps(*from) && keeps(*to)),
        )
    }

    /// How many others use each.
    pub(super) fn used(&self) -> Vec<usize> {
        let mut used = vec![0; self.count];
        for (_, to) in &self.lines {
            used[*to] += 1;
        }
        used
    }

    /// How many others each uses.
    pub(super) fn using(&self) -> Vec<usize> {
        let mut using = vec![0; self.count];
        for (from, _) in &self.lines {
            using[*from] += 1;
        }
        using
    }

    /// The largest set of things of which each uses every other, by way
    /// of others in it or not, if some do.
    pub(super) fn ring(&self) -> Option<BTreeSet<usize>> {
        let mut ahead = vec![Vec::new(); self.count];
        let mut back = vec![Vec::new(); self.count];
        for &(from, to) in &self.lines {
            ahead[from].push(to);
            back[to].push(from);
        }
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut largest: Option<BTreeSet<usize>> = None;
        for start in 0..self.count {
            if seen.contains(&start) {
                continue;
            }
            let ring: BTreeSet<usize> = &reached(&ahead, start) & &reached(&back, start);
            seen.extend(&ring);
            if ring.len() > largest.as_ref().map_or(1, BTreeSet::len) {
                largest = Some(ring);
            }
        }
        largest
    }
}

/// What `start` leads to, by `next`, and itself.
fn reached(next: &[Vec<usize>], start: usize) -> BTreeSet<usize> {
    let mut reached = BTreeSet::from([start]);
    let mut left = vec![start];
    while let Some(at) = left.pop() {
        left.extend(next[at].iter().filter(|to| reached.insert(**to)));
    }
    reached
}

/// What some lines count for.
#[derive(Clone, Copy, Default)]
struct Lines {
    /// Each for less the more use what it goes to: what many use tells
    /// little of which of them belong together.
    discounted: f64,
    /// Each for one.
    plain: f64,
}

impl std::ops::AddAssign for Lines {
    fn add_assign(&mut self, more: Self) {
        self.discounted += more.discounted;
        self.plain += more.plain;
    }
}

/// The things of a graph in groups, each by the place of one of its own,
/// which others are merged into.
pub(super) struct Groups {
    members: BTreeMap<usize, Vec<usize>>,
    /// The lines of a group's things. One inside it is discounted from
    /// both its ends, as modularity takes it, and is one plain line.
    of: Vec<Lines>,
    /// The lines between two groups, by both.
    between: Vec<BTreeMap<usize, Lines>>,
}

impl Groups {
    /// The groups with more lines inside than their things would have by
    /// chance, by merging, one after another, the two that gain most by
    /// it (greedy modularity).
    pub(super) fn of(graph: &Graph) -> Self {
        let mut users = vec![0.0; graph.count];
        for (_, to) in &graph.lines {
            users[*to] += 1.0;
        }
        let mut groups = Self {
            members: (0..graph.count).map(|at| (at, vec![at])).collect(),
            of: vec![Lines::default(); graph.count],
            between: vec![BTreeMap::new(); graph.count],
        };
        for &(from, to) in &graph.lines {
            let line = Lines {
                discounted: 1.0 / users[to],
                plain: 1.0,
            };
            for (one, other) in [(from, to), (to, from)] {
                groups.of[one] += line;
                *groups.between[one].entry(other).or_default() += line;
            }
        }
        let whole: f64 = groups.of.iter().map(|of| of.discounted).sum();
        while let Some((one, other)) = groups.best(|one, other, lines| {
            let chance = groups.of[one].discounted * groups.of[other].discounted / whole;
            let gain = lines.discounted - chance;
            (gain > 1e-9).then_some(gain)
        }) {
            groups.merge(one, other);
        }
        groups
    }

    /// The two groups with lines between them that are to be one: the
    /// most coupled of those that are coupled ([`COUPLED`]), of which one
    /// is built on the other ([`BUILT_ON`]), or that `joins`.
    pub(super) fn coupled(&self, joins: impl Fn(usize, usize) -> bool) -> Option<(usize, usize)> {
        self.best(|one, other, lines| {
            let (one_of, other_of) = (self.of[one], self.of[other]);
            let coupled = lines.discounted / one_of.discounted.min(other_of.discounted);
            let built_on = lines.plain / one_of.plain.min(other_of.plain);
            (coupled >= COUPLED || built_on >= BUILT_ON || joins(one, other)).then_some(coupled)
        })
    }

    /// The first two groups with lines between them that `gain` gives
    /// most, of those it gives any.
    fn best(&self, gain: impl Fn(usize, usize, Lines) -> Option<f64>) -> Option<(usize, usize)> {
        let mut best: Option<(f64, (usize, usize))> = None;
        for &one in self.members.keys() {
            for (&other, &lines) in self.between[one].range(one + 1..) {
                let Some(gain) = gain(one, other, lines) else {
                    continue;
                };
                if best.is_none_or(|(most, _)| gain > most) {
                    best = Some((gain, (one, other)));
                }
            }
        }
        best.map(|(_, pair)| pair)
    }

    /// Has the group `one` hold what `other` holds.
    pub(super) fn merge(&mut self, one: usize, other: usize) {
        let moved = self.members.remove(&other).unwrap_or_default();
        self.members.entry(one).or_default().extend(moved);
        let moved = self.of[other];
        self.of[one] += moved;
        for (third, lines) in std::mem::take(&mut self.between[other]) {
            self.between[third].remove(&other);
            if third == one {
                self.of[one].plain -= lines.plain;
            } else {
                *self.between[one].entry(third).or_default() += lines;
                *self.between[third].entry(one).or_default() += lines;
            }
        }
    }

    /// The groups, each by its place, with the things it holds.
    pub(super) fn members(&self) -> impl Iterator<Item = (usize, &[usize])> {
        let members = self.members.iter();
        members.map(|(at, members)| (*at, members.as_slice()))
    }
}
