//! `traces/<name>.check.json`: what a check of the trace against a
//! contract found, written by [`crate::check`] and read here, for the
//! page and `show_trace`, which judge nothing. Its form is here alone.
//! It is a function of the bytes of the trace, its lens and the
//! contract, and of what was given: it says no time and no commit, so
//! that the same check writes the same file.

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
/// it ends in, is `stem`, in the folder `traces`.
pub(crate) fn file_of(traces: &Path, stem: &str) -> PathBuf {
    traces.join(format!("{stem}{CHECK}"))
}

/// The text of a check's file: the same for the same check.
pub(crate) fn text(check: &CheckFile) -> String {
    let mut text = serde_json::to_string_pretty(check).unwrap_or_default();
    text.push('\n');
    text
}

/// The check in `file` as it was written, if there is one that reads.
pub(crate) fn before(file: &Path) -> Option<CheckFile> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// What the page, and `show_trace`, are told of a trace's check: what
/// its file says, and how the file stands against the trace and the
/// contract as they are now. Nothing of it is worked out again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Its file, from the project's folder.
    pub file: String,
    pub stands: Stands,
    /// The contract it was checked against, as the trace names it; none
    /// of a file that does not read, as the three below.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<String>,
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
    pub says: String,
}

/// A request a check found to be a cell no rule of its contract decides:
/// what the Contracts page shows at that cell.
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
    /// The trace, its lens and the contract are as they were checked.
    Current,
    /// One of them changed since.
    Stale { trace: bool, contract: bool },
    /// It cannot be told: the file does not read, or the contract's is
    /// gone.
    Unknown { why: String },
}

/// The check in `file`, beside a trace whose files hashed as `read`
/// when they were read just now, as the page is told it; none when
/// there is no such file. `shown` is how the file is named to the
/// human, and `contract` finds the file of the contract the check
/// names, as a check of the trace would find it now.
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
    let check: CheckFile = match serde_json::from_str(&text) {
        Ok(check) => check,
        Err(error) => return Some(Check::unreadable(shown, &error)),
    };
    let trace = check.trace != read;
    // Named as `show_contract` takes it, as the check told it.
    let found = contract(&check.contract.name);
    let named = found
        .as_ref()
        .map_or_else(|| check.contract.name.clone(), |(_, name)| name.clone());
    let bytes = found.and_then(|(file, _)| std::fs::read(file).ok());
    let stands = match bytes {
        Some(bytes) => {
            let contract = sha256(&bytes) != check.contract.sha256;
            if trace || contract {
                Stands::Stale { trace, contract }
            } else {
                Stands::Current
            }
        }
        None => Stands::Unknown {
            why: format!(
                "the contract {} is gone, or does not read",
                check.contract.name
            ),
        },
    };
    // What is conformant names no step of its own: it is judged where
    // it ended.
    let judged = check
        .exercises
        .iter()
        .map(|exercise| {
            let at = exercise.at.unwrap_or(exercise.steps[1]);
            (Some(at), exercise.is, &exercise.says)
        })
        .chain(check.ways.iter().map(|way| {
            let at = way.at.unwrap_or(way.steps[1]);
            (Some(at), way.is, &way.says)
        }))
        .chain(
            check
                .given
                .iter()
                .map(|given| (given.at, given.is, &given.says)),
        );
    let findings = check
        .findings
        .iter()
        .map(|finding| (finding.at, Judged::Inconclusive, &finding.says));
    let mut steps: Vec<Noted> = judged
        .chain(findings)
        .filter_map(|(at, is, says)| {
            Some(Noted {
                at: at?,
                is,
                says: says.clone(),
            })
        })
        .collect();
    steps.sort_by_key(|noted| noted.at);
    // Step numbers are the checked trace's: of another, they mark nothing.
    let marks = !trace && !matches!(stands, Stands::Unknown { .. });
    Some(Check {
        file: shown,
        stands,
        contract: Some(named),
        is: Some(check.verdict.is),
        at: check.verdict.at.filter(|_| marks),
        reason: Some(check.verdict.reason),
        steps: if marks { steps } else { Vec::new() },
    })
}

impl Check {
    /// Whether the steps the check names are the trace's still: step
    /// numbers are the checked trace's, and of another they mark nothing.
    fn steps_stand(&self) -> bool {
        match self.stands {
            Stands::Current => true,
            Stands::Stale { trace, .. } => !trace,
            Stands::Unknown { .. } => false,
        }
    }

    /// The cells no rule decides that the check in `file`, which is this
    /// one, found requests of the trace named `trace` to be.
    pub(super) fn met(&self, file: &Path, trace: &str) -> Vec<Met> {
        let findings = before(file).map_or_else(Vec::new, |check| check.findings);
        findings
            .into_iter()
            .filter_map(|finding| {
                Some(Met {
                    trace: trace.to_owned(),
                    cell: finding.cell?,
                    at: finding.at.filter(|_| self.steps_stand()),
                    says: finding.says,
                    stands: self.stands.clone(),
                })
            })
            .collect()
    }

    fn unreadable(file: String, why: &dyn std::fmt::Display) -> Self {
        Self {
            file,
            stands: Stands::Unknown {
                why: format!("the check's file does not read: {why}"),
            },
            contract: None,
            is: None,
            at: None,
            reason: None,
            steps: Vec::new(),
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

/// What a check found, as its file has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckFile {
    pub contract: Against,
    /// The trace's file, then its lens's.
    pub trace: Vec<Hashed>,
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
}

/// The contract a trace was checked against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Against {
    /// As the trace's binding names it.
    pub name: String,
    /// Its file, from the folder that holds the trace's `traces` when
    /// the contract is of that folder too, else from the project's.
    pub file: String,
    pub sha256: String,
}

/// A file a check read, from the folder that holds `traces`, with the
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
    /// The party sent no request, and nothing was given.
    Nothing,
}
