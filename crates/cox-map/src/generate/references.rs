//! Every reference the index has, read once: where each type and member
//! is used, and what each function calls. A place is the code of one
//! function, the innermost around it that is no other's code, but for
//! what routes share, which is each one's (see
//! [`super::code::Code::owners`]).

use std::collections::{BTreeSet, HashMap};

use super::Map;
use super::code::{Role, SymbolId};
use crate::generated::{Call, CallKind, Use};
use crate::scip::{Span, role};

impl Map<'_, '_> {
    /// Reads every reference once for each whose code it is: where each
    /// type and member is used, outside imports.
    pub(super) fn read_references(&mut self) {
        let code = self.code;
        for (document, doc) in code.documents.iter().enumerate() {
            for occurrence in &doc.occurrences {
                let Some(id) = occurrence.symbol else {
                    continue;
                };
                if occurrence.roles & role::DEFINITION != 0 || !code.symbols[id].own {
                    continue;
                }
                let line = occurrence.span.start_line;
                let Some(key) = self.key(id).map(str::to_owned) else {
                    continue;
                };
                for function in code.owners(document, &occurrence.span) {
                    let module = function.map_or(doc.module.as_str(), |function| {
                        code.symbols[function].module.as_str()
                    });
                    let test = code.is_test(document, function, Some(line))
                        || occurrence.roles & role::TEST != 0;
                    if function.is_none() && code.passes_on(document, occurrence) {
                        continue;
                    }
                    let within = self.within(document, line, function);
                    let Some((within, declaration, function)) =
                        within.or_else(|| self.within_module(document, &key))
                    else {
                        continue;
                    };
                    let writes =
                        code.writes(document, occurrence, code.after(document, &occurrence.span));
                    let node = match &function {
                        Some(function) => self.key_card(function),
                        None => self.box_of_file(doc.path).map(str::to_owned),
                    };
                    self.uses.entry(key.clone()).or_default().push(Use {
                        file: doc.path.to_owned(),
                        line: line + 1,
                        within,
                        declaration,
                        function,
                        module: module.to_owned(),
                        node,
                        test,
                        writes,
                    });
                }
            }
        }
    }

    /// What a use at `line` of `document` is in: the function's name, or
    /// the type's and the field's whose declaration it is in; whether it is
    /// a declaration; and the key of the function, if it is a function of
    /// the map. Nothing when it is in neither.
    pub(super) fn within(
        &self,
        document: usize,
        line: usize,
        function: Option<SymbolId>,
    ) -> Option<(String, bool, Option<String>)> {
        if let Some(function) = function {
            let key = self
                .member_keys
                .get(&function)
                .filter(|key| self.functions.contains_key(*key))
                .cloned();
            return Some((self.short(function, false), false, key));
        }
        let ty = self.inner(&self.code.documents[document].types, line)?;
        let (name, field) = match self.type_symbols.get(&ty) {
            Some(&index) => {
                let ty = &self.cards[index];
                let field = ty
                    .fields
                    .iter()
                    .find(|field| field.span.0 <= line && line <= field.span.1);
                (ty.name.clone(), field.map(|field| field.name.as_str()))
            }
            None => (self.code.symbols[ty].name().to_owned(), None),
        };
        let within = match field {
            Some(field) => format!("{name}.{field}"),
            None => name,
        };
        Some((within, true, None))
    }

    /// What a use of `key` that is in no function and no type of `document`
    /// is in, as [`Self::within`] says it: of a function of no type, or a
    /// member of its card, the file, whose own code calls it, or hands it
    /// on, as it is loaded. Nothing of anything else.
    fn within_module(&self, document: usize, key: &str) -> Option<(String, bool, Option<String>)> {
        let card = *self.card_ids.get(&self.key_card(key)?)?;
        let path = self.code.documents[document].path;
        let name = path.rsplit('/').next().unwrap_or(path);
        (self.cards[card].what.is_function()).then(|| (name.to_owned(), false, None))
    }

    /// Finds what each function of the map calls, and the fields it uses;
    /// and of a function of no type, all it names. The code of a card's
    /// member is the card's, and what it calls is the member's too.
    pub(super) fn read_calls(&mut self) {
        let code = self.code;
        let mut members: HashMap<usize, Vec<(&Span, SymbolId)>> = HashMap::new();
        for handed in code.handed.values().flatten() {
            if let Some(span) = &handed.member.code {
                let members = members.entry(handed.document).or_default();
                members.push((span, handed.symbol));
            }
        }
        let mut calls: HashMap<(usize, SymbolId), Vec<(SymbolId, Call)>> = HashMap::new();
        let mut names: HashMap<(usize, SymbolId), BTreeSet<SymbolId>> = HashMap::new();
        for (document, doc) in code.documents.iter().enumerate() {
            for occurrence in &doc.occurrences {
                let line = occurrence.span.start_line;
                let Some(id) = occurrence.symbol else {
                    continue;
                };
                let sym = &code.symbols[id];
                if occurrence.roles & role::DEFINITION != 0 || !sym.own {
                    continue;
                }
                let functions = code.owners(document, &occurrence.span).flatten();
                let around = members.get(&document).into_iter().flatten();
                let around = around.filter(|(code, _)| code.holds(&occurrence.span));
                let around = around.map(|&(_, member)| member);
                for function in functions
                    .chain(around)
                    .filter(|function| *function != id && self.member_keys.contains_key(function))
                {
                    names.entry((document, function)).or_default().insert(id);
                    let is_function = sym.role == Some(Role::Function);
                    let owner = if sym.role == Some(Role::Field) {
                        self.owner(id)
                    } else {
                        None
                    };
                    if !is_function && owner.is_none() {
                        continue;
                    }
                    let calls = calls.entry((document, function)).or_default();
                    let at = if let Some(at) = calls.iter().position(|(seen, _)| *seen == id) {
                        at
                    } else {
                        let owner = owner.map(|(index, _)| index);
                        calls.push((id, self.call(id, is_function, owner, line)));
                        calls.len() - 1
                    };
                    let call = &mut calls[at].1;
                    call.count += 1;
                    if !is_function && occurrence.span.one_line {
                        let after = code.after(document, &occurrence.span);
                        call.writes |= code.writes(document, occurrence, after);
                    }
                }
            }
        }
        for card in &mut self.cards {
            for function in &mut card.functions {
                let at = (function.document, function.symbol);
                let calls = calls.remove(&at).unwrap_or_default();
                let mut calls: Vec<Call> = calls.into_iter().map(|(_, call)| call).collect();
                calls.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.name.cmp(&b.name)));
                function.calls = calls;
                if card.id == function.key && card.what.is_function() {
                    card.names = names.remove(&at).unwrap_or_default();
                }
            }
        }
    }

    /// A call to `id` first named on `line`, of the type `owner` if it is
    /// a field.
    pub(super) fn call(
        &self,
        id: SymbolId,
        is_function: bool,
        owner: Option<usize>,
        line: usize,
    ) -> Call {
        let key = self
            .member_keys
            .get(&id)
            .filter(|key| self.functions.contains_key(*key) || self.fields.contains_key(*key))
            .cloned();
        let node = match &key {
            Some(key) => self.key_card(key),
            None => self.box_of_symbol(id).map(str::to_owned),
        };
        let name = match owner {
            Some(owner) if !is_function => {
                format!(
                    "{}.{}",
                    self.cards[owner].name,
                    self.code.symbols[id].name()
                )
            }
            _ => self.short(id, true),
        };
        Call {
            kind: if is_function {
                CallKind::Function
            } else {
                CallKind::Field
            },
            name,
            key,
            node,
            line: line + 1,
            count: 0,
            writes: false,
        }
    }
}
