//! Running coxd, `cox --daemon`, from its start: the login shell's
//! environment, where it keeps what lasts, its log, the agents and
//! settings it follows, and the store of the chats, before
//! [`super::process::run`] serves them.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use cox_core::store::Store;

use super::launcher::Launcher;
use crate::agents::Agents;

/// Runs coxd until it is stopped, keeping what lasts in `data` when
/// given: the chats, kept where this Cox keeps
/// what lasts, their agents started as `agents.json` and `settings.json`
/// say, following them as they change.
pub fn run(data: Option<&Path>) -> ExitCode {
    // First, while coxd has no other thread.
    let environment = crate::login::start_from_login_shell();
    if let Some(data) = data {
        crate::storage::keep_in(data);
    }
    crate::storage::close_to_others();
    crate::logs::init(crate::storage::path(crate::storage::Kept::Logs).as_deref());
    // After `data` is taken from the folder coxd was started in.
    crate::process::run_in_root();
    crate::scratch::sweep();
    match environment {
        crate::login::Started::AsItIs => {}
        crate::login::Started::FromShell => {
            tracing::info!("coxd started from the login shell, with its environment");
        }
        crate::login::Started::Failed(why) => tracing::error!(
            "the agents get launchd's environment, not the login shell's: \
             coxd could not start from it: {why}"
        ),
    }
    let Some(socket) = crate::storage::path(crate::storage::Kept::Daemon) else {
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
        mcp: crate::mcp::Mcp::start(path.clone())
            .inspect_err(|error| {
                tracing::error!("the agents get no MCP servers of mcp.json: {error:#}");
            })
            .ok(),
        path,
    };
    let telemetry = crate::telemetry::Telemetry::read();
    let started = std::time::Instant::now();
    let chats = crate::storage::path(crate::storage::Kept::Chats);
    let measured = telemetry.clone();
    let ran = crate::daemon::process::run(
        &socket,
        home,
        move || Rc::new(open_store(chats.as_deref(), &measured)),
        move || Rc::new(launcher),
        &telemetry,
    );
    // As the indexers of the maps, which would run on for minutes.
    crate::process::stop_all();
    telemetry.seconds(crate::telemetry::Histogram::RunDuration, started, &[]);
    telemetry.take_in(&crate::telemetry::aside::ASIDE);
    telemetry.stop();
    crate::telemetry::logs::LINES.stop();
    crate::scratch::take_away();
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
    let files: Vec<PathBuf> = [crate::storage::Kept::Settings, crate::storage::Kept::Agents]
        .into_iter()
        .filter_map(crate::storage::path)
        .collect();
    let stamps = move || {
        files
            .iter()
            .map(|file| crate::storage::Stamp::of(file).ok())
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

/// The store of the chats this Cox keeps, at `path`, or one for this run
/// only when that cannot be opened, which `telemetry` is told.
fn open_store(path: Option<&Path>, telemetry: &crate::telemetry::Telemetry) -> Store {
    let kept = path
        .ok_or_else(|| anyhow::anyhow!("there is no place to keep them"))
        .and_then(Store::open);
    kept.or_else(|error| {
        tracing::error!("the chats last for this run only: {error:#}");
        telemetry.count(crate::telemetry::Counter::StoreFailures, &["open"]);
        Store::in_memory()
    })
    .expect("SQLite opens a database in memory")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::testing::{Collector, Held, labels};

    #[test]
    fn a_store_that_cannot_be_opened_is_told_and_lasts_for_the_run() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let folder = crate::testing::TempDir::new();

        open_store(Some(&folder.join("chats.sqlite")), &telemetry);
        let store = open_store(Some(&folder), &telemetry);
        store.add_chat(None, "Chat 1").unwrap();

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].name, "cox.daemon.store.failures");
        assert_eq!(sent[0].labels, labels(&[("failed", "open")]));
        assert_eq!(sent[0].held, Held::Total(1.0));
    }
}
