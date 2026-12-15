//! The `contract` key of a Cox trace, a history's header and a lens:
//! which fact of the trace is the contract's state, whose belief of it
//! is the view, and how its steps show the contract's events. A trace
//! seen through its binding is an [`Observed`]: all a check reads of it.
//! The binding's words are the contract's, which the contract's judge
//! reads (see [`crate::contract`]): here they are still words.

#![expect(
    dead_code,
    reason = "what a check's door reads of a trace, which comes with the trace's reader"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::checked::Hashed;
use super::drawn::Verdict;

/// A binding read against its trace: the contract's words, still words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Binding {
    /// The contract, as the trace names it.
    pub contract: String,
    /// The fact whose truth is the contract's state.
    pub fact: String,
    /// The asking party: the actor whose belief of the fact is the view.
    pub party: String,
    pub state: Words,
    pub view: ViewWords,
    /// Each event of the contract the trace shows, by its id.
    pub events: Vec<(String, Telling)>,
    /// The invariants the trace's own verdict is a verdict of.
    pub verdict_for: Vec<String>,
}

/// The trace's words for the contract's states: one it does not name
/// stands for itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Words {
    /// The state of no truth.
    pub none: Option<String>,
    pub values: BTreeMap<String, String>,
}

/// The trace's words for the contract's views. A pending belief is never
/// a view.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewWords {
    /// The view of no belief.
    pub none: Option<String>,
    /// The view of a belief that cannot tell.
    pub unknown: Option<String>,
    pub values: BTreeMap<String, String>,
}

/// How a trace shows an event of the contract.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Telling {
    /// A step whose label one of these matches whole, `*` for any run of
    /// characters.
    Does(Vec<String>),
    /// A request of the asking party broke so.
    Loses(Lost),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lost {
    /// Every message of the request was lost, none delivered.
    Request,
    /// The request was delivered, an answer to it was lost, and the
    /// party received none.
    Answer,
}

impl Telling {
    /// Whether a step labelled `label` shows the event.
    pub fn does(&self, label: &str) -> bool {
        match self {
            Self::Does(patterns) => patterns.iter().any(|pattern| matches(pattern, label)),
            Self::Loses(_) => false,
        }
    }
}

/// Whether `pattern` is `text`, whole, with `*` for any run of
/// characters and nothing else special.
fn matches(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// A trace as a check sees it: every step, with the truth of the one
/// fact that is the state, what the asking party believes of it, and
/// who else waits on it; the messages; how its times count; and its own
/// say. There is one only for a trace with a binding.
#[derive(Clone, Debug)]
pub(crate) struct Observed {
    /// As `show_trace` names it.
    pub name: String,
    /// As a record of its place's contract names it: without its
    /// repository's name.
    pub local: String,
    /// The trace's file, and its lens's, each from [`Self::within`], with
    /// the hash of the bytes read.
    pub files: Vec<Hashed>,
    pub binding: Binding,
    /// 0 is the start.
    pub steps: Vec<Seen>,
    pub messages: Vec<Carried>,
    pub clock: Clock,
    /// What the trace, or its lens, says of itself.
    pub verdict: Option<Verdict>,
    /// The commit the trace says it was made at.
    pub commit: Option<String>,
    /// ITF's `#meta.status`, as Quint wrote it.
    pub status: Option<String>,
    /// The folder that holds its `traces`, and its repository, if any:
    /// where its binding's contract is looked for first.
    pub within: PathBuf,
    pub repository: Option<String>,
}

impl Observed {
    /// The file that carries the binding: the lens, of a trace seen
    /// through one.
    pub fn carrier(&self) -> &str {
        self.files.last().map_or("", |file| file.file.as_str())
    }
}

/// A step, as a check sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seen {
    pub label: String,
    pub by: Option<String>,
    /// Earliest and latest, in milliseconds; none for a step with no
    /// time, and for every step of a trace that counts ticks.
    pub time: Option<(f64, f64)>,
    /// Its order with the step before is not known, as the page marks it.
    pub unordered: bool,
    /// The truth of the fact that is the state.
    pub truth: Option<String>,
    /// What the asking party believes of it.
    pub belief: Believed,
    /// The other actors that wait on the fact here, pending or unknown.
    pub waiting: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Believed {
    Nothing,
    Claims(String),
    Pending,
    Unknown,
}

/// A message: who sent it to whom, and the steps it was sent, came in
/// and was lost at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Carried {
    pub id: String,
    pub from: String,
    pub to: String,
    pub sent: usize,
    pub delivered: Vec<usize>,
    pub lost: Option<usize>,
}

/// How a trace's times count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Clock {
    /// In a unit that has milliseconds, or as dates.
    Millis,
    /// In ticks, which have none: no deadline can be measured.
    Ticks,
    /// It says no times.
    Untimed,
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_pattern_matches_a_label_whole_with_stars_for_any_run() {
        assert!(matches("POST /orders", "POST /orders"));
        assert!(!matches("POST /orders", "retry POST /orders"));
        assert!(matches("retry *", "retry POST /orders"));
        assert!(matches("DELETE /orders/*", "DELETE /orders/o1"));
        assert!(matches("*", ""));
        assert!(matches("a*b*c", "a-b-b-c"));
        assert!(!matches("a*b*c", "a-c"));
        assert!(!matches("a*b", "ab-"));
        assert!(matches("GET /orders?key=[k1]", "GET /orders?key=[k1]"));
        assert!(!matches("GET /orders?key=k1", "GET /ordersXkey=k1"));
    }
}
