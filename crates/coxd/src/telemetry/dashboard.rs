//! The Grafana dashboards, the files of `telemetry/grafana/dashboards`,
//! made from the table of [`instruments`](super::instruments): a panel
//! asks only for an instrument the table has, in a way its kind can be
//! asked, by labels and values that instrument has, under the name
//! Prometheus keeps it by.
//!
//! Each file in the repository is what [`dashboards`] makes of it, and a
//! test fails when the two differ. To write the files again after a
//! change here or in the table:
//!
//! ```sh
//! COX_WRITE_DASHBOARD=1 cargo test -p coxd telemetry::dashboard
//! ```
//!
//! One row is not of the instruments: the warnings and the errors
//! themselves, which [`logs`](super::logs) sends, read from Loki
//! ([`Shape::Said`]). A Grafana with no Loki shows that row's panels as
//! having no data source, and the rest as it is. Another is of the
//! traces [`traces`](super::traces) sends, read from Tempo
//! ([`Shape::Traced`]), likewise.
//!
//! # A quantile, over time or over the whole range
//!
//! A quantile over time is of the measurements each point's window of
//! a rate holds, four minutes of them at the least. Where the window
//! holds none there is no quantile, so what is recorded seldom draws
//! "No data", or a dot for each time it happened. [`seldom`] says of
//! each histogram which it is:
//!
//! - Recorded again within those minutes for as long as what it
//!   measures goes on, as each pass of coxd's loop, each draw and each
//!   tool call of a turn: its quantiles are lines over time
//!   ([`Shape::Lines`]).
//! - Recorded once for something the human or Cox starts now and then,
//!   as a turn, a subagent, CI's run or a cold start of the page, or on
//!   a timer longer than the window, as the measure of the disk every
//!   half hour: its quantiles are bars over the whole of the time the
//!   dashboard shows ([`Shape::Bars`]), and how often it happened is a
//!   total beside them.
//!
//! A test holds every panel of a quantile to it. A sum or a count in
//! each second is zero where nothing was recorded, and draws either
//! way.
//!
//! # A total over a window
//!
//! A panel that tells how often something happened over a window, or
//! how much of it there was, does not ask `increase()`. `increase()`
//! takes the samples in the window and extrapolates what they rose by to
//! the window's edges, so three turns read as 3.10, then 3.12 as the
//! window moves, and a series that began in the window reads as more
//! than it holds. A total reads the counter `X` at steps of [`STEP`], in
//! a subquery, and adds up what it rose by from each step to the next
//! (see [`total`]):
//!
//! ```text
//! sum_over_time(((X - last_over_time(X[7d] offset 1m)) >= 0 or X * 1)[$__range:1m])
//! ```
//!
//! At each step, the counter is held against the last value it had at
//! or before the step before, from as far back as [`LOOK_BACK`]. Where
//! it is not below that, it rose by the difference. Where it is below,
//! coxd started again, and the counter counted all it holds since. Where
//! it had no value that far back, the series began, and it holds all it
//! counted. `or` takes `X` where the difference has nothing to say, and
//! `* 1` drops `X`'s name, which the difference has not, so that the two
//! make one series. The differences add up to what the counter rose by
//! from the last step at or before the window's start to the last step
//! at or before its end: a total of whole events is whole, and the
//! window's edges fall on whole minutes.
//!
//! The value before a step comes from as far back as a week, not from
//! Prometheus's five minutes of lookback, because coxd sends nothing
//! while the Mac sleeps or is away from the endpoint, and sends what it
//! counted since it started once it is back: held against nothing, the
//! counter would count all of it again. A week covers a night, a weekend
//! and a week away. In a subquery, the look-back slides from step to
//! step, so it holds a week of samples of each series, and does not read
//! them again at each step.
//!
//! The step is a fixed minute, not Grafana's `$__interval`: a step
//! longer than the five minutes of lookback would miss what a counter
//! held at its end. A shorter one reads the same total with more steps.
//!
//! What values alone cannot tell:
//!
//! - A counter back after more than [`LOOK_BACK`] with no value, as
//!   from a Mac away for longer, reads as one that began: it counts all
//!   coxd counted since it started.
//! - A coxd that starts again, whose counter's first value is not below
//!   the last value of the coxd before, reads as one that went on, and
//!   only the difference is counted. Prometheus's own detection of a
//!   reset reads values the same way. With
//!   `created-timestamp-zero-ingestion`, as `telemetry/compose.yaml` runs
//!   Prometheus, a counter is told as zero at the time coxd started, and
//!   a step falls between that and its first value, since coxd first
//!   sends what it counted a minute after it starts, unless
//!   `OTEL_METRIC_EXPORT_INTERVAL` says sooner.
//!
//! # How often something happened that happens once a run
//!
//! What coxd does once a run, as starting and stopping, counts 1 in
//! every run, so a total of its counter sees no rise from one run to the
//! next unless Prometheus is told a zero as each run starts, as with
//! `created-timestamp-zero-ingestion`. Such a thing is told on a gauge
//! of when it last happened instead, which each time holds a value it
//! did not hold before, and is counted by [`changes`]: the steps at which
//! the gauge holds another value than the last it held at or before the
//! step before, from as far back as [`LOOK_BACK`], or holds one with none
//! before it, and is not zero.
//!
//! ```text
//! sum_over_time((((X != bool last_over_time(X[7d] offset 1m)) or X * 0 + 1) * (X > bool 0))[$__range:1m])
//! ```
//!
//! The SDK tells a gauge's point with the time its process started, as it
//! does a counter's, and a Prometheus with the flag reads a zero there.
//! A time is never zero, so a zero is never something that happened, and
//! the step from it to the first time counts once. The gauge keeps one
//! series, or one for each value of its labels, not one for each run. Two
//! times within one step count once.
//!
//! [`cases`] are what a total reads in each of these, written as
//! `telemetry/totals.test.yml` for `promtool test rules`, which a test
//! keeps as what the module makes.

use serde_json::{Value, json};

use super::COXD;
use super::logs::WINDOW;

use super::instruments::{
    ADDRESS, ANSWERED, ANSWERS, ASK, ASKED, CAME, CHECK, CHECKS, CI, CI_TOLD, CLIENT, COLD_PHASE,
    Counter, ENDED, EVENT, FILE, GH, GH_RESULT, Gauge, HEARD, HELD_BACK, Histogram, Instrument,
    KEPT, LOGGED, Label, MACHINE, MACHINE_ASK, NOT_KEPT, ON, OPEN_PHASE, OPENED, OPENING,
    PROCESS_ENDED, PROGRAM, PROJECT, PULL, PUSHED, REACHED, RESOLVED_BY, RESULT, RESUMED, ROUTE,
    RUN_BY, SCHEDULED, SCOPE, SENT, SERVED, SIGNAL, SKETCH, SOURCE, STANDS, STATUS, STOPPED,
    Service, TOKEN, TOLD, TOOL, TRIGGER, Unit, VIEW, WAKE, WHERE, WOKEN_BY, WORK, WORKTREE,
};

/// Where the repository holds the dashboards.
const FOLDER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../telemetry/grafana/dashboards"
);

/// A dashboard: the file the repository holds it in, there, with what
/// the file holds, and what it shows.
struct Dashboard {
    file: &'static str,
    kept: &'static str,
    uid: &'static str,
    title: &'static str,
    rows: Vec<Row>,
}

/// The dashboard of the file `$file` of the repository's dashboards.
macro_rules! dashboard {
    ($file:literal, $uid:literal, $title:literal, $rows:expr) => {
        Dashboard {
            file: $file,
            kept: include_str!(concat!("../../../../telemetry/grafana/dashboards/", $file)),
            uid: $uid,
            title: $title,
            rows: $rows,
        }
    };
}

/// Every dashboard: what tells whether Cox is well and busy, what the
/// agents do, what Cox does by itself, how coxd itself does, how the
/// window on the Mac does, and the phone's page.
fn dashboards() -> Vec<Dashboard> {
    vec![
        dashboard!(
            "cox-overview.json",
            "cox-overview",
            "Cox: overview",
            overview()
        ),
        dashboard!("cox-agents.json", "cox-agents", "Cox: agents", agents()),
        dashboard!(
            "cox-automation.json",
            "cox-automation",
            "Cox: automation",
            automation()
        ),
        dashboard!("cox-coxd.json", "cox-coxd", "Cox: coxd", coxd()),
        dashboard!("cox-window.json", "cox-window", "Cox: window", window()),
        dashboard!(
            "cox-phone.json",
            "cox-phone",
            "Cox: the phone's page",
            phone()
        ),
    ]
}

/// Where the repository holds the cases of a total.
const TOTALS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../telemetry/totals.test.yml"
);

/// The cases of a total as the repository holds them.
const TOTALS_KEPT: &str = include_str!("../../../../telemetry/totals.test.yml");

/// The environment variable that has the test write the files.
const WRITE: &str = "COX_WRITE_DASHBOARD";

/// The data source `telemetry/grafana/datasource.yaml` sets up.
fn prometheus() -> Value {
    json!({"type": "prometheus", "uid": "prometheus"})
}

/// The step at which a total over a window reads a counter (see the
/// module's doc).
const STEP: &str = "1m";

/// How far before each step a total looks for the counter's last value
/// (see the module's doc).
const LOOK_BACK: &str = "7d";

/// What the counter `counter` rose by over `window`, a series for each of
/// its own, as the module's doc says.
fn total(counter: &str, window: &str) -> String {
    format!(
        "sum_over_time((({counter} - last_over_time({counter}[{LOOK_BACK}] offset {STEP})) >= 0 \
         or {counter} * 1)[{window}:{STEP}])"
    )
}

/// How many times the gauge `gauge`, which holds when something last
/// happened, came to hold another value than zero over `window`, a
/// series for each of its own, as the module's doc says.
fn changes(gauge: &str, window: &str) -> String {
    format!(
        "sum_over_time(((({gauge} != bool last_over_time({gauge}[{LOOK_BACK}] offset {STEP})) \
         or {gauge} * 0 + 1) * ({gauge} > bool 0))[{window}:{STEP}])"
    )
}

/// What a query tells of a histogram.
#[derive(Clone, Copy)]
enum Measure {
    /// The value this many of a hundred measurements stayed under.
    Quantile(u8),
    /// The sum of the measurements in each second: for a duration, the
    /// share of the time it took.
    Total,
    /// How many measurements there were in each second.
    Events,
    /// How many measurements there were over the window: for what
    /// happens too seldom to tell by the second, as a turn's end.
    Number,
}

/// What a query tells of a counter.
#[derive(Clone, Copy)]
enum Counted {
    /// How much it went up in each second.
    Rate,
    /// How much it went up over the window: over the whole of the time
    /// the dashboard shows, in a panel of bars.
    Sum,
    /// How much it would go up in an hour at the pace of the window: for
    /// what a second holds too little of to read, as dollars.
    Hourly,
}

/// What a query asks, which sets how Prometheus is asked: an instrument
/// with what to tell of it, which only its kind has.
#[derive(Clone, Copy)]
enum Asked {
    Histogram(Histogram, Measure),
    Counter(Counter, Counted),
    /// The value the gauge holds.
    Gauge(Gauge),
    /// How many times the gauge, which holds when something last
    /// happened, came to hold another value.
    Changes(Gauge),
}

/// The label Prometheus keeps the name of the sender's data folder as,
/// which the OTLP resource says as `service.instance.id`.
const INSTANCE: &str = "instance";

/// The label Prometheus keeps the name of the process that sends as,
/// which the OTLP resource says as `service.name`.
const JOB: &str = "job";

/// The label Prometheus's `target_info` keeps the sender's machine as,
/// which the OTLP resource says as `host.name`.
const HOST: &str = "host_name";

/// A query of one instrument.
struct Query {
    asked: Asked,
    /// The labels it tells a line for each value of.
    by: Vec<&'static Label>,
    /// The one value of a label it is of.
    only: Option<(&'static Label, &'static str)>,
    /// The one value of a label it leaves out.
    except: Option<(&'static Label, &'static str)>,
    /// What its line is called, when no label names it.
    named: Option<&'static str>,
}

impl Query {
    /// A query of `histogram`, with a line for each value of `by`.
    fn of(histogram: Histogram, measure: Measure, by: &[&'static Label]) -> Self {
        Self::asking(Asked::Histogram(histogram, measure), by)
    }

    /// A query of how much `counter` went up, with a line for each value
    /// of `by`.
    fn counted(counter: Counter, tells: Counted, by: &[&'static Label]) -> Self {
        Self::asking(Asked::Counter(counter, tells), by)
    }

    /// A query of how many times `gauge`, which holds when something last
    /// happened, came to hold another value, with a line for each value
    /// of `by`.
    fn changed(gauge: Gauge, by: &[&'static Label]) -> Self {
        Self::asking(Asked::Changes(gauge), by)
    }

    /// A query of what `gauge` holds, with a line for each value of `by`.
    fn held(gauge: Gauge, by: &[&'static Label]) -> Self {
        Self::asking(Asked::Gauge(gauge), by)
    }

    fn asking(asked: Asked, by: &[&'static Label]) -> Self {
        let query = Self {
            asked,
            by: by.to_vec(),
            only: None,
            except: None,
            named: None,
        };
        let spec = query.instrument().spec();
        for label in by {
            assert!(
                spec.labels.contains(label),
                "{} has no label {}",
                spec.name,
                label.key
            );
        }
        query
    }

    /// The instrument it is of.
    fn instrument(&self) -> Instrument {
        match self.asked {
            Asked::Histogram(histogram, _) => histogram.into(),
            Asked::Counter(counter, _) => counter.into(),
            Asked::Gauge(gauge) | Asked::Changes(gauge) => gauge.into(),
        }
    }

    /// The query of the measurements whose `label` is `value` alone.
    fn only(mut self, label: &'static Label, value: &'static str) -> Self {
        let spec = self.instrument().spec();
        assert!(
            spec.labels.contains(&label) && label.listed().contains(&value),
            "{} has no {}={value}",
            spec.name,
            label.key
        );
        self.only = Some((label, value));
        self
    }

    /// The query of the measurements whose `label` is anything but
    /// `value`.
    fn except(mut self, label: &'static Label, value: &'static str) -> Self {
        let spec = self.instrument().spec();
        assert!(
            spec.labels.contains(&label) && label.listed().contains(&value),
            "{} has no {}={value}",
            spec.name,
            label.key
        );
        self.except = Some((label, value));
        self
    }

    /// How many bars it can answer: one for each value the table lists
    /// of each label it is told by, or none known when one of them is the
    /// project, whose names only coxd knows.
    fn bars(&self) -> Option<usize> {
        self.by
            .iter()
            .map(|label| {
                let listed = label.listed().len();
                match (self.only, self.except) {
                    _ if listed == 0 => None,
                    (Some((only, _)), _) if only == *label => Some(1),
                    (_, Some((except, _))) if except == *label => Some(listed - 1),
                    _ => Some(listed),
                }
            })
            .product()
    }

    /// The query with its line called `name`.
    fn named(mut self, name: &'static str) -> Self {
        self.named = Some(name);
        self
    }

    /// The name of the instrument's `part`, as Prometheus names what it
    /// takes over OTLP: the dots as underscores, then the unit, then the
    /// part, which is `bucket`, `sum` or `count` of a histogram, `total`
    /// of a counter, and nothing of a gauge.
    fn name(&self, part: &str) -> String {
        let spec = self.instrument().spec();
        let unit = match spec.unit {
            Unit::Seconds | Unit::LongSeconds | Unit::Stuck | Unit::Moment => "_seconds",
            Unit::Bytes | Unit::Stored => "_bytes",
            Unit::Count | Unit::Share | Unit::Dollars | Unit::Things(_) => "",
        };
        let part = if part.is_empty() {
            String::new()
        } else {
            format!("_{part}")
        };
        format!("{}{unit}{part}", spec.name.replace('.', "_"))
    }

    /// Whether the instrument it is of has `label`.
    fn has(&self, label: &Label) -> bool {
        self.instrument().spec().labels.contains(&label)
    }

    /// The series of the instrument's `part` the query is of: those of
    /// the machines chosen on the dashboard, of the projects chosen, for
    /// what is of a project, and of the phones chosen, for what a page
    /// measures. A machine's window and its coxd send as the same
    /// machine, so what the window records is asked of the window by
    /// name.
    fn series(&self, part: &str) -> String {
        let mut matchers = vec![format!("{INSTANCE}=~\"$machine\"")];
        let by = self.instrument().spec().by;
        if by == Service::Window {
            matchers.push(format!("{JOB}=\"{}\"", by.name()));
        }
        for (label, variable) in [(&PROJECT, "project"), (&CLIENT, "client")] {
            if self.has(label) {
                matchers.push(format!("{}=~\"${variable}\"", label.key));
            }
        }
        if let Some((label, value)) = self.only {
            matchers.push(format!("{}=\"{value}\"", label.key));
        }
        if let Some((label, value)) = self.except {
            matchers.push(format!("{}!=\"{value}\"", label.key));
        }
        format!("{}{{{}}}", self.name(part), matchers.join(", "))
    }

    /// The query, as Prometheus reads it, over `window`.
    fn expr(&self, window: &str) -> String {
        let keys = |first: Option<&'static str>| {
            let keys: Vec<_> = first
                .into_iter()
                .chain(self.by.iter().map(|label| label.key))
                .collect();
            if keys.is_empty() {
                String::new()
            } else {
                format!(" by ({}) ", keys.join(", "))
            }
        };
        let over = |function: &str, part: &str, by: String| {
            format!("sum{by}({function}({}[{window}]))", self.series(part))
        };
        let summed =
            |part: &str, by: String| format!("sum{by}({})", total(&self.series(part), window));
        match self.asked {
            Asked::Histogram(_, Measure::Quantile(of_hundred)) => format!(
                "histogram_quantile({}, {})",
                f64::from(of_hundred) / 100.0,
                over("rate", "bucket", keys(Some("le")))
            ),
            Asked::Histogram(_, Measure::Total) => over("rate", "sum", keys(None)),
            Asked::Histogram(_, Measure::Events) => over("rate", "count", keys(None)),
            Asked::Histogram(_, Measure::Number) => summed("count", keys(None)),
            Asked::Counter(_, Counted::Rate) => over("rate", "total", keys(None)),
            Asked::Counter(_, Counted::Sum) => summed("total", keys(None)),
            Asked::Counter(_, Counted::Hourly) => {
                format!("{} * 3600", over("rate", "total", keys(None)))
            }
            Asked::Gauge(_) => format!("sum{}({})", keys(None), self.series("")),
            Asked::Changes(_) => {
                format!("sum{}({})", keys(None), changes(&self.series(""), window))
            }
        }
    }

    /// What Grafana calls each line of the query.
    fn legend(&self) -> String {
        let mut words: Vec<String> = Vec::new();
        words.extend(self.named.map(str::to_owned));
        words.extend(self.only.map(|(_, value)| value.to_owned()));
        words.extend(self.by.iter().map(|label| format!("{{{{{}}}}}", label.key)));
        if let Asked::Histogram(_, Measure::Quantile(of_hundred)) = self.asked {
            words.push(format!("p{of_hundred}"));
        }
        words.join(" ")
    }

    /// The unit Grafana shows its values in.
    fn unit(&self) -> &'static str {
        // Of one measurement, or of what a counter or a gauge holds.
        let itself = |unit| match unit {
            Unit::Seconds | Unit::LongSeconds | Unit::Stuck => "s",
            Unit::Moment => "dateTimeAsIso",
            Unit::Bytes | Unit::Stored => "bytes",
            Unit::Share => "percentunit",
            Unit::Dollars => "currencyUSD",
            Unit::Count | Unit::Things(_) => "none",
        };
        // Of how much of it there is in each second.
        let a_second = |unit| match unit {
            Unit::Seconds | Unit::LongSeconds | Unit::Stuck => "percentunit",
            Unit::Bytes | Unit::Stored => "Bps",
            Unit::Count | Unit::Share | Unit::Moment => "none",
            Unit::Dollars | Unit::Things(_) => "ops",
        };
        let unit = self.instrument().spec().unit;
        match self.asked {
            Asked::Histogram(_, Measure::Quantile(_))
            | Asked::Counter(_, Counted::Sum | Counted::Hourly)
            | Asked::Gauge(_) => itself(unit),
            Asked::Histogram(_, Measure::Number) | Asked::Changes(_) => "none",
            Asked::Histogram(_, Measure::Total) | Asked::Counter(_, Counted::Rate) => {
                a_second(unit)
            }
            Asked::Histogram(_, Measure::Events) => "ops",
        }
    }
}

/// How a panel draws its queries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// A bar for each query, over the whole of the time the dashboard
    /// shows: for what happens too seldom to make a line.
    Bars,
    /// A line for each, over time.
    Lines,
    /// The lines one upon the other, so that their top is their sum.
    Stacked,
    /// No queries of instruments: what Cox said, the newest first.
    Said(Said),
    /// No queries of instruments: the traces of the turns that took
    /// [`SLOW`] or longer, each a link to where its time went.
    SlowTurns,
}

/// How long a turn takes for the dashboard to list its trace.
const SLOW: &str = "1m";

/// What asks Tempo for the turns that took [`SLOW`] or longer, of the
/// machines and the projects chosen.
fn slow_turns() -> String {
    format!(
        "{{resource.service.name=\"{COXD}\" && \
         resource.service.instance.id=~\"${{machine:regex}}\" && name=\"turn\" && \
         span.project=~\"${{project:regex}}\" && duration>={SLOW}}}"
    )
}

/// The data source of the traces: the uid a Tempo goes by in the Grafana
/// that has one.
fn tempo() -> Value {
    json!({"type": "tempo", "uid": "tempo"})
}

/// Which of the warnings and the errors a panel shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Said {
    /// All that coxd and the window of the machines chosen said.
    All,
    /// Those said in a chat, of the projects chosen.
    InChats,
}

impl Said {
    /// What asks Loki for them. Loki keeps `service.name` as a label of
    /// the stream, and what else a record carries beside each line, with
    /// `_` for each `.`: a filter after the stream finds either.
    fn expr(self) -> String {
        let services = format!("{COXD}|{WINDOW}");
        let said = format!("{{service_name=~\"{services}\"}} | service_instance_id=~\"$machine\"");
        match self {
            Self::All => said,
            Self::InChats => format!("{said} | chat!=\"\" | project=~\"$project\""),
        }
    }
}

/// The data source of the logs: the uid a Loki goes by in the Grafana
/// that has one.
fn loki() -> Value {
    json!({"type": "loki", "uid": "loki"})
}

/// A panel: its queries are in one unit, the first's.
struct Panel {
    title: &'static str,
    shape: Shape,
    /// How many of a wide screen's 24 columns it takes: a phone's screen
    /// gives each panel its whole width.
    wide: u8,
    queries: Vec<Query>,
    /// Whether its bars are all there at once, by what the instrument is,
    /// and not only could be (see [`Named`]).
    all_there: bool,
}

impl Panel {
    /// The panel with its bars all there at once: as a quantile for each
    /// kind of what Cox keeps on disk, which are all measured each time,
    /// or each of a fixed list of phases.
    fn all_there(mut self) -> Self {
        self.all_there = true;
        self
    }

    /// How many of the grid's lines it is high: for bars all there at
    /// once, enough for each to be as high as Grafana writes its value
    /// at, up to [`MOST_HIGH`] (see [`Named`]).
    fn high(&self) -> usize {
        match self.shape {
            Shape::Bars if self.all_there => {
                let bars = self.bars().expect("bars all there are listed");
                let least = bars * (self.named().least() + BETWEEN_BARS) - BETWEEN_BARS;
                (least + AROUND_BARS)
                    .div_ceil(GRID_LINE)
                    .clamp(HIGH, MOST_HIGH)
            }
            Shape::Bars | Shape::Lines | Shape::Stacked => HIGH,
            Shape::Said(_) | Shape::SlowTurns => 2 * HIGH,
        }
    }

    /// How many bars it can hold, when the module knows.
    fn bars(&self) -> Option<usize> {
        self.queries.iter().map(Query::bars).sum()
    }

    /// Where its bars have their names.
    fn named(&self) -> Named {
        if self.queries.iter().any(|query| !query.by.is_empty()) {
            Named::Above
        } else {
            Named::Left
        }
    }
}

/// Where a bar has its name. A bar named by the values of labels may have
/// a long name, which fits whole only above the bar; a bar of a fixed name
/// has it on the left, which takes less height.
///
/// Grafana 13.3 shares a panel's height among its bars, so a panel of
/// many bars gives each a few pixels, and the name above takes at least
/// 17 of them: the value has no room left, and reads "–". So a bar is
/// never made lower than [`Named::least`], and bars beyond what the
/// panel holds scroll.
///
/// A panel is [`HIGH`] lines high, whatever bars its labels could make:
/// most of them never come together, and a panel sized for all of them
/// shows one bar on top of an empty screen. Only a panel marked
/// [`Panel::all_there`], whose bars come all at once by what the
/// instrument is, grows to hold them, up to [`MOST_HIGH`]. The module
/// cannot tell that from the labels, so the mark says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Named {
    Above,
    Left,
}

impl Named {
    /// What Grafana calls it.
    const fn placement(self) -> &'static str {
        match self {
            Self::Above => "top",
            Self::Left => "left",
        }
    }

    /// How many pixels high a bar is at the least: with its name above,
    /// twice the name's least, so that the value is written as large as
    /// the name's line; with its name on the left, Grafana's own least,
    /// where the name is written at 12 pixels and the value at 16.
    const fn least(self) -> usize {
        match self {
            Self::Above => 34,
            Self::Left => 16,
        }
    }
}

/// How many pixels Grafana 13.3 leaves between two bars of the basic
/// mode.
const BETWEEN_BARS: usize = 10;

/// How many pixels of a panel's height are not its bars': its title of
/// 40, its padding of 8 below and its border of 2, and the margin of 8
/// under its last line, which the grid does not give it.
const AROUND_BARS: usize = 58;

/// How many pixels one of the grid's lines is high, with its margin.
const GRID_LINE: usize = 38;

/// How many of the grid's lines a panel of bars is high at the most.
const MOST_HIGH: usize = 12;

/// A row of panels under a title, which starts open or folded.
struct Row {
    title: &'static str,
    open: bool,
    panels: Vec<Panel>,
}

/// Whether `histogram` is recorded too seldom for its quantiles to make
/// lines over time (see the module's doc).
fn seldom(histogram: Histogram) -> bool {
    use Histogram as I;
    match histogram {
        // Again and again while coxd runs, a phone's page is open, the
        // window draws or a turn goes on.
        I::HttpDuration
        | I::HttpResponseSize
        | I::AskWait
        | I::SseEventSize
        | I::SseEncodeDuration
        | I::SseQueue
        | I::HearDuration
        | I::SettleDuration
        | I::LoopLag
        | I::ToolDuration
        | I::ContextUsed
        | I::PageDrawDuration
        | I::PageDrawToPaint
        | I::PageSseParseDuration
        | I::PageLag
        | I::WindowBusy
        | I::WindowWork
        | I::WindowDraw
        | I::WheelWait
        | I::AddressDuration => false,
        // Once for what is started now and then, or by a timer of half
        // an hour.
        I::ChatReadDuration
        | I::ChatReadEntries
        | I::RunDuration
        | I::TurnDuration
        | I::TurnFirstOutput
        | I::HumanWait
        | I::StartDuration
        | I::DiskMeasureDuration
        | I::ProcessDuration
        | I::SubagentDuration
        | I::TriggerRunDuration
        | I::CiDuration
        | I::PageColdStart
        | I::PageResourceDuration
        | I::PageChatOpen
        | I::WindowHang => true,
    }
}

const P50: Measure = Measure::Quantile(50);
const P95: Measure = Measure::Quantile(95);

/// The two quantiles of `instrument` for each value of `phase`, in the
/// order the page reaches them.
fn by_phase(instrument: Histogram, phase: &'static Label) -> Vec<Query> {
    phase
        .listed()
        .iter()
        .flat_map(|value| {
            [P50, P95].map(|measure| Query::of(instrument, measure, &[]).only(phase, value))
        })
        .collect()
}

/// The two quantiles of `instrument`, for each value of `by`.
fn spread(instrument: Histogram, by: &[&'static Label]) -> Vec<Query> {
    vec![
        Query::of(instrument, P50, by),
        Query::of(instrument, P95, by),
    ]
}

fn panel(title: &'static str, shape: Shape, wide: u8, queries: Vec<Query>) -> Panel {
    Panel {
        title,
        shape,
        wide,
        queries,
        all_there: false,
    }
}

/// The rows of the overview: the few numbers that say whether Cox is
/// well and busy.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn overview() -> Vec<Row> {
    use Histogram as I;
    vec![
        Row {
            title: "What the agents do",
            open: true,
            panels: vec![
                panel(
                    "Turns that ended, by how",
                    Shape::Bars,
                    8,
                    vec![Query::of(I::TurnDuration, Measure::Number, &[&ENDED])],
                ),
                panel(
                    "Chats whose agent runs, by how they stand",
                    Shape::Stacked,
                    8,
                    vec![Query::held(Gauge::Chats, &[&STANDS])],
                ),
                panel(
                    "How long a turn takes",
                    Shape::Bars,
                    8,
                    spread(I::TurnDuration, &[]),
                ),
                panel(
                    "Tokens spent in a second, by kind",
                    Shape::Stacked,
                    8,
                    vec![Query::counted(Counter::Tokens, Counted::Rate, &[&TOKEN])],
                ),
                panel(
                    "Cost at this pace, in dollars an hour, by project",
                    Shape::Stacked,
                    8,
                    vec![Query::counted(Counter::Cost, Counted::Hourly, &[&PROJECT])],
                ),
                panel(
                    "Cost, by project",
                    Shape::Bars,
                    8,
                    vec![Query::counted(Counter::Cost, Counted::Sum, &[&PROJECT])],
                ),
            ],
        },
        Row {
            title: "What went wrong",
            open: true,
            panels: vec![
                panel(
                    "Subagents that did not open, by project",
                    Shape::Bars,
                    6,
                    vec![
                        Query::counted(Counter::SubagentOpens, Counted::Sum, &[&PROJECT])
                            .only(&OPENING, "failed"),
                    ],
                ),
                panel(
                    "CI that ended, by outcome",
                    Shape::Bars,
                    6,
                    vec![Query::counted(Counter::CiEnds, Counted::Sum, &[&CI])],
                ),
                panel(
                    "Calls of gh that did not go, by how",
                    Shape::Bars,
                    6,
                    vec![
                        Query::counted(Counter::GhCalls, Counted::Sum, &[&GH_RESULT])
                            .except(&GH_RESULT, "ok"),
                    ],
                ),
                panel(
                    "Other machines Cox does not reach, by why",
                    Shape::Stacked,
                    6,
                    vec![Query::held(Gauge::Machines, &[&MACHINE]).except(&MACHINE, "up")],
                ),
                panel(
                    "Errors and panics coxd logged, by which",
                    Shape::Stacked,
                    8,
                    vec![
                        Query::counted(Counter::Logged, Counted::Sum, &[&LOGGED])
                            .except(&LOGGED, "warn"),
                    ],
                ),
                panel(
                    "Stops of coxd nobody asked for",
                    Shape::Bars,
                    8,
                    vec![
                        Query::changed(Gauge::StoppedAt, &[]).only(&STOPPED, "crashed"),
                        Query::changed(Gauge::StoppedAt, &[]).only(&STOPPED, "socket_gone"),
                    ],
                ),
                panel(
                    "What coxd could not keep in its store, by what",
                    Shape::Bars,
                    8,
                    vec![Query::counted(
                        Counter::StoreFailures,
                        Counted::Sum,
                        &[&NOT_KEPT],
                    )],
                ),
            ],
        },
        Row {
            title: "Cox itself",
            open: true,
            panels: vec![
                panel(
                    "Cold start of the phone's page: how long until each phase",
                    Shape::Bars,
                    12,
                    by_phase(I::PageColdStart, &COLD_PHASE),
                )
                .all_there(),
                panel(
                    "How late coxd's one thread comes back to a timer",
                    Shape::Lines,
                    12,
                    spread(I::LoopLag, &[]),
                ),
                panel(
                    "Times the window's thread stuck for 3 s or more",
                    Shape::Bars,
                    12,
                    vec![Query::changed(Gauge::WindowHungAt, &[]).named("hangs")],
                ),
                panel(
                    "Share of the time the window's thread was too busy to draw",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::WindowBusy, Measure::Total, &[]).named("busy")],
                ),
            ],
        },
    ]
}

/// The rows of the window's dashboard: what the human feels at the Mac,
/// on top, then the pages of the stage, and what the window waits for
/// and sends.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn window() -> Vec<Row> {
    use Histogram as I;
    let sum = |counter, by: &[&'static Label]| vec![Query::counted(counter, Counted::Sum, by)];
    vec![
        Row {
            title: "Whether the window keeps up",
            open: true,
            panels: vec![
                panel(
                    "Share of the time the window's thread was too busy to draw",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::WindowBusy, Measure::Total, &[]).named("busy")],
                ),
                panel(
                    "Times the thread was busy for 100 ms or more",
                    Shape::Bars,
                    8,
                    vec![Query::of(I::WindowBusy, Measure::Number, &[]).named("busy")],
                ),
                panel(
                    "How long the thread was busy each time",
                    Shape::Lines,
                    8,
                    spread(I::WindowBusy, &[]),
                ),
                panel(
                    "Times the thread stuck for 3 s or more",
                    Shape::Bars,
                    8,
                    vec![
                        Query::changed(Gauge::WindowHungAt, &[]).named("seen stuck"),
                        Query::of(I::WindowHang, Measure::Number, &[]).named("free again"),
                    ],
                ),
                panel(
                    "How long the thread stuck each time",
                    Shape::Bars,
                    8,
                    spread(I::WindowHang, &[]),
                ),
                panel(
                    "How long the window takes to draw itself",
                    Shape::Lines,
                    8,
                    spread(I::WindowDraw, &[]),
                ),
                panel(
                    "Draws of the window in a second",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::WindowDraw, Measure::Events, &[]).named("draws")],
                ),
                panel(
                    "Share of the time named work kept the thread, by work",
                    Shape::Stacked,
                    8,
                    vec![Query::of(I::WindowWork, Measure::Total, &[&WORK])],
                ),
                panel(
                    "How long named work kept the thread, by work",
                    Shape::Lines,
                    8,
                    spread(I::WindowWork, &[&WORK]),
                ),
            ],
        },
        Row {
            title: "The pages of the stage",
            open: true,
            panels: vec![
                panel(
                    "How long a page takes to paint after the wheel turns",
                    Shape::Lines,
                    8,
                    spread(I::WheelWait, &[]),
                ),
                panel(
                    "Times a page stuck under the wheel for 50 ms or more",
                    Shape::Bars,
                    8,
                    vec![
                        Query::counted(Counter::PageStuck, Counted::Sum, &[]).named("stuck"),
                        Query::of(I::WheelWait, Measure::Number, &[]).named("pictures waited for"),
                    ],
                ),
                panel(
                    "Times a page stuck under the wheel, in a second",
                    Shape::Lines,
                    8,
                    vec![Query::counted(Counter::PageStuck, Counted::Rate, &[]).named("stuck")],
                ),
                panel(
                    "How long an answer to a cox: address takes, by address",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::AddressDuration, P95, &[&ADDRESS])],
                ),
                panel(
                    "Answers to cox: addresses in a second, by address",
                    Shape::Stacked,
                    8,
                    vec![Query::of(I::AddressDuration, Measure::Events, &[&ADDRESS])],
                ),
                panel(
                    "cox: addresses asked for with nothing there, by address",
                    Shape::Bars,
                    8,
                    vec![
                        Query::of(I::AddressDuration, Measure::Number, &[&ADDRESS])
                            .only(&SERVED, "no"),
                    ],
                ),
            ],
        },
        Row {
            title: "coxd, and the window's telemetry",
            open: false,
            panels: vec![
                panel(
                    "Starts of the window, by how it came to coxd",
                    Shape::Bars,
                    8,
                    vec![Query::changed(Gauge::WindowStartedAt, &[&REACHED])],
                ),
                panel(
                    "How long the window that runs waited for coxd as it started",
                    Shape::Lines,
                    8,
                    vec![Query::held(Gauge::DaemonWait, &[&REACHED])],
                ),
                panel(
                    "Sends of the window's telemetry, by what and how they went",
                    Shape::Bars,
                    8,
                    sum(Counter::WindowTelemetrySends, &[&SIGNAL, &SENT]),
                ),
            ],
        },
    ]
}

/// The rows of the agents' dashboard: everything Cox measures of what
/// its agents do, by project.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn agents() -> Vec<Row> {
    use Histogram as I;
    let sum = |counter, by: &[&'static Label]| vec![Query::counted(counter, Counted::Sum, by)];
    let number = |histogram, by: &[&'static Label]| vec![Query::of(histogram, Measure::Number, by)];
    vec![
        Row {
            title: "Turns",
            open: true,
            panels: vec![
                panel(
                    "Turns that ended, by project and how",
                    Shape::Bars,
                    8,
                    number(I::TurnDuration, &[&PROJECT, &ENDED]),
                ),
                panel(
                    "How long a turn takes, by project",
                    Shape::Bars,
                    8,
                    spread(I::TurnDuration, &[&PROJECT]),
                ),
                panel(
                    "How long until the agent first says something, by project",
                    Shape::Bars,
                    8,
                    spread(I::TurnFirstOutput, &[&PROJECT]),
                ),
                panel(
                    "Turns that ended, over time, by how",
                    Shape::Stacked,
                    12,
                    number(I::TurnDuration, &[&ENDED]),
                ),
                panel(
                    "Chats whose agent runs, by project and how they stand",
                    Shape::Stacked,
                    12,
                    vec![Query::held(Gauge::Chats, &[&PROJECT, &STANDS])],
                ),
            ],
        },
        Row {
            title: "Slow turns",
            open: false,
            panels: vec![panel(
                "Turns that took a minute or longer: open one to see where its time went",
                Shape::SlowTurns,
                24,
                vec![],
            )],
        },
        Row {
            title: "Tool calls",
            open: true,
            panels: vec![
                panel(
                    "Tool calls, by kind and how they ended",
                    Shape::Bars,
                    8,
                    sum(Counter::ToolCalls, &[&TOOL, &RESULT]),
                ),
                panel(
                    "Tool calls over time, by project",
                    Shape::Stacked,
                    8,
                    sum(Counter::ToolCalls, &[&PROJECT]),
                ),
                panel(
                    "How long a tool call takes, by kind",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::ToolDuration, P95, &[&TOOL])],
                ),
            ],
        },
        Row {
            title: "Waiting for the human",
            open: true,
            panels: vec![
                panel(
                    "What the agents asked, by who answers",
                    Shape::Bars,
                    8,
                    sum(Counter::Asks, &[&ASKED, &ANSWERS]),
                ),
                panel(
                    "How long the human takes to answer",
                    Shape::Bars,
                    8,
                    vec![
                        Query::of(I::HumanWait, P50, &[&ASKED]).only(&ANSWERED, "yes"),
                        Query::of(I::HumanWait, P95, &[&ASKED]).only(&ANSWERED, "yes"),
                    ],
                ),
                panel(
                    "Asked of the human, by project and whether they answered",
                    Shape::Bars,
                    8,
                    number(I::HumanWait, &[&PROJECT, &ANSWERED]),
                ),
            ],
        },
        Row {
            title: "What the agents spend",
            open: true,
            panels: vec![
                panel(
                    "Tokens spent in a second, by kind",
                    Shape::Stacked,
                    8,
                    vec![Query::counted(Counter::Tokens, Counted::Rate, &[&TOKEN])],
                ),
                panel(
                    "Tokens spent, by project and kind",
                    Shape::Bars,
                    8,
                    sum(Counter::Tokens, &[&PROJECT, &TOKEN]),
                ),
                panel(
                    "Cost, by project",
                    Shape::Bars,
                    8,
                    sum(Counter::Cost, &[&PROJECT]),
                ),
                panel(
                    "Cost at this pace, in dollars an hour, by project",
                    Shape::Stacked,
                    8,
                    vec![Query::counted(Counter::Cost, Counted::Hourly, &[&PROJECT])],
                ),
                panel(
                    "How full the context is, by project",
                    Shape::Lines,
                    8,
                    spread(I::ContextUsed, &[&PROJECT]),
                ),
                panel(
                    "Compactions of the context, by what started them and how they ended",
                    Shape::Bars,
                    8,
                    sum(Counter::Compactions, &[&TRIGGER, &RESULT]),
                ),
            ],
        },
        Row {
            title: "Starting an agent",
            open: true,
            panels: vec![
                panel(
                    "Agents that started, by project and how the session opened",
                    Shape::Bars,
                    8,
                    number(I::StartDuration, &[&PROJECT, &OPENED]),
                ),
                panel(
                    "How long an agent takes to start, by how the session opened",
                    Shape::Bars,
                    8,
                    spread(I::StartDuration, &[&OPENED]),
                ),
                panel(
                    "Agents that did not start, by project",
                    Shape::Bars,
                    8,
                    sum(Counter::StartFailures, &[&PROJECT]),
                ),
            ],
        },
    ]
}

/// The rows of the automation's dashboard: what Cox does by itself, while
/// the human does not look.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn automation() -> Vec<Row> {
    use Histogram as I;
    let sum = |counter, by: &[&'static Label]| vec![Query::counted(counter, Counted::Sum, by)];
    let number = |histogram, by: &[&'static Label]| vec![Query::of(histogram, Measure::Number, by)];
    let held = |gauge, by: &[&'static Label]| vec![Query::held(gauge, by)];
    vec![
        Row {
            title: "Subagents",
            open: true,
            panels: vec![
                panel(
                    "Subagents asked for, by project and whether they opened",
                    Shape::Bars,
                    8,
                    sum(Counter::SubagentOpens, &[&PROJECT, &OPENING]),
                ),
                panel(
                    "Subagents asked for, by where they run, sketch and worktree",
                    Shape::Bars,
                    8,
                    sum(Counter::SubagentOpens, &[&WHERE, &SKETCH, &WORKTREE]),
                ),
                panel(
                    "Subagents at work, by project",
                    Shape::Stacked,
                    8,
                    held(Gauge::SubagentsAtWork, &[&PROJECT]),
                ),
                panel(
                    "How long a subagent lasts until it is marked done, by project",
                    Shape::Bars,
                    12,
                    spread(I::SubagentDuration, &[&PROJECT]),
                ),
                panel(
                    "Subagents marked done, by who marked them",
                    Shape::Bars,
                    12,
                    number(I::SubagentDuration, &[&RESOLVED_BY]),
                ),
            ],
        },
        Row {
            title: "Triggers and schedules",
            open: true,
            panels: vec![
                panel(
                    "Triggers that ran, by what they ran on and what ran them",
                    Shape::Bars,
                    8,
                    sum(Counter::TriggerFires, &[&ON, &RUN_BY]),
                ),
                panel(
                    "Triggers that ran, over time, by project",
                    Shape::Stacked,
                    8,
                    sum(Counter::TriggerFires, &[&PROJECT]),
                ),
                panel(
                    "Triggers that ran, by whose they are",
                    Shape::Bars,
                    8,
                    sum(Counter::TriggerFires, &[&SCOPE]),
                ),
                panel(
                    "Triggers' runs, by what runs them and how they ended",
                    Shape::Bars,
                    8,
                    number(I::TriggerRunDuration, &[&RUN_BY, &CHECK]),
                ),
                panel(
                    "How long a trigger's run takes, by what runs it",
                    Shape::Bars,
                    8,
                    spread(I::TriggerRunDuration, &[&RUN_BY]),
                ),
                panel(
                    "Schedules that were due, by project and what came of them",
                    Shape::Bars,
                    8,
                    sum(Counter::ScheduleRuns, &[&PROJECT, &SCHEDULED]),
                ),
            ],
        },
        Row {
            title: "The standing thread",
            open: true,
            panels: vec![
                panel(
                    "Wakes that were due, by what woke it and what came of them",
                    Shape::Bars,
                    6,
                    sum(Counter::StandingWakes, &[&WOKEN_BY, &WAKE]),
                ),
                panel(
                    "Its turns that ended, by what they came to",
                    Shape::Bars,
                    6,
                    sum(Counter::StandingTurns, &[&CAME]),
                ),
                panel(
                    "Its turns that ended, over time",
                    Shape::Stacked,
                    6,
                    sum(Counter::StandingTurns, &[&CAME]),
                ),
                panel(
                    "Wakes it booked that have not gone",
                    Shape::Lines,
                    6,
                    vec![Query::held(Gauge::BookedWakes, &[]).named("booked")],
                ),
            ],
        },
        Row {
            title: "Pull requests and CI",
            open: true,
            panels: vec![
                panel(
                    "CI that ended, by project and outcome",
                    Shape::Bars,
                    8,
                    sum(Counter::CiEnds, &[&PROJECT, &CI]),
                ),
                panel(
                    "CI that ended, by whether a chat was told",
                    Shape::Bars,
                    8,
                    sum(Counter::CiEnds, &[&CI_TOLD]),
                ),
                panel(
                    "How long CI runs, by outcome",
                    Shape::Bars,
                    8,
                    spread(I::CiDuration, &[&CI]),
                ),
                panel(
                    "Pull requests Cox reads, by how their checks stand",
                    Shape::Stacked,
                    8,
                    held(Gauge::Pulls, &[&CHECKS]),
                ),
                panel(
                    "Pull requests Cox reads, by project and state",
                    Shape::Stacked,
                    8,
                    held(Gauge::Pulls, &[&PROJECT, &PULL]),
                ),
                panel(
                    "Calls of gh in a second, by what for and how they went",
                    Shape::Lines,
                    8,
                    vec![Query::counted(
                        Counter::GhCalls,
                        Counted::Rate,
                        &[&GH, &GH_RESULT],
                    )],
                ),
            ],
        },
        Row {
            title: "The phones' notifications, and other machines",
            open: true,
            panels: vec![
                panel(
                    "Pushes sent to the phones, by how they went",
                    Shape::Bars,
                    6,
                    sum(Counter::PushSends, &[&PUSHED]),
                ),
                panel(
                    "News not pushed, by why",
                    Shape::Bars,
                    6,
                    sum(Counter::PushHeld, &[&HELD_BACK]),
                ),
                panel(
                    "Other machines, by how Cox stands with them",
                    Shape::Stacked,
                    6,
                    held(Gauge::Machines, &[&MACHINE]),
                ),
                panel(
                    "What Cox asked of other machines, by what came of it",
                    Shape::Bars,
                    6,
                    sum(Counter::MachineAsks, &[&MACHINE_ASK]),
                ),
                panel(
                    "Chats on other machines owed an order",
                    Shape::Lines,
                    6,
                    vec![Query::held(Gauge::MachineOrders, &[]).named("owed")],
                ),
            ],
        },
    ]
}

/// The rows of coxd's dashboard: whether coxd itself is well.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn coxd() -> Vec<Row> {
    use Histogram as I;
    let sum = |counter, by: &[&'static Label]| vec![Query::counted(counter, Counted::Sum, by)];
    vec![
        Row {
            title: "What coxd logged",
            open: true,
            panels: vec![
                panel(
                    "Warnings, errors and panics logged, over time",
                    Shape::Stacked,
                    8,
                    sum(Counter::Logged, &[&LOGGED]),
                ),
                panel(
                    "Errors and panics logged, by the crate that said them",
                    Shape::Bars,
                    8,
                    vec![
                        Query::counted(Counter::Logged, Counted::Sum, &[&LOGGED, &SOURCE])
                            .except(&LOGGED, "warn"),
                    ],
                ),
                panel(
                    "Warnings logged, by the crate that said them",
                    Shape::Bars,
                    8,
                    vec![
                        Query::counted(Counter::Logged, Counted::Sum, &[&SOURCE])
                            .only(&LOGGED, "warn"),
                    ],
                ),
            ],
        },
        Row {
            title: "Logs",
            open: false,
            panels: vec![
                panel(
                    "Warnings and errors coxd and the window said",
                    Shape::Said(Said::All),
                    24,
                    vec![],
                ),
                panel(
                    "Warnings and errors said in a chat, of the project chosen",
                    Shape::Said(Said::InChats),
                    24,
                    vec![],
                ),
            ],
        },
        Row {
            title: "Starts and stops",
            open: true,
            panels: vec![
                panel(
                    "Starts of coxd",
                    Shape::Bars,
                    6,
                    vec![Query::changed(Gauge::StartedAt, &[]).named("starts")],
                ),
                panel(
                    "Stops of coxd, by why",
                    Shape::Bars,
                    6,
                    vec![Query::changed(Gauge::StoppedAt, &[&STOPPED])],
                ),
                panel(
                    "How long coxd had run as it stopped",
                    Shape::Bars,
                    6,
                    spread(I::RunDuration, &[]),
                ),
                panel(
                    "Chats cut off as coxd stopped, by what came of them",
                    Shape::Bars,
                    6,
                    sum(Counter::Resumes, &[&PROJECT, &RESUMED]),
                ),
            ],
        },
        Row {
            title: "The store and the disk",
            open: true,
            panels: vec![
                panel(
                    "What coxd could not keep in its store, by what",
                    Shape::Bars,
                    6,
                    sum(Counter::StoreFailures, &[&NOT_KEPT]),
                ),
                panel(
                    "What Cox keeps on disk, by kind",
                    Shape::Stacked,
                    10,
                    vec![Query::held(Gauge::DiskSize, &[&KEPT])],
                ),
                panel(
                    "How long measuring a kind takes",
                    Shape::Bars,
                    8,
                    vec![Query::of(I::DiskMeasureDuration, P95, &[&KEPT])],
                )
                .all_there(),
            ],
        },
        Row {
            title: "The programs coxd runs, and the telemetry itself",
            open: true,
            panels: vec![
                panel(
                    "Programs coxd ran, by program and how they ended",
                    Shape::Bars,
                    8,
                    vec![Query::of(
                        I::ProcessDuration,
                        Measure::Number,
                        &[&PROGRAM, &PROCESS_ENDED],
                    )],
                ),
                panel(
                    "How long a program coxd runs takes, by program",
                    Shape::Bars,
                    8,
                    vec![Query::of(I::ProcessDuration, P95, &[&PROGRAM])],
                ),
                panel(
                    "Sends of the telemetry, by how they went",
                    Shape::Stacked,
                    8,
                    sum(Counter::TelemetrySends, &[&SENT]),
                ),
            ],
        },
        Row {
            title: "coxd's one thread",
            open: false,
            panels: vec![
                panel(
                    "How busy the thread is",
                    Shape::Stacked,
                    8,
                    vec![
                        Query::of(I::HearDuration, Measure::Total, &[]).named("hearing"),
                        Query::of(I::SettleDuration, Measure::Total, &[]).named("settling"),
                    ],
                ),
                panel(
                    "How late the thread comes back to a timer",
                    Shape::Lines,
                    8,
                    spread(I::LoopLag, &[]),
                ),
                panel(
                    "Projects coxd knows",
                    Shape::Lines,
                    8,
                    vec![Query::held(Gauge::Projects, &[]).named("projects")],
                ),
            ],
        },
    ]
}

/// The rows of the phone's dashboard: what the human asks first on top,
/// open, and under it every other instrument that is not of the agents,
/// folded.
#[expect(
    clippy::too_many_lines,
    reason = "it is the table of the panels, a line or two for each"
)]
fn phone() -> Vec<Row> {
    use Histogram as I;
    vec![
        Row {
            title: "At a glance",
            open: true,
            panels: vec![
                panel(
                    "Cold start: how long until each phase",
                    Shape::Bars,
                    12,
                    by_phase(I::PageColdStart, &COLD_PHASE),
                )
                .all_there(),
                panel(
                    "Opening a chat: how long after the tap until each phase",
                    Shape::Bars,
                    12,
                    by_phase(I::PageChatOpen, &OPEN_PHASE),
                )
                .all_there(),
                panel(
                    "What coxd tells the phone, by kind of event",
                    Shape::Stacked,
                    8,
                    vec![Query::of(I::SseEventSize, Measure::Total, &[&TOLD])],
                ),
                panel(
                    "How busy coxd's one thread is",
                    Shape::Stacked,
                    8,
                    vec![
                        Query::of(I::HearDuration, Measure::Total, &[]).named("hearing"),
                        Query::of(I::SettleDuration, Measure::Total, &[]).named("settling"),
                    ],
                ),
                panel(
                    "How long the page's script takes over a draw",
                    Shape::Lines,
                    8,
                    spread(I::PageDrawDuration, &[&VIEW]),
                ),
            ],
        },
        Row {
            title: "The page, as the phone measures it",
            open: false,
            panels: vec![
                panel(
                    "Fetching the page's files",
                    Shape::Bars,
                    8,
                    vec![Query::of(I::PageResourceDuration, P95, &[&FILE])],
                ),
                panel(
                    "From a draw's start until it is painted",
                    Shape::Lines,
                    8,
                    spread(I::PageDrawToPaint, &[&VIEW]),
                ),
                panel(
                    "Draws in a second",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::PageDrawDuration, Measure::Events, &[&VIEW])],
                ),
                panel(
                    "Parsing an event",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::PageSseParseDuration, P95, &[&HEARD])],
                ),
                panel(
                    "How late the page's timers fire",
                    Shape::Lines,
                    12,
                    spread(I::PageLag, &[]),
                ),
            ],
        },
        Row {
            title: "coxd's one thread",
            open: false,
            panels: vec![
                panel(
                    "Share of the thread, by what it heard",
                    Shape::Stacked,
                    12,
                    vec![Query::of(I::HearDuration, Measure::Total, &[&EVENT])],
                ),
                panel(
                    "How long one thing it heard takes",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::HearDuration, P95, &[&EVENT])],
                ),
                panel(
                    "Settling after what it heard",
                    Shape::Lines,
                    6,
                    spread(I::SettleDuration, &[]),
                ),
                panel(
                    "How late the thread comes back to a timer",
                    Shape::Lines,
                    6,
                    spread(I::LoopLag, &[]),
                ),
                panel(
                    "Reading a closed chat as it is opened, by project",
                    Shape::Bars,
                    6,
                    vec![Query::of(I::ChatReadDuration, P95, &[&PROJECT])],
                ),
                panel(
                    "Entries of a closed chat as it is opened",
                    Shape::Bars,
                    6,
                    spread(I::ChatReadEntries, &[]),
                ),
            ],
        },
        Row {
            title: "coxd itself",
            open: false,
            panels: vec![
                panel(
                    "Starts of coxd",
                    Shape::Bars,
                    8,
                    vec![Query::counted(Counter::Starts, Counted::Sum, &[]).named("starts")],
                ),
                panel(
                    "How long coxd had run as it stopped",
                    Shape::Bars,
                    8,
                    spread(I::RunDuration, &[]),
                ),
                panel(
                    "Projects coxd knows",
                    Shape::Lines,
                    8,
                    vec![Query::held(Gauge::Projects, &[]).named("projects")],
                ),
            ],
        },
        Row {
            title: "coxd's answers to the phone",
            open: false,
            panels: vec![
                panel(
                    "How long an answer takes, by route",
                    Shape::Lines,
                    8,
                    vec![Query::of(I::HttpDuration, P95, &[&ROUTE])],
                ),
                panel(
                    "Answers sent, by route",
                    Shape::Stacked,
                    8,
                    vec![Query::of(I::HttpResponseSize, Measure::Total, &[&ROUTE])],
                ),
                panel(
                    "Requests in a second, by route and status",
                    Shape::Lines,
                    8,
                    vec![Query::of(
                        I::HttpDuration,
                        Measure::Events,
                        &[&ROUTE, &STATUS],
                    )],
                ),
                panel(
                    "Waiting for the thread's answer, by what was asked",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::AskWait, P95, &[&ASK])],
                ),
                panel(
                    "Size of an event",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::SseEventSize, P95, &[&TOLD])],
                ),
                panel(
                    "Writing an event as JSON",
                    Shape::Lines,
                    12,
                    vec![Query::of(I::SseEncodeDuration, P95, &[&TOLD])],
                ),
                panel(
                    "Events waiting behind the one told",
                    Shape::Lines,
                    12,
                    spread(I::SseQueue, &[]),
                ),
            ],
        },
    ]
}

/// A panel of the slow turns' traces as Grafana reads it, placed as
/// [`drawn`] places one.
fn listed_traces(panel: &Panel, id: usize, x: u8, y: usize, high: usize) -> Value {
    json!({
        "id": id,
        "type": "table",
        "title": panel.title,
        "datasource": tempo(),
        "gridPos": {"h": high, "w": panel.wide, "x": x, "y": y},
        "targets": [{
            "refId": "A",
            "datasource": tempo(),
            "queryType": "traceql",
            "query": slow_turns(),
            "tableType": "traces",
            "limit": 50,
        }],
    })
}

/// A panel of what Cox said as Grafana reads it, placed as [`drawn`]
/// places one.
fn listed_lines(panel: &Panel, said: Said, id: usize, x: u8, y: usize, high: usize) -> Value {
    json!({
        "id": id,
        "type": "logs",
        "title": panel.title,
        "datasource": loki(),
        "gridPos": {"h": high, "w": panel.wide, "x": x, "y": y},
        "options": {
            "showTime": true,
            "wrapLogMessage": true,
            "enableLogDetails": true,
            "sortOrder": "Descending",
            "dedupStrategy": "none",
        },
        "targets": [{
            "refId": "A",
            "datasource": loki(),
            "expr": said.expr(),
            "queryType": "range",
            "maxLines": 500,
        }],
    })
}

/// A panel as Grafana reads it, with the number `id`, at `x` and `y` of
/// the grid, `high` of its lines high.
fn drawn(panel: &Panel, id: usize, x: u8, y: usize, high: usize) -> Value {
    if let Shape::Said(said) = panel.shape {
        return listed_lines(panel, said, id, x, y, high);
    }
    if panel.shape == Shape::SlowTurns {
        return listed_traces(panel, id, x, y, high);
    }
    let bars = panel.shape == Shape::Bars;
    let window = if bars { "$__range" } else { "$__rate_interval" };
    let targets: Vec<_> = ('A'..='Z')
        .zip(&panel.queries)
        .map(|(letter, query)| {
            json!({
                "refId": letter.to_string(),
                "datasource": prometheus(),
                "expr": query.expr(window),
                "legendFormat": query.legend(),
                "instant": bars,
                "range": !bars,
            })
        })
        .collect();
    assert_eq!(targets.len(), panel.queries.len(), "{}", panel.title);
    let unit = panel.queries[0].unit();
    assert!(
        panel.queries.iter().all(|query| query.unit() == unit),
        "{} mixes units",
        panel.title
    );
    let (kind, custom, options) = if bars {
        (
            "bargauge",
            json!({}),
            json!({
                "orientation": "horizontal",
                "displayMode": "basic",
                "valueMode": "text",
                "namePlacement": panel.named().placement(),
                "sizing": "manual",
                "minVizHeight": panel.named().least(),
                "maxVizHeight": 300,
                // Left to itself, Grafana names no bar that stands alone,
                // as when only one value of a label was told.
                "textMode": "value_and_name",
                "showUnfilled": true,
                "reduceOptions": {"calcs": ["lastNotNull"], "fields": "", "values": false},
            }),
        )
    } else {
        let stacked = panel.shape == Shape::Stacked;
        (
            "timeseries",
            json!({
                "showPoints": "auto",
                "lineWidth": 1,
                "fillOpacity": if stacked { 30 } else { 5 },
                "stacking": {"mode": if stacked { "normal" } else { "none" }},
            }),
            json!({
                "legend": {"displayMode": "list", "placement": "bottom"},
                "tooltip": {"mode": "multi", "sort": "desc"},
            }),
        )
    };
    json!({
        "id": id,
        "type": kind,
        "title": panel.title,
        "datasource": prometheus(),
        "gridPos": {"h": high, "w": panel.wide, "x": x, "y": y},
        "fieldConfig": {
            "defaults": {
                "unit": unit,
                "min": 0,
                "color": if bars {
                    json!({"mode": "fixed", "fixedColor": "blue"})
                } else {
                    json!({"mode": "palette-classic"})
                },
                "custom": custom,
            },
            "overrides": [],
        },
        "options": options,
        "targets": targets,
    })
}

/// How many of the grid's lines a panel is high, at the least.
const HIGH: usize = 8;

/// A variable of a dashboard that chooses among the values of a label,
/// all of them unless the human chooses.
fn variable(name: &str, label: &str, kind: u8, query: &str) -> Value {
    json!({
        "name": name,
        "label": label,
        "type": "query",
        "datasource": prometheus(),
        "query": {"qryType": kind, "query": query, "refId": name},
        "refresh": 2,
        "includeAll": true,
        "allValue": ".*",
        "multi": true,
        "current": {"text": "All", "value": "$__all"},
    })
}

/// `dashboard` as Grafana reads it.
fn drawn_dashboard(dashboard: &Dashboard) -> Value {
    let mut panels = Vec::new();
    let (mut id, mut y) = (0, 0);
    for row in &dashboard.rows {
        id += 1;
        let (head, at) = (id, y);
        y += 1;
        let mut inside = Vec::new();
        let mut rest = row.panels.as_slice();
        while !rest.is_empty() {
            // The panels that fit side by side, all as high as the
            // highest, or Grafana moves the next ones up beside it.
            let mut wide = 0;
            let fit = rest
                .iter()
                .take_while(|panel| {
                    wide += panel.wide;
                    wide <= 24
                })
                .count()
                .max(1);
            let (line, after) = rest.split_at(fit);
            let high = line.iter().map(Panel::high).max().unwrap_or(HIGH);
            let mut x = 0;
            for panel in line {
                id += 1;
                inside.push(drawn(panel, id, x, y, high));
                x += panel.wide;
            }
            y += high;
            rest = after;
        }
        let mut row_drawn = json!({
            "id": head,
            "type": "row",
            "title": row.title,
            "collapsed": !row.open,
            "gridPos": {"h": 1, "w": 24, "x": 0, "y": at},
            "panels": [],
        });
        if row.open {
            panels.push(row_drawn);
            panels.append(&mut inside);
        } else {
            row_drawn["panels"] = Value::Array(inside);
            panels.push(row_drawn);
        }
    }
    let values = |query: Query, part, label: &Label| {
        format!("label_values({}, {})", query.name(part), label.key)
    };
    let shows = |label: &Label| {
        let mut queries = dashboard.rows.iter().flat_map(|row| &row.panels);
        queries.any(|panel| {
            let said_by = panel.shape == Shape::Said(Said::InChats) && *label == PROJECT;
            said_by
                || panel.shape == Shape::SlowTurns && *label == PROJECT
                || panel.queries.iter().any(|query| query.has(label))
        })
    };
    // Each coxd that sends, called by its machine's name and the start of
    // its data folder's, which tells two on one machine apart. Prometheus
    // keeps the machine's name on `target_info` alone, unless it is set
    // up to promote it, so the names are read from there.
    let machines = format!(
        "query_result(label_join(label_replace(target_info{{job=\"coxd\"}}, \
         \"short\", \"$1\", \"{INSTANCE}\", \"(.{{6}}).*\"), \
         \"machine\", \" \", \"{HOST}\", \"short\"))"
    );
    let mut machine = variable("machine", "Machine", 3, &machines);
    machine["regex"] = json!(format!(
        "/{INSTANCE}=\"(?<value>[^\"]+)\".*machine=\"(?<text>[^\"]+)\"/"
    ));
    let mut variables = vec![machine];
    // The gauge of the chats tells every project there is, with or
    // without a chat.
    if shows(&PROJECT) {
        let projects = values(Query::held(Gauge::Chats, &[]), "", &PROJECT);
        variables.push(variable("project", "Project", 1, &projects));
    }
    if shows(&CLIENT) {
        let clients = values(
            Query::of(Histogram::PageLag, Measure::Events, &[]),
            "count",
            &CLIENT,
        );
        variables.push(variable("client", "Phone", 1, &clients));
    }
    json!({
        "uid": dashboard.uid,
        "title": dashboard.title,
        "tags": ["cox"],
        "schemaVersion": 39,
        "editable": false,
        "timezone": "browser",
        "time": {"from": "now-6h", "to": "now"},
        "refresh": "1m",
        "templating": {"list": variables},
        "panels": panels,
    })
}

#[test]
fn each_dashboard_in_the_repository_is_what_the_table_of_instruments_makes() {
    for dashboard in dashboards() {
        let made = drawn_dashboard(&dashboard);
        if std::env::var_os(WRITE).is_some() {
            let mut text = serde_json::to_string_pretty(&made).unwrap();
            text.push('\n');
            std::fs::write(format!("{FOLDER}/{}", dashboard.file), text).unwrap();
            continue;
        }
        // As values: a feature of serde_json that any crate of the build
        // may turn on sets the order an object's keys are written in.
        assert!(
            serde_json::from_str::<Value>(dashboard.kept).ok() == Some(made),
            "telemetry/grafana/dashboards/{} is not what \
             crates/coxd/src/telemetry/dashboard.rs makes: write it again with \
             `{WRITE}=1 cargo test -p coxd telemetry::dashboard`",
            dashboard.file
        );
    }
}

#[test]
fn the_repository_holds_no_dashboard_but_those_made_here() {
    let mut held: Vec<_> = std::fs::read_dir(FOLDER)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    held.sort();
    let mut made: Vec<_> = dashboards()
        .iter()
        .map(|dashboard| dashboard.file)
        .collect();
    made.sort_unstable();
    assert_eq!(held, made);
    let mut uids: Vec<_> = dashboards().iter().map(|dashboard| dashboard.uid).collect();
    uids.sort_unstable();
    uids.dedup();
    assert_eq!(uids.len(), made.len());
}

#[test]
fn the_dashboards_show_every_instrument() {
    let dashboards = dashboards();
    let shown: Vec<_> = dashboards
        .iter()
        .flat_map(|dashboard| &dashboard.rows)
        .flat_map(|row| &row.panels)
        .flat_map(|panel| &panel.queries)
        .map(Query::instrument)
        .collect();
    for instrument in Instrument::ALL {
        assert!(
            shown.contains(instrument),
            "no panel shows {}",
            instrument.spec().name
        );
    }
}

#[test]
fn a_query_asks_prometheus_by_the_names_it_keeps_an_instrument_by() {
    let phase = Query::of(Histogram::PageColdStart, P95, &[]).only(&COLD_PHASE, "drawn");
    assert_eq!(
        phase.expr("5m"),
        "histogram_quantile(0.95, sum by (le) (rate(\
         cox_phone_page_cold_start_seconds_bucket{instance=~\"$machine\", \
         client=~\"$client\", phase=\"drawn\"}[5m])))"
    );
    assert_eq!(phase.legend(), "drawn p95");
    let sent = Query::of(Histogram::SseEventSize, Measure::Total, &[&TOLD]);
    assert_eq!(
        sent.expr("5m"),
        "sum by (kind) (rate(cox_phone_sse_event_size_bytes_sum{instance=~\"$machine\"}[5m]))"
    );
    assert_eq!(sent.legend(), "{{kind}}");
    assert_eq!(sent.unit(), "Bps");
    let waiting = Query::of(Histogram::SseQueue, P50, &[]);
    assert_eq!(
        waiting.expr("5m"),
        "histogram_quantile(0.5, sum by (le) (rate(\
         cox_phone_sse_queue_bucket{instance=~\"$machine\"}[5m])))"
    );
}

#[test]
fn a_query_asks_for_a_long_time_a_counter_and_a_gauge_each_in_its_own_way() {
    let ran = Query::of(Histogram::RunDuration, P50, &[]);
    assert_eq!(
        ran.expr("$__range"),
        "histogram_quantile(0.5, sum by (le) (rate(\
         cox_daemon_run_duration_seconds_bucket{instance=~\"$machine\"}[$__range])))"
    );
    assert_eq!(ran.unit(), "s");
    let starting = Query::counted(Counter::Starts, Counted::Rate, &[]);
    assert_eq!(
        starting.expr("5m"),
        "sum(rate(cox_daemon_starts_total{instance=~\"$machine\"}[5m]))"
    );
    assert_eq!(starting.unit(), "ops");
    let started = Query::counted(Counter::Starts, Counted::Sum, &[]);
    assert_eq!(
        started.expr("$__range"),
        "sum(sum_over_time(((cox_daemon_starts_total{instance=~\"$machine\"} - \
         last_over_time(cox_daemon_starts_total{instance=~\"$machine\"}[7d] offset 1m)) >= 0 or \
         cox_daemon_starts_total{instance=~\"$machine\"} * 1)[$__range:1m]))"
    );
    assert_eq!(started.unit(), "none");
    let projects = Query::held(Gauge::Projects, &[]);
    assert_eq!(
        projects.expr("5m"),
        "sum(cox_daemon_projects{instance=~\"$machine\"})"
    );
    assert_eq!(projects.unit(), "none");
    let read = Query::of(Histogram::ChatReadDuration, P95, &[&PROJECT]);
    assert_eq!(
        read.expr("5m"),
        "histogram_quantile(0.95, sum by (le, project) (rate(\
         cox_daemon_chat_read_duration_seconds_bucket{instance=~\"$machine\", \
         project=~\"$project\"}[5m])))"
    );
    assert_eq!(read.legend(), "{{project}} p95");
}

#[test]
fn a_query_asks_for_what_the_agents_do_by_the_project_chosen() {
    let ended = Query::of(Histogram::TurnDuration, Measure::Number, &[&ENDED]);
    assert_eq!(
        ended.expr("$__range"),
        "sum by (ended) (sum_over_time(((\
         cox_agent_turn_duration_seconds_count{instance=~\"$machine\", project=~\"$project\"} - \
         last_over_time(\
         cox_agent_turn_duration_seconds_count{instance=~\"$machine\", project=~\"$project\"}\
         [7d] offset 1m)) >= 0 or \
         cox_agent_turn_duration_seconds_count{instance=~\"$machine\", project=~\"$project\"} \
         * 1)[$__range:1m]))"
    );
    assert_eq!(ended.unit(), "none");
    let cost = Query::counted(Counter::Cost, Counted::Hourly, &[&PROJECT]);
    assert_eq!(
        cost.expr("5m"),
        "sum by (project) (rate(cox_agent_cost_total{instance=~\"$machine\", \
         project=~\"$project\"}[5m])) * 3600"
    );
    assert_eq!(cost.unit(), "currencyUSD");
    let full = Query::of(Histogram::ContextUsed, P95, &[]);
    assert_eq!(
        full.expr("5m"),
        "histogram_quantile(0.95, sum by (le) (rate(cox_agent_context_used_bucket{\
         instance=~\"$machine\", project=~\"$project\"}[5m])))"
    );
    assert_eq!(full.unit(), "percentunit");
    let chats = Query::held(Gauge::Chats, &[&STANDS]);
    assert_eq!(
        chats.expr("5m"),
        "sum by (state) (cox_daemon_chats{instance=~\"$machine\", project=~\"$project\"})"
    );
    let tools = Query::of(Histogram::ToolDuration, P95, &[&TOOL]);
    assert_eq!(
        tools.expr("5m"),
        "histogram_quantile(0.95, sum by (le, tool) (rate(\
         cox_agent_tool_duration_seconds_bucket{instance=~\"$machine\"}[5m])))"
    );
}

#[test]
fn a_dashboard_lets_the_human_choose_what_its_panels_are_of() {
    let chosen = |file: &str| {
        let dashboard = dashboards()
            .into_iter()
            .find(|dashboard| dashboard.file == file)
            .unwrap();
        let drawn = drawn_dashboard(&dashboard);
        let variables = drawn["templating"]["list"].as_array().unwrap().clone();
        variables
            .iter()
            .map(|variable| variable["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(chosen("cox-agents.json"), ["machine", "project"]);
    assert_eq!(chosen("cox-automation.json"), ["machine", "project"]);
    assert_eq!(chosen("cox-coxd.json"), ["machine", "project"]);
    assert_eq!(chosen("cox-window.json"), ["machine"]);
    assert_eq!(
        chosen("cox-overview.json"),
        ["machine", "project", "client"]
    );
}

/// Every query of every panel of every dashboard, as Grafana asks it.
fn every_expr() -> Vec<(&'static str, String)> {
    dashboards()
        .iter()
        .flat_map(|dashboard| &dashboard.rows)
        .flat_map(|row| &row.panels)
        .flat_map(|panel| {
            let window = if panel.shape == Shape::Bars {
                "$__range"
            } else {
                "$__rate_interval"
            };
            panel
                .queries
                .iter()
                .map(move |query| (panel.title, query.expr(window)))
        })
        .collect()
}

#[test]
fn no_total_is_extrapolated_to_the_edges_of_its_window() {
    for (title, expr) in every_expr() {
        assert!(!expr.contains("increase("), "{title}: {expr}");
        assert!(
            !expr.contains("sum_over_time(") || expr.contains(&format!(":{STEP}])")),
            "{title} reads a total at another step: {expr}"
        );
    }
}

#[test]
fn a_bar_named_by_the_values_of_labels_has_its_name_above_it() {
    let placed = |file: &str, title: &str| {
        let dashboard = dashboards()
            .into_iter()
            .find(|dashboard| dashboard.file == file)
            .unwrap();
        let drawn = drawn_dashboard(&dashboard);
        let mut panels: Vec<Value> = Vec::new();
        for panel in drawn["panels"].as_array().unwrap() {
            panels.push(panel.clone());
            panels.extend(panel["panels"].as_array().cloned().unwrap_or_default());
        }
        let panel = panels
            .into_iter()
            .find(|panel| panel["title"] == title)
            .unwrap();
        panel["options"]["namePlacement"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        placed("cox-agents.json", "What the agents asked, by who answers"),
        "top"
    );
    assert_eq!(
        placed("cox-phone.json", "Cold start: how long until each phase"),
        "left"
    );
}

#[test]
fn a_quantile_is_a_line_over_time_only_of_what_is_recorded_often() {
    for dashboard in dashboards() {
        let panels = dashboard.rows.iter().flat_map(|row| &row.panels);
        for panel in panels {
            for query in &panel.queries {
                let Asked::Histogram(histogram, Measure::Quantile(_)) = query.asked else {
                    continue;
                };
                assert_eq!(
                    panel.shape == Shape::Bars,
                    seldom(histogram),
                    "{}: {} draws a quantile of {} in the wrong shape",
                    dashboard.file,
                    panel.title,
                    histogram.spec().name
                );
            }
        }
    }
}

/// Every panel of every dashboard as Grafana reads it, the folded rows'
/// too, with the file it is in.
fn every_drawn() -> Vec<(&'static str, Value)> {
    let mut panels = Vec::new();
    for dashboard in dashboards() {
        let drawn = drawn_dashboard(&dashboard);
        for panel in drawn["panels"].as_array().unwrap() {
            let folded = panel["panels"].as_array().cloned().unwrap_or_default();
            for panel in folded.into_iter().chain([panel.clone()]) {
                if panel["type"] != "row" {
                    panels.push((dashboard.file, panel));
                }
            }
        }
    }
    panels
}

#[test]
fn every_bar_says_what_it_is_of_even_when_it_stands_alone() {
    let bars = every_drawn()
        .into_iter()
        .filter(|(_, panel)| panel["type"] == "bargauge");
    for (file, panel) in bars {
        let title = &panel["title"];
        assert_eq!(
            panel["options"]["textMode"], "value_and_name",
            "{file}: {title}"
        );
        for target in panel["targets"].as_array().unwrap() {
            assert_ne!(
                target["legendFormat"], "",
                "{file}: {title} has a bar with no name"
            );
        }
    }
}

/// Whether Grafana 13.3 writes the value of a bar `high` pixels high with
/// its name `named`, as large as the name at the least: as `BarGauge.tsx`
/// sizes the name, and gives the value what is left beside it or under
/// it, in a line of the value's own height.
fn written(named: Named, high: f64) -> bool {
    let (name, value) = match named {
        Named::Above => {
            let line = (high * 0.45).clamp(17.0, 50.0);
            (line / 1.5, high - line)
        }
        Named::Left => ((high * 0.6).max(18.0) / 1.5, high),
    };
    value >= name
}

#[test]
fn a_bar_has_room_for_its_value_and_only_bars_all_there_grow_a_panel() {
    for dashboard in dashboards() {
        let drawn = drawn_dashboard(&dashboard);
        let mut panels: Vec<&Value> = Vec::new();
        for panel in drawn["panels"].as_array().unwrap() {
            panels.push(panel);
            panels.extend(panel["panels"].as_array().into_iter().flatten());
        }
        let bars = dashboard
            .rows
            .iter()
            .flat_map(|row| &row.panels)
            .filter(|panel| panel.shape == Shape::Bars);
        for panel in bars {
            let mut same = panels.iter().filter(|drawn| drawn["title"] == panel.title);
            let drawn = same.next().unwrap();
            assert!(
                same.next().is_none(),
                "{}: two panels of one title",
                panel.title
            );
            let title = format!("{}: {}", dashboard.file, panel.title);
            let named = panel.named();
            let least = drawn["options"]["minVizHeight"].as_f64().unwrap();
            assert_eq!(drawn["options"]["sizing"], "manual", "{title}");
            assert!(written(named, least), "{title}: {least} px");
            if !panel.all_there {
                assert_eq!(panel.high(), HIGH, "{title}");
                continue;
            }
            let bars = panel.bars().unwrap();
            let lines = drawn["gridPos"]["h"].as_f64().unwrap();
            let inside = lines * 30.0 + (lines - 1.0) * 8.0 - 50.0;
            let each = (inside + 10.0) / f64::from(u32::try_from(bars).unwrap()) - 10.0;
            assert!(
                each >= least || panel.high() == MOST_HIGH,
                "{title}: {bars} bars of {each} px"
            );
        }
    }
}

/// A counter's samples, a sample every `every` seconds from none, and
/// what a total of it over `window` is to read at `at` seconds.
struct Case {
    name: &'static str,
    every: u64,
    /// The value of each sample, or none where coxd sent none.
    samples: Vec<Option<f64>>,
    at: u64,
    window: &'static str,
    /// What reads it: [`total`] of a counter, or [`changes`] of a gauge.
    of: fn(&str, &str) -> String,
    reads: f64,
}

/// A counter's samples every `every` seconds up to `until` minutes,
/// each the value of the first of `held`, as `(from, to, value)` in
/// minutes, that holds it, or none.
fn samples(every: u64, until: u64, held: &[(u64, u64, f64)]) -> Vec<Option<f64>> {
    (0..=until * 60 / every)
        .map(|at| at * every)
        .map(|at| {
            held.iter()
                .find(|(from, to, _)| from * 60 <= at && at <= to * 60)
                .map(|(_, _, value)| *value)
        })
        .collect()
}

/// What a total reads of a counter in each case it can be in: those it
/// reads right, and those values alone cannot tell (see the module's
/// doc).
fn cases() -> Vec<Case> {
    let minutes = |name, held: &[(u64, u64, f64)], reads| Case {
        name,
        every: 20,
        samples: samples(20, 15, held),
        at: 15 * 60,
        window: "10m",
        of: total,
        reads,
    };
    let hours = |name, held: &[(u64, u64, f64)], hours: u64, reads| Case {
        name,
        every: 3600,
        samples: samples(3600, hours * 60, held),
        at: hours * 3600,
        window: "10m",
        of: total,
        reads,
    };
    let of_changes = |case: Case| Case {
        of: changes,
        ..case
    };
    vec![
        // a series that began in the window counts all it holds
        minutes("began", &[(6, 8, 1.0), (8, 10, 2.0), (10, 15, 3.0)], 3.0),
        // a series that held 5 before the window counts what it rose by
        minutes("before", &[(0, 7, 5.0), (7, 9, 6.0), (9, 15, 8.0)], 3.0),
        // coxd stops at 8m and starts again: 5 to 6, then 1 and 2 afresh
        minutes(
            "reset",
            &[(0, 7, 5.0), (7, 8, 6.0), (10, 12, 1.0), (12, 15, 2.0)],
            3.0,
        ),
        // coxd sends nothing for six minutes, then what it counted since it
        // started
        minutes("asleep", &[(0, 6, 500.0), (12, 15, 501.0)], 1.0),
        // coxd sends nothing for six minutes, then starts again and counts 1
        minutes(
            "asleep_then_restarted",
            &[(0, 6, 500.0), (12, 15, 1.0)],
            1.0,
        ),
        // 0.12, 0.30 and 0.34 dollars spent read as 0.34
        minutes(
            "dollars",
            &[(6, 8, 0.12), (8, 10, 0.3), (10, 15, 0.34)],
            0.34,
        ),
        // values cannot tell: coxd starts again within five minutes and
        // counts 1, as it had, which reads as nothing more
        minutes("restarted_as_high", &[(0, 6, 1.0), (7, 15, 1.0)], 0.0),
        // coxd sends nothing for ten hours, then what it counted since it
        // started
        hours(
            "a_night_asleep",
            &[(0, 0, 500.0), (600, 600, 501.0)],
            10,
            1.0,
        ),
        // coxd sends nothing for ten hours, then starts again and counts 1
        hours(
            "a_night_then_restarted",
            &[(0, 0, 500.0), (600, 600, 1.0)],
            10,
            1.0,
        ),
        // values cannot tell: coxd sends nothing for eight days, longer than
        // the look-back, and all it counted since it started reads as new
        hours(
            "away_longer_than_the_look_back",
            &[(0, 0, 500.0), (192 * 60, 192 * 60, 501.0)],
            192,
            501.0,
        ),
        // coxd started once before the window, and has not since
        of_changes(minutes("started_before", &[(0, 15, 100.0)], 0.0)),
        // the first start there is
        of_changes(minutes("first_started", &[(8, 15, 500.0)], 1.0)),
        // coxd started again: its start reads another time
        of_changes(minutes(
            "started_again",
            &[(0, 7, 100.0), (9, 15, 500.0)],
            1.0,
        )),
        // coxd sends nothing for ten hours, and has not started since
        of_changes(hours(
            "a_night_without_a_start",
            &[(0, 0, 500.0), (600, 600, 500.0)],
            10,
            0.0,
        )),
        // coxd sends nothing for ten hours, then starts again
        of_changes(hours(
            "a_night_then_started",
            &[(0, 0, 500.0), (600, 600, 900.0)],
            10,
            1.0,
        )),
        // a Prometheus told the zero of the process's start reads only the
        // time that follows it, as the first hang of a window
        of_changes(minutes(
            "first_after_its_zero",
            &[(7, 8, 0.0), (8, 15, 500.0)],
            1.0,
        )),
        // a window that never hung is told only the zero of its start
        of_changes(minutes("only_its_zero", &[(8, 15, 0.0)], 0.0)),
        // coxd starts again: the zero of its start, then the time
        of_changes(minutes(
            "started_again_after_its_zero",
            &[(0, 7, 100.0), (8, 9, 0.0), (9, 15, 500.0)],
            1.0,
        )),
    ]
}

/// The cases as `promtool test rules` reads them: JSON, which YAML reads
/// as it is. Values are told in millionths, so that a sum of dollars is
/// whole to compare.
fn totals_test() -> Value {
    let cases = cases();
    let mut everies: Vec<u64> = cases.iter().map(|case| case.every).collect();
    everies.sort_unstable();
    everies.dedup();
    let tests: Vec<Value> = everies
        .iter()
        .map(|every| {
            let of: Vec<&Case> = cases.iter().filter(|case| case.every == *every).collect();
            let series = |case: &Case| format!("c{{case=\"{}\"}}", case.name);
            json!({
                "interval": format!("{every}s"),
                "input_series": of.iter().map(|case| {
                    let values: Vec<String> = case
                        .samples
                        .iter()
                        .map(|sample| sample.map_or_else(|| "_".to_owned(), |value| value.to_string()))
                        .collect();
                    json!({"series": series(case), "values": values.join(" ")})
                }).collect::<Vec<_>>(),
                "promql_expr_test": of.iter().map(|case| json!({
                    "expr": format!("round({} * 1e6)", (case.of)(&series(case), case.window)),
                    "eval_time": format!("{}s", case.at),
                    "exp_samples": [{
                        "labels": format!("{{case=\"{}\"}}", case.name),
                        "value": (case.reads * 1e6).round(),
                    }],
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"rule_files": [], "evaluation_interval": "1m", "tests": tests})
}

#[test]
fn the_cases_of_a_total_in_the_repository_are_what_the_module_makes() {
    let made = totals_test();
    if std::env::var_os(WRITE).is_some() {
        let mut text = serde_json::to_string_pretty(&made).unwrap();
        text.push('\n');
        std::fs::write(TOTALS, text).unwrap();
        return;
    }
    assert!(
        serde_json::from_str::<Value>(TOTALS_KEPT).ok() == Some(made),
        "telemetry/totals.test.yml is not what crates/coxd/src/telemetry/dashboard.rs \
         makes: write it again with `{WRITE}=1 cargo test -p coxd telemetry::dashboard`"
    );
}

#[test]
fn a_total_of_a_panel_reads_as_its_cases_do() {
    let turns = Query::of(Histogram::TurnDuration, Measure::Number, &[&ENDED]);
    let counter = turns.series("count");
    assert_eq!(
        turns.expr("$__range"),
        format!("sum by (ended) ({})", total(&counter, "$__range"))
    );
    assert!(
        totals_test()
            .to_string()
            .contains(&total("c{case=\\\"asleep\\\"}", "10m"))
    );
}

#[test]
fn the_documentation_checks_the_cases_with_the_prometheus_of_the_compose_file() {
    let compose = include_str!("../../../../telemetry/compose.yaml");
    let documentation = include_str!("../../../../docs/configuration.md");
    let image = compose
        .lines()
        .filter_map(|line| line.trim().strip_prefix("image: "))
        .find(|image| image.starts_with("prom/prometheus:"))
        .unwrap();
    assert!(
        documentation.contains(&format!("{image} test rules /t/totals.test.yml")),
        "docs/configuration.md does not check the cases of a total with {image}"
    );
}

#[test]
fn a_query_asks_for_what_went_wrong_by_leaving_out_what_went_well() {
    let failed =
        Query::counted(Counter::GhCalls, Counted::Sum, &[&GH_RESULT]).except(&GH_RESULT, "ok");
    assert_eq!(
        failed.expr("$__range"),
        format!(
            "sum by (result) ({})",
            total(
                "cox_gh_calls_total{instance=~\"$machine\", result!=\"ok\"}",
                "$__range"
            )
        )
    );
    assert_eq!(failed.legend(), "{{result}}");
    let down = Query::held(Gauge::Machines, &[&MACHINE]).except(&MACHINE, "up");
    assert_eq!(
        down.expr("5m"),
        "sum by (state) (cox_machines{instance=~\"$machine\", state!=\"up\"})"
    );
    let waiting = Query::held(Gauge::MachineOrders, &[]);
    assert_eq!(
        waiting.expr("5m"),
        "sum(cox_machine_orders_waiting{instance=~\"$machine\"})"
    );
    let ci = Query::of(Histogram::CiDuration, P95, &[&CI]);
    assert_eq!(
        ci.expr("$__range"),
        "histogram_quantile(0.95, sum by (le, outcome) (rate(\
         cox_ci_duration_seconds_bucket{instance=~\"$machine\"}[$__range])))"
    );
}

#[test]
fn a_query_asks_what_cox_keeps_on_disk_in_bytes() {
    let kept = Query::held(Gauge::DiskSize, &[&KEPT]);
    assert_eq!(
        kept.expr("5m"),
        "sum by (kept) (cox_daemon_disk_size_bytes{instance=~\"$machine\"})"
    );
    assert_eq!(kept.unit(), "bytes");
    let panics = Query::counted(Counter::Logged, Counted::Rate, &[&SOURCE]).only(&LOGGED, "panic");
    assert_eq!(
        panics.expr("5m"),
        "sum by (source) (rate(cox_daemon_logged_total{instance=~\"$machine\", \
         level=\"panic\"}[5m]))"
    );
}

#[test]
fn a_query_counts_what_happens_once_a_run_by_when_it_last_happened() {
    let stops = Query::changed(Gauge::StoppedAt, &[&STOPPED]).only(&STOPPED, "crashed");
    let gauge = "cox_daemon_stopped_at_seconds{instance=~\"$machine\", why=\"crashed\"}";
    assert_eq!(
        stops.expr("$__range"),
        format!("sum by (why) ({})", changes(gauge, "$__range"))
    );
    assert_eq!(stops.unit(), "none");
    assert!(
        totals_test()
            .to_string()
            .contains(&changes("c{case=\\\"started_again\\\"}", "10m"))
    );
}

#[test]
fn the_slow_turns_are_asked_of_tempo_by_the_machine_and_the_project_chosen() {
    assert_eq!(
        slow_turns(),
        r#"{resource.service.name="coxd" && resource.service.instance.id=~"${machine:regex}" && name="turn" && span.project=~"${project:regex}" && duration>=1m}"#
    );
}

#[test]
fn the_logs_are_asked_of_loki_by_the_machine_and_the_project_chosen() {
    assert_eq!(
        Said::All.expr(),
        r#"{service_name=~"coxd|cox-window"} | service_instance_id=~"$machine""#
    );
    assert_eq!(
        Said::InChats.expr(),
        r#"{service_name=~"coxd|cox-window"} | service_instance_id=~"$machine" | chat!="" | project=~"$project""#
    );
    for dashboard in dashboards() {
        let made = drawn_dashboard(&dashboard);
        let variables: Vec<_> = made["templating"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|variable| variable["name"].as_str().unwrap())
            .collect();
        let rows = made["panels"].as_array().unwrap();
        let panels = rows
            .iter()
            .flat_map(|row| row["panels"].as_array().into_iter().flatten().chain([row]));
        for panel in panels.filter(|panel| panel["type"] != "row") {
            let of_loki = panel["datasource"]["uid"] == "loki";
            assert_eq!(of_loki, panel["type"] == "logs", "{}", panel["title"]);
            if panel["datasource"]["uid"] == "tempo" {
                assert_eq!(dashboard.uid, "cox-agents");
                assert_eq!(panel["targets"][0]["query"], slow_turns());
                assert!(variables.contains(&"machine") && variables.contains(&"project"));
                let row = rows
                    .iter()
                    .find(|row| row["title"] == "Slow turns")
                    .unwrap();
                assert_eq!(
                    row["collapsed"], true,
                    "nothing asks Tempo until it is opened"
                );
            }
            if of_loki {
                assert_eq!(dashboard.uid, "cox-coxd");
                assert_eq!(panel["targets"][0]["datasource"]["uid"], "loki");
                assert!(variables.contains(&"machine") && variables.contains(&"project"));
            }
        }
    }
}

#[test]
fn what_the_window_records_is_asked_of_the_window_of_the_machine_chosen() {
    let busy = Query::of(Histogram::WindowBusy, Measure::Total, &[]);
    assert_eq!(
        busy.expr("5m"),
        "sum(rate(cox_window_busy_duration_seconds_sum\
         {instance=~\"$machine\", job=\"cox-window\"}[5m]))"
    );
    let lag = Query::of(Histogram::LoopLag, Measure::Total, &[]);
    assert!(!lag.expr("5m").contains(JOB), "{}", lag.expr("5m"));
    for (title, expr) in every_expr() {
        assert_eq!(
            expr.contains("cox_window_"),
            expr.contains("job=\"cox-window\""),
            "{title}: {expr}"
        );
    }
}
