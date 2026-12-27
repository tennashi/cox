//! How a conversation reads as messages: a pure reading of its entries,
//! beside [`conversation::quiet_wakes`], for the window and the phone's
//! page to draw the same rows. `bubbles.json` of cox-phone-page's tests holds the
//! cases of the rule, entries and the rows and words they read as, for
//! whatever reads a conversation this way to be held to.

use std::ops::Range;

use cox_core::entry::Entry;
use serde::Serialize;

use crate::chats::chat::conversation;

/// One row of a conversation read as messages. The rows hold every entry
/// once, in order, each a run of entries next to one another, so that the
/// first entry of a row names it: as entries arrive, every row but the
/// last starts where it did, but for the turn of a wake that ends having
/// found nothing, which goes into a [`Row::Quiet`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "row", rename_all = "snake_case")]
pub enum Row {
    /// A line of the human's, with what they handed with it and the step
    /// of the plan they wrote it on.
    Said { at: Range<usize> },
    /// What Cox did, `work`, which may be nothing, and what it led to,
    /// `shows`, right after it: a reply, a card, a picture. Nothing yet
    /// while it works, or when the work ended on none. What the chats
    /// Cox opened reported is the first of the work of the turn it
    /// starts.
    Cox {
        work: Range<usize>,
        shows: Option<usize>,
        /// Whether the turn that runs is here: Cox's last row, while one
        /// does.
        live: bool,
    },
    /// A note between the messages: a wake, a line sent in the human's
    /// place, Cox's notes.
    Line { at: usize },
    /// The turns of wakes one after another that found nothing.
    Quiet { at: Range<usize> },
}

impl Row {
    /// The first entry it holds, which names it. A turn only started
    /// holds none, and is named by the entry that comes next.
    #[must_use]
    pub fn first(&self) -> usize {
        self.entries().start
    }

    /// The entries it holds: none, at the end, for a turn only started.
    #[must_use]
    pub fn entries(&self) -> Range<usize> {
        match self {
            Self::Said { at } | Self::Quiet { at } => at.clone(),
            Self::Cox { work, shows, .. } => work.start..shows.map_or(work.end, |at| at + 1),
            Self::Line { at } => *at..*at + 1,
        }
    }

    /// The entries its details list, which the conversation draws
    /// nowhere: Cox's work. None when there is nothing to open.
    #[must_use]
    pub fn details(&self) -> Option<Range<usize>> {
        match self {
            Self::Cox { work, .. } if !work.is_empty() => Some(work.clone()),
            _ => None,
        }
    }

    /// The entry whose time the row tells, as when it was said: the
    /// human's line, or what Cox shows. None of a row that tells no time,
    /// as Cox's work that shows nothing yet, and a note, which says its
    /// own when it has one.
    #[must_use]
    pub fn timed(&self) -> Option<usize> {
        match self {
            Self::Said { at } => Some(at.start),
            Self::Cox { shows, .. } => *shows,
            Self::Line { .. } | Self::Quiet { .. } => None,
        }
    }

    /// The words over what Cox shows, of the `entries` the row was read
    /// from: `1 report · 2 steps · 1 thought`, the reports counted by the
    /// chats that reported, `At work` for a turn that did nothing yet,
    /// `Details` for work that is none of them, as a plan alone. None
    /// with no work behind it.
    #[must_use]
    pub fn summary(&self, entries: &[Entry]) -> Option<String> {
        let Self::Cox { work, shows, live } = self else {
            return None;
        };
        if work.is_empty() {
            return (*live && shows.is_none()).then(|| "At work".to_owned());
        }
        let told: Vec<String> = COUNTED
            .into_iter()
            .map(|(one, adds)| (entries[work.clone()].iter().map(adds).sum::<usize>(), one))
            .filter(|(count, _)| *count > 0)
            .map(|(count, one)| format!("{count} {one}{}", if count == 1 { "" } else { "s" }))
            .collect();
        Some(if told.is_empty() {
            "Details".to_owned()
        } else {
            told.join(" · ")
        })
    }
}

/// How much an entry adds to what the words of a row count.
type Adds = fn(&Entry) -> usize;

/// What the words of a row count, in the order they tell it.
const COUNTED: [(&str, Adds); 3] = [
    ("report", |entry| match entry {
        Entry::Reports(reports) => reports.of.len(),
        _ => 0,
    }),
    ("step", |entry| {
        usize::from(matches!(entry, Entry::ToolCall { .. }))
    }),
    ("thought", |entry| {
        usize::from(matches!(entry, Entry::Thought(_)))
    }),
];

/// What an entry is to the rows. The one place that says so of each
/// kind: a new kind of entry does not build until it is here.
enum Part {
    Said,
    Handed,
    Work,
    Shows,
    Reports,
    Line,
}

impl Part {
    fn of(entry: &Entry, asks: bool) -> Self {
        match entry {
            Entry::Human(_) => Self::Said,
            Entry::Attached(_) | Entry::OnStep(_) => Self::Handed,
            // It shows while it asks; answered, it is how a step went.
            Entry::Permission { .. } if asks => Self::Shows,
            Entry::ToolCall { .. }
            | Entry::Thought(_)
            | Entry::Plan(_)
            | Entry::PlanChanged { .. }
            | Entry::PlanRevised(_)
            | Entry::Permission { .. } => Self::Work,
            Entry::Reply(_)
            | Entry::Question { .. }
            | Entry::Login { .. }
            | Entry::Media { .. }
            | Entry::Shown { .. }
            | Entry::MapShown { .. }
            | Entry::TraceShown { .. }
            | Entry::ContractShown { .. }
            | Entry::Proposal(_)
            | Entry::Keep { .. }
            | Entry::Commits(_)
            | Entry::Checks(_)
            | Entry::Event { .. } => Self::Shows,
            Entry::Reports(_) => Self::Reports,
            Entry::Wake(_)
            | Entry::Cox(_)
            | Entry::Note(_)
            | Entry::Compacted(_)
            | Entry::Aside(_)
            | Entry::Switched { .. } => Self::Line,
        }
    }
}

/// The rows of `entries`, of which the one at `asked` waits for the
/// human, while a turn is `running`. Work gathers until something shown
/// arrives and takes it along; anything else leaves it a row that shows
/// nothing. Reports start a turn, so they leave the work before them so
/// too, and are the first of the work that gathers next.
#[must_use]
pub fn rows(entries: &[Entry], asked: Option<usize>, running: bool) -> Vec<Row> {
    let cox = |work: Range<usize>, shows: Option<usize>| Row::Cox {
        work,
        shows,
        live: false,
    };
    let mut quiet = conversation::quiet_runs(entries, running)
        .into_iter()
        .peekable();
    let mut rows = Vec::new();
    // Where the work that led to nothing yet starts.
    let mut work: Option<usize> = None;
    let mut at = 0;
    while at < entries.len() {
        let left = work.map(|start| cox(start..at, None));
        if let Some(run) = quiet.next_if(|run| run.start == at) {
            work = None;
            rows.extend(left);
            at = run.end;
            rows.push(Row::Quiet { at: run });
            continue;
        }
        let row = match Part::of(&entries[at], asked == Some(at)) {
            Part::Work => {
                work.get_or_insert(at);
                at += 1;
                continue;
            }
            Part::Shows => cox(work.unwrap_or(at)..at, Some(at)),
            Part::Handed => match rows.last_mut() {
                Some(Row::Said { at: said }) if said.end == at => {
                    said.end = at + 1;
                    at += 1;
                    continue;
                }
                _ => Row::Said { at: at..at + 1 },
            },
            Part::Said => Row::Said { at: at..at + 1 },
            Part::Reports => {
                rows.extend(left);
                work = Some(at);
                at += 1;
                continue;
            }
            Part::Line => Row::Line { at },
        };
        if !matches!(row, Row::Cox { .. }) {
            rows.extend(left);
        }
        work = None;
        rows.push(row);
        at += 1;
    }
    rows.extend(work.map(|start| cox(start..entries.len(), None)));
    if running {
        // A turn that did nothing yet is a row of its own, which the next
        // entry fills, unless what it waits on already shows.
        if asked.is_none() && !matches!(rows.last(), Some(Row::Cox { .. })) {
            rows.push(cox(entries.len()..entries.len(), None));
        }
        if let Some(Row::Cox { live, .. }) =
            rows.iter_mut().rfind(|row| matches!(row, Row::Cox { .. }))
        {
            *live = true;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::Value;

    use super::*;

    /// One of the cases of `bubbles.json` of cox-phone-page's tests.
    #[derive(Deserialize)]
    struct Case {
        name: String,
        entries: Value,
        #[serde(default)]
        asked: Option<usize>,
        #[serde(default)]
        running: bool,
        rows: Vec<Read>,
    }

    /// A row a case's entries read as, with its words, its details and
    /// the entry whose time it tells.
    #[derive(Deserialize)]
    struct Read {
        row: Value,
        summary: Option<String>,
        details: Option<Range<usize>>,
        timed: Option<usize>,
    }

    impl Case {
        fn entries(&self) -> Vec<Entry> {
            serde_json::from_value(self.entries.clone())
                .unwrap_or_else(|error| panic!("{}: {error}", self.name))
        }
    }

    fn cases() -> Vec<Case> {
        serde_json::from_str(include_str!(
            "../../../../cox-phone-page/tests/bubbles.json"
        ))
        .unwrap()
    }

    #[test]
    fn reads_each_case_to_its_rows_words_details_and_times() {
        for case in cases() {
            let entries = case.entries();
            let rows = rows(&entries, case.asked, case.running);
            assert_eq!(
                serde_json::to_value(&rows).unwrap(),
                case.rows
                    .iter()
                    .map(|read| read.row.clone())
                    .collect::<Value>(),
                "{}",
                case.name
            );
            for (row, read) in rows.iter().zip(&case.rows) {
                assert_eq!(row.summary(&entries), read.summary, "{}", case.name);
                assert_eq!(row.details(), read.details, "{}", case.name);
                assert_eq!(row.timed(), read.timed, "{}", case.name);
            }
        }
    }

    #[test]
    fn the_cases_hold_entries_as_they_are_written() {
        for case in cases() {
            assert_eq!(
                serde_json::to_value(case.entries()).unwrap(),
                case.entries,
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn rows_hold_every_entry_once_in_order() {
        for case in cases() {
            let entries = case.entries();
            for len in 0..=entries.len() {
                for running in [false, true] {
                    let mut next = 0;
                    for row in rows(&entries[..len], case.asked, running) {
                        assert_eq!(row.entries().start, next, "{} at {len}", case.name);
                        assert_eq!(row.first(), next, "{} at {len}", case.name);
                        next = row.entries().end;
                    }
                    assert_eq!(next, len, "{}", case.name);
                }
            }
        }
    }

    #[test]
    fn every_row_but_the_last_starts_where_it_did_as_entries_arrive() {
        for case in cases() {
            let entries = case.entries();
            let mut before: Vec<Row> = Vec::new();
            for len in 0..=entries.len() {
                let now = rows(&entries[..len], None, true);
                for row in before.iter().rev().skip(1) {
                    // The turn of a wake that ended having found nothing
                    // went into the run of them.
                    let kept = now.iter().any(|other| match other {
                        Row::Quiet { at } => at.contains(&row.first()),
                        other => other.first() == row.first(),
                    });
                    assert!(kept, "{} at {len}: {row:?} in {now:?}", case.name);
                }
                before = now;
            }
        }
    }
}
