//! A map as generated: its nodes and levels, with what the code's index
//! says below the boxes that own code (see [`super::generate`]), and
//! what was [`found`] of it: its drift, where what tells the map and
//! the code disagree, and the code's grain, where they agree and the
//! code itself mixes what is apart. It is all a page needs to draw the map. A
//! page is told it in parts: its [`Outline`] first, which the map is
//! drawn from, then the [`Detail`] of each type or function the human
//! chooses.
//!
//! Where the boxes run, and what they share, comes with it: each node's
//! place, each line's effect, and for each state a [`State`], with who
//! writes it. A state's id, a place's id and a box's id are those of
//! what tells the map, and stay the same from one generation to the
//! next.
//!
//! What is of the code has the index's id: a module is its package and
//! namespaces, as `cox/daemon/chat`; a type is its module and its name,
//! as `cox/daemon/chat/Chat`; a field is its type's id, `.` and its
//! name; a function is its type's id, `::` and its name, as
//! `cox/daemon/chat/Chat::attach`, and a function of no type its module's,
//! as `cox/daemon/chat::spawn`, as is a route a program registers, as
//! `shop/src/main.ts::GET /brands`, and a name bound to what holds
//! functions. What such a card holds or hands out is keyed after it as a
//! type's members are, as `shop/src/model.ts::useShop::orders.useAll`.

pub mod found;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;

use found::{Drift, Grain};

/// The map as generated.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Generated {
    pub says: String,
    /// Where the boxes run, by id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, Place>,
    /// The boxes, and the people and systems around them, by id, and a
    /// node for each type and function of a box that opens, by its id.
    pub nodes: BTreeMap<String, Node>,
    pub top: Top,
    /// The levels, by the node each is inside of: those of boxes, and
    /// one for each box that opens on its types and functions.
    pub levels: BTreeMap<String, Level>,
    /// The levels of a box that several boxes hold, as a library each
    /// of them links, and of each box inside it: by the box, then by the
    /// holder, the box whose level it sits in, as it opens there, with
    /// what is around it there. Such a box has none in `levels`: it is
    /// one box, with the same boxes or code inside it wherever it is
    /// opened, and what is around them is its holder's.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shared: BTreeMap<String, BTreeMap<String, Level>>,
    /// The types of the boxes that open, by id.
    pub types: BTreeMap<String, Type>,
    /// The functions of the boxes that open which are of no type and in
    /// no other function, by id, and what a module binds that holds some:
    /// each has a card beside the types.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub functions: BTreeMap<String, FreeFunction>,
    /// Where what tells the map and the code disagree.
    pub drift: Vec<Drift>,
    /// Where they agree, and the code itself mixes what is apart.
    pub grain: Vec<Grain>,
    /// The box that owns each file of the code, by its path from the
    /// project's folder, of the files some box owns: for what changed in
    /// a file to fall on its box. It stays with whoever drew the map, not
    /// in the JSON a page draws from.
    #[serde(skip)]
    pub files: BTreeMap<String, String>,
    /// What each driver of the top sets working, in the top's order: the
    /// map as it is drawn for that driver alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slices: Vec<Slice>,
    /// What the boxes share and change, in the order of their ids, each
    /// with who writes it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<State>,
}

/// What a page draws a map from before a type or a function is chosen:
/// all of it but what only its detail shows, its documentation, its members and
/// where they are used, which is megabytes of a large project's map and
/// is told of one at a time (see [`Generated::detail`]).
#[derive(Clone, Debug, Serialize)]
pub struct Outline<'m> {
    says: &'m str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    places: &'m BTreeMap<String, Place>,
    nodes: &'m BTreeMap<String, Node>,
    top: &'m Top,
    levels: &'m BTreeMap<String, Level>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    shared: &'m BTreeMap<String, BTreeMap<String, Level>>,
    types: BTreeMap<&'m str, Head<'m>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    functions: BTreeMap<&'m str, Head<'m>>,
    drift: &'m [Drift],
    grain: &'m [Grain],
    #[serde(skip_serializing_if = "<[Slice]>::is_empty")]
    slices: &'m [Slice],
    #[serde(skip_serializing_if = "<[State]>::is_empty")]
    states: &'m [State],
}

/// A type or a function as the map draws it: what it is and where, without its detail.
#[derive(Clone, Debug, Serialize)]
struct Head<'m> {
    id: &'m str,
    name: &'m str,
    module: &'m str,
    #[serde(rename = "box")]
    owner: &'m str,
    kind: &'m str,
    file: &'m str,
    line: usize,
}

impl Type {
    fn head(&self) -> Head<'_> {
        Head {
            id: &self.id,
            name: &self.name,
            module: &self.module,
            owner: &self.owner,
            kind: &self.kind,
            file: &self.file,
            line: self.line,
        }
    }
}

impl FreeFunction {
    /// It as the map draws it, `kind` being what its card says it is.
    fn head<'m>(&'m self, kind: &'m str) -> Head<'m> {
        Head {
            id: &self.function.key,
            name: &self.function.name,
            module: &self.module,
            owner: &self.owner,
            kind,
            file: &self.function.file,
            line: self.function.line,
        }
    }
}

/// What has a card of its own in the level inside a box that owns code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Card<'m> {
    Type(&'m Type),
    Function(&'m FreeFunction),
}

impl<'m> Card<'m> {
    #[must_use]
    pub fn id(self) -> &'m str {
        match self {
            Self::Type(ty) => &ty.id,
            Self::Function(free) => &free.function.key,
        }
    }

    /// The box that owns it.
    #[must_use]
    pub fn owner(self) -> &'m str {
        match self {
            Self::Type(ty) => &ty.owner,
            Self::Function(free) => &free.owner,
        }
    }

    /// Its functions: the one it is, if it is one, then its members.
    pub fn functions(self) -> impl Iterator<Item = &'m Function> {
        let (own, members) = match self {
            Self::Type(ty) => (None, &ty.functions),
            Self::Function(free) => (Some(&free.function), &free.functions),
        };
        own.into_iter().chain(members)
    }

    /// Its fields: a type's, or those of what a function of no type holds
    /// or hands out.
    #[must_use]
    pub fn fields(self) -> &'m [Field] {
        match self {
            Self::Type(ty) => &ty.fields,
            Self::Function(free) => &free.fields,
        }
    }
}

/// The detail of a type or a function: all of it, and, for what its
/// functions relate to, the nodes that each field of another card they
/// use names (see [`Field::to`]), by the field's key, of the fields that
/// name some.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Detail<'m> {
    /// It, under `type` or `function`.
    #[serde(flatten)]
    pub card: Card<'m>,
    pub to: BTreeMap<&'m str, &'m [String]>,
}

impl Generated {
    /// The map without the details of its types and functions.
    #[must_use]
    pub fn outline(&self) -> Outline<'_> {
        Outline {
            says: &self.says,
            places: &self.places,
            nodes: &self.nodes,
            top: &self.top,
            levels: &self.levels,
            shared: &self.shared,
            types: self
                .types
                .iter()
                .map(|(id, ty)| (id.as_str(), ty.head()))
                .collect(),
            functions: self
                .functions
                .iter()
                .map(|(id, free)| (id.as_str(), free.head(self.function_kind(id))))
                .collect(),
            drift: &self.drift,
            grain: &self.grain,
            slices: &self.slices,
            states: &self.states,
        }
    }

    /// The type or the function `id`, if the map has it.
    #[must_use]
    pub fn card(&self, id: &str) -> Option<Card<'_>> {
        let free = || self.functions.get(id).map(Card::Function);
        self.types.get(id).map(Card::Type).or_else(free)
    }

    /// What the function `key` is, as its card says it: a `function`, a
    /// `route` the program registers, or what a module binds that holds
    /// functions, a `binding`, an `object` or the `re-exports` of a
    /// package. A member of a card is on none of its own, and is a
    /// function.
    #[must_use]
    pub fn function_kind(&self, key: &str) -> &str {
        let code = self.nodes.get(key).and_then(|node| node.code.as_deref());
        code.unwrap_or(FUNCTION)
    }

    /// The detail of the type or the function `id`, if the map has it.
    #[must_use]
    pub fn detail(&self, id: &str) -> Option<Detail<'_>> {
        let card = self.card(id)?;
        let to = card
            .functions()
            .flat_map(|function| &function.calls)
            .filter(|call| call.kind == CallKind::Field)
            .filter_map(|call| self.field(call.key.as_deref()?))
            .filter(|(owner, field)| owner.id() != id && !field.to.is_empty())
            .map(|(_, field)| (field.key.as_str(), field.to.as_slice()))
            .collect();
        Some(Detail { card, to })
    }

    /// The field keyed `key`, and its card: a field's key is its card's
    /// id, `.` and its name.
    #[must_use]
    pub fn field(&self, key: &str) -> Option<(Card<'_>, &Field)> {
        key.rmatch_indices('.').find_map(|(at, _)| {
            let card = self.card(&key[..at])?;
            let field = card.fields().iter().find(|field| field.key == key)?;
            Some((card, field))
        })
    }

    /// The card that the member keyed `key` is of: what its id, `::` or
    /// `.`, and the member's name make.
    #[must_use]
    pub fn member_card(&self, key: &str) -> Option<Card<'_>> {
        if let Some((card, _)) = self.field(key) {
            return Some(card);
        }
        self.member_function(key).map(|(card, _)| card)
    }

    /// The function keyed `key`: a card's own, or a member of one.
    #[must_use]
    pub fn function(&self, key: &str) -> Option<&Function> {
        let own = self.functions.get(key).map(|free| &free.function);
        own.or_else(|| self.member_function(key).map(|(_, function)| function))
    }

    /// The function keyed `key` that is a member of a card, and that card:
    /// its key is its card's id, `::` and its name.
    fn member_function(&self, key: &str) -> Option<(Card<'_>, &Function)> {
        key.rmatch_indices("::").find_map(|(at, _)| {
            let card = self.card(&key[..at])?;
            let function = card.functions().find(|function| function.key == key)?;
            Some((card, function))
        })
    }
}

/// What a driver sets working: the map with what the driver does not
/// reach left out, placed anew, so that what is left sits together.
///
/// The driver starts at the types and functions the lines between the boxes lead it
/// to, each line from the end that starts it, through the people and
/// systems on the way, and from there follows the code, the way it goes:
/// what a type's functions call and name, and what its fields hold. A
/// line from a box that owns code is followed once the code comes into
/// the box, as from one process to another. Coming to a type another
/// driver starts at, it shows the type and goes no further from it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Slice {
    /// The driver's node.
    pub driver: String,
    /// The top, with the driver alone of the drivers, and of the others
    /// around the center those it reaches.
    pub top: Top,
    /// The levels of what it reaches, by the node each is inside of: a
    /// box none of whose parts it reaches has none, and stays closed.
    pub levels: BTreeMap<String, Level>,
    /// The levels of what it reaches in a box that several boxes hold,
    /// by the box, then by the holder (see [`Generated::shared`]): under
    /// a holder whose own boxes or code it comes into the box from.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shared: BTreeMap<String, BTreeMap<String, Level>>,
    /// Of the types and functions it shows, those no other driver's
    /// slice shows.
    pub own: Vec<String>,
    /// The nodes its walk ended at, shown and not gone into: the types
    /// and functions another driver starts at.
    pub ends: Vec<String>,
    /// How many boxes it shows, how many types and functions, and how
    /// many people and systems around the project, itself not counted.
    pub boxes: usize,
    pub types: usize,
    pub functions: usize,
    pub outside: usize,
}

/// A node, as drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Node {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub kind: NodeKind,
    /// The place it runs in, by id, of a box: its own, or that of the
    /// nearest box it is inside of. A type or a function is in its
    /// box's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// What it is to the code, drawn under its name: for a type, what
    /// kind of type, as `struct`; for a function, `function`, or `route`
    /// for an HTTP route; and for what has a card as a function does,
    /// `binding` for a name bound to what a call answers that is given
    /// functions, `object` for one bound to an object that holds some, and
    /// `re-exports` for what a box passes on of a package outside the
    /// project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The folders and files it owns, told where it is chosen or
    /// pointed at rather than on its card: none where the map does not
    /// say them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owns: Vec<String>,
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    /// A part of the project.
    Part,
    /// A system around the project, or of a map that does not tell them
    /// apart, a person.
    Outside,
    /// A person around the project, where the map tells one from a
    /// system.
    Person,
    /// A type of the code, inside the box that owns it.
    Type,
    /// A function of the code that is of no type, inside the box that
    /// owns it.
    Function,
}

impl NodeKind {
    /// Whether it is of the code a box owns, not a box or around one.
    #[must_use]
    pub fn is_code(self) -> bool {
        matches!(self, Self::Type | Self::Function)
    }
}

/// What a function's card says it is, as a type's says `struct`.
pub(crate) const FUNCTION: &str = "function";
/// The same of a route a program registers, as `GET /brands`.
pub const ROUTE: &str = "route";
/// The same of a name bound to what a call answers that is given
/// functions, as `memo(..)`.
pub(crate) const BINDING: &str = "binding";
/// The same of one bound to an object that holds functions.
pub(crate) const OBJECT: &str = "object";
/// The same of what a box passes on of a package outside the project.
pub(crate) const RE_EXPORTS: &str = "re-exports";

/// The top level: the project in the middle, and what is around it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Top {
    pub center: String,
    /// The drivers, which `left` starts with: the nodes that start the
    /// project working, each with a slice of the map.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<String>,
    pub left: Vec<String>,
    /// The row each node of `left` stands in, from the top, where the
    /// people stand in a column of their own, left of the systems: a row
    /// has one of each column at most. None where `left` is one column.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rows: BTreeMap<String, usize>,
    pub right: Vec<String>,
    pub lines: Vec<Line>,
}

/// A level: one of boxes, with `area`, or one generated for a box's
/// types and functions, with `size`, which grows out of the box where it sits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Level {
    /// Where the node opened sits, in a level of boxes: `[x, y, width,
    /// height]`.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub area: Option<[i32; 4]>,
    /// How big a generated level is: `[width, height]`; its parts sit
    /// from its top left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[i32; 2]>,
    /// The nodes of the top level around it, by the side they are on
    /// and how far along it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub outer: BTreeMap<String, Outer>,
    /// The nodes of the levels above around it, by where each sits.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub at: BTreeMap<String, [i32; 2]>,
    /// The edges of the nodes above that it is inside of, by node, as
    /// `box` is written.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub frames: BTreeMap<String, [i32; 4]>,
    /// The nodes inside it, by where each sits: `[x, y]`.
    pub parts: BTreeMap<String, [i32; 2]>,
    pub lines: Vec<Line>,
    /// Of a box's types and functions, those the code outside the box
    /// uses, tests aside, or the box's own code that is on no card: what
    /// only one other in the box leads to is that one's alone, but for
    /// these. None in a level of boxes, whose lines tell it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entered: Vec<String>,
}

/// A line between two nodes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub from: String,
    pub to: String,
    /// Whether it is drawn both ways: it is `from` that starts it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub both: bool,
    /// Whether, of a line drawn both ways, each end depends on the other,
    /// and it is no answer that comes back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mutual: bool,
    /// Whether no field of `from`, a type, gives it, only a name in a
    /// function of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub weak: bool,
    /// What is done once `to` has taken what it carries, if that is to
    /// be told.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    /// What draws it, for what a driver sets working to follow: it stays
    /// with whoever drew the map.
    #[serde(skip)]
    pub by: By,
}

/// What draws a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// What tells the boxes: it is a line between two of them, or to
    /// what is around them.
    #[default]
    Hand,
    /// The code.
    Code,
}

/// A type of a box that opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Type {
    pub id: String,
    pub name: String,
    pub module: String,
    /// The box that owns it.
    #[serde(rename = "box")]
    pub owner: String,
    /// What kind of type, as `struct` or `class`, or `type` when the
    /// index does not say.
    pub kind: String,
    /// Where it is defined: its file, from the project's folder, and the
    /// line, from 1.
    pub file: String,
    pub line: usize,
    /// The first sentence of its documentation.
    pub doc: String,
    pub fields: Vec<Field>,
    pub functions: Vec<Function>,
    /// Where it is named, outside its own members.
    pub uses: Vec<Use>,
    /// Its code, the excerpt it is defined in first: its definition, or
    /// several, as of a class in parts, and its functions, wherever each
    /// is. As a function's is, it is not in the JSON.
    #[serde(skip)]
    pub code: Vec<Excerpt>,
}

/// A field of a type, or a variant of an enum; or what is no function of
/// what a function of no type holds or hands out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Field {
    pub key: String,
    pub name: String,
    pub sig: String,
    /// Its file, where that is not its card's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub line: usize,
    pub doc: String,
    pub uses: Vec<Use>,
    /// The nodes its declaration names: a type or a function of no type of
    /// its own box, by id, or another box.
    pub to: Vec<String>,
}

/// A function of no type and in no other function, which has a card of
/// its own in the level of the box that owns it; or, as one, a name a
/// module binds to what holds functions, or what a box passes on of a
/// package outside the project.
///
/// Its members are the properties of the record it holds, as the options
/// a call is given, or hands out, as what a function answers. Each has its
/// name in that record, as `getDetail.useExecute`, and of what one of
/// them answers, as `use().getDetail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FreeFunction {
    pub module: String,
    /// The box that owns it.
    #[serde(rename = "box")]
    pub owner: String,
    /// It, its key being its id.
    #[serde(flatten)]
    pub function: Function,
    /// Its members that are no function.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    /// Its members that are functions, or components.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<Function>,
}

/// A function of a card, or that is one itself (see [`FreeFunction`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Function {
    pub key: String,
    pub name: String,
    /// The trait or interface it implements, if it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implements: Option<String>,
    pub sig: String,
    pub file: String,
    pub line: usize,
    pub doc: String,
    pub uses: Vec<Use>,
    /// What it calls, and the fields it uses, each once.
    pub calls: Vec<Call>,
    /// Its code, unless it has none here, as what a box passes on of a
    /// package. It stays with whoever drew the map, who reads the file as
    /// the human asks for it.
    #[serde(skip)]
    pub code: Option<Written>,
}

/// Lines of a file that are of a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    /// The file, from the project's folder.
    pub file: String,
    pub written: Written,
}

/// Where the code of a function, or an excerpt of a type's, is in its
/// file, as the index has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Its first line and its last, both in, from 1.
    pub from: u32,
    pub to: u32,
    /// The names in it that lead to a card or a member of the map, in
    /// their order, none over another and none of the function's or the
    /// type's own: none where the index does not hold the file's text.
    pub names: Vec<Name>,
}

/// A name in the code that leads to a card or a member of the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    /// Its line, from 1.
    pub line: u32,
    /// The columns it starts and ends at, the end left out, from 0, in
    /// UTF-16 units as a page counts them.
    pub from: u32,
    pub to: u32,
    /// The id of the card, or the key of the member: one text for all the
    /// names that lead there.
    pub key: Arc<str>,
    /// Whether it is a field that is written there, as by `=` or
    /// `.push(`.
    pub writes: bool,
}

/// A place a type or a member is named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Use {
    pub file: String,
    pub line: usize,
    /// What it is named in: a function, as `Chat::attach`, a type's
    /// declaration, as `Chat.agent`, or, for a function that a module
    /// itself names as it is loaded, the file, as `main.ts`.
    #[serde(rename = "in")]
    pub within: String,
    /// Whether it is named in a type's declaration, rather than in a
    /// function.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub declaration: bool,
    /// The key of the function it is named in, if that is a function of
    /// the map.
    #[serde(rename = "fn", skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    pub module: String,
    /// The node it is named from: the type of the function, the function
    /// of no type, or the box that owns the code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// Whether it is written there, as by `=` or `.push(`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub writes: bool,
}

/// What a function calls, or a field it uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Call {
    pub kind: CallKind,
    /// As `Chat::attach`, `chat::spawn` for a free function, or
    /// `Chat.agent` for a field.
    pub name: String,
    /// The key of the member or the function, if it is one of the map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The node it is on: its type, the function of no type it is, or
    /// the box that owns its code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The first line it is named on, from 1.
    pub line: usize,
    pub count: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub writes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CallKind {
    Function,
    Field,
}

/// What several boxes share and change, as what tells the map declares
/// it, with every place in the code that writes it.
///
/// Its code is the functions of its types, and, when it is kept in a box
/// rather than picked by a rule, the functions of no type that the box
/// owns. A function of its code changes it when it writes a field of one
/// of its types, names one of the names said to change it, or
/// calls a function of its code that does. A write is a place outside
/// its code, and outside tests, that writes a field of one of its types
/// or calls a function that changes it. A call the code makes through a
/// trait or an interface is of the trait's function, not of what
/// implements it, so a write made that way is not found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct State {
    pub id: String,
    pub name: String,
    /// The box it is kept in.
    pub node: String,
    /// The rule that picks its types inside the box, if one does, as
    /// `uses Transaction`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Its types, by id.
    pub types: Vec<String>,
    /// The functions of its code that change it: a function of a type
    /// by its key, one of no type by its name, as `store::put`.
    pub changing: Vec<String>,
    /// Who may write it, as they are listed.
    pub allowed: Vec<Allowed>,
    /// The drivers that may set a write of it working, if not any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drivers: Option<Vec<String>>,
    /// Who writes it, by the box, then the node.
    pub writers: Vec<Writer>,
}

/// A writer listed for a state: a box, or the types a rule picks
/// inside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Allowed {
    pub node: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// The code of one node that writes a state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Writer {
    /// The node the code is in: a type of the map, by id; or, for a
    /// function of no type, the box that owns it; or, for code no box
    /// owns, its module.
    pub node: String,
    /// The box that owns the code, if one does.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Whether it is listed among the state's writers.
    pub listed: bool,
    /// The drivers that reach it, in the top's order: those whose slice
    /// shows the type, or reaches one of the functions that write.
    pub drivers: Vec<String>,
    /// Where it writes, by file and line.
    pub sites: Vec<Write>,
}

/// A place in the code that writes a state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Write {
    pub file: String,
    pub line: usize,
    /// The function it is in, if any, as `Chat::attach`.
    #[serde(rename = "in", skip_serializing_if = "String::is_empty")]
    pub within: String,
    /// The key of that function, if it is one of a type of the map.
    #[serde(rename = "fn", skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// What it writes or calls: a field of the state's, as `Store.items`,
    /// or a function that changes it, as `Store::put`.
    pub writes: String,
    /// The key of that field or function, if it is of a type of the map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Where boxes run: a process, a device or a service, which fails as one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Place {
    pub name: String,
}

/// Where a node of the top level sits around a level: the side of its
/// box, and how far along that side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Outer(pub Side, pub i32);

/// A side of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// What is done once a line's `to` end has taken what the line carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// An effect outside the project that cannot be taken back, as a
    /// message sent or a payment made.
    Irreversible,
}
