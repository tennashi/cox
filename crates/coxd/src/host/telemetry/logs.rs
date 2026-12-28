//! The warnings and the errors Cox says, sent as OpenTelemetry logs over
//! OTLP/HTTP to `<endpoint>/v1/logs`, so that the human goes from a bump
//! on a graph to what Cox said then without opening the run's file on the
//! Mac. A panic is said as an error, and goes with them.
//!
//! coxd and the window are two processes, and each sends what it says by
//! itself, as a service of its own name: `coxd`, and [`WINDOW`]. Both say
//! which Cox they are of as the metrics do, by the machine's name and the
//! name of the data folder.
//!
//! A record carries how grave what was said is, the target it was said
//! under, the file and the line of Cox's code that said it, the message,
//! and the fields, as the run's file has them. So a message can name a
//! file or a folder. What another crate said, as gpui, carries its
//! target and no file: the compiler knows a dependency's file by its
//! whole path, which holds the home folder of whoever built Cox (see
//! [`of_cox`]). It carries the number of the chat it was said in
//! (`chat`) and the name of that chat's project (`project`) when it was
//! said in a chat's span, or with a field of that name, unless
//! `settings.json` turns either off. Nothing else of a span is sent: not
//! the folder a chat works in. And nothing said under a target of
//! [`NEVER_SENT`] is sent, however grave. A record of a chat whose turn
//! runs points to that turn's trace (see [`super::traces`]), which
//! [`Lines::within`] is told.
//!
//! [`layer`] takes what is said from the start of the process, before the
//! settings are read: [`Lines`] keeps the last [`MOST_WAITING`] until
//! [`Lines::send`] says where they go, or that they go nowhere. From then
//! on the SDK's batch processor has them: it keeps at most
//! [`MOST_QUEUED`] on the way and drops the rest, so that an endpoint
//! that is down neither holds the thread that says something nor grows
//! what Cox keeps in memory. It sends on a thread of its own, where the
//! SDK suppresses the telemetry: what is said there, as that a send
//! failed, is never taken, so a send that fails makes no record to send.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::Context as _;
use opentelemetry::Context;
use opentelemetry::logs::{AnyValue, LogRecord as _, Logger as _, LoggerProvider as _, Severity};
use opentelemetry_http::HttpClient;
use opentelemetry_otlp::{LogExporter, WithExportConfig as _, WithHttpConfig as _};
use opentelemetry_sdk::logs::{
    BatchConfigBuilder, BatchLogProcessor, SdkLogger, SdkLoggerProvider,
};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber, span};
use tracing_log::NormalizeEvent as _;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::registry::LookupSpan;

use super::traces::Ids;
use super::{SEND_WITHIN, Sender, Setting};

/// Where under the endpoint OTLP/HTTP takes logs.
const LOGS: &str = "/v1/logs";

/// The service the window sends as.
pub const WINDOW: &str = "cox-window";

/// The targets nothing of which is sent, each with why: they carry what
/// the human typed, what an agent said, or what a page or a program
/// showed, which is not Cox's to send anywhere. A target under one of
/// them, as `cox_acp::wire::more`, is left out with it.
pub const NEVER_SENT: &[(&str, &str)] = &[
    (
        cox_acp::WIRE,
        "every message between Cox and an agent: what the human typed and what the agent said",
    ),
    (
        cox_acp::STDERR,
        "what an agent writes to standard error, in the agent's own words",
    ),
    (
        crate::agent::mcp::WIRE,
        "every message between an agent and Cox's tools: pages, commands' output, screenshots",
    ),
    (
        crate::agent::mcp::ASKS,
        "what a tool asks of the stage, as the text to type into a page",
    ),
    (
        crate::agent::mcp::ASKED,
        "the same, as the stage carries it out",
    ),
    (
        "coxd::programs::mcp",
        "what the MCP servers the human lists, and their providers, say, and their addresses, \
         whose path or query may hold a key",
    ),
];

/// The span a chat's agent runs in, whose `id` is the chat's number.
const CHAT_SPAN: &str = "chat";

/// The attribute, and the field, that tells a chat's number.
const CHAT: &str = "chat";

/// The attribute, and the field, that tells a project's name.
const PROJECT: &str = "project";

/// How many lines wait for [`Lines::send`]: the oldest go first.
pub const MOST_WAITING: usize = 256;

/// How many records wait to be sent: one said while that many wait is
/// dropped.
pub const MOST_QUEUED: usize = 2048;

/// How many records one send carries.
pub const MOST_AT_ONCE: usize = 512;

/// The most bytes of a message that are sent.
const MOST_SAID: usize = 16 << 10;

/// The most bytes of a field that are sent, as of a panic's backtrace,
/// which the run's file has whole.
const MOST_HELD: usize = 8 << 10;

/// How long the last send may take as a process stops.
const LAST_WITHIN: Duration = Duration::from_secs(2);

/// Whether nothing said under `target` is sent.
fn never_sent(target: &str) -> bool {
    NEVER_SENT.iter().any(|(never, _)| {
        target
            .strip_prefix(never)
            .is_some_and(|under| under.is_empty() || under.starts_with("::"))
    })
}

/// How grave a line is.
#[derive(Clone, Copy, Debug)]
enum Grave {
    Warning,
    Error,
}

/// Whether `file`, as the compiler names the file of what was said, is
/// of Cox's own source: the compiler names a crate of the workspace from
/// the workspace's folder, and any other by its whole path.
fn of_cox(file: &str) -> bool {
    file.starts_with("crates/")
}

/// One thing Cox said, as it is sent.
#[derive(Debug)]
struct Line {
    at: SystemTime,
    grave: Grave,
    target: String,
    /// The file of Cox's code that said it, and the number of its line
    /// there: neither for what another crate's code said.
    file: Option<String>,
    number: Option<u32>,
    message: String,
    fields: Vec<(&'static str, AnyValue)>,
    chat: Option<AnyValue>,
    project: Option<String>,
    /// The turn of its chat that ran as it was said.
    turn: Option<Ids>,
}

impl Line {
    /// Takes the field `name` of what was said, which holds `value`.
    fn hold(&mut self, name: &'static str, value: AnyValue) {
        match name {
            "message" => self.message = cut(text(&value), MOST_SAID),
            CHAT => self.chat = Some(number(value)),
            PROJECT => self.project = Some(text(&value)),
            // Where a crate that says it through `log` said it, which the
            // line has already.
            name if name.starts_with("log.") => {}
            _ => {
                let value = match value {
                    AnyValue::String(long) if long.as_str().len() > MOST_HELD => {
                        AnyValue::String(cut(long.as_str().to_owned(), MOST_HELD).into())
                    }
                    value => value,
                };
                self.fields.push((name, value));
            }
        }
    }
}

/// What a chat's span says of its chat.
#[derive(Default)]
struct OfChat {
    chat: Option<AnyValue>,
    project: Option<String>,
}

impl OfChat {
    /// Takes the field `name` of the span, which holds `value`.
    fn hold(&mut self, name: &'static str, value: AnyValue) {
        match name {
            "id" => self.chat = Some(number(value)),
            PROJECT => self.project = Some(text(&value)),
            _ => {}
        }
    }
}

/// `value` as text.
fn text(value: &AnyValue) -> String {
    match value {
        AnyValue::String(text) => text.as_str().to_owned(),
        AnyValue::Int(number) => number.to_string(),
        AnyValue::Double(number) => number.to_string(),
        AnyValue::Boolean(whether) => whether.to_string(),
        other => format!("{other:?}"),
    }
}

/// `value` as a whole number when it is the text of one, as a chat's
/// number said through `Display`.
fn number(value: AnyValue) -> AnyValue {
    match &value {
        AnyValue::String(text) => text
            .as_str()
            .parse()
            .map_or(value, |number: i64| AnyValue::Int(number)),
        _ => value,
    }
}

/// `text`, with no more than its first `most` bytes.
fn cut(mut text: String, most: usize) -> String {
    if text.len() > most {
        let mut end = most;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    text
}

/// Gives each field it is shown to `0`, with what it holds.
struct Each<F>(F);

impl<F: FnMut(&'static str, AnyValue)> Visit for Each<F> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        (self.0)(field.name(), AnyValue::String(format!("{value:?}").into()));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        (self.0)(field.name(), AnyValue::String(value.to_owned().into()));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        (self.0)(field.name(), AnyValue::Int(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        let value = i64::try_from(value).map_or_else(
            |_| AnyValue::String(value.to_string().into()),
            AnyValue::Int,
        );
        (self.0)(field.name(), value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        (self.0)(field.name(), AnyValue::Double(value));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        (self.0)(field.name(), AnyValue::Boolean(value));
    }
}

/// Where the lines of a process go.
enum Stands {
    /// Not said yet: the last [`MOST_WAITING`] wait.
    Waiting(VecDeque<Line>),
    /// To an endpoint.
    Sent(Arc<Sending>),
    /// Nowhere.
    Dropped,
}

/// What sends the lines: the SDK's provider, whose batch processor has
/// the queue and the thread, and what the settings say of names.
struct Sending {
    provider: SdkLoggerProvider,
    logger: SdkLogger,
    /// Whether a record tells its chat's number.
    chats: bool,
    /// Whether a record tells its project's name.
    projects: bool,
}

impl Sending {
    /// Sends as `setting` says, as the Cox `sender`, with `client`, as
    /// the service `service`.
    fn to(
        setting: &Setting,
        sender: &Sender,
        client: impl HttpClient + 'static,
        service: &'static str,
    ) -> anyhow::Result<Self> {
        let endpoint = &setting.endpoint;
        let exporter = LogExporter::builder()
            .with_http()
            .with_http_client(client)
            .with_endpoint(format!("{endpoint}{LOGS}"))
            .with_timeout(SEND_WITHIN)
            .build()
            .with_context(|| format!("{endpoint} is no endpoint to send to"))?;
        let batches = BatchConfigBuilder::default()
            .with_max_queue_size(MOST_QUEUED)
            .with_max_export_batch_size(MOST_AT_ONCE)
            .build();
        let provider = SdkLoggerProvider::builder()
            .with_resource(sender.resource(service))
            .with_log_processor(
                BatchLogProcessor::builder(exporter)
                    .with_batch_config(batches)
                    .build(),
            )
            .build();
        let logger = provider.logger(service);
        Ok(Self {
            provider,
            logger,
            chats: setting.chats,
            projects: setting.projects,
        })
    }

    /// Hands `line` to the batch processor, which drops it when
    /// [`MOST_QUEUED`] wait already.
    fn emit(&self, line: Line) {
        let (severity, name) = match line.grave {
            Grave::Warning => (Severity::Warn, "WARN"),
            Grave::Error => (Severity::Error, "ERROR"),
        };
        let mut record = self.logger.create_log_record();
        record.set_timestamp(line.at);
        record.set_severity_number(severity);
        record.set_severity_text(name);
        record.set_body(AnyValue::String(line.message.into()));
        record.add_attribute("target", line.target);
        if let Some(file) = line.file {
            record.add_attribute("code.file.path", file);
        }
        if let Some(number) = line.number {
            record.add_attribute("code.line.number", i64::from(number));
        }
        for (name, value) in line.fields {
            record.add_attribute(name, value);
        }
        if self.chats
            && let Some(chat) = line.chat
        {
            record.add_attribute(CHAT, chat);
        }
        if self.projects
            && let Some(project) = line.project
        {
            record.add_attribute(PROJECT, project);
        }
        if let Some(turn) = line.turn {
            record.set_trace_context(turn.trace, turn.span, None);
        }
        self.logger.emit(record);
    }
}

/// The warnings and the errors a process says, on their way to where the
/// settings say.
pub struct Lines {
    stands: Mutex<Stands>,
    /// The turn that runs in each chat that has one, by the chat's
    /// number, as coxd last told.
    turns: Mutex<BTreeMap<i64, Ids>>,
}

/// Those of this process. One that never says where they go, as the
/// `cox` an agent runs for Cox's tools, keeps the last [`MOST_WAITING`]
/// and no more.
pub static LINES: Lines = Lines::new();

impl Default for Lines {
    fn default() -> Self {
        Self::new()
    }
}

impl Lines {
    /// None yet, and nowhere to send them yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stands: Mutex::new(Stands::Waiting(VecDeque::new())),
            turns: Mutex::new(BTreeMap::new()),
        }
    }

    fn stands(&self) -> MutexGuard<'_, Stands> {
        self.stands.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Learns that the turns that run are `turns`, by their chats'
    /// numbers: what is said in one of those chats from now on points to
    /// its turn's trace.
    pub fn within(&self, turns: BTreeMap<i64, Ids>) {
        *self.turns.lock().unwrap_or_else(PoisonError::into_inner) = turns;
    }

    /// The turn that runs in the chat numbered `chat`.
    fn turn_of(&self, chat: Option<&AnyValue>) -> Option<Ids> {
        let Some(AnyValue::Int(chat)) = chat else {
            return None;
        };
        let turns = self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        turns.get(chat).copied()
    }

    /// Whether a line said now goes anywhere.
    fn wanted(&self) -> bool {
        !matches!(*self.stands(), Stands::Dropped)
    }

    fn take(&self, line: Line) {
        let sending = match &mut *self.stands() {
            Stands::Waiting(waiting) => {
                if waiting.len() == MOST_WAITING {
                    waiting.pop_front();
                }
                waiting.push_back(line);
                return;
            }
            Stands::Sent(sending) => Arc::clone(sending),
            Stands::Dropped => return,
        };
        sending.emit(line);
    }

    /// Sends the lines where `setting` says from now on, those that
    /// waited first, as the Cox `sender` tells and the service `service`,
    /// with the client `client` makes. They go nowhere when the settings
    /// name no endpoint, or turn the logs off.
    pub(super) fn send<C: HttpClient + 'static>(
        &self,
        setting: Option<&Setting>,
        sender: impl FnOnce() -> Sender,
        client: impl FnOnce() -> C,
        service: &'static str,
    ) {
        let sending = setting
            .filter(|setting| setting.logs)
            .and_then(|setting| {
                Sending::to(setting, &sender(), client(), service)
                    .inspect_err(|error| tracing::error!("what Cox says is not sent: {error:#}"))
                    .ok()
            })
            .map(Arc::new);
        let next = sending
            .as_ref()
            .map_or(Stands::Dropped, |sending| Stands::Sent(Arc::clone(sending)));
        let before = std::mem::replace(&mut *self.stands(), next);
        if let (Stands::Waiting(waited), Some(sending)) = (before, sending) {
            for line in waited {
                sending.emit(line);
            }
        }
    }

    /// Sends what waits to be sent, and waits for the send: for a panic,
    /// after which the process may not live to send it.
    pub fn flush(&self) {
        let sending = match &*self.stands() {
            Stands::Sent(sending) => Arc::clone(sending),
            Stands::Waiting(_) | Stands::Dropped => return,
        };
        let _ = sending.provider.force_flush();
    }

    /// Sends what is left and stops the thread that sends, waiting for
    /// the send no longer than [`LAST_WITHIN`]. What is said after goes
    /// nowhere.
    pub fn stop(&self) {
        let before = std::mem::replace(&mut *self.stands(), Stands::Dropped);
        if let Stands::Sent(sending) = before
            && let Err(error) = sending.provider.shutdown_with_timeout(LAST_WITHIN)
        {
            tracing::warn!("the last of what Cox said was not sent: {error}");
        }
    }
}

/// What takes the warnings and the errors Cox says for `lines`, with the
/// chat they were said in.
pub fn layer<S>(lines: &'static Lines) -> impl Layer<S>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    // The chats' spans too, which are below a warning: a filtered layer
    // is shown no span its filter leaves out.
    let taken = filter_fn(|metadata| {
        if metadata.is_span() {
            metadata.name() == CHAT_SPAN
        } else {
            *metadata.level() <= Level::WARN
        }
    })
    .with_max_level_hint(LevelFilter::INFO);
    Taken(lines).with_filter(taken)
}

struct Taken(&'static Lines);

impl<S> Layer<S> for Taken
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    fn on_new_span(
        &self,
        attributes: &span::Attributes<'_>,
        id: &span::Id,
        said: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let Some(span) = said.span(id) else {
            return;
        };
        let mut of = OfChat::default();
        attributes.record(&mut Each(|name, value| of.hold(name, value)));
        span.extensions_mut().insert(of);
    }

    fn on_record(
        &self,
        id: &span::Id,
        values: &span::Record<'_>,
        said: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let Some(span) = said.span(id) else {
            return;
        };
        if let Some(of) = span.extensions_mut().get_mut::<OfChat>() {
            values.record(&mut Each(|name, value| of.hold(name, value)));
        }
    }

    fn on_event(&self, event: &Event<'_>, said: tracing_subscriber::layer::Context<'_, S>) {
        if Context::is_current_telemetry_suppressed() || !self.0.wanted() {
            return;
        }
        let through_log = event.normalized_metadata();
        let metadata = through_log.as_ref().unwrap_or_else(|| event.metadata());
        if never_sent(metadata.target()) {
            return;
        }
        let grave = match *metadata.level() {
            Level::ERROR => Grave::Error,
            Level::WARN => Grave::Warning,
            _ => return,
        };
        let file = metadata.file().filter(|file| of_cox(file));
        let mut line = Line {
            at: SystemTime::now(),
            grave,
            target: metadata.target().to_owned(),
            file: file.map(str::to_owned),
            number: file.and(metadata.line()),
            message: String::new(),
            fields: Vec::new(),
            chat: None,
            project: None,
            turn: None,
        };
        event.record(&mut Each(|name, value| line.hold(name, value)));
        let of_chat = said.event_scope(event).and_then(|mut spans| {
            spans.find_map(|span| {
                let held = span.extensions();
                let of = held.get::<OfChat>()?;
                Some((of.chat.clone(), of.project.clone()))
            })
        });
        if let Some((chat, project)) = of_chat {
            line.chat = line.chat.or(chat);
            line.project = line.project.or(project);
        }
        line.turn = self.0.turn_of(line.chat.as_ref());
        self.0.take(line);
    }
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
    use opentelemetry_proto::tonic::common::v1::{KeyValue, any_value};
    use prost::Message as _;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use tracing_subscriber::layer::SubscriberExt as _;

    use super::super::testing::Collector;
    use super::*;

    /// A record as it arrived: who sent it, how grave it is, what it
    /// says, and what else it carries, each as text.
    #[derive(Debug)]
    struct Told {
        sender: BTreeMap<String, String>,
        level: String,
        message: String,
        carries: BTreeMap<String, String>,
        /// The trace and the span it points to, or nothing.
        trace: Vec<u8>,
        span: Vec<u8>,
    }

    fn texts(said: Vec<KeyValue>) -> BTreeMap<String, String> {
        said.into_iter()
            .map(|one| {
                let value = match one.value.and_then(|value| value.value) {
                    Some(any_value::Value::StringValue(text)) => text,
                    Some(any_value::Value::IntValue(number)) => number.to_string(),
                    Some(any_value::Value::BoolValue(whether)) => whether.to_string(),
                    Some(any_value::Value::DoubleValue(number)) => number.to_string(),
                    other => panic!("{} is {other:?}", one.key),
                };
                (one.key, value)
            })
            .collect()
    }

    /// Lines that are sent with `client` as a `settings.json` would have
    /// them that says `more` beside the endpoint.
    fn lines_with(more: Value, client: impl HttpClient + 'static) -> &'static Lines {
        let lines: &'static Lines = Box::leak(Box::default());
        start(lines, more, client);
        lines
    }

    fn start(lines: &Lines, mut more: Value, client: impl HttpClient + 'static) {
        more["endpoint"] = json!("http://collector.invalid/");
        let setting = Setting::said(Some(&more));
        lines.send(setting.as_ref(), Collector::sender, || client, "coxd");
    }

    fn lines(collector: &Collector) -> &'static Lines {
        lines_with(json!({}), collector.client())
    }

    /// What `lines` sent to `collector` by the time it stopped, which
    /// stops it.
    fn told(collector: &Collector, lines: &Lines) -> Vec<Told> {
        lines.stop();
        let mut told = Vec::new();
        for (path, body) in collector.posted() {
            assert_eq!(path, "/v1/logs");
            let request = ExportLogsServiceRequest::decode(body.as_slice()).unwrap();
            for resource in request.resource_logs {
                let sender = texts(resource.resource.unwrap_or_default().attributes);
                let records = resource
                    .scope_logs
                    .into_iter()
                    .flat_map(|scope| scope.log_records);
                for record in records {
                    let message = match record.body.and_then(|body| body.value) {
                        Some(any_value::Value::StringValue(message)) => message,
                        other => panic!("a record says {other:?}"),
                    };
                    told.push(Told {
                        sender: sender.clone(),
                        level: record.severity_text,
                        message,
                        carries: texts(record.attributes),
                        trace: record.trace_id,
                        span: record.span_id,
                    });
                }
            }
        }
        told
    }

    /// Runs `says` where what it says is taken for `lines`.
    fn saying(lines: &'static Lines, says: impl FnOnce()) {
        let subscriber = tracing_subscriber::registry().with(layer(lines));
        tracing::subscriber::with_default(subscriber, says);
    }

    fn messages(told: &[Told]) -> Vec<&str> {
        told.iter().map(|told| told.message.as_str()).collect()
    }

    #[test]
    fn a_warning_is_sent_with_where_it_was_said_and_its_fields() {
        let collector = Collector::start();
        let lines = lines(&collector);

        let said_at = line!() + 2;
        saying(lines, || {
            tracing::warn!(tries = 3, late = true, why = %"no route", "the phone is not served");
            tracing::info!("coxd runs");
            tracing::debug!("coxd looks");
        });

        let told = told(&collector, lines);
        assert_eq!(messages(&told), ["the phone is not served"]);
        assert_eq!(told[0].level, "WARN");
        let carries = [
            ("target", module_path!().to_owned()),
            ("code.file.path", file!().to_owned()),
            ("code.line.number", said_at.to_string()),
            ("tries", "3".to_owned()),
            ("late", "true".to_owned()),
            ("why", "no route".to_owned()),
        ];
        let carries: BTreeMap<_, _> = carries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect();
        assert_eq!(told[0].carries, carries);
        assert_eq!(told[0].sender["service.name"], "coxd");
        assert_eq!(told[0].sender["host.name"], "a-mac.local");
        assert_eq!(told[0].sender["service.instance.id"], "an-install");
    }

    #[test]
    fn what_another_crate_said_is_sent_with_its_target_and_no_file() {
        let collector = Collector::start();
        let lines = lines(&collector);

        let said = |file: &str| {
            let record = tracing_log::log::Record::builder()
                .args(format_args!("the window is gone"))
                .level(tracing_log::log::Level::Warn)
                .target("gpui::window")
                .file(Some(file))
                .line(Some(7))
                .build();
            tracing_log::format_trace(&record).unwrap();
        };
        saying(lines, || {
            said("/Users/someone/.cargo/registry/src/index.crates.io-0/gpui-0.2.2/src/window.rs");
            said("src/window.rs");
            said("crates/cox/src/app/busy.rs");
        });

        let told = told(&collector, lines);
        let carried: Vec<Vec<_>> = told
            .iter()
            .map(|told| {
                told.carries
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str()))
                    .collect()
            })
            .collect();
        let of_another = vec![("target", "gpui::window")];
        assert_eq!(
            carried,
            [
                of_another.clone(),
                of_another,
                vec![
                    ("code.file.path", "crates/cox/src/app/busy.rs"),
                    ("code.line.number", "7"),
                    ("target", "gpui::window"),
                ],
            ]
        );
    }

    #[test]
    fn an_error_and_a_panic_are_sent_as_errors() {
        let collector = Collector::start();
        let lines = lines(&collector);

        saying(lines, || {
            tracing::error!("the store is gone");
            tracing::error!(target: "cox::panic", backtrace = %"0: main", "index out of bounds");
        });

        let told = told(&collector, lines);
        assert_eq!(
            messages(&told),
            ["the store is gone", "index out of bounds"]
        );
        assert!(told.iter().all(|told| told.level == "ERROR"));
        assert_eq!(told[1].carries["target"], "cox::panic");
        assert_eq!(told[1].carries["backtrace"], "0: main");
    }

    #[test]
    fn nothing_said_to_or_by_an_agent_is_sent_however_grave() {
        let collector = Collector::start();
        let lines = lines(&collector);

        saying(lines, || {
            tracing::error!(target: "cox_acp::wire", from = "cox", "what the human typed");
            tracing::error!(target: "cox_acp::wire::more", "what the agent said");
            tracing::error!(target: "cox_acp::stderr", "what the agent wrote");
            tracing::error!(target: "cox::agent::mcp::wire", "a page's text");
            tracing::warn!(target: "cox::agent::mcp::asks", "asks the stage to type");
            tracing::warn!(target: "cox::stage::asked", "the stage types");
            tracing::warn!(target: "coxd::programs::mcp::relay", "what a server said");
            tracing::error!(target: "cox_acp::wired", "another target of the crate");
        });

        let told = told(&collector, lines);
        assert_eq!(messages(&told), ["another target of the crate"]);
        let listed: Vec<_> = NEVER_SENT.iter().map(|(target, _)| *target).collect();
        assert_eq!(
            listed,
            [
                "cox_acp::wire",
                "cox_acp::stderr",
                "cox::agent::mcp::wire",
                "cox::agent::mcp::asks",
                "cox::stage::asked",
                "coxd::programs::mcp"
            ]
        );
    }

    /// Says a warning in a chat's span, as an agent's thread does, one
    /// with the chat's number as a field, as coxd's own thread does, and
    /// one of no chat.
    fn say_in_and_out_of_a_chat() {
        let chat = tracing::info_span!(
            "chat",
            id = tracing::field::Empty,
            cwd = "/Users/someone/secret",
            project = tracing::field::Empty
        );
        chat.record("id", tracing::field::display(7));
        chat.record("project", "cox");
        chat.in_scope(|| tracing::warn!("the agent closed"));
        tracing::warn!(chat = 9, "a chat cut off does not go on");
        tracing::warn!("the phone is not served");
    }

    fn chats_and_projects(told: &[Told]) -> Vec<(Option<&str>, Option<&str>)> {
        fn of<'told>(told: &'told Told, key: &str) -> Option<&'told str> {
            told.carries.get(key).map(String::as_str)
        }
        told.iter()
            .map(|told| (of(told, "chat"), of(told, "project")))
            .collect()
    }

    #[test]
    fn a_record_tells_its_chat_and_its_project_and_nothing_else_of_the_span() {
        let collector = Collector::start();
        let lines = lines(&collector);

        saying(lines, say_in_and_out_of_a_chat);

        let told = told(&collector, lines);
        assert_eq!(
            chats_and_projects(&told),
            [(Some("7"), Some("cox")), (Some("9"), None), (None, None)]
        );
        for told in &told {
            assert!(!format!("{told:?}").contains("secret"), "{told:?}");
        }
    }

    #[test]
    fn a_record_of_a_chat_whose_turn_runs_points_to_the_turn_s_trace() {
        let collector = Collector::start();
        let lines = lines_with(json!({"chats": false}), collector.client());
        let turn = Ids::first();

        lines.within(BTreeMap::from([(7, turn), (8, Ids::first())]));
        saying(lines, say_in_and_out_of_a_chat);
        lines.within(BTreeMap::new());
        saying(lines, say_in_and_out_of_a_chat);

        let told = told(&collector, lines);
        let points_to: Vec<_> = told
            .iter()
            .map(|told| (told.trace.as_slice(), told.span.as_slice()))
            .collect();
        let none: (&[u8], &[u8]) = (&[], &[]);
        let (trace, span) = (turn.trace.to_bytes(), turn.span.to_bytes());
        assert_eq!(
            points_to,
            [(&trace[..], &span[..]), none, none, none, none, none]
        );
    }

    #[test]
    fn the_settings_keep_the_chats_and_the_projects_out() {
        for (more, expected) in [
            (json!({"chats": false}), [(None, Some("cox")), (None, None)]),
            (
                json!({"projects": false}),
                [(Some("7"), None), (Some("9"), None)],
            ),
            (
                json!({"chats": false, "projects": false}),
                [(None, None), (None, None)],
            ),
        ] {
            let collector = Collector::start();
            let lines = lines_with(more.clone(), collector.client());

            saying(lines, say_in_and_out_of_a_chat);

            let told = told(&collector, lines);
            assert_eq!(chats_and_projects(&told)[..2], expected, "{more}");
        }
    }

    #[test]
    fn the_settings_turn_the_logs_off_and_leave_the_metrics_on() {
        let collector = Collector::start();
        let lines = lines_with(json!({"logs": false}), collector.client());
        let telemetry = collector.telemetry_with(json!({"logs": false}));

        saying(lines, || tracing::error!("the store is gone"));
        telemetry.count(super::super::Counter::Starts, &[]);

        assert!(telemetry.on());
        assert!(!lines.wanted());
        assert!(told(&collector, lines).is_empty());
        assert_eq!(collector.sent_by(&telemetry).len(), 1);
    }

    #[test]
    fn nothing_is_sent_unless_the_settings_name_an_endpoint() {
        let collector = Collector::start();
        let lines: &'static Lines = Box::leak(Box::default());
        lines.send(
            None,
            || panic!("a Cox that sends nothing has no need to say which it is"),
            || collector.client(),
            "coxd",
        );

        saying(lines, || tracing::error!("the store is gone"));

        assert!(told(&collector, lines).is_empty());
    }

    #[test]
    fn what_was_said_before_the_settings_were_read_is_sent_once_they_are() {
        let collector = Collector::start();
        let lines: &'static Lines = Box::leak(Box::default());

        saying(lines, || {
            for said in 0..MOST_WAITING + 2 {
                tracing::warn!("early {said}");
            }
        });
        start(lines, json!({}), collector.client());
        saying(lines, || tracing::warn!("late"));

        let told = told(&collector, lines);
        assert_eq!(told.len(), MOST_WAITING + 1);
        assert_eq!(told[0].message, "early 2");
        assert_eq!(told[MOST_WAITING].message, "late");
    }

    #[test]
    fn an_endpoint_that_does_not_answer_holds_nobody_and_keeps_no_more_than_the_queue() {
        let collector = Collector::start();
        let (stuck, answers, was_suppressed) = collector.stuck();
        let lines = lines_with(json!({}), stuck);

        saying(lines, || {
            for said in 0..10 * MOST_QUEUED {
                tracing::error!(said, "the store is gone");
            }
        });
        assert_eq!(collector.requests(), 0);
        drop(answers);

        let told = told(&collector, lines);
        assert!(!told.is_empty());
        assert!(
            told.len() <= MOST_QUEUED + MOST_AT_ONCE,
            "{} records were kept",
            told.len()
        );
        assert!(was_suppressed.try_iter().all(|suppressed| suppressed));
    }

    #[test]
    fn what_is_said_while_the_telemetry_is_suppressed_is_not_taken() {
        let collector = Collector::start();
        let lines = lines(&collector);

        saying(lines, || {
            let sending = Context::enter_telemetry_suppressed_scope();
            tracing::warn!("Cox's telemetry is not taken");
            drop(sending);
            tracing::warn!("the phone is not served");
        });

        let told = told(&collector, lines);
        assert_eq!(messages(&told), ["the phone is not served"]);
    }

    #[test]
    fn a_long_message_and_a_long_field_are_cut() {
        let collector = Collector::start();
        let lines = lines(&collector);

        saying(lines, || {
            let long = "\u{e9}".repeat(MOST_SAID);
            tracing::error!(backtrace = long, "{long}");
        });

        let told = told(&collector, lines);
        assert_eq!(told[0].message.len(), MOST_SAID + '…'.len_utf8());
        assert_eq!(
            told[0].carries["backtrace"].len(),
            MOST_HELD + '…'.len_utf8()
        );
    }
}
