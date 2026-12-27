//! Every reference the index has, read once: where each type and member
//! is used, and what each function calls.

use super::Map;
use super::code::{Role, SymbolId};
use crate::map::generated::{Call, CallKind, Use};
use crate::scip::role;

impl Map<'_, '_> {
    /// Reads every reference once: where each type and member is used,
    /// outside imports.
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
                let function = self.inner(&doc.functions, line);
                let module = function.map_or(doc.module.as_str(), |function| {
                    code.symbols[function].module.as_str()
                });
                let test = code.is_test(document, function, Some(line))
                    || occurrence.roles & role::TEST != 0;
                if function.is_none() && code.is_import(document, occurrence) {
                    continue;
                }
                let Some(key) = self.key(id).map(str::to_owned) else {
                    continue;
                };
                let Some((within, declaration, function)) = self.within(document, line, function)
                else {
                    continue;
                };
                let writes =
                    code.writes(document, occurrence, code.after(document, &occurrence.span));
                let node = match &function {
                    Some(function) => self.key_type(function),
                    None => self.box_of_file(doc.path).map(str::to_owned),
                };
                self.uses.entry(key).or_default().push(Use {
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
                let ty = &self.types[index];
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

    /// Finds what each function of the map calls, and the fields it uses.
    pub(super) fn read_calls(&mut self) {
        let code = self.code;
        let mut all = Vec::new();
        for (index, ty) in self.types.iter().enumerate() {
            for (at, function) in ty.functions.iter().enumerate() {
                let (start, end) = function.span;
                let document = function.document;
                let mut calls: Vec<(SymbolId, Call)> = Vec::new();
                for occurrence in &code.documents[document].occurrences {
                    let line = occurrence.span.start_line;
                    let Some(id) = occurrence.symbol else {
                        continue;
                    };
                    let sym = &code.symbols[id];
                    if occurrence.roles & role::DEFINITION != 0
                        || !sym.own
                        || line < start
                        || line > end
                        || id == function.symbol
                    {
                        continue;
                    }
                    let is_function = sym.role == Some(Role::Function);
                    let owner = if sym.role == Some(Role::Field) {
                        self.owner(id)
                    } else {
                        None
                    };
                    if !is_function && owner.is_none() {
                        continue;
                    }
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
                        call.writes |= code.writes(
                            document,
                            occurrence,
                            code.after(document, &occurrence.span),
                        );
                    }
                }
                let mut calls: Vec<Call> = calls.into_iter().map(|(_, call)| call).collect();
                calls.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.name.cmp(&b.name)));
                all.push((index, at, calls));
            }
        }
        for (index, at, calls) in all {
            self.types[index].functions[at].calls = calls;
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
            Some(key) => self.key_type(key),
            None => self.box_of_symbol(id).map(str::to_owned),
        };
        let name = match owner {
            Some(owner) if !is_function => {
                format!(
                    "{}.{}",
                    self.types[owner].name,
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
