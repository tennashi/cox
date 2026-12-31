//! Generating what the code gives of a map: from the map's boxes, as they
//! are placed (see [`Boxes`]), and the index of the project's code, which
//! an indexer writes, everything below the boxes that own code.
//!
//! A box owns the code of the files it owns, and the map reads, from the
//! index:
//!
//! - the types each box owns, with their fields and functions, and its
//!   functions that are of no type, among them the routes a program
//!   registers (see `routes.rs`) and what a module binds to what holds
//!   functions (see `syntax/bindings.rs`), with the members of what each holds
//!   or hands out (see `syntax/values.rs`), where each is used, what each
//!   function calls, and where its code and that of each type is;
//! - inside each box that owns types or such functions and sits in a
//!   level, a level of those: a line between two of them where a field of
//!   a type, or the function of no type, names the other, and one to each
//!   box around, from the one that names it most, or that it names most;
//!   and the lines of the box that none of them carries on, to its
//!   edge; of a box that several boxes hold, or that is inside one, such
//!   a level under each holder, of the same cards with what is around the
//!   box there;
//! - for each driver the top names, what it sets working (see
//!   `slices.rs`): the map drawn again with only that, each level closed
//!   up over what is left out, and the types of each box that shows some
//!   of them alone placed anew.
//!
//! It reads the index as SCIP defines it, the same for every language,
//! but for the few conventions it holds to where the index does not say,
//! all in `conventions.rs`. The same index and boxes give the same,
//! byte for byte.

mod code;
mod conventions;
mod handed;
mod inside;
mod kept;
mod layout;
mod members;
mod references;
mod routes;
mod slices;
mod structure;
mod syntax;
mod text;
mod written;

use std::collections::{BTreeMap, BTreeSet, HashMap};

pub use self::structure::{File, Reference, Structure};

use self::code::{Code, SymbolId, under};
use super::boxes::{self, Boxes, Opened, Sits};
use super::generated::{
    By, Call, Excerpt, Field, FreeFunction, Function, Level, Line, Node, NodeKind, Slice, Top,
    Type, Use, Written,
};
use crate::scip::Index;
use crate::scip::symbol::Suffix;

/// What the code gives of a map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The types of the boxes that own code, by id.
    pub types: BTreeMap<String, Type>,
    /// The functions of those boxes that are of no type, by id.
    pub functions: BTreeMap<String, FreeFunction>,
    /// A node for each of those types and functions, by its id.
    pub nodes: BTreeMap<String, Node>,
    /// The level inside each box that owns such code and sits in
    /// one level, by the box.
    pub levels: BTreeMap<String, Level>,
    /// The levels inside each box that owns such code and that several
    /// boxes hold, or that is inside such a box, by the box, then
    /// by the holder (see [`Boxes::shared`]): the same cards under each,
    /// placed and wired with what is around the box there. Such a box
    /// has none in `levels`.
    pub shared: BTreeMap<String, BTreeMap<String, Level>>,
    /// What each driver of the top sets working, in the top's order.
    pub slices: Vec<Slice>,
    /// How the code is laid out, whatever the boxes.
    pub structure: Structure,
}

/// What the code `index` has gives of the map of `boxes`. The files the
/// boxes own are from the folder `files_from` of the index's paths, with
/// a `/` after it, as `directories/cox/` for a map a repository of the
/// project keeps, or empty: a file outside it is none of theirs. The
/// text of a file is what the index holds of it.
///
/// `boxes` pass [`Boxes::check`]: no node of them is inside itself.
#[must_use]
pub fn generate(index: &Index, boxes: &Boxes, files_from: &str) -> Found {
    let told = syntax::read(index);
    let code = Code::read(index, &told);
    let mut map = Map::new(&code, boxes, files_from);
    map.find_types();
    map.attach_members();
    map.find_free_functions();
    map.read_references();
    map.read_calls();
    map.find_field_targets();
    map.read_written();
    map.into_found()
}

/// What has a card in the level inside its box, as it is found: a type,
/// or a function of no type, which is the first of its functions, keyed by
/// its id, before those of the record it holds or hands out.
struct CardRec<'c> {
    id: String,
    name: String,
    module: &'c str,
    owner: &'c str,
    what: What,
    document: usize,
    line: usize,
    doc: String,
    fields: Vec<FieldRec>,
    functions: Vec<FunctionRec>,
    /// Of a function of no type, the symbols all its code names.
    names: BTreeSet<SymbolId>,
    /// Of a type, its code.
    code: Vec<Excerpt>,
}

/// What a card is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// A type, by what kind of type it is.
    Type(&'static str),
    /// A function of no type, by what kind of function it is.
    Function(&'static str),
}

impl What {
    fn is_function(self) -> bool {
        matches!(self, Self::Function(_))
    }
}

impl CardRec<'_> {
    /// What it and its members are named by, each once.
    fn keys(&self) -> impl Iterator<Item = &str> {
        let fields = self.fields.iter().map(|field| field.key.as_str());
        let functions = self.functions.iter().map(|function| function.key.as_str());
        let members = fields.chain(functions).filter(|key| *key != self.id);
        std::iter::once(self.id.as_str()).chain(members)
    }
}

struct FieldRec {
    /// Its key, once all of its card's members are found.
    key: String,
    symbol: SymbolId,
    document: usize,
    name: String,
    sig: String,
    line: usize,
    doc: String,
    /// The lines its definition spans.
    span: (usize, usize),
    to: Vec<String>,
}

struct FunctionRec {
    key: String,
    /// What its symbol tells it from others of its name by, as an
    /// overload's `+1`.
    disambiguator: String,
    name: String,
    implements: Option<String>,
    sig: String,
    line: usize,
    doc: String,
    symbol: SymbolId,
    document: usize,
    calls: Vec<Call>,
    code: Option<Written>,
}

/// Levels as they are drawn, each by where it opens (see [`Opened`]): in
/// `levels` by its node, or, under a holder, in `shared`, by its node and
/// the holder.
#[derive(Clone, Debug, Default)]
struct Levels {
    levels: BTreeMap<String, Level>,
    shared: BTreeMap<String, BTreeMap<String, Level>>,
}

impl Levels {
    fn get(&self, at: Opened<'_>) -> Option<&Level> {
        match at.holder {
            Some(holder) => self.shared.get(at.node)?.get(holder),
            None => self.levels.get(at.node),
        }
    }

    fn get_mut(&mut self, at: Opened<'_>) -> Option<&mut Level> {
        match at.holder {
            Some(holder) => self.shared.get_mut(at.node)?.get_mut(holder),
            None => self.levels.get_mut(at.node),
        }
    }

    fn insert(&mut self, at: Opened<'_>, level: Level) {
        let levels = match at.holder {
            Some(_) => self.shared.entry(at.node.to_owned()).or_default(),
            None => &mut self.levels,
        };
        levels.insert(at.holder.unwrap_or(at.node).to_owned(), level);
    }

    fn iter(&self) -> impl Iterator<Item = (Opened<'_>, &Level)> {
        boxes::opened(&self.levels, &self.shared)
    }

    /// Each level with each node it places.
    fn placed(&self) -> impl Iterator<Item = (Opened<'_>, &str)> {
        self.iter().flat_map(|(at, level)| {
            let parts = level.parts.keys();
            parts.map(move |part| (at, part.as_str()))
        })
    }
}

/// The map as it is drawn (see [`Map::drawn`]).
struct Drawn {
    top: Vec<Line>,
    levels: Levels,
}

/// The map as it is generated.
struct Map<'c, 'a> {
    code: &'c Code<'a>,
    boxes: &'c Boxes,
    /// The files and folders owned, each with the box that owns it.
    owned: Vec<(&'c str, &'c str)>,
    /// The folder the files owned are from (see [`generate`]).
    files_from: &'c str,
    /// Where each box sits: in every level of boxes that places it.
    sits: Sits<'c>,
    cards: Vec<CardRec<'c>>,
    card_ids: HashMap<String, usize>,
    type_symbols: HashMap<SymbolId, usize>,
    /// The key of each member of a card of the map, and of each function
    /// of no type that has one, by its symbol.
    member_keys: HashMap<SymbolId, String>,
    functions: HashMap<String, (usize, usize)>,
    fields: HashMap<String, (usize, usize)>,
    /// The types of the map, by their package and name.
    by_name: HashMap<(&'c str, &'c str, &'c str), Vec<usize>>,
    /// Where each type and member is named, by its key.
    uses: HashMap<String, Vec<Use>>,
    /// The cards drawn, by id, when not all are: those a driver reaches,
    /// as its slice of the map is drawn.
    only: Option<&'c BTreeSet<String>>,
}

impl<'c, 'a> Map<'c, 'a> {
    fn new(code: &'c Code<'a>, boxes: &'c Boxes, files_from: &'c str) -> Self {
        let owned = |(id, node): (&'c String, &'c boxes::Node)| {
            let files = node.files.iter();
            files.map(move |file| (file.as_str(), id.as_str()))
        };
        Map {
            code,
            boxes,
            owned: boxes.nodes.iter().flat_map(owned).collect(),
            files_from,
            sits: boxes.sits(),
            cards: Vec::new(),
            card_ids: HashMap::new(),
            type_symbols: HashMap::new(),
            member_keys: HashMap::new(),
            functions: HashMap::new(),
            fields: HashMap::new(),
            by_name: HashMap::new(),
            uses: HashMap::new(),
            only: None,
        }
    }

    /// The box that owns the file at `path`, by the longest of the files
    /// and folders owned that it is, or is in.
    fn box_of_file(&self, path: &str) -> Option<&'c str> {
        self.owned
            .iter()
            .filter(|(file, _)| self.holds_file(file, path))
            .max_by_key(|(file, _)| file.len())
            .map(|&(_, owner)| owner)
    }

    /// Whether the file or folder `file`, which a box owns, is or holds
    /// the file at `path`, from the index's folder: whether, from the
    /// folder the boxes' files are from, it is the file, or is in the
    /// folder.
    fn holds_file(&self, file: &str, path: &str) -> bool {
        let Some(path) = path.strip_prefix(self.files_from) else {
            return false;
        };
        path == file || (path.starts_with(file) && path.as_bytes()[file.len()] == b'/')
    }

    /// The box that owns a symbol: by the file it is defined in.
    fn box_of_symbol(&self, id: SymbolId) -> Option<&'c str> {
        let (document, _) = self.code.symbols[id].definition?;
        self.box_of_file(self.code.documents[document].path)
    }

    /// The innermost of `spans` around `line` (see [`Code::inner`]).
    fn inner(&self, spans: &[code::Spanned], line: usize) -> Option<SymbolId> {
        self.code.inner(spans, line)
    }

    /// The key of the type or member `id` is, if it is one of the map.
    fn key(&self, id: SymbolId) -> Option<&str> {
        self.type_symbols
            .get(&id)
            .map(|&index| self.cards[index].id.as_str())
            .or_else(|| self.member_keys.get(&id).map(String::as_str))
    }

    /// The card of the map a key is of: itself, or its member's type.
    fn key_card(&self, key: &str) -> Option<String> {
        if self.card_ids.contains_key(key) {
            return Some(key.to_owned());
        }
        self.functions
            .get(key)
            .or_else(|| self.fields.get(key))
            .map(|&(index, _)| self.cards[index].id.clone())
    }

    /// The card a symbol is on, by its place among the map's: a type, a
    /// member of one, or a function of no type.
    fn card_of(&self, id: SymbolId) -> Option<usize> {
        let member = || {
            let key = self.member_keys.get(&id)?;
            let at = self.functions.get(key).or_else(|| self.fields.get(key));
            at.map(|&(index, _)| index)
        };
        self.type_symbols.get(&id).copied().or_else(member)
    }

    /// The card a symbol itself names: a type, or a function of no type,
    /// not a member.
    fn card_named(&self, id: SymbolId) -> Option<usize> {
        let key = self.key(id)?;
        self.card_of(id).filter(|&card| self.cards[card].id == key)
    }

    /// The type of the map a member is of, and the trait it implements, if
    /// that is in its symbol: by the symbol the index says it is in, or by
    /// the type its descriptors end in, or, for rust-analyzer's `impl`
    /// blocks, by the one type of that name in its module or above it.
    fn owner(&self, id: SymbolId) -> Option<(usize, Option<String>)> {
        let sym = &self.code.symbols[id];
        if let Some(enclosing) = sym.info.map(|info| info.enclosing_symbol.as_str())
            && let Some(&index) = self
                .code
                .id(enclosing)
                .and_then(|enclosing| self.type_symbols.get(&enclosing))
        {
            return Some((index, None));
        }
        let parsed = sym.parsed.as_ref()?;
        let before = &parsed.descriptors[..parsed.descriptors.len().checked_sub(1)?];
        if let Some(last) = before.last()
            && last.suffix == Suffix::Type
        {
            let index = self
                .code
                .id(&sym.text[..last.end])
                .and_then(|outer| self.type_symbols.get(&outer))?;
            return Some((*index, None));
        }
        let (block, type_name, trait_) = conventions::impl_block(before)?;
        let block = &sym.text[..before[block].end];
        if self
            .code
            .id(block)
            .is_some_and(|block| self.key(block).is_some())
        {
            return None;
        }
        let candidates: Vec<usize> = self
            .by_name
            .get(&(parsed.manager.as_ref(), parsed.package.as_ref(), type_name))
            .into_iter()
            .flatten()
            .copied()
            .filter(|&index| under(&sym.module, self.cards[index].module))
            .collect();
        match candidates[..] {
            [index] => Some((index, trait_.map(str::to_owned))),
            _ => None,
        }
    }

    /// A name to show for a symbol: `Type::method`, as of a member of any
    /// card, or a free function's name, after its module's last part when
    /// `with_module`.
    fn short(&self, id: SymbolId, with_module: bool) -> String {
        if let Some(key) = self.member_keys.get(&id)
            && !self.card_ids.contains_key(key)
            && let Some(&(index, function)) = self.functions.get(key)
        {
            let card = &self.cards[index];
            return format!("{}::{}", card.name, card.functions[function].name);
        }
        let sym = &self.code.symbols[id];
        let Some(parsed) = &sym.parsed else {
            return sym.text.to_owned();
        };
        let name = sym.name();
        if sym.function_like()
            && let Some((index, _)) = self.owner(id)
        {
            return format!("{}::{name}", self.cards[index].name);
        }
        let before = &parsed.descriptors[..parsed.descriptors.len().saturating_sub(1)];
        match conventions::type_named(before) {
            Some(outer) => format!("{outer}::{name}"),
            None if with_module => format!(
                "{}::{name}",
                code::module_parts(&sym.module).last().unwrap_or("?")
            ),
            None => name.to_owned(),
        }
    }

    /// Whether the card at `index` of the map's is drawn.
    fn shows(&self, index: usize) -> bool {
        self.only
            .is_none_or(|only| only.contains(&self.cards[index].id))
    }

    /// The map as it is drawn: the top's lines, and the levels, those of
    /// boxes and, for each box that owns code, one in each level it sits
    /// in, with the lines a box keeps as it opens. The cards of a box
    /// that shows as many of them as its level of `whole` has sit as they
    /// do there.
    fn drawn(&self, whole: Option<&Levels>) -> Drawn {
        let mut levels = layout::place(self);
        for (at, level) in self.code_levels(&levels, whole) {
            levels.insert(at, level);
        }
        let top: Vec<Line> = self.boxes.top.lines.iter().map(hand_line).collect();
        kept::keep(self.boxes, &self.sits, &top, &mut levels);
        Drawn { top, levels }
    }

    /// The slice of the map each driver sets working, placed: the map
    /// drawn again of the boxes with what the driver does not reach left
    /// out, of the cards those it reaches alone. A box all of whose
    /// cards it reaches keeps them where `whole`, the levels of the map
    /// drawn whole, has them: the same box reads the same whoever
    /// drives, and is placed once.
    ///
    /// `driven` is what each sets working, and `cuts` the boxes cut to
    /// each. It leaves the map with the last of them for boxes.
    fn slices(
        &mut self,
        driven: &'c [slices::Driven],
        cuts: &'c [Boxes],
        whole: &Levels,
    ) -> Vec<Slice> {
        let map = self;
        // A box several hold on the whole map opens under its holder in
        // a slice that shows it under one alone, too.
        let held = map.sits.held().clone();
        let mut slices = Vec::new();
        for (at, (one, cut)) in driven.iter().zip(cuts).enumerate() {
            map.boxes = cut;
            map.sits = Sits::new(cut.placed(), held.clone());
            map.only = Some(&one.shown);
            let drawn = map.drawn(Some(whole));
            let placed: BTreeSet<&str> = (drawn.levels.placed())
                .map(|(_, part)| part)
                .chain(cut.top.around().map(String::as_str))
                .collect();
            let cards: Vec<(&String, What)> = one
                .shown
                .iter()
                .filter(|id| placed.contains(id.as_str()))
                .filter_map(|id| Some((id, map.cards[*map.card_ids.get(id)?].what)))
                .collect();
            let functions = cards.iter().filter(|(_, what)| what.is_function());
            let functions = functions.count();
            // The boxes it shows, and the people and systems around,
            // itself not counted.
            let count = |outside: bool| {
                let nodes = placed.iter().filter(|id| **id != one.driver);
                let counted = |id: &&&str| {
                    let node = cut.nodes.get(**id);
                    node.is_some_and(|node| node.outside == outside)
                };
                nodes.filter(counted).count()
            };
            slices.push(Slice {
                driver: one.driver.clone(),
                own: cards
                    .iter()
                    .map(|(id, _)| *id)
                    .filter(|id| {
                        driven
                            .iter()
                            .enumerate()
                            .all(|(other, theirs)| other == at || !theirs.shown.contains(*id))
                    })
                    .cloned()
                    .collect(),
                ends: one
                    .ends
                    .iter()
                    .filter(|id| placed.contains(id.as_str()))
                    .cloned()
                    .collect(),
                boxes: count(false),
                types: cards.len() - functions,
                functions,
                outside: count(true),
                top: Top {
                    center: cut.top.center.clone(),
                    drivers: cut.top.drivers.clone(),
                    left: cut.top.on_the_left().cloned().collect(),
                    rows: BTreeMap::new(),
                    right: cut.top.right.clone(),
                    lines: drawn.top,
                },
                levels: drawn.levels.levels,
                shared: drawn.levels.shared,
            });
        }
        slices
    }

    /// What the code gives of the map: its types and its functions of no
    /// type, each with a node, the levels of those of each box that has
    /// some, and what each driver sets working.
    fn into_found(self) -> Found {
        let whole = self.drawn(None);
        let boxes = self.boxes;
        let driven = self.driven(&whole.levels, &whole.top);
        let cut = |one: &slices::Driven| one.cut(boxes, &self.sits);
        let cuts: Vec<Boxes> = driven.iter().map(cut).collect();
        // The map, for as long as the cuts are there, which it borrows.
        let mut map: Map<'_, 'a> = self;
        let slices = map.slices(&driven, &cuts, &whole.levels);
        let mut found = Found {
            types: BTreeMap::new(),
            functions: BTreeMap::new(),
            nodes: BTreeMap::new(),
            levels: whole.levels.levels,
            shared: whole.levels.shared,
            slices,
            structure: Structure::read(map.code),
        };
        found.levels.retain(|_, level| level.size.is_some());
        for under in found.shared.values_mut() {
            under.retain(|_, level| level.size.is_some());
        }
        found.shared.retain(|_, under| !under.is_empty());
        for card in std::mem::take(&mut map.cards) {
            let (kind, code) = match card.what {
                What::Type(kind) => (NodeKind::Type, kind),
                What::Function(kind) => (NodeKind::Function, kind),
            };
            let node = Node {
                name: card.name.clone(),
                icon: None,
                kind,
                place: None,
                code: Some(code.to_owned()),
                owns: Vec::new(),
            };
            found.nodes.insert(card.id.clone(), node);
            map.output(card, &mut found);
        }
        found
    }

    /// Puts `card` into `found`, as a type or a function of no type.
    fn output(&mut self, card: CardRec<'c>, found: &mut Found) {
        let mut uses = |key: &str| self.uses.remove(key).unwrap_or_default();
        let path = |document: usize| self.code.documents[document].path;
        let mut functions = card.functions.into_iter().map(|function| Function {
            uses: uses(&function.key),
            key: function.key,
            name: function.name,
            implements: function.implements,
            sig: function.sig,
            file: path(function.document).to_owned(),
            line: function.line,
            doc: function.doc,
            calls: function.calls,
            code: function.code,
        });
        let own = card.what.is_function().then(|| functions.next()).flatten();
        let functions = functions.collect();
        let file = path(card.document);
        let fields = card.fields.into_iter().map(|field| Field {
            uses: uses(&field.key),
            key: field.key,
            name: field.name,
            sig: field.sig,
            file: Some(path(field.document))
                .filter(|path| *path != file)
                .map(str::to_owned),
            line: field.line,
            doc: field.doc,
            to: field.to,
        });
        let fields = fields.collect();
        match (card.what, own) {
            (What::Type(kind), _) => {
                let ty = Type {
                    uses: uses(&card.id),
                    id: card.id,
                    name: card.name,
                    module: card.module.to_owned(),
                    owner: card.owner.to_owned(),
                    kind: kind.to_owned(),
                    file: file.to_owned(),
                    line: card.line,
                    doc: card.doc,
                    fields,
                    functions,
                    code: card.code,
                };
                found.types.insert(ty.id.clone(), ty);
            }
            (What::Function(_), Some(function)) => {
                let free = FreeFunction {
                    module: card.module.to_owned(),
                    owner: card.owner.to_owned(),
                    function,
                    fields,
                    functions,
                };
                found.functions.insert(card.id, free);
            }
            (What::Function(_), None) => {}
        }
    }
}

/// `line`, of the boxes, as the map draws it.
fn hand_line(line: &boxes::Line) -> Line {
    Line {
        from: line.from.clone(),
        to: line.to.clone(),
        both: line.both,
        mutual: line.mutual,
        weak: false,
        effect: line.effect,
        by: By::Hand,
    }
}

#[cfg(test)]
mod tests;
