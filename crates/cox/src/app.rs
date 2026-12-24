//! Running Cox as the app, from what the command line says to the window
//! open, in the order things start:
//!
//! 1. The command line says what to be ([`Mode::parse`]): the app, with
//!    its [`Settings`], coxd, which runs the chats, or the bridge to a
//!    chat's tools, which `main` runs instead.
//! 2. What the app depends on starts: the browser, which is CEF (see
//!    [`cox_browser`]), and the signal handlers.
//! 3. The window reaches coxd, which runs the chats, starting it when it
//!    does not run (see [`coxd::daemon::client`]).
//! 4. GPUI runs the app: the keys are bound, the globals set, the loops
//!    that keep the browser and the quit asks served start, and the
//!    window opens, telling the human of its chats on macOS.
//! 5. Quitting runs what was registered for it: the browser shuts down
//!    before GPUI ends, and coxd goes on. On macOS, quitting ends the
//!    process there, so nothing runs after `run`.
//!
//! [`run`] is steps 2 to 5, each a function of its own, called in that
//! order. coxd runs apart (see [`coxd::daemon::main`]).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Application, Bounds, Focusable, WindowBounds, WindowHandle, WindowOptions, actions,
    prelude::*, px, size,
};

use crate::chat::launcher::CefStages;
use crate::stage::servers::Servers;
use crate::ui::icons::Icons;
use crate::workspace::Workspace;
use cox_browser::Cef;
use coxd::agents::Agents;
use coxd::daemon::wire::Asks;

actions!(cox, [Quit]);

pub const USAGE: &str = "\
Usage: cox [--stage <url>] [--home <dir>] [--data <dir>] [--behind] [--inspectable]
           [--after <pid>] [--restart-coxd | --restart-coxd-now] [<agent command> [args...]]
       cox [--data <dir>] --daemon
       cox [--data <dir>] --inspect [<tool> [<arguments>...]]
       cox [--data <dir>] --phone-link
       cox --start-at-login [on|off]
       cox --read-page <url>
       cox --check <contract> [--history <file>...]
       cox --check <contract>/<run>|<trace> [--history <file>...] [--holds <invariant>]...
       cox --check <contract> --mutation <id> <killed|survived|not_run> [--failed <test>]...
       cox --check <contract> --model
       cox --check <contract> --test-helper <file.ts>
       cox --build-version
       cox --version";

/// What `cox --version` prints.
pub const VERSION: &str = concat!("cox ", env!("CARGO_PKG_VERSION"));

/// What the command line says to be coxd, after `--data <dir>`.
pub const DAEMON: &str = "--daemon";

/// What the command line says to print the link that pairs a phone,
/// after `--data <dir>`.
pub const PHONE_LINK: &str = "--phone-link";

/// What the command line says to tell, or to change, whether coxd starts
/// as the human logs in.
pub const START_AT_LOGIN: &str = "--start-at-login";

/// What `cox --start-at-login` says off macOS, where systemd starts coxd.
pub const START_AT_LOGIN_ELSEWHERE: &str = "--start-at-login is for macOS: here, run \
     `systemctl --user enable coxd.service` or `systemctl --user disable coxd.service`";

/// What the command line asks `cox` to be.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    /// The app, as `cox [--stage <url>] [--home <dir>] [--data <dir>]
    /// <agent command>`.
    App(Settings),
    /// coxd, which runs the chats, as `cox [--data <dir>] --daemon`, as
    /// the window starts it (see [`coxd::daemon::process`]).
    Daemon { data: Option<PathBuf> },
    /// The bridge between an agent and the server of its chat's tools on
    /// the socket given, as `cox --mcp <socket>` (see [`coxd::agent::mcp`]).
    Bridge(PathBuf),
    /// The client that asks a running Cox how it stands, and drives it,
    /// as `cox [--data <dir>] --inspect <tool> [<arguments>...]` (see
    /// [`crate::inspect::client`]): the Cox that keeps what lasts where
    /// `--data` says, or where this one does.
    Inspect {
        data: Option<PathBuf>,
        args: Vec<String>,
    },
    /// The link that pairs a phone with the page coxd serves it, as `cox
    /// [--data <dir>] --phone-link` (see [`coxd::daemon::phone`]).
    PhoneLink { data: Option<PathBuf> },
    /// Whether coxd starts as the human logs in, told, or changed as the
    /// word that follows says, as `cox --start-at-login [on|off]` (see
    /// `crate::login_item`).
    StartAtLogin(Vec<String>),
    /// The reader of the web page at the URL given, for `raw_keep`, as
    /// `cox --read-page <url>` (see [`coxd::raw::page`]).
    ReadPage(String),
    /// A check of a contract by its runs, or of one trace, a mutation's result to
    /// record, or the model or the test helper of a contract of a
    /// pattern, in the folder `cox` is started in, with no Cox running,
    /// as `cox --check <contract> ...`: what follows `--check`
    /// (see [`coxd::check::cli`]).
    Check(Vec<String>),
    /// The window that shows a window waiting for coxd, as `cox
    /// [--behind] --waiting-for-coxd`, which that window starts (see
    /// [`crate::waiting`]).
    Waiting { behind: bool },
    /// The usage, as `cox --help`.
    Usage,
    /// The version of Cox, as `cox --version` or `cox -V`.
    Version,
    /// The version of the build, as `cox --build-version`, for a window
    /// of another build to read (see [`crate::restart`]).
    BuildVersion,
}

/// What the command line gives the app.
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    /// The page each chat's stage shows first.
    pub stage: String,
    /// Where Cox's own chats work for this run, if not where the
    /// settings say, or `~/cox` (see [`coxd::settings`]).
    pub home: Option<PathBuf>,
    /// Where Cox keeps what lasts across its runs, if not where it keeps
    /// it from the place it runs from (see [`coxd::storage`]).
    pub data: Option<PathBuf>,
    /// The agent each chat starts with, and its arguments, or none when
    /// the system opens Cox, as from the Finder, which then starts the
    /// agent of `agents.json` the settings name (see
    /// [`coxd::settings::agent`]).
    pub command: Vec<String>,
    /// Whether the window opens behind the other apps' windows, without
    /// taking the keyboard, and on macOS without a Dock icon: for an agent
    /// that drives it with `--inspect` while the human works.
    pub behind: bool,
    /// Whether Cox answers `cox --inspect`, on a socket it opens as its
    /// window does (see [`crate::inspect`]). Whoever reaches the socket
    /// reads the chats and acts as the human, so Cox opens it only when
    /// asked to, as a run that debugs it is.
    pub inspectable: bool,
    /// The process of the window this one restarts, as `--after <pid>`
    /// says, which this one waits to have quit before it reaches coxd.
    pub after: Option<u32>,
    /// What the window asks of the coxd it comes to: to stop for it, as
    /// `--restart-coxd` or `--restart-coxd-now` says, or to join it.
    pub asks: Asks,
}

impl Mode {
    /// What `args`, the command line without the program's name, asks
    /// for.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let args: Vec<String> = args.into_iter().collect();
        if let Some(socket) = coxd::agent::mcp::bridge_to(&args) {
            return Self::Bridge(socket);
        }
        if let Some(url) = coxd::raw::page::reading(&args) {
            return Self::ReadPage(url.to_owned());
        }
        if let Some(asked) = coxd::check::cli::asked(&args) {
            return Self::Check(asked.to_vec());
        }
        let settings = Settings::parse(args);
        if settings.command.first().map(String::as_str) == Some(crate::inspect::OPTION) {
            return Self::Inspect {
                data: settings.data,
                args: settings.command[1..].to_vec(),
            };
        }
        if settings.command.first().map(String::as_str) == Some(DAEMON) {
            return Self::Daemon {
                data: settings.data,
            };
        }
        if settings.command.first().map(String::as_str) == Some(PHONE_LINK) {
            return Self::PhoneLink {
                data: settings.data,
            };
        }
        if settings.command.first().map(String::as_str) == Some(START_AT_LOGIN) {
            return Self::StartAtLogin(settings.command[1..].to_vec());
        }
        match settings.command.first().map(String::as_str) {
            Some("--help" | "-h") => return Self::Usage,
            Some("--version" | "-V") => return Self::Version,
            Some(crate::waiting::OPTION) => {
                return Self::Waiting {
                    behind: settings.behind,
                };
            }
            Some(crate::restart::BUILD_VERSION) => return Self::BuildVersion,
            _ => {}
        }
        Self::App(settings)
    }
}

impl Settings {
    /// These with each path given from `here`, the folder Cox was started
    /// in, made absolute, the agent's program too, so that they say the
    /// same once Cox runs elsewhere (see [`coxd::process::run_in_root`]),
    /// to coxd and to the window that restarts this one.
    #[must_use]
    pub fn named_from(self, here: &Path) -> Self {
        Self {
            home: self.home.map(|home| coxd::storage::named_from(&home, here)),
            data: self.data.map(|data| coxd::storage::named_from(&data, here)),
            command: coxd::agents::named_from(&self.command, here),
            ..self
        }
    }

    /// The command line that says these, without what `--after` and
    /// `--restart-coxd` say, which are of one start.
    #[must_use]
    pub fn args(&self) -> Vec<String> {
        let mut args = vec!["--stage".to_owned(), self.stage.clone()];
        for (option, folder) in [("--home", &self.home), ("--data", &self.data)] {
            if let Some(folder) = folder {
                args.push(option.to_owned());
                args.push(folder.to_string_lossy().into_owned());
            }
        }
        if self.behind {
            args.push("--behind".to_owned());
        }
        if self.inspectable {
            args.push(crate::inspect::INSPECTABLE.to_owned());
        }
        args.extend(self.command.iter().cloned());
        args
    }

    fn parse(args: Vec<String>) -> Self {
        let mut args = args.into_iter().peekable();
        let mut stage = crate::stage::links::ACTIVITY_URL.to_owned();
        let mut home = None;
        let mut data = None;
        let mut behind = false;
        let mut inspectable = false;
        let mut after = None;
        let mut asks = Asks::Join;
        loop {
            match args.peek().map(String::as_str) {
                Some("--stage") => {
                    args.next();
                    stage = args.next().unwrap_or(stage);
                }
                Some("--home") => {
                    args.next();
                    home = args.next().map(PathBuf::from).or(home);
                }
                Some("--data") => {
                    args.next();
                    data = args.next().map(PathBuf::from).or(data);
                }
                Some("--behind") => {
                    args.next();
                    behind = true;
                }
                Some(crate::inspect::INSPECTABLE) => {
                    args.next();
                    inspectable = true;
                }
                Some(crate::restart::AFTER) => {
                    args.next();
                    after = args.next().and_then(|pid| pid.parse().ok()).or(after);
                }
                Some(crate::restart::RESTART_COXD) => {
                    args.next();
                    asks = Asks::Restart;
                }
                Some(crate::restart::RESTART_COXD_NOW) => {
                    args.next();
                    asks = Asks::RestartNow;
                }
                _ => break,
            }
        }
        Self {
            stage,
            home,
            data,
            command: args.collect(),
            behind,
            inspectable,
            after,
            asks,
        }
    }
}

/// Runs the app as `settings` say, until the human quits it.
pub fn run(settings: Settings) -> ExitCode {
    let profile = coxd::storage::path(coxd::storage::Kept::Stage);
    // On Linux, CEF's helper processes run this same executable with
    // arguments of their own, and exit inside `start`, before they reach
    // coxd.
    if std::env::args().any(|arg| arg.starts_with("--type=")) {
        let _ = cox_browser::start(profile.clone(), None);
    }
    #[cfg(target_os = "macos")]
    crate::login_item::keep();
    let home_given = settings.home.is_some();
    let home = settings
        .home
        .clone()
        .or_else(|| coxd::settings::Saved::read().home);
    let home = coxd::settings::home_for_chats(home);
    // Opened from the Finder, the Dock or a launcher, Cox is given no
    // command, and starts the agent the settings name.
    let named = settings
        .command
        .is_empty()
        .then(coxd::settings::agent)
        .flatten();
    let agents = Agents::read(settings.command.clone(), named.as_deref());
    agents.fetch();
    coxd::translate::start(agents.clone());
    coxd::trigger::discuss::start(agents.clone());
    // 3. coxd, which runs the chats, in a process of its own.
    if let Some(pid) = settings.after {
        crate::restart::wait_for(pid);
    }
    let args = settings.args();
    let hello = coxd::daemon::wire::Hello::new(settings.home, settings.command, settings.asks);
    let data = settings.data;
    let behind = settings.behind;
    let inspectable = settings.inspectable;
    let mut waiting = crate::waiting::Shown::new(behind);
    let coxd::daemon::client::Connected {
        link,
        from_daemon,
        coxd,
        ..
    } = match reach_coxd(&hello, data.as_deref(), &mut waiting) {
        Ok(connected) => connected,
        Err(error) if error.is::<coxd::daemon::client::Quit>() => {
            tracing::info!("{error}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            tracing::error!("{error:#}");
            eprintln!("cox: {error:#}");
            if error.is::<coxd::daemon::client::Refused>() {
                waiting.refused(&format!("{error:#}"));
            } else {
                waiting.failed(&format!("{error:#}"));
            }
            return ExitCode::from(1);
        }
    };
    // The waiting window, if it opened, closes.
    drop(waiting);
    // CEF after coxd is started, which would hold what CEF opens
    // otherwise.
    let cef = cox_browser::start(profile, coxd::logs::chromium());
    let devtools = cef.devtools_port();
    // In place of CEF's handlers, which quit without the app's quit handlers.
    if let Err(error) = cox_core::quit::on_signals() {
        tracing::error!("signals will end Cox without stopping the agents: {error}");
    }
    let stages = CefStages {
        stage: settings.stage,
        cef: cef.clone(),
    };

    Application::new()
        .with_assets(Icons)
        .run(move |cx: &mut App| {
            bind_keys(cx);
            crate::ui::pasteboard::read_the_system(cx);
            crate::vim::turn(coxd::settings::vim(), cx);
            cx.set_global(Servers::default());
            cx.set_global(crate::settings::window::AppAgents(agents.clone()));
            serve_browser(&cef, cx);
            crate::busy::watch(cx);
            crate::restart::watch(coxd, args, cx);
            quit_when_asked(cx);
            let inspected = cef.clone();
            shut_down_on_quit(cef, cx);
            let workspace = Opened {
                link,
                from_daemon,
                home,
                home_given,
                stages: Rc::new(stages),
                agents: agents.clone(),
                behind,
            };
            let window = open_window(workspace, cx);
            crate::settings::window::follow(window, agents, cx);
            if inspectable {
                crate::inspect::start(window, devtools, inspected, cx);
            } else {
                // The release workflow waits for this line, then checks
                // that the socket is not there.
                tracing::info!("{}", crate::inspect::NOT_ASKED_FOR);
            }
        });
    ExitCode::SUCCESS
}

/// Reaches coxd, which keeps its data in `data` when given, saying
/// `hello`, and starting it when none runs, the human seeing a wait for
/// it on `waiting` (see [`coxd::daemon::client::connect`]). The
/// telemetry measures how long the window took to come to it.
fn reach_coxd(
    hello: &coxd::daemon::wire::Hello,
    data: Option<&Path>,
    waiting: &mut crate::waiting::Shown,
) -> anyhow::Result<coxd::daemon::client::Connected> {
    let asked = Instant::now();
    let socket = coxd::storage::path(coxd::storage::Kept::Daemon)
        .ok_or_else(|| anyhow::anyhow!("there is no place for coxd's socket"))?;
    let connected = coxd::daemon::client::connect(
        &socket,
        hello,
        &|| start_daemon(data),
        waiting,
        // The window shows nothing once coxd is gone.
        cox_core::quit::ask,
    )?;
    crate::telemetry::started(
        crate::telemetry::window(),
        asked.elapsed(),
        connected.reached,
    );
    Ok(connected)
}

/// Starts coxd, as this program run as `cox [--data <dir>] --daemon`,
/// apart from the window: in a process group of its own, so that a
/// Control-C in the terminal the window started from leaves it, with
/// nothing to read or write but its log.
fn start_daemon(data: Option<&Path>) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};
    let mut command = Command::new(std::env::current_exe()?);
    if let Some(data) = data {
        command.arg("--data").arg(data);
    }
    command
        .arg(DAEMON)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    tracing::info!("started coxd");
    Ok(())
}

/// Binds the keys of every part of the window, and of quitting.
pub fn bind_keys(cx: &mut App) {
    crate::ui::input::bind_keys(cx);
    crate::ui::translation::bind_keys(cx);
    crate::chat::hand::bind_keys(cx);
    crate::chat::region::bind_keys(cx);
    crate::settings::view::bind_keys(cx);
    crate::chat::view::bind_keys(cx);
    crate::stage::document::bind_keys(cx);
    crate::stage::code::bind_keys(cx);
    crate::stage::bind_keys(cx);
    crate::stage::page::address::bind_keys(cx);
    crate::workspace::bind_keys(cx);
    crate::float::bind_keys(cx);
    // After the window's, which a terminal's own keys stand before.
    crate::stage::terminal::bind_keys(cx);
    crate::stage::playground::bind_keys(cx);
    crate::stage::diagram::bind_keys(cx);
    cx.on_action(|_: &Quit, cx| cx.quit());
    #[cfg(target_os = "macos")]
    cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
}

/// How often GPUI gives CEF's UI thread a turn on macOS, when CEF does not
/// ask for one sooner (see [`cox_browser::macos::pump_wanted`]).
#[cfg(target_os = "macos")]
const PUMP_INTERVAL: Duration = Duration::from_millis(8);

/// How long CEF's UI thread goes without a turn before the log says so:
/// its turns come every [`PUMP_INTERVAL`], and a page it does not turn to
/// paints nothing and answers no `DevTools` request.
#[cfg(target_os = "macos")]
const PUMP_GAP: Duration = Duration::from_secs(1);

/// How often, at most, the log says that CEF went without a turn: the
/// gaps between are counted into the next line.
#[cfg(target_os = "macos")]
const PUMP_GAP_SAID_EVERY: Duration = Duration::from_secs(30);

/// When CEF last got a turn, and when the log last said it went without.
#[cfg(target_os = "macos")]
#[derive(Debug, Default)]
struct PumpGaps {
    turned: Option<Instant>,
    said: Option<Instant>,
    unsaid: usize,
}

#[cfg(target_os = "macos")]
impl PumpGaps {
    /// CEF gets a turn at `now`: answers how long it went without, and how
    /// many such gaps went unsaid before, when the log is to say so.
    fn turn(&mut self, now: Instant) -> Option<(Duration, usize)> {
        let gap = now.duration_since(self.turned.replace(now)?);
        if gap < PUMP_GAP {
            return None;
        }
        if self
            .said
            .is_some_and(|said| now.duration_since(said) < PUMP_GAP_SAID_EVERY)
        {
            self.unsaid += 1;
            return None;
        }
        self.said = Some(now);
        Some((gap, std::mem::take(&mut self.unsaid)))
    }
}

/// How often the app looks whether it was asked to quit from where it
/// could not quit right away (see [`cox_core::quit`]).
const QUIT_CHECK_INTERVAL: Duration = Duration::from_millis(50);

/// Gives CEF what it needs of the app while the app runs: on macOS, the
/// app's class, and turns on the main thread, which CEF's UI thread is
/// there. On Linux, CEF has a thread of its own, and needs nothing.
#[cfg(target_os = "macos")]
fn serve_browser(cef: &Cef, cx: &mut App) {
    // Before any browser exists: CEF asks the app about itself.
    cox_browser::macos::adopt_cef_app_protocol();
    let pumped = cef.clone();
    cx.spawn(async move |cx| {
        let mut gaps = PumpGaps::default();
        loop {
            tokio::select! {
                () = cx.background_executor().timer(PUMP_INTERVAL) => {}
                () = cox_browser::macos::pump_wanted() => {}
            }
            if let Some((gap, unsaid)) = gaps.turn(Instant::now()) {
                let gap_ms = gap.as_millis();
                tracing::warn!(
                    gap_ms,
                    unsaid,
                    "CEF got no turn on the window's thread for {gap_ms} ms"
                );
            }
            crate::busy::timed(crate::busy::Work::Cef, || pumped.pump());
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
fn serve_browser(_cef: &Cef, _cx: &mut App) {}

/// Quits once something that could not quit right away asked to.
fn quit_when_asked(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(QUIT_CHECK_INTERVAL).await;
            if cox_core::quit::take_asked() {
                let _ = cx.update(|cx| cx.quit());
            }
        }
    })
    .detach();
}

/// Shuts the browser down when the app quits, then takes away what this
/// run kept only while it ran (see [`coxd::scratch`]), and sends what
/// the window measured and said that was not sent yet.
/// Quitting ends the app's run loop, or on macOS the whole process, so
/// the browsers go before either. coxd, and the chats' agents, go on.
fn shut_down_on_quit(cef: Cef, cx: &mut App) {
    cx.on_app_quit(move |_| {
        cef.clone().shutdown();
        coxd::scratch::take_away();
        crate::telemetry::stop();
        async {}
    })
    .detach();
}

/// What the window is opened with: the daemon it shows the chats of, and
/// what it makes their stages with.
struct Opened {
    link: coxd::daemon::Link,
    from_daemon: tokio::sync::mpsc::UnboundedReceiver<coxd::daemon::wire::FromDaemon>,
    /// Where Cox's own chats work, which `--home` gave when
    /// `home_given` says so.
    home: PathBuf,
    home_given: bool,
    stages: Rc<CefStages>,
    agents: Agents,
    behind: bool,
}

/// Opens the window, with no chat in it, showing the chats of the daemon
/// `opened` says. The app quits when the window closes.
fn open_window(opened: Opened, cx: &mut App) -> WindowHandle<Workspace> {
    let Opened {
        link,
        from_daemon,
        home,
        home_given,
        stages,
        agents,
        behind,
    } = opened;
    #[cfg(target_os = "macos")]
    if behind {
        no_dock_icon();
    }
    let bounds = Bounds::centered(None, size(px(1400.), px(860.)), cx);
    let window = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: !behind,
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    Workspace::new(
                        link,
                        from_daemon,
                        home,
                        home_given,
                        stages,
                        Some(agents),
                        window,
                        cx,
                    )
                })
            },
        )
        .expect("the window opens");
    window
        .update(cx, |workspace, window, cx| {
            window.focus(&workspace.focus_handle(cx));
            #[cfg(target_os = "macos")]
            if behind && let Some(window) = crate::ui::screen::ns_window(window) {
                window.orderBack(None);
            }
        })
        .expect("the window is open");
    cx.on_window_closed(|cx| cx.quit()).detach();
    tell_of_chats(window, cx);
    if !behind {
        cx.activate(true);
    }
    window
}

/// Keeps Cox out of the Dock and the app switcher, as an accessory app.
#[cfg(target_os = "macos")]
pub(crate) fn no_dock_icon() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    if let Some(main_thread) = objc2::MainThreadMarker::new() {
        NSApplication::sharedApplication(main_thread)
            .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

/// Tells the human of the chats in `window` with the system's
/// notifications, and the Dock's badge, and brings up the chat of a
/// notification they click.
#[cfg(target_os = "macos")]
fn tell_of_chats(window: WindowHandle<Workspace>, cx: &mut App) {
    let (clicked, mut clicks) = tokio::sync::mpsc::unbounded_channel();
    let notices = crate::notices::macos::System::start(clicked);
    cx.set_global(crate::notices::AppNotices(Rc::new(notices)));
    cx.spawn(async move |cx| {
        while let Some(chat) = clicks.recv().await {
            let _ = window.update(cx, |workspace, window, cx| {
                workspace.reveal(chat, window, cx);
                window.activate_window();
            });
            let _ = cx.update(|cx| cx.activate(true));
        }
    })
    .detach();
}

/// Elsewhere, Cox tells of nothing.
#[cfg(target_os = "linux")]
fn tell_of_chats(_window: WindowHandle<Workspace>, _cx: &mut App) {}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use coxd::daemon::wire::Asks;

    use super::{Mode, Settings};

    fn parse(words: &[&str]) -> Mode {
        Mode::parse(words.iter().map(|&word| word.to_owned()))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_long_gap_between_cefs_turns_is_said_at_most_once_in_a_while() {
        use std::time::Instant;

        use super::{PUMP_GAP, PUMP_GAP_SAID_EVERY, PUMP_INTERVAL, PumpGaps};

        let start = Instant::now();
        let mut gaps = PumpGaps::default();
        assert_eq!(gaps.turn(start), None);
        assert_eq!(gaps.turn(start + PUMP_INTERVAL), None);
        let stuck = start + PUMP_INTERVAL + PUMP_GAP;
        assert_eq!(gaps.turn(stuck), Some((PUMP_GAP, 0)));
        assert_eq!(gaps.turn(stuck + PUMP_GAP), None);
        let later = stuck + PUMP_GAP_SAID_EVERY;
        assert_eq!(
            gaps.turn(later),
            Some((later.duration_since(stuck + PUMP_GAP), 1))
        );
    }

    #[test]
    fn the_command_is_everything_after_the_options() {
        assert_eq!(
            parse(&[
                "--stage",
                "http://localhost:3000/",
                "--home",
                "/tmp/cox",
                "--data",
                "/tmp/cox-data",
                "node",
                "agent.mjs"
            ]),
            Mode::App(Settings {
                stage: "http://localhost:3000/".to_owned(),
                home: Some(PathBuf::from("/tmp/cox")),
                data: Some(PathBuf::from("/tmp/cox-data")),
                command: vec!["node".to_owned(), "agent.mjs".to_owned()],
                behind: false,
                inspectable: false,
                after: None,
                asks: Asks::Join,
            })
        );
    }

    #[test]
    fn what_is_given_from_the_folder_cox_started_in_is_named_from_it() {
        let Mode::App(settings) = parse(&[
            "--home",
            "chats",
            "--data",
            "../cox-data",
            "--behind",
            "LOG=1",
            "./agent",
            "scenario.json",
        ]) else {
            panic!("the app is not started");
        };

        let named = settings.named_from(Path::new("/work/tree"));

        assert_eq!(named.home, Some(PathBuf::from("/work/tree/chats")));
        assert_eq!(
            named.data,
            Some(PathBuf::from("/work/cox-data")),
            "which is there once the folder Cox started in is gone"
        );
        assert_eq!(
            named.command,
            ["LOG=1", "/work/tree/agent", "scenario.json"]
        );
        assert_eq!(
            Mode::parse(named.args()),
            Mode::App(named),
            "its command line says the same again"
        );
    }

    #[test]
    fn a_program_found_on_the_path_keeps_its_name() {
        let named = not_asked().named_from(Path::new("/work/tree"));
        assert_eq!(named.command, ["node", "agent.mjs"]);
    }

    /// The settings the app starts with when given only an agent's
    /// command.
    fn not_asked() -> Settings {
        match parse(&["node", "agent.mjs"]) {
            Mode::App(settings) => settings,
            mode => panic!("the app is not started: {mode:?}"),
        }
    }

    #[test]
    fn the_stage_shows_activity_unless_asked() {
        assert_eq!(not_asked().stage, "cox://activity/");
    }

    #[test]
    fn the_home_is_the_default_unless_asked() {
        assert_eq!(not_asked().home, None);
    }

    #[test]
    fn the_data_folder_is_the_default_unless_asked() {
        assert_eq!(not_asked().data, None);
    }

    #[test]
    fn the_window_opens_in_front_unless_asked_to_open_behind() {
        assert!(!not_asked().behind);
        match parse(&["--data", "/tmp/d", "--behind", "node"]) {
            Mode::App(settings) => assert!(settings.behind),
            mode => panic!("the app is not started: {mode:?}"),
        }
    }

    #[test]
    fn no_socket_answers_how_cox_stands_unless_asked_and_a_restart_asks_again() {
        assert!(!not_asked().inspectable);
        match parse(&["--inspectable", "--data", "/tmp/d", "node"]) {
            Mode::App(settings) => {
                assert!(settings.inspectable);
                assert!(settings.args().contains(&"--inspectable".to_owned()));
            }
            mode => panic!("the app is not started: {mode:?}"),
        }
        assert!(!not_asked().args().contains(&"--inspectable".to_owned()));
    }

    #[test]
    fn without_a_command_the_app_starts_the_agent_the_settings_name() {
        assert_eq!(
            parse(&[]),
            Mode::App(Settings {
                stage: "cox://activity/".to_owned(),
                home: None,
                data: None,
                command: Vec::new(),
                behind: false,
                inspectable: false,
                after: None,
                asks: Asks::Join,
            })
        );
    }

    #[test]
    fn a_window_that_restarts_another_waits_for_it_and_asks_coxd_as_told() {
        match parse(&[
            "--after",
            "42",
            "--restart-coxd-now",
            "--data",
            "/tmp/d",
            "node",
        ]) {
            Mode::App(settings) => {
                assert_eq!(settings.after, Some(42));
                assert_eq!(settings.asks, Asks::RestartNow);
                assert_eq!(settings.data, Some(PathBuf::from("/tmp/d")));
                assert_eq!(settings.command, ["node"]);
            }
            mode => panic!("the app is not started: {mode:?}"),
        }
        assert_eq!(not_asked().after, None);
        assert_eq!(not_asked().asks, Asks::Join);
        assert_eq!(parse(&["--build-version"]), Mode::BuildVersion);
    }

    #[test]
    fn the_usage_is_asked_for_with_help() {
        assert_eq!(parse(&["--help"]), Mode::Usage);
        assert_eq!(parse(&["--stage", "about:blank", "-h"]), Mode::Usage);
    }

    #[test]
    fn the_version_is_asked_for_without_opening_the_window() {
        assert_eq!(parse(&["--version"]), Mode::Version);
        assert_eq!(parse(&["-V"]), Mode::Version);
        assert_eq!(parse(&["--data", "/tmp/d", "--version"]), Mode::Version);
        // An agent's own option stays the agent's.
        match parse(&["npx", "--version"]) {
            Mode::App(settings) => assert_eq!(settings.command, ["npx", "--version"]),
            mode => panic!("the app is not started: {mode:?}"),
        }
    }

    #[test]
    fn the_bridge_is_asked_for_with_its_socket() {
        assert_eq!(
            parse(&["--mcp", "/tmp/cox-1-0/mcp"]),
            Mode::Bridge(PathBuf::from("/tmp/cox-1-0/mcp"))
        );
    }

    #[test]
    fn the_reader_of_a_page_is_asked_for_with_its_url() {
        assert_eq!(
            parse(&["--read-page", "https://example.com/"]),
            Mode::ReadPage("https://example.com/".to_owned())
        );
    }

    #[test]
    fn a_check_is_asked_for_with_all_that_follows_it() {
        assert_eq!(
            parse(&["--check", "order", "--holds", "one-order-per-key"]),
            Mode::Check(vec![
                "order".to_owned(),
                "--holds".to_owned(),
                "one-order-per-key".to_owned()
            ])
        );
        // Its own help, not the window's.
        assert_eq!(
            parse(&["--check", "--help"]),
            Mode::Check(vec!["--help".to_owned()])
        );
    }

    #[test]
    fn coxd_is_asked_for_with_its_data() {
        assert_eq!(
            parse(&["--data", "/tmp/d", "--daemon"]),
            Mode::Daemon {
                data: Some(PathBuf::from("/tmp/d")),
            }
        );
        assert_eq!(parse(&["--daemon"]), Mode::Daemon { data: None });
        assert_eq!(
            parse(&["--data", "/tmp/d", "--phone-link"]),
            Mode::PhoneLink {
                data: Some(PathBuf::from("/tmp/d"))
            }
        );
        assert_eq!(parse(&["--start-at-login"]), Mode::StartAtLogin(Vec::new()));
        assert_eq!(
            parse(&["--start-at-login", "off"]),
            Mode::StartAtLogin(vec!["off".to_owned()])
        );
    }

    #[test]
    fn the_client_is_asked_for_with_its_tool_and_data() {
        assert_eq!(
            parse(&["--data", "/tmp/d", "--inspect", "key", "ctrl-n"]),
            Mode::Inspect {
                data: Some(PathBuf::from("/tmp/d")),
                args: vec!["key".to_owned(), "ctrl-n".to_owned()],
            }
        );
        assert_eq!(
            parse(&["--inspect"]),
            Mode::Inspect {
                data: None,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn coxs_own_chats_work_in_cox_in_the_home_directory() {
        let user = || Some(PathBuf::from("/home/me"));
        assert_eq!(
            coxd::settings::home_for_chats_of(None, user()),
            PathBuf::from("/home/me/cox")
        );
        assert_eq!(
            coxd::settings::home_for_chats_of(Some("/work".into()), user()),
            PathBuf::from("/work")
        );
        assert!(coxd::settings::home_for_chats_of(Some("relative".into()), user()).is_absolute());
    }
}
