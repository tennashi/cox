//! What Cox says of itself as it runs: what went wrong, and, for whoever
//! debugs it, what it did. Cox says it through `tracing`; gpui and the
//! other crates that say it through `log` reach the same place.
//!
//! It goes to standard error, as `RUST_LOG` asks, and only the errors
//! unless it asks for more. The Cox that runs as the app also keeps it
//! down to `debug`, or as `COX_LOG` asks, or else `log` in
//! `settings.json`, as `{"log": "info,cox=debug"}`, in a file of each
//! run's own,
//! one JSON object a line, for an agent that debugs Cox to read and search
//! once the run is over too: `logs/<time>-<process id>.jsonl` where Cox
//! keeps what lasts (see [`crate::host::storage`]). Unless `COX_LOG` asks, the
//! file keeps nothing below `info` of the targets that hold what the
//! human typed, what an agent said, and what a page or a program showed
//! ([`NEVER_SENT`]): that is the human's, which Cox keeps in the chats
//! alone, and it would fill the file without end. `COX_LOG` set to
//! [`WITH_MESSAGES`] keeps them too. The stage's Chromium keeps
//! its errors beside it, in `<time>-<process id>.chromium.log` (see
//! [`chromium`]). It keeps the files of the last [`RUNS_KEPT`] runs. A
//! panic goes there too, with its backtrace. The warnings and the errors
//! of coxd and of the window are also sent with the telemetry, when the
//! settings turn it on (see [`crate::host::telemetry::logs`]).
//! Each line says where in Cox's code it was said, so that what Cox did
//! can be followed back to the code, as [`flow`] does for a tool call.
//!
//! The targets worth asking for when debugging, the first of which only
//! `COX_LOG` has the file keep:
//!
//! - `cox_acp::wire`: every ACP message between Cox and an agent.
//! - `cox::agent::mcp::wire`: every message between an agent and Cox's
//!   tool server, in brief; at `trace`, whole, with what it carries:
//!   pages, commands' output, screenshots.
//! - `cox::agent::mcp::asks`: what a tool asks of the stage, and
//!   `cox::stage::asked`, the stage carrying it out.
//! - `cox_acp::stderr`: what an agent writes to standard error.
//! - `coxd::daemon::looks`: at `trace`, each look a phone takes at a tab
//!   of the stage, as the window is asked for it, answers it, and is told
//!   to look no more.
//! - `cox_browser::scheme`: how long each answer at a `cox:` address took,
//!   at `trace`; a warning at 100 ms or more.
//! - `cox::app::busy`: each time the window's thread was busy for 100 ms or more.
//! - `cox::app`: on macOS, a gap of 1 s or more between CEF's turns on
//!   the window's thread, at most one line in 30 s, with how many went
//!   unsaid between.
//! - `cox_browser::sight`: a page an agent asked something of that gave
//!   no answer for 10 s, once for each thing asked, with its address and
//!   how its pictures stand: the size and age of its last, the resize it
//!   waits for, and who sees it.
//! - `cox::app::hang`: each time it was stuck for 3 s or more, once it is free,
//!   with the files `sample` wrote of what Cox's threads were doing then,
//!   `<run>-hang-<time>.txt` beside the run's log.

use std::backtrace::Backtrace;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{EnvFilter, LevelFilter, filter_fn};
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::host::telemetry::Counter;
use crate::host::telemetry::aside::{ASIDE, Aside};
use crate::host::telemetry::instruments::{OTHER, SOURCE};
use crate::host::telemetry::logs::{LINES, NEVER_SENT};

pub mod flow;

/// How many runs' files Cox keeps, this one's with them.
pub const RUNS_KEPT: usize = 20;

/// What `COX_LOG` asks for to have the file of a run keep the messages
/// too, as [`flow`] and `cox-fake-agent --from-log` read them: all Cox
/// says, down to `debug`.
pub const WITH_MESSAGES: &str = "info,cox=debug";

/// The key of `settings.json` that says what the file of a run keeps.
pub const SETTING: &str = "log";

/// What the file of a run is asked to keep: what `COX_LOG` says, `env`,
/// or else what `settings.json` holds as `log`, `kept`.
fn asked(env: Option<String>, kept: Option<&serde_json::Value>) -> Option<String> {
    env.or_else(|| kept?.as_str().map(str::to_owned))
}

/// Whether `text` asks for what a run's file keeps, as `COX_LOG` and the
/// setting do, as `info,cox=debug`.
///
/// # Errors
///
/// What is wrong with `text`, for the human to read.
pub fn asks(text: &str) -> Result<(), String> {
    EnvFilter::try_new(text)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// What the file of a run keeps when neither `COX_LOG` nor the settings
/// say: all Cox
/// says down to `debug`, but nothing below `info` of [`NEVER_SENT`].
fn kept_unasked() -> EnvFilter {
    let quiet: Vec<String> = NEVER_SENT
        .iter()
        .map(|(target, _)| format!("{target}=info"))
        .collect();
    EnvFilter::new(format!("{WITH_MESSAGES},{}", quiet.join(",")))
}

/// The mode of a run's file: what the agents say is the human's user's only.
const OWNER_ONLY: u32 = 0o600;

/// The target a panic is said under, which only the file of the run takes:
/// on standard error, Rust says it already.
const PANIC: &str = "cox::panic";

/// The file this run is kept in, once [`init`] opened one.
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// The file this run is kept in, if it is.
#[must_use]
pub fn file() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
}

/// The file the stage's Chromium keeps its log of this run in, beside the
/// run's own, if this run is kept: `<run>.chromium.log`, and what it held
/// once it grew too large, `<run>.chromium.log.1` (see
/// `cox_browser::chromium_log`).
#[must_use]
pub fn chromium() -> Option<PathBuf> {
    file().map(|file| file.with_extension(CHROMIUM))
}

/// What ends the name of a run's Chromium log, in place of `jsonl`.
const CHROMIUM: &str = "chromium.log";

/// The directory the files of the runs are in, if this run is kept.
#[must_use]
pub fn directory() -> Option<&'static Path> {
    file().and_then(Path::parent)
}

/// Starts taking what Cox says, for the rest of the process, keeping it in
/// a new file in `directory` when given, and answers that file's path.
///
/// # Panics
///
/// When something else took it already.
pub fn init(directory: Option<&Path>) -> Option<PathBuf> {
    let stderr = tracing_subscriber::fmt::layer()
        .with_writer(io::stderr)
        .with_filter(
            EnvFilter::builder()
                .with_default_directive(LevelFilter::ERROR.into())
                .from_env_lossy(),
        )
        .with_filter(filter_fn(|metadata| metadata.target() != PANIC));
    let file = directory.and_then(|directory| {
        open(directory)
            .inspect_err(|error| {
                eprintln!(
                    "cox: what Cox does is not kept in {}: {error}",
                    directory.display()
                );
            })
            .ok()
    });
    let path = file.as_ref().map(|(path, _)| path.clone());
    if let Some(path) = &path {
        let _ = FILE.set(path.clone());
    }
    let kept = file.map(|(_, file)| {
        let asked = asked(
            std::env::var("COX_LOG").ok(),
            crate::settings::kept(SETTING).as_ref(),
        );
        let filter = asked
            .and_then(|asked| EnvFilter::try_new(asked).ok())
            .unwrap_or_else(kept_unasked);
        kept(file).with_filter(filter)
    });
    tracing_subscriber::registry()
        .with(stderr)
        .with(kept)
        .with(Counted(&ASIDE).with_filter(LevelFilter::WARN))
        .with(crate::host::telemetry::logs::layer(&LINES))
        .init();
    if path.is_some() {
        keep_panics();
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            args = ?std::env::args().collect::<Vec<_>>(),
            cwd = ?std::env::current_dir().ok(),
            "Cox starts"
        );
    }
    path
}

/// What keeps what Cox says in `file`: one JSON object a line, with the
/// spans it was said in, such as its chat's, and the file and line of
/// Cox's code it was said at.
pub(crate) fn kept<S>(file: File) -> impl Layer<S>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    tracing_subscriber::fmt::layer()
        .json()
        .with_current_span(false)
        .with_span_list(true)
        .with_file(true)
        .with_line_number(true)
        .with_ansi(false)
        // Each line is written whole, so what is kept stays readable
        // however the run ends.
        .with_writer(Mutex::new(file))
}

/// What counts the warnings, the errors and the panics Cox says, for the
/// telemetry, in `0`: each by how grave it is and the crate that said it,
/// and nothing of what it says.
struct Counted(&'static Aside);

impl<S: Subscriber> Layer<S> for Counted {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let metadata = event.metadata();
        let level = if metadata.target() == PANIC {
            "panic"
        } else if *metadata.level() == tracing::Level::ERROR {
            "error"
        } else if *metadata.level() == tracing::Level::WARN {
            "warn"
        } else {
            return;
        };
        self.0
            .count(Counter::Logged, &[level, source(metadata.target())]);
    }
}

/// The crate of Cox that says what is said under `target`, as the
/// telemetry names it: the target up to its first `::`, when it is one of
/// Cox's.
fn source(target: &str) -> &'static str {
    let said = target.split("::").next().unwrap_or_default();
    let listed = SOURCE.listed().iter().copied();
    listed
        .into_iter()
        .find(|listed| *listed == said)
        .unwrap_or(OTHER)
}

/// Opens a new file for this run in `directory`, making it if need be,
/// once the files of earlier runs past the last [`RUNS_KEPT`] are gone.
fn open(directory: &Path) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(directory)?;
    prune(directory, RUNS_KEPT - 1)?;
    let time = jiff::Timestamp::now().strftime("%Y%m%dT%H%M%SZ");
    let path = directory.join(format!("{time}-{}.jsonl", std::process::id()));
    let file = File::options()
        .create(true)
        .append(true)
        .mode(OWNER_ONLY)
        .open(&path)?;
    Ok((path, file))
}

/// Removes the files of runs in `directory` but the last `keep`, with
/// their Chromium logs. Their names start with the time the run started,
/// so they sort by it.
fn prune(directory: &Path, keep: usize) -> io::Result<()> {
    let mut runs: Vec<PathBuf> = fs::read_dir(directory)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    runs.sort();
    let past = runs.len().saturating_sub(keep);
    for run in &runs[..past] {
        fs::remove_file(run)?;
        let chromium = run.with_extension(CHROMIUM);
        let mut aside = chromium.as_os_str().to_owned();
        aside.push(".1");
        for log in [chromium, PathBuf::from(aside)] {
            match fs::remove_file(&log) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    Ok(())
}

/// Says a panic, with its backtrace, before Rust says it as it does.
fn keep_panics() {
    let rust = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(
            target: PANIC,
            backtrace = %Backtrace::force_capture(),
            "{info}"
        );
        rust(info);
        // The process may not live to send it by itself.
        LINES.flush();
    }));
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;
    use std::pin::Pin;
    use std::sync::Arc;

    use serde_json::{Value, json};

    use super::*;
    use crate::agent::mcp::{self, Answered, Serves};
    use crate::testing::TempDir;

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_file_keeps_what_cox_log_asks_or_else_what_the_settings_ask() {
        let kept = json!("info,cox=trace");
        assert_eq!(
            asked(Some("warn".to_owned()), Some(&kept)).as_deref(),
            Some("warn"),
            "COX_LOG goes ahead of the setting"
        );
        assert_eq!(asked(None, Some(&kept)).as_deref(), Some("info,cox=trace"));
        assert_eq!(asked(None, None), None);
        assert_eq!(
            asked(None, Some(&json!(true))),
            None,
            "no text asks nothing"
        );
    }

    #[test]
    fn what_asks_for_no_level_is_refused_as_the_settings_take_it() {
        assert_eq!(asks("info,cox=debug"), Ok(()));
        assert_eq!(asks("cox_acp::wire=trace"), Ok(()));
        assert!(asks("cox=loud").is_err());
    }

    #[test]
    fn warnings_errors_and_panics_are_counted_by_the_crate_that_said_them() {
        use crate::host::telemetry::testing::{Collector, Held};
        let counted: &'static Aside = Box::leak(Box::default());
        let subscriber =
            tracing_subscriber::registry().with(Counted(counted).with_filter(LevelFilter::WARN));

        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!("the phone is not served");
            tracing::error!(target: "cox_acp::wire", secret = "typed by the human", "no");
            tracing::error!(target: "cox_acp::stderr", "no");
            tracing::error!(target: PANIC, "index out of bounds");
            tracing::warn!(target: "hyper::proto", "a crate that is not Cox's");
            tracing::info!("coxd runs");
        });

        let collector = Collector::start();
        let telemetry = collector.telemetry();
        telemetry.take_in(counted);
        let mut sent: Vec<_> = collector
            .sent_by(&telemetry)
            .into_iter()
            .map(|series| {
                assert_eq!(series.name, "cox.daemon.logged");
                let labels = &series.labels;
                (
                    labels["level"].clone(),
                    labels["source"].clone(),
                    series.held,
                )
            })
            .collect();
        sent.sort_by(|one, other| (&one.0, &one.1).cmp(&(&other.0, &other.1)));
        let told = |level: &str, source: &str, times| {
            (level.to_owned(), source.to_owned(), Held::Total(times))
        };
        assert_eq!(
            sent,
            [
                told("error", "cox_acp", 2.0),
                told("panic", "cox", 1.0),
                told("warn", "coxd", 1.0),
                told("warn", "other", 1.0),
            ]
        );
    }

    #[test]
    fn only_the_last_runs_are_kept() {
        let directory = TempDir::new();
        for name in [
            "20261101T100000Z-3.jsonl",
            "20261101T090000Z-2.jsonl",
            "20261031T235959Z-1.jsonl",
            "notes.txt",
        ] {
            fs::write(directory.join(name), "").unwrap();
        }

        prune(&directory, 2).unwrap();

        assert_eq!(
            names(&directory),
            [
                "20261101T090000Z-2.jsonl",
                "20261101T100000Z-3.jsonl",
                "notes.txt"
            ]
        );
    }

    #[test]
    fn the_chromium_logs_of_a_run_go_with_it() {
        let directory = TempDir::new();
        for name in [
            "20261101T090000Z-2.jsonl",
            "20261101T090000Z-2.chromium.log",
            "20261101T090000Z-2.chromium.log.1",
            "20261101T100000Z-3.jsonl",
            "20261101T100000Z-3.chromium.log",
        ] {
            fs::write(directory.join(name), "").unwrap();
        }

        prune(&directory, 1).unwrap();

        assert_eq!(
            names(&directory),
            [
                "20261101T100000Z-3.chromium.log",
                "20261101T100000Z-3.jsonl"
            ]
        );
    }

    #[test]
    fn a_run_gets_a_file_of_its_own() {
        let scratch = TempDir::new();
        let directory = scratch.join("logs");

        let (path, _) = open(&directory).unwrap();

        assert_eq!(path.parent(), Some(directory.as_path()));
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(
            name.ends_with(&format!("-{}.jsonl", std::process::id())),
            "{name}"
        );
    }

    #[test]
    fn a_run_file_is_the_owners_only() {
        let directory = TempDir::new();

        let (path, _) = open(&directory).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{mode:o}");
    }

    /// A tool server whose every call answers a screenshot of `bytes`
    /// bytes of base64.
    struct Screenshot {
        bytes: usize,
    }

    impl Serves for Screenshot {
        fn tools(&self) -> Value {
            json!([])
        }

        fn call<'a>(
            &'a self,
            _params: &'a Value,
        ) -> Pin<Box<dyn Future<Output = Answered> + Send + 'a>> {
            let data = "iVBORw0K".repeat(self.bytes / 8);
            Box::pin(async move {
                Ok(json!({
                    "content": [{ "type": "image", "data": data, "mimeType": "image/png" }],
                    "isError": false,
                }))
            })
        }
    }

    #[test]
    fn a_screenshot_over_the_tools_socket_is_kept_in_brief() {
        let directory = TempDir::new();
        let socket = directory.join("mcp");
        let listener = mcp::listen(&socket).unwrap();
        let path = directory.join("run.jsonl");
        let file = File::create(&path).unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = std::thread::spawn(move || {
            let subscriber = tracing_subscriber::registry()
                .with(kept(file).with_filter(EnvFilter::new(WITH_MESSAGES)));
            tracing::subscriber::with_default(subscriber, || {
                mcp::serve(listener, Arc::new(Screenshot { bytes: 1 << 20 }), async {
                    let _ = stopped.await;
                })
            })
        });

        let mut stream = UnixStream::connect(&socket).unwrap();
        let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "android_look", "arguments": {} } });
        writeln!(stream, "{call}").unwrap();
        let mut answer = String::new();
        BufReader::new(&stream).read_line(&mut answer).unwrap();
        assert!(answer.len() > 1 << 20);
        stop.send(()).unwrap();
        server.join().unwrap().unwrap();

        let kept = fs::read_to_string(&path).unwrap();
        let wire: Vec<Value> = kept
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|line| line["target"] == mcp::WIRE)
            .collect();
        let froms: Vec<&str> = wire
            .iter()
            .map(|line| line["fields"]["from"].as_str().unwrap())
            .collect();
        assert_eq!(froms, ["agent", "cox"]);
        let answered: Value =
            serde_json::from_str(wire[1]["fields"]["message"].as_str().unwrap()).unwrap();
        assert_eq!(answered["id"], 3);
        assert_eq!(answered["result"]["content"][0]["mimeType"], "image/png");
        assert!(kept.len() < 4096, "{} bytes kept", kept.len());
    }

    /// The targets and messages `said` leaves in a run's file kept with
    /// `filter`.
    fn kept_of(filter: EnvFilter, said: impl FnOnce()) -> Vec<(String, String)> {
        let directory = TempDir::new();
        let path = directory.join("run.jsonl");
        let file = File::create(&path).unwrap();
        let subscriber = tracing_subscriber::registry().with(kept(file).with_filter(filter));
        tracing::subscriber::with_default(subscriber, said);
        fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .map(|line| {
                let text = |value: &Value| value.as_str().unwrap().to_owned();
                (text(&line["target"]), text(&line["fields"]["message"]))
            })
            .collect()
    }

    fn says_what_a_chat_holds() {
        tracing::debug!(target: "cox_acp::wire", from = "cox", "what the human typed");
        tracing::debug!(target: "cox::agent::mcp::wire", from = "cox", "a page's text");
        tracing::debug!(target: "cox::agent::mcp::asks", "asks the stage to type a password");
        tracing::debug!(target: "cox::stage::asked", "the stage carries it out");
        tracing::info!(target: "cox_acp::stderr", "the agent could not start");
        tracing::warn!(target: "cox_acp::wire", "a line the agent sent is no JSON");
        tracing::debug!(target: "coxd::daemon", "a chat starts");
    }

    #[test]
    fn a_run_keeps_no_message_of_a_chat_unasked() {
        let kept = kept_of(kept_unasked(), says_what_a_chat_holds);

        let kept: Vec<(&str, &str)> = kept
            .iter()
            .map(|(target, message)| (target.as_str(), message.as_str()))
            .collect();
        assert_eq!(
            kept,
            [
                ("cox_acp::stderr", "the agent could not start"),
                ("cox_acp::wire", "a line the agent sent is no JSON"),
                ("coxd::daemon", "a chat starts"),
            ]
        );
    }

    #[test]
    fn a_run_asked_for_the_messages_keeps_them() {
        let kept = kept_of(EnvFilter::new(WITH_MESSAGES), says_what_a_chat_holds);

        assert_eq!(kept.len(), 7, "{kept:?}");
    }

    #[test]
    fn what_is_said_is_kept_as_json_with_its_spans() {
        let directory = TempDir::new();
        let path = directory.join("run.jsonl");
        let file = File::create(&path).unwrap();
        let subscriber = tracing_subscriber::registry().with(kept(file));

        tracing::subscriber::with_default(subscriber, || {
            let chat = tracing::info_span!("chat", id = 7);
            chat.in_scope(|| tracing::warn!(target: "cox::test", "the agent said {}", "hi"));
        });

        let line = fs::read_to_string(&path).unwrap();
        let kept: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(kept["level"], "WARN");
        assert_eq!(kept["target"], "cox::test");
        assert_eq!(kept["fields"]["message"], "the agent said hi");
        assert_eq!(kept["spans"][0]["name"], "chat");
        assert_eq!(kept["spans"][0]["id"], 7);
        assert!(kept["timestamp"].is_string());
        assert_eq!(kept["filename"], file!());
        assert!(kept["line_number"].is_u64());
    }
}
