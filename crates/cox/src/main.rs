//! `cox [--stage <url>] [--home <dir>] [--data <dir>] [<agent command> [args...]]`
//! opens a window where the human opens chats with `<agent command>`, or
//! the agent of `agents.json` the settings name when the system opens Cox
//! with none, each
//! in the project of a folder of the human's choice, working there, or in
//! Cox's own, of no project, working in the `--home` directory, `~/cox`
//! unless asked.
//! Each chat has a stage of its own, showing `<url>` first, which its agent
//! can read and drive too. The chats are kept as they go, to read after Cox
//! starts again, and to go on with, where this Cox keeps what lasts, or in
//! the `--data` directory when asked (see [`coxd::host::storage`]).
//!
//! On macOS, run it from inside the bundle `cargo xtask bundle` makes, as
//! `Cox.app/Contents/MacOS/Cox`: that is where CEF and its helpers are.
//!
//! The chats run in coxd, `cox [--data <dir>] --daemon`, which the window
//! starts when it does not run, and which goes on after the window closes
//! (see `coxd::daemon::process`).
//!
//! The agents run `cox` too, as `cox --mcp <socket>`, the MCP server of
//! Cox's own tools that `coxd::agent::mcp` hands them. An agent that debugs
//! Cox runs `cox [--data <dir>] --inspect <tool>` to ask a running Cox how
//! it stands, and to drive it (see `cox::inspect`). `cox [--data <dir>]
//! --phone-link` prints the link that pairs a phone with the page coxd
//! serves it (see `coxd::daemon::phone`). `cox --start-at-login [on|off]`
//! tells, or changes, whether coxd starts as the human logs in (see
//! `cox::app::login_item`). Cox reads a web page
//! for `raw_keep` as `cox --read-page <url>`, apart from itself (see
//! `coxd::kept::raw::page`). `cox --build-version` prints what a build is, for
//! a window of another build to tell which restart runs it (see
//! `cox::app::restart`). And on Linux, CEF runs
//! `cox` for its helper processes, which `cox_browser` tells apart.

use std::process::ExitCode;

use cox::app::{self, Mode};

fn main() -> ExitCode {
    match Mode::parse(std::env::args().skip(1)) {
        Mode::App(settings) => {
            // First, while Cox has no other thread.
            #[cfg(target_os = "macos")]
            let responsible = cox::app::responsible::own();
            let environment = coxd::host::login::take_in();
            // On Linux, CEF runs `cox` again for its helper processes,
            // which end inside `app::run`, and keep no file of their own.
            let helper = std::env::args().any(|arg| arg.starts_with("--type="));
            // The window goes on in `/`, not in the folder it was started
            // in, so what it was given from there is named from it first.
            let settings = match std::env::current_dir() {
                Ok(here) if !helper => settings.named_from(&here),
                _ => settings,
            };
            if let Some(data) = &settings.data {
                coxd::host::storage::keep_in(data);
            }
            if !helper {
                coxd::host::storage::close_to_others();
            }
            let logs = (!helper)
                .then(|| coxd::host::storage::path(coxd::host::storage::Kept::Logs))
                .flatten();
            coxd::host::logs::init(logs.as_deref());
            if !helper {
                coxd::programs::process::run_in_root();
                cox::app::telemetry::start();
                coxd::host::scratch::sweep();
            }
            #[cfg(target_os = "macos")]
            if let Err(why) = responsible {
                tracing::warn!(
                    "macOS holds whoever started Cox responsible for it, not Cox: {why}"
                );
            }
            match environment {
                coxd::host::login::Taken::NotNeeded => {}
                coxd::host::login::Taken::From(shell, count) => tracing::info!(
                    "took in {count} variables of the environment of {}",
                    shell.display()
                ),
                coxd::host::login::Taken::Failed(why) => tracing::warn!(
                    "the agents get launchd's environment, not the login shell's: {why}"
                ),
            }
            app::run(settings)
        }
        Mode::Daemon { data } => coxd::daemon::process::main::run(data.as_deref()),
        Mode::Bridge(socket) => {
            coxd::host::logs::init(None);
            match coxd::agent::mcp::bridge(&socket) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("cox: {error:#}");
                    ExitCode::from(1)
                }
            }
        }
        Mode::Inspect { data, args } => {
            if let Some(data) = &data {
                coxd::host::storage::keep_in(data);
            }
            coxd::host::logs::init(None);
            let Some(socket) = cox::inspect::socket() else {
                eprintln!("cox: there is no place for the socket of a Cox run from here");
                return ExitCode::from(1);
            };
            match cox::inspect::client::run(&socket, &args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("cox: {error:#}");
                    ExitCode::from(1)
                }
            }
        }
        Mode::PhoneLink { data } => {
            if let Some(data) = &data {
                coxd::host::storage::keep_in(data);
            }
            match coxd::daemon::phone::link() {
                Ok(link) => {
                    print!("{link}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("cox: {error:#}");
                    ExitCode::from(1)
                }
            }
        }
        Mode::StartAtLogin(args) => start_at_login(&args),
        // A page of anyone's, read in a process of its own (see
        // `coxd::kept::raw::page`), which keeps no file.
        Mode::ReadPage(url) => coxd::kept::raw::page::run(&url),
        // In the folder it is started in, with no window and no coxd.
        Mode::Check(args) => coxd::contracts::check::cli::Program::COX.run(&args),
        Mode::Usage => told(app::USAGE),
        Mode::Version => told(app::VERSION),
        Mode::BuildVersion => {
            cox::app::restart::print_version();
            ExitCode::SUCCESS
        }
    }
}

/// Prints `line`, which is all that was asked for.
fn told(line: &str) -> ExitCode {
    println!("{line}");
    ExitCode::SUCCESS
}

/// Tells whether coxd starts as the human logs in, or changes it, as
/// `args`, what follows `--start-at-login`, say.
#[cfg(target_os = "macos")]
fn start_at_login(args: &[String]) -> ExitCode {
    cox::app::login_item::command(args)
}

/// Says how coxd is had to start at login where no launch agent does it.
#[cfg(not(target_os = "macos"))]
fn start_at_login(_args: &[String]) -> ExitCode {
    eprintln!("cox: {}", cox::app::START_AT_LOGIN_ELSEWHERE);
    ExitCode::from(1)
}
