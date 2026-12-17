//! A contract of a pattern beside its evidence: which record tells of
//! which run, what to look at first by property and scenario, and when it
//! was checked. What each property comes to is the pattern's to say
//! ([`Pattern::standings`], [`Pattern::page`]), and what needs attention
//! is [`super::attention`]'s: the rows here are told from that list alone.
//! The page is told all of it in Japanese.

use std::collections::BTreeSet;
use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;

use super::attention::{Attention, Needs};
use super::drawn::{Contract, Drawing, Finding, Invariant, Mutation, Record};
use super::evidence::{Baseline, Outcome};
use super::fresh::{Fresh, Why};
use super::grounds::{self, Excerpt, Places};
use crate::japanese::{self, Phrase};
use crate::pattern::{
    Case, Given, Ground, Grounded, Modelled, Mutated, Page, Part, Pattern, Promise, Proven, Ran,
    Standing, Status, Tone, listed,
};

/// The pattern a contract is drawn with.
pub(super) struct OfPattern<'d> {
    pub pattern: &'d Pattern,
    /// The contract's file, and the folder that holds its `contracts`.
    pub written: &'d str,
    pub within: &'d Path,
    /// Every run of it.
    pub runs: Vec<Ran>,
}

/// A contract of a pattern in the pattern's own words.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Patterned {
    /// The code it rests on.
    #[serde(skip)]
    pub grounded: Grounded,
    /// Each property in the contract's order.
    #[serde(skip)]
    pub properties: Vec<Standing>,
    /// What the page shows of it; none for a list, which reads no run.
    #[serde(flatten)]
    pub sheet: Option<Sheet>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sheet {
    #[serde(flatten)]
    pub page: Page,
    pub headline: Said,
    /// What to look at first.
    pub rows: Vec<Row>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<Checked>,
    /// The contract's own file, as it is written.
    pub written: String,
}

/// What it all comes to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Said {
    pub tone: Tone,
    pub says: String,
}

/// What there is to look at of one kind, or of one broken property.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub kind: Of,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property: Option<String>,
    pub tone: Tone,
    /// What is of no scenario, or of all of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub says: Vec<Part>,
    pub scenarios: Vec<Jump>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    Broken,
    Mismatch,
    Stale,
    /// Not run in every way there is to.
    Partial,
    NotVerified,
    /// Not run in the model.
    Model,
    /// A mutation that no test caught, or that was not run.
    Gap,
    /// A check could not tell.
    Inconclusive,
    Drift,
    /// Rests on code whose changes are not seen.
    NotWatched,
    /// Anything else, or what Cox cannot tell.
    NotTold,
}

impl Of {
    fn tone(self) -> Tone {
        match self {
            Self::Broken => Tone::Bad,
            Self::Stale => Tone::Stale,
            Self::NotVerified | Self::Model => Tone::None,
            _ => Tone::Look,
        }
    }
}

/// A scenario of a property, to go to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Jump {
    pub property: String,
    pub scenario: String,
    pub name: String,
    pub vars: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Checked {
    pub says: String,
    pub stale: bool,
}

pub(super) fn patterned(
    drawing: &Drawing<'_>,
    of: &OfPattern<'_>,
    invariants: &[Invariant],
) -> Patterned {
    let places = Places {
        within: of.within,
        root: drawing.root,
    };
    let rests = |ground: &Ground| grounds::rests(ground, places, drawing.measured, drawing.watch);
    let recorded = |target: &str, trace: &str| {
        let invariant = invariants.iter().find(|one| one.id == target);
        let mut records = invariant.into_iter().flat_map(|one| &one.proof.records);
        let of_it = records.find(|record| {
            record.current && record.trace.as_ref().is_some_and(|link| link.text == trace)
        });
        match of_it.map(|record| &record.fresh) {
            None => Proven::None,
            Some(Fresh::Fresh) => Proven::Fresh,
            Some(Fresh::Stale { why }) => Proven::Stale {
                files: changed(why).cloned().collect(),
                why: Phrase::new(
                    listed(why.iter().map(ToString::to_string)),
                    why.iter().map(Why::tells).collect::<Vec<_>>().join("、"),
                ),
            },
            Some(Fresh::Unknown { why }) => Proven::Stale {
                why: why.clone(),
                files: Vec::new(),
            },
        }
    };
    Patterned {
        grounded: of.pattern.grounded(&rests),
        properties: of.pattern.standings(&of.runs, &recorded),
        sheet: None,
    }
}

/// The files that make a record stale.
fn changed(why: &[Why]) -> impl Iterator<Item = &String> {
    why.iter().flat_map(|why| match why {
        Why::Changed { files, .. } | Why::Uncommitted { files, .. } => files.as_slice(),
        Why::Rewritten | Why::Another => &[],
    })
}

/// What the page shows of `contract`, once what needs attention of it is
/// told.
pub(super) fn sheet(contract: &Contract, of: &OfPattern<'_>) -> Option<Sheet> {
    let patterned = contract.pattern.as_ref()?;
    let mutations: Vec<Mutated> = contract.mutations.iter().map(mutated).collect();
    let page = of.pattern.page(&Given {
        grounded: &patterned.grounded,
        standings: &patterned.properties,
        runs: &of.runs,
        mutations: &mutations,
    });
    let attention = &contract.attention;
    Some(Sheet {
        headline: Said {
            tone: if attention.iter().any(|one| one.kind == Needs::Broken) {
                Tone::Bad
            } else if attention.is_empty() {
                Tone::Ok
            } else {
                Tone::Look
            },
            says: contract.headline.page.clone(),
        },
        rows: rows(contract, &page),
        checked: checked(contract),
        written: of.written.to_owned(),
        page,
    })
}

/// A mutation by the records of it that count: what one of them let by is
/// what it came to, whatever the others caught.
fn mutated(mutation: &Mutation) -> Mutated {
    let records = mutation.records.iter().filter(|record| record.current);
    let of = |outcome: Outcome| {
        let mut records = records.clone();
        records.find(|record| record.said == Finding::Result(outcome))
    };
    let (result, record) = [Outcome::Survived, Outcome::Killed]
        .into_iter()
        .find_map(|outcome| Some((outcome, of(outcome)?)))
        .map_or((Outcome::NotRun, None), |(outcome, record)| {
            (outcome, Some(record))
        });
    let diff = record.and_then(|record| record.diff.as_deref());
    Mutated {
        id: mutation.id.clone(),
        breaks: mutation.breaks.clone(),
        result,
        stale: record.is_some_and(|record| matches!(record.fresh, Fresh::Stale { .. })),
        diff: diff.map(Excerpt::of_diff),
        failed: record.map_or_else(Vec::new, |record| record.failed.clone()),
        already_failing: match record.and_then(|record| record.baseline.as_ref()) {
            Some(Baseline::Told(tests)) => tests.clone(),
            Some(Baseline::NotTold) | None => Vec::new(),
        },
        protects: (mutation.protects.iter())
            .map(|protected| protected.id.clone())
            .collect(),
    }
}

/// The rows of one page, as they are told.
struct Rows<'p> {
    page: &'p Page,
    all: Vec<Row>,
}

fn rows(contract: &Contract, page: &Page) -> Vec<Row> {
    let mut rows = Rows {
        page,
        all: Vec::new(),
    };
    for one in &contract.attention {
        rows.add(one);
    }
    rows.all.iter_mut().for_each(|row| row.folded(page));
    rows.all
}

type Place<'p> = (&'p Promise, &'p Case);

impl<'p> Rows<'p> {
    fn cases(&self) -> impl Iterator<Item = Place<'p>> + use<'p> {
        let properties = self.page.properties.iter();
        properties.flat_map(|property| property.scenarios.iter().map(move |case| (property, case)))
    }

    fn add(&mut self, one: &Attention) {
        let before = self.jumps();
        let at: Vec<Place<'_>> = self.cases().filter(|place| is_at(one, *place)).collect();
        match one.kind {
            Needs::Broken | Needs::Mismatch => {
                for (property, case) in at {
                    let kind = match case.status {
                        Status::Broken => Of::Broken,
                        Status::Mismatch => Of::Mismatch,
                        _ => continue,
                    };
                    let todo = case.fix.as_ref().map(|fix| fix.todo.to_owned());
                    self.jump(kind, (property, case), todo);
                }
            }
            Needs::Unverified => {
                for (property, case) in at {
                    match case.status {
                        Status::Partial => {
                            let todo = format!("{}が未実行", case.missing.join("、"));
                            self.jump(Of::Partial, (property, case), Some(todo));
                        }
                        Status::NotVerified => self.jump(Of::NotVerified, (property, case), None),
                        _ => {}
                    }
                    if matches!(case.model, Some(Modelled::NotRun { says: None })) {
                        self.jump(Of::Model, (property, case), None);
                    }
                }
                self.mutations(one, "ミューテーション未実行");
            }
            Needs::Survived => self.mutations(one, "ミューテーション未検知"),
            Needs::Stale => {
                for (property, case) in at {
                    if matches!(case.model, Some(Modelled::NotRun { says: Some(_) })) {
                        let todo = "契約の変更前に実行".to_owned();
                        self.jump(Of::Model, (property, case), Some(todo));
                    } else {
                        self.jump(Of::Stale, (property, case), None);
                    }
                }
                self.mutations(one, "ミューテーションを再実行");
            }
            _ => {}
        }
        if self.jumps() == before && !self.told(one) {
            let kind = match one.kind {
                Needs::Broken => Of::Broken,
                Needs::Mismatch => Of::Mismatch,
                Needs::Stale => Of::Stale,
                Needs::Drift => Of::Drift,
                Needs::Inconclusive => Of::Inconclusive,
                Needs::Survived => Of::Gap,
                Needs::Unverified => Of::NotVerified,
                Needs::NotTold if !one.of.is_empty() => Of::NotWatched,
                Needs::Met | Needs::NoWayOut | Needs::NotTold => Of::NotTold,
            };
            self.all.push(Row {
                kind,
                property: None,
                tone: kind.tone(),
                says: vec![self.says(one)],
                scenarios: Vec::new(),
            });
        }
    }

    /// What `one` is, where it is of no scenario. What it rests on is told
    /// by the switches, whose own rows show the code and what to do.
    fn says(&self, one: &Attention) -> Part {
        let switches = self.page.world.iter().flat_map(|group| &group.switches);
        let of = switches.map(|switch| switch.key);
        let of: Vec<&'static str> = of.filter(|key| one.of.iter().any(|of| of == key)).collect();
        let (says, detail) = match &one.page {
            Some(page) => (&page.says, &page.detail),
            None => (&one.says, &one.detail),
        };
        if of.is_empty() || of.len() < one.of.len() {
            let all = std::iter::once(says).chain(detail).cloned();
            return Part::plain(japanese::sentences(all));
        }
        Part {
            text: if one.kind == Needs::Stale {
                "契約が指す行のコードが変更されている。".to_owned()
            } else {
                says.clone()
            },
            vars: of,
        }
    }

    fn jumps(&self) -> usize {
        self.all.iter().map(|row| row.scenarios.len()).sum()
    }

    /// Whether all that `one` is of is in a row already.
    fn told(&self, one: &Attention) -> bool {
        let mut broken = self.cases().filter(|place| is_at(one, *place));
        one.kind == Needs::Broken && broken.any(|(_, case)| case.status == Status::Broken)
    }

    /// Each mutation that `one` names, by the first scenario it is of.
    fn mutations(&mut self, one: &Attention, todo: &str) {
        for id in &one.at {
            let of_it = |(_, case): &Place<'_>| case.mutations.iter().any(|one| one.id == *id);
            if let Some(place) = self.cases().find(of_it) {
                self.jump(Of::Gap, place, Some(todo.to_owned()));
            }
        }
    }

    /// Adds a way to a scenario to the row of its kind, once.
    fn jump(&mut self, kind: Of, (property, case): Place<'_>, todo: Option<String>) {
        let own = (kind == Of::Broken).then(|| property.id.clone());
        let jump = Jump {
            property: property.id.clone(),
            scenario: case.id.clone(),
            name: case.name.clone(),
            vars: case.vars.clone(),
            todo,
        };
        let mut rows = self.all.iter_mut();
        match rows.find(|row| row.kind == kind && row.property == own && row.says.is_empty()) {
            Some(row) if row.scenarios.contains(&jump) => {}
            Some(row) => row.scenarios.push(jump),
            None => self.all.push(Row {
                kind,
                property: own,
                tone: kind.tone(),
                says: Vec::new(),
                scenarios: vec![jump],
            }),
        }
    }
}

/// Whether `one` is about a case, by its target, or by its property where
/// it is of no scenario of that.
fn is_at(one: &Attention, (property, case): Place<'_>) -> bool {
    let at = |id: &str| one.at.iter().any(|at| at == id);
    at(&case.target) || case.outside && at(&property.id)
}

impl Row {
    /// Says it in a word where it is so of every scenario there is, with
    /// nothing to tell one from another.
    fn folded(&mut self, page: &Page) {
        let cases = page.properties.iter().flat_map(|one| &one.scenarios);
        let all = cases.filter(|case| !case.outside).count();
        let alike = self.scenarios.iter().all(|jump| {
            let first = &self.scenarios[0];
            jump.todo == first.todo
        });
        if self.property.is_none() && all > 1 && self.scenarios.len() == all && alike {
            let todo = self.scenarios[0].todo.take();
            let todo = todo.map_or_else(String::new, |todo| format!(": {todo}"));
            self.says = vec![Part::plain(format!("全 {all} シナリオ{todo}"))];
            self.scenarios.clear();
        }
    }
}

/// When it was checked last, and whether that is of the code as it is.
fn checked(contract: &Contract) -> Option<Checked> {
    fn current<F>(records: &[Record<F>]) -> impl Iterator<Item = (Option<&String>, &Fresh)> {
        let current = records.iter().filter(|record| record.current);
        current.map(|record| (record.at.as_ref(), &record.fresh))
    }
    let targets = contract.targets().into_iter();
    let targets = targets.flat_map(|(_, proof)| current(&proof.records));
    let mutations = contract.mutations.iter();
    let mutations = mutations.flat_map(|mutation| current(&mutation.records));
    let records: Vec<(Option<&String>, &Fresh)> = targets.chain(mutations).collect();
    if records.is_empty() {
        return None;
    }
    let whys = records.iter().filter_map(|(_, fresh)| match fresh {
        Fresh::Stale { why } => Some(why),
        Fresh::Fresh | Fresh::Unknown { .. } => None,
    });
    let files: BTreeSet<&String> = whys.clone().flat_map(|why| changed(why)).collect();
    let since = match files.len() {
        0 if whys.count() > 0 => Some("確認後に契約が変更された".to_owned()),
        0 => None,
        n => Some(format!("確認後に {n} ファイルが変更された")),
    };
    if let Some(says) = since {
        return Some(Checked { says, stale: true });
    }
    let times = records.iter().filter_map(|(at, _)| *at);
    let newest = times.filter_map(|at| at.parse::<Timestamp>().ok()).max();
    let at = newest.map_or_else(
        || "確認済み".to_owned(),
        |at| {
            let at = at.to_zoned(TimeZone::system());
            format!("{} に確認", at.strftime("%Y-%m-%d %H:%M"))
        },
    );
    let unknown = |(_, fresh): &(_, &Fresh)| matches!(fresh, Fresh::Unknown { .. });
    let stale = records.iter().any(unknown);
    let current = if stale {
        "最新かどうか不明"
    } else {
        "最新"
    };
    Some(Checked {
        says: format!("{at}（{current}）"),
        stale,
    })
}
