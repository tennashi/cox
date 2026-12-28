# Contributing

## Setting up

You need:

- Rust, as [rustup](https://rustup.rs) installs it: it takes the version
  `rust-toolchain.toml` pins.
- On Linux, the system libraries, and `cmake`, `ninja` and a C++
  compiler for CEF's wrapper (Debian and Ubuntu package names):

  ```sh
  sudo apt-get install libvulkan-dev libwayland-dev libx11-xcb-dev libxkbcommon-dev libxkbcommon-x11-dev \
    cmake ninja-build g++
  ```

- On macOS, the Command Line Tools, `cmake` and `ninja`:

  ```sh
  xcode-select --install
  brew install cmake ninja
  ```

- Node.js, of the major version `.node-version` pins, which runs the
  lint and the tests of the pages' JavaScript in `cargo xtask ci`, and a
  real agent with `npx`.

Then:

1. Install the tools `cargo xtask ci` runs: those Cargo builds, and
   [Biome](https://biomejs.dev), which lints the JavaScript as
   `biome.jsonc` says:

   ```sh
   cargo xtask setup
   npm ci
   ```

2. On a Mac, make a signing certificate, or macOS asks for its
   permissions (such as recording the screen) again after every build:

   ```sh
   cargo xtask identity new <folder>
   ```

   It puts the certificate in the login keychain and writes it into
   `<folder>`. To sign with the same certificate on another Mac, run
   `cargo xtask identity import <folder>` there. To sign with another
   certificate, name it in `COX_SIGNING_IDENTITY`.

3. Build Cox and run it with [the fake agent](#the-fake-agent). The first
   build downloads CEF (Chromium), about 200 MB.

   ```sh
   cargo xtask run
   ```

`cargo xtask help` lists the other development tasks.

## Investigating

### The fake agent

`cargo xtask run` runs Cox with `cox-fake-agent`, which plays a
scenario: a JSON file of what the agent does in each turn, such as the
[tour](crates/cox-fake-agent/scenarios/tour.json) it plays by default.
What a scenario can say is in the doc comment of
[`scenario.rs`](crates/cox-fake-agent/src/scenario.rs). To run a real
agent instead, give its command after `--`:

```sh
cargo xtask run -- npx -y @agentclientprotocol/claude-agent-acp
```

The agent starts in its chat's folder, not in the folder Cox was started
in, so give a file among its arguments by an absolute path. Its program
may be a relative path: Cox reads it from the folder it was started in.

Cox keeps its data in `target/debug/cox-run`, apart from the Cox you use.

To make a scenario from a real run, run:

```sh
cox-fake-agent --from-log <run> [--chat <id>]
```

with a run's [log file](#logs) and the chat's number. The run has to
keep the messages between Cox and the agent, as one of `cargo xtask run`
does.

### Without a screen (Linux)

1. Install Xvfb, a software Vulkan driver, `xdotool` and ImageMagick:

   ```sh
   sudo apt-get install xvfb mesa-vulkan-drivers xdotool imagemagick
   ```

2. Run Cox on a display of its own:

   ```sh
   cargo xtask run --headless
   ```

3. Drive it and look at it with [`cox --inspect`](#inspecting-a-running-cox):

   ```sh
   target/debug/cox --data target/debug/cox-run --inspect key ctrl-n
   target/debug/cox --data target/debug/cox-run --inspect type 'hello'
   target/debug/cox --data target/debug/cox-run --inspect key enter
   target/debug/cox --data target/debug/cox-run --inspect state
   target/debug/cox --data target/debug/cox-run --inspect screenshot shot.png
   ```

### In a Linux container

From a Mac, or any machine with Docker, run Cox the same way in a Linux
container that has all of the above:

```sh
cargo xtask run --linux
```

It names the container it runs in, as `cox-linux-<hash>`, one for each
worktree. Drive Cox there, with the paths the container sees:

```sh
docker exec cox-linux-<hash> /target/debug/cox --data /target/debug/cox-run --inspect state
```

The container sees the workspace at `/src`, so `--data` and a scenario
are paths in it, and a screenshot saved under `/src` lands in the
workspace. Its build is kept in Docker volumes named `cox-linux-*`,
apart from `target/`.

### With the fake Android emulator

1. Build the fake emulator and lay it out as an Android SDK:

   ```sh
   cargo build --bin cox-fake-emulator
   mkdir -p target/debug/fake-android-sdk/emulator
   ln -sf ../../cox-fake-emulator target/debug/fake-android-sdk/emulator/emulator
   ```

2. Point Cox at it, and make a device, "Fake Phone":

   ```sh
   export ANDROID_HOME=$PWD/target/debug/fake-android-sdk
   export ANDROID_AVD_HOME=$PWD/target/debug/fake-android-avd
   target/debug/cox-fake-emulator --make-avd
   ```

3. Run Cox in the same shell:

   ```sh
   cargo xtask run --headless
   ```

### Inspecting a running Cox

```sh
cox [--data <dir>] --inspect [<tool> [<arguments>...]]
```

asks a running Cox about its window and drives it, whether the window has
focus or not. It reaches the Cox whose data folder is this `cox`'s, or
`<dir>`. With no tool, it lists the tools.

Cox answers only when it was started with `--inspectable`, as
`cargo xtask run` starts it: whoever reaches its socket reads the chats
and acts as the human, so a Cox opened any other way, as the installed
one from the Finder, opens no such socket. To inspect one you start
yourself, give it the option:

```sh
/Applications/Cox.app/Contents/MacOS/Cox --inspectable
```

`paste <file>...` and `paste image <file>` paste into the chat's input as
if the files, or the file's picture, were copied, without reading or
writing your clipboard.

To give an agent these tools, set up `cox --mcp <data folder>/run/inspect.sock`
as an MCP server, as in Claude Code's `.mcp.json`.

### Beside the human, on a Mac

```sh
cargo xtask run --behind
```

opens Cox's window behind the other apps' windows, without taking the
keyboard, and without a Dock icon, so that an agent can drive it with
`--inspect` while the human works at the same Mac. On macOS, `--inspect`
sends keys and clicks to the window from inside, so the screen's pointer
and keyboard stay the human's, and its screenshot is of the window alone,
drawn afresh even while other windows cover it. `click` takes the points
the screenshot shows, its title bar included.

### Drafting a map from a shell

`cargo run -p coxd --example draft_map -- facts <repo>` answers what the
tool `draft_map` answers of a repository, without a running Cox, and
`write <repo> <meaning.json>` what it answers with a meaning.

### Telling a map's drift from a shell

`cargo run -p coxd --example map_drift -- beside <checkout> <index>...`
answers the drift the Map tab lists of a checkout that keeps its own
`.ael/`, and the grain of its code apart from it, without a running
Cox, and `apart <project> <repository>
<checkout> <index>...` of one whose project keeps it in
`ael/<repository>`. Each index is a SCIP index of the checkout's code,
as Cox keeps them, gzipped, in `cache/indexes` in its data folder, by
commit.

### Logs

Each run's log is a file of JSON lines in `logs` in the data folder, such
as `target/debug/cox-run/logs`. `COX_LOG` sets what goes into it, and the
doc comment of [`logs.rs`](crates/coxd/src/host/logs.rs) lists the targets
worth asking for.

Unless `COX_LOG` asks, a run does not keep what the human typed, what an
agent said, or what a page or a program showed. To keep them too, as
every message between Cox and an agent, start Cox with:

```sh
COX_LOG=info,cox=debug
```

`cargo xtask run` sets it, unless you set `COX_LOG` yourself. An
installed Cox takes it from your login shell.

The stage's Chromium keeps its errors beside each run's log, in
`<run>.chromium.log`, kept under 1 MiB with what it held before as
`<run>.chromium.log.1`. To have it keep more, as what it does with a
passkey from a phone, set `COX_CHROMIUM_LOG` to Chromium's `--vmodule`,
such as `device_event_log_impl=1`; see
[`chromium_log.rs`](crates/cox-browser/src/chromium_log.rs).

To try out the watch that samples a window's thread when it is stuck,
set `COX_BLOCK_WINDOW_THREAD` to a number of seconds: a build for
debugging blocks that thread for as long, ten seconds after the window
opens.

## Writing in English

Write everything in this repository in English:

- the code, its identifiers and its comments;
- the words Cox shows, in the window and in its HTML and JavaScript
  pages;
- the prompts and the other text Cox gives an agent;
- the tests, with the text they expect;
- the documentation, commit messages and pull requests.

`cargo xtask ci` fails on a letter of another language in any file, or
in its name. A test of how Cox handles text in another language, such
as Japanese input, writes its characters as escapes, such as
`\u{3042}`.

## Making a pull request

1. Make a branch from `main`.
2. Make each commit pass `cargo xtask ci` on its own. GitHub Actions runs
   it on Linux only, so run it on a Mac too, and check there that the app
   still assembles:

   ```sh
   cargo xtask bundle
   codesign --verify --deep --strict target/debug/Cox.app
   ```

3. Open the pull request. It is merged with a merge commit.

## Releasing

1. Set `version` in `Cargo.toml`, and merge that.
2. Push the tag `v<version>` of the merge. The
   [Release workflow](.github/workflows/release.yml) builds and signs
   `Cox.app`, keeps it as a draft release, points the cask in
   `tennashi/homebrew-tap` at its zip, then publishes the release.

If the run fails, run it again: it builds the app again, and puts it in
the draft the failed run left. Once the release is published, a run
changes nothing.

A release is built with `--locked`, and with the CEF whose archive has
the SHA-256 that [`cef.rs`](xtask/src/cef.rs) keeps, as is what
`cargo xtask bundle --release` and `cargo xtask install` build. After a
change of the `cef-dll-sys` version, set `VERSION` and `ARCHIVES` there.
To build with a CEF of your own instead, name its folder in `CEF_PATH`,
which the build then does not check.

## Commit messages

Follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
For a change confined to one crate, use the crate name without a leading
`cox-` as the scope, as in `feat(core): ...` for `cox-core`. Give other
changes no scope.
