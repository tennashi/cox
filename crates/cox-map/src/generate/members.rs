//! The types of the boxes that own code, found in the index, with their
//! fields and functions, and what each field's type names; and the
//! functions of those boxes that are of no type.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::code::{self, Role, SymbolId};
use super::conventions;
use super::text::{LONGEST, LONGEST_ALONE, doc_of, sig_of};
use super::{CardRec, FieldRec, FunctionRec, Map, What};
use crate::generated::{FUNCTION, ROUTE};
use crate::scip::symbol::{self, Suffix};
use crate::scip::{SymbolInformation, role};

/// A function of no type found: its symbol, the box that owns it, what its
/// card is of, and its document and line.
type Free<'a> = (SymbolId, &'a str, What, (usize, usize));

impl Map<'_, '_> {
    /// Finds the types of the boxes: those defined in a file a box owns.
    pub(super) fn find_types(&mut self) {
        let code = self.code;
        let mut defined: Vec<SymbolId> = (0..code.symbols.len())
            .filter(|&id| code.symbols[id].definition.is_some())
            .collect();
        defined.sort_by_key(|&id| code.symbols[id].text);
        for id in defined {
            let sym = &code.symbols[id];
            let Some((document, occurrence)) = sym.definition else {
                continue;
            };
            let line = code.documents[document].occurrences[occurrence]
                .span
                .start_line;
            if !sym.is_type || !sym.own || code.is_test(document, Some(id), Some(line)) {
                continue;
            }
            let Some(owner) = self.box_of_symbol(id) else {
                continue;
            };
            let chain: Vec<&str> = sym
                .parsed
                .iter()
                .flat_map(|parsed| &parsed.descriptors)
                .filter(|descriptor| descriptor.suffix == Suffix::Type)
                .map(|descriptor| descriptor.name.as_ref())
                .collect();
            let type_id = format!("{}/{}", sym.module, chain.join("."));
            if self.card_ids.contains_key(&type_id) {
                continue;
            }
            let index = self.cards.len();
            self.card_ids.insert(type_id.clone(), index);
            self.type_symbols.insert(id, index);
            if let Some((manager, package)) = sym.package() {
                self.by_name
                    .entry((manager, package, sym.name()))
                    .or_default()
                    .push(index);
            }
            self.cards.push(CardRec {
                id: type_id,
                name: sym.name().to_owned(),
                module: &sym.module,
                owner,
                what: What::Type(code::type_kind(sym.kind).unwrap_or("type")),
                document,
                line: line + 1,
                doc: doc_of(sym.info),
                fields: Vec::new(),
                functions: Vec::new(),
                names: BTreeSet::new(),
            });
        }
    }

    /// Finds the fields and functions of the map's types.
    pub(super) fn attach_members(&mut self) {
        let code = self.code;
        let mut defined: Vec<(usize, usize, usize, SymbolId)> = (0..code.symbols.len())
            .filter_map(|id| {
                let (document, occurrence) = code.symbols[id].definition?;
                let line = code.documents[document].occurrences[occurrence]
                    .span
                    .start_line;
                Some((document, line, occurrence, id))
            })
            .collect();
        defined.sort_unstable();
        for (document, line, occurrence, id) in defined {
            let sym = &code.symbols[id];
            let Some(role) = sym.role.filter(|_| sym.own && !sym.in_tests) else {
                continue;
            };
            let Some((index, mut implements)) = self.owner(id) else {
                continue;
            };
            if role == Role::Field {
                let span = code.documents[document].occurrences[occurrence]
                    .enclosing
                    .map_or((line, line), |span| {
                        let end = if span.one_line {
                            span.start_line
                        } else {
                            span.end_line
                        };
                        (span.start_line, end.max(span.start_line))
                    });
                self.cards[index].fields.push(FieldRec {
                    key: String::new(),
                    symbol: id,
                    name: sym.name().to_owned(),
                    sig: sig_of(sym.info, &code.documents[document].lines, line, LONGEST),
                    line: line + 1,
                    doc: doc_of(sym.info),
                    span,
                    to: Vec::new(),
                });
                continue;
            }
            if code.is_test(document, Some(id), Some(line)) {
                continue;
            }
            if implements.is_none() {
                implements = implemented(sym.info);
            }
            let function = self.function(id, (document, line), implements, LONGEST);
            self.cards[index].functions.push(function);
        }
        for index in 0..self.cards.len() {
            self.key_members(index);
        }
    }

    /// The function `id`, defined on `line` of `document`, with no key
    /// yet.
    fn function(
        &self,
        id: SymbolId,
        (document, line): (usize, usize),
        implements: Option<String>,
        longest: usize,
    ) -> FunctionRec {
        let sym = &self.code.symbols[id];
        FunctionRec {
            key: String::new(),
            disambiguator: sym.last().map_or("", |last| last.disambiguator).to_owned(),
            name: sym.name().to_owned(),
            implements,
            sig: sig_of(
                sym.info,
                &self.code.documents[document].lines,
                line,
                longest,
            ),
            line: line + 1,
            doc: doc_of(sym.info),
            symbol: id,
            document,
            calls: Vec::new(),
        }
    }

    /// Finds the functions of the boxes that are of no type: those a
    /// module itself holds, outside tests, and its routes. One inside
    /// another function stays that one's code (see
    /// [`code::Doc::functions`]), and one of an `impl` of a type the map
    /// has not is no module's.
    pub(super) fn find_free_functions(&mut self) {
        let mut found: BTreeMap<&str, Free> = BTreeMap::new();
        let mut lengths: HashMap<SymbolId, usize> = HashMap::new();
        for (document, doc) in self.code.documents.iter().enumerate() {
            let Some(owner) = self.box_of_file(doc.path) else {
                continue;
            };
            let of = |kind| move |spanned| (spanned, What::Function(kind));
            let functions = doc.functions.iter().map(of(FUNCTION));
            for (spanned, what) in functions.chain(doc.routes.iter().map(of(ROUTE))) {
                let id = spanned.symbol;
                if !self.is_free(id) {
                    continue;
                }
                let on = |line: usize| spanned.start <= line && line <= spanned.end;
                let named = doc.occurrences.iter().find(|occurrence| {
                    occurrence.symbol == Some(id)
                        && occurrence.roles & role::DEFINITION != 0
                        && on(occurrence.span.start_line)
                });
                let line = named.map_or(spanned.start, |named| named.span.start_line);
                let last = doc.lines.get(spanned.end).map_or("", String::as_str);
                if self.code.is_test(document, Some(id), Some(line))
                    || conventions::only_declared(doc.language, last)
                {
                    continue;
                }
                // Of several definitions, the longest: the signatures of
                // an overload come before the one that has the code.
                let length = spanned.end - spanned.start;
                if lengths.get(&id).is_none_or(|&longest| length > longest) {
                    lengths.insert(id, length);
                    let text = self.code.symbols[id].text;
                    found.insert(text, (id, owner, what, (document, line)));
                }
            }
        }
        for (id, owner, what, (document, line)) in found.into_values() {
            let sym = &self.code.symbols[id];
            let mut function = self.function(id, (document, line), None, LONGEST_ALONE);
            let mut key = format!("{}::{}", sym.module, function.name);
            if !function.disambiguator.is_empty() {
                key = format!("{key}({})", function.disambiguator);
            }
            let taken = |key: &String| {
                self.card_ids.contains_key(key)
                    || self.functions.contains_key(key)
                    || self.fields.contains_key(key)
            };
            let mut unique = key.clone();
            let mut count = 1;
            while taken(&unique) {
                count += 1;
                unique = format!("{key}#{count}");
            }
            function.key.clone_from(&unique);
            let index = self.cards.len();
            self.card_ids.insert(unique.clone(), index);
            self.functions.insert(unique.clone(), (index, 0));
            self.member_keys.insert(id, unique.clone());
            self.cards.push(CardRec {
                id: unique,
                name: function.name.clone(),
                module: &sym.module,
                owner,
                what,
                document,
                line: line + 1,
                doc: function.doc.clone(),
                fields: Vec::new(),
                functions: vec![function],
                names: BTreeSet::new(),
            });
        }
    }

    /// Whether the function `id` is of the project, right in a module, and
    /// of no type.
    fn is_free(&self, id: SymbolId) -> bool {
        let sym = &self.code.symbols[id];
        let before = sym.parsed.as_ref().and_then(|parsed| {
            let (_, before) = parsed.descriptors.split_last()?;
            Some(before)
        });
        sym.own
            && sym.role == Some(Role::Function)
            && self.key(id).is_none()
            && self.owner(id).is_none()
            && before.is_some_and(|before| {
                before
                    .iter()
                    .all(|descriptor| descriptor.suffix == Suffix::Namespace)
            })
    }

    /// Gives each member of a type a key of its own: the type's id, `.` or
    /// `::`, and its name, and for a function, what tells it from others
    /// of its name: the disambiguator of an overload, as `(+1)`, and, of
    /// several of a name, `#` and the trait each implements; then, of any
    /// still alike, `#2`, `#3` in order.
    fn key_members(&mut self, index: usize) {
        let ty = &mut self.cards[index];
        let mut taken = HashSet::new();
        let mut unique = |key: String| {
            let mut unique = key.clone();
            let mut count = 1;
            while !taken.insert(unique.clone()) {
                count += 1;
                unique = format!("{key}#{count}");
            }
            unique
        };
        for field in &mut ty.fields {
            field.key = unique(format!("{}.{}", ty.id, field.name));
        }
        let mut named: HashMap<(String, String), usize> = HashMap::new();
        for function in &ty.functions {
            *named
                .entry((function.name.clone(), function.disambiguator.clone()))
                .or_default() += 1;
        }
        for function in &mut ty.functions {
            let mut key = format!("{}::{}", ty.id, function.name);
            if !function.disambiguator.is_empty() {
                key = format!("{key}({})", function.disambiguator);
            }
            let shared = named[&(function.name.clone(), function.disambiguator.clone())] > 1;
            if let Some(trait_) = function.implements.as_ref().filter(|_| shared) {
                key = format!("{key}#{trait_}");
            }
            function.key = unique(key);
        }
        for (at, field) in ty.fields.iter().enumerate() {
            self.member_keys.insert(field.symbol, field.key.clone());
            self.fields.insert(field.key.clone(), (index, at));
        }
        for (at, function) in ty.functions.iter().enumerate() {
            self.member_keys
                .insert(function.symbol, function.key.clone());
            self.functions.insert(function.key.clone(), (index, at));
        }
    }

    /// Finds the nodes each field's declaration names: a type or a
    /// function of no type of its own box, or another box.
    pub(super) fn find_field_targets(&mut self) {
        let mut all = Vec::new();
        for (index, ty) in self.cards.iter().enumerate() {
            let mut by_line: BTreeMap<usize, BTreeSet<SymbolId>> = BTreeMap::new();
            for occurrence in &self.code.documents[ty.document].occurrences {
                if let Some(id) = occurrence.symbol
                    && occurrence.roles & role::DEFINITION == 0
                    && self.code.symbols[id].own
                {
                    by_line
                        .entry(occurrence.span.start_line)
                        .or_default()
                        .insert(id);
                }
            }
            for (at, field) in ty.fields.iter().enumerate() {
                let mut to = BTreeSet::new();
                for &id in by_line
                    .range(field.span.0..=field.span.1)
                    .flat_map(|(_, ids)| ids)
                {
                    if let Some(other) = self.card_named(id) {
                        if other != index {
                            let other = &self.cards[other];
                            to.insert(if other.owner == ty.owner {
                                other.id.clone()
                            } else {
                                other.owner.to_owned()
                            });
                        }
                    } else if let Some(owner) = self.box_of_symbol(id)
                        && owner != ty.owner
                    {
                        to.insert(owner.to_owned());
                    }
                }
                all.push((index, at, to.into_iter().collect()));
            }
        }
        for (index, at, to) in all {
            self.cards[index].fields[at].to = to;
        }
    }
}

/// The trait or interface a method implements, by the index's
/// relationships: the last type in the symbol it implements.
fn implemented(info: Option<&SymbolInformation>) -> Option<String> {
    let relationship = info?
        .relationships
        .iter()
        .find(|relationship| relationship.is_implementation)?;
    let parsed = symbol::parse(&relationship.symbol)?;
    let before = &parsed.descriptors[..parsed.descriptors.len().saturating_sub(1)];
    before
        .iter()
        .rev()
        .find(|descriptor| descriptor.suffix == Suffix::Type)
        .map(|descriptor| descriptor.name.clone().into_owned())
}
