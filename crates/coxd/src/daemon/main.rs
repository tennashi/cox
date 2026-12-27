//! Running coxd, `cox --daemon`, from its start: the login shell's
//! environment, where it keeps what lasts, its log, the agents and
//! settings it follows, and the store of the chats, before
//! [`super::process::run`] serves them.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Context as _;
use cox_core::store::{Newer, Store};

use super::launcher::Launcher;
use super::process::Chats;
use crate::programs::agents::Agents;

/// Runs coxd until it is stopped, keeping what lasts in `data` when
/// given: the chats, kept where this Cox keeps
/// what lasts, their agents started as `agents.json` and `settings.json`
/// say, following them as they change.
pub fn run(data: Option<&Path>) -> ExitCode {
    // First, while coxd has no other thread.
    let environment = crate::host::login::take_in_for_coxd();
    if let Some(data) = data {
        crate::host::storage::keep_in(data);
    }
    crate::host::storage::close_to_others();
    crate::host::logs::init(
        crate::host::storage::path(crate::host::storage::Kept::Logs).as_deref(),
    );
    // After `data` is taken from the folder coxd was started in.
    crate::programs::process::run_in_root();
    crate::host::scratch::sweep();
    crate::kept::media::sweep();
    match environment {
        crate::host::login::Taken::NotNeeded => {}
        crate::host::login::Taken::From(shell, count) => tracing::info!(
            "took in {count} variables of the environment of {}",
            shell.display()
        ),
        crate::host::login::Taken::Failed(why) => {
            tracing::error!("the agents get launchd's environment, not the login shell's: {why}");
        }
    }
    let Some(socket) = crate::host::storage::path(crate::host::storage::Kept::Daemon) else {
        eprintln!("cox: there is no place for coxd's socket");
        return ExitCode::from(1);
    };
    let saved = crate::settings::Saved::read();
    let home = crate::settings::home_for_chats(saved.home);
    let agents = Agents::read(Vec::new(), saved.agent.as_deref());
    agents.fetch();
    follow_agents(agents.clone());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let launcher = Launcher {
        agents,
        exe: std::env::current_exe()
            .inspect_err(|error| {
                tracing::error!("the agents get no tools of Cox's own: {error}");
            })
            .ok(),
        dial: None,
        mcp: crate::programs::mcp::Mcp::start(path.clone())
            .inspect_err(|error| {
                tracing::error!("the agents get no MCP servers of mcp.json: {error:#}");
            })
            .ok(),
        path,
    };
    let telemetry = crate::host::telemetry::Telemetry::read();
    let started = std::time::Instant::now();
    let chats = crate::host::storage::path(crate::host::storage::Kept::Chats);
    let measured = telemetry.clone();
    let ran = crate::daemon::process::run(
        &socket,
        home,
        move || open_store(chats.as_deref(), &measured),
        move || Rc::new(launcher),
        &telemetry,
        // As what asks the tailnet, which the runtime would wait for.
        crate::programs::process::stop_all,
    );
    // As the indexers of the maps, which would run on for minutes.
    crate::programs::process::stop_all();
    telemetry.seconds(crate::host::telemetry::Histogram::RunDuration, started, &[]);
    telemetry.take_in(&crate::host::telemetry::aside::ASIDE);
    telemetry.stop();
    crate::host::telemetry::logs::LINES.stop();
    crate::host::scratch::take_away();
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            eprintln!("cox: {error:#}");
            ExitCode::from(1)
        }
    }
}

/// How often coxd looks whether `settings.json` or `agents.json` changed.
const FOLLOW_EVERY: Duration = Duration::from_secs(1);

/// Follows `settings.json` and `agents.json` for coxd, on a thread of its
/// own, as the window does for itself (see `cox::settings::window::follow`):
/// a chat opened from then on talks to the agents they list and name.
fn follow_agents(agents: Agents) {
    let files: Vec<PathBuf> = [
        crate::host::storage::Kept::Settings,
        crate::host::storage::Kept::Agents,
    ]
    .into_iter()
    .filter_map(crate::host::storage::path)
    .collect();
    let stamps = move || {
        files
            .iter()
            .map(|file| crate::host::storage::Stamp::of(file).ok())
            .collect::<Vec<_>>()
    };
    let spawned = std::thread::Builder::new()
        .name("coxd's settings".to_owned())
        .spawn(move || {
            let mut seen = stamps();
            loop {
                std::thread::sleep(FOLLOW_EVERY);
                let now = stamps();
                if now != seen {
                    seen = now;
                    agents.reload(crate::settings::agent().as_deref());
                }
            }
        });
    if let Err(error) = spawned {
        tracing::error!("coxd does not follow the settings: {error}");
    }
}

/// The chats this Cox keeps, in the store at `path`, or, when that cannot
/// be opened, those of this run only, which `telemetry` and, with why,
/// the human are told.
///
/// # Errors
///
/// When a newer Cox kept the chats at `path`: this one would show none of
/// them, and lose what is done meanwhile, so it does not run, and says
/// what the human can do. Or when no store can be made at all.
fn open_store(
    path: Option<&Path>,
    telemetry: &crate::host::telemetry::Telemetry,
) -> anyhow::Result<Chats> {
    let opened = path
        .ok_or_else(|| anyhow::anyhow!("there is no place to keep the chats"))
        .and_then(Store::open);
    match opened {
        Ok(store) => Ok(Chats::kept(store)),
        Err(error) => {
            telemetry.count(crate::host::telemetry::Counter::StoreFailures, &["open"]);
            unopened(&error, path)
        }
    }
}

/// What coxd runs on when the store at `path` is not opened, for `error`
/// (see [`open_store`]).
fn unopened(error: &anyhow::Error, path: Option<&Path>) -> anyhow::Result<Chats> {
    if let Some(newer) = error.downcast_ref::<Newer>() {
        let kept = path.map_or_else(String::new, |path| {
            format!(", or move {} away to start with no chats", path.display())
        });
        anyhow::bail!("{newer}. Open the chats with that Cox, or a later one{kept}.");
    }
    tracing::error!("the chats last for this run only: {error:#}");
    let store = Store::in_memory().context("no chats can be kept, even for this run")?;
    Ok(Chats::unkept(store, format!("{error:#}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::telemetry::testing::{Collector, Held, labels};

    #[test]
    fn a_store_that_cannot_be_opened_is_told_and_lasts_for_the_run() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let folder = crate::testing::TempDir::new();

        let kept = open_store(Some(&folder.join("chats.sqlite")), &telemetry).unwrap();
        assert_eq!(kept.unkept, None);
        let chats = open_store(Some(&folder), &telemetry).unwrap();
        chats.store.add_chat(None, "Chat 1").unwrap();
        let why = chats.unkept.expect("the human is told why");
        assert!(why.contains(&folder.display().to_string()), "{why}");

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].name, "cox.daemon.store.failures");
        assert_eq!(sent[0].labels, labels(&[("failed", "open")]));
        assert_eq!(sent[0].held, Held::Total(1.0));
    }

    #[test]
    fn the_chats_of_a_newer_cox_are_not_run_on() {
        let path = Path::new("/data/state/chats.sqlite");
        let error = anyhow::Error::from(Newer { version: 9000 }).context("cannot use the chats");

        let refused = unopened(&error, Some(path))
            .err()
            .expect("coxd does not run");

        let why = format!("{refused:#}");
        assert!(why.contains("newer Cox (version 9000"), "{why}");
        assert!(why.contains("move /data/state/chats.sqlite away"), "{why}");
    }
}
