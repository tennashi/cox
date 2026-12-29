//! What the syntax of the files tells beside their index, of what the
//! index has no symbol of, or none that tells whose it is. It is told in
//! the index's own terms, as symbols and spans, so that the map reads one
//! code (see [`super::code::Code::read`]).

mod bindings;
mod passes;
mod values;

use std::collections::HashMap;

pub(super) use self::bindings::Binding;
use self::bindings::Record;
pub(super) use self::values::Member;
use self::values::Values;
use super::routes::source::Files;
use super::routes::{self, Registered};
use crate::scip::{Index, Span};

/// What the syntax of a file tells.
pub(super) struct Told<'a> {
    pub registered: Registered,
    /// What it binds, or passes on of a package, that has a card.
    pub bindings: Vec<Binding>,
    /// The members of those, and of its functions that hand some out.
    pub records: Vec<Record<'a>>,
    /// The lines that only pass names on.
    pub passes: Vec<Span>,
    /// The symbols of names it imports, each with the one made for what the
    /// name stands for.
    pub renamed: HashMap<&'a str, String>,
}

/// What the syntax of each file of `index` tells, in the order they have
/// there.
pub(super) fn read(index: &Index) -> Vec<Told<'_>> {
    let files = Files::of(index);
    let registered = routes::find(&files);
    let values = Values::new(&files, &registered);
    // By path, so that the order the indexer wrote them in makes no
    // difference to what each value is taken to hold.
    let mut order: Vec<usize> = (0..index.documents.len()).collect();
    order.sort_by_key(|&at| &index.documents[at].relative_path);
    let mut bound: Vec<_> = order.iter().map(|_| None).collect();
    for at in order {
        bound[at] = bindings::find(&files, &values, at);
    }
    let made = bound.iter().enumerate().filter_map(|(at, bound)| {
        let made = &bound.as_ref()?.made;
        (!made.is_empty()).then(|| (at, made.clone()))
    });
    let passes = passes::find(&files, &values, &made.collect());
    let told = registered.into_iter().zip(bound).zip(passes);
    let told = told.map(|((registered, bound), passes)| {
        let mut bound = bound.unwrap_or_default();
        for (binding, record) in passes.packages {
            bound.bindings.push(binding);
            bound.records.extend(record);
        }
        let mut renamed = passes.renamed;
        renamed.extend(bound.renamed);
        Told {
            registered,
            bindings: bound.bindings,
            records: bound.records,
            passes: passes.spans,
            renamed,
        }
    });
    told.collect()
}
