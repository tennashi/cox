//! What to change of a contract whose own rules break a property: the
//! switches are turned one by one and together, and each time the rules
//! are played through every scenario again. So a change that mends one
//! property and breaks another is told with what it breaks. The page alone
//! is told it.

use std::collections::BTreeSet;

use super::declared::{Declared, Identifies, MatchBy, Property, Retry, Var, When, World};
use super::fields::word_of;
use super::run::Run;
use super::scenario::Scenario;
use super::status::by_rules;
use super::words::listed;
use crate::contracts::trace::Judged;

/// A way to turn a switch, or the two that go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// A key for each intent, which the server matches by.
    Key,
    When(When),
    /// Nothing is sent again once the server looks no more.
    Within,
    SameTx,
}

impl Turn {
    /// Those that would change `world`.
    fn all(world: &World) -> Vec<Self> {
        let mut all = Vec::new();
        if world.server.match_by.is != MatchBy::Key {
            all.push(Self::Key);
        }
        let others = [When::Any, When::UndeliveredOnly].into_iter();
        let others = others.filter(|when| *when != world.server.when.is);
        all.extend(others.map(Self::When));
        if world.retries() && world.resends_past_window() {
            all.push(Self::Within);
        }
        if !world.server.same_tx.is {
            all.push(Self::SameTx);
        }
        all
    }

    fn turn(self, world: &mut World) {
        match self {
            Self::Key => {
                world.client.identifies_intent.is = Identifies::KeyPerIntent;
                world.server.match_by.is = MatchBy::Key;
            }
            Self::When(when) => world.server.when.is = when,
            Self::Within => {
                world.person.retry_on_error.is = Retry::Manual {
                    within: Some(world.server.window.is.clone()),
                };
            }
            Self::SameTx => world.server.same_tx.is = true,
        }
    }

    /// What to write, as code.
    fn code(self, world: &World) -> String {
        match self {
            Self::Key => "`match_by: key`".to_owned(),
            Self::When(when) => format!("`when: {}`", word_of(&When::ALL, when)),
            Self::Within => format!("`within: {}`", world.server.window.is.text),
            Self::SameTx => "`same_tx: true`".to_owned(),
        }
    }

    /// What to do, as a noun and what it is done to.
    fn does(self, world: &World) -> String {
        let code = self.code(world);
        match self {
            Self::Key => {
                format!("Add a key for each intent to the request, and match by key ({code})")
            }
            Self::When(When::Any) => {
                format!("Give the kept answer even when it was delivered ({code})")
            }
            Self::When(_) => format!("Give only an answer that was not delivered ({code})"),
            Self::Within => format!(
                "Do not resend once answers are no longer looked for ({code} of `retry_on_error`)"
            ),
            Self::SameTx => format!("Put the writes in one transaction ({code})"),
        }
    }
}

/// Some switches turned together, and what the rules break then.
struct Tried {
    turns: Vec<Turn>,
    breaks: BTreeSet<String>,
}

/// What every way to turn the switches of a contract comes to.
pub(super) struct Advice<'d> {
    declared: &'d Declared,
    breaks: BTreeSet<String>,
    /// The fewest turned first.
    tried: Vec<Tried>,
}

impl<'d> Advice<'d> {
    pub fn of(declared: &'d Declared) -> Self {
        let turns = Turn::all(&declared.world);
        let sets = 1_u32..1 << turns.len();
        let sets = sets.map(|set| -> Vec<Turn> {
            let chosen = turns.iter().enumerate();
            let chosen = chosen.filter(|(place, _)| set >> place & 1 == 1);
            chosen.map(|(_, turn)| *turn).collect()
        });
        // A switch is turned one way at a time.
        let whens = |set: &Vec<Turn>| {
            let whens = set.iter().filter(|turn| matches!(turn, Turn::When(_)));
            whens.count()
        };
        let mut sets: Vec<Vec<Turn>> = sets.filter(|set| whens(set) < 2).collect();
        sets.sort_by_key(Vec::len);
        let tried = sets.into_iter().map(|turns| Tried {
            breaks: broken(&declared.turned(|world| turns.iter().for_each(|one| one.turn(world)))),
            turns,
        });
        Self {
            breaks: broken(declared),
            tried: tried.collect(),
            declared,
        }
    }

    /// What to change for `target` to hold by the rules; none when no
    /// switch does it, or the rules break it in no scenario of its own.
    pub fn says(&self, target: &str) -> Option<String> {
        if !self.breaks.contains(target) {
            return None;
        }
        let mends = |tried: &&Tried| !tried.breaks.contains(target);
        let spoils = |tried: &&Tried| !tried.breaks.is_subset(&self.breaks);
        let best = self
            .tried
            .iter()
            .filter(mends)
            .find(|tried| !spoils(tried))
            .or_else(|| self.tried.iter().find(mends))?;
        let world = &self.declared.world;
        let does = |turns: &[Turn]| -> String {
            let does: Vec<String> = turns.iter().map(|turn| turn.does(world)).collect();
            does.join(". ")
        };
        let mut says = vec![format!("{}.", does(&best.turns))];
        let smaller = self.tried.iter().filter(mends).filter(spoils);
        let mut smaller = smaller.filter(|tried| tried.turns.len() <= best.turns.len());
        if let Some(tried) = smaller.next() {
            let codes: Vec<String> = tried.turns.iter().map(|turn| turn.code(world)).collect();
            let codes = listed(codes);
            let only = if tried.turns.len() < best.turns.len() {
                "only "
            } else {
                ""
            };
            let newly = self.newly(&tried.breaks);
            says.push(format!("Changing {only}{codes} newly breaks {newly}."));
        }
        let whole = self.tried.iter().find(|tried| tried.breaks.is_empty());
        if let Some(whole) = whole.filter(|_| !best.breaks.is_empty()) {
            let rest = whole.turns.iter().filter(|turn| !best.turns.contains(turn));
            let rest: Vec<Turn> = rest.copied().collect();
            let added = rest.len() + best.turns.len() == whole.turns.len();
            let (turns, too) = if added {
                (&rest, " too")
            } else {
                (&whole.turns, "")
            };
            let does = does(turns);
            says.push(format!(
                "For every property to hold, this is needed{too}: {does}."
            ));
        }
        Some(says.join(" "))
    }

    /// The first of `breaks` that the contract does not break now, as
    /// `no-dropped-order` and its scenario, and how many more there are.
    fn newly(&self, breaks: &BTreeSet<String>) -> String {
        let new: Vec<&String> = breaks.difference(&self.breaks).collect();
        let first = self.targets().find(|(target, ..)| new.contains(&target));
        let first = first.map_or_else(String::new, |(_, property, scenario)| {
            format!("`{}` ({})", property.id, scenario.short(self.declared))
        });
        match new.len() {
            0 | 1 => first,
            n => format!("{first} and {} more", n - 1),
        }
    }

    fn targets(&self) -> impl Iterator<Item = (String, &Property, Scenario)> {
        targets(self.declared)
            .map(|(_, property, scenario)| (property.target(scenario), property, scenario))
    }

    /// What a contract that says `other` would break that this one does
    /// not, if anything.
    pub fn with(&self, other: Other) -> Option<String> {
        let breaks = broken(&self.declared.turned(|world| other.turn(world)));
        (!breaks.is_subset(&self.breaks)).then(|| self.newly(&breaks))
    }
}

fn targets(declared: &Declared) -> impl Iterator<Item = (usize, &Property, Scenario)> {
    let properties = declared.properties.iter().enumerate();
    properties.flat_map(|(place, property)| {
        let scenarios = declared.scenarios(property).into_iter();
        scenarios.map(move |scenario| (place, property, scenario))
    })
}

/// What the rules of `declared` break, as a check names it.
fn broken(declared: &Declared) -> BTreeSet<String> {
    let breaks = targets(declared).filter(|(place, _, scenario)| {
        let finding = by_rules(declared, *place, *scenario);
        finding.is_some_and(|finding| finding.verdict.is == Judged::NonConformant)
    });
    breaks
        .map(|(_, property, scenario)| property.target(scenario))
        .collect()
}

/// Another value of a switch by which the server tells a resend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Other {
    When(When),
    MatchBy(MatchBy),
}

impl Other {
    fn all(world: &World) -> Vec<Self> {
        let when = When::ALL.iter().map(|(_, when)| *when);
        let when = when.filter(|when| *when != world.server.when.is);
        let match_by = MatchBy::ALL.iter().map(|(_, match_by)| *match_by);
        let match_by = match_by.filter(|match_by| *match_by != world.server.match_by.is);
        when.map(Self::When)
            .chain(match_by.map(Self::MatchBy))
            .collect()
    }

    fn turn(self, world: &mut World) {
        match self {
            Self::When(when) => world.server.when.is = when,
            Self::MatchBy(match_by) => world.server.match_by.is = match_by,
        }
    }

    pub(super) fn var(self) -> Var {
        match self {
            Self::When(_) => Var::When,
            Self::MatchBy(_) => Var::MatchBy,
        }
    }

    /// As the contract would say it.
    pub(super) fn code(self) -> String {
        match self {
            Self::When(when) => format!("`when: {}`", word_of(&When::ALL, when)),
            Self::MatchBy(match_by) => {
                format!("`match_by: {}`", word_of(&MatchBy::ALL, match_by))
            }
        }
    }
}

impl Run<'_> {
    /// The contract the server did as, by one switch turned another way,
    /// where it did something else than this one says.
    pub(super) fn follows(&self) -> Option<Other> {
        let world = &self.declared.world;
        Other::all(world).into_iter().find(|other| {
            let mut turned = world.clone();
            other.turn(&mut turned);
            let ruled = self.ruled_by(&turned);
            ruled.iter().all(|one| one.rule.is_some() && !one.parts())
        })
    }
}
