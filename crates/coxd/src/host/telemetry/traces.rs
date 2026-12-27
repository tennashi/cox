//! Where the time of one turn went, sent as OpenTelemetry traces over
//! OTLP/HTTP to `<endpoint>/v1/traces`, so that the human opens a turn
//! the metrics say was slow and sees whether it waited for the agent's
//! first output, in which tool call, or for themselves. An agent's start
//! and a trigger's run are traces of their own.
//!
//! A [`Span`] is made after what it tells ended, from the times a chat's
//! meter kept (see [`crate::chats::chat::meter`]): nothing is held open across
//! coxd's one thread. So a span that is under another, or that a log
//! record points to, has its [`Place`] decided when what it tells starts:
//! a turn's spans are sent as each ends, the turn's own last.
//!
//! A span carries its name, its times, and what [`Told`] can hold: a word
//! of a list in Cox's code, a number, or whether something is so. No text
//! of a chat fits in one, though a number may be counted from one, as how
//! long a prompt was. [`Traces::send`] adds the number of the chat
//! (`chat`), unless `settings.json` turns it off, the project
//! (`project`) as the metrics tell it: by its name, or as `other` when
//! `settings.json` turns the names off, and who the chat is among the
//! chats that opened each other (`role`), as the metrics tell it too.
//!
//! The SDK's batch processor has the queue and the thread, as for the
//! logs: at most [`MOST_QUEUED`] spans wait and the rest are dropped, and
//! it sends where the SDK suppresses the telemetry, so that a send that
//! fails makes nothing to send.

use std::time::{Duration, SystemTime};

use anyhow::Context as _;
use opentelemetry::trace::{
    Link, SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState,
};
use opentelemetry::{InstrumentationScope, KeyValue, Value};
use opentelemetry_http::HttpClient;
use opentelemetry_otlp::{SpanExporter, WithExportConfig as _, WithHttpConfig as _};
use opentelemetry_sdk::trace::{
    BatchConfigBuilder, BatchSpanProcessor, IdGenerator as _, RandomIdGenerator, SpanData,
    SpanEvents, SpanLinks, SpanProcessor as _,
};

use super::{COXD, SEND_WITHIN, Sender, Setting};

/// Where under the endpoint OTLP/HTTP takes traces.
const TRACES: &str = "/v1/traces";

/// How many spans wait to be sent: one that ends while that many wait is
/// dropped.
pub const MOST_QUEUED: usize = 2048;

/// How many spans one send carries.
pub const MOST_AT_ONCE: usize = 512;

/// How long the last send may take as coxd stops.
const LAST_WITHIN: Duration = Duration::from_secs(2);

/// The attribute that tells a chat's number.
const CHAT: &str = "chat";

/// The attribute that tells a project's name.
const PROJECT: &str = "project";

/// The attribute that tells who a chat is among the chats that opened
/// each other.
const ROLE: &str = "role";

/// The ids a span goes by: its trace's, and its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ids {
    pub trace: TraceId,
    pub span: SpanId,
}

impl Ids {
    /// The first span of a new trace.
    #[must_use]
    pub fn first() -> Self {
        Self {
            trace: RandomIdGenerator::default().new_trace_id(),
            span: new_span(),
        }
    }

    /// A new span of the same trace.
    #[must_use]
    pub fn another(self) -> Self {
        Self {
            trace: self.trace,
            span: new_span(),
        }
    }

    fn context(self) -> SpanContext {
        SpanContext::new(
            self.trace,
            self.span,
            TraceFlags::SAMPLED,
            false,
            TraceState::NONE,
        )
    }
}

fn new_span() -> SpanId {
    RandomIdGenerator::default().new_span_id()
}

/// Where a span falls: which it is, the span it is under, and when it
/// started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub ids: Ids,
    /// The span of the same trace it is under, or none for the first.
    pub under: Option<SpanId>,
    pub since: SystemTime,
    /// The span of another trace that led to what this one tells, as the
    /// turn in which an agent opened the subagent whose turn this is.
    pub after: Option<Ids>,
    /// How many spans under it were left out, for a span that has too
    /// many.
    pub left_out: u32,
}

impl Place {
    /// The first span of a new trace, which started at `since`.
    #[must_use]
    pub fn first(since: SystemTime) -> Self {
        Self {
            ids: Ids::first(),
            under: None,
            since,
            after: None,
            left_out: 0,
        }
    }

    /// A new span under this one, which started `after` it did.
    #[must_use]
    pub fn under(&self, after: Duration) -> Self {
        Self {
            ids: self.ids.another(),
            under: Some(self.ids.span),
            since: self.since + after,
            after: None,
            left_out: 0,
        }
    }
}

/// What an attribute of a span can hold: nothing a human or an agent
/// wrote fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    /// One of a list in Cox's code, as a kind of tool call.
    Word(&'static str),
    Whether(bool),
    Number(i64),
    Seconds(f64),
    /// An amount of US dollars.
    Dollars(f64),
    /// The number of another chat than the span's own, as the subagent a
    /// delegation opened: left out, as `chat` is, when the settings keep
    /// the chats' numbers out.
    Chat(i64),
}

impl From<Told> for Value {
    fn from(told: Told) -> Self {
        match told {
            Told::Word(word) => word.into(),
            Told::Whether(whether) => whether.into(),
            Told::Number(number) | Told::Chat(number) => number.into(),
            Told::Seconds(amount) | Told::Dollars(amount) => amount.into(),
        }
    }
}

/// Something that took time, as it is sent once it ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub place: Place,
    pub name: &'static str,
    pub took: Duration,
    /// Whether what it tells went wrong.
    pub failed: bool,
    pub attributes: Vec<(&'static str, Told)>,
}

impl Span {
    /// One named `name` at `place`, which took `took` and went well.
    #[must_use]
    pub const fn new(place: Place, name: &'static str, took: Duration) -> Self {
        Self {
            place,
            name,
            took,
            failed: false,
            attributes: Vec::new(),
        }
    }

    /// The same, which also tells `told` as `key`.
    #[must_use]
    pub fn with(mut self, key: &'static str, told: Told) -> Self {
        self.attributes.push((key, told));
        self
    }

    /// The same, which went wrong if `failed`.
    #[must_use]
    pub const fn failed_if(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }
}

/// What sends the spans: the SDK's batch processor, which has the queue
/// and the thread, and what the settings say of the chats' numbers.
pub(super) struct Traces {
    processor: BatchSpanProcessor,
    scope: InstrumentationScope,
    /// Whether a span tells its chat's number.
    chats: bool,
}

impl Traces {
    /// Sends as `setting` says, as the coxd `sender`, with `client`.
    pub(super) fn to(
        setting: &Setting,
        sender: &Sender,
        client: impl HttpClient + 'static,
    ) -> anyhow::Result<Self> {
        let endpoint = &setting.endpoint;
        let exporter = SpanExporter::builder()
            .with_http()
            .with_http_client(client)
            .with_endpoint(format!("{endpoint}{TRACES}"))
            .with_timeout(SEND_WITHIN)
            .build()
            .with_context(|| format!("{endpoint} is no endpoint to send to"))?;
        let batches = BatchConfigBuilder::default()
            .with_max_queue_size(MOST_QUEUED)
            .with_max_export_batch_size(MOST_AT_ONCE)
            .build();
        let mut processor = BatchSpanProcessor::builder(exporter)
            .with_batch_config(batches)
            .build();
        processor.set_resource(&sender.resource(COXD));
        Ok(Self {
            processor,
            scope: InstrumentationScope::builder(COXD).build(),
            chats: setting.chats,
        })
    }

    /// Hands `span`, of the chat numbered `chat` in the project told as
    /// `project`, which is `role` among the chats, to the batch
    /// processor, which drops it when [`MOST_QUEUED`] wait already.
    pub(super) fn send(&self, span: Span, chat: Option<i64>, project: &str, role: &'static str) {
        let Span {
            place,
            name,
            took,
            failed,
            attributes,
        } = span;
        let mut attributes: Vec<_> = attributes
            .into_iter()
            .filter(|(_, told)| self.chats || !matches!(told, Told::Chat(_)))
            .map(|(key, told)| KeyValue::new(key, told))
            .collect();
        if self.chats
            && let Some(chat) = chat
        {
            attributes.push(KeyValue::new(CHAT, chat));
        }
        attributes.push(KeyValue::new(PROJECT, project.to_owned()));
        attributes.push(KeyValue::new(ROLE, role));
        if place.left_out > 0 {
            attributes.push(KeyValue::new("left_out", i64::from(place.left_out)));
        }
        let mut links = SpanLinks::default();
        links.links.extend(
            place
                .after
                .map(|after| Link::new(after.context(), Vec::new(), 0)),
        );
        self.processor.on_end(SpanData {
            span_context: place.ids.context(),
            parent_span_id: place.under.unwrap_or(SpanId::INVALID),
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: name.into(),
            start_time: place.since,
            end_time: place.since + took,
            attributes,
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links,
            status: if failed {
                Status::error("")
            } else {
                Status::Unset
            },
            instrumentation_scope: self.scope.clone(),
        });
    }

    /// Sends what is left and stops the thread that sends, waiting for
    /// the send no longer than [`LAST_WITHIN`].
    pub(super) fn stop(&self) {
        if let Err(error) = self.processor.shutdown_with_timeout(LAST_WITHIN) {
            tracing::warn!("coxd's last traces were not sent: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::Telemetry;
    use super::super::testing::Collector;
    use super::*;

    #[test]
    fn an_endpoint_that_does_not_answer_holds_nobody_and_keeps_no_more_than_the_queue() {
        let collector = Collector::start();
        let (stuck, answers, was_suppressed) = collector.stuck();
        let setting = json!({"endpoint": "http://collector.invalid"});
        let setting = Setting::said(Some(&setting)).unwrap();
        let traces = Traces::to(&setting, &Collector::sender(), stuck).unwrap();

        let place = Place::first(SystemTime::now());
        for _ in 0..10 * MOST_QUEUED {
            let turn = Span::new(place, "turn", Duration::ZERO);
            traces.send(turn, Some(1), "shop", "human");
        }
        assert_eq!(collector.requests(), 0);
        drop(answers);
        traces.stop();

        let spans = collector.spans_by(&Telemetry::off());
        assert!(!spans.is_empty());
        assert!(
            spans.len() <= MOST_QUEUED + MOST_AT_ONCE,
            "{} spans were kept",
            spans.len()
        );
        assert!(was_suppressed.try_iter().all(|suppressed| suppressed));
    }

    #[test]
    fn a_span_says_what_led_to_it_and_how_many_it_left_out() {
        let collector = Collector::start();
        let setting = json!({"endpoint": "http://collector.invalid"});
        let setting = Setting::said(Some(&setting)).unwrap();
        let traces = Traces::to(&setting, &Collector::sender(), collector.client()).unwrap();
        let asked_in = Ids::first();
        let place = Place {
            after: Some(asked_in),
            left_out: 7,
            ..Place::first(SystemTime::UNIX_EPOCH + Duration::from_secs(60))
        };

        let turn = Span::new(place, "turn", Duration::from_secs(90)).failed_if(true);
        traces.send(turn, None, "shop", "human");
        traces.stop();

        let spans = collector.spans_by(&Telemetry::off());
        let [turn] = &spans[..] else {
            panic!("{spans:?}");
        };
        assert_eq!((turn.from, turn.to), (60_000_000_000, 150_000_000_000));
        assert!(turn.failed);
        assert_eq!(turn.told("left_out"), Some("7"));
        assert_eq!(turn.told("chat"), None);
        assert_eq!(turn.trace, place.ids.trace.to_bytes());
        assert_eq!(
            turn.after,
            [(
                asked_in.trace.to_bytes().to_vec(),
                asked_in.span.to_bytes().to_vec()
            )]
        );
    }
}
