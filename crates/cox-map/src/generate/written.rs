//! Where the code of each function of the map is written, and what of the
//! map it names, for a page to show the code with what it leads to.

use std::collections::HashMap;
use std::sync::Arc;

use super::Map;
use super::code::{Doc, Spanned, SymbolId};
use crate::generated::{Name, Written};
use crate::scip::{Encoding, Span, role};

/// The names of a file that lead to a card or a member of the map, each
/// after where it starts, as the index counts it, in the file's order.
type Names = Vec<((usize, usize), Name)>;

impl Map<'_, '_> {
    /// Finds the code of each function of the map: of a plain one, or a
    /// method, the lines it spans; of a route, from where it is registered;
    /// of a binding, from its name; and of a member handed out, from its
    /// name in the record.
    pub(super) fn read_written(&mut self) {
        let code = self.code;
        let handed = code.handed.values().flatten();
        let handed: HashMap<SymbolId, Span> = handed
            .map(|handed| (handed.symbol, handed.member.written))
            .collect();
        let mut keys: HashMap<SymbolId, Arc<str>> = HashMap::new();
        let mut read: HashMap<usize, (HashMap<SymbolId, Span>, Names)> = HashMap::new();
        let mut found = Vec::new();
        for (index, card) in self.cards.iter().enumerate() {
            for (at, function) in card.functions.iter().enumerate() {
                let document = &code.documents[function.document];
                let (spans, names) = read.entry(function.document).or_insert_with(|| {
                    let names = self.names(function.document, &mut keys);
                    (spans(document), names)
                });
                let span = handed.get(&function.symbol);
                if let Some(span) = span.or_else(|| spans.get(&function.symbol)) {
                    let written = written(document, span, names, &function.key);
                    found.push((index, at, written));
                }
            }
        }
        for (index, at, written) in found {
            self.cards[index].functions[at].code = Some(written);
        }
    }

    /// The names of the document at `at` that lead somewhere on the map,
    /// none over another: none where the index does not hold its text,
    /// which where they are is counted by. `keys` has the keys met so far,
    /// each once.
    fn names(&self, at: usize, keys: &mut HashMap<SymbolId, Arc<str>>) -> Names {
        let document = &self.code.documents[at];
        let mut names = Names::new();
        for occurrence in &document.occurrences {
            let span = &occurrence.span;
            let (Some(id), Some(line)) = (occurrence.symbol, document.lines.get(span.start_line))
            else {
                continue;
            };
            if occurrence.roles & role::DEFINITION != 0 || span.start_line != span.end_line {
                continue;
            }
            let Some(key) = self.key(id) else {
                continue;
            };
            let writes = self.fields.contains_key(key)
                && (self.code).writes(at, occurrence, self.code.after(at, span));
            let key = keys.entry(id).or_insert_with(|| Arc::from(key));
            let column = |character| {
                let byte = document.encoding.byte(line, character);
                number(Encoding::Utf16.character(line, byte))
            };
            let name = Name {
                line: number(span.start_line + 1),
                from: column(span.start_character),
                to: column(span.end_character),
                key: Arc::clone(key),
                writes,
            };
            if name.from < name.to {
                names.push((span.start(), name));
            }
        }
        names.sort_by_key(|(start, name)| (*start, name.to));
        names.dedup_by(|(_, next), (_, name)| next.line == name.line && next.from < name.to);
        names
    }
}

/// The code of each function `document` has, by its symbol: the longest of
/// several definitions, as the signatures of an overload come before the
/// one that has the code.
fn spans(document: &Doc<'_>) -> HashMap<SymbolId, Span> {
    let mut longest: HashMap<SymbolId, Spanned> = HashMap::new();
    for &spanned in &document.functions {
        let length = |spanned: &Spanned| spanned.end - spanned.start;
        let kept = longest.entry(spanned.symbol).or_insert(spanned);
        if length(&spanned) > length(kept) {
            *kept = spanned;
        }
    }
    let lines = |spanned: Spanned| Span::between((spanned.start, 0), (spanned.end, usize::MAX));
    let functions = (longest.into_iter()).map(|(id, spanned)| (id, lines(spanned)));
    let routes = document.routes.iter().zip(document.registered);
    let routes = routes.map(|(spanned, route)| {
        let span = Span::between(route.registered.start(), route.code.end());
        (spanned.symbol, span)
    });
    let bindings = document.bindings.iter().filter_map(|(id, binding)| {
        let end = binding.code?.end();
        Some((*id, Span::between(binding.named.start(), end)))
    });
    functions.chain(routes).chain(bindings).collect()
}

/// What `document` has at `span`, the code of the function keyed `own`,
/// with those of `names`, the document's, that are in it and lead away from
/// the function.
fn written(document: &Doc<'_>, span: &Span, names: &Names, own: &str) -> Written {
    let place = |at: (usize, usize)| names.partition_point(|(start, _)| *start < at);
    let names = &names[place(span.start())..place(span.end())];
    let last = document.lines.len().checked_sub(1).unwrap_or(usize::MAX);
    Written {
        from: number(span.start_line + 1),
        to: number(span.end_line.min(last) + 1),
        names: (names.iter())
            .filter(|(_, name)| *name.key != *own)
            .map(|(_, name)| name.clone())
            .collect(),
    }
}

/// `count` of lines or columns, of which no file has more than fit.
fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}
