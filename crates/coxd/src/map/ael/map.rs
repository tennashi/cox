//! The C4 map of an AEL repository: its components as nodes, those with
//! components inside them as levels, placed by [`super::layout`], and
//! the lines its boundaries and its `uses` say, each drawn on every
//! level between what stands there for its two ends. It is made of what
//! `.ael/` says alone, with no index of the code. Its top names the
//! drivers, who start the system working: the people, and the systems
//! around that nobody is behind; what each of them sets working,
//! its slice, and the types of the code the components own are put on it
//! with the indexes (see [`super::types`]).
//!
//! Opening a box replaces its lines with those of the level inside it,
//! which go on to the parts there. A line the level inside draws on to
//! none of its parts, as one `.ael/` says of the box itself, stays, to
//! the edge of the box opened (see [`Bundle::kept`]).
//!
//! The level inside the system has all that is around the system beside
//! it, and a level further down keeps around it all that the level above
//! shows, moved aside: whatever is opened, nothing that was drawn is
//! gone, and the page draws faint what the open box's lines do not reach.
//!
//! A level holds the components `.ael/` says are inside the one it
//! opens, and nothing else: a component that owns files itself, beside
//! those of the components inside it, owns them on the map too, and
//! their types are in no level.
//!
//! But for a library, a component whose role says so: it is in the level
//! of each box that holds it (see [`super::held`]), and not in that of
//! the component `.ael/` puts it under. Its own level, and that of each
//! box inside it, is drawn with what is around it, so there is one for
//! each holder, among [`Generated::shared`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cox_map::generated::found::{Drift, DriftKind, Site};
use cox_map::generated::{
    Allowed, By, Effect, Generated, Level, Line, Node, NodeKind, Outer, Place, Side, Slice, State,
    Top, Writer,
};
use globset::{GlobBuilder, GlobMatcher};

use super::held::Held;
use super::read::{Bundle, C4Kind};
use super::{Shown, face, layout};
use crate::contracts::contract::model::Direction;

/// A line as `.ael/` says it, between two components.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Said<'b> {
    pub from: &'b str,
    pub to: &'b str,
    pub both: bool,
    irreversible: bool,
}

impl Bundle {
    /// What the component `id` is in C4's words: what its role says, or
    /// else what its place among the components makes it.
    pub(crate) fn c4(&self, id: &str) -> C4Kind {
        if let Some(role) = self.roles.get(id) {
            return role.role;
        }
        match self.components.get(id) {
            Some(component) if component.external => C4Kind::External,
            Some(component) if component.parent.is_some() => C4Kind::Container,
            _ => C4Kind::System,
        }
    }

    /// The globs of the nearest component around the component `id` that
    /// owns any files: what the path of what `id` owns is told from. A
    /// library's files are where `.ael/` puts it, whoever holds it.
    fn around(&self, id: &str) -> impl Iterator<Item = &str> {
        let owned = |id: &str| self.components.get(id).map(|component| &component.owns);
        let around = (self.outwards(id).skip(1))
            .filter_map(owned)
            .find(|owns| !owns.is_empty());
        around.into_iter().flatten().map(String::as_str)
    }

    /// Where the first files the component `id` owns are, from the
    /// folders of the component it is inside of, or of the nearest
    /// around it that owns any. None of a component inside no other: a
    /// system owns what its containers share, which is in no one place.
    fn folder_of(&self, id: &str) -> Option<&str> {
        let component = self.components.get(id)?;
        component.parent.as_ref()?;
        Some(face::within(component.owns.first()?, self.around(id)))
    }

    /// What the component `id` is drawn as.
    fn node_kind(&self, id: &str) -> NodeKind {
        match self.c4(id) {
            C4Kind::Person => NodeKind::Person,
            C4Kind::External => NodeKind::Outside,
            _ if self.components.get(id).is_some_and(|of| of.external) => NodeKind::Outside,
            _ => NodeKind::Part,
        }
    }

    /// The lines `.ael/` says: one for each boundary, from its one end
    /// to its other; and, of what no boundary between the same two
    /// tells, one for each `uses`; and one from each component that
    /// consumes an interface no boundary is of to each that implements
    /// it.
    pub(super) fn lines(&self) -> Vec<Said<'_>> {
        let known = |id: &str| self.components.contains_key(id);
        let mut lines: Vec<Said<'_>> = Vec::new();
        for boundary in self.boundaries.values() {
            let (from, to) = (boundary.from_comp.id.as_str(), boundary.to_comp.id.as_str());
            if known(from) && known(to) {
                lines.push(Said {
                    from,
                    to,
                    both: boundary.direction == Direction::Both,
                    irreversible: boundary.irreversible,
                });
            }
        }
        let told = |via: &str| self.boundaries.contains_key(via);
        // A boundary tells a `uses` that crosses its interface only
        // when it is between the same two: another component that
        // crosses the interface has a line of its own.
        let between = |via: &str, from: &str, to: &str| {
            self.boundaries.get(via).is_some_and(|boundary| {
                let (one, other) = (boundary.from_comp.id.as_str(), boundary.to_comp.id.as_str());
                (self.meets(one, from) && self.meets(other, to))
                    || (self.meets(one, to) && self.meets(other, from))
            })
        };
        for (id, component) in &self.components {
            for (target, via) in &component.uses {
                if known(target) && !via.iter().any(|via| between(via, id, target)) {
                    lines.push(Said {
                        from: id,
                        to: target,
                        both: false,
                        irreversible: false,
                    });
                }
            }
        }
        for (id, component) in &self.components {
            for interface in component.consumes.iter().filter(|via| !told(via)) {
                for (to, other) in &self.components {
                    if other.implements.contains(interface) && to != id {
                        lines.push(Said {
                            from: id,
                            to,
                            both: false,
                            irreversible: false,
                        });
                    }
                }
            }
        }
        lines
    }

    /// Whether the components `one` and `other` are the same, or one is
    /// inside the other.
    pub(super) fn meets(&self, one: &str, other: &str) -> bool {
        self.outwards(one).any(|at| at == other) || self.outwards(other).any(|at| at == one)
    }

    /// The lines drawn while the levels of `open` are open, of `lines`,
    /// each once, whichever way it is said: those `counts` takes, by
    /// what stands for their ends.
    fn drawn<'b>(
        &'b self,
        held: &Held<'b>,
        lines: &[Said<'b>],
        open: &BTreeSet<&str>,
        counts: impl Fn(&str, &str) -> bool,
    ) -> Vec<Line> {
        let mut drawn: Vec<Line> = Vec::new();
        for said in lines {
            let ends = self.ends(held, said, open);
            for (from, to) in ends {
                if from == to || !counts(from, to) {
                    continue;
                }
                let effect = said.irreversible.then_some(Effect::Irreversible);
                let same = |line: &&mut Line| {
                    (line.from == from && line.to == to) || (line.from == to && line.to == from)
                };
                if let Some(line) = drawn.iter_mut().find(same) {
                    // Said both ways, it is drawn both ways from the end
                    // that was said to start it first.
                    line.mutual |= line.from != from;
                    line.both |= said.both || line.mutual;
                    line.effect = line.effect.or(effect);
                    continue;
                }
                drawn.push(Line {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    both: said.both,
                    mutual: false,
                    weak: false,
                    effect,
                    by: By::Hand,
                });
            }
        }
        drawn
    }

    /// The lines the box `id` keeps as it opens, of `lines`, where
    /// `open` are the levels open then, its own among them: those it has
    /// where it is drawn closed whose other end is `shown` and none of
    /// `inside`, the lines of the level inside it, reaches. Each is
    /// drawn to the box itself, its edge there. So what a box is wired
    /// to stays in sight as it opens, as a person who uses a container
    /// whose components `.ael/` says no `uses` of.
    fn kept<'b>(
        &'b self,
        held: &Held<'b>,
        id: &str,
        open: &BTreeSet<&str>,
        lines: &[Said<'b>],
        inside: &[Line],
        shown: impl Fn(&str) -> bool,
    ) -> Vec<Line> {
        let mut closed = open.clone();
        closed.remove(id);
        let reached: BTreeSet<&str> = (inside.iter())
            .flat_map(|line| [line.from.as_str(), line.to.as_str()])
            .collect();
        self.drawn(held, lines, &closed, |from, to| {
            let other = match (from == id, to == id) {
                (true, false) => to,
                (false, true) => from,
                _ => return false,
            };
            shown(other) && !reached.contains(other)
        })
    }

    /// The place the component `id` runs in, by id: its role's, or that
    /// of the nearest component it is inside of whose role says one.
    /// None of a library, and of what is inside one: it runs where each
    /// of its holders runs, which the page tells by the box it is drawn
    /// inside of.
    fn place_of(&self, held: &Held<'_>, id: &str) -> Option<String> {
        if held.library_of(id).is_some() {
            return None;
        }
        self.outwards(id)
            .find_map(|at| self.roles.get(at).and_then(place_said))
    }
}

/// What stands around the system at the top, of a map or of a slice of
/// it: left and right of it, and the row of each on the left where the
/// people stand in a column of their own.
struct Around<'b> {
    center: &'b str,
    left: Vec<&'b str>,
    right: Vec<&'b str>,
    rows: BTreeMap<&'b str, usize>,
}

/// Whether a component is shown, by its id and, of a library or of what
/// is inside one, the holder it is drawn under.
type Shows<'s> = dyn Fn(&str, Option<&str>) -> bool + 's;

/// The levels of components of a map, or of a slice of it: those of the
/// boxes that sit in one level, by the box, and those of each library
/// and of each box inside it, by the box, then by the holder.
type Levels = (
    BTreeMap<String, Level>,
    BTreeMap<String, BTreeMap<String, Level>>,
);

impl Bundle {
    /// The level inside the component `id`, drawn under `holder` where it
    /// is a library or inside one, of `lines` and of the components
    /// `shown`: those drawn inside it, placed as the lines between them
    /// flow, with what stands around them, and the lines the component
    /// keeps as it opens (see [`Self::kept`]). Inside a box of the level
    /// `above`, what stands around is all `above` shows, moved aside for
    /// the box to grow where its card sits there. None of a component
    /// none of whose components is shown.
    fn level<'b>(
        &'b self,
        held: &Held<'b>,
        (id, holder): (&'b str, Option<&'b str>),
        lines: &[Said<'b>],
        around: &Around<'_>,
        shown: &Shows<'_>,
        above: Option<(&str, &Level)>,
    ) -> Option<Level> {
        let open = self.chain(held, id, holder);
        let shown = |at: &str| shown(at, held.holder_of(at, &open));
        let parts = self.parts(held, id).into_iter();
        let parts: BTreeSet<&str> = parts.filter(|part| shown(part)).collect();
        if parts.is_empty() {
            return None;
        }
        let level_lines = self.drawn(held, lines, &open, |from, to| {
            (parts.contains(from) || parts.contains(to)) && shown(from) && shown(to)
        });
        let flows: Vec<(&str, &str)> = (level_lines.iter())
            .map(|line| (line.from.as_str(), line.to.as_str()))
            .collect();
        // The parts are placed as the lines between them flow,
        // whatever the box keeps.
        let placed = layout::placed(&parts, &flows);
        let kept = self.kept(held, id, &open, lines, &level_lines, shown);
        let level = |outer, at, frames| Level {
            area: Some(placed.area),
            size: None,
            outer,
            at,
            frames,
            parts: placed.parts.clone(),
            lines: level_lines.iter().chain(&kept).cloned().collect(),
            entered: Vec::new(),
        };
        let aside = above.and_then(|(outer, above)| {
            layout::moved_aside(&self.as_drawn(above)?, outer, id, placed.area)
        });
        if let Some((at, frames)) = aside {
            return Some(level(BTreeMap::new(), at, frames));
        }
        // Beside the system stands all that is around it. Beside another
        // that is in no level stands what its lines leave it for, those
        // it keeps too, or they would end nowhere: who starts one on the
        // left, the rest on the right.
        let (before, after): (Vec<&str>, Vec<&str>) = if id == around.center {
            (around.left.clone(), around.right.clone())
        } else {
            let beside = |at: &str| at != id && !parts.contains(at);
            let kept = kept.iter();
            let kept = kept.map(|line| (line.from.as_str(), line.to.as_str()));
            let leave: Vec<(&str, &str)> = flows.iter().copied().chain(kept).collect();
            let starts: BTreeSet<&str> = (leave.iter())
                .filter(|(from, _)| beside(from))
                .map(|(from, _)| *from)
                .collect();
            let ends: BTreeSet<&str> = (leave.iter())
                .filter(|(_, to)| beside(to) && !starts.contains(to))
                .map(|(_, to)| *to)
                .collect();
            (starts.into_iter().collect(), ends.into_iter().collect())
        };
        let mut outer = BTreeMap::new();
        for (side, nodes) in [(Side::Left, &before), (Side::Right, &after)] {
            let down = layout::beside(placed.area, nodes.len());
            for (node, down) in nodes.iter().zip(down) {
                outer.insert((*node).to_owned(), Outer(side, down));
            }
        }
        // The people left of it stand in a column of their own, in the
        // rows of the systems they use.
        let rows = if id == around.center {
            around.rows.clone()
        } else {
            let (people, systems): (Vec<&str>, Vec<&str>) =
                (before.iter()).partition(|id| self.c4(id) == C4Kind::Person);
            let all = self.drawn(held, lines, &open, |from, to| shown(from) && shown(to));
            rows(self, &people, &systems, &ends(&all))
        };
        let count = rows.values().max().map_or(0, |last| last + 1);
        let down = layout::beside(placed.area, count);
        for (node, row) in &rows {
            outer.insert((*node).to_owned(), Outer(Side::Left, down[*row]));
        }
        Some(level(outer, BTreeMap::new(), BTreeMap::new()))
    }

    /// `level` as the page draws it: its parts and what it places around
    /// its box, each where its card sits. None of a level of types.
    fn as_drawn(&self, level: &Level) -> Option<layout::Shown> {
        let area = level.area?;
        let size = |id: &str| match self.node_kind(id) {
            NodeKind::Part => layout::PART,
            _ => layout::OUTSIDE,
        };
        let person = |id: &str| self.node_kind(id) == NodeKind::Person;
        // The people left of the box are in a column of their own where
        // not all there are people.
        let mut left = (level.outer.iter()).filter(|(_, at)| at.0 == Side::Left);
        let apart = !left.by_ref().all(|(id, _)| person(id));
        let placed = level.parts.iter().chain(&level.at);
        let placed = placed.map(|(id, &at)| (id.clone(), (at, size(id))));
        let beside = level.outer.iter().map(|(id, &Outer(side, down))| {
            let apart = apart && side == Side::Left && person(id);
            let at = layout::seat(area, side == Side::Right, down, size(id), apart);
            (id.clone(), (at, size(id)))
        });
        Some(layout::Shown {
            cards: placed.chain(beside).collect(),
            frames: level.frames.clone(),
            area,
        })
    }

    /// The levels of the components `shown`, of `lines`: from the top
    /// down, as a level inside another keeps what that one shows around
    /// it, and so those of a library and of the boxes inside it once for
    /// each of its holders.
    fn levels<'b>(
        &'b self,
        held: &Held<'b>,
        lines: &[Said<'b>],
        around: &Around<'_>,
        shown: &Shows<'_>,
    ) -> Levels {
        let mut down: Vec<&str> = self.components.keys().map(String::as_str).collect();
        down.sort_by_key(|id| self.outwards(id).count());
        let parent = |id: &str| self.components[id].parent.as_deref();
        let mut levels: BTreeMap<String, Level> = BTreeMap::new();
        for id in down.iter().copied() {
            if held.library_of(id).is_some() {
                continue;
            }
            let above = parent(id).and_then(|parent| Some((parent, levels.get(parent)?)));
            if let Some(level) = self.level(held, (id, None), lines, around, shown, above) {
                levels.insert(id.to_owned(), level);
            }
        }
        let mut shared: BTreeMap<String, BTreeMap<String, Level>> = BTreeMap::new();
        for id in down {
            let Some(library) = held.library_of(id) else {
                continue;
            };
            for holder in held.holders(library) {
                let above = if id == library {
                    levels.get(holder).map(|above| (holder, above))
                } else {
                    parent(id).and_then(|parent| Some((parent, shared.get(parent)?.get(holder)?)))
                };
                let at = (id, Some(holder));
                if let Some(level) = self.level(held, at, lines, around, shown, above) {
                    let under = shared.entry(id.to_owned()).or_default();
                    under.insert(holder.to_owned(), level);
                }
            }
        }
        (levels, shared)
    }

    /// `slice`, a driver's slice of the map of this bundle, placed as
    /// the map is: each level of components by the lines between those
    /// it shows, a library's under each holder it shows it under, and
    /// the people left of the system in the rows of the systems they
    /// use. A level of types stays as it is.
    pub(crate) fn place(&self, slice: &mut Slice) {
        let lines = self.lines();
        let held = self.held(&lines);
        let known = |id: &String| {
            let known = self.components.get_key_value(id.as_str());
            known.map(|(id, _)| id.as_str())
        };
        let top = &slice.top;
        let at_top = top.left.iter().chain(&top.right).chain([&top.center]);
        let mut shown: BTreeSet<(&str, Option<&str>)> =
            at_top.filter_map(known).map(|id| (id, None)).collect();
        for (opened, level) in &slice.levels {
            for part in level.parts.keys().filter_map(known) {
                let holder = known(opened).filter(|_| held.is_library(part));
                shown.insert((part, holder));
            }
        }
        for (holder, level) in slice.shared.values().flatten() {
            let parts = level.parts.keys().filter_map(known);
            shown.extend(parts.map(|part| (part, known(holder))));
        }
        let shown = |id: &str, holder: Option<&str>| shown.contains(&(id, holder));
        let left: Vec<&str> = top.left.iter().filter_map(known).collect();
        let (people, systems): (Vec<&str>, Vec<&str>) =
            (left.iter()).partition(|id| self.c4(id) == C4Kind::Person);
        let around = Around {
            center: known(&top.center).unwrap_or_default(),
            rows: rows(self, &people, &systems, &ends(&top.lines)),
            right: top.right.iter().filter_map(known).collect(),
            left,
        };
        let (mut placed, mut shared) = self.levels(&held, &lines, &around, &shown);
        for (id, level) in &mut slice.levels {
            if level.area.is_some()
                && let Some(placed) = placed.remove(id)
            {
                *level = placed;
            }
        }
        for (id, under) in &mut slice.shared {
            for (holder, level) in under {
                let placed = shared.get_mut(id).and_then(|under| under.remove(holder));
                if level.area.is_some()
                    && let Some(placed) = placed
                {
                    *level = placed;
                }
            }
        }
        slice.top.rows = (around.rows.iter())
            .map(|(id, row)| ((*id).to_owned(), *row))
            .collect();
    }
}

/// The two ends of each of `lines`.
fn ends(lines: &[Line]) -> Vec<(String, String)> {
    let ends = lines.iter();
    ends.map(|line| (line.from.clone(), line.to.clone()))
        .collect()
}

/// The place a role says, by id: the one it names, or one named after
/// what it says it runs on.
fn place_said(role: &super::read::C4Role) -> Option<String> {
    role.place.clone().or_else(|| {
        let runs_on = role.runs_on.as_deref()?;
        let id: String = runs_on
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let id = id.trim_matches('_').to_owned();
        (!id.is_empty()).then_some(id)
    })
}

/// The row each of `people` and of `systems` stands in, left of a level,
/// by the `lines` drawn there: none unless there are some of both, when
/// all stand in one column.
fn rows<'b>(
    bundle: &'b Bundle,
    people: &[&'b str],
    systems: &[&'b str],
    lines: &[(String, String)],
) -> BTreeMap<&'b str, usize> {
    if people.is_empty() || systems.is_empty() {
        return BTreeMap::new();
    }
    let known = |id: &String| {
        bundle
            .components
            .get_key_value(id)
            .map(|(id, _)| id.as_str())
    };
    let lines: Vec<(&str, &str)> = (lines.iter())
        .filter_map(|(from, to)| known(from).zip(known(to)))
        .collect();
    layout::rows(people, systems, &lines)
}

/// The icon a component of `kind` is drawn with when its role says none.
fn icon_of(kind: C4Kind) -> &'static str {
    match kind {
        C4Kind::Person => "person",
        C4Kind::System => "box",
        C4Kind::Container => "server",
        C4Kind::External => "globe",
        C4Kind::Library => "layers",
    }
}

/// The map of `bundle`, with `files` the files of its repository, each
/// by its path from the repository's folder, and `shown` what the paths
/// it tells start with.
#[expect(clippy::too_many_lines, reason = "one map, a part after another")]
pub(crate) fn generated(bundle: &Bundle, files: &[String], shown: &Shown) -> Generated {
    let lines = bundle.lines();
    let held = bundle.held(&lines);
    let nothing = BTreeSet::new();
    let roots: Vec<&str> = (bundle.components.iter())
        .filter(|(_, component)| {
            let parent = component.parent.as_deref();
            parent.is_none_or(|parent| !bundle.components.contains_key(parent))
        })
        .map(|(id, _)| id.as_str())
        .collect();
    let inside_ours = |id: &&str| !bundle.components[*id].external;
    let center = (roots.iter().copied())
        .find(|id| bundle.c4(id) == C4Kind::System && inside_ours(id))
        .or_else(|| roots.iter().copied().find(inside_ours))
        .or_else(|| roots.first().copied())
        .unwrap_or_default();
    let top_lines = bundle.drawn(&held, &lines, &nothing, |_, _| true);
    // What starts a line to the center stands left of it, with the
    // people and with what starts a line to one that does; the rest,
    // which the center reaches or nothing ties to it, stands right.
    let around = roots.iter().copied().filter(|id| *id != center);
    let (people, systems): (Vec<&str>, Vec<&str>) =
        around.partition(|id| bundle.c4(id) == C4Kind::Person);
    let mut before: BTreeSet<&str> = BTreeSet::from([center]);
    loop {
        let more: Vec<&str> = (systems.iter().copied())
            .filter(|id| !before.contains(id))
            .filter(|id| {
                let mut started = top_lines.iter().filter(|line| line.from == *id);
                started.any(|line| before.contains(line.to.as_str()))
            })
            .collect();
        if more.is_empty() {
            break;
        }
        before.extend(more);
    }
    let (inbound, right): (Vec<&str>, Vec<&str>) =
        (systems.iter().copied()).partition(|id| before.contains(id));
    let top_ends = ends(&top_lines);
    let top_rows = rows(bundle, &people, &inbound, &top_ends);
    // Who starts the system working is a driver: a person who starts a
    // line, and a system around that starts one with nobody behind it,
    // as a clock or a build. A system someone around has a line to is
    // what they use the system through, and starts nothing by itself.
    // The rest of the left stands after the drivers: such a system, a
    // person no line starts from, as one the system tells something,
    // and a system of ours.
    let behind = |id: &str| {
        let mut to = top_lines.iter().filter(|line| line.to == id);
        to.any(|line| line.from != center)
    };
    let starts = |id: &&str| {
        let starts = top_lines.iter().any(|line| line.from == *id);
        match bundle.node_kind(id) {
            NodeKind::Person => starts,
            NodeKind::Outside => starts && !behind(id),
            _ => false,
        }
    };
    let (drivers, rest): (Vec<&str>, Vec<&str>) =
        people.into_iter().chain(inbound).partition(starts);
    let left: Vec<&str> = drivers.iter().copied().chain(rest).collect();

    let around = Around {
        center,
        left: left.clone(),
        right: right.clone(),
        rows: top_rows.clone(),
    };
    let (levels, shared) = bundle.levels(&held, &lines, &around, &|_, _| true);

    let mut places: BTreeMap<String, Place> = BTreeMap::new();
    let runs = |role: &&super::read::C4Role| held.library_of(&role.target.id).is_none();
    for role in bundle.roles.values().filter(runs) {
        let Some(id) = place_said(role) else {
            continue;
        };
        let name = role.place_name.clone().or_else(|| role.runs_on.clone());
        match (places.get_mut(&id), name) {
            (None, name) => {
                let name = name.unwrap_or_else(|| id.clone());
                places.insert(id, Place { name });
            }
            // The first role that names the place says its name.
            (Some(place), Some(name)) if place.name == id => place.name = name,
            _ => {}
        }
    }

    let nodes = bundle.components.iter().map(|(id, component)| {
        let kind = bundle.c4(id);
        let icon = bundle.roles.get(id).and_then(|role| role.icon.clone());
        let node = Node {
            name: component.title.clone(),
            icon: Some(icon.unwrap_or_else(|| icon_of(kind).to_owned())),
            kind: bundle.node_kind(id),
            place: bundle.place_of(&held, id),
            code: (component.runtime.as_deref().map(face::technology))
                .or_else(|| bundle.folder_of(id).map(str::to_owned)),
            owns: (component.owns.iter())
                .map(|glob| face::path(glob).to_owned())
                .collect(),
        };
        (id.clone(), node)
    });
    let nodes = nodes.collect();

    let states = bundle.states.iter().map(|(id, state)| {
        let writers = bundle.operations.values();
        let writers = writers.filter(|operation| operation.writes.contains(id));
        let writers: BTreeSet<&str> = writers.map(|of| of.component.as_str()).collect();
        State {
            id: id.clone(),
            name: state.title.clone(),
            node: state.component.clone(),
            rule: None,
            types: Vec::new(),
            changing: Vec::new(),
            allowed: (writers.iter())
                .map(|writer| Allowed {
                    node: (*writer).to_owned(),
                    rule: None,
                })
                .collect(),
            drivers: None,
            writers: (writers.iter())
                .map(|writer| Writer {
                    node: (*writer).to_owned(),
                    owner: None,
                    listed: true,
                    drivers: Vec::new(),
                    sites: Vec::new(),
                })
                .collect(),
        }
    });

    Generated {
        says: bundle
            .components
            .get(center)
            .map_or_else(String::new, |center| {
                format!("{}, as `.ael/` tells it", center.title)
            }),
        places,
        nodes,
        top: Top {
            center: center.to_owned(),
            drivers: drivers.into_iter().map(str::to_owned).collect(),
            left: left.into_iter().map(str::to_owned).collect(),
            rows: (top_rows.into_iter())
                .map(|(id, row)| (id.to_owned(), row))
                .collect(),
            right: right.into_iter().map(str::to_owned).collect(),
            lines: top_lines,
        },
        levels,
        shared,
        types: BTreeMap::new(),
        functions: BTreeMap::new(),
        drift: drift(bundle, shown),
        grain: Vec::new(),
        files: owners(bundle, files, shown.code()),
        slices: Vec::new(),
        states: states.collect(),
    }
}

/// What `ael check` found wrong, as the map's drift, each on the
/// component it is of, if it is of one.
fn drift(bundle: &Bundle, shown: &Shown) -> Vec<Drift> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let told = bundle.diagnostics.iter().map(|found| {
        let entity = found.entity.as_ref();
        let of = entity.map_or_else(String::new, ToString::to_string);
        let node = entity.and_then(|entity| match entity.kind.as_str() {
            "component" => Some(entity.id.clone()),
            "state" => Some(bundle.states.get(&entity.id)?.component.clone()),
            "operation" => Some(bundle.operations.get(&entity.id)?.component.clone()),
            _ => None,
        });
        let id = format!("spec:{}:{of}", found.rule);
        let nth = seen.entry(id.clone()).or_insert(0);
        *nth += 1;
        Drift {
            id: if *nth > 1 { format!("{id}:{nth}") } else { id },
            kind: DriftKind::Spec,
            nodes: node
                .filter(|node| bundle.components.contains_key(node))
                .into_iter()
                .collect(),
            text: format!("{} ({}): {}", found.rule, found.severity, found.message),
            at: (found.loc.iter())
                .map(|loc| Site {
                    file: shown.file(&loc.file),
                    line: loc.line,
                    within: String::new(),
                })
                .collect(),
        }
    });
    told.collect()
}

/// What `glob` says literally before its first wildcard.
pub(super) fn literal(glob: &str) -> &str {
    let wild = glob.find(['*', '?', '[', '{']).unwrap_or(glob.len());
    &glob[..wild]
}

/// What takes the paths `glob` says, with a `*` staying inside one folder,
/// as `ael` reads the globs of `owns` and of `ignore`; none of a glob
/// that does not read.
fn matcher(glob: &str) -> Option<GlobMatcher> {
    let built = GlobBuilder::new(glob).literal_separator(true).build();
    built.ok().map(|built| built.compile_matcher())
}

/// The component that owns each of `files`, of those one owns, by the
/// file's path from the project's folder: the one whose glob says the
/// most of the file's path literally, of the globs that take it. None
/// owns a file the module of `.ael/` leaves out.
fn owners(bundle: &Bundle, files: &[String], files_from: &str) -> BTreeMap<String, String> {
    let mut globs: Vec<(usize, &str, GlobMatcher)> = Vec::new();
    for (id, component) in &bundle.components {
        for glob in &component.owns {
            if let Some(matcher) = matcher(glob) {
                globs.push((literal(glob).len(), id, matcher));
            }
        }
    }
    // The longest first, and of two as long the one whose component's id
    // is first.
    globs.sort_by(|one, other| other.0.cmp(&one.0).then(one.1.cmp(other.1)));
    let ignored: Vec<GlobMatcher> = (bundle.ignore.iter())
        .filter_map(|glob| matcher(glob))
        .collect();
    let owner = |file: &String| {
        if ignored.iter().any(|glob| glob.is_match(file)) {
            return None;
        }
        let (_, owner, _) = globs.iter().find(|(_, _, glob)| glob.is_match(file))?;
        Some((format!("{files_from}{file}"), (*owner).to_owned()))
    };
    files.iter().filter_map(owner).collect()
}

/// The files of the repository in `folder`, each by its path from it:
/// those Git tracks, and those it would, were they added. None of a
/// folder Git does not answer for.
pub(crate) fn files_of(folder: &Path) -> Vec<String> {
    let listed = super::stand::listed(folder).unwrap_or_default();
    let named = listed.iter().map(|file| String::from_utf8_lossy(file));
    named.map(std::borrow::Cow::into_owned).collect()
}
