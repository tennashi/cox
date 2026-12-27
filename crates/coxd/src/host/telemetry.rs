//! What coxd and the phone's page measure of themselves, so that the
//! human sees how Cox does without being the one who notices it: sent as
//! OpenTelemetry metrics over OTLP/HTTP to the endpoint `settings.json`
//! names, as `{"telemetry": {"endpoint": "http://127.0.0.1:4318"}}`, and
//! to nowhere unless it names one. coxd reads the setting as it starts.
//! The window measures itself too, and sends by itself, as a service of
//! its own name, what [`Telemetry::of_window`] records: it is another
//! process, and what it measured would otherwise have to pass through
//! coxd.
//! The warnings and the errors Cox says go there too, as OpenTelemetry
//! logs: see [`logs`]. And where the time of each turn went, as
//! OpenTelemetry traces: see [`traces`].
//!
//! [`instruments`] is the table of what is measured. An instrument is a
//! [`Histogram`], a [`Counter`] or a [`Gauge`], and coxd records on each
//! through the calls of [`Telemetry`] that take its type. Unless the
//! settings name an endpoint, that is [`Telemetry::off`], which records
//! nothing, opens no connection and starts no thread.
//!
//! What is sent says which coxd sent it, by the machine's name and the
//! name its data folder was given, so that the coxd of two machines, or
//! two on one, that send to one endpoint are told apart.
//!
//! The OpenTelemetry SDK's periodic reader collects what was recorded and
//! sends it on a thread of its own, once a minute, or as often as
//! `OTEL_METRIC_EXPORT_INTERVAL` says, in milliseconds, or else the
//! setting, in seconds, as `{"telemetry": {"interval": 30}}`, and [`Ureq`]
//! sends from that thread: nothing of it runs on coxd's one thread but
//! the recording itself. A gauge is therefore set from coxd's thread,
//! where what it tells changes, and not read by the reader's.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use opentelemetry::metrics::MeterProvider as _;
use opentelemetry::{KeyValue, metrics};
use opentelemetry_http::{Bytes, HttpClient, HttpError, Request, Response};
use opentelemetry_otlp::{MetricExporter, WithExportConfig as _, WithHttpConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{OTEL_METRIC_EXPORT_INTERVAL, PeriodicReader, SdkMeterProvider};
use serde_json::Value;

pub mod aside;
pub mod instruments;
pub mod logs;
pub mod traces;

pub use instruments::{Counter, Gauge, Histogram, Instrument, Service};
use instruments::{ProjectNames, Spec};

/// The key of `settings.json` that turns the telemetry on.
pub const SETTING: &str = "telemetry";

/// How often what was recorded is sent unless the environment or the
/// settings say.
pub const INTERVAL: Duration = Duration::from_mins(1);

/// Where under the endpoint OTLP/HTTP takes metrics.
const METRICS: &str = "/v1/metrics";

/// The service coxd sends as.
const COXD: &str = "coxd";

/// How long a send may take before it is given up, so that an endpoint
/// that does not answer holds neither the reader's thread nor coxd's
/// stop for long.
const SEND_WITHIN: Duration = Duration::from_secs(5);

/// The most measurements of one report of the phone's page that are
/// read: the page reports far fewer every few seconds.
pub const MOST_REPORTED: usize = 500;

/// Where coxd's measurements go: to an OTLP endpoint, or nowhere. A
/// clone records to the same place.
#[derive(Clone, Default)]
pub struct Telemetry(Option<Arc<Sending>>);

/// What sends the measurements: the SDK's provider, whose reader has the
/// thread, and what the SDK records each instrument on, in the order of
/// its kind's `ALL`: nothing for an instrument another process records.
struct Sending {
    /// The process that sends.
    service: Service,
    provider: SdkMeterProvider,
    histograms: Vec<Option<metrics::Histogram<f64>>>,
    counters: Vec<Option<metrics::Counter<f64>>>,
    gauges: Vec<Option<metrics::Gauge<f64>>>,
    /// Whether a project is told by its name, as the settings say.
    names: bool,
    /// The projects coxd knows, which stay none unless `names`.
    projects: RwLock<ProjectNames>,
    /// What sends the traces, unless the settings turn them off.
    traces: Option<traces::Traces>,
}

impl Sending {
    /// The labels of a measurement of the instrument of `spec` whose
    /// values are `said`, as the SDK takes them.
    fn labels(&self, spec: &Spec, said: &[&str]) -> Vec<KeyValue> {
        let projects = self.projects.read().unwrap_or_else(PoisonError::into_inner);
        spec.labelled(said, &projects)
            .map(|(key, value)| KeyValue::new(key, value))
            .collect()
    }
}

/// What `settings.json` holds as `telemetry`, once it names an endpoint.
#[derive(Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a key of settings.json that says true or false"
)]
struct Setting {
    /// Where to send, without a `/` at its end.
    endpoint: String,
    /// Whether a project is told by its name.
    projects: bool,
    /// Whether a log record tells the number of the chat it was said in.
    chats: bool,
    /// Whether the warnings and the errors are sent.
    logs: bool,
    /// Whether the traces are sent.
    traces: bool,
    /// How often what was recorded is sent, if the settings say.
    interval: Option<Duration>,
}

impl Setting {
    /// What `setting` says, as [`Self::read`] reads it, saying so in the
    /// log when it cannot be read.
    fn said(setting: Option<&Value>) -> Option<Self> {
        Self::read(setting)
            .inspect_err(|why| {
                tracing::error!("\"telemetry\" in settings.json cannot be read: {why}");
            })
            .ok()
            .flatten()
    }

    /// Whether `setting` turns on what its key `key` names, which is on
    /// unless it says `false`.
    fn on(setting: &serde_json::Map<String, Value>, key: &str) -> Result<bool, String> {
        match setting.get(key) {
            None | Some(Value::Null) => Ok(true),
            Some(Value::Bool(on)) => Ok(*on),
            Some(other) => Err(format!("\"{key}\" is {other}, neither true nor false")),
        }
    }

    /// What `setting`, the value of `telemetry`, says; none when it holds
    /// nothing, or names no endpoint.
    fn read(setting: Option<&Value>) -> Result<Option<Self>, String> {
        let Some(setting) = setting.filter(|setting| !setting.is_null()) else {
            return Ok(None);
        };
        let Some(setting) = setting.as_object() else {
            return Err(format!("{setting} is not {{\"endpoint\": ...}}"));
        };
        let endpoint = match setting.get("endpoint") {
            None | Some(Value::Null) => return Ok(None),
            Some(Value::String(endpoint))
                if endpoint.starts_with("http://") || endpoint.starts_with("https://") =>
            {
                endpoint.trim_end_matches('/').to_owned()
            }
            Some(endpoint) => {
                return Err(format!(
                    "{endpoint} is no endpoint, as \"http://127.0.0.1:4318\""
                ));
            }
        };
        Ok(Some(Self {
            endpoint,
            projects: Self::on(setting, "projects")?,
            chats: Self::on(setting, "chats")?,
            logs: Self::on(setting, "logs")?,
            traces: Self::on(setting, "traces")?,
            interval: match setting.get("interval") {
                None | Some(Value::Null) => None,
                Some(interval) => Some(
                    interval
                        .as_u64()
                        .filter(|seconds| *seconds > 0)
                        .map(Duration::from_secs)
                        .ok_or_else(|| format!("\"interval\" is {interval}, no seconds"))?,
                ),
            },
        }))
    }

    /// How often to send, when the settings say and
    /// `OTEL_METRIC_EXPORT_INTERVAL`, which goes ahead of them, does
    /// not: `environment` is what it holds.
    fn every(&self, environment: Option<&str>) -> Option<Duration> {
        self.interval.filter(|_| environment.is_none())
    }
}

/// What tells this Cox from another that sends to the same endpoint.
struct Sender {
    /// The machine's name, if it says one.
    host: Option<String>,
    /// The name this data folder was given.
    install: String,
}

impl Sender {
    /// This Cox.
    fn this() -> Self {
        Self {
            host: host(),
            install: crate::daemon::peers::guests::install().into(),
        }
    }

    /// What everything this Cox sends as `service`, coxd or the window,
    /// says of who sends it.
    fn resource(&self, service: &'static str) -> Resource {
        Resource::builder()
            .with_service_name(service)
            .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
            .with_attribute(KeyValue::new("service.instance.id", self.install.clone()))
            .with_attributes(
                self.host
                    .clone()
                    .map(|host| KeyValue::new("host.name", host)),
            )
            .build()
    }
}

/// The name this machine goes by, as `hostname` says it.
fn host() -> Option<String> {
    let mut name = [0_u8; 256];
    // SAFETY: `name` is writable for the length given, which is all
    // `gethostname` asks.
    let failed = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } != 0;
    if failed {
        return None;
    }
    let end = name.iter().position(|byte| *byte == 0)?;
    String::from_utf8(name[..end].to_vec())
        .ok()
        .filter(|name| !name.is_empty())
}

impl Telemetry {
    /// Records nothing and sends nothing.
    #[must_use]
    pub fn off() -> Self {
        Self(None)
    }

    /// Sends where this Cox's `settings.json` says, or is off when it
    /// names no endpoint, or one that cannot be sent to. The warnings and
    /// the errors coxd says go there too from then on, with those it
    /// said so far (see [`logs`]).
    #[must_use]
    pub fn read() -> Self {
        let setting = Setting::said(crate::settings::kept(SETTING).as_ref());
        logs::LINES.send(setting.as_ref(), Sender::this, || Ureq::new(OF_LOGS), COXD);
        Self::as_set(setting.as_ref(), Sender::this, Ureq::new, Service::Coxd)
    }

    /// [`Self::read`] for the window's process: what it records and the
    /// warnings and the errors it says are sent as the window's, and it
    /// sends no traces.
    #[must_use]
    pub fn of_window() -> Self {
        let setting = Setting::said(crate::settings::kept(SETTING).as_ref());
        let service = Service::Window;
        logs::LINES.send(
            setting.as_ref(),
            Sender::this,
            || Ureq::of_window(OF_LOGS),
            service.name(),
        );
        Self::as_set(setting.as_ref(), Sender::this, Ureq::of_window, service)
    }

    /// Sends where `setting`, what `settings.json` holds as `telemetry`,
    /// says, if it says, as the coxd `sender` tells, with the client
    /// `client` makes for each of what it sends.
    #[cfg(any(test, feature = "test-support"))]
    fn set_up<C: HttpClient + 'static>(
        setting: Option<&Value>,
        sender: impl FnOnce() -> Sender,
        client: impl Fn(&'static str) -> C,
        service: Service,
    ) -> Self {
        Self::as_set(Setting::said(setting).as_ref(), sender, client, service)
    }

    /// Sends as `setting` says, if it names an endpoint, as the Cox
    /// `sender` tells and the process `service` of it, with the client
    /// `client` makes for each of what it sends: [`OF_METRICS`], and
    /// [`OF_TRACES`].
    fn as_set<C: HttpClient + 'static>(
        setting: Option<&Setting>,
        sender: impl FnOnce() -> Sender,
        client: impl Fn(&'static str) -> C,
        service: Service,
    ) -> Self {
        let Some(setting) = setting else {
            return Self::off();
        };
        let name = service.name();
        match Self::to(setting, &sender(), client, service) {
            Ok(telemetry) => {
                tracing::info!(
                    endpoint = setting.endpoint,
                    "{name} sends its telemetry over OTLP"
                );
                telemetry
            }
            Err(error) => {
                tracing::error!("{name}'s telemetry is not sent: {error:#}");
                Self::off()
            }
        }
    }

    /// Sends as `setting` says, as the process `service` of the Cox
    /// `sender`, with the clients `client` makes: the instruments
    /// `service` records, and for coxd the traces.
    fn to<C: HttpClient + 'static>(
        setting: &Setting,
        sender: &Sender,
        client: impl Fn(&'static str) -> C,
        service: Service,
    ) -> anyhow::Result<Self> {
        let endpoint = &setting.endpoint;
        let exporter = MetricExporter::builder()
            .with_http()
            .with_http_client(client(OF_METRICS))
            .with_endpoint(format!("{endpoint}{METRICS}"))
            .build()
            .with_context(|| format!("{endpoint} is no endpoint to send to"))?;
        let provider = SdkMeterProvider::builder().with_resource(sender.resource(service.name()));
        let provider =
            match setting.every(std::env::var(OTEL_METRIC_EXPORT_INTERVAL).ok().as_deref()) {
                Some(every) => provider.with_reader(
                    PeriodicReader::builder(exporter)
                        .with_interval(every)
                        .build(),
                ),
                None => provider.with_periodic_exporter(exporter),
            }
            .build();
        let meter = provider.meter(service.name());
        let own = |spec: &'static Spec| (spec.by == service).then_some(spec);
        let histograms = Histogram::ALL
            .iter()
            .map(|histogram| {
                let spec = own(histogram.spec())?;
                let built = meter
                    .f64_histogram(spec.name)
                    .with_unit(spec.unit.name())
                    .with_boundaries(spec.unit.buckets())
                    .build();
                Some(built)
            })
            .collect();
        let counters = Counter::ALL
            .iter()
            .map(|counter| {
                let spec = own(counter.spec())?;
                let built = meter
                    .f64_counter(spec.name)
                    .with_unit(spec.unit.name())
                    .build();
                Some(built)
            })
            .collect();
        let gauges = Gauge::ALL
            .iter()
            .map(|gauge| {
                let spec = own(gauge.spec())?;
                let built = meter
                    .f64_gauge(spec.name)
                    .with_unit(spec.unit.name())
                    .build();
                Some(built)
            })
            .collect();
        let traces = (service == Service::Coxd && setting.traces)
            .then(|| traces::Traces::to(setting, sender, client(OF_TRACES)))
            .transpose()?;
        Ok(Self(Some(Arc::new(Sending {
            service,
            provider,
            histograms,
            counters,
            gauges,
            names: setting.projects,
            projects: RwLock::default(),
            traces,
        }))))
    }

    /// Whether what is recorded is sent anywhere.
    #[must_use]
    pub fn on(&self) -> bool {
        self.0.is_some()
    }

    /// Records the measurement `value` on `histogram`, with the values of
    /// its labels, `labels`, in the order of its spec's. A label's value
    /// the table does not let through is told as `other`, and a `value`
    /// no measurement can be is left out, as is a measurement on an
    /// instrument another process records.
    pub fn record(&self, histogram: Histogram, value: f64, labels: &[&str]) {
        let Some(sending) = &self.0 else {
            return;
        };
        let Some(recorded) = &sending.histograms[histogram as usize] else {
            return;
        };
        let spec = histogram.spec();
        if spec.unit.takes(value) {
            recorded.record(value, &sending.labels(spec, labels));
        }
    }

    /// Records `lasted` on `histogram`, in seconds.
    pub fn lasted(&self, histogram: Histogram, lasted: Duration, labels: &[&str]) {
        self.record(histogram, lasted.as_secs_f64(), labels);
    }

    /// Records the time since `since` on `histogram`.
    pub fn seconds(&self, histogram: Histogram, since: Instant, labels: &[&str]) {
        if self.on() {
            self.record(histogram, since.elapsed().as_secs_f64(), labels);
        }
    }

    /// Records `amount`, a size or a number of things, on `histogram`.
    pub fn amount(&self, histogram: Histogram, amount: usize, labels: &[&str]) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a count or a size too large to be whole is left out anyway"
        )]
        self.record(histogram, amount as f64, labels);
    }

    /// Counts on `counter` that what it counts happened once, with the
    /// values of its labels as [`Self::record`] takes them.
    pub fn count(&self, counter: Counter, labels: &[&str]) {
        self.add(counter, 1.0, labels);
    }

    /// Adds `amount` to `counter`, which counts more than one at a time,
    /// as tokens. An `amount` that cannot be one is left out.
    pub fn add(&self, counter: Counter, amount: f64, labels: &[&str]) {
        let Some(sending) = &self.0 else {
            return;
        };
        let Some(adds) = &sending.counters[counter as usize] else {
            return;
        };
        let spec = counter.spec();
        if spec.unit.takes(amount) {
            adds.add(amount, &sending.labels(spec, labels));
        }
    }

    /// Sets `gauge` to `value`, which it tells until it is set again. A
    /// `value` that cannot be one is left out.
    pub fn set(&self, gauge: Gauge, value: f64, labels: &[&str]) {
        let Some(sending) = &self.0 else {
            return;
        };
        let Some(held) = &sending.gauges[gauge as usize] else {
            return;
        };
        let spec = gauge.spec();
        if spec.unit.takes(value) {
            held.record(value, &sending.labels(spec, labels));
        }
    }

    /// Sets `gauge`, which holds when something last happened, to now.
    pub fn now(&self, gauge: Gauge, labels: &[&str]) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "milliseconds since the epoch are whole in a float for ages to come"
        )]
        let now = jiff::Timestamp::now().as_millisecond() as f64 / 1000.0;
        self.set(gauge, now, labels);
    }

    /// Learns that the projects coxd knows are those named `names`, the
    /// only names a label tells a project by from then on. Unless the
    /// settings turn the names off: every project is then told as
    /// `other`.
    pub fn know_projects<'a>(&self, names: impl Iterator<Item = &'a str> + Clone) {
        let Some(sending) = &self.0 else {
            return;
        };
        if !sending.names {
            return;
        }
        let known = sending
            .projects
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .are(names.clone());
        if !known {
            *sending
                .projects
                .write()
                .unwrap_or_else(PoisonError::into_inner) = ProjectNames::named(names);
        }
    }

    /// What a label tells the project named `name` as: its name, once
    /// coxd knows it, or `other`.
    #[must_use]
    pub fn project(&self, name: &str) -> Cow<'static, str> {
        let Some(sending) = &self.0 else {
            return Cow::Borrowed(instruments::OTHER);
        };
        let projects = sending
            .projects
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        instruments::PROJECT.value(name, &projects)
    }

    /// Sends `span`, which ended, as of the chat numbered `chat` in the
    /// project named `project`, which it tells as a label does: by its
    /// name once coxd knows it, unless the settings turn the names off,
    /// or as `other`. The chat is `role` among the chats that opened each
    /// other, a word of the label `role`. Nothing waits for the send.
    pub fn trace(&self, span: traces::Span, chat: Option<i64>, project: &str, role: &'static str) {
        if let Some(traces) = self.0.as_ref().and_then(|sending| sending.traces.as_ref()) {
            traces.send(span, chat, &self.project(project), role);
        }
    }

    /// Whether a span given to [`Self::trace`] is sent anywhere.
    #[must_use]
    pub fn traces(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|sending| sending.traces.is_some())
    }

    /// The answer coxd's main loop gives to `ask`, recording how long the
    /// phone's request waited for it.
    ///
    /// # Errors
    ///
    /// When the main loop went without answering.
    pub async fn waited<T>(
        &self,
        ask: &'static str,
        answer: tokio::sync::oneshot::Receiver<T>,
    ) -> Result<T, tokio::sync::oneshot::error::RecvError> {
        let since = Instant::now();
        let answer = answer.await;
        self.seconds(Histogram::AskWait, since, &[ask]);
        answer
    }

    /// Records how late coxd's one thread comes back to a timer, for as
    /// long as coxd runs.
    pub async fn watch_lag(self) {
        const EVERY: Duration = Duration::from_millis(100);
        loop {
            let due = Instant::now() + EVERY;
            tokio::time::sleep(EVERY).await;
            let late = Instant::now().saturating_duration_since(due);
            self.record(Histogram::LoopLag, late.as_secs_f64(), &[]);
        }
    }

    /// Records what a phone's page measured, as `body` reports it, from a
    /// phone of the kind `client`. A report is `{"m": [[name, value,
    /// label], ...]}`: the name the page says a histogram by (see
    /// [`Histogram::reported`]), its value, and the value of the label
    /// the histogram has beside `client`, or `""` for one that has none.
    /// A measurement of a name the table does not list is left out, as
    /// are those after the first [`MOST_REPORTED`].
    pub fn report(&self, body: &[u8], client: &str) {
        #[derive(serde::Deserialize)]
        struct Report {
            m: Vec<(String, f64, String)>,
        }
        if !self.on() {
            return;
        }
        let Ok(report) = serde_json::from_slice::<Report>(body) else {
            return;
        };
        for (name, value, label) in report.m.into_iter().take(MOST_REPORTED) {
            if let Some(histogram) = Histogram::reported(&name) {
                self.record(histogram, value, &[client, &label]);
            }
        }
    }

    /// Sends what is left and stops the threads that send. It waits for
    /// the sends, so it is not for a thread that others wait on.
    pub fn stop(&self) {
        let Some(sending) = &self.0 else {
            return;
        };
        if let Err(error) = sending.provider.shutdown() {
            let name = sending.service.name();
            tracing::warn!("{name}'s last telemetry was not sent: {error}");
        }
        if let Some(traces) = &sending.traces {
            traces.stop();
        }
    }
}

/// What of the telemetry a send carries, as the counter of the sends
/// tells it.
const OF_METRICS: &str = "metrics";
const OF_LOGS: &str = "logs";
const OF_TRACES: &str = "traces";

/// Sends an exporter's requests with ureq, waiting on the thread that
/// asks, which is the exporter's own: the periodic reader's, or the one
/// that sends the log records, or the spans, in batches. It says in the log when the
/// endpoint stops taking them, and when it takes them again, once each.
#[derive(Debug)]
struct Ureq {
    agent: ureq::Agent,
    /// What it sends: [`OF_METRICS`], [`OF_LOGS`] or [`OF_TRACES`].
    signal: &'static str,
    failing: AtomicBool,
    /// The counter of the sends of the process that sends.
    sends: Counter,
    /// Where how each send went is counted: this is the reader's thread,
    /// in the middle of a send.
    counted: &'static aside::Aside,
}

impl Ureq {
    fn new(signal: &'static str) -> Self {
        Self::counted_in(signal, &aside::ASIDE)
    }

    /// [`Self::new`] for the window's process, whose sends are counted as
    /// its own.
    fn of_window(signal: &'static str) -> Self {
        Self {
            sends: Counter::WindowTelemetrySends,
            ..Self::new(signal)
        }
    }

    fn counted_in(signal: &'static str, counted: &'static aside::Aside) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(SEND_WITHIN))
            .build()
            .into();
        Self {
            agent,
            signal,
            failing: AtomicBool::new(false),
            sends: Counter::TelemetrySends,
            counted,
        }
    }

    fn send(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
        let (parts, body) = request.into_parts();
        let response = self.agent.run(Request::from_parts(parts, body.to_vec()))?;
        let (parts, mut body) = response.into_parts();
        let bytes = body.read_to_vec()?;
        Ok(Response::from_parts(parts, Bytes::from(bytes)))
    }
}

#[async_trait::async_trait]
impl HttpClient for Ureq {
    async fn send_bytes(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
        let endpoint = request.uri().to_string();
        let sent = self.send(request);
        let refused = match &sent {
            Ok(response) if response.status().is_success() => None,
            Ok(response) => Some(format!("it answered {}", response.status())),
            Err(error) => Some(error.to_string()),
        };
        let result = match &sent {
            Ok(_) if refused.is_none() => "ok",
            Ok(_) => "refused",
            Err(_) => "failed",
        };
        self.counted.count(self.sends, &[self.signal, result]);
        let failed = self.failing.swap(refused.is_some(), Ordering::Relaxed);
        // Said on the exporter's thread, where the SDK suppresses the
        // telemetry, so this goes to the run's file and never into what
        // is sent: a send that fails makes no record to send.
        match refused {
            Some(why) if !failed => {
                tracing::warn!("Cox's telemetry is not taken at {endpoint}: {why}");
            }
            None if failed => tracing::info!("Cox's telemetry is taken at {endpoint} again"),
            _ => {}
        }
        sent
    }
}

/// An OTLP endpoint of a test's own, which keeps what is sent to it: for
/// coxd's tests, and the window's, which read what it measured there.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the window's tests use a part of what coxd's do")
)]
pub mod testing {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, Sender as Keeps, channel};
    use std::sync::{Mutex, PoisonError};

    use opentelemetry_http::{Bytes, HttpClient, HttpError, Request, Response};

    use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::{KeyValue, any_value};
    use opentelemetry_proto::tonic::metrics::v1::metric::Data;
    use opentelemetry_proto::tonic::metrics::v1::{
        AggregationTemporality, NumberDataPoint, number_data_point,
    };
    use opentelemetry_proto::tonic::trace::v1::Span;
    use prost::Message as _;
    use serde_json::json;

    use super::{Sender, Service, Telemetry, Ureq};

    /// What a series holds as it was sent, by the kind of its instrument.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Held {
        /// A histogram, of this many measurements.
        Measurements(u64),
        /// A counter that only goes up and tells its total since coxd
        /// started, which is this.
        Total(f64),
        /// A gauge, last set to this.
        Now(f64),
    }

    /// What one series of an instrument holds as it was sent: its name
    /// and unit, its labels, and what it holds.
    #[derive(Debug, PartialEq)]
    pub struct Series {
        pub name: String,
        pub unit: String,
        pub labels: BTreeMap<String, String>,
        pub held: Held,
    }

    impl Series {
        /// How many measurements it counts, for a histogram's.
        ///
        /// # Panics
        ///
        /// When it is no histogram's.
        #[must_use]
        pub fn count(&self) -> u64 {
            match self.held {
                Held::Measurements(count) => count,
                Held::Total(_) | Held::Now(_) => panic!("{} is no histogram", self.name),
            }
        }
    }

    /// The endpoint: what was posted to it, as the path and the body of
    /// each request.
    pub struct Collector {
        /// The port it listens on, when it does.
        port: Option<u16>,
        keeps: Keeps<(String, Vec<u8>)>,
        posted: Receiver<(String, Vec<u8>)>,
        /// What came for another signal than the one that was read.
        aside: RefCell<Vec<(String, Vec<u8>)>>,
    }

    /// What sends a telemetry's requests to a [`Collector`] that listens
    /// on no port, in the place of [`Ureq`].
    #[derive(Debug)]
    struct Handed(Keeps<(String, Vec<u8>)>);

    #[async_trait::async_trait]
    impl HttpClient for Handed {
        async fn send_bytes(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
            let path = request.uri().path().to_owned();
            self.0.send((path, request.into_body().to_vec()))?;
            Ok(Response::new(Bytes::new()))
        }
    }

    /// An endpoint that does not answer until what `until` hears from is
    /// dropped.
    #[derive(Debug)]
    struct Stuck {
        until: Mutex<Receiver<()>>,
        then: Handed,
        suppressed: Keeps<bool>,
    }

    #[async_trait::async_trait]
    impl HttpClient for Stuck {
        async fn send_bytes(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
            let _ = self
                .suppressed
                .send(opentelemetry::Context::is_current_telemetry_suppressed());
            let _ = self
                .until
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
            self.then.send_bytes(request).await
        }
    }

    impl Collector {
        /// Keeps what a telemetry of its own hands it, with no port, so
        /// that a test runs where none can be listened on.
        #[must_use]
        pub fn start() -> Self {
            let (keeps, posted) = channel();
            Self {
                port: None,
                keeps,
                posted,
                aside: RefCell::default(),
            }
        }

        /// Listens on a port of its own, on a thread that ends with the
        /// test: what its telemetry sends goes over HTTP, as coxd's does.
        pub(crate) fn listening() -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let (to, posted) = channel();
            let keeps = to.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut head = String::new();
                    let mut length = 0;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        if let Some((name, value)) = line.split_once(':')
                            && name.eq_ignore_ascii_case("content-length")
                        {
                            length = value.trim().parse().unwrap();
                        }
                        head.push_str(&line);
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
                    // Kept before it is answered: the sender goes on as soon
                    // as it has the answer, and reads what was kept.
                    if to.send((path, body)).is_err() {
                        break;
                    }
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            });
            Self {
                port: Some(port),
                keeps,
                posted,
                aside: RefCell::default(),
            }
        }

        /// A telemetry that sends here, set up as `settings.json` would
        /// have it.
        pub(crate) fn telemetry(&self) -> Telemetry {
            self.telemetry_with(json!({}))
        }

        /// A telemetry that sends here, set up as a `settings.json` would
        /// have it that says `more` beside the endpoint.
        pub(crate) fn telemetry_with(&self, more: serde_json::Value) -> Telemetry {
            self.telemetry_of(Service::Coxd, more)
        }

        /// A telemetry of the window's process that sends here.
        #[must_use]
        pub fn window(&self) -> Telemetry {
            self.telemetry_of(Service::Window, json!({}))
        }

        fn telemetry_of(&self, service: Service, mut more: serde_json::Value) -> Telemetry {
            let sender = Self::sender;
            let Some(port) = self.port else {
                more["endpoint"] = json!("http://collector.invalid/");
                let handed = |_| Handed(self.keeps.clone());
                return Telemetry::set_up(Some(&more), sender, handed, service);
            };
            more["endpoint"] = json!(format!("http://127.0.0.1:{port}/"));
            Telemetry::set_up(Some(&more), sender, Ureq::new, service)
        }

        /// The Cox that a test's telemetry sends as.
        pub(super) fn sender() -> Sender {
            Sender {
                host: Some("a-mac.local".to_owned()),
                install: "an-install".to_owned(),
            }
        }

        /// A client that hands what it is given to send to this, which
        /// listens on no port.
        pub(crate) fn client(&self) -> impl HttpClient + 'static {
            Handed(self.keeps.clone())
        }

        /// A client that does not answer until what is answered second
        /// is dropped, then hands what it is given to send to this. What
        /// is answered third tells, for each request, whether the
        /// telemetry was suppressed where the client was asked.
        pub(crate) fn stuck(&self) -> (impl HttpClient + 'static, Keeps<()>, Receiver<bool>) {
            let (answers, until) = channel();
            let (suppressed, was_suppressed) = channel();
            let stuck = Stuck {
                until: Mutex::new(until),
                then: Handed(self.keeps.clone()),
                suppressed,
            };
            (stuck, answers, was_suppressed)
        }

        /// The path and the body of each request that came and was not
        /// read yet.
        pub(crate) fn posted(&self) -> Vec<(String, Vec<u8>)> {
            let mut posted = self.aside.take();
            posted.extend(self.posted.try_iter());
            posted
        }

        /// How many requests came that were not read yet.
        pub(crate) fn requests(&self) -> usize {
            self.posted().len()
        }

        /// The body of each request that came at `path` and was not read
        /// yet. What came elsewhere stays to be read.
        fn posted_at(&self, path: &str) -> Vec<Vec<u8>> {
            let (at, elsewhere) = self
                .posted()
                .into_iter()
                .partition::<Vec<_>, _>(|(posted, _)| posted == path);
            *self.aside.borrow_mut() = elsewhere;
            at.into_iter().map(|(_, body)| body).collect()
        }

        /// The spans `telemetry` sent here by the time it stopped, which
        /// stops it, in the order they started.
        pub(crate) fn spans_by(&self, telemetry: &Telemetry) -> Vec<Spanned> {
            telemetry.stop();
            let mut spans = Vec::new();
            for body in self.posted_at("/v1/traces") {
                let request = ExportTraceServiceRequest::decode(body.as_slice()).unwrap();
                for resource in request.resource_spans {
                    let sender = texts(resource.resource.unwrap_or_default().attributes);
                    let sent = resource
                        .scope_spans
                        .into_iter()
                        .flat_map(|scope| scope.spans);
                    spans.extend(sent.map(|span| Spanned::of(span, sender.clone())));
                }
            }
            spans.sort_by_key(|span| (span.from, std::cmp::Reverse(span.to)));
            spans
        }

        /// The series `telemetry` sent here by the time it stopped, which
        /// stops it.
        #[must_use]
        pub fn sent_by(&self, telemetry: &Telemetry) -> Vec<Series> {
            self.sent_with_sender_by(telemetry).1
        }

        /// What `telemetry` said of the coxd that sends, and the series it
        /// sent here by the time it stopped, which stops it.
        pub(crate) fn sent_with_sender_by(
            &self,
            telemetry: &Telemetry,
        ) -> (BTreeMap<String, String>, Vec<Series>) {
            telemetry.stop();
            let mut sender = BTreeMap::new();
            let mut series = Vec::new();
            for body in self.posted_at("/v1/metrics") {
                let request = ExportMetricsServiceRequest::decode(body.as_slice()).unwrap();
                for resource in request.resource_metrics {
                    sender.extend(texts(resource.resource.unwrap_or_default().attributes));
                    let metrics = resource
                        .scope_metrics
                        .into_iter()
                        .flat_map(|scope| scope.metrics);
                    for metric in metrics {
                        let points: Vec<(Vec<KeyValue>, Held)> = match metric.data {
                            Some(Data::Histogram(histogram)) => histogram
                                .data_points
                                .into_iter()
                                .map(|point| (point.attributes, Held::Measurements(point.count)))
                                .collect(),
                            Some(Data::Sum(sum)) => {
                                assert!(sum.is_monotonic, "{} goes down", metric.name);
                                assert_eq!(
                                    sum.aggregation_temporality,
                                    AggregationTemporality::Cumulative as i32,
                                    "{}",
                                    metric.name
                                );
                                let total = |point: NumberDataPoint| {
                                    (point.attributes, Held::Total(number(point.value)))
                                };
                                sum.data_points.into_iter().map(total).collect()
                            }
                            Some(Data::Gauge(gauge)) => gauge
                                .data_points
                                .into_iter()
                                .map(|point| (point.attributes, Held::Now(number(point.value))))
                                .collect(),
                            other => panic!("{} is {other:?}", metric.name),
                        };
                        for (labels, held) in points {
                            series.push(Series {
                                name: metric.name.clone(),
                                unit: metric.unit.clone(),
                                labels: texts(labels),
                                held,
                            });
                        }
                    }
                }
            }
            (sender, series)
        }
    }

    /// A span as it arrived.
    #[derive(Clone, Debug)]
    pub(crate) struct Spanned {
        pub(crate) sender: BTreeMap<String, String>,
        pub(crate) trace: Vec<u8>,
        pub(crate) id: Vec<u8>,
        /// The span it is under, or nothing for the first of its trace.
        pub(crate) under: Vec<u8>,
        pub(crate) name: String,
        /// When it started and ended, in nanoseconds.
        pub(crate) from: u64,
        pub(crate) to: u64,
        pub(crate) failed: bool,
        /// What it carries, each as text.
        pub(crate) carries: BTreeMap<String, String>,
        /// The spans of other traces it names, each by its trace and
        /// its own id.
        pub(crate) after: Vec<(Vec<u8>, Vec<u8>)>,
    }

    impl Spanned {
        fn of(span: Span, sender: BTreeMap<String, String>) -> Self {
            let carries = span.attributes.into_iter().map(|one| {
                let value = match one.value.and_then(|value| value.value) {
                    Some(any_value::Value::StringValue(text)) => text,
                    Some(any_value::Value::IntValue(number)) => number.to_string(),
                    Some(any_value::Value::BoolValue(whether)) => whether.to_string(),
                    Some(any_value::Value::DoubleValue(number)) => number.to_string(),
                    other => panic!("{} is {other:?}", one.key),
                };
                (one.key, value)
            });
            Self {
                sender,
                trace: span.trace_id,
                id: span.span_id,
                under: span.parent_span_id,
                name: span.name,
                from: span.start_time_unix_nano,
                to: span.end_time_unix_nano,
                failed: span.status.is_some_and(|status| status.code == 2),
                carries: carries.collect(),
                after: span
                    .links
                    .into_iter()
                    .map(|link| (link.trace_id, link.span_id))
                    .collect(),
            }
        }

        /// What it carries as `key`.
        pub(crate) fn told(&self, key: &str) -> Option<&str> {
            self.carries.get(key).map(String::as_str)
        }
    }

    /// The attributes `said`, which are all text, by their keys.
    fn texts(said: Vec<KeyValue>) -> BTreeMap<String, String> {
        said.into_iter()
            .map(|label| match label.value.and_then(|value| value.value) {
                Some(any_value::Value::StringValue(value)) => (label.key, value),
                other => panic!("{} is {other:?}", label.key),
            })
            .collect()
    }

    /// The number a point of a counter or a gauge holds.
    fn number(value: Option<number_data_point::Value>) -> f64 {
        match value {
            Some(number_data_point::Value::AsDouble(value)) => value,
            other => panic!("a point holds {other:?}"),
        }
    }

    /// The labels of a series, as a test writes them.
    #[must_use]
    pub fn labels(labels: &[(&str, &str)]) -> BTreeMap<String, String> {
        labels
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::testing::{Collector, Held, Series, labels};
    use super::*;

    #[test]
    fn sends_what_is_recorded_to_the_endpoint_the_settings_name() {
        let collector = Collector::listening();
        let telemetry = collector.telemetry();
        assert!(telemetry.on());

        telemetry.record(Histogram::HttpDuration, 0.02, &["/media/*", "200"]);
        telemetry.record(Histogram::HttpDuration, 0.03, &["/media/*", "200"]);
        telemetry.record(Histogram::HttpDuration, 0.5, &["/nowhere", "418"]);
        telemetry.record(Histogram::SettleDuration, f64::NAN, &[]);

        let mut sent = collector.sent_by(&telemetry);
        sent.sort_by_key(Series::count);
        assert_eq!(
            sent,
            [
                Series {
                    name: "cox.phone.http.duration".to_owned(),
                    unit: "s".to_owned(),
                    labels: labels(&[("route", "other"), ("status", "other")]),
                    held: Held::Measurements(1),
                },
                Series {
                    name: "cox.phone.http.duration".to_owned(),
                    unit: "s".to_owned(),
                    labels: labels(&[("route", "/media/*"), ("status", "200")]),
                    held: Held::Measurements(2),
                },
            ]
        );
    }

    #[test]
    fn takes_of_a_pages_report_what_the_table_lists() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let report = json!({"m": [
            ["cold", 0.8, "drawn"],
            ["cold", 0.9, "made-up"],
            ["draw", 0.01, "chat"],
            ["lag", 0.004, ""],
            ["cox.daemon.settle.duration", 1.0, ""],
            ["nothing", 1.0, ""],
            ["draw", -1.0, "chat"],
            ["draw", 1e300, "chat"],
        ]});

        telemetry.report(report.to_string().as_bytes(), "ios");
        telemetry.report(br#"{"m": [["draw"]]}"#, "ios");
        telemetry.report(b"not json", "ios");

        let mut sent: Vec<_> = collector
            .sent_by(&telemetry)
            .into_iter()
            .map(|series| (series.count(), series))
            .map(|(count, series)| (series.name, series.labels, count))
            .collect();
        sent.sort();
        assert_eq!(
            sent,
            [
                (
                    "cox.phone.page.cold_start".to_owned(),
                    labels(&[("client", "ios"), ("phase", "drawn")]),
                    1
                ),
                (
                    "cox.phone.page.cold_start".to_owned(),
                    labels(&[("client", "ios"), ("phase", "other")]),
                    1
                ),
                (
                    "cox.phone.page.draw.duration".to_owned(),
                    labels(&[("client", "ios"), ("view", "chat")]),
                    1
                ),
                (
                    "cox.phone.page.lag".to_owned(),
                    labels(&[("client", "ios")]),
                    1
                ),
            ]
        );
    }

    #[test]
    fn reads_no_more_of_a_report_than_a_page_would_send() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let many: Vec<_> = (0..MOST_REPORTED + 100)
            .map(|_| json!(["draw", 0.01, "home"]))
            .collect();

        telemetry.report(json!({ "m": many }).to_string().as_bytes(), "android");

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].count(), MOST_REPORTED as u64);
    }

    #[test]
    fn sends_nothing_unless_the_settings_name_an_endpoint() {
        let collector = Collector::start();
        for setting in [None, Some(json!({})), Some(json!({"endpoint": null}))] {
            let telemetry = Telemetry::set_up(
                setting.as_ref(),
                || panic!("a coxd that sends nothing has no need to say which it is"),
                Ureq::new,
                Service::Coxd,
            );
            assert!(!telemetry.on(), "{setting:?}");
            telemetry.record(Histogram::SettleDuration, 0.01, &[]);
            telemetry.count(Counter::Starts, &[]);
            telemetry.set(Gauge::Projects, 2.0, &[]);
            telemetry.know_projects(["cox"].into_iter());
            telemetry.report(br#"{"m": [["draw", 0.01, "home"]]}"#, "ios");
            telemetry.stop();
        }
        assert_eq!(collector.requests(), 0);
    }

    #[test]
    fn reads_the_endpoint_from_the_settings() {
        let endpoint = |setting: Value| {
            Setting::read(Some(&setting)).map(|setting| setting.map(|setting| setting.endpoint))
        };
        assert_eq!(Setting::read(None), Ok(None));
        assert_eq!(
            endpoint(json!({"endpoint": "http://127.0.0.1:4318/"})),
            Ok(Some("http://127.0.0.1:4318".to_owned()))
        );
        assert_eq!(
            endpoint(json!({"endpoint": "https://otlp.example"})),
            Ok(Some("https://otlp.example".to_owned()))
        );
        assert!(endpoint(json!({"endpoint": "127.0.0.1:4318"})).is_err());
        assert!(endpoint(json!({"endpoint": 4318})).is_err());
        assert!(endpoint(json!(true)).is_err());
    }

    #[test]
    fn sends_as_often_as_the_settings_say_unless_the_environment_says() {
        let read = |interval: Value| {
            Setting::read(Some(
                &json!({"endpoint": "http://127.0.0.1:4318", "interval": interval}),
            ))
        };
        let every = |interval: Value, environment: Option<&str>| {
            read(interval).unwrap().unwrap().every(environment)
        };
        assert_eq!(every(json!(30), None), Some(Duration::from_secs(30)));
        assert_eq!(
            every(json!(30), Some("5000")),
            None,
            "OTEL_METRIC_EXPORT_INTERVAL goes ahead of the setting"
        );
        assert_eq!(every(Value::Null, None), None);
        for wrong in [json!(0), json!(-5), json!("30s"), json!(1.5)] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn tells_projects_by_name_unless_the_settings_say_not_to() {
        let projects = |more: Value| {
            let mut setting = more;
            setting["endpoint"] = json!("http://127.0.0.1:4318");
            Setting::read(Some(&setting)).map(|setting| setting.map(|setting| setting.projects))
        };
        assert_eq!(projects(json!({})), Ok(Some(true)));
        assert_eq!(projects(json!({"projects": true})), Ok(Some(true)));
        assert_eq!(projects(json!({"projects": false})), Ok(Some(false)));
        assert!(projects(json!({"projects": "no"})).is_err());
    }

    #[test]
    fn sends_the_logs_and_the_chats_numbers_unless_the_settings_say_not_to() {
        let read = |more: Value| {
            let mut setting = more;
            setting["endpoint"] = json!("http://127.0.0.1:4318");
            Setting::read(Some(&setting))
                .map(|setting| setting.map(|setting| (setting.logs, setting.chats)))
        };
        assert_eq!(read(json!({})), Ok(Some((true, true))));
        assert_eq!(read(json!({"logs": false})), Ok(Some((false, true))));
        assert_eq!(read(json!({"chats": false})), Ok(Some((true, false))));
        assert!(read(json!({"logs": "no"})).is_err());
        assert!(read(json!({"chats": 0})).is_err());
    }

    #[test]
    fn sends_the_traces_unless_the_settings_say_not_to() {
        let traces = |more: Value| {
            let mut setting = more;
            setting["endpoint"] = json!("http://127.0.0.1:4318");
            Setting::read(Some(&setting)).map(|setting| setting.map(|setting| setting.traces))
        };
        assert_eq!(traces(json!({})), Ok(Some(true)));
        assert_eq!(traces(json!({"traces": false})), Ok(Some(false)));
        assert!(traces(json!({"traces": "no"})).is_err());
    }

    #[test]
    fn sends_each_kind_of_instrument_as_what_it_is() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();

        telemetry.count(Counter::Starts, &[]);
        telemetry.count(Counter::Starts, &[]);
        telemetry.add(Counter::Starts, 3.0, &[]);
        telemetry.add(Counter::Starts, -1.0, &[]);
        telemetry.set(Gauge::Projects, 7.0, &[]);
        telemetry.set(Gauge::Projects, 4.0, &[]);
        telemetry.set(Gauge::Projects, f64::NAN, &[]);
        telemetry.record(Histogram::RunDuration, 3.0 * 3600.0, &[]);

        let mut sent = collector.sent_by(&telemetry);
        sent.sort_by(|one, other| one.name.cmp(&other.name));
        assert_eq!(
            sent,
            [
                Series {
                    name: "cox.daemon.projects".to_owned(),
                    unit: "{project}".to_owned(),
                    labels: labels(&[]),
                    held: Held::Now(4.0),
                },
                Series {
                    name: "cox.daemon.run.duration".to_owned(),
                    unit: "s".to_owned(),
                    labels: labels(&[]),
                    held: Held::Measurements(1),
                },
                Series {
                    name: "cox.daemon.starts".to_owned(),
                    unit: "{start}".to_owned(),
                    labels: labels(&[]),
                    held: Held::Total(5.0),
                },
            ]
        );
    }

    /// The projects the series of the closed chats read were told as,
    /// with how many chats each counts.
    fn read_by_project(sent: Vec<Series>) -> Vec<(String, u64)> {
        let mut read: Vec<_> = sent
            .into_iter()
            .map(|series| (series.labels["project"].clone(), series.count()))
            .collect();
        read.sort();
        read
    }

    #[test]
    fn tells_a_project_by_its_name_only_once_coxd_knows_it() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let read = |project| telemetry.record(Histogram::ChatReadDuration, 0.01, &[project]);

        read("cox");
        telemetry.know_projects(["cox", "untitled-1"].into_iter());
        read("cox");
        read("untitled-1");
        read("a chat's title, or anything typed");
        telemetry.know_projects(["cox"].into_iter());
        read("untitled-1");

        assert_eq!(
            read_by_project(collector.sent_by(&telemetry)),
            [
                ("cox".to_owned(), 1),
                ("other".to_owned(), 3),
                ("untitled-1".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn tells_every_project_as_other_when_the_settings_turn_the_names_off() {
        let collector = Collector::start();
        let telemetry = collector.telemetry_with(json!({"projects": false}));

        telemetry.know_projects(["cox"].into_iter());
        telemetry.record(Histogram::ChatReadDuration, 0.01, &["cox"]);

        assert_eq!(
            read_by_project(collector.sent_by(&telemetry)),
            [("other".to_owned(), 1)]
        );
    }

    #[test]
    fn says_which_coxd_sends_by_its_machine_and_its_install() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        telemetry.count(Counter::Starts, &[]);

        let (sender, _) = collector.sent_with_sender_by(&telemetry);

        assert_eq!(sender["service.name"], "coxd");
        assert_eq!(sender["host.name"], "a-mac.local");
        assert_eq!(sender["service.instance.id"], "an-install");
    }

    #[test]
    fn counts_a_send_that_no_endpoint_takes() {
        let counted: &'static aside::Aside = Box::leak(Box::default());
        let client = Ureq::counted_in(OF_METRICS, counted);
        let request = Request::post("http://127.0.0.1:1/v1/metrics")
            .body(Bytes::new())
            .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();

        assert!(runtime.block_on(client.send_bytes(request)).is_err());

        let collector = Collector::start();
        let telemetry = collector.telemetry();
        telemetry.take_in(counted);
        assert_eq!(
            collector.sent_by(&telemetry),
            [Series {
                name: "cox.daemon.telemetry.sends".to_owned(),
                unit: "{send}".to_owned(),
                labels: labels(&[("signal", "metrics"), ("result", "failed")]),
                held: Held::Total(1.0),
            }]
        );
    }

    #[test]
    fn a_process_sends_only_the_instruments_it_records_as_a_service_of_its_own_name() {
        let collector = Collector::start();
        let window = collector.window();
        window.lasted(Histogram::WindowBusy, Duration::from_millis(300), &[]);
        window.now(Gauge::WindowHungAt, &[]);
        window.count(Counter::Starts, &[]);
        window.set(Gauge::Projects, 2.0, &[]);
        window.record(Histogram::LoopLag, 0.01, &[]);
        assert!(!window.traces());

        let (sender, sent) = collector.sent_with_sender_by(&window);
        assert_eq!(sender["service.name"], "cox-window");
        assert_eq!(sender["service.instance.id"], "an-install");
        let mut names: Vec<_> = sent.iter().map(|series| series.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["cox.window.busy.duration", "cox.window.hung_at"]);

        let collector = Collector::start();
        let coxd = collector.telemetry();
        coxd.lasted(Histogram::WindowBusy, Duration::from_millis(300), &[]);
        coxd.now(Gauge::WindowHungAt, &[]);
        coxd.count(Counter::Starts, &[]);
        let sent = collector.sent_by(&coxd);
        let names: Vec<_> = sent.iter().map(|series| series.name.as_str()).collect();
        assert_eq!(names, ["cox.daemon.starts"]);
    }

    #[test]
    fn counts_a_send_of_the_window_as_the_windows() {
        let counted: &'static aside::Aside = Box::leak(Box::default());
        let client = Ureq {
            sends: Ureq::of_window(OF_LOGS).sends,
            ..Ureq::counted_in(OF_LOGS, counted)
        };
        let request = Request::post("http://127.0.0.1:1/v1/logs")
            .body(Bytes::new())
            .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();

        assert!(runtime.block_on(client.send_bytes(request)).is_err());

        let collector = Collector::start();
        let window = collector.window();
        window.take_in(counted);
        assert_eq!(
            collector.sent_by(&window),
            [Series {
                name: "cox.window.telemetry.sends".to_owned(),
                unit: "{send}".to_owned(),
                labels: labels(&[("signal", "logs"), ("result", "failed")]),
                held: Held::Total(1.0),
            }]
        );
    }

    #[test]
    fn this_machine_says_a_name() {
        assert!(host().is_some_and(|name| !name.contains('\0')));
    }
}
