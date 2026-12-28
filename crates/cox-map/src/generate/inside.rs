//! The level inside a box that owns code: its types and its functions of
//! no type, placed, and the lines between them and to the boxes around.
//! Between two of them a line is drawn where a field of a type names the
//! other, or a function of no type does, which is all its code; where
//! only a function of a type names the other, as a handler names the
//! action it is bound to, the line is drawn while one of them is chosen.

use std::collections::{BTreeMap, BTreeSet};

use super::code::SymbolId;
use super::{Levels, Map, What, layout};
use crate::boxes::Opened;
use crate::generated::{By, Level, Line};
use crate::scip::role;

impl<'c> Map<'c, '_> {
    /// The symbols a type's fields name, on their lines, or all that the
    /// code of a function of no type does.
    fn declared_references(&self, index: usize) -> BTreeSet<SymbolId> {
        let card = &self.cards[index];
        if card.what == What::Function {
            return card.names.clone();
        }
        let occurrences = self.code.documents[card.document].occurrences.iter();
        occurrences
            .filter(|occurrence| occurrence.roles & role::DEFINITION == 0)
            .filter(|occurrence| {
                let line = occurrence.span.start_line;
                let mut fields = card.fields.iter();
                fields.any(|field| field.span.0 <= line && line <= field.span.1)
            })
            .filter_map(|occurrence| occurrence.symbol)
            .filter(|&id| self.code.symbols[id].own)
            .collect()
    }

    /// The levels inside each box that owns code, one in each level of
    /// boxes that it sits in, of `levels`, with where it opens: its
    /// cards, placed, and the lines between them and to the boxes around
    /// there. A box that shows as many cards as its level of `placed`
    /// has, all of them, has them where that level does.
    pub(super) fn code_levels(
        &self,
        levels: &Levels,
        placed: Option<&Levels>,
    ) -> Vec<(Opened<'c>, Level)> {
        let owners: BTreeSet<&str> = (0..self.cards.len())
            .filter(|&index| self.shows(index))
            .map(|index| self.cards[index].owner)
            .collect();
        let mut out = Vec::new();
        for owner in owners {
            let mut shown: Vec<usize> = (0..self.cards.len())
                .filter(|&index| self.cards[index].owner == owner && self.shows(index))
                .collect();
            shown.sort_by(|&a, &b| {
                let (a, b) = (&self.cards[a], &self.cards[b]);
                self.code.documents[a.document]
                    .path
                    .cmp(self.code.documents[b.document].path)
                    .then(a.line.cmp(&b.line))
            });
            let cards: Vec<layout::Card> = shown
                .iter()
                .map(|&index| layout::Card {
                    id: &self.cards[index].id,
                    name: &self.cards[index].name,
                })
                .collect();
            for &within in self.sits.of(owner) {
                let Some(level) = levels.get(within) else {
                    continue;
                };
                let Some(&me) = level.parts.get(owner) else {
                    continue;
                };
                let opened = self.sits.opens(owner, within);
                let around: BTreeMap<&str, [i32; 2]> = level
                    .parts
                    .iter()
                    .chain(&level.at)
                    .map(|(id, &at)| (id.as_str(), at))
                    .collect();
                let lines = self.drawn_lines(owner, &shown, &around);
                let named: BTreeSet<(String, String)> = self
                    .named_lines(&shown)
                    .into_iter()
                    .filter(|(from, to)| {
                        !lines.contains(&(from.clone(), to.clone()))
                            && !lines.contains(&(to.clone(), from.clone()))
                    })
                    .collect();
                let as_placed = placed
                    .and_then(|placed| placed.get(opened))
                    .filter(|level| level.parts.len() == shown.len())
                    .and_then(|level| Some((level.size?, level.parts.clone())));
                let (size, parts) =
                    as_placed.unwrap_or_else(|| layout::cards(&cards, &lines, &named, &around, me));
                let lines = lines
                    .into_iter()
                    .map(|line| (line, false))
                    .chain(named.into_iter().map(|line| (line, true)))
                    .map(|((from, to), weak)| Line {
                        from,
                        to,
                        both: false,
                        weak,
                        effect: None,
                        by: By::Code,
                    })
                    .collect();
                let level = Level {
                    area: None,
                    size: Some(size),
                    outer: BTreeMap::new(),
                    at: BTreeMap::new(),
                    frames: BTreeMap::new(),
                    parts,
                    lines,
                };
                out.push((opened, level));
            }
        }
        out
    }

    /// The lines between two of `cards` where a function of one names the
    /// other, as an action that its key bindings and handlers name and no
    /// field holds: from the one that names it, once for both ways, and
    /// not for a name in a test.
    fn named_lines(&self, cards: &[usize]) -> BTreeSet<(String, String)> {
        let ids: BTreeSet<&str> = cards
            .iter()
            .map(|&index| self.cards[index].id.as_str())
            .collect();
        let mut lines = BTreeSet::new();
        for &index in cards {
            let card = &self.cards[index];
            for found in self.uses.get(card.id.as_str()).into_iter().flatten() {
                if let Some(node) = found
                    .node
                    .as_deref()
                    .filter(|node| !found.test && ids.contains(node) && *node != card.id)
                    && !lines.contains(&(card.id.clone(), node.to_owned()))
                {
                    lines.insert((node.to_owned(), card.id.clone()));
                }
            }
        }
        lines
    }

    /// The lines inside the box `owner`: between two of its `cards` where
    /// a field of one names the other, or it is a function of no type that
    /// does, once for both ways; and to each box `around`, from the card
    /// that so names it most, and to the card it uses most.
    fn drawn_lines(
        &self,
        owner: &str,
        cards: &[usize],
        around: &BTreeMap<&str, [i32; 2]>,
    ) -> BTreeSet<(String, String)> {
        let ids: BTreeSet<&str> = cards
            .iter()
            .map(|&index| self.cards[index].id.as_str())
            .collect();
        let mut lines: BTreeSet<(String, String)> = BTreeSet::new();
        let mut out: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for &index in cards {
            let card = &self.cards[index];
            let mut named: Vec<SymbolId> = self.declared_references(index).into_iter().collect();
            named.sort_by_key(|&id| self.code.symbols[id].text);
            for id in named {
                // A field's line tells of what it names itself; a function
                // of no type calls a member with no name of its type.
                let whole = card.what == What::Function || self.card_named(id).is_some();
                let named = self.card_of(id).map(|other| &self.cards[other]);
                if let Some(named) = named.filter(|named| whole && ids.contains(named.id.as_str()))
                {
                    let back = (named.id.clone(), card.id.clone());
                    if named.id != card.id && !lines.contains(&back) {
                        lines.insert((card.id.clone(), named.id.clone()));
                    }
                    continue;
                }
                let other = named.map_or_else(|| self.box_of_symbol(id), |named| Some(named.owner));
                if let Some(other) =
                    other.filter(|&other| around.contains_key(other) && other != owner)
                {
                    *out.entry((other, card.id.as_str())).or_default() += 1;
                }
            }
        }
        let mut into: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for &index in cards {
            let card = &self.cards[index];
            for key in card.keys() {
                for found in self.uses.get(key).into_iter().flatten() {
                    let other = found.node.as_deref().map(|node| {
                        self.card_ids
                            .get(node)
                            .map_or(node, |&other| self.cards[other].owner)
                    });
                    if let Some(other) = other.filter(|&other| {
                        !found.test && around.contains_key(other) && other != owner
                    }) {
                        *into.entry((other, card.id.as_str())).or_default() += 1;
                    }
                }
            }
        }
        for (counts, inward) in [(out, false), (into, true)] {
            let mut best: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
            for ((other, card), count) in counts {
                if best.get(other).is_none_or(|&(_, most)| count > most) {
                    best.insert(other, (card, count));
                }
            }
            for (other, (card, _)) in best {
                let (from, to) = if inward { (other, card) } else { (card, other) };
                if !lines.contains(&(to.to_owned(), from.to_owned())) {
                    lines.insert((from.to_owned(), to.to_owned()));
                }
            }
        }
        lines
    }
}
