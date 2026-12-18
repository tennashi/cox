//! The Quint model of a contract beside the code it speaks of, as a page
//! shows the two against each other: each property by its `val`, each
//! definition by the lines it stands for, and what is taken for granted.
//! A specification of the contract's own ([`said`]) and the one every
//! contract of a pattern is an instance of come to the same form here.
//!
//! The contract names texts, and never a line of a page's: where each is
//! now is looked up here ([`quint`] in the specification, [`grounds`] in
//! the checkout), and a text that is not there any more is a problem that
//! [`super::attention`] tells too, and that refuses a check of the
//! contract ([`Model::unpaired`]).

mod files;
mod quint;
mod said;
mod vals;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use sha2::{Digest as _, Sha256};

pub(crate) use self::files::Files;
use self::quint::{Def, File, Kind, Piece, Spec, Token};
pub(crate) use self::said::In;
pub(crate) use self::said::{Link as LinkSaid, Observed, Pair as PairSaid, Place, Said, Taken};
use self::said::{Named, Spot};
use self::vals::Vals;
pub(crate) use self::vals::{FILE as VALS, Ran, file_of as vals_of, written as vals_written};
pub use self::vals::{Found, Is};
use super::drawn::Invariant;
use super::fresh::{Measured, Watch};
use super::grounds::{self, Places, Watched};
use crate::japanese::Phrase;
use crate::pattern::{Standing, Status};
use crate::refs::{Atlas, Ref};

pub(crate) use self::said::Spot as SpotSaid;

/// How many lines of the code are shown above and below one that is
/// named.
const AROUND: usize = 3;

/// A specification and its pairs, whoever wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    pub said: Said,
    /// The files of the specification, each its name and its text, when
    /// they are the pattern's own and no file of the contract.
    pub library: Vec<(String, String)>,
}

/// The model as the page is told it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Model {
    pub kind: Whose,
    pub name: String,
    pub main: String,
    /// The pattern whose tests and checks the contract has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<&'static str>,
    pub files: Vec<File>,
    pub properties: Vec<Property>,
    pub pairs: Vec<Pair>,
    pub assumptions: Vec<Pair>,
    pub observed: Vec<Seen>,
    /// The lines of the code the pairs name, and some around them.
    pub sources: Vec<Source>,
    /// What of the specification is not as the contract says.
    #[serde(serialize_with = "Phrase::all_for_the_page")]
    pub problems: Vec<Phrase>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    /// The contract's own.
    Domain,
    /// The pattern's.
    Library,
}

/// A property by its `val`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Property {
    pub id: String,
    /// As the contract says it.
    pub says: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub val: Option<String>,
    /// Where the `val` is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Token>,
    /// What it says, in pieces.
    pub expr: Vec<Piece>,
    /// How the code stands, and the model where no run of the code tells.
    pub status: Status,
    pub found: Found,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    pub id: String,
    pub group: Group,
    pub symbols: Vec<String>,
    /// What the page calls it: its one symbol as the specification says
    /// it, or the names of several.
    pub quint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub map: Vec<OnMap>,
    pub links: Vec<Link>,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    pub switches: Vec<String>,
    pub scenarios: Vec<String>,
    pub affects: Vec<Affects>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    State,
    Rule,
    Assumption,
}

/// Whether a change of what a pair rests on is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum State {
    Code(Watched),
    Taken(Taken),
}

/// A property a pair has a say in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Affects {
    pub property: String,
    /// The `val` names it.
    pub direct: bool,
    /// What the `val` names that goes by it, when it does not.
    pub through: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OnMap {
    pub kind: &'static str,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub name: String,
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    /// Its number among those of its pair, from 1.
    pub n: usize,
    pub says: String,
    pub quint: Vec<Token>,
    pub code: Vec<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub gap: bool,
    pub symbols: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seen {
    pub id: String,
    pub quint: Vec<Piece>,
    pub symbols: Vec<String>,
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// A file of the code, by the lines of it that are shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Source {
    /// As the contract writes it.
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    pub watch: Watched,
    pub lines: Vec<Line>,
    /// Why it does not say what the contract names in it.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "Phrase::any_for_the_page"
    )]
    pub problem: Option<Phrase>,
    /// The pairs that name it.
    #[serde(skip)]
    pub of: BTreeSet<String>,
    /// Those that name what it does not say.
    #[serde(skip)]
    pub lost: BTreeSet<String>,
    /// Each thing it does not say, with the pair that names it.
    #[serde(skip)]
    pub each: Vec<Phrase>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub n: usize,
    pub text: String,
}

/// What a contract's own model names that is not there, or is there more
/// than once: each thing once, with the pair that names it. A check
/// refuses by it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unpaired {
    /// The texts of the code.
    pub code: Vec<Phrase>,
    /// What of the specification is not as the contract says.
    pub spec: Vec<Phrase>,
    /// The nodes, states, places and lines of the Map.
    pub map: Vec<Phrase>,
}

impl Model {
    /// What it names that is not there. A pattern's own model names
    /// nothing that the contract's author can put right, so it has none.
    pub(crate) fn unpaired(&self) -> Unpaired {
        if self.kind == Whose::Library {
            return Unpaired::default();
        }
        let pairs = self.pairs.iter().chain(&self.assumptions);
        let on_map = pairs.flat_map(|pair| {
            let missing = pair.map.iter().filter(|on_map| on_map.missing);
            missing.map(|on_map| on_map.lacking(&pair.id))
        });
        Unpaired {
            code: (self.sources.iter())
                .flat_map(|source| source.each.clone())
                .collect(),
            spec: self.problems.clone(),
            map: on_map.collect(),
        }
    }
}

impl OnMap {
    /// That the Map has none of it, which the pair `id` names.
    fn lacking(&self, id: &str) -> Phrase {
        let (kind, kind_ja) = match self.kind {
            "state" => ("state", "状態"),
            "place" => ("place", "場所"),
            "line" => ("line", "線"),
            _ => ("node", "ノード"),
        };
        let named = match &self.to {
            Some(to) => format!("`{}` → `{to}`", self.id),
            None => format!("`{}`", self.id),
        };
        Phrase::new(
            format!("the Map has no {kind} {named}, for {id}"),
            format!("Map に{kind_ja} {named} がない（{id}）"),
        )
    }
}

/// What a model is told from, beside what the contract says.
pub(super) struct Given<'g> {
    /// The contract's folder.
    pub home: &'g Path,
    pub places: Places<'g>,
    pub measured: &'g Measured,
    pub watch: &'g Watch,
    pub atlas: &'g Atlas,
    pub invariants: &'g [Invariant],
    /// How each property stands, of a contract of a pattern.
    pub standings: Option<&'g [Standing]>,
    /// What each property is called, where that is not what its
    /// invariant says.
    pub titles: &'g BTreeMap<String, String>,
    pub pattern: Option<&'static str>,
    /// The scenarios a switch of the pattern decides, if it has it.
    pub decided_by: &'g dyn Fn(&str) -> Option<Vec<String>>,
    /// Told for a list, which reads no code.
    pub alone: bool,
}

impl Declared {
    /// The files of the specification, with their names.
    fn files(&self, given: &Given<'_>) -> Result<Vec<(String, String)>, Phrase> {
        if !self.library.is_empty() {
            return Ok(self.library.clone());
        }
        let files = Files::read(given.home, given.places.root, &self.said.file)?;
        Ok(files.all)
    }

    /// Makes `sum` another once a file of a specification of the
    /// contract's own in `home`, of the project in `root`, changes, or
    /// what is wrong with them does.
    pub(super) fn stamp(&self, sum: &mut Sha256, home: &Path, root: &Path) {
        if !self.library.is_empty() {
            return;
        }
        match Files::read(home, root, &self.said.file) {
            Ok(files) => {
                for part in files.all.iter().flat_map(|(name, text)| [name, text]) {
                    sum.update(part);
                    sum.update([0]);
                }
            }
            Err(why) => sum.update(&why.en),
        }
    }

    pub(super) fn told(&self, given: &Given<'_>) -> Model {
        let mut problems = Vec::new();
        let files = self.files(given).unwrap_or_else(|why| {
            problems.push(why);
            Vec::new()
        });
        let spec = Spec::read(&files, Some(&self.said.main));
        let library = !self.library.is_empty();
        let mut telling = Telling {
            said: &self.said,
            given,
            fields: (self.said.all())
                .flat_map(|pair| {
                    let of_links = pair.links.iter().flat_map(|link| &link.symbols);
                    pair.symbols.iter().chain(of_links)
                })
                .filter(|symbol| symbol.contains('.'))
                .map(String::as_str)
                .collect(),
            spec: &spec,
            vals: if library {
                None
            } else {
                Some(Vals::read(given.home))
            },
            files: &files,
            sources: Sources::default(),
            problems,
        };
        if !spec.files.is_empty() && !library {
            telling.main();
        }
        let properties = telling.properties();
        let exprs: Vec<OfVal<'_>> = (properties.iter())
            .map(|one| {
                let symbols = one.expr.iter().filter_map(|piece| piece.symbol.as_deref());
                let symbols: BTreeSet<&str> = symbols.collect();
                let behind = |symbol| spec.behind(defined(symbol));
                (
                    one.id.as_str(),
                    symbols.into_iter().map(|one| (one, behind(one))).collect(),
                )
            })
            .collect();
        let mut pairs = |all: &[PairSaid], group: Option<Group>| -> Vec<Pair> {
            all.iter()
                .map(|one| telling.pair(one, group, &exprs))
                .collect()
        };
        let own = pairs(&self.said.pairs, None);
        let assumptions = pairs(&self.said.assumptions, Some(Group::Assumption));
        let observed = self
            .said
            .observed
            .iter()
            .map(|one| telling.seen(one))
            .collect();
        let Telling {
            sources, problems, ..
        } = telling;
        Model {
            kind: if library {
                Whose::Library
            } else {
                Whose::Domain
            },
            name: self.said.file.clone(),
            main: self.said.main.clone(),
            pattern: given.pattern,
            properties,
            pairs: own,
            assumptions,
            observed,
            sources: sources.told(given),
            problems,
            files: spec.files,
        }
    }
}

/// A property, and what each symbol its `val` names goes by.
type OfVal<'v> = (&'v str, BTreeMap<&'v str, BTreeSet<&'v str>>);

/// The definition that has `symbol`, which may be a field of it.
fn defined(symbol: &str) -> &str {
    symbol.split('.').next().unwrap_or(symbol)
}

/// Where `has` is in the lines `within` of `text`, the file at `place`,
/// if it is there once.
fn token(place: usize, text: &File, within: (usize, usize), has: &str) -> Result<Token, usize> {
    let (from, to) = within;
    let lines = &text.lines[from - 1..to.min(text.lines.len())];
    match found(lines, None, Some(has)) {
        Ok((n, begins, ends)) => {
            let line = &lines[n - 1];
            Ok(Token::in_line(place, from + n - 1, line, begins, ends))
        }
        Err(Lost::Several(times)) => Err(times),
        Err(_) => Err(0),
    }
}

struct Telling<'t> {
    said: &'t Said,
    given: &'t Given<'t>,
    /// The fields of records that a pair is of, as `Order.intent`.
    fields: BTreeSet<&'t str>,
    spec: &'t Spec,
    /// What was found of each `val`, of a specification of the contract's
    /// own.
    vals: Option<Vals>,
    /// The specification's files, each its name and its text.
    files: &'t [(String, String)],
    sources: Sources,
    problems: Vec<Phrase>,
}

impl Telling<'_> {
    fn main(&mut self) {
        let main = &self.said.main;
        let mut defs = self.spec.files.iter().flat_map(|file| &file.defs);
        if !defs.any(|def| def.kind == Kind::Module && def.name == *main) {
            let file = &self.said.file;
            self.problems.push(Phrase::new(
                format!("{file} has no module `{main}`"),
                format!("{file} にモジュール `{main}` がない"),
            ));
        }
    }

    /// The properties: each of a pattern's, and else each invariant.
    fn properties(&mut self) -> Vec<Property> {
        let given = self.given;
        let ids: Vec<(String, String, Status)> = match given.standings {
            Some(standings) => (standings.iter())
                .map(|one| {
                    let says = given.titles.get(&one.id).cloned().unwrap_or_default();
                    (one.id.clone(), says, one.status)
                })
                .collect(),
            None => (given.invariants.iter())
                .map(|one| (one.id.clone(), one.says.clone(), status(one)))
                .collect(),
        };
        ids.into_iter()
            .map(|(id, says, status)| self.property(id, says, status))
            .collect()
    }

    fn property(&mut self, id: String, says: String, status: Status) -> Property {
        let val = self.said.properties.get(&id).cloned();
        let mut at = None;
        let mut expr = Vec::new();
        if let Some(name) = &val {
            if let Some((file, def)) = self.spec.def(name) {
                let text = &self.spec.files[file];
                at = token(file, text, (def.from, def.from), name).ok();
                expr = self.spec.pieces(text.body(def), &self.fields);
            } else if !self.spec.files.is_empty() {
                let file = &self.said.file;
                self.problems.push(Phrase::new(
                    format!("{file} has no `{name}`, which is to say {id}"),
                    format!("{file} に、{id} の `{name}` がない"),
                ));
            }
        }
        let found = match (&val, &self.vals) {
            (Some(val), Some(vals)) => vals.of(val, &self.said.main, self.files),
            _ => Found::default(),
        };
        Property {
            status: if status == Status::NotVerified
                && found.is == Is::Breaks
                && self.given.standings.is_none()
            {
                Status::Broken
            } else {
                status
            },
            id,
            says,
            val,
            at,
            expr,
            found,
        }
    }

    fn pair(&mut self, pair: &PairSaid, group: Option<Group>, exprs: &[OfVal<'_>]) -> Pair {
        let mut defs: Vec<(&String, &Def)> = Vec::new();
        for symbol in &pair.symbols {
            match self.spec.symbol(symbol) {
                Some((_, def)) => defs.push((symbol, def)),
                None if self.spec.files.is_empty() => {}
                None => self.unknown(symbol, &pair.id),
            }
        }
        let links: Vec<Link> = (pair.links.iter().zip(1..))
            .map(|(link, n)| self.link(pair, link, n))
            .collect();
        let named: Vec<&Place> = pair.links.iter().flat_map(|link| &link.code).collect();
        let watched: Vec<Watched> = (named.iter())
            .map(|place| self.given.watched(place))
            .collect();
        let code = pair.code.clone().or_else(|| {
            let name = named.iter().find_map(|place| place.has.clone())?;
            Some(Named { name, kind: None })
        });
        Pair {
            id: pair.id.clone(),
            group: group.unwrap_or_else(|| {
                let is_state = (defs.first())
                    .is_some_and(|(_, def)| matches!(def.kind, Kind::Var | Kind::Type | Kind::Val));
                if is_state { Group::State } else { Group::Rule }
            }),
            symbols: pair.symbols.clone(),
            quint: match defs.as_slice() {
                [(symbol, def)] if **symbol == def.name && !def.kind.is_rule() => def.says.clone(),
                _ => pair.symbols.join(" · "),
            },
            value: defs.first().and_then(|(_, def)| def.value.clone()),
            code,
            says: pair.says.clone(),
            why: pair.why.clone(),
            map: pair
                .see
                .iter()
                .filter_map(|see| self.given.on_map(see))
                .collect(),
            links,
            state: pair
                .state
                .map_or_else(|| State::Code(Watched::of_all(&watched)), State::Taken),
            test: pair.test.clone(),
            switches: pair.switches.clone(),
            scenarios: self.scenarios(pair),
            affects: Self::affects(&pair.symbols, exprs),
        }
    }

    fn unknown(&mut self, symbol: &str, id: &str) {
        let file = &self.said.file;
        self.problems.push(Phrase::new(
            format!("{file} has no `{symbol}`, for {id}"),
            format!("{file} に `{symbol}` がない（{id}）"),
        ));
    }

    /// The scenarios the pair decides: those it names, and those of its
    /// switches.
    fn scenarios(&mut self, pair: &PairSaid) -> Vec<String> {
        let standings = self.given.standings.unwrap_or_default();
        let known = standings.iter().flat_map(|one| &one.scenarios);
        let mut all = pair.scenarios.clone();
        for scenario in &pair.scenarios {
            if !known.clone().any(|one| one.id == Some(scenario.as_str())) {
                let id = &pair.id;
                self.problems.push(Phrase::new(
                    format!("the contract's pattern has no scenario `{scenario}`, for {id}"),
                    format!("契約にシナリオ `{scenario}` がない（{id}）"),
                ));
            }
        }
        for switch in &pair.switches {
            if let Some(scenarios) = (self.given.decided_by)(switch) {
                all.extend(scenarios);
            } else {
                let id = &pair.id;
                self.problems.push(Phrase::new(
                    format!("the contract's pattern has no switch `{switch}`, for {id}"),
                    format!("契約に設定 `{switch}` がない（{id}）"),
                ));
            }
        }
        let mut seen = BTreeSet::new();
        all.retain(|scenario| seen.insert(scenario.clone()));
        all
    }

    fn affects(symbols: &[String], exprs: &[OfVal<'_>]) -> Vec<Affects> {
        let each = exprs.iter().filter_map(|(property, named)| {
            let direct = symbols.iter().any(|one| named.contains_key(one.as_str()));
            let reached = named.iter().filter(|(_, behind)| {
                let mut symbols = symbols.iter();
                symbols.any(|symbol| behind.contains(defined(symbol)))
            });
            let through: Vec<String> = if direct {
                Vec::new()
            } else {
                reached.map(|(of, _)| (*of).to_owned()).collect()
            };
            (direct || !through.is_empty()).then(|| Affects {
                property: (*property).to_owned(),
                direct,
                through,
            })
        });
        each.collect()
    }

    fn link(&mut self, pair: &PairSaid, link: &LinkSaid, n: usize) -> Link {
        for symbol in &link.symbols {
            let is_known = self.spec.files.is_empty() || self.spec.symbol(symbol).is_some();
            if !is_known && !pair.symbols.contains(symbol) {
                self.unknown(symbol, &pair.id);
            }
        }
        let quint = link.quint.iter().filter_map(|spot| self.spot(pair, spot));
        let quint = quint.collect();
        let code = link.code.iter().filter_map(|place| {
            if self.given.alone {
                return None;
            }
            self.sources.token(self.given, &pair.id, place)
        });
        Link {
            n,
            says: link.says.clone(),
            quint,
            code: code.collect(),
            note: link.note.clone(),
            tag: link.tag.clone(),
            gap: link.gap,
            symbols: link.symbols.clone(),
        }
    }

    /// Where `spot` is in the specification.
    fn spot(&mut self, pair: &PairSaid, spot: &Spot) -> Option<Token> {
        let (has, within) = match spot {
            Spot::Text(has) => (has, None),
            Spot::In(said) => (&said.has, Some(&said.within)),
        };
        let mut times = 0;
        let found = if let Some(name) = within {
            self.spec.within(name).and_then(|(file, def)| {
                let text = &self.spec.files[file];
                let found = token(file, text, (def.from, def.to), has);
                found.map_err(|more| times = more).ok()
            })
        } else {
            let all = self.spec.files.iter().enumerate();
            let all = all.map(|(place, file)| token(place, file, (1, file.lines.len()), has));
            let all: Vec<Result<Token, usize>> = all.collect();
            times = all.iter().map(|one| one.err().unwrap_or(1)).sum();
            all.into_iter().find_map(Result::ok).filter(|_| times == 1)
        };
        if found.is_none() && !self.spec.files.is_empty() {
            let (file, id) = (&self.said.file, &pair.id);
            let (place, place_ja) = match within {
                Some(within) => (
                    format!("`{within}` of {file}"),
                    format!("{file} の `{within}`"),
                ),
                None => (file.clone(), file.clone()),
            };
            self.problems.push(match times {
                0 => Phrase::new(
                    format!("`{has}` is not in {place}, for {id}"),
                    format!("{place_ja} に `{has}` がない（{id}）"),
                ),
                _ => Phrase::new(
                    format!(
                        "`{has}` is in {place} {times} times, for {id}: name the definition it \
                         is in, or more of its line"
                    ),
                    format!(
                        "{place_ja} に `{has}` が {times} か所ある（{id}）。定義の名前か、行の続きも\
                         指定する"
                    ),
                ),
            });
        }
        found
    }

    fn seen(&self, seen: &Observed) -> Seen {
        let quint = self.spec.pieces(&seen.quint, &self.fields);
        let symbols: BTreeSet<String> = quint.iter().filter_map(|one| one.symbol.clone()).collect();
        Seen {
            id: seen.id.clone(),
            symbols: symbols.into_iter().collect(),
            quint,
            by: seen.by.clone(),
            says: seen.says.clone(),
        }
    }
}

/// How an invariant of a contract of no pattern stands by its evidence.
fn status(invariant: &Invariant) -> Status {
    let tally = &invariant.proof.tally;
    if tally.non_conformant > 0 {
        Status::Broken
    } else if tally.conformant == 0 {
        Status::NotVerified
    } else if tally.stale > 0 {
        Status::Stale
    } else {
        Status::Verified
    }
}

impl Given<'_> {
    fn watched(&self, place: &Place) -> Watched {
        let (file, _) = place.parts();
        grounds::watched(
            file,
            place.has.is_some(),
            place.comment,
            self.measured,
            self.watch,
        )
    }

    fn on_map(&self, see: &Ref) -> Option<OnMap> {
        let (kind, id, to) = match see {
            Ref::Node(id) => ("node", id, None),
            Ref::State(id) => ("state", id, None),
            Ref::Place(id) => ("place", id, None),
            Ref::Line([from, to]) => ("line", from, Some(to.clone())),
            Ref::Code(_) => return None,
        };
        let link = self.atlas.link(see);
        Some(OnMap {
            kind,
            id: id.clone(),
            to,
            name: link.text,
            missing: link.missing,
        })
    }
}

/// The files of the code that are named, each read once.
#[derive(Default)]
struct Sources(Vec<OfCode>);

struct OfCode {
    file: String,
    /// Its path and its lines, or why it is not read.
    read: Result<(std::path::PathBuf, Vec<String>), Phrase>,
    /// The lines named of it, from 1.
    named: BTreeSet<usize>,
    watch: Vec<Watched>,
    problems: Vec<Phrase>,
    /// The same, each with the pair that names it.
    each: Vec<Phrase>,
    of: BTreeSet<String>,
    lost: BTreeSet<String>,
}

impl Sources {
    /// Where the text that `place` names is now: in its lines, or else
    /// where in the file it is once.
    fn token(&mut self, given: &Given<'_>, pair: &str, place: &Place) -> Option<Token> {
        let (file, lines) = place.parts();
        let nth = self.0.iter().position(|one| one.file == file);
        let nth = nth.unwrap_or_else(|| {
            let read = grounds::text(&given.places.within.join(file), given.places.root);
            self.0.push(OfCode {
                file: file.to_owned(),
                read: read
                    .map(|(path, text)| (path, text.lines().map(str::to_owned).collect()))
                    .map_err(|why| why.says(file)),
                named: BTreeSet::new(),
                watch: Vec::new(),
                problems: Vec::new(),
                each: Vec::new(),
                of: BTreeSet::new(),
                lost: BTreeSet::new(),
            });
            self.0.len() - 1
        });
        let of_code = &mut self.0[nth];
        of_code.watch.push(given.watched(place));
        of_code.of.insert(pair.to_owned());
        let Ok((_, text)) = &of_code.read else {
            of_code.lost.insert(pair.to_owned());
            return None;
        };
        match found(text, lines, place.has.as_deref()) {
            Ok((line, from, to)) => {
                of_code.named.insert(line);
                if let (Some((from, to)), None) = (lines, &place.has) {
                    of_code.named.extend(from..=to.min(text.len()));
                }
                Some(Token::in_line(nth, line, &text[line - 1], from, to))
            }
            Err(why) => {
                let has = place.has.as_deref().unwrap_or_default();
                of_code.problems.push(why.says(file, has, None));
                let named = why.says(file, has, Some(pair));
                if !of_code.each.contains(&named) {
                    of_code.each.push(named);
                }
                of_code.lost.insert(pair.to_owned());
                None
            }
        }
    }

    fn told(self, given: &Given<'_>) -> Vec<Source> {
        let told = self.0.into_iter().map(|one| {
            let (path, text) = match one.read {
                Ok((path, text)) => (Some(path), text),
                Err(why) => {
                    let pairs: Vec<&str> = one.lost.iter().map(String::as_str).collect();
                    let each = Phrase::new(
                        format!("{}, for {}", why.en, pairs.join(", ")),
                        format!("{}（{}）", why.ja, pairs.join("、")),
                    );
                    return Source {
                        file: one.file,
                        href: None,
                        watch: Watched::of_all(&one.watch),
                        lines: Vec::new(),
                        problem: Some(why),
                        of: one.of,
                        lost: one.lost,
                        each: vec![each],
                    };
                }
            };
            let shown: BTreeSet<usize> = (one.named.iter())
                .flat_map(|line| line.saturating_sub(AROUND).max(1)..=line + AROUND)
                .filter(|line| *line <= text.len())
                .collect();
            let first = one.named.first().copied().unwrap_or(1);
            Source {
                href: path
                    .filter(|_| !given.alone)
                    .map(|path| format!("cox://open{}#L{first}", path.display())),
                file: one.file,
                watch: Watched::of_all(&one.watch),
                lines: (shown.into_iter())
                    .map(|n| Line {
                        n,
                        text: text[n - 1].clone(),
                    })
                    .collect(),
                problem: (!one.problems.is_empty()).then(|| {
                    let each = |of: fn(&Phrase) -> &str| one.problems.iter().map(of);
                    Phrase::new(
                        each(|one| &one.en).collect::<Vec<_>>().join("; "),
                        each(|one| &one.ja).collect::<Vec<_>>().join("。"),
                    )
                }),
                of: one.of,
                lost: one.lost,
                each: one.each,
            }
        });
        told.collect()
    }
}

/// Why a text of the code is not found.
enum Lost {
    /// The file has this many lines, and fewer than are named.
    Short(usize),
    Gone,
    /// It is there this many times.
    Several(usize),
}

impl Lost {
    /// Why, in a sentence: with the `pair` that names the text, where each
    /// is told on its own.
    fn says(&self, file: &str, has: &str, pair: Option<&str>) -> Phrase {
        let (of, of_ja) = match pair {
            Some(id) => (format!(", for {id}"), format!("（{id}）")),
            None => Default::default(),
        };
        match self {
            Self::Short(lines) => Phrase::new(
                format!("{file} has only {lines} lines{of}"),
                format!("{file} は {lines} 行しかない{of_ja}"),
            ),
            Self::Gone => Phrase::new(
                format!("`{has}` is not in {file} any more{of}"),
                format!("{file} に `{has}` がない{of_ja}"),
            ),
            Self::Several(times) => Phrase::new(
                format!("`{has}` is in {file} {times} times{of}: say its lines, as `{file}:22-26`"),
                format!(
                    "{file} に `{has}` が {times} か所ある{of_ja}。`{file}:22-26` \
                     のように行も指定する"
                ),
            ),
        }
    }
}

/// Where `has` is in `text`: its line, from 1, and the bytes of that. Of
/// a text of several lines, the first is what is found. With no text, it
/// is the first of `lines`.
fn found(
    text: &[String],
    lines: Option<(usize, usize)>,
    has: Option<&str>,
) -> Result<(usize, usize, usize), Lost> {
    let Some(has) = has else {
        let (from, _) = lines.unwrap_or((1, 1));
        let line = text.get(from - 1).ok_or(Lost::Short(text.len()))?;
        let indent = line.len() - line.trim_start().len();
        return Ok((from, indent, line.trim_end().len().max(indent)));
    };
    let mut parts = has.split('\n');
    let head = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let goes_on = |n: usize| {
        let after = rest.iter().enumerate();
        let last = rest.len();
        let mut after = after.map(|(nth, part)| {
            let line = text.get(n + nth);
            line.is_some_and(|line| {
                if nth + 1 == last {
                    line.starts_with(part)
                } else {
                    line == part
                }
            })
        });
        after.all(|is| is)
    };
    let all = text.iter().zip(1..).flat_map(|(line, n)| {
        let at = quint::whole_words(line, head);
        at.filter(move |at| rest_is_empty(has) || at + head.len() == line.len())
            .map(move |at| (n, at, at + head.len()))
    });
    let all: Vec<(usize, usize, usize)> = all.filter(|(n, ..)| goes_on(*n)).collect();
    let near = lines.and_then(|(from, to)| {
        let mut near = all.iter().filter(|(n, ..)| (from..=to).contains(n));
        near.next()
    });
    match (near, all.as_slice()) {
        (Some(near), _) => Ok(*near),
        (None, [only]) => Ok(*only),
        (None, []) => Err(Lost::Gone),
        (None, several) => Err(Lost::Several(several.len())),
    }
}

fn rest_is_empty(has: &str) -> bool {
    !has.contains('\n')
}
