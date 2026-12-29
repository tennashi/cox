//! Which card's member a name in the code names, of the records that the
//! map's bindings hold and its functions hand out (see [`super::values`]).
//!
//! An index has a symbol of a property where the property is written, and
//! names it by that wherever it is read, through whatever functions it
//! came. So `getDetail`, written in what `model.use()` answers, is that
//! same property in a screen that has it from `useShop()`, which hands on
//! what the other answers. The code that names it tells whose it reads:
//! it names `useShop` too.

use std::collections::{HashMap, HashSet};

use super::code::{Code, Role, SymbolId};
use super::syntax::{Member, Told};
use crate::scip::{Document, role};

/// A member of a card.
pub(super) struct Handed<'a> {
    /// The symbol made for it.
    pub symbol: SymbolId,
    /// The file it is written in.
    pub document: usize,
    pub member: &'a Member<'a>,
}

impl<'a> Code<'a> {
    /// Gives each card its members, of `told`, and has each name of a
    /// property of theirs be of the member of one card: of those that hand
    /// it out, the one that the code around names, by the shorter of its
    /// names there; or else the one in whose code it is written; or else
    /// the only one. `places` has the place here of each document of the
    /// index.
    pub(super) fn hand_out(&mut self, documents: &[(&Document, &'a Told<'a>)], places: &[usize]) {
        // The members that each property is, each with its card.
        let mut members: HashMap<SymbolId, Vec<(SymbolId, SymbolId)>> = HashMap::new();
        for record in documents.iter().flat_map(|(_, told)| &told.records) {
            let card = self.intern(&record.symbol);
            for (symbol, member) in &record.members {
                let id = self.intern(symbol);
                self.symbols[id].role = Some(if member.function {
                    Role::Function
                } else {
                    Role::Field
                });
                for property in &member.symbols {
                    let property = self.intern(property);
                    members.entry(property).or_default().push((card, id));
                }
                self.handed.entry(card).or_default().push(Handed {
                    symbol: id,
                    document: places[member.at],
                    member,
                });
            }
        }
        let named = self.cards_named();
        for document in 0..self.documents.len() {
            let occurrences = &self.documents[document].occurrences;
            let mut told: Vec<(usize, SymbolId)> = Vec::new();
            for (at, occurrence) in occurrences.iter().enumerate() {
                let property = occurrence.symbol;
                let property = property.filter(|_| occurrence.roles & role::DEFINITION == 0);
                let known = property.and_then(|property| Some((property, members.get(&property)?)));
                let Some((property, members)) = known else {
                    continue;
                };
                let owners: Vec<_> = self.owners(document, &occurrence.span).collect();
                let is_named = |card: SymbolId| {
                    let mut owners = owners.iter();
                    owners.any(|owner| named.contains(&(document, *owner, card)))
                };
                let length = |member: SymbolId| self.symbols[member].name().len();
                let by_name = (members.iter())
                    .filter(|(card, _)| is_named(*card))
                    .min_by_key(|(_, member)| length(*member));
                let written = || {
                    let (document, at) = self.symbols[property].definition?;
                    let at = &self.documents[document].occurrences[at].span;
                    let card = self.owners(document, at).next().flatten()?;
                    members.iter().find(|(of, _)| *of == card)
                };
                let only = || members.first().filter(|_| members.len() == 1);
                if let Some((_, member)) = by_name.or_else(written).or_else(only) {
                    told.push((at, *member));
                }
            }
            // What may be one of several records is named by a symbol of
            // each, which is one name of the member.
            let mut seen = HashSet::new();
            for (at, member) in told {
                let occurrence = &mut self.documents[document].occurrences[at];
                let first = seen.insert((occurrence.span.start(), member));
                occurrence.symbol = first.then_some(member);
            }
        }
    }

    /// The cards with members that each function of each document names,
    /// or, with none, the code of the document's own, but where it only
    /// passes a name on.
    fn cards_named(&self) -> HashSet<(usize, Option<SymbolId>, SymbolId)> {
        let mut named = HashSet::new();
        for (at, document) in self.documents.iter().enumerate() {
            for occurrence in &document.occurrences {
                let Some(card) = (occurrence.symbol)
                    .filter(|card| self.handed.contains_key(card))
                    .filter(|_| occurrence.roles & role::DEFINITION == 0)
                else {
                    continue;
                };
                for owner in self.owners(at, &occurrence.span) {
                    if owner.is_some() || !self.passes_on(at, occurrence) {
                        named.insert((at, owner, card));
                    }
                }
            }
        }
        named
    }
}
