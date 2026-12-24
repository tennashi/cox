# Cox

Cox is a desktop app for working with coding agents. You talk to agents
such as Claude Code or Codex in chats, and each chat works beside a
*stage*: a browser, terminals, code and diff views and a map of the
project, which both you and the agent can see and use.

Cox talks to agents over the
[Agent Client Protocol](https://agentclientprotocol.com) (ACP), so it
works with any agent that speaks ACP.

Cox runs on macOS and Linux. It is in early, active development, and
things change often.

## What it does

- **Projects and chats.** A project is a folder. Each chat runs its own
  agent in the project's folder, and keeps running in a background
  process, `coxd`, after the window closes. Closed chats can be resumed.
- **The stage.** Chromium (through CEF) renders web pages next to the
  chat. The agent reads and drives the same pages through the
  [Chrome DevTools MCP server](https://www.npmjs.com/package/chrome-devtools-mcp),
  and you see its pointer as it works. On macOS the pages run in
  Chromium's sandbox; on Linux they do not. The stage also holds terminals,
  code with syntax colors and language-server support, a file tree, the
  project's changes, an Android emulator, and windows of other Mac apps.
- **A map of the project.** You and the agents name the project's parts
  and the code each owns; Cox reads the rest from an index of the code,
  down to each type's fields and functions and where each is used, and
  shows where the names and the code disagree, to talk through.
- **Goals.** Give a chat a command that has to pass, such as
  `cargo xtask ci`, or a goal in words that another agent judges. The
  chat keeps working until the goal is met.
- **Sketches.** Try an idea out in a Git worktree or an empty folder,
  apart from the project, then keep the result, rewrite it, or throw it
  away.
- **Triggers and schedules.** Run checks or agents when a turn ends, when
  a goal is met, and on other events, or open a chat on a schedule.
- **A wiki.** Agents keep what they learn in Markdown pages (an Obsidian
  vault works), and keep the sources they read. Cox can translate what
  you read into your language.
- **On the phone.** See what goes on in every project, and follow and
  answer your chats, from your phone, over Tailscale, and try the web app
  you are making there too, or open the map an agent showed you. An HTML
  file on the stage is a picture there, until you ask an agent to serve
  it to your phone. The page for the phone is off until you
  [turn it on](#the-page-for-the-phone).

## Installing

On a Mac with Apple silicon, install Cox with Homebrew:

```sh
brew install --cask tennashi/tap/cox
```

Cox is signed with a certificate of its own, not one from Apple, so macOS
blocks it the first time it opens. Close the message, then in System
Settings, under Privacy & Security, click "Open Anyway". Cox also needs
Node.js, for `npx`, which starts most agents and the browser tools.

`coxd`, which runs the chats, starts when you open the window and keeps
running after you close it. Cox does not start anything at login, and
serves nothing to your phone, until you turn those on. See
[Start at login](#start-at-login) and
[The page for the phone](#the-page-for-the-phone).

To update Cox, run `brew upgrade --cask cox`, then restart the window.
`coxd` moves to the new version as it does after building from source,
below.

## Building from source

On Linux, and to work on Cox, build it from source. You need the Rust
toolchain ([rustup](https://rustup.rs) installs the version
`rust-toolchain.toml` pins) and Node.js.

- **macOS**: the Command Line Tools, plus `cmake` and `ninja`
  (`brew install cmake ninja`).
- **Linux**: the system libraries gpui links, plus `cmake`, `ninja` and a
  C++ compiler for CEF's wrapper (Debian and Ubuntu names):

  ```sh
  sudo apt-get install libvulkan-dev libwayland-dev libx11-xcb-dev libxkbcommon-dev libxkbcommon-x11-dev \
    cmake ninja-build g++
  ```

The first build downloads Chromium Embedded Framework (about 200 MB).

```sh
git clone https://github.com/tennashi/cox
cd cox
cargo xtask install
```

This installs Cox to `~/Applications/Cox.app` on macOS, or to
`~/.local/bin/cox` on Linux. On Linux it has `coxd` start when you log
in. On macOS, `coxd` starts at login only after you
[turn that on](#start-at-login).

To update Cox, pull the changes and run `cargo xtask install` again, then
restart the window. `coxd` moves to the new version the next time a
window opens while no chat is at work. A chat is at work while its
agent takes a turn, and also after one, while a tool call it reported
has not ended, or a task it left running in the background runs, as
Claude Code tells of them. An agent that goes on by itself after its
turn, as Claude Code does once such a task ends, counts as at work
between those too, until it has been quiet for two minutes. So does a
chat that holds a line another chat's agent sent it while it worked.
Until then,
a window whose build speaks to `coxd` as the running one does, as after
a change to the window alone, opens at once beside it, and the chats go
on.

## Getting started

Tell Cox which agent to run. List your agents in `agents.json`, in Cox's
data folder (`~/Library/Application Support/Cox` on macOS,
`~/.local/share/cox` on Linux):

```json
[
  {
    "name": "Claude",
    "command": [
      "CLAUDE_CODE_ENABLE_TODO_TOOLS=1",
      "CLAUDE_CODE_THINKING_DISPLAY=summarized",
      "npx", "-y", "@agentclientprotocol/claude-agent-acp"
    ]
  }
]
```

and name the one new chats use in `settings.json`, in the same folder:

```json
{"agent": "Claude"}
```

You can also add and test agents from the settings (Cmd-, or Ctrl-,), or
pass the agent's command when you start Cox:

```sh
cox npx -y @agentclientprotocol/claude-agent-acp
```

Then open Cox, press **+** at the foot of the rail to make a project, and
start talking.

To follow your chats from your phone, turn on
[the page for the phone](#the-page-for-the-phone), which is off until
you do.

See [docs/configuration.md](docs/configuration.md) for every file you
can write to set Cox up, and [CONTRIBUTING.md](CONTRIBUTING.md) to work
on Cox itself.

## Start at login

To have schedules run before you open the window, have `coxd` start when
you log in.

- macOS: turn on **Start at login** in the settings (Cmd-,), or run
  `cox --start-at-login on`. Cox writes
  `~/Library/LaunchAgents/com.github.tennashi.cox.coxd.plist`, which
  starts Cox itself as `Cox --daemon` at your next login. macOS lists it
  under Login Items in System Settings. To stop it, turn the switch off,
  or run `cox --start-at-login off`: Cox removes the file.
- Linux: `cargo xtask install` turns it on. To stop it, run
  `systemctl --user disable coxd.service`.

Here `cox` is the installed program:
`/Applications/Cox.app/Contents/MacOS/Cox` from Homebrew, or
`~/Applications/Cox.app/Contents/MacOS/Cox` from `cargo xtask install`.

## The page for the phone

The page for the phone is off until you turn on **Phone** in the
settings (Cmd-, or Ctrl-,), or write `{"phone": true}` in
`settings.json`, which `coxd` reads the next time it starts. Turned on,
it does this:

- `coxd` serves the page on `127.0.0.1:7421`, and uses the two ports
  after it for the pages it passes on to the phone. Nothing outside the
  machine reaches `127.0.0.1`.
- With Tailscale, an installed Cox runs `tailscale serve --bg`. The
  devices of your tailnet then reach the page over HTTPS at port 443 of
  this machine's name there.
- The page lets in only a phone that you paired, with the pairing code
  the settings show or the link `cox --phone-link` prints. A paired
  phone reads and answers your chats.
- The link is not what keeps a phone paired. A phone that opens it gets
  a secret of its own in a cookie, which lasts 400 days. The link stops
  pairing phones ten minutes after it first paired one, and the
  settings and `cox --phone-link` then give the next link. **Unpair
  every phone** in the settings ends every cookie and the link.

Turn **Phone** off to undo it: `coxd` closes the ports and runs
`tailscale serve --https=443 off`, and does the same for the other ports
it handed to the phone. It leaves what you serve to the tailnet
yourself. [docs/configuration.md](docs/configuration.md#settingsjson)
has the keys of `phone`.

## Uninstalling

1. Turn **Phone** off in the settings. If Cox is gone already, and it
   served the page to your tailnet, run:

   ```sh
   tailscale serve --https=443 off
   ```

   `tailscale serve status` lists what is still served. Cox also handed
   out the ports of the pages you opened on the phone.
2. On macOS, turn **Start at login** off in the settings, or run
   `cox --start-at-login off`. If Cox is gone already, run:

   ```sh
   launchctl bootout gui/$(id -u)/com.github.tennashi.cox.coxd
   rm ~/Library/LaunchAgents/com.github.tennashi.cox.coxd.plist
   ```

   `launchctl bootout` stops a `coxd` that launchd started, and fails
   when launchd has none loaded, which is fine.
3. Quit Cox, then stop `coxd`, which outlives the window:

   ```sh
   pkill -f 'Cox --daemon'    # macOS
   systemctl --user disable --now coxd.service; pkill -f 'cox --daemon'    # Linux
   ```

4. Remove the program:

   - Homebrew: `brew uninstall --cask cox`.
   - `cargo xtask install` on macOS: remove `~/Applications/Cox.app`.
   - `cargo xtask install` on Linux: remove `~/.local/bin/cox`,
     `~/.local/lib/cox`, and `~/.config/systemd/user/coxd.service`.

Two folders stay, and you remove them yourself if you want to:

- The data folder holds your settings, your chats, the logs, and the
  secrets that your phones and the agents' browser tools are let in
  with:
  `~/Library/Application Support/Cox` on macOS, and `~/.local/share/cox`
  on Linux, or `$XDG_DATA_HOME/cox` when that is set.
- Cox's home, `~/cox` unless you set another, holds your own work: the
  projects, the workflow, the wiki, and the sources the agents kept in
  `raw`. A folder that `settings.json` names for `workflow`, `wiki`, or
  `raw` is elsewhere.

## License

[MIT](LICENSE)

Cox.app holds CEF, with Chromium, and the Rust crates Cox is built from.
It carries their licenses in `Contents/Resources/licenses`.
