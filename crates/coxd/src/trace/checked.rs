//! `traces/<name>.check.json`: what a check of the trace against a
//! contract found, written by [`crate::check`] and read here, for the
//! page and `show_trace`, which judge nothing. Its form is here alone.
//! It is a function of the bytes of the trace, its lens and the
//! contract, and of what was given: it says no time and no commit, so
//! that the same check writes the same file.

#![expect(
    dead_code,
    reason = "the file's form, which the check's door writes and the trace's reader reads"
)]

use serde::{Deserialize, Serialize};

use super::drawn::Judged;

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
    /// Its file, from the folder that holds the trace's `traces`.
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
            Self::InFlight | Self::CloseUncertain | Self::OtherWaits | Self::AfterUnmapped => {
                Judged::Inconclusive
            }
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
