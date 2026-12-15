//! Which pages the agent drives, as the relay says them: the page each
//! thing the agent asks goes to, as it asks, and, every [`STILL_EVERY`],
//! the pages it still waits for an answer from, as when it waits for
//! something to show on a page. The browser shows those pages to
//! themselves, though the window draws others (see [`crate::sight`]). A
//! page that has not answered for [`STALLED_AFTER`] is said to have
//! stalled, once for each thing the agent asked of it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;

/// What is told each page the agent drives, by the id `DevTools` names
/// it, before what the agent asks of it reaches the browser, and whether
/// it stalled.
pub type Drives = Arc<dyn Fn(&str, Option<Stalled<'_>>) + Send + Sync>;

/// The agent asked `method` of a page, which has not answered for
/// `waited`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stalled<'a> {
    pub method: &'a str,
    pub waited: Duration,
}

/// How long a page goes without answering before it is said to have
/// stalled: a screenshot takes well under a second.
const STALLED_AFTER: Duration = Duration::from_secs(10);

/// How often the pages the agent waits for an answer from are said again:
/// well within [`crate::sight::DRIVEN_FOR`].
pub(super) const STILL_EVERY: Duration = Duration::from_secs(5);

/// How long the agent is taken to wait for an answer: its tools give up
/// on one within three minutes, and a session that ended has the browser
/// answer nothing.
const GIVEN_UP: Duration = Duration::from_secs(300);

/// The pages one connection of the agent's drives.
pub(super) struct Driven {
    drives: Drives,
    /// What the agent asked of a page and has no answer to yet, by the
    /// request's id.
    waiting: HashMap<u64, Waiting>,
}

struct Waiting {
    page: String,
    method: String,
    since: Instant,
    /// Whether the page was said to have stalled on it.
    stalled: bool,
}

/// The part of a message from the browser that says which request it
/// answers.
#[derive(Deserialize)]
struct Answered {
    id: Option<u64>,
}

impl Driven {
    pub(super) fn new(drives: Drives) -> Self {
        Self {
            drives,
            waiting: HashMap::new(),
        }
    }

    /// The agent asks `method` of `page` at `now`, in the request `id` if
    /// it waits for an answer.
    pub(super) fn asked(&mut self, id: Option<u64>, method: &str, page: String, now: Instant) {
        (self.drives)(&page, None);
        if let Some(id) = id {
            self.waiting.insert(
                id,
                Waiting {
                    page,
                    method: method.to_owned(),
                    since: now,
                    stalled: false,
                },
            );
        }
    }

    /// The browser says `message`: if it answers what the agent asked of
    /// a page, the agent waits for it no more.
    pub(super) fn heard(&mut self, message: &str) {
        if !self.waiting.is_empty()
            && let Ok(Answered { id: Some(id) }) = serde_json::from_str(message)
        {
            self.waiting.remove(&id);
        }
    }

    /// Says the pages the agent still waits for an answer from at `now`,
    /// and which of them stalled since it last said.
    pub(super) fn still(&mut self, now: Instant) {
        self.waiting
            .retain(|_, waiting| now.duration_since(waiting.since) < GIVEN_UP);
        let mut pages: HashMap<&str, Option<Stalled<'_>>> = HashMap::new();
        for waiting in self.waiting.values_mut() {
            let waited = now.duration_since(waiting.since);
            let stalled = (!waiting.stalled && waited >= STALLED_AFTER).then(|| {
                waiting.stalled = true;
                Stalled {
                    method: &waiting.method,
                    waited,
                }
            });
            let said = pages.entry(&waiting.page).or_default();
            // The longest wait of the page's, as one line.
            if stalled.is_some_and(|stalled| said.is_none_or(|said| said.waited < stalled.waited)) {
                *said = stalled;
            }
        }
        for (page, stalled) in pages {
            (self.drives)(page, stalled);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// What was told, in order, and what tells it.
    fn told() -> (Arc<Mutex<Vec<String>>>, Driven) {
        let told = Arc::new(Mutex::new(Vec::new()));
        let telling = Arc::clone(&told);
        let driven = Driven::new(Arc::new(move |page: &str, stalled: Option<Stalled<'_>>| {
            let told = match stalled {
                Some(Stalled { method, waited }) => {
                    format!("{page} stalled on {method} for {}s", waited.as_secs())
                }
                None => page.to_owned(),
            };
            telling.lock().unwrap().push(told);
        }));
        (told, driven)
    }

    fn take(told: &Mutex<Vec<String>>) -> Vec<String> {
        let mut told = std::mem::take(&mut *told.lock().unwrap());
        told.sort();
        told
    }

    #[test]
    fn a_page_is_driven_as_the_agent_asks_and_while_it_waits_for_the_answer() {
        let (told, mut driven) = told();
        let start = Instant::now();
        driven.asked(Some(1), "Page.captureScreenshot", "A".to_owned(), start);
        driven.asked(Some(2), "Runtime.evaluate", "B".to_owned(), start);
        // An event to the agent's tools waits for no answer.
        driven.asked(None, "Input.dispatchKeyEvent", "B".to_owned(), start);
        assert_eq!(take(&told), ["A", "B", "B"]);
        driven.still(start + STILL_EVERY);
        assert_eq!(take(&told), ["A", "B"]);
        // The page A answered: the agent waits on B alone, as for
        // something to show there.
        driven.heard(r#"{"id":1,"sessionId":"S","result":{"data":"iVBORw0KGgo"}}"#);
        driven.heard(r#"{"method":"Page.loadEventFired","sessionId":"T","params":{}}"#);
        driven.still(start + STILL_EVERY * 2);
        assert_eq!(take(&told), ["B stalled on Runtime.evaluate for 10s"]);
        driven.heard(r#"{"id":2,"sessionId":"T","result":{}}"#);
        driven.still(start + STILL_EVERY * 3);
        assert_eq!(take(&told), [] as [&str; 0]);
    }

    #[test]
    fn an_answer_that_never_comes_is_given_up() {
        let (told, mut driven) = told();
        let start = Instant::now();
        driven.asked(Some(1), "Page.captureScreenshot", "A".to_owned(), start);
        take(&told);
        driven.still(start + GIVEN_UP / 2);
        assert_eq!(
            take(&told),
            ["A stalled on Page.captureScreenshot for 150s"]
        );
        driven.still(start + GIVEN_UP);
        assert_eq!(take(&told), [] as [&str; 0]);
    }

    #[test]
    fn a_page_that_does_not_answer_is_said_to_have_stalled_once_for_its_longest_wait() {
        let (told, mut driven) = told();
        let start = Instant::now();
        driven.asked(Some(1), "Page.captureScreenshot", "A".to_owned(), start);
        driven.asked(
            Some(2),
            "Runtime.evaluate",
            "A".to_owned(),
            start + STILL_EVERY,
        );
        take(&told);
        driven.still(start + STILL_EVERY);
        assert_eq!(take(&told), ["A"]);
        driven.still(start + STALLED_AFTER);
        assert_eq!(take(&told), ["A stalled on Page.captureScreenshot for 10s"]);
        driven.still(start + STALLED_AFTER + STILL_EVERY);
        assert_eq!(take(&told), ["A stalled on Runtime.evaluate for 10s"]);
        driven.still(start + STALLED_AFTER + STILL_EVERY * 2);
        assert_eq!(take(&told), ["A"]);
    }
}
