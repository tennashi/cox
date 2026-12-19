//! `<trace>.check.json`, beside the trace: all that a check of the trace
//! against a contract found, written by [`crate::check`] and read here,
//! for the pages, `show_trace` and `show_contract`, which judge nothing.
//! It is the one place a verdict is kept: what it found of each contract
//! ([`Found`]) is the contract's evidence, read from here, so that what a
//! contract is told by goes when the run goes. Its form is here alone:
//! one for a trace bound once ([`CheckFile`]), and one for a trace bound
//! more than once ([`CheckOfSeveral`]), which says what was found through
//! each binding and the strictest of their verdicts. Beside the commit
//! and the time of [`Found`], it is a function of the bytes of the trace,
//! its lens and the contracts, and of what was given; and those two stay
//! as they were while the same is found and the commit still tells of the
//! code, so that the same check writes the same file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::drawn::{Judged, Mark, Trace};

/// What a check's file ends in. Never a trace.
pub(super) const CHECK: &str = ".check.json";

/// The hash of `bytes`, as a check's file writes it.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The file of the check of the trace whose file's name, without what
/// it ends in, is `stem`, in `folder`.
pub(crate) fn file_of(folder: &Path, stem: &str) -> PathBuf {
    folder.join(format!("{stem}{CHECK}"))
}

/// The text of a check's file: the same for the same check.
pub(crate) fn text(check: &Written) -> String {
    let mut text = match check {
        Written::One(check) => serde_json::to_string_pretty(check),
        Written::Several(check) => serde_json::to_string_pretty(check),
    }
    .unwrap_or_default();
    text.push('\n');
    text
}

/// The check `text` is, in the form it says it has: a file with
/// `bindings` is of a trace bound more than once.
fn read(text: &str) -> serde_json::Result<Written> {
    #[derive(Deserialize)]
    struct Form {
        bindings: Option<serde::de::IgnoredAny>,
    }
    let form: Form = serde_json::from_str(text)?;
    Ok(match form.bindings {
        Some(_) => Written::Several(serde_json::from_str(text)?),
        None => Written::One(serde_json::from_str(text)?),
    })
}

/// The check in `file` as it was written, if there is one that reads.
pub(crate) fn before(file: &Path) -> Option<Written> {
    read(&std::fs::read_to_string(file).ok()?).ok()
}

/// A binding as [`who`] tells it from the others: its contract, and its
/// fact and party, when it has them.
pub(crate) type Told<'t> = (&'t str, Option<(&'t str, &'t str)>);

/// How each binding is told from the others in a word: by its party,
/// with its fact when the party is bound twice, and with its contract
/// when that does not tell either; one with no party, by the invariants
/// it is of, with its contract when another is so too.
pub(crate) fn who(all: &[Told<'_>]) -> Vec<String> {
    let said = all.iter().map(|(contract, of)| {
        let same =
            |of: &dyn Fn(&Told<'_>) -> bool| all.iter().filter(|other| of(other)).count() > 1;
        let Some((fact, party)) = of else {
            return if same(&|other| other.1.is_none()) {
                format!("the invariants of {contract}")
            } else {
                "the invariants".to_owned()
            };
        };
        if !same(&|other| other.1.is_some_and(|of| of.1 == *party)) {
            (*party).to_owned()
        } else if !same(&|other| other.1 == Some((*fact, *party))) {
            format!("{party} on {fact}")
        } else {
            format!("{party} on {fact} by {contract}")
        }
    });
    said.collect()
}

/// The verdict of a trace bound more than once, from each binding's,
/// with who it is of: the strictest, at the first step a binding of that
/// verdict names, in that binding's words.
pub(crate) fn folded(verdicts: &[(&str, &Said)]) -> Said {
    let is = Judged::strictest(verdicts.iter().map(|(_, said)| said.is));
    let first = verdicts
        .iter()
        .filter(|(_, said)| Some(said.is) == is)
        .min_by_key(|(_, said)| said.at.unwrap_or(usize::MAX));
    match (is, first) {
        (Some(is @ (Judged::NonConformant | Judged::Inconclusive)), Some((who, said))) => Said {
            is,
            at: said.at,
            // A reason that begins with whose it is says so once.
            reason: if said.reason.starts_with(&format!("{who} ")) {
                said.reason.clone()
            } else {
                format!("{who}: {}", said.reason)
            },
        },
        _ => Said {
            is: Judged::Conformant,
            at: None,
            reason: format!("{} bindings were checked, each conformant.", verdicts.len()),
        },
    }
}

/// What the page, and `show_trace`, are told of a trace's check: what
/// its file says, and how the file stands against the trace and the
/// contract as they are now. Nothing of it is worked out again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Its file, from the project's folder.
    pub file: String,
    pub stands: Stands,
    /// The contract it was checked against, as `show_contract` takes
    /// it; none of a file that does not read, as the three below, and of
    /// a trace bound more than once, whose contracts are in `bindings`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<String>,
    /// Where the Map page shows that contract, while the project
    /// has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is: Option<Judged>,
    /// The step of the verdict, while the trace is as it was checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Each step it judged, with what it found there, while the trace is
    /// as it was checked: a step's number means another step once it is
    /// not. What it found conformant is at the step that showed it: where
    /// the asking party learned how its request went, or left an unknown
    /// situation.
    pub steps: Vec<Noted>,
    /// What was found through each binding, of a trace bound more than
    /// once: `is` above is the strictest of theirs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<OfParty>,
}

/// What a check found through one binding of several.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfParty {
    /// What tells it from the others, in a word (see [`who`]).
    pub who: String,
    /// Neither of a binding to a contract of invariants alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub party: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fact: Option<String>,
    /// As `show_contract` takes it.
    pub contract: String,
    /// Where the Map page shows it, while the project has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    pub is: Judged,
    /// The step of its verdict, while the trace is as it was checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    pub reason: String,
}

/// What a list says of a trace's check, with the trace not drawn: its
/// verdict, and how its file stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Glimpse {
    /// None of a file that does not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is: Option<Judged>,
    pub stands: Stands,
}

/// A step a check judged, and what it found there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Noted {
    pub at: usize,
    pub is: Judged,
    /// The rule, the way out or the invariant it was judged of, by its
    /// id: several may be judged at one step, in the same words. None of
    /// what is no cell of the contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    pub says: String,
    /// The binding it was found through, of a trace bound more than
    /// once, as [`OfParty::who`] says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
}

/// A request a check found to be a cell no rule of its contract decides:
/// what the Map page shows at that cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Met {
    /// The trace, as `show_trace` takes it.
    pub trace: String,
    /// `state/view/event`, by their ids.
    pub cell: String,
    /// The step the party learned at, while the trace is as it was
    /// checked.
    pub at: Option<usize>,
    pub says: String,
    pub stands: Stands,
}

/// How a check's file stands against what it was made from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Stands {
    /// The trace, its lens and the contract are as they were checked, or
    /// the trace is a run of a pattern, and the contract as it is now
    /// finds the same of it.
    Current,
    /// One of them changed since.
    Stale {
        trace: bool,
        contract: bool,
        /// Of a trace bound more than once, the contracts that changed,
        /// as `show_contract` takes them, each once.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        contracts: Vec<String>,
    },
    /// It cannot be told: the file does not read, or the contract's is
    /// gone.
    Unknown { why: String },
}

/// The check in `file`, beside a trace whose files hashed as `read`
/// when they were read just now, as the page is told it; none when
/// there is no such file. `shown` is how the file is named to the
/// human, and `contract` finds the file of a contract the check names,
/// as a check of the trace would find it now.
pub(super) fn shown(
    file: &Path,
    shown: String,
    contract: impl Fn(&str) -> Option<(PathBuf, String)>,
    read: &[Hashed],
) -> Option<Check> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => return Some(Check::unreadable(shown, &error)),
    };
    let check = match self::read(&text) {
        Ok(check) => check,
        Err(error) => return Some(Check::unreadable(shown, &error)),
    };
    let parts = check.parts();
    let trace = check.trace() != read;
    let mut changed = false;
    let mut contracts: Vec<String> = Vec::new();
    let mut gone = None;
    // Named as `show_contract` takes it, as the check told it, with the
    // Map page's address of it when the project has it.
    let mut named: Vec<(String, Option<String>)> = Vec::new();
    for part in &parts {
        let found = contract(&part.contract.name);
        named.push(match &found {
            Some((_, name)) => (name.clone(), Some(contract_href(name))),
            None => (part.contract.name.clone(), None),
        });
        match found.and_then(|(file, _)| std::fs::read(file).ok()) {
            Some(bytes) if sha256(&bytes) != part.contract.sha256 => {
                changed = true;
                let name = &named[named.len() - 1].0;
                if parts.len() > 1 && !contracts.contains(name) {
                    contracts.push(name.clone());
                }
            }
            Some(_) => {}
            None => gone = gone.or(Some(&part.contract.name)),
        }
    }
    let stands = match gone {
        Some(gone) => Stands::Unknown {
            why: format!("the contract {gone} is gone, or does not read"),
        },
        None if trace || changed => Stands::Stale {
            trace,
            contract: changed,
            contracts,
        },
        None => Stands::Current,
    };
    let mut steps: Vec<Noted> = parts.iter().flat_map(Part::noted).collect();
    steps.sort_by_key(|noted| noted.at);
    // Step numbers are the checked trace's: of another, they mark nothing.
    let marks = !trace && !matches!(stands, Stands::Unknown { .. });
    let bindings = parts.iter().zip(&named).filter_map(|(part, named)| {
        let (fact, asking) = part.of.unzip();
        Some(OfParty {
            who: part.who.clone()?,
            party: asking.map(str::to_owned),
            fact: fact.map(str::to_owned),
            contract: named.0.clone(),
            href: named.1.clone(),
            is: part.verdict.is,
            at: part.verdict.at.filter(|_| marks),
            reason: part.verdict.reason.clone(),
        })
    });
    let bindings: Vec<OfParty> = bindings.collect();
    let single = named.into_iter().next().filter(|_| bindings.is_empty());
    let verdict = check.verdict();
    Some(Check {
        file: shown,
        stands,
        contract: single.as_ref().map(|(name, _)| name.clone()),
        contract_href: single.and_then(|(_, href)| href),
        is: Some(verdict.is),
        at: verdict.at.filter(|_| marks),
        reason: Some(verdict.reason.clone()),
        steps: if marks { steps } else { Vec::new() },
        bindings,
    })
}

/// The address of the contract `name`, as `show_contract` takes it: the one
/// the Contracts page had, which opens the Map page there.
pub(super) fn contract_href(name: &str) -> String {
    format!(
        "cox://contract/#{}",
        cox_core::address::percent_encoded(name)
    )
}

impl Check {
    /// Whether the steps the check names are the trace's still: step
    /// numbers are the checked trace's, and of another they mark nothing.
    pub(super) fn steps_stand(&self) -> bool {
        match self.stands {
            Stands::Current => true,
            Stands::Stale { trace, .. } => !trace,
            Stands::Unknown { .. } => false,
        }
    }

    /// The cells no rule decides that `written`, which is this check's
    /// file, found requests of the trace named `trace` to be, through
    /// the bindings whose contract, as the file names it, `of` says is
    /// the one asked about.
    pub(super) fn met(
        &self,
        written: &Written,
        trace: &str,
        of: impl Fn(&str) -> bool,
    ) -> Vec<Met> {
        let parts = written.parts();
        let parts = parts.iter().filter(|part| of(&part.contract.name));
        parts
            .flat_map(|part| {
                part.findings.iter().filter_map(|finding| {
                    Some(Met {
                        trace: trace.to_owned(),
                        cell: finding.cell.clone()?,
                        at: finding.at.filter(|_| self.steps_stand()),
                        says: part.says(&finding.says),
                        stands: self.stands.clone(),
                    })
                })
            })
            .collect()
    }

    fn unreadable(file: String, why: &dyn std::fmt::Display) -> Self {
        Self {
            file,
            stands: Stands::Unknown {
                why: format!("the check's file does not read: {why}: check the trace again"),
            },
            contract: None,
            contract_href: None,
            is: None,
            at: None,
            reason: None,
            steps: Vec::new(),
            bindings: Vec::new(),
        }
    }

    /// What a list says of it.
    pub(super) fn glimpse(&self) -> Glimpse {
        Glimpse {
            is: self.is,
            stands: self.stands.clone(),
        }
    }

    /// Joins the check into `trace` as it is drawn: the steps it judged
    /// are marked, and the page is told the rest as it is.
    pub(super) fn join(self, trace: &mut Trace) {
        for noted in &self.steps {
            let mark = match noted.is {
                Judged::Conformant => Mark::Kept,
                Judged::NonConformant => Mark::Breach,
                Judged::Inconclusive => Mark::Doubt,
            };
            if let Some(step) = trace.steps.get_mut(noted.at)
                && !step.marks.contains(&mark)
            {
                step.marks.push(mark);
            }
        }
        trace.check = Some(self);
    }
}

/// A check's file, in the form it has.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Written {
    /// Of a trace bound once.
    One(CheckFile),
    /// Of a trace bound more than once.
    Several(CheckOfSeveral),
}

/// What a check's file says was found through one binding, whatever the
/// file's form.
pub(crate) struct Part<'c> {
    pub contract: &'c Against,
    /// The fact and the party, and what tells the binding from the
    /// others: none of a trace bound once, whose file says neither. A
    /// binding to a contract of invariants alone has no fact and no party.
    pub of: Option<(&'c str, &'c str)>,
    pub who: Option<String>,
    pub verdict: &'c Said,
    exercises: &'c [Exercise],
    ways: &'c [WayJudged],
    given: &'c [GivenJudged],
    pub findings: &'c [Finding],
}

impl Part<'_> {
    /// Whether a check that came to `verdict`, `given` and `findings` says
    /// the same of a run of a pattern, in whatever words: such a run shows
    /// requests and ways out of no contract.
    pub fn says_the_same(
        &self,
        verdict: &Said,
        given: &[GivenJudged],
        findings: &[Finding],
    ) -> bool {
        fn of_given(all: &[GivenJudged]) -> Vec<(&str, Judged, Option<usize>)> {
            let all = all.iter();
            all.map(|one| (one.invariant.as_str(), one.is, one.at))
                .collect()
        }
        fn of_findings(all: &[Finding]) -> Vec<(FindingIs, Option<usize>)> {
            all.iter().map(|one| (one.is, one.at)).collect()
        }
        (self.verdict.is, self.verdict.at) == (verdict.is, verdict.at)
            && of_given(self.given) == of_given(given)
            && of_findings(self.findings) == of_findings(findings)
    }

    /// `says`, with whose binding it is of, of a trace bound more than
    /// once.
    fn says(&self, says: &str) -> String {
        match &self.who {
            Some(who) => format!("{who}: {says}"),
            None => says.to_owned(),
        }
    }

    /// Each step judged through the binding, with what was found there.
    /// What is conformant names no step of its own: it is judged where
    /// it ended.
    fn noted(&self) -> Vec<Noted> {
        let judged = self
            .exercises
            .iter()
            .map(|exercise| {
                let at = exercise.at.unwrap_or(exercise.steps[1]);
                (Some(at), exercise.is, Some(&exercise.rule), &exercise.says)
            })
            .chain(self.ways.iter().map(|way| {
                let at = way.at.unwrap_or(way.steps[1]);
                (Some(at), way.is, Some(&way.way), &way.says)
            }))
            .chain(
                self.given
                    .iter()
                    .map(|given| (given.at, given.is, Some(&given.invariant), &given.says)),
            );
        let findings = self
            .findings
            .iter()
            .map(|finding| (finding.at, Judged::Inconclusive, None, &finding.says));
        judged
            .chain(findings)
            .filter_map(|(at, is, of, says)| {
                Some(Noted {
                    at: at?,
                    is,
                    of: of.cloned(),
                    says: says.clone(),
                    who: self.who.clone(),
                })
            })
            .collect()
    }
}

/// What a check found of one contract, through all the trace's bindings
/// of it: the records it adds to the contract's evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Found {
    /// As the trace's first binding of it names it.
    pub contract: String,
    /// The commit it was found at, if one can be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// A file the contract watches was changed and not committed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dirty: bool,
    /// When, as RFC 3339.
    pub at: String,
    /// One a target; none of a run of the contract's own model, which
    /// shows nothing of the code.
    pub records: Vec<Recorded>,
}

/// What a check found of one rule, invariant or way out of a contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recorded {
    #[serde(rename = "for")]
    pub target: String,
    pub verdict: Judged,
    pub reason: String,
}

impl Written {
    /// What was found of each contract, in the order the trace first
    /// names them.
    pub fn evidence(&self) -> &[Found] {
        match self {
            Self::One(check) => &check.evidence,
            Self::Several(check) => &check.evidence,
        }
    }

    /// What was given of invariants, through whichever binding, and not
    /// said by the trace itself: each with the contract it is of, and
    /// whether it holds.
    pub fn given(&self) -> Vec<(&Against, &GivenJudged, bool)> {
        let mut all: Vec<(&Against, &GivenJudged, bool)> = Vec::new();
        for part in self.parts() {
            for given in part.given {
                let holds = match given.from {
                    GivenFrom::Holds => true,
                    GivenFrom::Violates => false,
                    GivenFrom::Verdict => continue,
                };
                let known = |(of, known, _): &(&Against, &GivenJudged, bool)| {
                    of.name == part.contract.name && known.invariant == given.invariant
                };
                if !all.iter().any(known) {
                    all.push((part.contract, given, holds));
                }
            }
        }
        all
    }

    /// Says whether the trace is [`CheckFile::by_hand`].
    pub fn set_by_hand(&mut self, is: bool) {
        match self {
            Self::One(check) => check.by_hand = is,
            Self::Several(check) => check.by_hand = is,
        }
    }

    /// Whether an earlier Cox wrote it, which kept the evidence elsewhere,
    /// and said of no trace that a person changed it.
    fn is_earlier(&self) -> bool {
        self.evidence().is_empty()
    }

    /// Whether the trace, whose files hash as `now`, is the one that was
    /// checked, and is as Cox wrote it if Cox took it in.
    pub fn is_as_written(&self, now: &str) -> bool {
        let by_hand = match self {
            Self::One(check) => check.by_hand,
            Self::Several(check) => check.by_hand,
        };
        !by_hand
            && !self.is_earlier()
            && self.trace().first().is_some_and(|file| file.sha256 == now)
    }

    /// The trace's file, then its lens's, as they were checked.
    pub fn trace(&self) -> &[Hashed] {
        match self {
            Self::One(check) => &check.trace,
            Self::Several(check) => &check.trace,
        }
    }

    /// Whether it is of the trace of `files`, the first of them, as it
    /// reads now, wherever it was then and whatever its lens was.
    pub fn is_of(&self, files: &[Hashed]) -> bool {
        let of = |files: &[Hashed]| files.first().map(|file| file.sha256.clone());
        of(self.trace()) == of(files)
    }

    /// The whole trace's verdict.
    pub fn verdict(&self) -> &Said {
        match self {
            Self::One(check) => &check.verdict,
            Self::Several(check) => &check.verdict,
        }
    }

    /// What was found through each binding, in the trace's order.
    pub fn parts(&self) -> Vec<Part<'_>> {
        match self {
            Self::One(check) => vec![Part {
                contract: &check.contract,
                of: None,
                who: None,
                verdict: &check.verdict,
                exercises: &check.exercises,
                ways: &check.ways,
                given: &check.given,
                findings: &check.findings,
            }],
            Self::Several(check) => {
                let all: Vec<_> = (check.bindings.iter())
                    .map(|through| (&*through.contract.name, through.of()))
                    .collect();
                let parts = check.bindings.iter().zip(who(&all));
                parts
                    .map(|(through, who)| Part {
                        contract: &through.contract,
                        of: through.of(),
                        who: Some(who),
                        verdict: &through.verdict,
                        exercises: &through.exercises,
                        ways: &through.ways,
                        given: &through.given,
                        findings: &through.findings,
                    })
                    .collect()
            }
        }
    }
}

/// What a check of a trace bound more than once found, as its file has
/// it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckOfSeveral {
    /// The trace's file, then its lens's.
    pub trace: Vec<Hashed>,
    /// See [`CheckFile::by_hand`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
    /// The strictest of the bindings' verdicts (see [`folded`]).
    pub verdict: Said,
    /// What was found through each binding, in the trace's order.
    pub bindings: Vec<Through>,
    /// What was found of each contract.
    #[serde(default)]
    pub evidence: Vec<Found>,
}

/// What a check found through one binding of several: what
/// [`CheckFile`] says of a trace's only one, and which it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Through {
    pub contract: Against,
    /// The fact and the party: neither of a binding to a contract of
    /// invariants alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<String>,
    /// The binding's own verdict.
    pub verdict: Said,
    pub exercises: Vec<Exercise>,
    pub ways: Vec<WayJudged>,
    pub given: Vec<GivenJudged>,
    pub findings: Vec<Finding>,
}

impl Through {
    fn of(&self) -> Option<(&str, &str)> {
        self.fact.as_deref().zip(self.party.as_deref())
    }
}

/// What a check of a trace bound once found, as its file has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckFile {
    pub contract: Against,
    /// The trace's file, then its lens's.
    pub trace: Vec<Hashed>,
    /// The trace says it was taken in from a history, and is not as Cox
    /// wrote it: it was changed since, or is a copy somebody made. Such a
    /// trace is a person's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
    pub verdict: Said,
    /// Every request of the asking party that was a cell of the contract.
    pub exercises: Vec<Exercise>,
    /// Every stay in an unknown situation that was judged against a way
    /// out of it.
    pub ways: Vec<WayJudged>,
    /// What was given of the contract's invariants.
    pub given: Vec<GivenJudged>,
    /// What had no cell: each makes the whole inconclusive.
    pub findings: Vec<Finding>,
    /// What was found of the contract: one, of the only binding. A check
    /// of the Cox that kept it in the contract's evidence has none.
    #[serde(default)]
    pub evidence: Vec<Found>,
}

/// The contract a trace was checked against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Against {
    /// As the trace's binding names it.
    pub name: String,
    /// Its file, from the folder that holds `contracts` when the trace is
    /// of that folder too, else from the project's.
    pub file: String,
    pub sha256: String,
}

/// A file a check read, from the folder that holds `contracts`, with the
/// hash of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hashed {
    pub file: String,
    pub sha256: String,
}

/// The whole trace's verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Said {
    pub is: Judged,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    pub reason: String,
}

/// A request of the asking party, as the cell it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exercise {
    /// The step it was sent at, and the step the party learned at.
    pub steps: [usize; 2],
    /// `state/view/event`, by their ids.
    pub cell: String,
    pub rule: String,
    pub is: Judged,
    pub why: Ruled,
    /// The step it is judged at, unless it is conformant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    /// Where the rule leads, and where the run stood when the party
    /// learned, as `state/view`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<String>,
    pub says: String,
}

/// How a request stood against its cell's rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ruled {
    /// The rule says the request's own event cannot happen there, and it
    /// was taken.
    Impossible,
    /// The rule says the fault cannot happen there, and it did.
    ImpossibleFault,
    /// A message of the request was neither delivered nor lost when the
    /// party learned.
    InFlight,
    /// A message of the request, or an answer of it, was lost, and the
    /// binding shows no fault for it: the request's own rule is not the
    /// cell it was.
    LostUnbound,
    /// The step the party learned at is of uncertain order with one that
    /// changes what is compared.
    CloseUncertain,
    /// Another actor waited on the fact meanwhile.
    OtherWaits,
    /// Where the run stood when the party learned has no word in the
    /// binding.
    AfterUnmapped,
    AsExpected,
    Differs,
}

impl Ruled {
    pub fn judged(self) -> Judged {
        match self {
            Self::AsExpected => Judged::Conformant,
            Self::Impossible | Self::ImpossibleFault | Self::Differs => Judged::NonConformant,
            Self::InFlight
            | Self::LostUnbound
            | Self::CloseUncertain
            | Self::OtherWaits
            | Self::AfterUnmapped => Judged::Inconclusive,
        }
    }
}

/// A stay in an unknown situation, against one way out of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WayJudged {
    /// The step the stay was entered at, and the step it is judged at.
    pub steps: [usize; 2],
    pub way: String,
    pub is: Judged,
    pub why: Timed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    /// How long the stay lasted, and the way's deadline, as texts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    pub says: String,
}

/// How a stay stood against a way out's deadline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Timed {
    /// The party was still stuck past the deadline of every way out.
    PastEvery,
    /// The way led out, and says no deadline.
    NoDeadline,
    InTime,
    Late,
    /// The steps' times are intervals, and the deadline is between how
    /// short and how long the stay may have been.
    Straddles,
    /// A step of the two says no time.
    NoTime,
    /// The trace counts ticks, which have no milliseconds.
    Ticks,
}

impl Timed {
    pub fn judged(self) -> Judged {
        match self {
            Self::NoDeadline | Self::InTime => Judged::Conformant,
            Self::PastEvery | Self::Late => Judged::NonConformant,
            Self::Straddles | Self::NoTime | Self::Ticks => Judged::Inconclusive,
        }
    }
}

/// What was given of an invariant, or what the trace's own verdict says
/// of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GivenJudged {
    pub invariant: String,
    pub is: Judged,
    pub from: GivenFrom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    pub says: String,
    /// Of what was given, what the contract said of the invariant then:
    /// it was given of that, and of no other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

/// Where an invariant's verdict is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GivenFrom {
    /// Given to the check as held.
    Holds,
    /// Given to the check as violated.
    Violates,
    /// The trace's own verdict, or its lens's.
    Verdict,
}

/// Something of the run that is no cell of the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Finding {
    /// The step it is at; none for what is of the whole run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    pub is: FindingIs,
    /// The cell a request was that no rule decides, `state/view/event`
    /// by their ids, as `show_contract` takes it: of
    /// [`FindingIs::Undecided`] alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<String>,
    pub says: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FindingIs {
    /// The truth or the belief a request was sent in has no word in the
    /// binding.
    Unmapped,
    /// The step a request was sent at is of uncertain order with a step
    /// that changed the truth.
    BeforeUncertain,
    /// The step a request was sent at shows no event of the contract.
    Unbound,
    /// It shows two.
    Ambiguous,
    /// The party sent while a request of its own was open.
    Overlap,
    /// Two distinct faults broke one request.
    TwoFaults,
    /// The party gave up with no fault seen.
    TimeoutWithoutFault,
    /// No rule decides the cell.
    Undecided,
    /// The truth or the party's belief changed with no request open.
    Unexplained,
    /// The run ends while a request is open.
    OpenAtEnd,
    /// The run ends in an unknown situation, with no deadline certainly
    /// past.
    EndsUnknown,
    /// The party sent no request, and nothing was given, or it is one
    /// party of several.
    Nothing,
}
