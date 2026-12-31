//! Where the code of each function and each type of the map is written, and
//! what of the map it names, for a page to show the code with what it leads
//! to.
//!
//! A type's code is where it is defined and where its functions are, which
//! may be far apart: its excerpts are those lines, and around a function's
//! those that say what it is under, as the `impl` it is in, which no index
//! tells: the indentation does, the same for every language (see
//! [`excerpts`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::Map;
use super::code::{Doc, Spanned, SymbolId};
use crate::generated::{Excerpt, Name, Written};
use crate::scip::{Encoding, Span, role};

/// The names of a file that lead to a card or a member of the map, each
/// after where it starts, as the index counts it, in the file's order.
type Names = Vec<((usize, usize), Name)>;

/// Lines of a file, the first and the last, both in, from 0.
type Lines = (usize, usize);

/// The lines of one file that are of a type: those of its definitions, and
/// those of its functions.
#[derive(Default)]
struct Parts {
    defined: Vec<Lines>,
    functions: Vec<Lines>,
}

/// The most lines above a function, down to it, that what it is under may
/// open at, and the most above that one that are taken for its head: enough
/// for the constants an `impl` starts with, and for its documentation, its
/// attributes and its bounds. A blank line ends the head, which some code
/// has none of.
const UNDER_MOST: usize = 20;
/// The most lines between two excerpts that are shown with them: to say
/// that they are left out takes about as much room.
const GAP_MOST: usize = 3;

/// What is read of the files, each once.
#[derive(Default)]
struct Read {
    /// The code of the functions of each document (see [`spans`]), and its
    /// names.
    documents: HashMap<usize, (HashMap<SymbolId, Span>, Names)>,
    /// The keys the names lead to.
    keys: HashMap<SymbolId, Arc<str>>,
}

impl Map<'_, '_> {
    /// Finds the code of each function of the map: of a plain one, or a
    /// method, the lines it spans; of a route, from where it is registered;
    /// of a binding, from its name; and of a member handed out, from its
    /// name in the record. Then finds that of each type.
    pub(super) fn read_written(&mut self) {
        let code = self.code;
        let handed = code.handed.values().flatten();
        let handed: HashMap<SymbolId, Span> = handed
            .map(|handed| (handed.symbol, handed.member.written))
            .collect();
        let mut read = Read::default();
        let mut found = Vec::new();
        for (index, card) in self.cards.iter().enumerate() {
            for (at, function) in card.functions.iter().enumerate() {
                let document = &code.documents[function.document];
                let (spans, names) = self.document(function.document, &mut read);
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
        self.read_types(&mut read);
    }

    /// Finds the code of each type of the map: of each place it is defined,
    /// tests aside, and of its functions.
    fn read_types(&mut self, read: &mut Read) {
        let code = self.code;
        // By the type's card, then by the document.
        let mut types: BTreeMap<usize, BTreeMap<usize, Parts>> = BTreeMap::new();
        for (at, document) in code.documents.iter().enumerate() {
            for spanned in &document.types {
                let Some(&index) = self.type_symbols.get(&spanned.symbol) else {
                    continue;
                };
                if !code.is_test(at, Some(spanned.symbol), Some(spanned.start)) {
                    let parts = types.entry(index).or_default().entry(at).or_default();
                    parts.defined.push((spanned.start, spanned.end));
                }
            }
        }
        for (index, mut files) in types {
            let card = &self.cards[index];
            for function in &card.functions {
                let (spans, _) = self.document(function.document, read);
                if let Some(span) = spans.get(&function.symbol) {
                    let parts = files.entry(function.document).or_default();
                    parts.functions.push((span.start_line, span.end_line));
                }
            }
            let mut found: Vec<(usize, Lines)> = Vec::new();
            for (at, parts) in files {
                let excerpts = excerpts(&code.documents[at].lines, &parts);
                found.extend(excerpts.into_iter().map(|lines| (at, lines)));
            }
            let (home, line) = (card.document, card.line - 1);
            found.sort_by_key(|&(at, (start, end))| {
                let defines = at == home && start <= line && line <= end;
                (!defines, at != home, at, start)
            });
            let found = found.into_iter().map(|(at, (start, end))| {
                let document = &code.documents[at];
                let (_, names) = self.document(at, read);
                let span = Span::between((start, 0), (end, usize::MAX));
                Excerpt {
                    file: document.path.to_owned(),
                    written: written(document, &span, names, &card.id),
                }
            });
            self.cards[index].code = found.collect();
        }
    }

    /// What `read` has of the document at `at`, reading it the first time.
    fn document<'r>(&self, at: usize, read: &'r mut Read) -> &'r (HashMap<SymbolId, Span>, Names) {
        let Read { documents, keys } = read;
        let document = &self.code.documents[at];
        (documents.entry(at)).or_insert_with(|| (spans(document), self.names(at, keys)))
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

/// The excerpts of `parts`, the lines of a type in a file whose lines are
/// `lines`, in their order: its definitions, and its functions, each of
/// those in none of its definitions with what is [`around`] it; one of what
/// overlaps, or has few lines between.
fn excerpts(lines: &[String], parts: &Parts) -> Vec<Lines> {
    let held = |&&(start, end): &&Lines| {
        let mut defined = parts.defined.iter();
        defined.any(|&(from, to)| from <= start && end <= to)
    };
    let functions = parts.functions.iter().filter(|function| !held(function));
    let functions = functions.map(|&function| around(lines, function));
    let mut all: Vec<Lines> = parts.defined.iter().copied().chain(functions).collect();
    all.sort_unstable();
    let mut joined: Vec<Lines> = Vec::new();
    for (start, end) in all {
        match joined.last_mut() {
            Some(last) if start <= last.1 + 1 + GAP_MOST => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    joined
}

/// The lines `start` to `end` of `lines`, those of a function, with those of
/// what it is under, where that is right before it, as
/// `impl Display for Cart {` with its documentation and its bounds, and the
/// line that closes that, where it is right after it. What only follows the
/// function, as the next statement does where nothing closes, is not of it.
fn around(lines: &[String], (start, end): Lines) -> Lines {
    // None of a blank line, nor of one that is not there.
    let depth = |at: usize| {
        let line = lines.get(at)?;
        let text = line.trim_start();
        (!text.is_empty()).then(|| line.len() - text.len())
    };
    let Some(own) = depth(start) else {
        return (start, end);
    };
    let mut above = (start.saturating_sub(UNDER_MOST)..start).rev();
    let opens = above.find(|&at| depth(at).is_some_and(|depth| depth < own));
    let head = opens.map(|opens| {
        let of_it = |at: &usize| depth(*at) >= depth(opens) && !ends(&lines[*at]);
        let above = (opens.saturating_sub(UNDER_MOST)..opens).rev();
        above.take_while(of_it).last().unwrap_or(opens)
    });
    let closed = depth(end + 1).is_some_and(|depth| depth < own) && closes(&lines[end + 1]);
    (head.unwrap_or(start), end + usize::from(closed))
}

/// Whether `line` is the last of a statement or a block, so that what comes
/// after it is another.
fn ends(line: &str) -> bool {
    let line = line.trim();
    line == "end" || line.ends_with([';', '}'])
}

/// Whether `line` only closes what was opened before it.
fn closes(line: &str) -> bool {
    let line = line.trim();
    line == "end" || line.trim_matches([')', ']', '}', ';', ',']).is_empty()
}

/// What `document` has at `span`, the code of the function or the type
/// keyed `own`, with those of `names`, the document's, that are in it and
/// lead away from that.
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
