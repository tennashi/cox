//! Development tasks for the Cox workspace, run as `cargo xtask <task>`.

mod cef;
mod flaky;
mod identity;
mod licenses;
mod lint_english;
mod lint_tests;
mod linux;

use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Context, bail};
use xshell::{Shell, cmd};

/// Development tools that `setup` installs, pinned to exact versions so that
/// every machine and CI run the same ones, each with the features it is
/// built with beside its default ones.
const TOOLS: &[(&str, &str, &[&str])] = &[
    // Without `cli`, cargo-about is a library only.
    ("cargo-about", "0.9.3", &["cli"]),
    ("cargo-deny", "0.20.2", &[]),
];

/// The Node.js that CI checks the pages with, which `ci` holds the
/// machine's own to by its major version.
const NODE: &str = include_str!("../../.node-version");

const USAGE: &str = "\
Usage: cargo xtask <task>

Tasks:
    bundle [--release]
            Build Cox and assemble Cox.app, the macOS app bundle, next to
            the executables under target/, with the licenses of what it
            holds in Contents/Resources/licenses
    ci      Run every check that CI runs: format, lint, test, dependencies
            and that the licenses of the crates can be listed. It lints
            and tests the pages' JavaScript with the Biome that `npm ci`
            installs, on a Node.js of the major version .node-version pins
    flaky [<runs>] [-- <cargo test args>...]
            Run the tests <runs> times, 10 unless given, with the cargo
            test args, --workspace unless given, and tell which tests
            failed in how many runs
    identity new <folder> | identity import <folder>
            macOS: make the certificate Cox is signed with, put it in the
            login keychain, and write it into <folder>, a new folder, to
            keep; or put one kept in <folder> in the login keychain
    lint-english
            Check that every file of the repository, and its name, is
            written in English: a test of another language writes its
            characters as escapes
    lint-tests
            Check that no test sleeps or uses the shared temporary folder
            without a comment saying why
    install
            Build Cox for release and install it apart from target/:
            ~/Applications/Cox.app on macOS, ~/.local/bin/cox on Linux,
            with coxd started at login, by launchd or systemd
    run [--headless | --linux | --behind] [--data <dir>] [<scenario> | -- <agent command>...]
            Build Cox and run it with cox-fake-agent playing <scenario>,
            the fake agent's tour unless given, or with <agent command>.
            It keeps what lasts in <dir>, or afresh in target/debug/cox-run.
            --headless runs it on a display of its own (Xvfb, on Linux),
            with no screen; `cox --inspect` asks it how it stands.
            --linux runs it so in a Linux container, through Docker, from
            any machine; <dir> and <scenario> are then the container's,
            which sees the workspace at /src. --behind opens the window
            behind the other apps' windows, without the keyboard's focus
            and, on macOS, without a Dock icon
    setup   Install the pinned development tools that `ci`, `bundle` and
            `install` need
    help    Show this message
";

fn main() -> anyhow::Result<()> {
    let sh = Shell::new()?;
    match env::args().nth(1).as_deref() {
        Some("bundle") => bundle(&sh, &env::args().skip(2).collect::<Vec<_>>()),
        Some("ci") => ci(&sh),
        Some("flaky") => flaky::run(&env::args().skip(2).collect::<Vec<_>>()),
        Some("identity") => identity::run(&sh, &env::args().skip(2).collect::<Vec<_>>()),
        Some("lint-english") => lint_english::run(&sh, &workspace_root()),
        Some("lint-tests") => lint_tests::run(&workspace_root()),
        Some("install") => install(&sh, &env::args().skip(2).collect::<Vec<_>>()),
        Some("run") => run(&sh, &env::args().skip(2).collect::<Vec<_>>()),
        Some("setup") => setup(&sh),
        None | Some("help" | "-h" | "--help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some(task) => {
            eprint!("{USAGE}");
            bail!("unknown task: {task}")
        }
    }
}

/// Runs the checks in order and stops at the first one that fails.
fn ci(sh: &Shell) -> anyhow::Result<()> {
    cmd!(sh, "cargo fmt --all --check").run()?;
    cmd!(
        sh,
        "cargo clippy --workspace --all-targets -- --deny warnings"
    )
    .run()?;
    lint_english::run(sh, &workspace_root())?;
    lint_tests::run(&workspace_root())?;
    let node = cmd!(sh, "node --version")
        .read()
        .context("the pages are checked with Node.js; is it installed?")?;
    if major(&node) != major(NODE) {
        bail!(
            "the pages are checked with Node.js {}, as .node-version says: this one is {node}",
            NODE.trim()
        );
    }
    let biome = workspace_root().join("node_modules/.bin/biome");
    cmd!(sh, "{biome} lint --error-on-warnings")
        .run()
        .context("the lint of the pages failed; if Biome is not installed, run `npm ci`")?;
    cmd!(sh, "cargo test --workspace").run()?;
    // A pattern, which Node.js matches itself: before 26 it takes a folder
    // for a file to run.
    cmd!(
        sh,
        "node --test crates/cox/tests/plugins/**/*.test.js crates/cox-phone-page/tests/*.test.js"
    )
    .run()
    .context("the tests of the pages failed; they need Node.js")?;
    cmd!(sh, "cargo deny check")
        .run()
        .context("cargo-deny failed; if it is not installed, run `cargo xtask setup`")?;
    // Here, so that a dependency whose license cannot be listed fails the
    // checks, not the next release.
    let licenses = sh.create_temp_dir()?;
    licenses::generate_crates(sh, &workspace_root(), &licenses.path().join("crates.txt"))?;
    Ok(())
}

/// The major version of the Node.js that `version` names, as `v26.1.0`
/// or `26.1.0`.
fn major(version: &str) -> Option<&str> {
    let version = version.trim();
    version
        .strip_prefix('v')
        .unwrap_or(version)
        .split('.')
        .next()
        .filter(|major| !major.is_empty())
}

/// The workspace's folder, which holds xtask's.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Installs each tool in `TOOLS`. Cargo skips a tool whose pinned version is
/// already installed.
fn setup(sh: &Shell) -> anyhow::Result<()> {
    for (name, version, features) in TOOLS {
        let spec = format!("{name}@{version}");
        let features = if features.is_empty() {
            Vec::new()
        } else {
            Vec::from(["--features".to_owned(), features.join(",")])
        };
        cmd!(sh, "cargo install --locked {spec} {features...}").run()?;
    }
    Ok(())
}

/// The name the app, its executable and its helpers go by. CEF finds the
/// helpers from the executable's name, so the three agree.
const APP: &str = "Cox";
const BUNDLE_ID: &str = "com.github.tennashi.cox";
/// What systemd knows coxd by, as `systemctl --user status <unit>`.
const COXD_UNIT: &str = "coxd.service";
/// What CEF appends to the app's name for each kind of helper process,
/// paired with what the bundle identifier gets.
const HELPERS: &[(&str, &str)] = &[
    ("", "helper"),
    (" (GPU)", "helper.gpu"),
    (" (Renderer)", "helper.renderer"),
    (" (Plugin)", "helper.plugin"),
    (" (Alerts)", "helper.alerts"),
];
const FRAMEWORK: &str = "Chromium Embedded Framework.framework";
/// The app's icon, drawn as an SVG, which `assemble` renders into
/// `Contents/Resources/Cox.icns`.
const ICON: &str = include_str!("../../crates/coxd/assets/app-icon.svg");
/// The images an `.icns` holds, each a PNG: the type macOS knows it by,
/// and its width in pixels, the largest first, since a reader that parses
/// the file itself may take the first image for the icon. The types of
/// 16 and 32 points at 1x are left out, and macOS draws those sizes from
/// the images at 2x: it draws a PNG in `icp4` or `icp5` as noise, and
/// what `ic04` or `ic05` holds small, on a grey plate.
const ICNS_IMAGES: &[(&[u8; 4], u16)] = &[
    (b"ic10", 1024),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic07", 128),
    (b"ic12", 64),
    (b"ic11", 32),
];

/// Builds `cox` and `cox-helper`, then lays them out with CEF the way
/// macOS and CEF expect: the framework under `Contents/Frameworks`, and
/// one helper app beside it for each kind of process CEF starts.
fn bundle(sh: &Shell, args: &[String]) -> anyhow::Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("bundle assembles the macOS app; run it on a Mac");
    }
    let release = match args {
        [] => false,
        [flag] if flag == "--release" => true,
        _ => bail!("usage: cargo xtask bundle [--release]"),
    };
    let app = assemble(sh, &build(sh, release)?, Purpose::HandOn)?;
    println!(
        "Run Cox as {}",
        app.join("Contents/MacOS").join(APP).display()
    );
    Ok(())
}

/// What an app is assembled for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// To hand on, as a release or an installed Cox: it carries the
    /// licenses of what it holds.
    HandOn,
    /// To run where it was built. It carries no licenses: listing the
    /// crates' takes most of a minute.
    Run,
}

/// Lays out `Cox.app` next to the executables of `build`, and answers
/// where it is.
fn assemble(sh: &Shell, build: &Build, purpose: Purpose) -> anyhow::Result<PathBuf> {
    let app = build
        .cox
        .parent()
        .context("the executable is in a directory")?
        .join(format!("{APP}.app"));
    sh.remove_path(&app)?;
    let contents = app.join("Contents");
    let frameworks = contents.join("Frameworks");
    sh.create_dir(&frameworks)?;
    sh.write_file(
        contents.join("Info.plist"),
        info_plist(APP, BUNDLE_ID, false),
    )?;
    sh.create_dir(contents.join("MacOS"))?;
    sh.copy_file(&build.cox, contents.join("MacOS").join(APP))?;
    sh.create_dir(contents.join("Resources"))?;
    fs::write(
        contents.join("Resources").join(format!("{APP}.icns")),
        icns(ICON)?,
    )?;
    if purpose == Purpose::HandOn {
        licenses::put(
            sh,
            &workspace_root(),
            &build.cef_dir,
            &contents.join("Resources/licenses"),
        )?;
    }

    let framework = build.cef_dir.join(FRAMEWORK);
    // cp keeps what the framework is made of (links, modes) as it is.
    cmd!(sh, "cp -R {framework} {frameworks}/").run()?;

    for (suffix, id) in HELPERS {
        let name = format!("{APP} Helper{suffix}");
        let contents = frameworks.join(format!("{name}.app")).join("Contents");
        sh.create_dir(&contents)?;
        sh.write_file(
            contents.join("Info.plist"),
            info_plist(&name, &format!("{BUNDLE_ID}.{id}"), true),
        )?;
        sh.create_dir(contents.join("MacOS"))?;
        sh.copy_file(&build.helper, contents.join("MacOS").join(&name))?;
    }
    // The linker signs only the executables, each under a name of its own;
    // macOS lets an app post notifications only once it is signed as a
    // bundle, under the bundle's identifier.
    let identity = signing_identity(sh);
    cmd!(sh, "codesign --force --deep --sign {identity} {app}").run()?;
    Ok(app)
}

/// What to sign Cox with: `COX_SIGNING_IDENTITY` if set, or else the
/// certificate `cargo xtask identity` makes, if the login keychain has it,
/// or else `-`, ad hoc. macOS keeps what the human allowed an app, as to
/// record the screen, for the app it knows by its signature: by the
/// certificate and the bundle's identifier for an app signed with one, but
/// by the build's very hash for one signed ad hoc, which each build
/// changes, so that each asks again.
fn signing_identity(sh: &Shell) -> String {
    if let Ok(identity) = env::var("COX_SIGNING_IDENTITY")
        && !identity.is_empty()
    {
        return identity;
    }
    if let Some(hash) = identity::login_keychain()
        .ok()
        .and_then(|keychain| identity::find(sh, &keychain))
    {
        return hash;
    }
    println!(
        "Signing ad hoc: macOS asks again for what it allowed the last build. \
         Run `cargo xtask identity new <folder>` to sign with a certificate of {:?}.",
        identity::NAME
    );
    "-".to_owned()
}

/// What Cox needs of the CEF distribution on Linux when it runs: CEF and
/// the libraries it loads, and its resources. Not CEF's `libvulkan.so.1`,
/// which `cox` must not find (see `crates/cox/build.rs`), nor its sandbox,
/// which Cox runs without there (see `NO_SANDBOX` in `cox-browser`).
const CEF_ON_LINUX: &[&str] = &[
    "libcef.so",
    "libEGL.so",
    "libGLESv2.so",
    "libvk_swiftshader.so",
    "vk_swiftshader_icd.json",
    "icudtl.dat",
    "v8_context_snapshot.bin",
    "chrome_100_percent.pak",
    "chrome_200_percent.pak",
    "resources.pak",
    "locales",
];

/// Builds Cox for release and installs it where the Cox in use runs from,
/// apart from `target/`, so that building and trying Cox leaves it be:
/// `~/Applications/Cox.app` on macOS, and on Linux `~/.local/bin/cox`
/// with CEF in `~/.local/lib/cox`, where `cox` looks for it first.
///
/// A Cox already running there keeps running; it runs the new version
/// once it is started again.
fn install(sh: &Shell, args: &[String]) -> anyhow::Result<()> {
    if !cfg!(any(target_os = "linux", target_os = "macos")) {
        bail!("install knows where Cox goes on macOS and Linux only");
    }
    if !args.is_empty() {
        bail!("usage: cargo xtask install");
    }
    let home = PathBuf::from(env::var_os("HOME").context("HOME is set")?);
    let build = build(sh, true)?;
    let installed = if cfg!(target_os = "macos") {
        let app = assemble(sh, &build, Purpose::HandOn)?;
        let applications = home.join("Applications");
        sh.create_dir(&applications)?;
        let installed = applications.join(format!("{APP}.app"));
        // cp keeps what the framework is made of, as `assemble` does.
        replace(sh, &installed, |staged| {
            Ok(cmd!(sh, "cp -R {app} {staged}").run()?)
        })?;
        installed.join("Contents/MacOS").join(APP)
    } else {
        replace(sh, &home.join(".local/lib/cox"), |staged| {
            sh.create_dir(staged)?;
            for name in CEF_ON_LINUX {
                let file = build.cef_dir.join(name);
                cmd!(sh, "cp -R {file} {staged}/").run()?;
            }
            Ok(())
        })?;
        let bin = home.join(".local/bin");
        sh.create_dir(&bin)?;
        let installed = bin.join("cox");
        replace(sh, &installed, |staged| {
            Ok(sh.copy_file(&build.cox, staged)?)
        })?;
        installed
    };
    start_at_login(sh, &home, &installed)?;
    println!("Run Cox as {}", installed.display());
    Ok(())
}

/// Has coxd, as the Cox at `installed` runs it, start as the human logs
/// in, so that the chats and the schedules run without a window having
/// opened first: on Linux, a user unit of systemd, which starts at the
/// next login, and does not start coxd again when it stops, as when a
/// window has an outdated one stop, since the window starts the new one
/// itself. On macOS, coxd starts at login only once the human turns that
/// on, in Cox's settings or with `cox --start-at-login on`.
fn start_at_login(sh: &Shell, home: &Path, installed: &Path) -> anyhow::Result<()> {
    if cfg!(target_os = "macos") {
        // The human turns it on, which writes the launch agent (see
        // `cox::app::login_item`).
        println!(
            "coxd does not start at login unless you turn that on: in Cox's settings, or with \
             `{} --start-at-login on`",
            installed.display()
        );
        return Ok(());
    }
    let units = home.join(".config/systemd/user");
    sh.create_dir(&units)?;
    let unit = units.join(COXD_UNIT);
    sh.write_file(&unit, user_unit(installed))?;
    let enabled = cmd!(sh, "systemctl --user daemon-reload")
        .run()
        .and_then(|()| cmd!(sh, "systemctl --user enable {COXD_UNIT}").run());
    match enabled {
        Ok(()) => println!("coxd starts at login, as {}", unit.display()),
        Err(error) => println!(
            "coxd does not start at login, as systemd's user manager did not take {}: {error}",
            unit.display()
        ),
    }
    Ok(())
}

/// The unit of systemd's user manager that starts coxd, of the Cox at
/// `cox`, as the human logs in.
fn user_unit(cox: &Path) -> String {
    let cox = cox
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!(
        "[Unit]\n\
         Description=coxd, which runs Cox's chats\n\
         \n\
         [Service]\n\
         ExecStart=\"{cox}\" --daemon\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

/// What `run` is asked for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Run {
    headless: bool,
    linux: bool,
    behind: bool,
    data: Option<PathBuf>,
    /// The scenario the fake agent plays, when no agent is given.
    scenario: Option<PathBuf>,
    /// The agent to run, and its arguments, in place of the fake one.
    agent: Vec<String>,
}

impl Run {
    fn parse(args: &[String]) -> anyhow::Result<Self> {
        let mut run = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--headless" => run.headless = true,
                "--linux" => run.linux = true,
                "--behind" => run.behind = true,
                "--data" => {
                    run.data = Some(args.next().context("--data names a directory")?.into());
                }
                "--" => {
                    run.agent = args.by_ref().cloned().collect();
                    if run.agent.is_empty() {
                        bail!("-- is followed by the agent's command");
                    }
                }
                flag if flag.starts_with("--") => bail!("run has no {flag}"),
                scenario if run.scenario.is_none() => run.scenario = Some(scenario.into()),
                _ => bail!("run plays one scenario"),
            }
        }
        if run.scenario.is_some() && !run.agent.is_empty() {
            bail!("run plays a scenario or runs an agent, not both");
        }
        Ok(run)
    }
}

/// The variable that says what Cox keeps in the file of a run.
const COX_LOG: &str = "COX_LOG";

/// What [`COX_LOG`] asks for to keep the messages between Cox and an
/// agent too, which a run keeps only when asked: `coxd::host::logs::WITH_MESSAGES`.
/// A run of [`run`] is for debugging, in a data folder of its own.
const WITH_MESSAGES: &str = "info,cox=debug";

/// Builds Cox and runs it as `args` ask (see [`USAGE`]) until it quits.
fn run(sh: &Shell, args: &[String]) -> anyhow::Result<()> {
    let asked = Run::parse(args)?;
    if asked.linux {
        let (own, agent) = args.split_at(
            args.iter()
                .position(|arg| arg == "--")
                .unwrap_or(args.len()),
        );
        let passed: Vec<String> = own
            .iter()
            .filter(|&arg| arg != "--linux" && arg != "--headless")
            .chain(agent)
            .cloned()
            .collect();
        return linux::run(sh, &workspace_root(), &passed);
    }
    if asked.headless && !cfg!(target_os = "linux") {
        bail!("--headless runs Cox on Xvfb, which is for Linux");
    }
    let agent = if asked.agent.is_empty() {
        let scenario = asked
            .scenario
            .unwrap_or_else(|| PathBuf::from("crates/cox-fake-agent/scenarios/tour.json"));
        let scenario = std::path::absolute(&scenario)?;
        if !scenario.is_file() {
            bail!("there is no scenario {}", scenario.display());
        }
        cmd!(sh, "cargo build --bin cox-fake-agent").run()?;
        Vec::from([String::new(), scenario.display().to_string()])
    } else {
        asked.agent
    };
    let build = build(sh, false)?;
    let debug = build
        .cox
        .parent()
        .context("the executable is in a directory")?;
    let mut agent = agent;
    if agent[0].is_empty() {
        agent[0] = debug.join("cox-fake-agent").display().to_string();
    }
    let cox = if cfg!(target_os = "macos") {
        assemble(sh, &build, Purpose::Run)?
            .join("Contents/MacOS")
            .join(APP)
    } else {
        build.cox.clone()
    };
    let data = if let Some(data) = asked.data {
        std::path::absolute(data)?
    } else {
        let data = debug.join("cox-run");
        sh.remove_path(&data)?;
        data
    };
    // Cox's own chats work in a folder of the run's, kept as the
    // settings screen keeps it, which the human can change from there.
    let settings = data.join("settings.json");
    if !sh.path_exists(&settings) {
        let home = data.join("home");
        sh.create_dir(&home)?;
        let home = serde_json::json!({ "home": home });
        sh.write_file(&settings, format!("{home:#}\n"))?;
    }
    let display = if asked.headless {
        Some(Display::start()?)
    } else {
        None
    };
    println!("Cox keeps what lasts in {}", data.display());
    println!("What it does is kept in {}", data.join("logs").display());
    println!(
        "Ask it how it stands, and drive it: {} --data {} --inspect [state | screenshot | key | type | click | action]",
        cox.display(),
        data.display()
    );
    if let Some(display) = &display {
        println!("It runs on DISPLAY={}", display.name);
    }
    let behind = asked.behind.then_some("--behind");
    // A run from here is one to debug: it answers `cox --inspect`, which
    // a Cox opened any other way does not.
    let mut cox = cmd!(
        sh,
        "{cox} --data {data} --inspectable {behind...} {agent...}"
    );
    if env::var_os(COX_LOG).is_none() {
        cox = cox.env(COX_LOG, WITH_MESSAGES);
    }
    if let Some(display) = &display {
        cox = cox.env("DISPLAY", &display.name);
    }
    cox.run()?;
    Ok(())
}

/// A display of Cox's own, which Xvfb draws in memory, until dropped.
struct Display {
    name: String,
    xvfb: std::process::Child,
}

impl Display {
    /// Starts Xvfb on the first display no other server has.
    fn start() -> anyhow::Result<Self> {
        let number = (99..200)
            .find(|number| {
                !Path::new(&format!("/tmp/.X11-unix/X{number}")).exists()
                    && !Path::new(&format!("/tmp/.X{number}-lock")).exists()
            })
            .context("every display up to :199 is taken")?;
        let name = format!(":{number}");
        let xvfb = std::process::Command::new("Xvfb")
            .args([
                name.as_str(),
                "-screen",
                "0",
                "1400x900x24",
                "-nolisten",
                "tcp",
                // Gone with its last client, Cox, however xtask ends.
                "-terminate",
            ])
            .spawn()
            .context("cannot start Xvfb; is it installed (apt-get install xvfb)?")?;
        let display = Self { name, xvfb };
        let socket = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
        for _ in 0..100 {
            if socket.exists() {
                return Ok(display);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        bail!("Xvfb did not start on {}", display.name)
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.xvfb.kill();
        let _ = self.xvfb.wait();
    }
}

/// Puts what `make` makes at `path`, in place of what is there. `make`
/// makes it beside `path`, so `path` holds either the old one or the new
/// one, whole, all but for a moment.
fn replace(
    sh: &Shell,
    path: &Path,
    make: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let name = path
        .file_name()
        .context("the path ends in a name")?
        .to_string_lossy();
    let staged = path.with_file_name(format!(".{name}.new"));
    let old = path.with_file_name(format!(".{name}.old"));
    sh.remove_path(&staged)?;
    sh.remove_path(&old)?;
    make(&staged)?;
    if sh.path_exists(path) {
        fs::rename(path, &old)?;
    }
    fs::rename(&staged, path)?;
    sh.remove_path(&old)?;
    Ok(())
}

/// Builds `cox` and `cox-helper`, for release or not. A release is built
/// from the dependencies `Cargo.lock` names, and with the CEF whose
/// SHA-256 [`cef`] keeps, unless `CEF_PATH` names another already.
fn build(sh: &Shell, release: bool) -> anyhow::Result<Build> {
    let profile: &[&str] = if release {
        &["--release", "--locked"]
    } else {
        &[]
    };
    // cargo's JSON output says where the executables went, and where
    // cef-dll-sys's build found the CEF distribution.
    let mut cargo = cmd!(
        sh,
        "cargo build --bin cox --bin cox-helper {profile...} --message-format=json-render-diagnostics"
    );
    if release {
        // Empty, it would still keep cef-dll-sys's build from the CEF
        // checked here.
        if let Some(given) = env::var_os("CEF_PATH").filter(|given| !given.is_empty()) {
            println!(
                "Building with the CEF that CEF_PATH names, {}, unchecked",
                Path::new(&given).display()
            );
        } else {
            cargo = cargo.env(
                "CEF_PATH",
                cef::checked(&workspace_root(), &target_dir(sh)?)?,
            );
        }
    }
    Build::parse(&cargo.read()?)
}

/// Where cargo puts what it builds of the workspace.
fn target_dir(sh: &Shell) -> anyhow::Result<PathBuf> {
    let metadata = cmd!(sh, "cargo metadata --no-deps --format-version 1").read()?;
    let metadata: serde_json::Value = serde_json::from_str(&metadata)?;
    metadata["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .context("cargo metadata says where the target directory is")
}

/// What `cargo build --message-format=json` said that `bundle` needs.
struct Build {
    cox: PathBuf,
    helper: PathBuf,
    cef_dir: PathBuf,
}

impl Build {
    fn parse(messages: &str) -> anyhow::Result<Self> {
        let mut cox = None;
        let mut helper = None;
        let mut cef_dir = None;
        for line in messages.lines() {
            let message: serde_json::Value = serde_json::from_str(line)?;
            match message["reason"].as_str() {
                Some("compiler-artifact") => {
                    let Some(executable) = message["executable"].as_str() else {
                        continue;
                    };
                    match message["target"]["name"].as_str() {
                        Some("cox") => cox = Some(PathBuf::from(executable)),
                        Some("cox-helper") => helper = Some(PathBuf::from(executable)),
                        _ => {}
                    }
                }
                Some("build-script-executed")
                    if message["package_id"]
                        .as_str()
                        .is_some_and(|id| id.contains("cef-dll-sys")) =>
                {
                    // The build script's `cargo::metadata=CEF_DIR=...` is for
                    // other build scripts and not in the message, but it also
                    // makes the distribution a library search path.
                    let paths = message["linked_paths"]
                        .as_array()
                        .context("linked_paths is a list")?;
                    cef_dir = paths
                        .iter()
                        .filter_map(|path| path.as_str()?.strip_prefix("native="))
                        .map(PathBuf::from)
                        .find(|path| {
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .is_some_and(|name| name.starts_with("cef_"))
                        });
                }
                _ => {}
            }
        }
        Ok(Self {
            cox: cox.context("cargo built cox")?,
            helper: helper.context("cargo built cox-helper")?,
            cef_dir: cef_dir.context("cef-dll-sys's build said where CEF is")?,
        })
    }
}

/// Renders `svg` at each size of `ICNS_IMAGES`, and answers the `.icns`
/// that holds them: `icns` and its length, then each image as its type,
/// its length and the PNG, every length counting its own header.
fn icns(svg: &str) -> anyhow::Result<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
    let mut images = Vec::new();
    for (kind, size) in ICNS_IMAGES {
        let mut pixmap = tiny_skia::Pixmap::new(u32::from(*size), u32::from(*size))
            .context("an icon's size is not zero")?;
        let scale = f32::from(*size) / tree.size().width();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let png = pixmap.encode_png()?;
        images.extend_from_slice(*kind);
        images.extend_from_slice(&u32::try_from(png.len() + 8)?.to_be_bytes());
        images.extend_from_slice(&png);
    }
    let mut icns = b"icns".to_vec();
    icns.extend_from_slice(&u32::try_from(images.len() + 8)?.to_be_bytes());
    icns.extend_from_slice(&images);
    Ok(icns)
}

/// What the app's `Info.plist` says each thing macOS guards is used for,
/// which macOS shows as it asks the human whether Cox may use it. macOS
/// ends an app that reaches for one of them with nothing said, rather
/// than refuse it, and the stage's Chromium reaches for them as pages ask:
/// for Bluetooth as soon as a page asks for a passkey, to look for a phone
/// nearby. Chromium does so in the app's own process or in a helper, and
/// macOS holds the app responsible for its helpers, so the app's
/// `Info.plist` alone says them, as Chrome's does.
const USAGES: &[(&str, &str)] = &[
    (
        "NSAudioCaptureUsageDescription",
        "A page on the stage asks to record this Mac's sound.",
    ),
    (
        "NSBluetoothAlwaysUsageDescription",
        "A page on the stage asks for a Bluetooth device, as a phone nearby to sign in with a passkey.",
    ),
    (
        "NSBluetoothPeripheralUsageDescription",
        "A page on the stage asks for a Bluetooth device, as a phone nearby to sign in with a passkey.",
    ),
    (
        "NSCameraUsageDescription",
        "A page on the stage asks for the camera.",
    ),
    (
        "NSLocalNetworkUsageDescription",
        "A page on the stage asks for a device on the local network.",
    ),
    (
        "NSLocationUsageDescription",
        "A page on the stage asks where this Mac is.",
    ),
    (
        "NSMicrophoneUsageDescription",
        "A page on the stage asks for the microphone.",
    ),
];

/// The `Info.plist` of the app, with its icon and what it uses the things
/// macOS guards for ([`USAGES`]), or of a helper, which
/// stays out of the Dock instead. `MallocNanoZone` is what Chromium's own bundle sets: its
/// allocator does not get on with macOS's nano zone.
fn info_plist(name: &str, identifier: &str, helper: bool) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let usages: Vec<String> = if helper { &[] } else { USAGES }
        .iter()
        .map(|(key, usage)| format!("\n\t<key>{key}</key>\n\t<string>{usage}</string>"))
        .collect();
    let usages = usages.concat();
    let ui_element = if helper {
        "\n\t<key>LSUIElement</key>\n\t<true/>"
    } else {
        ""
    };
    let icon = if helper {
        String::new()
    } else {
        format!("\n\t<key>CFBundleIconFile</key>\n\t<string>{APP}</string>")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleExecutable</key>
	<string>{name}</string>{icon}
	<key>CFBundleIdentifier</key>
	<string>{identifier}</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>{name}</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>{version}</string>
	<key>CFBundleVersion</key>
	<string>{version}</string>
	<key>LSEnvironment</key>
	<dict>
		<key>MallocNanoZone</key>
		<string>0</string>
	</dict>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>{usages}
	<key>NSSupportsAutomaticGraphicsSwitching</key>
	<true/>{ui_element}
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Map, Value};
    use xshell::Shell;

    use super::{
        APP, Build, ICNS_IMAGES, ICON, NODE, Run, icns, info_plist, major, replace, user_unit,
    };

    /// The property list `text` says, as JSON: a dictionary as an object,
    /// an array as an array, a string as a string, and true and false.
    fn plist(text: &str) -> Value {
        fn value(node: roxmltree::Node) -> Value {
            let elements = || node.children().filter(roxmltree::Node::is_element);
            match node.tag_name().name() {
                "dict" => {
                    let mut dict = Map::new();
                    let mut children = elements();
                    while let (Some(key), Some(item)) = (children.next(), children.next()) {
                        assert_eq!(key.tag_name().name(), "key", "a dict alternates keys");
                        dict.insert(key.text().unwrap_or_default().to_owned(), value(item));
                    }
                    Value::Object(dict)
                }
                "array" => Value::Array(elements().map(value).collect()),
                "string" => Value::from(node.text().unwrap_or_default()),
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                other => panic!("the property list has no {other}"),
            }
        }
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..roxmltree::ParsingOptions::default()
        };
        let document = roxmltree::Document::parse_with_options(text, options).unwrap();
        let root = document.root_element();
        assert_eq!(root.tag_name().name(), "plist");
        value(root.children().find(roxmltree::Node::is_element).unwrap())
    }

    #[test]
    fn the_user_unit_starts_the_installed_coxd_at_login() {
        let unit = user_unit(Path::new("/home/me/.local/bin/cox"));
        assert!(unit.contains("\nExecStart=\"/home/me/.local/bin/cox\" --daemon\n"));
        assert!(unit.ends_with("[Install]\nWantedBy=default.target\n"));
    }

    #[test]
    fn the_user_unit_quotes_a_cox_whose_path_has_quotes() {
        let unit = user_unit(Path::new(r#"/home/me/a "b" \c/cox"#));
        assert!(
            unit.contains(r#"ExecStart="/home/me/a \"b\" \\c/cox" --daemon"#),
            "{unit}"
        );
    }

    #[test]
    fn the_app_has_its_icon_and_shows_in_the_dock() {
        let app = plist(&info_plist(APP, "com.example.cox", false));
        assert_eq!(app["CFBundleExecutable"], APP);
        assert_eq!(app["CFBundleIdentifier"], "com.example.cox");
        assert_eq!(app["CFBundleIconFile"], APP);
        assert_eq!(app["CFBundleShortVersionString"], env!("CARGO_PKG_VERSION"));
        assert_eq!(app.get("LSUIElement"), None);
    }

    #[test]
    fn a_helper_stays_out_of_the_dock_with_no_icon() {
        let helper = plist(&info_plist("Cox Helper", "com.example.cox.helper", true));
        assert_eq!(helper["CFBundleExecutable"], "Cox Helper");
        assert_eq!(helper["LSUIElement"], true);
        assert_eq!(helper.get("CFBundleIconFile"), None);
    }

    #[test]
    fn the_app_says_what_it_uses_each_thing_macos_guards_for() {
        let app = plist(&info_plist(APP, "com.example.cox", false));
        for key in [
            "NSAudioCaptureUsageDescription",
            "NSBluetoothAlwaysUsageDescription",
            "NSBluetoothPeripheralUsageDescription",
            "NSCameraUsageDescription",
            "NSLocalNetworkUsageDescription",
            "NSLocationUsageDescription",
            "NSMicrophoneUsageDescription",
        ] {
            let usage = app[key].as_str().unwrap_or_else(|| panic!("no {key}"));
            assert!(!usage.is_empty(), "{key} says nothing");
        }
    }

    #[test]
    fn a_helper_leaves_what_it_uses_to_the_app() {
        let helper = plist(&info_plist("Cox Helper", "com.example.cox.helper", true));
        let usages: Vec<_> = helper
            .as_object()
            .unwrap()
            .keys()
            .filter(|key| key.ends_with("UsageDescription"))
            .collect();
        assert!(usages.is_empty(), "{usages:?}");
    }

    #[test]
    fn the_app_and_its_helpers_run_without_the_nano_zone() {
        for helper in [false, true] {
            let info = plist(&info_plist(APP, "com.example.cox", helper));
            assert_eq!(info["LSEnvironment"]["MallocNanoZone"], "0");
        }
    }

    #[test]
    fn replace_puts_what_is_made_where_nothing_was() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        let path = folder.path().join("Cox.app");

        replace(&sh, &path, |staged| Ok(std::fs::write(staged, "new")?)).unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(names(folder.path()), ["Cox.app"]);
    }

    #[test]
    fn replace_puts_what_is_made_in_place_of_what_was_there() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        let path = folder.path().join("Cox.app");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("old"), "").unwrap();

        replace(&sh, &path, |staged| {
            std::fs::create_dir(staged)?;
            Ok(std::fs::write(staged.join("new"), "")?)
        })
        .unwrap();

        assert_eq!(names(&path), ["new"]);
        assert_eq!(names(folder.path()), ["Cox.app"]);
    }

    #[test]
    fn replace_leaves_what_was_there_when_making_fails() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        let path = folder.path().join("Cox.app");
        std::fs::write(&path, "old").unwrap();

        let replaced = replace(&sh, &path, |_| anyhow::bail!("the build failed"));

        assert!(replaced.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
    }

    /// The names in the folder `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The type and the width of each image of `icns`, read from its
    /// bytes, once it has checked that every image is a square PNG and
    /// that the lengths add up to the file's.
    fn checked_images(icns: &[u8]) -> Vec<([u8; 4], u16)> {
        assert_eq!(&icns[..4], b"icns");
        let length = |at: usize| u32::from_be_bytes(icns[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(length(4), icns.len());
        let mut images = Vec::new();
        let mut at = 8;
        while at < icns.len() {
            let png = &icns[at + 8..at + length(at + 4)];
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            // The width and the height, in the PNG's IHDR chunk.
            assert_eq!(png[16..18], [0, 0]);
            assert_eq!(png[16..20], png[20..24]);
            images.push((
                icns[at..at + 4].try_into().unwrap(),
                u16::from_be_bytes(png[18..20].try_into().unwrap()),
            ));
            at += length(at + 4);
        }
        assert_eq!(at, icns.len());
        images
    }

    #[test]
    fn the_icon_is_an_icns_of_every_image() {
        let expected: Vec<([u8; 4], u16)> = ICNS_IMAGES
            .iter()
            .map(|(kind, width)| (**kind, *width))
            .collect();
        assert_eq!(checked_images(&icns(ICON).unwrap()), expected);
    }

    #[test]
    fn the_icon_starts_with_its_largest_image() {
        let widths: Vec<u16> = checked_images(&icns(ICON).unwrap())
            .iter()
            .map(|(_, width)| *width)
            .collect();
        assert_eq!(widths.first(), widths.iter().max());
    }

    #[test]
    fn the_icon_has_no_image_of_a_type_macos_draws_wrong() {
        for (kind, _) in checked_images(&icns(ICON).unwrap()) {
            assert!(
                ![*b"icp4", *b"icp5", *b"ic04", *b"ic05"].contains(&kind),
                "{}",
                String::from_utf8_lossy(&kind)
            );
        }
    }

    #[test]
    fn the_build_is_read_from_cargo_messages() {
        let messages = concat!(
            r#"{"reason":"compiler-artifact","target":{"name":"cox"},"executable":null}"#,
            "\n",
            r#"{"reason":"build-script-executed","package_id":"registry+https://github.com/rust-lang/crates.io-index#cef-dll-sys@152.3.0+152.0.6","linked_paths":["native=/wrapper/build/libcef_dll_wrapper","native=/cef/cef_macos_aarch64"],"env":[]}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"cox-helper"},"executable":"/target/debug/cox-helper"}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"cox"},"executable":"/target/debug/cox"}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
        );
        let build = Build::parse(messages).unwrap();
        assert_eq!(build.cox.to_str(), Some("/target/debug/cox"));
        assert_eq!(build.helper.to_str(), Some("/target/debug/cox-helper"));
        assert_eq!(build.cef_dir.to_str(), Some("/cef/cef_macos_aarch64"));
    }

    #[test]
    fn a_build_without_cef_is_refused() {
        let messages = r#"{"reason":"compiler-artifact","target":{"name":"cox"},"executable":"/target/debug/cox"}"#;
        assert!(Build::parse(messages).is_err());
    }

    fn parse(args: &[&str]) -> anyhow::Result<Run> {
        Run::parse(&args.iter().map(|&arg| arg.to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn run_with_nothing_asked_runs_cox_as_it_is() {
        assert_eq!(parse(&[]).unwrap(), Run::default());
    }

    #[test]
    fn run_takes_a_scenario_a_data_folder_and_headless() {
        assert_eq!(
            parse(&["--headless", "--data", "d", "s.json"]).unwrap(),
            Run {
                headless: true,
                linux: false,
                behind: false,
                data: Some("d".into()),
                scenario: Some("s.json".into()),
                agent: Vec::new(),
            }
        );
    }

    #[test]
    fn a_node_is_held_to_the_major_version_pinned() {
        assert_eq!(major("v26.13.1\n"), Some("26"));
        assert_eq!(major("26.15.1\n"), Some("26"));
        assert_ne!(major("v24.24.0"), major("v26.13.1"));
        assert_eq!(major(""), None);
        assert!(major(NODE).is_some(), "{NODE:?}");
    }

    #[test]
    fn run_takes_behind() {
        assert!(parse(&["--behind"]).unwrap().behind);
    }

    #[test]
    fn run_takes_linux() {
        assert!(parse(&["--linux", "s.json"]).unwrap().linux);
    }

    #[test]
    fn run_takes_the_agent_and_its_arguments_after_a_double_dash() {
        assert_eq!(
            parse(&["--", "npx", "--yes", "agent"]).unwrap().agent,
            ["npx", "--yes", "agent"]
        );
    }

    #[test]
    fn run_refuses_a_scenario_and_an_agent_together() {
        assert!(parse(&["s.json", "--", "agent"]).is_err());
    }

    #[test]
    fn run_refuses_what_it_cannot_take() {
        for args in [&["a.json", "b.json"][..], &["--data"], &["--fast"], &["--"]] {
            assert!(parse(args).is_err(), "run refuses {args:?}");
        }
    }
}
