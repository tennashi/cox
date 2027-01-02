# Configuration

This page lists the files you write to set Cox up, and what each one
holds. Cox reads `settings.json`, `agents.json` and the workflow's files
again when they change, so you can edit them while Cox runs.

- [Command line](#command-line)
- [The data folder](#the-data-folder)
- [The widths of the window's parts](#the-widths-of-the-windows-parts)
- [`settings.json`](#settingsjson)
- [`agents.json`](#agentsjson)
- [The workflow folder](#the-workflow-folder)
- [Triggers](#triggers)
- [A project's own files](#a-projects-own-files)
- [Environment variables](#environment-variables)

## Command line

```sh
cox [--stage <url>] [--home <dir>] [--data <dir>] [<agent command>]
```

| Option | Meaning |
| --- | --- |
| `<agent command>` | The agent a new chat starts, such as `npx -y @agentclientprotocol/claude-agent-acp`. Without it, Cox starts the agent `settings.json` names. |
| `--stage <url>` | The page a new stage shows first, instead of "Activity". |
| `--home <dir>` | Cox's home for this run, until you set the home in the settings. |
| `--data <dir>` | Keep everything in `<dir>` instead of the usual [data folder](#the-data-folder), to run apart from what Cox kept before, or on a copy of it. |

`cox [--data <dir>] --phone-link` prints the link that pairs a phone
with the page for the phone, as the pairing code of the settings card
does. It fails while the page is off. A link pairs phones until ten
minutes after it first paired one. After that, run the command again
for the next link.

`cox --start-at-login` prints whether `coxd` starts when you log in.
`cox --start-at-login on` turns that on, and `cox --start-at-login off`
turns it off, as the **Start at login** switch of the settings card
does. It is for an installed Cox on macOS. On, Cox writes
`~/Library/LaunchAgents/com.github.tennashi.cox.coxd.plist`, which
starts Cox itself as `Cox --daemon` at your next login, and which macOS
lists under Login Items in System Settings. Off, Cox removes the file.
A `coxd` that runs keeps running. On Linux, `cargo xtask install`
enables `coxd.service`, and `systemctl --user disable coxd.service`
turns it off.

`cox --check` opens no window and needs no Cox running. It checks a
trace of the project in the folder it is started in, as a test script
or CI runs it. `cox-check` is the same check as a small program of its
own, which a CI image builds without what the window needs. See
[Checking traces against contracts](#checking-traces-against-contracts).

```sh
cox --check <trace> [--history <file>]... [--holds <invariant>]... [--violates <invariant>]...
cox --check <contract> --mutation <id> <killed|survived|not_run> [--failed <test>]... [--baseline-failed <test>]... [--baseline-passed] [--diff <file>]
cox --check <contract> --model
cox --check <contract> --test-helper <file.ts>
```

`--model` is of a contract that names a pattern or has a
[Quint model](#the-quint-model-of-a-contract) of its own, and
`--test-helper` of one that names a pattern. See
[Verification patterns](#verification-patterns).

## The data folder

Cox keeps what lasts across runs in a data folder:

| Cox | Data folder |
| --- | --- |
| Installed, macOS | `~/Library/Application Support/Cox` |
| Installed, Linux | `$XDG_DATA_HOME/cox`, by default `~/.local/share/cox` |
| Being built, such as `target/debug/Cox.app` | `cox-data` beside it, such as `target/debug/cox-data` |
| Started with `--data <dir>` | `<dir>` |

A Cox is being built when it is a debug build, or when it is in a folder
that Cargo builds into. Any other Cox is installed, wherever it is.

You write `settings.json`, `agents.json`, `servers.json` and `mcp.json`
at its top, or change them on the settings screen. The rest is Cox's; [`storage.rs`](../crates/cox-core/src/storage.rs) lists all of it.

## The widths of the window's parts

You set how wide the chat's panel and the stage's column of tabs are;
the tab the stage shows takes what they leave.

- Drag the boundary between the stage and the chat's panel, or the
  right edge of the column of tabs: the pointer shows where it can be
  taken hold of.
- Double-click a boundary to put it back where it starts: the chat's
  panel 420 points wide, the column of tabs 200.
- With [Vim's keys](#vims-keys) on, Ctrl-W `>` and `<` make the part
  with the keyboard wider or narrower, the column of tabs too, and
  Ctrl-W `=` puts both back.

No part gets narrower than it can be used at: the chat's panel 280
points, the column of tabs 120, the tab shown 320. In a window too
narrow for what you set, the chat's panel gives way first, then the
column of tabs, and both are as you set them again once the window has
room. A part folded keeps its folded width, and unfolds to the width
you set.

The widths are the same for every chat and stage. Cox keeps them in
`state/window.json` in the [data folder](#the-data-folder).

## `settings.json`

Every key is optional. Paths may be absolute or start with `~`.

```json
{
  "agent": "Claude",
  "home": "~/cox",
  "workflow": "~/dotfiles/cox",
  "wiki": "~/notes/cox",
  "raw": "~/notes/raw",
  "translation": {
    "language": "Japanese",
    "engine": "llama.cpp",
    "engines": {
      "llama.cpp": {"model": "~/models/plamo-3-translate.gguf"},
      "vLLM": {"url": "http://gpu-box:8000/v1"}
    }
  },
  "pages": {"port": 7420},
  "phone": {"port": 7421, "tailscale": true},
  "telemetry": {"endpoint": "http://127.0.0.1:4318"},
  "vim": true,
  "search": "https://duckduckgo.com/?q=%s",
  "subagents": "chats",
  "subagent_agent": "Claude Agent",
  "standing": {"chats": false},
  "machines": [{"name": "sub", "ssh": "mac-mini", "permissions": "acceptEdits"}],
  "android": {"sdk": "/opt/android-sdk", "avd": "/data/avd"}
}
```

| Key | Meaning | Default |
| --- | --- | --- |
| `agent` | The name, in `agents.json`, of the agent a new chat starts when Cox has no `<agent command>`. | none |
| `home` | Cox's home: where Cox's own chats work, where `projects`, `workflow`, `wiki` and `raw` are by default, and where `pages` is. | `~/cox` |
| `workflow` | Your [workflow folder](#the-workflow-folder). | `workflow` in the home |
| `wiki` | Your wiki: Markdown pages the agents write, such as an Obsidian vault or a Git repository. | `wiki` in the home |
| `raw` | Where agents keep the sources they read (`raw_keep`) in Cox's own chats, or when told to keep them for every project. A project's chats keep theirs in the project's `raw/`. | `raw` in the home |
| `translation.language` | Your language. Text in English is translated into it, and other text into English. Without it, translation is off. | none |
| `translation.off` | `true` turns translation off and keeps the rest of the object. The switch of the **Translation** pane of the settings card writes it. | `false` |
| `translation.agent` | The name of an agent to translate with. Cox does not read a `translation` that has both `agent` and `engine`, or both `agent` and `server`. | the agent a new chat starts |
| `translation.engine` | The inference engine to translate with, in place of an agent: `llama.cpp`, `MLX`, `Ollama` or `LM Studio`, or the name of one of `engines`. See [Translating with an engine](#translating-with-an-engine). With it, `server` is not used. | none |
| `translation.engines` | What you chose of each engine, by its name. An engine Cox knows needs no entry. Any other name is an engine of your own, which needs `url` or `start`. | none |
| `translation.engines.<name>.model` | The model: a file's path for `llama.cpp`, and for the others the id the engine knows it by. | the first model found whose name tells that it translates, or else the first found |
| `translation.engines.<name>.dialect` | How the model is asked. `"plamo"` is for a PLaMo Translate model: Cox sends the text alone, with the target language's code as `chat_template_kwargs.target_lang`. `"chat"` tells the model how to translate in a system message. | `"plamo"` for a model whose name has `plamo` and `translate`, `"chat"` for any other |
| `translation.engines.<name>.binary` | For `llama.cpp` and `MLX`, the program Cox starts: an absolute path, or one from `~/`. | the first `llama-server`, or `mlx_lm.server`, found |
| `translation.engines.<name>.args` | For `llama.cpp` and `MLX`, words added to the command Cox starts the engine with, as a list. | none |
| `translation.engines.<name>.url` | For `Ollama`, `LM Studio` and an engine of your own that runs already, its address, from `http://` or `https://`, with or without a final `/v1`. With `start`, `{port}` in it stands for the port Cox chose. | `http://127.0.0.1:11434` for `Ollama`, `http://127.0.0.1:1234` for `LM Studio`, `http://127.0.0.1:{port}` with `start` |
| `translation.engines.<name>.start` | For an engine of your own, the command that starts it, as a list of words. `{port}` in a word stands for a free port that Cox chooses on `127.0.0.1`, `{model}` for the model, and a word that starts with `~/` is a path from your home directory. | none |
| `translation.engines.<name>.models` | With `start`, the folder Cox looks for `.gguf` models in. | none |
| `translation.engines.<name>.idle` | For an engine Cox starts, how many seconds it stays without text to translate before `coxd` stops it. | `300` |
| `translation.server` | Still read, for a `settings.json` written before `engine`: a server to translate with, one that answers `/v1/chat/completions` as OpenAI's API does. It needs `url` or `start`. The **Translation** pane lists it as the engine `Server`, and moves it to `engines` once you change it there, or choose an agent. | none |
| `translation.server.url` | Still read. The server's address, from `http://` or `https://`, with or without a final `/v1`. With `start`, `{port}` in it stands for the port Cox chose. | `http://127.0.0.1:{port}` with `start`, none without |
| `translation.server.start` | Still read. The command that starts the server, as a list of words. `{port}` in a word stands for a free port that Cox chooses on `127.0.0.1`, and a word that starts with `~/` is a path from your home directory. Without `start`, Cox only sends requests to `url`, and you run the server. | none |
| `translation.server.idle` | Still read. With `start`, how many seconds the server stays without text to translate before `coxd` stops it. | `300` |
| `translation.server.model` | Still read. The model's name, sent as `model` in each request. | none: the request names no model |
| `translation.server.style` | Still read. `"plamo"` for a PLaMo Translate model, as `dialect` says it of an engine. | none |
| `pages.port` | The port of `127.0.0.1` on which `coxd` hosts the files of `pages` in the home, whether the page for the phone is on or not. See [The pages Cox hosts](#the-pages-cox-hosts). | `7420` for an installed Cox, a free port the system picks for any other |
| `phone` | `true` turns on the page for the phone: `coxd` serves it on `127.0.0.1`, and an installed Cox runs `tailscale serve` to hand it to your tailnet. An object, such as `{"port": 7421}`, turns it on too. Cox serves no page when `settings.json` cannot be read, or when `phone` is anything else. | `false` |
| `phone.on` | `false` turns the page off and keeps the rest of the object. The **Phone** switch of the settings card writes it. | `true` |
| `phone.port` | The port of the page for the phone. The relay, which passes on to the phone [the tabs you turn on there](#the-tabs-on-the-phone), listens on the next port. | `7421` |
| `phone.tailscale` | `false` stops `coxd` from running `tailscale serve` for the page and the pages the relay passes on, and `true` has a Cox that is not installed run it. | `true` for an installed Cox, `false` for any other |
| `telemetry.endpoint` | The OTLP endpoint `coxd` and the window send what they measure of themselves to, `coxd` with the traces of the agents' turns, and both with the warnings and the errors they log, from `http://` or `https://`. See [Telemetry](#telemetry). | none: nothing is sent |
| `telemetry.projects` | `false` keeps the names of your projects out of what is sent: a metric tells every project as `other`, and a log record tells none. See [What is told](#what-is-told). | `true` |
| `telemetry.chats` | `false` keeps the numbers of your chats out of the log records. No metric tells one. See [What is logged](#what-is-logged). | `true` |
| `telemetry.logs` | `false` sends no log records, and leaves the metrics on. See [What is logged](#what-is-logged). | `true` |
| `vim` | `true` makes the keys work as in Vim. See [Vim's keys](#vims-keys). | `false` |
| `search` | The search engine: the address of its results, from `http://` or `https://`, with `%s` where the words go. Cox searches with it for the words typed in a page's address line, as a browser does (a `?` first searches for whatever follows), in the menu of the stage's +, and after Vim's `:open` or `:tabopen`. One without `%s` is not used. | `https://www.google.com/search?q=%s` |
| `subagents` | Where a chat's agent runs the subagents it hands work to. `"chats"` runs each in a chat of its own, under the chat that runs it, which you see and can step into: Cox starts Claude Code's sessions with its own `Agent` and `Task` tools turned off, so that it, and a skill that spawns subagents, uses Cox's `agent` tool in their place, with the same arguments. Its `agent` says so first, and Claude Code loads it always, rather than only once the agent searches for it, as it does Cox's other tools, so that an agent that reaches for `Agent` or `Task` finds it. Other agents read no such option and keep their own. `"agent"` leaves the subagents to the agent, out of sight. A chat keeps what the setting said when its session started, so a change applies to chats started after it, and to a chat whose agent starts a new session, as when you switch its agent. | `"agent"` |
| `subagent_agent` | The agent the chat of a subagent talks to, when a chat's agent runs one with Cox's `agent` tool: one of your agents or of the ACP Registry, by its name, whatever the case, as the settings screen lists it under "Subagents talk to". The agent that runs the subagent can name another, as the `agent` argument of the tool. One Cox does not know is left out, and Cox's log says so. On another machine, the chat talks to it if that machine's Cox knows it too. | The agent of the chat that runs the subagent |
| `standing.chats` | `false` stops the standing thread from being woken on the chats that end a turn or ask you something. A change applies at once, without a restart. See [As chats end or ask](#as-chats-end-or-ask). | `true` |
| `standing.start` | `false` stops the standing thread from being woken as Cox starts again, on the chats that stopped with the last Cox. See [As Cox starts](#as-cox-starts). | `true` |
| `machines` | The other machines whose Cox may run chats for this one. See [Other machines](#other-machines). | none |
| `binaries.tools` | Which one of a tool Cox runs, each by the tool's name: `ael`, `kcl`, `quint`, `apalache.jar` or `java`. See [The tools Cox runs](#the-tools-cox-runs). | none: the first found of each |
| `android.sdk` | The Android SDK whose `emulator/emulator` and `platform-tools/adb` Cox runs. The **Android** pane of the settings card lists the SDKs it finds, and writes the one you click or choose. A change applies to the next device started, without a restart. `ANDROID_HOME` and `ANDROID_SDK_ROOT` win over it, and an SDK that lacks one of the two programs leaves that one to the next SDK in that order. | where Android Studio puts it: `~/Library/Android/sdk` on macOS, `~/Android/Sdk` on Linux |
| `android.avd` | The folder of the Android virtual devices, which the same pane writes. Cox starts the emulator with it as `ANDROID_AVD_HOME`. `ANDROID_AVD_HOME`, `ANDROID_EMULATOR_HOME` and `ANDROID_USER_HOME` win over it. | `~/.android/avd` |

The settings card (Cmd-, or Ctrl-,) sets `agent`, `home`, `workflow`,
`wiki`, `translation`, `vim`, `search` and whether `phone` is on for you,
and leaves the rest of the file as it is. `coxd` and the window read
`telemetry` only when they start. `coxd` reads `phone` when it starts,
and again when you turn the **Phone** switch of the settings card, or
when the file changes while the card is open. When the page goes off, or moves to another port,
`coxd` closes the ports, ends what the phones follow the chats on, and
runs `tailscale serve --https=<port> off` for each port of the tailnet
that it had handed to the page or to the relay. It leaves what
`tailscale serve` hands to anything else. An installed Cox that starts
with the page off does the same for what an earlier `coxd` left.

### The tabs on the phone

The phone's list of a stage's tabs has a switch, **On phone**, beside
each tab that is a page served over plain HTTP on the Mac's own address,
such as `http://localhost:5173/` or a page [Cox hosts](#the-pages-cox-hosts).
Until you turn it on, the phone gets a picture of the tab and nothing of
the page itself. Turned on, the relay passes the tab's port on to your
paired phones, at the same port of the Mac's name in the tailnet, and
the row opens the page there, in a frame.

- What passes is a port, not a path. With one tab of `localhost:5173`
  on, a paired phone reaches every page served at that port, and with
  one page Cox hosts on, every file of `pages`.
- A tab is let go when you turn it off, when it closes, when its page
  goes to another port, and when its chat is marked done. A tab that
  left its port, as for a sign-in elsewhere, stays off when it comes
  back.
- Once no tab on is at a port, the relay ends what it passed on to it,
  a WebSocket too, and `coxd` runs `tailscale serve --https=<port> off`.
- What you turned on is not kept: after `coxd` starts again, or the page
  for the phone goes off and on, no tab is on.

### The pages Cox hosts

`coxd` hosts the files of `pages` in the home, such as
`~/cox/pages/shop/cart-mock/index.html`, at
`http://127.0.0.1:7420/shop/cart-mock/index.html`, for the stage to show
them as a site: a page there loads ES modules and reads the files beside
it with `fetch()`, and its address is the same after `coxd` starts again.
`coxd` makes the folder as it starts, and never deletes a file in it.

- It answers only `GET`, only on `127.0.0.1`, and only a request whose
  `Host` is `127.0.0.1:<port>` or `localhost:<port>`.
- It answers no file whose path has a part that starts with a dot, no
  file a symbolic link leads to outside the folder, and no file over
  50 MB.
- A folder is answered with its `index.html`. It lists no folder.
- The pages of all your projects are one site, so a page there can read
  what another keeps in `localStorage`.

When another program has the port, `coxd` runs without the pages, logs a
warning once, and asks for the port again every five seconds.

A Cox that is not installed, such as one `cargo xtask run` starts, hosts
its pages on a free port the system picks, so that it runs beside the
installed one. That port is another after each start, so the address of
a page shown before does not outlast it. Set `pages.port` to keep one.

An agent shows a file as a page only where it is hosted: a report made
elsewhere, as in `target/`, is copied into `pages` first.

### Translating with an engine

Cox can translate with an inference engine you already run models with,
in place of an agent. Cox keeps no models and downloads none: the
**Translation** pane of the settings card lists the engines, with the
programs and the models it finds of each on this machine, and `Use`
writes the one you choose as `translation.engine`. A click on a model,
or on a program, writes it to that engine's entry of
`translation.engines`. With nothing chosen, the engine translates with
the first model found whose name tells that it translates, or else with
the first found.

| Engine | How it runs | Models Cox finds |
| --- | --- | --- |
| `llama.cpp` | `coxd` starts `llama-server -m <model> --host 127.0.0.1 --port <port> --jinja`, then `args`, when it first has text to translate, and stops it after `idle` seconds without text. For a PLaMo Translate model it adds `--no-prefill-assistant`. | `.gguf` files in `~/models`, in llama.cpp's cache, in Hugging Face's cache and in LM Studio's models |
| `MLX` | `coxd` starts `mlx_lm.server --model <model> --host 127.0.0.1 --port <port>`, then `args`, the same way. | the MLX repositories in Hugging Face's cache |
| `Ollama` | You run it. Cox sends requests to `url`. | what it lists at `/api/tags` |
| `LM Studio` | You run it. Cox sends requests to `url`. | what it lists at `/v1/models`, and what it downloaded into `~/.lmstudio/models` |
| one of your own with `url` | You run it. It answers `/v1/chat/completions` as OpenAI's API does. | what it lists at `/v1/models` |
| one of your own with `start` | `coxd` starts the command, as it does `llama-server`. | `.gguf` files in `models` |

Cox looks for `llama-server` and `mlx_lm.server` where it looks for
[the tools it runs](#the-tools-cox-runs). `Add engine…` on the pane adds
one of your own, and `Remove` takes it out.

Cox tells from a model's name how to ask it: a model whose name has
`plamo` and `translate` is a PLaMo Translate model, and any other is
told how to translate in a system message. `dialect` says it for a
model whose name does not.

`settings.json` holds no API key, so an engine that asks for one is not
reached yet.

### The tools Cox runs

Cox runs five tools beside the agents and the language servers. The
**Tools** pane of the settings card lists every one of each that it
finds on this machine, with its version, and the one that runs. A click
on another has that one run from then on, and writes it to
`binaries.tools`:

```json
{
  "binaries": {
    "tools": {
      "kcl": "/opt/homebrew/bin/kcl",
      "quint": "managed",
      "java": "/opt/homebrew/opt/openjdk/bin/java"
    }
  }
}
```

A tool's value is the absolute path of the one to run, or `"managed"`
for the one Cox gets itself. Under **Override**, the pane takes the path
of one that it did not find.

| Tool | Cox runs it to | Where Cox looks for it | With none chosen | `"managed"` |
| --- | --- | --- | --- | --- |
| `ael`, `kcl` | read a repository with `.ael/kcl.mod` for its map | `PATH`, then `/opt/homebrew/bin`, `/usr/local/bin`, `/home/linuxbrew/.linuxbrew/bin`, `/usr/bin`, and `~/.local/bin`, `~/.cargo/bin`, `~/go/bin` | the first found, or else the release Cox is built for | the release Cox is built for, which Cox downloads the first time it runs, or when you click **Install** |
| `quint` | try a contract's model | `PATH` | the first found, or else the one `npx` fetches | the one `npx` fetches |
| `apalache.jar` | search a model in every state, with the TLC in it | the Apalaches Quint fetched into `QUINT_HOME`, or into `~/.quint` | the newest | the same as none chosen: Quint fetches the jar the first time it verifies |
| `java` | run TLC | `PATH`, then the JDKs in `/opt/homebrew/opt/openjdk*`, `/usr/local/opt/openjdk*`, `/Library/Java/JavaVirtualMachines`, `~/Library/Java/JavaVirtualMachines`, `~/.local/share/mise/installs/java`, `~/.sdkman/candidates/java` and `/usr/lib/jvm`. On a Mac, `/usr/bin/java` counts only while `/usr/libexec/java_home` finds a JDK: with none it is Apple's stub, which runs nothing | the first found | nothing: Cox gets no Java |

A choice whose file is gone stays in `settings.json`, and Cox runs what
it runs with none chosen until the file is back.

An environment variable that names a tool wins over the choice:
`COX_AEL_BIN`, `COX_KCL_BIN`, `COX_APALACHE_JAR`, and `JAVA_HOME`, whose
`bin/java` Cox runs. While one is set, the pane shows the one it names
as the one in use, and a click on another changes nothing. See
[Environment variables](#environment-variables).

### Other machines

Each machine of `machines` is another machine, such as a second Mac on
your tailnet, whose own Cox can run a chat for this one. Cox reaches it
with `ssh`, in batch mode, so its key has to be in the agent or in
`~/.ssh/config` already, and runs there only `<cox> --mcp
<data>/run/peer.sock`, which carries what the two Coxes say and starts
nothing. So the Cox there has to run already, started at login, with its
agent logged in.

```json
{
  "machines": [
    {"name": "sub", "ssh": "mac-mini"},
    {"name": "builder", "ssh": "builder.tail1.ts.net",
     "cox": "~/.local/bin/cox", "data": "~/.local/share/cox"}
  ]
}
```

| Key | Meaning | Default |
| --- | --- | --- |
| `name` | What you and the agents call it: letters, digits, `-` and `_`. The branches fetched from it are named after it, as `cox-sub/<branch>`. | required |
| `ssh` | The host `ssh` reaches it as: a host of `~/.ssh/config`, or a name on the tailnet. | `name` |
| `cox` | Cox's program there, as a path there, whole or from `~`. | `~/Applications/Cox.app/Contents/MacOS/Cox`, as on a Mac |
| `data` | Cox's data folder there, as a path there, whole or from `~`. | `~/Library/Application Support/Cox`, as on a Mac |
| `permissions` | The permission mode the agents of the chats it runs for this machine start in, as the agent names it, such as Claude Code's `acceptEdits`, so that fewer of their permission requests wait for this machine. | the agent's own |

A machine that is wrong, or named twice, is left out, and the log says
why.

The **Machines** pane of the settings card lists the machines, and adds,
changes and removes them.

A chat's agent runs a subagent on a machine of the list with the
`machine` argument of Cox's `agent` tool, with a `worktree` and its
`branch`. Cox pushes the commit the worktree starts from to the machine's
repository, and the Cox there runs the subagent's chat in a worktree of
its own, with no stage and only Cox's `run_command`, and goes on while
this machine sleeps. This machine keeps a copy of the chat, under the
chat that ran it, and catches up once when it is back: the report of a
turn that ended meanwhile comes then, once. Each time a turn ends, Cox
fetches the branch into this machine's repository as
`refs/remotes/cox-<machine>/<branch>`. What you type into the copy, and
what the agent sends it with `agent_continue` or `agent_stop`, goes to the
machine, or waits until Cox reaches it again. When the machine cannot be
reached as `agent` is called, the call fails and nothing is opened.

### A line for a chat at work

An agent sends a subagent it ran its next line with Cox's
`agent_continue` tool, and the standing thread sends one to any chat.
The chat need not wait for a line:

| How the chat stands | What happens to the line |
| --- | --- |
| It waits for a line, and nothing runs in the background | It starts a turn. |
| A turn runs, and the agent takes lines into its turns, as Claude Code does | It goes into the turn, as a line you type does. |
| A turn runs with an agent that takes none, a trigger is checked, the turn is stopping, or the turn ended and the agent still runs something in the background | Cox holds it, and sends it once the chat waits for a line and nothing runs in the background. Lines held go one a turn, in the order they were sent. |
| It waits for you to answer a question or a permission request | It is refused: your answer comes first. |

The line shows in the chat as Cox's, not as yours. The agent that sent
it hears one report, of the turn that took the line. A line held is
dropped, with a note in the chat, when the chat is stopped or its agent
closes before it went. Lines held are not kept when `coxd` stops, as
when Cox restarts with it. A subagent on another machine is sent the line as
before, and the Cox there steers or holds it the same way.

A line you send yourself, in the window or on the phone, while the chat
takes none waits as not read yet, and goes once the turn ends. It is
dropped with a note too, and it is not kept when `coxd` stops either. A
line the chat cannot take at all, as its agent does not start, is told
in a note in the chat that it did not go, with what it said.

### Telemetry

`coxd` can send what it measures of itself, and what the phone's page
measures of itself, as OpenTelemetry metrics, so that you can watch how
Cox does in a tool such as Grafana. The window on the Mac can send what
it measures of itself too: when it stuck, for how long, and whether the
pages of the stage kept up with the wheel. `coxd` and the window can
send the warnings and the errors they log, as OpenTelemetry logs, so
that you read what Cox said when a graph shows something. And `coxd` can send
where the time of each turn went, as OpenTelemetry traces, so that you
open a turn that was slow and see what it waited for. Nothing is sent unless
you turn it on: without `telemetry.endpoint`, neither `coxd` nor the
window measures anything or opens a connection, and the phone's page
reports nothing.

To turn it on:

1. Run something that takes OTLP over HTTP on the Mac. The repository
   holds a Prometheus and a Grafana for it: see
   [Prometheus and Grafana on the Mac](#prometheus-and-grafana-on-the-mac).
   An OpenTelemetry Collector does as well: see
   [A stack of your own](#a-stack-of-your-own) for what it needs behind
   it.
2. Name its endpoint in `settings.json`, without `/v1/metrics`. For the
   repository's Prometheus, which takes neither logs nor traces:

   ```json
   {"telemetry": {"endpoint": "http://127.0.0.1:19090/api/v1/otlp", "logs": false, "traces": false}}
   ```

`coxd` reads the setting when it starts, so it
takes effect the next time `coxd` starts. The window reads it when it
starts too, for what it measures and logs.

`coxd` then posts its metrics to `<endpoint>/v1/metrics` once a minute,
as the service `coxd`. Set `OTEL_METRIC_EXPORT_INTERVAL`, in
milliseconds, to send more often. The phone's page posts what it
measures of itself to `coxd` every few seconds, and `coxd` sends it with
its own. The window posts what it measures to the same place, by
itself, as the service `cox-window`, and no trace. The log records go to
`<endpoint>/v1/logs`: see
[What is logged](#what-is-logged). The traces go to
`<endpoint>/v1/traces`: see [What is traced](#what-is-traced).

#### What is told

What is sent says which `coxd` sent it, so that two machines, or two
Coxes on one machine, that send to the same endpoint are told apart:
`host.name` is the machine's name, and `service.instance.id` is the name
Cox gave its data folder when it first ran, a random one, kept in
`state/install` there.

A label takes only the values listed here, and `other` for anything
else. `project` is the one label whose values are not a list: it is the
name of a project of yours, and `other` for any name `coxd` does not
know a project by. To keep the names of your projects out, set
`telemetry.projects` to `false`, and every project is told as `other`:

```json
{"telemetry": {"endpoint": "http://127.0.0.1:19090/api/v1/otlp", "projects": false}}
```

A chat's number is never a label. A chat's title, a file's name and
anything you or an agent typed are told by no metric.

#### What is logged

`coxd` and the window each send the warnings and the errors they log,
and nothing below a warning, to `<endpoint>/v1/logs`: `coxd` as the
service `coxd`, the window as the service `cox-window`, both with the
`host.name` and the `service.instance.id` the metrics have. A panic is
logged as an error, and is sent as one. The [log files](../CONTRIBUTING.md#logs)
are kept as before, and hold everything.

A log record carries:

- its level, `WARN` or `ERROR`;
- `target`, the part of Cox that said it, as `coxd::daemon`, or
  `cox::panic` for a panic;
- `code.file.path` and `code.line.number`, the file and the line of
  Cox's code that said it, as `crates/cox/src/app/busy.rs`. What another
  crate said, as `gpui`, has its `target` and neither of these: its
  file is known by a whole path on the machine that built Cox;
- its message, and its fields, as the log file has them. So a message
  can name a file or a folder of yours, or hold what a program Cox ran
  answered. A message is cut to 16 KiB, and a field to 8 KiB, as a
  panic's `backtrace`;
- `chat`, the number of the chat it was said in, and `project`, the name
  of that chat's project, when it was said in a chat's agent, or says
  them itself. `"chats": false` keeps the first out, and
  `"projects": false` the second. The folder a chat works in is not
  sent.

Nothing of these targets is ever sent, however grave, because they hold
what you typed, what an agent said, and what a page or a program showed:

| Target | Holds |
| --- | --- |
| `cox_acp::wire` | Every message between Cox and an agent. |
| `cox_acp::stderr` | What an agent writes to standard error. |
| `cox::agent::mcp::wire` | Every message between an agent and Cox's tools: pages, commands' output, screenshots. |
| `cox::agent::mcp::asks` | What a tool asks of the stage, as the text to type into a page. |
| `cox::stage::asked` | The same, as the stage carries it out. |

All of them are below a warning today, and so would not be sent anyway.
[`logs.rs`](../crates/coxd/src/host/telemetry/logs.rs) holds the list.

The records are sent in batches of 512 at the most, about once a second
while there are any, on a thread of their own. When the endpoint
does not take them, 2048 wait, and what is logged beyond that is not
sent: logging never waits for the endpoint. What fails to be sent is in
the log file only, so a send that fails makes no record to send.

The endpoint has to take OTLP logs at `/v1/logs`, as an OpenTelemetry
Collector, Grafana Alloy or the `grafana/otel-lgtm` image does, with a
Loki behind it. The repository's Prometheus takes metrics only, so with
it alone turn the logs off, with `"logs": false`.

#### What is traced

`coxd` sends a trace of each turn of each chat's agent to
`<endpoint>/v1/traces`, as the service `coxd`, with the `host.name` and
the `service.instance.id` the metrics have. Every turn is traced: none
is sampled out. A trace is made of spans, each with a name, when it
started and how long it took:

| Span | Under | Tells | Carries |
| --- | --- | --- | --- |
| `turn` | nothing | A turn, from the line that started it to its end. | `ended`, as `cox.agent.turn.duration` has it. `cost`, what the chat's sessions cost more while it ran, in US dollars. `questions`, how many it asked you. `delegations`, how many subagents it asked for. `time.work`, `time.human` and `time.subagent`, the seconds of it that went to each, as `cox.agent.turn.time` has them. The first turn of a subagent opened on this machine also carries what the `delegation` that asked for it does, but `child`. `left_out`, when the turn had more than 512 spans under it: how many are not in the trace. |
| `delegation` | `turn` | An agent asked for a subagent with `agent`. It has no length. | `prompt.bytes` and `context.bytes`, as `cox.subagent.handover.size` has them. `places`, as `cox.subagent.handover.places` has it. What the turn had done before it asked: `lead.seconds`, how long it had run, `lead.read`, `lead.search`, `lead.fetch`, `lead.execute`, `lead.change` and `lead.other`, the tool calls it had ended, as `cox.subagent.handover.lead.calls` has them, `lead.cost`, in US dollars, `lead.questions` and `lead.delegations`. `child`, the number of the chat it opened, when it opened one on this machine. |
| `first_output` | `turn` | The wait until the agent first said or did something. | |
| `tool_call` | `turn` | A tool call, with its wait for your permission. | `tool` and `result`, as `cox.agent.tool.calls` has them. `waited`, the seconds of it that waited for your permission. |
| `wait` | the `tool_call` it asked permission for, or `turn` | The wait for you to answer a permission request or a question. | `asked`, `permission` or `question`. `answered`, whether you did before the turn ended. |
| `compaction` | `turn` | A compaction of the agent's context in the turn. It has no length when the agent told none. | `trigger` and `result`, as `cox.agent.compactions` has them. |
| `agent_start` | nothing | An agent's start, from when Cox started it to its session, or to its failure. | `opened`, as `cox.agent.start.duration` has it, unless it failed. |
| `connect` | `agent_start` | Finding the agent's program, starting it and connecting to it. | |
| `open_session` | `agent_start` | What the agent does from there to its session, as logging in. | |
| `trigger_run` | nothing | A trigger's run in a chat, from its start to its result. | `on`, `by` and `scope`, as `cox.trigger.fires` has them. `result`, as `cox.trigger.run.duration` has it. |

A span that tells a failure has the status `error`: a turn that ended
`failed` or `limited`, a tool call that failed, a compaction that
failed, an agent that did not start, and a trigger's run that did not
pass.

Every span also carries `chat`, the number of its chat, `project`, as a
label tells it: the name of the chat's project, or `other`, and `role`,
who the chat is among the chats that opened each other, as
[the label `role`](#the-instruments) tells it. `"chats": false` keeps
the first out, and a `delegation`'s `child` with it, and
`"projects": false` tells every project as `other`.

A span carries nothing else. A tool call is told by its kind and how it
ended. Its title, its arguments, a command's text, a file's name, a
chat's title, a question's or an answer's words, and anything you or an
agent typed or said are in no span: an attribute holds a word of a list
in Cox's code, a number, or whether something is so. A number may be
counted from what an agent typed, as how long a prompt was and how many
places in the code it named. It tells nothing of which.

The first turn of a subagent names the turn in which the agent that
opened it asked for it, as a link. It is not under that turn, since a
subagent may work on after the turn that asked for it ended. The
`delegation` is under the turn that asked, where it was asked for, so
that the tool calls before it in the trace are what led up to it. A
subagent that runs on another machine has its turns told by the `coxd`
there, with the `role` `other`, and neither the link nor what the
`delegation` carries. A subagent that Claude Code's own Task tool runs,
when `"subagents"` is not `"chats"`, is no chat of Cox's, and nothing of
it is told apart from the turn that ran it.

A warning or an error `coxd` logs with a chat's number while a turn of
that chat runs carries that turn's trace, so that Grafana goes from the
record to the trace. `coxd` learns which turn runs each time its main
loop settles, so a record said in the first instant of a turn may carry
none.

The spans under a turn are sent as each ends, and the turn's own as it
ends, so a turn `coxd` did not live to see the end of leaves its spans
with no `turn` above them. They are sent in batches of 512 at the most,
every five seconds while there are any, on a thread of their own. When
the endpoint does not take them, 2048 wait, and the spans that end
beyond that are not sent: nothing waits for the endpoint.

The endpoint has to take OTLP traces at `/v1/traces`, as an
OpenTelemetry Collector, Grafana Alloy or the `grafana/otel-lgtm` image
does, with a Tempo behind it. To send no traces, and the rest as before:

```json
{"telemetry": {"endpoint": "http://127.0.0.1:4318", "traces": false}}
```

#### The instruments

An instrument is of one of three kinds. A histogram sorts each
measurement into buckets, and tells how long or how large something was
each time. A counter adds up for as long as `coxd` runs, and tells how
often something happened. A gauge tells how much of something there is
now. The window records the instruments named `cox.window.*`, and sends
them as the service `cox-window`. `coxd` records every other.

| Instrument | Kind | Unit | Labels | Measures |
| --- | --- | --- | --- | --- |
| `cox.phone.http.duration` | histogram | s | `route`, `status` | How long `coxd` took to have its answer to a request of the phone. For the stream of events, until the stream opened. |
| `cox.phone.http.response.size` | histogram | By | `route`, `status` | The size of an answer to the phone, as sent. |
| `cox.phone.ask.wait` | histogram | s | `ask` | How long a request of the phone waited for `coxd`'s main loop. |
| `cox.phone.sse.event.size` | histogram | By | `kind` | The size of an event told to the phone, as sent: packed with gzip for a phone that reads it so. `patch_first` is a conversation told whole, as the phone opens it, and `patch_held` the word told in its place to a phone that holds the conversation as it is. |
| `cox.phone.sse.encode.duration` | histogram | s | `kind` | How long `coxd` took to write an event for the phone as JSON. |
| `cox.phone.sse.queue` | histogram | 1 | none | How many events waited behind the one `coxd` told the phone. |
| `cox.daemon.hear.duration` | histogram | s | `event` | How long `coxd`'s main loop took over one thing it heard. |
| `cox.daemon.settle.duration` | histogram | s | none | How long the main loop took to settle after it, as listing the chats again. |
| `cox.daemon.loop.lag` | histogram | s | none | How late `coxd`'s one thread came back to a timer. |
| `cox.daemon.chat.read.duration` | histogram | s | `project` | How long `coxd` took to read a closed chat as it was opened. |
| `cox.daemon.chat.read.entries` | histogram | 1 | `project` | How many entries that chat held. |
| `cox.daemon.run.duration` | histogram | s | none | How long `coxd` had run as it stopped. |
| `cox.daemon.starts` | counter | {start} | none | How often `coxd` started. |
| `cox.daemon.projects` | gauge | {project} | none | How many projects `coxd` knows. |
| `cox.daemon.chats` | gauge | {chat} | `project`, `state` | How many chats have an agent that runs: `at_work`, `asking`, when the agent waits for you to answer what it asks, or `idle`, when it waits for a line. A closed chat is not counted. |
| `cox.daemon.started_at` | gauge | s | none | When `coxd` last started, in seconds since 1970. Each start sets another value, so that how often it changed counts the starts. |
| `cox.daemon.stopped_at` | gauge | s | `why` | When `coxd` last stopped for each reason, in seconds since 1970. `why` is `signal`, `socket_gone`, when its socket was gone, as when its data folder was taken away, `quit`, when a window asked it to, or `crashed`, when it stopped without saying so, as one that crashed or was killed: the next `coxd` tells that as it starts, at the time it starts. |
| `cox.daemon.resumes` | counter | {chat} | `project`, `outcome` | How many chats were in a turn as `coxd` stopped, counted as it started again. `outcome` is `went_on`, `not_sent`, when the chat's agent took no line, `asks`, when the chat waits for you to answer it, or `again`, when it was cut off again in the turn that resumed it. |
| `cox.daemon.logged` | counter | {line} | `level`, `source` | How often `coxd` logged a warning, an error or a panic: `warn`, `error` or `panic`. `source` is the crate of Cox that said it, as `coxd` or `cox_acp`, and `cox` for a panic. Nothing of what was said is told. |
| `cox.daemon.store.failures` | counter | {failure} | `failed` | How often `coxd` could not keep something in its store. `failed` is `open`, when the store could not be opened and the chats last for the run only, or what of a chat was not kept: `entry`, `turn`, `settings`, `commands`, `plan`, `spent`. |
| `cox.daemon.disk.size` | gauge | By | `kept` | How much what Cox keeps takes on disk, by kind: `chats`, `logs`, `media`, `stage`, `sketches`, `indexes`, `downloads`, `playgrounds`, in the [data folder](#the-data-folder), and `worktrees`, in the projects. `sketches` is what an earlier Cox kept of its sketches, which Cox makes no more and leaves where they are. |
| `cox.daemon.disk.measure.duration` | histogram | s | `kept` | How long `coxd` took to measure a kind. |
| `cox.daemon.process.duration` | histogram | s | `program`, `ended` | How long a program `coxd` ran and waited for took, as an indexer of the maps. `program` is the name of its file when it is one Cox knows, as `rust-analyzer`. `ended` is `ok`, `failed`, `deadline` or `stopped`. Its count is how many ran. |
| `cox.daemon.telemetry.sends` | counter | {send} | `signal`, `result` | How often `coxd` sent its telemetry. `signal` is `metrics`, `logs` or `traces`. `result` is `ok`, `refused`, when the endpoint answered with an error, or `failed`, when it did not answer. |
| `cox.agent.turn.duration` | histogram | s | `project`, `ended`, `role` | How long a turn of an agent took, from the line it was sent until it ended. `ended` says how: `done`, `stopped`, `too_long`, `too_many_requests`, `refused`, `failed`, `limited`, `closed`. `role` says who the turn's chat is: see below. Its count is how many turns ended. |
| `cox.agent.turn.work` | histogram | s | `role` | How long a turn of an agent took without what it waited for you and for subagents: see below. A turn is in it however it ended. |
| `cox.agent.turn.time` | counter | s | `role`, `spent` | How many seconds the turns of agents took, by what the time went to: `work`, the agent's own, `human`, a wait for you to answer what it asked, or `subagent`, a wait for a subagent. A turn is counted as it ends. |
| `cox.agent.turn.first_output` | histogram | s | `project` | How long after a turn's line the agent first said or did something: text, a thought, a plan, a tool call, or something it asked. |
| `cox.agent.tool.calls` | counter | {call} | `project`, `tool`, `result`, `role` | How many tool calls of agents ended. `tool` is the kind the agent said: `read`, `edit`, `delete`, `move`, `search`, `execute`, `think`, `fetch`, `switch_mode`. `result` is `completed`, `failed` or `cancelled`. |
| `cox.agent.tool.duration` | histogram | s | `tool` | How long a tool call took, without the time it waited for you to give it permission. |
| `cox.agent.asks` | counter | {ask} | `project`, `asked`, `by`, `role` | How often an agent asked `permission` for a tool call, or a `question`. `by` says who answers: `policy`, when the chat's setup answered in your place, or `human`. |
| `cox.agent.ask.wait` | histogram | s | `project`, `asked`, `answered` | How long an agent waited for you to answer what it asked. `answered` is `no` when the turn stopped, or the agent closed, before you did. It counts the time the triggers took to gather what you need to answer. |
| `cox.agent.tokens` | counter | {token} | `project`, `token`, `role` | How many tokens the turns of agents spent, as the agents told: `input`, `output`, `cache_read`, `cache_write`. |
| `cox.agent.cost` | counter | {USD} | `project`, `role` | What the sessions of agents cost, in US dollars, as the agents told. |
| `cox.agent.context.used` | histogram | 1 | `project` | How full an agent's context was, from 0 to 1, each time the agent told it. |
| `cox.agent.compactions` | counter | {compaction} | `project`, `trigger`, `result` | How often an agent compacted its context. `trigger` is `idle`, `automatic` or `manual`. `result` is `completed` or `failed`. |
| `cox.agent.start.duration` | histogram | s | `project`, `opened` | How long an agent took to start, from when Cox started it until its session opened. `opened` is `new`, `resumed`, or `retold`, for a new session that was told the conversation so far. Its count is how many agents started. |
| `cox.agent.start.failures` | counter | {failure} | `project` | How often an agent closed with an error before its session opened. |
| `cox.subagent.opens` | counter | {subagent} | `project`, `where`, `worktree`, `result` | How often an agent asked for a subagent. `where` is `here` or `machine`, for one that runs on another machine. `worktree` is `yes` when Cox made a worktree for it. `result` is `opened` or `failed`. |
| `cox.subagent.handovers` | counter | {handover} | `role` | How often an agent asked for a subagent with `agent`, by the `role` of the chat that asked. One that did not open is counted too, as is one asked to run on another machine, as it is asked for. |
| `cox.subagent.handover.size` | counter | By | `role`, `part` | How many bytes the agents wrote as they asked: `prompt`, and `context`, what the agent gave as `context`, without what Cox adds to it. |
| `cox.subagent.handover.places` | counter | {place} | `role` | How many places in the code those prompts and contexts named: see below. |
| `cox.subagent.handover.lead.calls` | counter | {call} | `role`, `did` | How many tool calls the turn that asked had ended before it asked. `did` is `read`, `search`, `fetch`, `execute`, `change`, for an edit, a deletion or a move, or `other`, as a call of an MCP tool. |
| `cox.subagent.handover.lead.duration` | counter | s | `role` | How many seconds the turn that asked had run before it asked. |
| `cox.subagent.lines` | counter | {line} | `role`, `from` | How many lines subagents were sent after the one that opened them, by the `role` of the subagent. `from` is `parent`, for a line of the agent that opened it, sent with `agent_continue`, or `human`, for a line you sent in its chat. An answer to what it asked is no line: see `cox.agent.asks`. A line to a subagent on another machine is counted here, as it is sent. |
| `cox.subagent.duration` | histogram | s | `project`, `by` | How long a subagent lasted, from when an agent opened it until it was marked done. `by` says who marked it: `human` or `agent`, for Cox, once its report reached the agent that opened it. Only a subagent opened since `coxd` started is measured. Its count is how many were marked done. |
| `cox.subagents.at_work` | gauge | {subagent} | `project` | How many chats an agent opened are at work. |
| `cox.trigger.fires` | counter | {fire} | `project`, `on`, `by`, `scope` | How often a trigger started to run on what happened in a chat. `on` is what it runs on, as its file says: `turn.end`, `wiki.written`, `chat.open`, `plan.changed`, `permission.asked`. `by` is `shell`, `this` or `new`. `scope` is `project` for a project's own, or `global` for one of yours. |
| `cox.trigger.run.duration` | histogram | s | `by`, `result` | How long a trigger's run took. `result` is `passed`, `failed`, as when it found something, or `broken`, when it could not run. Its count is how many runs ended. |
| `cox.schedule.runs` | counter | {run} | `project`, `result` | How often a schedule that opens a chat was due. `result` is `ran`, or `waited`, when the chat of its last run was at work still: counted once for as long as it waits. |
| `cox.standing.wakes` | counter | {wake} | `by`, `result` | How often a wake of the standing thread was due. `by` is `schedule`, `booked`, for a wake it booked, `chats`, for what happened in the chats, or `start`, for a start of `coxd`. `result` is `woke`, `waited`, when the thread was at work or asking you, or `failed`, when its agent took no line: each counted once for as long as it lasts. |
| `cox.standing.turns` | counter | {turn} | `came` | How many turns of the standing thread ended. `came` is `quiet`, for a wake that found nothing, `found`, for a wake that found something, or `reported`, for any other turn. |
| `cox.standing.wakes.booked` | gauge | {wake} | none | How many wakes the standing thread booked that have not gone. |
| `cox.ci.ends` | counter | {run} | `project`, `outcome`, `told` | How often the CI of a pull request Cox reads ended. `outcome` is `passed`, `failed`, or `ended` when no check passed or failed. `told` is `no` for a pull request no chat opened, so that no chat was told. |
| `cox.ci.duration` | histogram | s | `outcome` | How long the CI of a pull request ran, as `coxd` saw it: from when it first read the checks running until the last of them ended. `coxd` reads a pull request every two minutes, so a run it did not open the pull request for can be told up to two minutes short. |
| `cox.pulls` | gauge | {pull} | `project`, `state`, `checks` | How many pull requests Cox reads: those not merged or closed. `state` is `open` or `draft`. `checks` is `pending`, `passed`, `failed`, `skipped` or `none`. |
| `cox.gh.calls` | counter | {call} | `operation`, `result` | How often Cox ran `gh`. `operation` is `view`, to read a pull request, or `list`, to list yours. `result` is `ok`, `missing`, when `gh` is not found, `logged_out`, `failed` or `timeout`. |
| `cox.push.sends` | counter | {push} | `result` | How many pushes Cox sent to the phones. `result` is `done`, `gone`, when the phone takes pushes there no more, or `failed`. |
| `cox.push.held` | counter | {push} | `why` | How often news was not pushed to the phones: `at_the_mac`, when you are at the Mac, or `looked_at`, when you look at the chat on a phone. |
| `cox.machines` | gauge | {machine} | `state` | How many [other machines](#other-machines) the settings list, by how Cox stands with each: `untried`, `up`, `unreachable`, `no_cox`, `not_listening` or `too_far_apart`. A machine's name is not told. |
| `cox.machine.asks` | counter | {ask} | `result` | How often Cox asked something of the `coxd` of another machine, as to open a chat there. `result` is `done`, `refused`, `not_sent` or `unanswered`. |
| `cox.machine.orders.waiting` | gauge | {chat} | none | How many chats on other machines are owed a line, a stop or their opening that their machine has not taken. |
| `cox.phone.page.cold_start` | histogram | s | `client`, `phase` | How long after the page was asked for a cold start reached each phase. Before the answer's first byte: `worker` (the service worker started), `fetch` (the browser began to fetch the page), `dns` (the name was looked up), `connect` (the connection opened), `tls` (TLS was agreed on it), `request` (the request was sent). Then `response`, `dom`, `fcp`, `listing`, `drawn` (the list of chats drawn). A page that starts on a conversation, as the standing thread's, then tells `patch` (the conversation's first patch came) and `conversation` (the conversation drawn). A phase that did not happen, as `worker` with no service worker and `tls` over plain HTTP, is not told. |
| `cox.phone.page.resource.duration` | histogram | s | `client`, `file` | How long the browser took to fetch a file of the page: `document`, the page's own file, `script`, any of its scripts, `style`, any of its stylesheets, or `theme.css`, the window's colors. |
| `cox.phone.page.resource.source` | histogram | s | `client`, `from` | How long the browser took to have one of those files, by where it had it from: `cache` (its own copy, with nothing asked of `coxd`), `revalidated` (its own copy, once `coxd` answered that it is as it is) or `network` (`coxd`). A browser that does not say how much it read tells none. |
| `cox.phone.page.chat_open` | histogram | s | `client`, `phase` | How long after the tap the opening of a chat, or of the standing thread, reached each phase: `listing`, `patch`, `drawn`. |
| `cox.phone.page.resume` | histogram | s | `client`, `phase` | How long after the page came back from behind another app it reached each phase: `open` (the stream of events opened), `listing` (the list of chats came, when it changed meanwhile), `patch` (the patch of the conversation shown came, or the word that the page holds it as it is), `drawn` (what came was drawn). |
| `cox.phone.page.draw.duration` | histogram | s | `client`, `view` | How long the page's script took over one draw of `home` or `chat`. |
| `cox.phone.page.draw.to_paint` | histogram | s | `client`, `view` | How long from the start of a draw until the browser had painted it. |
| `cox.phone.page.sse.parse.duration` | histogram | s | `client`, `kind` | How long the page took to parse an event. |
| `cox.phone.page.lag` | histogram | s | `client` | How late a timer of the page's thread fired: the most in each report. |
| `cox.phone.page.overflow` | histogram | 1 | `client`, `view` | How many pixels a draw of `home` or `chat` was wider than the screen, each time it came to be by another number. A page that fits tells none, so the count of it is how often the page did not fit. |
| `cox.phone.page.scale` | histogram | 1 | `client`, `view` | How small the browser showed a draw of `home` or `chat`, as a share of its own size, each time it came to shrink it to another. A page shown at its own size tells none. |
| `cox.window.busy.duration` | histogram | s | none | How long the window's thread was busy, each time it was for 100 ms or more: nothing on the window moves meanwhile, the pages of the stage neither. Its count is how often, and its sum over a while the share of that while. |
| `cox.window.work.duration` | histogram | s | `work` | How long work that Cox times by name kept the window's thread, each time it did for 100 ms or more. `work` is `cef`, a turn the window gave Chromium. |
| `cox.window.hang.duration` | histogram | s | none | How long the window's thread stuck, each time it did for 3 s or more, told once it was free again. |
| `cox.window.hung_at` | gauge | s | none | When the window's thread was last seen stuck for 3 s or more, in seconds since 1970, set while it is stuck, so that a hang you end by quitting Cox is told too. Each hang sets another value, so that how often it changed counts the hangs. |
| `cox.window.draw.duration` | histogram | s | none | How long the window took to draw itself, from when it started to lay itself out until it had painted, before the picture went to the screen. Its count is how many draws there were. |
| `cox.window.page.wheel.wait` | histogram | s | none | How long a page of the stage took to paint after the wheel first turned on it since its last picture. |
| `cox.window.page.stuck` | counter | {wait} | none | How often that wait was 50 ms or more, which you see as the page stuck. |
| `cox.window.address.duration` | histogram | s | `address`, `served` | How long the window took to answer a page of the stage that asked for a `cox:` address. `address` is the pattern of the address. `served` is `yes`, or `no` when nothing was there. |
| `cox.window.started_at` | gauge | s | `reached` | When the window last started, in seconds since 1970, told once it came to `coxd`. `reached` says how it came to it: `joined`, when one ran, `started`, when none did, or `replaced`, when the one that ran stopped for the window, which started its own. Each start sets another value, so that how often it changed counts the window's starts. |
| `cox.window.daemon.wait` | gauge | s | `reached` | How long the window that runs took to come to `coxd` as it started. |
| `cox.window.telemetry.sends` | counter | {send} | `signal`, `result` | How often the window sent its telemetry, as `cox.daemon.telemetry.sends` tells for `coxd`. `signal` is `metrics` or `logs`. |

A histogram of seconds sorts into buckets from half a millisecond to 30
seconds, and leaves out a measurement over ten minutes. Those of
`cox.daemon.run.duration`, `cox.daemon.disk.measure.duration`,
`cox.daemon.process.duration`, `cox.agent.*`, `cox.subagent.duration`,
`cox.trigger.run.duration` and `cox.ci.duration` sort into buckets from
a tenth of a second to eight hours, for what takes that long. Those of
`cox.window.hang.duration` go from 3 seconds to 5 minutes, half a
second apart up to 6 seconds and a second apart up to 10, as a hang is
3 seconds or more and rarely longer than a minute.

`coxd` measures what Cox keeps on disk two minutes after it starts, and
every half hour after, on a thread of its own. To measure a kind is to
walk its folders, so it takes as long as they hold files:
`cox.daemon.disk.measure.duration` tells how long. What is logged, the
programs run and the sends of the telemetry are counted where they
happen and told once a minute.

`coxd` sets the gauges of what Cox does by itself, as
`cox.subagents.at_work`, `cox.pulls` and `cox.machines`, once a minute,
as it looks which schedules are due.

What an agent does is told by its chat's project, and never by the
agent's name, which comes from `agents.json` and the registry.
`cox.agent.tool.duration` is not told by project, to keep the series
few: `cox.agent.tool.calls` is.

`role` says who a chat is among the chats that opened each other, by
the chat its tree starts from, which no agent opened:

| `role` | The chat is |
| --- | --- |
| `standing` | The standing thread. |
| `human` | A chat you opened. |
| `child_of_standing` | A chat the standing thread's agent opened. |
| `below_standing` | A chat an agent under the standing thread's opened: a subagent's own subagent, or one further down. |
| `child_of_human` | A chat the agent of a chat of yours opened. |
| `below_human` | A chat an agent under that one opened. |
| `other` | A chat this Cox runs for a Cox on another machine. |

So what the subagents of the standing thread cost is the sum of
`cox.agent.cost` over `child_of_standing` and `below_standing`: what a
subagent hands on is still work the thread asked for. A chat stays what
it was opened as: a subagent you write to is a subagent still. A chat
whose opener is deleted is told as `human` from then on. `coxd` works a role out from who opened each chat, which it
keeps, so a subagent is told as one after `coxd` starts again. A sum
over `role` is what the instrument told before it had the label.

`cox.agent.turn.duration` is a turn's length by the clock, so it holds
what the agent waited for: a turn that takes longer does not say an
agent that works slower. `cox.agent.turn.time` splits that length in
three parts that share no moment, so that they add up to it: the sum of
the three over a `role` is the sum of `cox.agent.turn.duration` over
it. `human` is a wait for you to answer a permission request or a
question, as `cox.agent.ask.wait` has it. `subagent` is a wait for a
subagent to end its turn, in `agent_report`, `agent_stop`,
`agent_continue`, or an `agent` that waits for the report, until the
call answers or the agent gives up on it. A moment waited for both
counts as `human`: your answer would have ended it. `work` is the rest,
and what `cox.agent.turn.work` measures of each turn. It holds what Cox
cannot tell from the agent's work: the opening of a subagent, as the
making of its worktree, an agent that starts in the turn, and the
subagents Claude Code runs itself, with its own `Agent` and `Task`
tools. A wait that outlives its turn counts up to the turn's end, and
is none of the next turn's. They are not told by project, to keep the
series few. `coxd` sets every series of `cox.agent.turn.time` to 0 as
it starts, for each `role` but `other`, as it does of the handovers'
below.

The counters named `cox.subagent.handover.*` are sums over the
handovers that `cox.subagent.handovers` counts, so each over that one is
a mean for one handover: how long a prompt was, how many tool calls came
before it. They are not told by project, to keep the series few. The
turn that asked is the turn in which the agent called `agent`: what it
read in an earlier turn of the same chat is not in what led up to it.
What a turn did before the second subagent it asked for holds what it
did before the first.

A place in the code is counted by its look in what the agent wrote: a
path that ends in a file's name with an ending, as `src/main.rs`, a file
with a line, as `main.rs:12`, and an item's path, as `chat::Meter`. A
bare file's name, a folder and an address of the web are not counted.
The count is a number, as the sizes are: no word of a prompt or a
context is told, by a metric or a span.

`cox.subagent.lines` over the handovers of the role above it, as
`child_of_standing` over `standing`, is how many more lines a handover
took: a line of the parent goes on with the work or corrects it, and one
of yours steps in.

`coxd` sets every series of these counters to 0 as it starts, for each
`role`, and of `cox.subagent.lines` for each that a subagent has. A counter that first shows at 1, after one handover, reads to a
Prometheus that is told no start as one that went on from the last run
when it held 1 then too, and the handover is lost. Told 0 first, what it
rises by is counted: see [Asking Prometheus](#asking-prometheus). A
handover in the first minute after `coxd` starts can still be lost so,
as the 0 is sent with the first of what `coxd` sends.

The window looks at its own thread every 50 ms, and a look that comes
100 ms late or more is a while the thread was busy:
`cox.window.busy.duration`. Work the window times by name is measured
apart, as `cox.window.work.duration`, since the late look measures the
same while: add the two and a while counts twice. A hang is first a
busy while of its length as well. A turn of the wheel that moved
nothing, as at a page's end, waits for no picture, and is left out of
`cox.window.page.wheel.wait` and `cox.window.page.stuck`. The stage
tells it from what Chromium says of the page's own scrolling: on a page
seen to scroll that way, a wait counts once the page scrolled. Chromium
says nothing of a box in a page that scrolls, as the Map's do, so on a
page not seen to scroll itself, a wait counts only if a picture came
within a second of the turn. There, a page that stuck longer is not
counted, and a turn that moved nothing is counted when the page changed
by itself within the second. The sends of the window's telemetry are
told once a minute.

`address` is `api/<what>` for what Cox knows at `cox://api/<what>`, by
the first part of its path alone, as `api/map` or `api/activity`, `page`
for a file of a page Cox has built in, and `plugin` for a file of a
plugin of the project's. Neither a plugin's name nor a file's is told.

`route` is the pattern of the path asked for, such as `/events` or
`/media/*`. `client` is `ios`, `android` or `other`, read from the
browser's name. [`instruments.rs`](../crates/coxd/src/host/telemetry/instruments.rs)
lists every label's values.

#### A stack of your own

Cox ships no dashboard: what you look at, and how, is yours to make.
Grafana's Drilldown finds Cox's instruments by name and label with no
query to write, and its Explore asks what you write; save what you
want to see again as a dashboard of your own. The tables above say
what each instrument, record and span tells.

To send to a Prometheus, a Loki, a Tempo and a Grafana of your own, as
an LGTM stack, in place of the repository's two containers, they need
this of each signal:

- Metrics. Run Prometheus with
  `--enable-feature=created-timestamp-zero-ingestion`, which tells it a
  zero for each counter as `coxd` starts. A Prometheus without it cannot
  tell a counter that `coxd` started again from one that went on, when
  it reads as much as before: a total then counts only what it rose by.
  That bites what is rare enough to count as much in each run, as
  `cox.daemon.starts` and `cox.daemon.resumes`, which count once or a
  few times as `coxd` starts, and `cox.daemon.store.failures` with
  `open`: their totals read too few, or nothing. Without the flag, the
  first measurement of a histogram's series is likewise in no
  percentile, which is every run's one measurement of
  `cox.daemon.run.duration`.
- Starts, stops and hangs need no flag. They are told by when they last
  happened, on `cox.daemon.started_at`, `cox.daemon.stopped_at`,
  `cox.window.started_at` and `cox.window.hung_at`: count how often
  their value changed. A window starts again more often than `coxd`.
- Logs and traces go to the same endpoint as the metrics, at `/v1/logs`
  and `/v1/traces`. It needs a Loki and a Tempo behind it, as
  [What is logged](#what-is-logged) and
  [What is traced](#what-is-traced) say, or `"logs": false` and
  `"traces": false` in `settings.json`. With neither, an endpoint that
  takes metrics only refuses each batch of them, which
  `cox.daemon.telemetry.sends` counts as `refused`, and the metrics
  arrive all the same.
- Grafana. Set the Prometheus data source's scrape interval to `60s`,
  as [`datasource.yaml`](../telemetry/grafana/datasource.yaml) does:
  `coxd` sends once a minute, and the window of a rate has to hold two
  of what it sent.

#### Asking Prometheus

Prometheus names what it keeps of an instrument by the instrument's
name with `_` for each `.`, then `_seconds` for the unit `s`, `_bytes`
for `By` and nothing for `1` or a unit in braces. For a histogram,
`_bucket`, `_sum` or `_count` follows, for a counter `_total`, and for a
gauge nothing: `cox_daemon_starts_total`, `cox_daemon_projects`. It
keeps `service.instance.id` as the label `instance` of every series,
which tells one `coxd` from another when more than one sends: the
machine's name and the first letters of its data folder's. The window
sends as the machine its `coxd` does. It keeps the service's name,
`coxd` or `cox-window`, as the label `job`, and the machine's name as
the label `host_name` of the series `target_info` with the same
`instance`. To ask how long 95 of 100 cold starts of the phone's page
of the last hour took to draw:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=histogram_quantile(0.95, sum by (le) (rate(cox_phone_page_cold_start_seconds_bucket{phase="drawn"}[1h])))'
```

`increase()` does not tell how often something happened: it
extrapolates to the edges of its window, so three turns read as 3.1.
To ask how many turns ended in the last hour, read the counter a
minute at a time, and count what it rose by each minute, or all it
holds when it fell, as `coxd` started again. Looking back seven days
for the last reading counts a counter that went on after the Mac
slept only by what it rose:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=sum by (ended) (sum_over_time(((cox_agent_turn_duration_seconds_count - last_over_time(cox_agent_turn_duration_seconds_count[7d] offset 1m)) >= 0 or cox_agent_turn_duration_seconds_count * 1)[1h:1m]))'
```

What happened since the last whole minute is counted once the next one
begins, so a count read this way shows up to a minute late, and is not
lost.

`cox.agent.turn.duration` holds what a turn waited for you and for
its subagents. To ask how long half of the turns of the last day took
without those waits, by who the chat is:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=histogram_quantile(0.5, sum by (role, le) (rate(cox_agent_turn_work_seconds_bucket[1d])))'
```

To ask what share of the time of the turns of the last day went to the
agents' own work, to waiting for you and to waiting for subagents, read
`cox.agent.turn.time` as a total, as above, over the same total of
every `spent`. The three shares of a `role` add up to 1:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=sum by (role, spent) (sum_over_time(((cox_agent_turn_time_seconds_total - last_over_time(cox_agent_turn_time_seconds_total[7d] offset 1m)) >= 0 or cox_agent_turn_time_seconds_total * 1)[1d:1m])) / ignoring (spent) group_left () (sum by (role) (sum_over_time(((cox_agent_turn_time_seconds_total - last_over_time(cox_agent_turn_time_seconds_total[7d] offset 1m)) >= 0 or cox_agent_turn_time_seconds_total * 1)[1d:1m])) > 0)'
```

A turn's time is counted as the turn ends, all of it at once, so a turn
of hours is in the minute it ended in. To find the turns that waited
long one at a time, read their `turn` spans, whose `time.human` and
`time.subagent` say how long each waited.

To compare how an agent handed work to its subagents before and after
you changed how it does, ask the same of the days before and of the
days after. Each of these is a total read as above, over the total of
`cox_subagent_handovers_total`, the handovers of the same time: a mean
for one handover. How many bytes the standing thread's prompts had, of
the last seven days:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=sum(sum_over_time(((cox_subagent_handover_size_bytes_total{role="standing",part="prompt"} - last_over_time(cox_subagent_handover_size_bytes_total{role="standing",part="prompt"}[7d] offset 1m)) >= 0 or cox_subagent_handover_size_bytes_total{role="standing",part="prompt"} * 1)[7d:1m])) / sum(sum_over_time(((cox_subagent_handovers_total{role="standing"} - last_over_time(cox_subagent_handovers_total{role="standing"}[7d] offset 1m)) >= 0 or cox_subagent_handovers_total{role="standing"} * 1)[7d:1m]))'
```

For the seven days before those, give the query a `time`, as
`--data-urlencode "time=$(date -v-7d +%s)"` does on a Mac. In place of
the first counter:

| For one handover of the standing thread | The counter |
|---|---|
| The tool calls its turn had ended before it asked, by what they did | `cox_subagent_handover_lead_calls_total{role="standing"}`, summed `by (did)` |
| The seconds its turn had run before it asked | `cox_subagent_handover_lead_duration_seconds_total{role="standing"}` |
| The places in the code it named | `cox_subagent_handover_places_total{role="standing"}` |
| What the subagents cost, with those they opened, in US dollars | `cox_agent_cost_total{role=~"child_of_standing|below_standing"}` |
| The lines the subagents were sent after, by who sent them | `cox_subagent_lines_total{role="child_of_standing"}`, summed `by (from)` |
| The questions the subagents asked you | `cox_agent_asks_total{role=~"child_of_standing|below_standing",asked="question"}` |

The tool calls by what they did, as one query:

```sh
curl -s http://127.0.0.1:19090/api/v1/query --data-urlencode \
  'query=sum by (did) (sum_over_time(((cox_subagent_handover_lead_calls_total{role="standing"} - last_over_time(cox_subagent_handover_lead_calls_total{role="standing"}[7d] offset 1m)) >= 0 or cox_subagent_handover_lead_calls_total{role="standing"} * 1)[7d:1m])) / scalar(sum(sum_over_time(((cox_subagent_handovers_total{role="standing"} - last_over_time(cox_subagent_handovers_total{role="standing"}[7d] offset 1m)) >= 0 or cox_subagent_handovers_total{role="standing"} * 1)[7d:1m])))'
```

A count under a `role` is of the chats that were that `role` as each
thing happened. `standing` is the standing thread, `child_of_standing` a
chat it opened, and `below_standing` a chat one of those opened, so the
last two together are all the work the thread handed on. A mean of few
handovers says little: read `cox_subagent_handovers_total` beside it.
The cost and the questions of a time are of the subagents that worked
in it, which the handovers of that time may not have opened: over a week
the two differ little, over an hour much.

Not all of what an agent hands on is in these numbers. A subagent on
another machine is counted as it is asked for and as it is sent a line,
but what it costs and asks is told by the `coxd` there, with the `role`
`other`. Where Claude Code runs its subagents itself, with its own
`Agent` and `Task` tools, as it does unless `"subagents"` is `"chats"`,
Cox sees no handover: the subagent's cost is in its chat's, and the call
is a tool call of that chat.

#### Prometheus and Grafana on the Mac

[`telemetry/compose.yaml`](../telemetry/compose.yaml) runs two
containers that you can leave running: a Prometheus, which takes
`coxd`'s metrics and keeps them, and a Grafana, where you draw them.
Both listen on `127.0.0.1` only. You need Docker, or a runtime that
reads a compose file, such as
[colima](https://github.com/abiosoft/colima).

To start them, run this in the repository, then set
`telemetry.endpoint` as above and start `coxd` again:

```sh
docker compose -f telemetry/compose.yaml up -d
```

| What | Address |
| --- | --- |
| Grafana | `http://127.0.0.1:13000` |
| Where `coxd` sends, for `telemetry.endpoint` | `http://127.0.0.1:19090/api/v1/otlp` |
| PromQL, as Prometheus's [HTTP API](https://prometheus.io/docs/prometheus/latest/querying/api/) | `http://127.0.0.1:19090/api/v1/query` and `/api/v1/query_range` |

Grafana opens without a sign-in, and whoever opens it can make and
keep dashboards: it lets no one sign in, and listens on this machine
only. It has the Prometheus as its data source, and fetches its
Drilldown apps from grafana.com as it first starts. Under
**Drilldown**, **Metrics** lists Cox's instruments to choose from.

The compose file runs Prometheus with
`--enable-feature=created-timestamp-zero-ingestion`:
[A stack of your own](#a-stack-of-your-own) says what it is for.

The containers start again by themselves when Docker starts, as after
the Mac starts again, until you stop them:

```sh
docker compose -f telemetry/compose.yaml down
```

That keeps what Prometheus holds and the dashboards you made, in the
Docker volumes `cox-telemetry_data` and `cox-telemetry_grafana`, which
are all the two keep. Add `-v` to delete them too. Prometheus keeps a
measurement for 30 days, and deletes the oldest sooner if what it holds
would pass 512 MiB.

### Vim's keys

With `"vim": true`, the keys work as in Vim, and in a web page as in
Vimperator. Off, nothing changes. The settings card turns them on and
off under **Vim's keys**, and so does editing the file. Either takes
effect at once.

**Modes.** The keys are in one of five modes, Normal, Insert, Visual, Hint
or Command, shown in a pill at the left of the window's foot, as Vim's
`showmode`, wherever the keyboard is. At its right, as Vim's `showcmd`, are the count and the keys typed
toward a command that is not yet whole, as `3g` of `3gt`. The line `:`
and `/` open takes its place. In normal mode keys do things; keys that
would type type nothing, and digits make a count, as `3` of `3j`. In
insert mode keys type. Hint mode picks what to click by its label, and
command mode types in the line at the window's foot. Keys with Cmd work as without Vim. While an input
method composes, every key is its own.

**Regions.** Where the keyboard is decides what the keys do: the rail
of projects, the list of chats, the chat, the stage's column of tabs,
and each tab of the stage.
The keyboard comes into a region in its own mode:

| Region | Comes in |
| --- | --- |
| The chat's input | As it was: a new chat in insert mode. |
| The input of a rename | Insert mode. |
| A page's address line | Typed in always, as a field of the page is: it has no normal mode, and Esc puts the page's address back and gives the keyboard back to the page. |
| The rail, the list of chats, the stage's column of tabs, the chat's conversation, the settings, a project's card, code, a document, the tree, changes | Normal mode. |
| An input of the settings or of a project's card, gone to by a click, a hint, or a button that opens it, such as a directory's Link… | Insert mode, as a web page's field. |
| A web page | Insert mode while a field of it has the keyboard, else normal mode. |
| A terminal, an Android device | Normal mode, as Neovim's terminal: `i` or a click goes to insert mode, where every key goes to the program. A terminal just opened from the stage's + is in insert mode. Back from the line at the window's foot, the mode the line left. |

**Everywhere in normal mode**, but in the inputs and screens that open
over the chat:

| Key | Does |
| --- | --- |
| Ctrl-W `h`, Ctrl-W `l` | Moves the keyboard to the part at the left or the right: the rail, the stage's column of tabs, folded or not, the tree of files when it is beside a file, the stage, the chat. The chat's conversation is part of the chat. |
| Ctrl-W `w` | Moves the keyboard to the next part, round from the chat to the rail. |
| `gt`, `gT` | Shows the stage's next tab, or the one before, among those listed beside the stage: the views on its bar, as the map or Knowledge, are left out. `3gt` shows its third tab, `3gT` the tab three before. |
| Ctrl-W `c` | Closes the tab the stage shows. |
| Ctrl-W `>`, Ctrl-W `<` | Makes the part with the keyboard 40 points wider or narrower: the chat's panel, the stage's column of tabs, or the stage, which is wider as the chat's panel is narrower. `3` Ctrl-W `>` makes it three times that. On the rail, and in a part folded, nothing. |
| Ctrl-W `=` | Puts the chat's panel and the column of tabs back to the widths they start with (see [the widths of the window's parts](#the-widths-of-the-windows-parts)). |
| `:` | Opens the line at the window's foot for a command. |
| `f` | Draws hints over what can be clicked or typed in, in the part with the keyboard: the rail, the list of chats, the chat, the stage's column of tabs, the settings, a project's card, or the stage, its tabs' bar and the tab shown. A page draws its own. With nothing there to click, as when the chat is folded away with the keyboard in it, over the whole window, as `F`. |
| `F` | Draws hints over the whole window, the page shown's among them, in one run of labels. |

Typing a label narrows the hints to those it starts; the one left is
clicked, or, if it is an input, gets the keyboard in insert mode. Esc
takes the hints away. What is scrolled out of sight, or under the
settings, a project's card or a menu, has no hint.

A lighter edge shows which part has the keyboard: the rail, the stage's
column of tabs, the stage or the chat. On the rail, in the list of chats
and in the column of tabs, a ring marks the row selected.

**The chat.** Its input's keys work the same in a rename's input, and in those of the settings and a project's card.

| Mode | Key | Does |
| --- | --- | --- |
| Insert | Esc | Goes to normal mode, the cursor on the character before it, as Vim's, and closes the list of commands or files over the input. It does not stop the agent. |
| Insert | Ctrl-W, Ctrl-U | Takes out the word before the cursor, or the line before it, as in Vim and a shell. In any input. |
| Insert | Cmd-V (or Ctrl-V) | Pastes. In the chat's own input, a picture on the clipboard, or picture files copied in the Finder, goes with the line in place of text, as picture files dropped on the chat do: each shows over the input as a tile, which a click opens on the stage and whose × takes out. Enter sends them with the line, or alone when the line is empty. PNG, JPEG, GIF and WebP go to the agent as they are; a picture in another format, longer than 2000 pixels on an edge or over 3.5 MB goes as a smaller copy. Text copied with a picture of itself, as from a spreadsheet, pastes as text. |
| Normal | `i`, `a`, `I`, `A` | Goes to insert mode at the cursor, after it, at the start of the line, or at its end. |
| Normal | `h`, `l`, `w`, `b`, `e`, `0`, `^`, `$` | Moves the input's cursor, which is on a character, by characters and words, and to the line's start, first character and end. |
| Normal | `x`, `X`, `d` and a motion, `dd`, `D` | Takes out the character, the one before, what the motion goes over, whole lines, or to the line's end. `diw` and `daw` take out the word, without or with its spaces. |
| Normal | `s`, `S`, `c` and a motion, `cc`, `C` | Takes out the same, and goes to insert mode in its place. `cw` changes the word, not the spaces after it. |
| Normal | `y` and a motion, `yy`, `Y`, `p`, `P` | Copies what the motion goes over, or whole lines, and puts what was copied after the cursor or before it; whole lines under or over its line. What is taken out or copied goes on the clipboard. |
| Normal | `u`, Ctrl-R | Undoes the last edit, and does it again. |
| Normal | `v`, `V` | Goes to visual mode, which selects characters or whole lines from the cursor, as the window's foot shows. Motions grow what is selected, `d` or `x`, `c` or `s`, and `y` take it out, change it or copy it, `v` and `V` switch or stop, and Esc lets it go. |
| Normal | Ctrl-C | Stops the agent. |
| Normal | Esc | Forgets a count typed. In a rename's input, the settings or a project's card, it closes them as Esc does without Vim. |
| Normal | `j`, `k`, Ctrl-D, Ctrl-U, `gg`, `G` | Scrolls the conversation a line, half its height, or to its ends. |
| Normal | `j`, `k`, Ctrl-D, Ctrl-U, `gg`, `G` | In the settings or a project's card, scrolls them the same. |
| Normal | `/`, `?`, `n`, `N` | Finds text in the conversation forward or back, out of sight too, and again either way: scrolls to it and selects it. |
| Normal | `]]`, `[[`, `gy` | Selects the conversation's next entry, or the one before, from the first in sight, scrolling to it; copies what is selected of the conversation. |
| Normal | Ctrl-W `k` | Moves the keyboard up to the conversation, as to a window of its own (see below). |

**The conversation.** Ctrl-W `k` from the chat's input gives the
keyboard to the conversation, in normal mode, with a cursor on the
start of what is selected, or else of the first row in sight. The
cursor stays where it was when the keyboard comes back. It goes
through the text as the conversation draws it, a row being a line as
it wraps.

| Mode | Key | Does |
| --- | --- | --- |
| Normal | `h`, `l` | Moves the cursor a character left or right along the line. |
| Normal | `w`, `b`, `e` | Moves it by words, on from one piece of text, as a paragraph or a code block, to the next. |
| Normal | `0`, `^`, `$` | Moves it to the start, the first character that is no space, or the end of its row. |
| Normal | `j`, `k` | Moves it a row down or up, keeping to where along the row it was, on into the next entry. |
| Normal | Ctrl-D, Ctrl-U, `gg`, `G` | Scrolls as from the input; the cursor goes to the row nearest it in sight, the first after `gg`, the last after `G`. A cursor the mouse scrolls out of sight comes back into it the same way. |
| Normal | `/`, `?`, `n`, `N`, `]]`, `[[`, `gy` | As from the input; the cursor goes to the start of what they select. |
| Normal | `v`, `V` | Goes to visual mode, which selects characters from the cursor's, or whole pieces of text, as a paragraph or a code block. Motions grow it, `y` copies it, `ga` hands it to the chat, `v` and `V` switch or stop, and Esc lets it go. |
| Normal | Ctrl-W `j`, `i`, `a` | Gives the keyboard back to the input, in normal mode, or in insert mode at its cursor or after it. |
| Normal | Ctrl-W `k` | Opens the list of the project's chats, with the keyboard in it. Ctrl-W `j` or Esc closes it. |
| Normal | Esc | Forgets a count typed. It does not stop the agent. |

**The rail and the list of chats.** `j` and `k` move the selection,
`3j` three rows, `gg` to the first and `G` to the last. Enter or `l`
opens what is selected: a project's chat, or the chat, with the
keyboard in its input. `o` opens a new chat in the project selected.

**The stage's column of tabs.** It comes with its selection on the tab
shown. `j` and `k` move the selection, with a count, `gg` and `G` too,
as on the rail; Enter or `l` shows the tab selected, with the keyboard
in it. `gt` and `gT` show another tab and the selection follows it.
Without Vim's keys the column takes no keyboard: a click on a row shows
its tab.

**The stage's tabs, in normal mode.**

| Tab | Key | Does |
| --- | --- | --- |
| Code, a document, the tree, changes, a page | `j`, `k`, Ctrl-D, Ctrl-U, `gg`, `G` | Moves the cursor or the selection, or scrolls, a line, half the tab, or to its ends. In code, `12G` goes to line 12. |
| Code, a document, a page, a terminal | `/`, `?`, `n`, `N` | Finds text forward or back, as typed, in any case unless it has a capital, and again either way. |
| Code | `h`, `l`, `w`, `b`, `e`, `0`, `^`, `$` | Moves the cursor by characters and words, and to the line's start, first character and end. `j` and `k` keep the character it goes to. Resting on a name, the cursor shows what the language server says of it, as the mouse does. |
| Code | `%`, `{`, `}` | Goes to the bracket that matches the one under the cursor, or the next on its line, of `()`, `[]` and `{}`, and to the empty line before or after, or the count's. |
| Code | `*`, `#` | Finds the whole word under the cursor, or the next on its line, forward or back. `n` and `N` find it again. |
| Code | `zt`, `zz`, `zb` | Scrolls the cursor's line to the top, the middle or the bottom. |
| Code | `v`, `V`, `y` | Selects characters, or whole lines, from the cursor's, and copies them. Escape stops selecting. |
| Code | `ga`, `gd`, `gr`, `K`, Ctrl-O, Ctrl-I | Hands the selection or the cursor's line to the chat, goes to the definition of the name under the cursor, or of its line's first name, lists where it is used, shows at once what the language server says of it, goes back, goes forward. |
| A document | `]]`, `[[`, `y`, `ga` | Selects the next block, a paragraph, heading, list item, code block or table cell, or the one before, from the first in sight, scrolling to it; copies what is selected, or hands it to the chat. |
| The tree | `l` or Enter, `h` | Opens what is selected, or closes its folder. A file opened goes on with the keyboard. |
| Changes | `]c`, `[c`, Enter | Selects the next stretch of changed lines, across files, or the one before, with a count that many, and scrolls it to the top. Enter opens the file selected, or the file of the stretch selected at its first changed line. |
| A page | `f`, `;t` | Draws hints over the page; typing a label clicks it, or with `;t` opens the link on a tab of its own. Esc takes the hints away. |
| Every tab but a playground | `t` | Opens the stage's + menu. In that menu, as when the + opens it, words that are no address, file or path are searched for on a new tab with the [`search`](#settingsjson) engine, and `!command` runs the command in a terminal; the menu says what Enter does. |
| A page | `H`, `L`, `r`, `o` | Goes back, forward, loads again, takes the keyboard to the address. |
| A page | `gi`, `yy`, `i` | Gives the keyboard to the first field, copies the address, goes to insert mode. Esc in a field goes back to normal mode. |
| A terminal | `j`, `k`, Ctrl-D, Ctrl-U, `gg`, `G` | Scrolls back through what scrolled off, and to the end. |
| A terminal | `V`, `y` | Makes what `/` found, or what the mouse selected, whole lines, and copies what is selected. |
| A terminal, an Android device | `i` (and `a` in a terminal) | Goes back to insert mode. |

**A terminal and an Android device.** As in Neovim's terminal mode,
insert mode sends every key to the program, Esc, Ctrl-W and `:` too, so
Vim, a pager or the shell inside works; an Android device gets Esc as
Back. Ctrl-\ Ctrl-N goes to normal mode, where the keys go nowhere but
to the table above. Ctrl-\ then any other key sends that key, so
Ctrl-\ Ctrl-\ sends Ctrl-\. Typing in a terminal shows its end again. When the program ends, a shell's tab closes, the stage's last tab
excepted, and a command's stays to be read; the keys go to normal mode.

**The line at the window's foot.** `:` opens it for a command, `/` and
`?` for text to find. Tab and Shift-Tab, or Ctrl-N and Ctrl-P, go along
the list over it of what the line can go on to, Up and Down through
what was typed before, Enter runs it and Esc closes it.

| Command | Does |
| --- | --- |
| `:q[uit]` | Closes the tab the stage shows. |
| `:st[op]` | Stops the agent's turn in the chat shown. |
| `:new` | Opens a new chat in the project. |
| `:o[pen]`, `:e[dit]` | Opens a URL in the page shown, or a file. Other words are searched for in the page shown, and `!command` runs the command in a terminal. |
| `:t[abopen]` | Opens a URL or a file on a tab of its own, or searches for other words there. |
| `:set[tings]` | Opens the settings. |
| `:re[load]`, `:ba[ck]`, `:fo[rward]` | Loads the page shown again, goes back, goes forward. |
| `:ch[at]` | Shows the chat of the project whose name fits. |
| `:pro[ject]` | Chooses the project whose name fits. |
| `:h[elp]` | Lists the commands. |

A name with `::` in it runs Cox's action of that name, as
`:workspace::NewChat`.

## `agents.json`

A list of the agents you use, each with a name and a command. `NAME=value`
before the program sets its environment, as on a shell's command line.

```json
[
  {"name": "Claude", "command": ["CLAUDE_CODE_ENABLE_TODO_TOOLS=1", "npx", "-y", "@agentclientprotocol/claude-agent-acp"]},
  {"name": "Codex", "command": ["npx", "-y", "@agentclientprotocol/codex-acp"]},
  {"name": "Gemini", "command": ["npx", "-y", "@google/gemini-cli", "--acp"],
   "env": {"GOOGLE_CLOUD_PROJECT": "my-project"}}
]
```

`env` sets the agent's environment too, a value for each variable's
name. Where the command sets the same variable, the command's value
holds. The settings screen shows the names of what `env` sets, not the
values, and you change them in the file.

A value may be a secret, such as an API key, so Cox keeps `agents.json`
readable by you alone (mode 0600), and makes it so again when it reads
one that others can read. Cox's logs do not hold the values.

A chat can also switch to an agent of the
[ACP Registry](https://agentclientprotocol.com/get-started/registry)
without it being listed here. `COX_REGISTRY` names another registry to
use, such as a mirror.

## `mcp.json`

The MCP servers your agents are handed, each by a name of lowercase
letters, digits, `-` and `_`. The **MCP servers** pane of the settings
card lists them, then every server Cox knows that the file does not
list. Each change there is of one key, and what else the file holds
stays as you wrote it.

```json
{ "mcpServers": {
    "notion": {},
    "linear": { "off": true, "chats": ["project"] },
    "slack": { "oauth": { "client_id": "123.456", "client_secret": "…" },
               "allow": ["slack_read_*", "slack_search_*"] },
    "playwright": { "binary": "/opt/homebrew/bin/npx" },
    "in-house": { "url": "https://mcp.example.com/mcp" },
    "files": { "command": "npx", "args": ["-y", "files-mcp"],
               "env": { "FILES_TOKEN": "…" } } } }
```

An entry with `url` is a remote server, and one with `command` is a
program your agents run. An entry with neither, named as a server Cox
knows, is reached as Cox knows to reach it, and holds only what you
chose of it: turning such a server on in the pane writes `{}`.
`Custom…` adds any other server, by its address or its command.

| Key | What it says |
| --- | --- |
| `off` | `true` hands the server to no agent, and keeps the entry, with its tokens. |
| `chats` | Which chats get it: `"all"`, as when left out, or a list of `"project"`, `"home"` and `"standing"`. |
| `allow` | The tools its agents call without asking, as patterns of their names, where `*` stands for any run of characters. |
| `url` | A remote server's address: `https`, or `http` to this machine. |
| `oauth` | Of a remote server: `client_id` and `client_secret`, a client you made with its provider; `redirect`, where the provider sends the browser back, by default `http://localhost:8271/callback`; `scopes`, by default those the server offers. |
| `command`, `args`, `env` | A program's name on the `PATH`, or its whole path, what it is run with, and the variables set for it. |
| `binary` | The whole path of the program that runs as `command`, of those this machine has, with the same name. Left out, the first found runs, as after `Use first found` in the pane. A change of `command` to another program in the pane takes it out. |

The servers Cox knows:

| Name | Server | Reached as |
| --- | --- | --- |
| `notion` | Notion | `https://mcp.notion.com/mcp` |
| `linear` | Linear | `https://mcp.linear.app/mcp` |
| `slack` | Slack | `https://mcp.slack.com/mcp`, with a client ID of yours |
| `github` | GitHub | `https://api.githubcopilot.com/mcp/`, with a client ID of yours |
| `sentry` | Sentry | `https://mcp.sentry.dev/mcp` |
| `atlassian` | Jira & Confluence | `https://mcp.atlassian.com/v1/mcp` |
| `stripe` | Stripe | `https://mcp.stripe.com` |
| `vercel` | Vercel | `https://mcp.vercel.com` |
| `intercom` | Intercom | `https://mcp.intercom.com/mcp` |
| `huggingface` | Hugging Face | `https://huggingface.co/mcp` |
| `context7` | Context7 | `https://mcp.context7.com/mcp` |
| `neon` | Neon | `https://mcp.neon.tech/mcp` |
| `supabase` | Supabase | `https://mcp.supabase.com/mcp` |
| `canva` | Canva | `https://mcp.canva.com/mcp` |
| `monday` | monday.com | `https://mcp.monday.com/mcp` |
| `paypal` | PayPal | `https://mcp.paypal.com/mcp` |
| `webflow` | Webflow | `https://mcp.webflow.com/mcp` |
| `cloudflare` | Cloudflare | `https://mcp.cloudflare.com/mcp` |
| `honeycomb` | Honeycomb | `https://mcp.honeycomb.io/mcp` |
| `posthog` | PostHog | `https://mcp.posthog.com/mcp` |
| `grafana` | Grafana | `https://mcp.grafana.com/mcp` |
| `granola` | Granola | `https://mcp.granola.ai/mcp` |
| `clickup` | ClickUp | `https://mcp.clickup.com/mcp` |
| `playwright` | Playwright | `npx -y @playwright/mcp@latest` |
| `chrome-devtools` | Chrome DevTools | `npx -y chrome-devtools-mcp@latest` |
| `memory` | Memory | `npx -y @modelcontextprotocol/server-memory` |
| `sequential-thinking` | Sequential Thinking | `npx -y @modelcontextprotocol/server-sequential-thinking` |
| `fetch` | Fetch | `uvx mcp-server-fetch` |
| `git` | Git | `uvx mcp-server-git` |
| `time` | Time | `uvx mcp-server-time` |

An entry of one of these names that writes `url` or `command` itself is
reached as it says. One that writes `args` alone runs the known program
with those.

### Connecting a remote server

`Connect` in the pane opens the provider's page in your browser. Cox
listens at `redirect` for the browser to come back; where it is not an
address of this machine, the pane takes the address the browser ended
at, pasted. `Open browser` opens the page again while Cox waits.
Connecting does not turn a server on, and a server that is
off stays connected.

With no `oauth.client_id`, Cox registers itself as a client with the
server's provider ([RFC 7591](https://www.rfc-editor.org/rfc/rfc7591))
the first time you connect, and asks as that client from then on. A
provider that registers no client, as Slack's and GitHub's, needs one
you made there: the pane says `Needs client ID`, and takes the id, and
the secret if it has one, under `Override`. A client you wrote is
always the one used.

Cox keeps a server's tokens in `state/mcp/<name>.json` and the client it
registered itself as in `state/mcp/<name>.client.json`, both in the data
folder and readable by you alone. `Disconnect` forgets the tokens and
keeps the client. Taking the entry out of `mcp.json` forgets both.

`mcp.json` may hold a secret, so Cox keeps it readable by you alone
(mode 0600), as it does `agents.json`. The settings screen never shows
a client's secret, and shows what `env` sets only in its input under
`Override`. Neither is in Cox's logs, nor in what `cox --inspect state`
says.

## The workflow folder

The workflow folder holds how you work with Cox, whatever the project.
Every file is optional; where one is missing, Cox uses its own, which is
a good starting point to copy.

| File | What it is | Cox's own |
| --- | --- | --- |
| `COX.md` | What every chat's agent is told first, before the project's `COX.md`. | [`cox.md`](../crates/coxd/src/agent/instructions/cox.md) |
| `wiki/save.md` | What "Save to wiki" asks the agent. | [`wiki/save.md`](../crates/coxd/src/chats/workflow/wiki/save.md) |
| `icon/generate.md` | What "Generate", under the icon on a project's card, asks an agent. `{name}` stands for the project's name. | [`icon/generate.md`](../crates/coxd/src/chats/workflow/icon/generate.md) |
| `subagent/reports.md` | What an agent that ran subagents with `agent` in the background is told, unasked, of those that ended their turn or came to ask you while it did not wait for them with `agent_report`: in one line, once its own turn is not running. `{reports}` stands for their reports, each as `subagent/ended.md`, `subagent/background.md`, `subagent/settled.md` or `subagent/asks.md` says. | [`subagent/reports.md`](../crates/coxd/src/chats/workflow/subagent/reports.md) |
| `subagent/ended.md` | A subagent's report in `subagent/reports.md`, once it ended its turn. `{number}` and `{name}` stand for its chat's number and name, `{said}` for what it last said, cut to 2000 characters. | [`subagent/ended.md`](../crates/coxd/src/chats/workflow/subagent/ended.md) |
| `subagent/background.md` | A subagent's report in `subagent/reports.md`, once it ended its turn while what it runs in the background, as a command it left running, goes on. `{background}` stands for what runs, beside what `subagent/ended.md` takes. | [`subagent/background.md`](../crates/coxd/src/chats/workflow/subagent/background.md) |
| `subagent/settled.md` | A subagent's report in `subagent/reports.md`, once what `subagent/background.md` told runs in the background ended. It takes what `subagent/ended.md` takes. | [`subagent/settled.md`](../crates/coxd/src/chats/workflow/subagent/settled.md) |
| `subagent/asks.md` | A subagent's report in `subagent/reports.md`, as it waits for you to answer. `{asking}` stands for what it asks, beside what `subagent/ended.md` takes. | [`subagent/asks.md`](../crates/coxd/src/chats/workflow/subagent/asks.md) |
| `subagent/ci.md` | What follows a subagent's report in `subagent/reports.md`, once CI ended on a pull request it opened with `gh pr create`. `{url}` and `{title}` stand for the pull request, `{outcome}` for `passed` or `failed`, and `{failed}` for the checks that failed, if any. | [`subagent/ci.md`](../crates/coxd/src/chats/workflow/subagent/ci.md) |
| `ci/ended.md` | What the agent of a chat you opened is told, unasked, once CI ended on a pull request it opened with `gh pr create`: in a line of its own, once its turn is not running, for it to go on, as to merge or fix what failed. `{number}`, `{title}` and `{url}` stand for the pull request, `{outcome}` for `passed` or `failed`, and `{failed}` for the checks that failed, with their links, if any. | [`ci/ended.md`](../crates/coxd/src/chats/workflow/ci/ended.md) |
| `map/make.md` | What the prompt `make_map`, which an agent's client offers as a slash command, has the agent do to make the C4 map of the repository with you: one system among its people and the systems outside, the containers inside it, which are the programs that run on their own and the stores of its data, and the parts of a large container. The agent writes it as the components of `.ael/` and their roles and places in `.cox/`, in the checkout or in the project's `ael/<repository>/`, as the project keeps them (see [Maps](#maps)). `{around}` stands for who uses the system and what is around it, as you gave it. Cox reads the file each time the prompt is asked for, and puts how the files of such a map are written after it, then where the project keeps them. | [`map/make.md`](../crates/coxd/src/chats/workflow/map/make.md) |
| `map/draft.md` | What the prompt `draft_map` has the agent do to make the C4 map of the repository with you from what Cox reads of it: ask the tool `draft_map` what the build files, the infrastructure code and the imports say is there, settle with you the system, who uses it and what is around it, and answer Cox only what the files cannot say, as one JSON value. Cox writes `.ael/` and `.cox/` itself from that, where the project keeps them (see [Maps](#maps)), and checks them. `{around}` stands for who uses the system and what is around it, as you gave it. Cox reads the file each time the prompt is asked for, and puts only where the project keeps them after it: the tool tells the form of the answer. | [`map/draft.md`](../crates/coxd/src/chats/workflow/map/draft.md) |
| `contract/make.md` | What the prompt `make_contract` has the agent do to make a [contract](#contracts) with you: survey the Map and the boundaries to what is outside, agree with you on what is promised of what is seen there before it reads how the code does it, write a [Quint model](#the-quint-model-of-a-contract) of the code as it is, search it with TLC, and tell you what holds, what breaks and what there is to choose. `{name}` stands for the contract's name and `{about}` for what it is to promise, as you gave them. Cox reads the file each time the prompt is asked for, and puts how a contract of `invariants` and a model is written after it, so that your text needs only the steps. | [`contract/make.md`](../crates/coxd/src/chats/workflow/contract/make.md) |
| `triggers/*.md` | Triggers that run in every project. See [Triggers](#triggers). | none |

## Triggers

A trigger is a Markdown file that runs on an event in a chat: in
`triggers` in your workflow folder, for every project, or in
`triggers` in a project's folder, for that project. Its name is the
file's name. The front matter says when it runs and who runs it; the
rest is what is done.

```markdown
---
on: turn.end
when:
  changed: ["**/*.rs", "!target/**"]
by: new
allow: [read:*, search:*, execute:git diff*]
---

Read this turn's diff. If anything could be simpler, say where and how.
Change nothing.
```

### `on`

The event, or a list of events:

| Event | When it runs |
| --- | --- |
| `turn.end` | A turn ends. If it fails, the chat's agent is told what it found, as the next turn. |
| `wiki.written` | The agent writes a wiki page. `wiki.written: {page: "research/*"}` limits it to the pages the globs match. |
| `chat.open` | A chat opens, once its agent has started. |
| `plan.changed` | The agent changes the plan you left it to. |
| `permission.asked` | The agent asks your permission. The trigger gathers what you need to answer; it decides nothing. |
| `schedule` | At the times `cron` says. See [Schedules](#schedules). |

Triggers of events other than `turn.end` and `permission.asked` run once
the chat waits for you, and what they find stays in the conversation;
the agent is not told.

### `when`

| Key | Meaning |
| --- | --- |
| `changed` | Globs of the chat's folder; a glob starting with `!` leaves files out. The trigger runs only when a matching file changed since it last ran in the chat, or else since the last commit. |

### `by`

| Value | Who runs it |
| --- | --- |
| `shell` | The rest of the file runs as a command in a terminal on the stage. It passes when it exits 0. It can show a picture or video by printing `![caption](path)` on a line of its own. |
| `this` | The chat's own agent is told the rest as its next turn, once for each line of yours. Does not run on `permission.asked`. |
| `new` | An agent of its own, with the same command as the chat's, in the chat's folder, with none of Cox's tools. It ends its reply with `PASS`, or `FAIL: ` and what the chat has to act on. It keeps one session while the file stays the same. |
| `standing` | The standing thread is told the rest as its next turn. Only on a schedule in your workflow folder. See [Waking the standing thread](#waking-the-standing-thread). |

### `allow` and `reject`

The permission requests of a `new` agent that Cox answers for you. A
request both match is rejected; the rest are asked of you. A pattern
matches the call's title, as the conversation shows it, with `*` for any
run of characters, such as `Edit src/main.rs`. It can start with one of
ACP's kinds of tool call and a `:`, to match that kind whatever the agent
names its tools: `read`, `edit`, `delete`, `move`, `search`, `execute`,
`think`, `fetch`, `switch_mode` or `other`. For example, `edit:*`
matches every edit, and `execute:cargo test*` a command that starts with
`cargo test`.

A pattern matches a command's words, as the shell hands them to it, one
space between, and allows only a command the shell runs alone: none
with `;`, `&`, `|`, `<`, `>`, `(`, `)`, `$`, a backtick, `*`, `?`, `[`,
`{`, `}` or `#` out of quotes, a `$` or backtick in double quotes, a `^`
that starts a word, or a new line, and none with a flag that has it run
another program or write a file, such as `find`'s `-exec` and
`-delete`, `rg`'s `--pre` or `git`'s `--output`. A command that checks
or tests the project, `cargo test`, `cargo check`, `cargo clippy`,
`pytest` or `go test`, is allowed only with what picks what it checks
and how much it says: packages, targets, features, names of tests,
paths in the folder, `-k`, `-run` and the like, and after
`cargo clippy --` the lints to deny, warn of, allow or forbid.

Without `allow` and `reject`, a `new` agent may read and search, and
run the usual tests, such as `git diff` and `cargo test`, and
`npm test`, `make test` and `cargo xtask ci` only as they are, with
nothing after them.

### Schedules

A trigger `on: schedule` opens a new chat at the times it says, whether
a window is open or not, and sends the rest of the file as its first
line, as you.

```markdown
---
on:
  schedule:
    cron: "0 9 * * *"
by: new
project: notes
allow: [fetch:*, search:*]
---

Find out what changed in Rust since {last}. Keep each source you read
with raw_keep, under the topic `{name}`, then write what changed, with
the sources it comes from, to a page of the wiki, `research/{name}`.
```

| Key | Meaning |
| --- | --- |
| `cron` | The times it runs, in local time, as cron writes them: minute, hour, day of month, month and day of week. `0 9 * * 1-5` is nine on weekdays; `0 */6 * * *` is every six hours. |
| `by` | `new`, or `standing` to [wake the standing thread](#waking-the-standing-thread) instead. Without it, `new`. |
| `project` | The project the chat works in, by name, in `projects` in the home; Cox makes its folder if needed. Without it, the chat works in the home, or, for a project's trigger, in the project. |
| `allow`, `reject` | As above. |

In the first line, `{name}` stands for the trigger's name, `{now}` for
when it runs, and `{last}` for when it last ran, or `never`. A schedule
that missed runs, as while the machine slept, runs once; one whose last
chat is still at work waits, also when Cox started again and had that
chat go on.

#### Waking the standing thread

A schedule in your workflow folder that says `by: standing` opens no
chat. At its times, the rest of the file goes into the standing thread,
the one conversation that belongs to no project, as its next turn.

```markdown
---
on:
  schedule:
    cron: "0 * * * *"
by: standing
---

Look at what changed since {last}: CI and reviews of my open pull
requests, and the chats that wait for me.
```

- It takes `cron` only. `project`, `allow` and `reject` are refused: the
  thread works in the home, and may read, search and fetch without
  asking, however it was woken.
- A project's own trigger cannot say `by: standing`.
- With the text, the thread's agent is told which schedule woke it and
  when it last did. It is told the projects again when they changed
  since a wake last told them.
- A wake that comes due while the thread is at work, or asks you
  something, waits. It goes once the thread is free, once for however
  many times passed. The same holds across a restart of Cox.
- When `coxd` stops while the wake's turn runs, the turn goes on as
  `coxd` starts again, once, as a chat's does. When it stops under that
  one too, the thread shows its turn as cut off.

The thread also books wakes of its own, to look again at what it
started or promised: once each, with what it is to look at then. A
booked wake goes as a schedule's does, and waits the same way.

- At most 5 are booked at once, none sooner than 2 minutes or later
  than 30 days ahead.
- They are kept across a restart of Cox. One whose time passed while
  Cox did not run goes once.
- The thread's float lists them under its head, and the phone's page
  under the thread's pill: `Booked`, when, and what for. `Remove` takes
  one back.

##### As chats end or ask

The standing thread is woken by itself, with no trigger, on the chats
that ended a turn or ask you something, so that you need not look into
each. It tells you what needs you.

To turn it off, say so in [`settings.json`](#settingsjson):

```json
{"standing": {"chats": false}}
```

- It is told of a chat of yours whose turn ended, and of any chat that
  comes to ask you something: to allow a tool call, a question, or to
  log in.
- What happens within 2 minutes of the first goes in one wake. Its line
  names each chat by its title and its project, with how what it last
  said starts, or all of what it asks.
- A wake that tells of a chat that ended never ends quietly: the thread
  tells you of each such chat, by its title and project, even when it
  needs nothing of you. A wake on chats that ask alone may end quietly,
  as what they ask notifies you by itself.
- A chat you look at as it happens, in the window or on the phone's
  page, is left out. So is one you looked at, or answered, before the
  wake went. When none is left, nothing wakes the thread.
- The thread's own turns never wake it. The chats it opened report to
  it already, and are left out.
- While the thread is at work, or asks you something, what happened is
  kept, and goes in one wake once it is free. It is not kept across a
  restart of Cox.
- The wake's row says `Chats` and how many chats it tells of, as
  `Chats · 2 chats`.
- No trigger asks for it: one that says `by: standing` on `turn.end` or
  `permission.asked` is refused.

##### As Cox starts

The standing thread is woken by itself each time `coxd` starts again:
after an update, a restart or a crash, and as you log in. What ran as
the last `coxd` stopped went with it, so the thread looks over the chats
that stopped, and sends a line to those whose work is not finished.

To turn it off, say so in [`settings.json`](#settingsjson):

```json
{"standing": {"start": false}}
```

- Only a thread that is there is woken: none is made for it.
- `coxd` itself has the chats whose turn it went under go on. The wake
  names them, for the thread to leave them be.
- The wake then tells the chats that stopped, of those not marked done
  that do not work now: each by its title and its project, with how it
  stopped, how far its plan went, and when it last moved.
  - One whose turn was cut off and that `coxd` did not have go on.
  - A subagent that ran something behind its turn after its report was
    heard. `coxd` marks it done as it starts, and a line reopens it.
  - One whose turn had ended. `coxd` does not keep what a chat left
    running in the background, so the thread reads the chat to tell
    whether work of it went.
- A chat that rested for more than a day before the last `coxd` stopped
  is left out, as is one that took a turn since `coxd` started. At most
  20 are told, the last that moved first.
- The thread sends a line with `agent_continue` to each chat that has
  work left, and tells you which. When it sent none and nothing needs
  you, the wake ends quietly, as a schedule's does.
- While the thread is at work, or asks you something, the wake waits,
  and goes once the thread is free, as the chats stand then.
- When `coxd` stops again while the wake's turn runs, the next start
  sends the wake anew, once.
- The wake's row says `Start` and how many chats it tells of, as
  `Start · 2 chats`. On the ruler its mark is on the lane of the chats.

##### The wakes on a ruler

The thread's float, under its head, and the phone's page, under the bar
of its `Cox` side, show the thread's wakes on a ruler of time: 24 hours
with now at three quarters, or 6 hours, moved earlier and later by half
of that, with `Now` to come back.

- A wake is on the lane of what woke the thread: `Schedule`, `Booked`
  or `Chats`.
- Its mark says what it came to: a short grey tick for `Nothing found`,
  a dot for `Found`, a ring for `Due`, a schedule's next times and the
  wakes booked. A booked wake due after the span shown is counted at the
  end of its lane, as `1 later`. A stretch in which nothing woke the
  thread is empty.
- The mouse resting on a mark says when, what woke the thread, what the
  wake came to, and one line of it: the chats a wake on chats tells of,
  or how what a wake that found something told starts.
- A click on a wake that found something shows its turn in the
  conversation. On one that found nothing, it opens the wakes that found
  nothing around it, where they were; `Hide` puts them away. On a booked
  wake that is due, it marks its row, where `Remove` is. On the phone's
  page, a tap says the same under the ruler, with `Show` and `Hide`.
- The wakes that found nothing show on the ruler alone, and in the
  conversation only while opened from it.

## A project's own files

A project keeps these in its folder, `projects/<name>` in Cox's home,
beside its `directories/`. An earlier Cox read all but `COX.md`,
`wiki/` and `raw/` from `.cox/` in the folder; it reads them there no
more, so move them up out of it.

| File | What it is |
| --- | --- |
| `COX.md` | What the project's chats' agents are told first, after the workflow's `COX.md`. |
| `triggers/*.md` | The project's [triggers](#triggers). |
| `wiki/` | The project's own wiki, for what holds only of it. Only its chats see it. |
| `raw/` | The project's own sources, what its chats read (`raw_keep`), as they read it. Only its chats see them. |
| `contracts/<name>/` | The project's contracts, a folder each: the contract, its runs with what their checks found, and its evidence; a repository of the project keeps its own the same way. See [Contracts](#contracts). |
| `traces/<name>.json`, `traces/<name>.itf.json` | The traces that are no run of one contract, and `traces/<name>.lens.json`, the lenses ITF traces are drawn through; a repository of the project keeps its own the same way. See [Traces](#traces). |
| `ael.json` | Where the project keeps the AEL of its repositories: `{"kept": "project"}`, in `ael/` here, or `{"kept": "repository"}`, in each checkout. The switch **Keep it in the repository** on the card that makes a project and on the project's card writes it. See [Maps](#maps). |
| `ael/<repository>/` | The AEL of the directory `<repository>`, while the project keeps it: its `.ael/`, its `.cox/`, and the folders of the contracts they declare, one for the directory's checkout and all its worktrees. |
| `plugins/<name>/` | A [plugin](#plugins): a view of the project's own on the stage. |
| `servers.json` | Language servers for the project. See [Language servers](#language-servers). |

### Language servers

Cox starts a language server for a code tab's language:
`rust-analyzer`, which Cox downloads the first time it needs it,
`gopls`, and `terraform-ls` for Terraform's files (`.tf`, `.tfvars`, and
the `.tf*.hcl` and `.policy*.hcl` kinds), which Cox installs with `go
install` the first time it needs them (so `go` has to be on `PATH`),
`quint-language-server` for [Quint](https://quint.sh) (`.qnt`), which Cox
installs with `npm install` the same way (so `npm` and `node` have to be
on `PATH`; the server itself leaves two files in your home folder,
`quint-lsp.log` and `quint-lsp-worker.log`), or `pyright-langserver`, `typescript-language-server` or
`clangd`, if it is on `PATH`. You name
servers of your own, for every project, in `servers.json` in the
[data folder](#the-data-folder), as the settings screen's "Language
servers" does, and a project names its own in `servers.json` in its
folder, both in the same form as Cox's
[`servers.json`](../crates/cox-editor/src/lsp/servers.json):

```json
{
  "servers": {
    "rust-analyzer": {
      "settings": {"rust-analyzer": {"cargo": {"features": "all"}}}
    },
    "gopls": null,
    "zls": {
      "command": ["zls"],
      "languages": ["zig"],
      "markers": ["build.zig"]
    }
  }
}
```

Each server, by name, has:

| Key | Meaning |
| --- | --- |
| `command` | The command that starts the server. |
| `languages` | The languages it serves, as LSP names them (`rust`, `python`, `typescriptreact`, ...). |
| `markers` | Files a folder of such a project has. |
| `initializationOptions` | Sent to the server as it starts. |
| `settings` | Sent by section, as the server asks for them. |
| `source` | Where Cox gets the server's program, instead of finding it on `PATH`. Not in a project's `servers.json`. |
| `version` | The version of the program Cox gets from the `source`. |

A project's server for a language goes before yours, and yours before
Cox's. For a server Cox already knows, each key the file gives replaces
Cox's, as for `rust-analyzer` above; `null` turns the server off, as for
`gopls` above.

#### Where Cox gets a server

Where a server's program comes from, its `source`, is Cox's to say, and
yours, in your `servers.json`, along with the version you use by
default. A project says only which `version` it uses:

```json
{"servers": {"rust-analyzer": {"version": "2026-10-01"}}}
```

A `source` is one of:

| Source | Meaning |
| --- | --- |
| `{"github": "<owner>/<repo>", "asset": "...", "program": "..."}` | The `asset` of the GitHub release tagged with the version, and the `program`'s path in it once unpacked. Cox checks the asset by the SHA-256 GitHub gives of it, and does not download an asset GitHub gives none of. |
| `{"go": "<package>"}` | The Go package, installed with `go install <package>@<version>`, which checks it by Go's checksum database. |
| `{"npm": "<package>"}` | The package of npm, installed with `npm install <package>@<version>`, which checks it by the hash the registry gives of it. No install script runs. The program is the one of the package that `command` names. |

In `asset` and `program`, `{version}` stands for the version, `{target}`
for the platform as Rust names it (`aarch64-apple-darwin`,
`x86_64-unknown-linux-gnu`, ...), and `{os}` and `{arch}` for it as Cox
does (`darwin`, `linux`; `aarch64`, `x86_64`). Cox's own `rust-analyzer`
is
`{"github": "rust-lang/rust-analyzer", "asset": "rust-analyzer-{target}.gz", "program": "rust-analyzer-{target}"}`.

Cox keeps each version apart, in `cache/servers/<name>/<version>` in
its data folder, so projects that use different versions of a server
each run their own. A file that gives one of Cox's servers a `command`
and no `source` runs that command instead, as `["rust-analyzer"]` to
run the one on `PATH`.

The environment says a server's version and source again, over the
files: `COX_SERVER_<NAME>_VERSION` and `COX_SERVER_<NAME>_SOURCE`, the
source as JSON, `<NAME>` being the server's name upper-cased with `_`
for what is not a letter or a digit, as
`COX_SERVER_RUST_ANALYZER_VERSION`. Cox reads its environment as it
starts, so these hold for every project.

### Maps

A map shows a repository of the project as boxes, as the C4 model has
them: the system among the people who use it and the systems around it
at the top, the containers inside the system, the parts inside a
container, and down to the types and functions of the code each box
owns. It is drawn
from a specification of the repository, which you and the agents keep in
two folders: `.ael/`, the repository's components, interfaces and
states in AEL, which the program `ael` reads and checks against the
code, and `.cox/`, a KCL package of what Cox adds to them, as what each
component is in C4's words, where it runs, and what crosses each
boundary. Cox runs `ael` and `kcl` itself each time the map is shown,
and reads the specification as it is saved, committed or not. The
agent's prompts `make_map` and `draft_map` have it write the
specification with you (see [the workflow folder](#the-workflow-folder)).
The project has the map of a repository as `<repository>/ael`, as
`app/ael`, and a chat that works in a checkout of the repository, as a
worktree, has it as `ael`.

Each project chooses where the specification of its repositories is
kept, with the switch **Keep it in the repository** on the card
that makes a project and on the project's card, which the file
`ael.json` in the project's folder says. Off, as a new project has it,
the project keeps it in `ael/<repository>/` in its own folder: one
specification for the directory's checkout and all its worktrees, on no
branch, of which Git sees nothing. Cox then runs `ael` on a copy of the
checkout's files with the specification laid over it, and writes nothing
in the checkout; an `.ael/` or a `.cox/` the checkout has is not read. On,
it is in each checkout, at its root, on its branch, where a commit keeps
it. A project that had one in a checkout before it had the choice reads
it there still. Switching moves no file: to take a specification from one
place to the other, move `.ael/`, `.cox/` and the folders of the
contracts yourself. Renaming a directory on the project's card renames
its folder in `ael/` with it. A folder that is no project of Cox's, as a
checkout `cox --check` reads in CI, reads its own `.ael/`.


The top has the system in its middle. Left of it stand the people, and
the systems around that start a line to it; right of it the rest. A
level holds the components the specification says are inside the one it
opens, placed as the lines between them flow. The level inside the
system has all that is around the system beside it, and a level further
down keeps around it all that the level above shows, moved aside to
make room: the Map draws faint what the open box's lines do not reach.
A component expanded beside one that is already expanded leaves it so, and
each has its own `−` to collapse it. A library that several of them hold is
drawn once, in the one expanded first.
A card is one size, however long its name: a long name takes two lines,
and what fits on neither is cut short. Under its name a card says what
the component's `runtime` is, in a few words, or else the folder of the
files it owns; pointing at the card tells all it owns.

A component whose role in `.cox/` is `library` is code that runs nowhere
on its own and that several containers link, with a responsibility of
its own. It is no box in the level of the system. It stands in the
level of each container beside it that has components inside and one of
whose components says `uses` of it, or of a library that uses it: the
same box in each, which opens on the same inside from either, with the
lines of that container alone. A line to it crosses no place, since it
runs where the container that links it runs, and its role says none. A
library that no such container uses is on the map nowhere, which the
Map lists with what it left out. The role is of version 0.3.0 of the
package `cox`, so the `.cox/kcl.mod` of a map with a library names the
tag `kcl-cox-v0.3.0` or a later one.

The lines are those the specification says: one for each boundary
`.cox/` tells, from its one end to its other, drawn both ways where the
boundary goes both ways; one for each `uses` that no boundary between
the same two components tells; and one from each component that
consumes an interface no boundary is of to each that implements it. On
each level a line is drawn between what stands there for its two ends.

Cox reads the rest from an index of the code: the types of the files
each component owns, their fields and functions, and the functions that
are of no type, where each is used and what each calls. A box that owns
code and has no components inside it opens on a level of its types and,
beside them, the functions of no type that its modules hold, tests left
out; one inside another function is told as part of that. A route that a
program registers with [Hono](https://hono.dev) is such a function too,
named by its method and its path, as `GET /brands`, wherever it is
registered: what its handlers call is its own, and the function that
registers it is where it is used. One whose method or path the code
works out as it runs is told as part of the function that registers it.
There, a line goes from a function of no type to each type and function
it names, and between types where a field of one names the other; one
that only a function of a type naming the other makes is drawn while one
of the two is chosen. The types and functions of the files a component
owns beside the components inside it are on the map and in no level.
What changed in the code shows on the boxes it falls in. Until the code
is indexed, the map has its boxes and no types or functions.

A map is told from whoever starts the system working: its drivers. A
person who starts a line at the top is one, and so is a system around
that starts one and that nothing but our system has a line to, as a
clock or a build; a system people use ours through is none. Opened, the
Map shows the drivers alone; choose one, in the bar under the map's
name or by its card, and it shows what that driver sets working, and
nothing else: the boxes, the types and functions inside them, and the people and
systems around, placed anew so that no room is left for the rest.
"Everything" shows all of the map, whoever starts it. A map with no
drivers is shown whole.

What a driver sets working is what is reached from it: along the lines,
each from the end that starts it, through the people and systems on the
way and into the boxes, and from there along the code, the way it goes:
what a type's functions call and name, and what its fields hold. A line
drawn both ways is followed only from the end the specification says
first to start it. A type's detail names the drivers that reach it, as
"Reached from: User, Clerk", to tell whom a change to it touches. The
page's address names the driver first, as `#user/app/server`, and `*`
there is all of the map; the agent's `show_map` takes the same as
`driver`.

A role in `.cox/` can say where its component runs: `place` names the
place by an id, and `place_name` what it is called; or `runs_on` says
it in words, which name the place too. A place is a process, a device
or a service, which fails as one. A component whose role says none is in
the place of the nearest component it is inside of whose role says one.
The Map draws each box in its place's colour, so a line between two
colours goes from one place to another: what it carries can be lost, come
twice, or come late. **Places**, in the bar at the top, opens a legend of
the places in view. Point at one to light the boxes that run in it, or
press it to keep them lit until you press it again.

A boundary that `.cox/` says is `irreversible` has an effect outside
the system that cannot be taken back, as a message sent or a payment
made. The Map marks its line at the line's `to` end.

The Map's States panel lists each state the specification declares,
with the component that keeps it, the components whose operations write
it, and the drivers whose slices show each of those. Choosing a state
lights the box it is kept in.

The Map lists its findings behind **Findings**, in the bar at the top. A
finding says what is wrong, where in the code, and whether to change the
specification or the code. There are two reasons for one:

- The specification and the code disagree, which the agent calls drift.
  `ael check` finds the specification wrong, or the indexes show the code
  laid out otherwise than the specification tells, as a module no box
  shows, or a dependency no line says. Talk it through with the agent,
  then fix the specification or change the code.
- The two agree, and the code itself mixes what is apart, which the agent
  calls the code's grain. A module is of several responsibilities, which
  hardly use one another and which other components use each on its own;
  or the components of a level are no independent peers, as where most of
  them use one another in a ring. If you want it finer, change the code
  first, and the specification with it. How much there is says nothing of
  this: a schema of many types and a catalog of many components are no
  findings.

Press a finding in the list to go to its box; the list stays open for the
next. A box counts the findings on it and on what is inside it in one
chip: press the chip to read them. A dependency no line says is drawn as
a dashed line, which you can press too.

The agent's `show_map` tool opens the Map at a box or a type, and
answers what is there, with the drift, and the code's grain apart from
it. The conversation keeps a row for each map the agent showed, which
opens it there again: on the stage, or on the phone, over the chat.

For a repository whose components own files, `coxd` indexes the commit
the repository has checked out, not what is not committed, by the files
at the repository's top:

| Language | When the top has | Indexer |
| --- | --- | --- |
| Rust | `Cargo.toml` | `rust-analyzer`, as Cox downloads it for the [language server](#language-servers) |
| TypeScript | `tsconfig.json` | `scip-typescript`, run with `npx` |
| JavaScript | `package.json` and no `tsconfig.json` | `scip-typescript`, run with `npx` |
| Python | `pyproject.toml`, `setup.py` or `setup.cfg` | `scip-python`, run with `npx` |
| Go | `go.mod` | `scip-go`, which Cox installs with `go install` |

A repository of several packages may have these files in the packages'
folders only. Cox then indexes the folders its top names, all in one
index, with their paths from the top:

| Language | When the top has | Cox indexes |
| --- | --- | --- |
| Go | `go.work`, and no `go.mod` | the modules it uses, each a folder with a `go.mod` |
| TypeScript | `package.json` with `workspaces`, or `pnpm-workspace.yaml`, and no `tsconfig.json` | the packages they name, as `apps/*`, that have a `tsconfig.json`, each by its own |

A workspace none of whose packages has a `tsconfig.json` is indexed from
its top, as JavaScript. Code in a folder the top does not name so is not
indexed.

An index takes from seconds to minutes, as rust-analyzer does on a large
project; meanwhile the Map draws the types and functions from the last commit's
index, if there is one, and says what it waits for, or what an indexer
needs that is not there. Cox keeps the indexes of the commits it drew last in
`cache/indexes` in its [data folder](#the-data-folder). rust-analyzer
runs the build scripts and builds the procedural macros of the code it
reads, the first time as long as a build: Cox keeps what it builds in
`cache/index-builds`, so that the next commit builds only what changed.

#### What a function calls

**Sequence**, beside the code of a function in the Map page's column,
shows what the function calls and which fields it writes, below the map.
A method, an HTTP route and a member of an operation record have it too.
No contract is needed.

- The lanes are the cards the map shows. Expand a box, a folder, a file
  or the helpers of a card, and its lane splits into what is inside it.
  A call between two functions of one closed card is not drawn.
- The steps are in the order of the code. Every branch is told, so the
  sequence is what the code may do, and not what one run did.
- The step under the pointer, or the one pressed, is marked in the lanes,
  on the map and in the code. The arrow keys go to the next step and back.
- A function that was called before is not followed again.
- A call that the index does not lead anywhere, as one of a function kept
  in a local variable, is not followed.

### Traces

A trace shows what the project's parts did, step by step: what was true,
what each part believed meanwhile, and the messages between them. It is
for a run that went wrong, or might have: a model checker's
counterexample, the log of a test that injects a fault, a history read
back from production. The stage's Map page draws each step as a
column, the truth on top and a lane for each actor under it, so that
where a belief parts from the truth reads at a glance. A run of a
contract is opened from that contract, under "Runs", and any other trace
from the list, under the contracts. The page's button is on the stage's
bar once the project has a contract or a trace.

Where a trace is kept, in the project's folder or in a repository's,
says what it is a trace of:

| Folder | What is there | Its name |
| --- | --- | --- |
| `contracts/<contract>/runs/` | The runs of one [contract](#contracts). | `order/lost-answer` for `contracts/order/runs/lost-answer.json`. |
| `contracts/<contract>/model/` | The runs of its [model](#verification-patterns), which Cox alone writes. | `order/model/no-duplicate-order.normal`. |
| `traces/` | Every other trace: of no contract, as the log of an outage, or of several. | `outage` for `traces/outage.json`. |

A repository's trace has the repository's name before that, as
`app/order/lost-answer`. A chat that works in a worktree Cox made reads
its repository's traces from the worktree, so an agent shows the trace
it just wrote on its branch.

A contract of the project's folder may have the name of a repository,
as `contracts/shop/` beside `directories/shop/`. A name that begins
with `shop/` is then read as the contract's first:

- `shop/normal` is the run `normal` of the project's contract `shop`,
  and a history taken in as `shop/normal` goes into
  `contracts/shop/runs/`.
- `shop/order/normal` is still a run of the repository's contract
  `order`, and a single trace of the repository keeps its name while no
  run of the project's contract has it.
- When both `contracts/shop/runs/normal.json` and
  `directories/shop/traces/normal.json` are there, `shop/normal` is the
  run. Cox does not read the repository's trace, and the page says to
  give it another name.
- `cox --check shop/order` checks the repository's contract `order`,
  not a run `order` of the project's contract: a contract's name goes
  before a run's.

A trace of `traces` that names one contract alone, with `contract` or
`run_of`, is a run of it in the wrong folder. Cox does not read it
there. The page, `show_trace` and `cox --check` each say so, with the
commands that move it, and every other trace of the contract, into the
contract's folder.

A trace has one of two forms, and may have a lens and a check beside
it, in the same folder:

| File | What it is |
| --- | --- |
| `<name>.json` | Cox's own form, which you or an agent write from a test's log or a history, or a run of a [verification pattern](#verification-patterns), which says only what happened. |
| `<name>.itf.json` | ITF, the Informal Trace Format, as Quint and Apalache write it, read as it is. |
| `<name>.lens.json` | A lens, which says how the ITF trace of its name is drawn as lanes. It may name more traces of its folder with `for`. |
| `<name>.check.json` | What a check of the trace against its contract found. `cox --check` writes it. It is no trace, and the list does not show it. |

Two files that are traces of one name, as `order.json` beside
`order.itf.json`, are one trace that does not read.

A trace of Cox's own form says who acts, what the trace is about, and
what each step changed:

```json
{
  "title": "Order placed, its answer lost",
  "about": { "source": "fault_injection", "commit": "3a4fe4ef" },
  "actors": [
    { "id": "client", "name": "Shop page", "place": "browser" },
    { "id": "api", "name": "Orders API", "place": "server" }
  ],
  "facts": [{ "id": "order", "effect": "commit", "state": "orders" }],
  "start": { "truth": { "order": "absent" } },
  "steps": [
    { "id": "sent", "by": "client", "does": "POST /orders", "at": [997, 1003],
      "sends": [{ "id": "req1", "to": "api", "says": "POST /orders" }],
      "believes": { "order": { "pending": { "until": 6000 } } } },
    { "by": "api", "does": "COMMIT order o1", "at": 1008, "receives": "req1",
      "truth": { "order": "placed" }, "believes": { "order": "placed" },
      "sends": [{ "id": "res1", "to": "client", "says": "201 Created" }] },
    { "does": "the proxy drops the answer", "at": [1013, 1016], "loses": "res1" },
    { "id": "timeout", "by": "client", "does": "time out", "at": 6000,
      "believes": { "order": { "unknown": { "until": 36000, "why": "no answer to req1" } } } }
  ],
  "verdict": { "is": "inconclusive", "at": "timeout", "reason": "The run ends before the client retries." }
}
```

| Key | What it says |
| --- | --- |
| `title`, `about` | What the trace is, and where it is from: `source` is `model_check`, `fault_injection`, `test`, `history` or `hand`; `cause`, `commit`, `tool` and `made`, a date, are texts. `history` is the file a history was taken in from, or a list of them: `cox --check` writes it. |
| `actors` | The lanes, in order. `place` is where an actor runs, a place of the map or any name. |
| `facts` | What the trace is about. Each has a truth, and each actor a belief of it. `effect` is `commit` or `irreversible`. |
| `start` | The truth and the beliefs before the first step: `truth` is `{fact: value}`, `believes` is `{actor: {fact: belief}}`. |
| `steps` | What happened, in order. The start is step 0, the first of `steps` step 1, so a trace of 9 steps is drawn as 10 columns, steps 0 to 9: the page's list counts the steps after the start. `id` names a step, for `verdict.at` and `show_trace`. |
| `time` | `{"unit": ...}`, the unit of the trace's times: `ms` unless given, or `s`, `us`, `ns` or `tick`. |
| `map` | The map its references are to: the project's first unless given. |
| `verdict` | What whoever judged the trace says of it. |
| `contract` | The contract the trace is checked against, and how its words are the contract's. See [Checking traces against contracts](#checking-traces-against-contracts). |

A step is what one actor did at once, named by `by`, or what the world
did, with no `by`, as a loss or a lease that expires. It says only what
it changed:

- `truth` is `{fact: value}`. A value is a text in your own words, or
  `null` for none.
- `believes` is what the step's own actor believes from now on,
  `{fact: belief}`. A belief changes only at a step of its actor: an
  actor learns by receiving, timing out or reading, so a trace cannot
  say that the client knew at the api's commit. A belief is a value, as
  the actor has it, `{"pending": {"until", "why"}}` while it waits for
  an answer, `{"unknown": {"until", "why"}}` when it cannot tell how
  what it asked for went, or `null`.
- `sends` is `[{id, to, says, retries}]`. The message is received at a
  later step of the actor it is to, which names it in `receives`, or
  lost at the step that names it in `loses`, and never both. A message
  sent again is a message of its own, which `retries` the first.
- `at` is when: a number in the trace's unit, or `[earliest, latest]`
  where the clocks do not say more; or RFC 3339 dates throughout.
  `until` is a deadline, in the same.
- `see`, which an actor and a fact take too, lists what the step is
  about beside the trace: `{"node": id}`, `{"line": [from, to]}`,
  `{"state": id}` or `{"place": id}` of the map, or
  `{"code": "path:line"}`, from the folder that holds `traces` and
  `contracts`. A fact's `state` and an actor's `place` name the map's
  too. A node or a line is a link that opens the map there. A state or a
  place is named as the map names it, with no link: the Map page opens
  at nodes. A trace reads without a map, and a reference the map does
  not have is drawn as its text, marked as not on the map.

A key the form does not have, an id nothing has, or a message received
before it is sent is a problem. The page shows every problem of a trace
in its place, each with where it is.

An ITF trace with no lens is drawn as its variables, a row each, with
those that changed at a step marked. Its first state is step 0,
labelled `start` as in every trace, whatever its action is called, as
Quint's `init`. It is titled by its `#meta.description`, unless that is
the stamp Quint and Apalache write, `Created by …`, else by its name;
a lens with no `title` leaves it titled so too. What its `#meta` says
of `source`, the specification's file, `description` and `timestamp`
is shown under those keys, as `#meta.source`, apart from the `source`
of `about`. A lens draws it as a trace of
Cox's own form is drawn. It has the same `title`, `about`, `map`,
`actors`, `facts`, `verdict` and `contract`, and paths into each state
where a trace has steps:

```json
{
  "for": ["order-*"],
  "time": { "path": "clock", "unit": "s" },
  "steps": { "by": { "clientSend": "client", "clientTimeout": "client", "apiHandle": "api" } },
  "actors": [
    { "id": "client", "place": "browser", "believes": { "order": {
        "path": ["client", "view"], "until": ["client", "deadline"],
        "values": { "Idle": null, "Waiting": { "pending": {} }, "Unknown": { "unknown": {} }, "Placed": "placed" } } } },
    { "id": "api", "place": "server" }
  ],
  "facts": [{ "id": "order", "effect": "commit", "path": "placed", "values": { "0": "absent", "1": "placed" } }],
  "messages": { "path": "network", "from": ["src"], "to": ["dst"], "says": ["kind"], "lost_by": ["dropMessage"] },
  "verdict": { "path": "placed",
    "values": { "1": { "is": "conformant", "reason": "The key holds one order." } },
    "otherwise": { "is": "non_conformant", "reason": "The key holds no order, or more than one." } }
}
```

| Key | What it says |
| --- | --- |
| `for` | The ITF traces of the folder the lens draws beside the one of its own name, by name, `*` for any characters. The lens of a trace's own name wins; two lenses that name one trace are a problem of that trace. |
| `path` | Where a value is in each state: a variable's name, or a list of it and keys, a text for a record's field or a map's key, a number for an index, `"value"` for what a variant holds. A fact's `path` gives its truth; `believes.<fact>.path` an actor's belief, and its `until` the deadline. |
| `values` | The word in the trace for a value written as Quint writes it (`0`, `Waiting`, `Some(3)`): a truth's value for a fact, a belief for `believes`. A value it does not name stands for itself. |
| `steps` | `by` gives the actor of each action, by the action's name in `mbt::actionTaken`, or at the path `label` gives. The world takes the others. |
| `messages` | `path` is the set or list of messages in flight: one that appears is sent, one that goes is received, or lost at an action of `lost_by`. `from`, `to` and `says` are keys into a message. |
| `time` | `path` gives each state's time, a number in `unit`. |
| `verdict` | `{is, reason}`, as a trace says it; or `path`, read at the last state, whose value's entry of `values` is the verdict, else `otherwise`, else inconclusive. |

The page marks the steps to look at, and its Shift+arrows stop at them:
where a fact with an `effect` changed, as a commit; where a message was
lost, and which messages cross from one place to another; where a
message retries another; where a belief turns unknown, or starts to
differ from the truth; where a deadline passed; and the verdict's step.
Once the trace is checked against its contract, it marks the steps the
check judged too: where a request or a way out kept the contract, where
one broke it, and where the check could not tell.
A belief that is a value agrees while it equals the fact's truth at the
same step, and differs while it does not.

Steps are drawn in the order written, equally spaced, whatever their
times. A time written as `[earliest, latest]` is shown so. A step and
the one before it are marked "order uncertain" when their times
overlap, unless one actor took both, or one receives or loses a message
the other sent, which tells their order. A pending or unknown belief is
overdue from the first step whose earliest time is past its `until`:
one that may be past is not drawn as past.

A verdict is `conformant`, `non_conformant` or `inconclusive`, with a
`reason`, and `at`, a step's number or id. Say `inconclusive` when it
cannot be told. A trace that says none has no verdict, and the page
says "No verdict": nothing is conformant unless its file, or its lens,
says so. This verdict is the trace's own. The page works out none. A
check against a contract is a second verdict, which `cox --check`
writes to a file of its own. The page shows it under the first, and
never folds the two into one.

The agent's `show_trace` tool opens a trace on the page at a step, by
the step's number or its id, the verdict's step unless given, and
answers what is at that step, which steps are marked, and what the
trace's check found; for a trace that does not read, its problems, and
how a trace is written. The
conversation keeps a row for each trace the agent showed, which opens
it there again: on the stage, or on the phone, over the chat, where
coxd serves the page with no window open. Above a run is its contract,
and the property and the scenario it is of, each a link to where the
contract shows it; `Esc` goes there too. These open in place, on the
phone as well. On the stage a reference opens the Map at what it names,
on the Map's own tab, or the code at its line; on the phone it is text.

What a trace cannot say: a belief is compared with the truth as a text,
by equality, so the two must use the same words; a lens cannot say that
a message retries another; and a trace is never checked against the
code or a specification. It is checked against a contract, when it
names one.

### Checking traces against contracts

A check reads a trace as a run of a [contract](#contracts), and says
whether the run went as the contract says. It is the one place Cox
works out a verdict. `cox --check` runs it from a shell, a test script
or CI, with no Cox running. The agent's `check_contract` tool runs the
same check. The pages only show what it wrote.

What to check is one name:

| Command | What it checks |
| --- | --- |
| `cox --check order` | Every run of the contract `order`, the traces of `contracts/order/runs/`. |
| `cox --check order --history <file>...` | The same, once each file is taken in as the run of its name. See [histories](#histories). |
| `cox --check order/order-retry` | One run. |
| `cox --check two-shops` | A trace of `traces`, against the contracts it names. |

Given a contract, it answers a line for each run:

```sh
cox --check order
```

```
the contract order: inconclusive in 2 runs
  order-held   inconclusive  step 15: the run ends while client waits on its clientRetry of step 15
  order-retry  conformant    3 items of the contract were exercised, each as it says.
wrote contracts/order/runs/order-held.check.json
wrote contracts/order/runs/order-retry.check.json
Check one run alone to be told each step it was judged at: order/order-held
```

The verdict is the strictest of the runs'. When one run cannot be
checked, none is, and nothing is written. Given one run, it answers
what it judged at each step:

```sh
cox --check order/order-retry
```

```
order/order-retry against the contract order: conformant
  3 items of the contract were exercised, each as it says.
  steps 4–10   lost-after-commit   conformant  absent/none on lost-answer → placed/unknown
  steps 12–18  retry-after-commit  conformant  placed/unknown on retry → placed/placed
  steps 10–18  retry-same-key      conformant  out of unknown in 8 s, within 24h
wrote contracts/order/runs/order-retry.check.json
```

A trace names its contract with the key `contract`, which says how the
trace's words are the contract's. A trace of Cox's own form has the
key itself. An ITF trace has it in its lens, so one lens binds every
run it draws. An ITF trace with no lens cannot be checked.

```json
"contract": {
  "name": "order",
  "state": { "fact": "order", "none": "absent", "values": { "o1 placed": "placed" } },
  "view": { "of": "client", "none": "none", "unknown": "unknown", "values": { "shown": "placed" } },
  "events": {
    "place": { "does": ["POST /orders", "clientSend"] },
    "retry": { "does": "retry *" },
    "lost-answer": { "loses": "answer" }
  },
  "verdict_for": ["one-order-per-key"]
}
```

| Key | What it says |
| --- | --- |
| `name` | The contract, as `show_contract` names it. A repository's trace names its repository's contract without the repository's name too. |
| `state` | `fact` is the fact of the trace whose truth is the contract's state. A truth's value is a state's id, or `values` gives it one. `none` is the state of a truth of `null`. |
| `view` | `of` is the asking party: the actor whose belief of that fact is the contract's view. A claim is a view's id, or `values` gives it one. `none` is the view of a belief of `null`, `unknown` the view of an unknown belief. A pending belief is no view. It says that a request is in flight. |
| `events` | How the trace shows each event of the contract, a fault as well as an operation. `does` is what the step that takes it is called: a step's `does`, or the action in ITF, whole, with `*` for any characters, one or a list. A fault the trace shows as a step, such as a crash or a restart, is told this way. `loses` tells a fault by a lost message instead: `request` when every message of the party's request was lost, `answer` when the request came in and its answer was lost. An event left out is not seen. |
| `verdict_for` | The invariants of the contract that the trace's own `verdict` is a verdict of. |

A binding that names a fact or an actor the trace does not have, or a
state, a view or an event the contract does not have, is a problem. The check is refused, with every
problem and how a binding is written, and nothing is written.

A contract of invariants alone has no table of states, views, events
and rules. Its binding says no `state`, no `view` and no `events`:

```json
"contract": { "name": "place-order", "verdict_for": ["no-duplicate-order"] }
```

No request is judged then. The trace's own `verdict` is the verdict of
each invariant that `verdict_for` names. A binding says `state` and
`view` both, or neither, and a contract that has a table takes both.

What is judged is a request of the asking party, not a step. A request
runs from the step the party sends at to the step it learns at how it
went: it receives the answer, or it times out. The check takes the
situation the request was sent in, the event that sent it or the fault
that broke it, and the situation at the end. That is one cell of the
contract's table, and the rule of that cell says where it leads.

| Verdict | When |
| --- | --- |
| `conformant` | Every request led where its rule says, every stay in an unknown situation ended by one of the ways out within its time, and nothing was left that the check could not tell. |
| `non_conformant` | A request led somewhere else than its rule says, a way out was taken too late, the deadline of every way out certainly passed with the party still in the unknown situation, or an invariant was given as violated. |
| `inconclusive` | The trace does not show enough: the run ends while the party waits, a step shows no event of the contract, no rule decides the cell, two requests overlap, or the order of two steps is not known where it matters. |

A way out is timed from the step the party enters the unknown
situation to the step it leaves it. Where the times are written as
`[earliest, latest]`, the check takes the longest the stay may have
been to say that it was in time, and the shortest to say that it was
late. A time that may be either is inconclusive. The ways out of one
situation are alternatives: one taken in time is enough.

A check never says more than it saw. A rule no request exercised gets
no record. A step the check has no cell for makes the run inconclusive
and is named, but is recorded against no rule. A request that is a cell
no rule decides is such a step: the check's file names the cell, and
the Map page shows the trace at that cell. A stay in an unknown
situation that an event left which is the `on` of none of its ways out
gets no record and no finding: the contract says nothing of that exit.
A request whose message, or whose answer, is lost when the binding's
`events` show no fault for the loss is inconclusive, and the reason
names the lost message: the run shows no cell for it.

A model checker says what it found of an invariant, and the check
cannot see that in one run. Give it with `--holds <id>` or
`--violates <id>`, by the invariant's id in the contract:

```sh
quint run specs/order.qnt --invariant=oneOrderPerKey --mbt --out-itf=contracts/order/runs/order-held.itf.json
cox --check order/order-held --holds one-order-per-key
```

A check of the whole contract takes neither option. What a run was given
is kept, however it is checked again and whatever its lens says by then,
while its trace is the same and the contract says the same of the
invariant. What is given anew replaces it.

The trace's own `verdict` counts as a verdict of the invariants that
`verdict_for` lists. An invariant given twice, or given and listed
there, is refused.

A trace in which several parties ask is bound once for each: `contract`
is then a list of bindings, in a trace, in a history's header and in a
lens alike. Each binding names its contract, its fact and its party,
and no two name the same three. A list of one binding is that binding.

```json
"contract": [
  { "name": "order", "state": { "fact": "order-k1" }, "view": { "of": "client-a", "none": "none", "unknown": "unknown" },
    "events": { "place": { "does": "POST /orders" } } },
  { "name": "order", "state": { "fact": "order-k2" }, "view": { "of": "client-b", "none": "none", "unknown": "unknown" },
    "events": { "place": { "does": "POST /orders" } } }
]
```

```sh
cox --check order/two-clients-unkept
```

```
order/two-clients-unkept through 2 bindings: non_conformant at step 6
  client-b: POST /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where the rule expects placed/placed.
client-a against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 1–3  place-new  conformant  absent/none on place → placed/placed
client-b against the contract order: non_conformant at step 6
  POST /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where the rule expects placed/placed.
  steps 4–6  place-new  non_conformant  absent/none on place → absent/placed: the rule leads to placed/placed
wrote contracts/order/runs/two-clients-unkept.check.json
```

Each binding is judged alone, by its own contract, as the one binding
of a trace is. The trace's verdict is the strictest of theirs:
`non_conformant` when one is, else `inconclusive` when one is, else
`conformant`. A bound party that sends no request leaves its binding
inconclusive, whatever is given of an invariant, and so the trace. A
binding that does not fit refuses the whole check, and the problem
says which, as `contract[1].view.of`. A binding is named in the
summary, on the page and in a record by its party, with its fact when
the party is bound twice.

One party may be bound to two facts, as one client that places an
order under each of two keys. Each binding judges the party's requests
about its own fact alone, and the trace says which fact a request is
about by its step's name: name each fact's steps apart, and give each
binding `events` that name its own, as in
[`one-client-two-keys.json`](../crates/coxd/src/contracts/trace/fixtures/one-client-two-keys.json).
A step that another binding of the same party names is no request of
this binding's, and no finding of it either. A step that two bindings
of one party both name, at which the party sends, refuses the check
(exit 2) before anything is judged, and says which bindings and step,
since which fact that request is about cannot be told. A step that no
binding of the party names is a finding of each, which leaves the
check inconclusive.

```json
"contract": [
  { "name": "order", "state": { "fact": "order-k1" }, "view": { "of": "client", "none": "none", "unknown": "unknown" },
    "events": { "place": { "does": "POST /orders k1" } } },
  { "name": "order", "state": { "fact": "order-k2" }, "view": { "of": "client", "none": "none", "unknown": "unknown" },
    "events": { "place": { "does": "POST /orders k2" } } }
]
```

An invariant is its contract's, not a party's. `--holds <id>` goes to
the one contract among the bindings that has the id. When two have it,
say which, as `--holds <contract>:<id>`. `verdict_for` names an
invariant in one binding of its contract.

What a check found is written beside the trace, in `<name>.check.json`,
and nowhere else: the verdict, its step and its reason; each request
and way out judged; what had no cell, with the cell's
`state/view/event` where no rule decides it; the hashes of the trace,
its lens and the contract as they were checked; and, as `evidence`, a
record for each rule, invariant and way out the run showed, with the
commit it was checked at. The Map page reads those records as the
contract's evidence, so a run that is deleted takes its evidence with
it.

Of a trace bound more than once, the check's file has another form:
the hashes of the trace and its lens as `trace`, the trace's `verdict`,
and `bindings`, which says for each binding its `contract` with that
file's hash, its `fact`, its `party`, and what the file of a trace
bound once says: `verdict`, `exercises`, `ways`, `given` and
`findings`. Each contract still gets one record for each rule,
invariant and way out. Where two bindings of one contract met the same
one, the record says the strictest of the two verdicts, and its reason
says whose each is: a rule kept for one party and broken for another is
broken.

The same check again changes no file, so a check in CI makes no diff
unless something changed. That holds after what it wrote is committed
too: the commit a record names stays as long as no watched file
changes, and moves with the first commit that changes one.

A check of the whole contract leaves nothing of a run there is no more:
it deletes a check's file whose trace is gone, and names each file it
deleted. It deletes only what Cox wrote. A run is Cox's while its check
is of its very bytes. A copy of one, one somebody changed since, or one
whose check is gone or was an earlier Cox's, is kept, and no history that
says anything else is taken in over it: delete it to take one in.

A record says the commit checked out in the repository the contract is
measured in, and `"dirty": true` when a watched file is not committed.
A trace that says its own `about.commit` is recorded at that commit:
it says what the code did then. A trace that says none is recorded at
the commit checked out when it is first checked, `dirty` if it was, and
stays there when the whole contract is checked again: the same run shows
nothing of newer code, nor of what was committed since. Check it alone, as `cox --check order/order-retry`, to say that it
is a run of the code as it is now. The files Cox writes are not watched,
whatever `paths` say (see [freshness](#contracts)), so no check makes
its own records, or another check's, dirty or stale.

A trace is shown with its check under its own verdict: the check's
verdict, the contract, which is a link to it, the reason, and a button
to the step. Of a trace bound more than once there is a line for each
binding under that, and a step says whose binding found what there. A
list of traces shows each one's check too, as a second, smaller chip
under the trace's own verdict. The check
is out of date once the trace, its lens or the contract changes, since
its hashes no longer match. The page then says which changed, and of
a trace bound to more than one contract which contract, and draws the
verdict without its color. Check the trace again to renew
it.

When the contract of a [verification pattern](#verification-patterns)
changed and a run of it did not, Cox judges the run again by the
contract as it is now. While that comes to the same, the check stands:
other words, or other `paths`, put no check out of date. Where it comes
to something else, the check is out of date. The Map page then
tells each record that says what the run no longer shows as out of
date, and keeps the others.

#### Histories

A history is what the real parts logged, taken in as a trace of Cox's
own form. It is JSON Lines: one line is the header, the one with
`actors`, and each other line is a step. The header of a run of a
[verification pattern](#verification-patterns) has `run_of` instead, and
each other line is an event.

```sh
cox --check order/lost-answer --history target/histories/lost-answer.jsonl
```

```json
{"title":"Order placed, its answer lost","about":{"source":"fault_injection"},"actors":[{"id":"client"},{"id":"api"}],"facts":[{"id":"order","effect":"commit"}],"start":{"truth":{"order":"absent"}},"contract":{"name":"order","state":{"fact":"order"},"view":{"of":"client","none":"none","unknown":"unknown"},"events":{"place":{"does":"POST /orders"},"lost-answer":{"loses":"answer"}}}}
{"by":"client","does":"POST /orders","at":[997,1003],"sends":[{"id":"req1","to":"api","says":"POST /orders"}],"believes":{"order":{"pending":{"until":6000}}}}
{"by":"api","does":"COMMIT order o1","at":[1008,1010],"receives":"req1","truth":{"order":"placed"},"sends":[{"id":"res1","to":"client","says":"201 Created"}]}
```

The header has every key of a trace but `steps`. Given one run, name
every file of it after `--history` when each process wrote its own: one
file holds the header. The steps are put in an order that keeps the
lines one actor wrote in one file as it wrote them, and each message
sent before it is received or lost. The order of lines of different
actors, or of one actor in two files, is not kept: only their times and
messages order them. Where that leaves a choice, the earlier time goes
first, then the file given first. Every step says `at`, or none does. A
last line that is cut short, as of a process that was killed, is left
out, and the check says so. Any other line that does not read refuses
the check.

The history is written as the trace of that name, with the files it is
from as `about.history`, each from the folder that holds `contracts`, or
by its file name alone when it is outside that folder, and with the
commit checked out as `about.commit` unless the header says one or a
watched file is not committed. A history taken in again keeps the
commit it was taken in at while no watched file changes. It is then
checked as any trace. A trace of that name that was not taken in from
a history is not written over. Where the header binds the history to
contracts that are measured in two repositories, or at two commits, no
one commit is the history's: none is written, and each contract's
records say the commit checked out where that contract is measured. The
name of a trace is its file's without `.json`: not empty, beginning
with no `.`, and with no space at its start or end.

A test that writes a history for each of its runs has them all taken in
and checked at once. Given the contract, each file is a whole run, of
the file's name:

```sh
cox --check order --history target/histories/order/*.jsonl
```

The runs of the contract are then the ones these files are of. A run
that was taken in before and is not among them is deleted with its
check, as one whose test was renamed or whose scenario is gone, so no
old run stays to be counted. A trace that a person or another tool
wrote is judged with them, and is never deleted.

`cox --check <contract> --mutation <id> <result>` records the result
of a mutation instead: `killed` when a test failed with the guard
broken, with each test as `--failed <test>`, `survived` when none did,
or `not_run`. Cox runs no test and breaks no code. The script that did
says what it found, and the record is written into the contract's
`evidence.json`, in place of the one Cox wrote of that mutation before.
Every other record is left as it is, byte for byte. An evidence file
that does not read is refused: Cox does not write over what it cannot
read. It is to be `{"records": [...]}` and nothing else. The agent's
`check_contract` tool does the same with `mutation`.

A test that fails without the break too, as one that needs a port the
machine refuses, is no evidence that the mutation was killed. So the
script runs the tests once with nothing broken, the baseline, and says
what failed there: each test as `--baseline-failed <test>`, or
`--baseline-passed` when none did. The tool takes them as
`baseline_failed`, a list that is empty when none did. Cox takes those
tests out of the record's `failed` and keeps the ones that failed both
times as `already_failing`:

```sh
cox --check order --mutation skip-key-lookup killed \
  --failed orders::retry_twice --failed net::needs_a_port \
  --baseline-failed net::needs_a_port
```

```json
{ "for": "skip-key-lookup", "result": "killed", "failed": ["orders::retry_twice"], "already_failing": ["net::needs_a_port"], "commit": "3a4fe4ef", "at": "2026-12-16T05:40:12Z", "by": "cox check" }
```

`killed` is refused, with exit status 2 and nothing written, when every
test given as failed also failed on the baseline. With neither option
the record has no `already_failing`, and the page and `show_contract`
say of it that the baseline was not told. No count changes with what is
said of the baseline.

`--diff <file>` keeps in the record what was changed to break the guard,
as `git diff` prints it, and the page shows it with the result. A file
with no hunk of a diff in it is refused. The tool takes the text itself,
as `diff`.

| Exit status | Meaning |
| --- | --- |
| 0 | `conformant`, a mutation's result recorded, a test helper written, or a model in which no property broke. |
| 1 | `non_conformant`, or a property broke in the model. |
| 3 | `inconclusive`. |
| 2 | Nothing could be checked: no such trace or contract, a file that does not read, a binding that does not fit, a trace that changed while it was checked, a `model` that names what is not there, a model that Quint did not run, or an option that is wrong. A refusal writes nothing. When the disk refuses partway, some files may be written, and the reason names those that were deleted: the same check run again completes it. The reason is on the standard error. |

The summary is on the standard output. A script that treats only a
breach as a failure tests for 1.

`cox-check` is the same check as a program of its own, for a machine
that only checks, as a CI image. It takes what follows `--check`,
prints the same summary, writes the same files and ends with the same
status. Only the name it calls itself by differs, in its usage and
before the reason of a refusal. It is built from the `coxd` crate
alone, so the machine that builds it needs Rust and a C compiler, and
none of the system libraries the window links, nor CEF. In a checkout
of Cox:

```sh
cargo install --locked --path crates/coxd --bin cox-check
cox-check order
```

`cargo build --release -p coxd --bin cox-check` builds it as
`target/release/cox-check` instead. `cargo xtask install` does not
install it.

The runs of this section are fixtures of Cox's tests, in
[`crates/coxd/src/contracts/trace/fixtures`](../crates/coxd/src/contracts/trace/fixtures):
`order.qnt`, the model, the two runs Quint 0.35.0 wrote of it, the
two histories, and the traces of two clients, `two-clients*`, written
by hand. The contract is
[`order.json`](../crates/coxd/src/contracts/contract/fixtures/order.json). The
runs were made with:

```sh
npx -y @informalsystems/quint run order.qnt --backend=typescript \
  --invariant=neverRetriedAfterCommit --mbt --out-itf=order-retry.itf.json
npx -y @informalsystems/quint run order.qnt --backend=typescript \
  --invariant=oneOrderPerKey --mbt --out-itf=order-held.itf.json
```

The first asks Quint for a run that breaks an invariant written to be
broken, which is how to get a witness: a run in which the client
retries after the order is placed. The second run holds its invariant,
and ends while the client still waits.

What a check cannot say: it judges one run, so a conformant trace
shows that the rules it exercised held once, not that they always
hold; it compares situations by their ids, so the trace and the
contract must be bound word for word; it does not compare an `answer`
with what the code answered; and it sees a fault only as the binding
tells it, by a lost message or by a step's name, so a crash or a delay
the trace shows neither way is no event. It judges one asking party
at a time, by a table that has no word for what another party does. So
two parties that wait on the same fact at once leave both requests
inconclusive: the outcome may be the other's doing. And where two
parties are bound to one fact, a request of one that changes its truth
is, to the other, a change no request of its own explains, which
leaves the other's binding inconclusive; the reason names the other
party. Parties that each have a fact of their own, as each client's
order under its own key, are judged whole. One party bound to two facts
is judged whole too when its steps tell its facts apart, and refused
when they do not: a check never guesses which fact a request was about.

### Contracts

A contract says what one resource's operations are to do in every
situation: when the request is new, when it is sent again, when it is
cancelled, and when the request or its answer is lost. It is for the
cases a list of tests leaves out, because nobody thought of them. The
contract is a table, so a case that nobody decided is an empty cell,
and the stage's Map page shows it as one. "Contracts" at the top of the
page lists the contracts, and the [traces](#traces) that are no run of
one. One that is chosen opens under the map, which stays in sight with
the parts the contract is of. A project with contracts or traces and no
map has the same page without the map.

A contract is a folder of `contracts` in the project's folder, or in a
repository's, and holds all that is of it. It is named by the folder:
`order` for `contracts/order/`, `shop/order` for the repository
`shop`'s. A chat that works in a worktree Cox made reads its
repository's contracts from the worktree.

| File | What it is | Who writes it |
| --- | --- | --- |
| `contract.json` | The contract: what is to happen. One that names a [verification pattern](#verification-patterns) says what must hold and how the code goes about it, and Cox works out the rest. | People, or an agent that drafts it with them. |
| `runs/<run>.json` | A run of the code, as a [trace](#traces). | Cox, of a history it took in; or a person or a tool. |
| `runs/<run>.check.json` | What a [check](#checking-traces-against-contracts) of that run found: the contract's evidence of its rules, invariants and ways out. | Cox. |
| `evidence.json` | The results of its mutations, and what other tools found. | Cox the mutations, and each tool its own records. |
| `<model>.qnt` | Its own [Quint model](#the-quint-model-of-a-contract), if it has one, which `contract.json` names in `model`. The `.qnt` files it imports may be here too, or elsewhere in the project's folder. | People, or an agent that drafts it with them. |
| `model/` | The runs of its [model](#verification-patterns) and their checks, and what Quint found of its own one, in `vals.jsonl`. | Cox alone. |

They are apart so that a tool never rewrites what people agreed on.
The Map page works out no verdict. It shows what the checks and
the evidence say, and whether the code changed since.

Before, a contract was the files `contracts/<name>.json` and
`contracts/<name>.evidence.json`, and its runs were in `traces/`. Cox
does not read a contract there. The page, `show_contract` and `cox
--check <name>` say that it is where contracts were before, with the
commands to run in the project's folder: they make the folder, move the
contract, its evidence and its runs into it, and check it there. Run
them once. A check moves with its trace, as it has what a model checker
[was said](#checking-traces-against-contracts) to have found of it. The
first check takes the old records of traces out of the evidence. The runs of a model are to be made again with `--model`.

```json
{
  "title": "Place an order",
  "paths": ["src/orders/"],
  "see": [{ "state": "orders" }],
  "states": ["absent", "placed"],
  "views": ["none", { "id": "unknown", "unknown": true }, "placed"],
  "start": { "state": "absent", "view": "none" },
  "events": [
    { "id": "place", "kind": "operation" },
    { "id": "retry", "kind": "retry", "retries": "place" },
    { "id": "lost-answer", "kind": "fault" }
  ],
  "rules": [
    { "id": "place-new", "when": { "state": "absent", "view": "none" }, "on": "place",
      "expect": { "answer": "201 Created", "next": { "state": "placed", "view": "placed" } } },
    { "id": "lost-after-commit", "when": { "state": "absent", "view": "none" }, "on": "lost-answer",
      "expect": { "answer": "201, lost", "next": { "state": "placed", "view": "unknown" } } },
    { "id": "retry-after-commit", "when": { "state": "placed", "view": "unknown" }, "on": "retry",
      "expect": { "answer": "200 OK: the stored answer", "next": { "view": "placed" } } },
    { "id": "retry-needs-a-first", "when": { "view": "none" }, "on": "retry",
      "impossible": "A retry resends a request the client sent." }
  ],
  "invariants": [{ "id": "one-order-per-key", "says": "A key holds at most one order." }],
  "recovery": [
    { "id": "retry-same-key", "from": { "view": "unknown" }, "by": "retry", "on": "retry", "within": "24h" }
  ],
  "mutations": [
    { "id": "skip-key-lookup", "breaks": "Insert without looking the key up.",
      "at": "src/orders/service.ts:44", "protects": ["one-order-per-key"], "fail": ["orders::retry_twice"] }
  ]
}
```

| Key | What it says |
| --- | --- |
| `title`, `about` | What the contract is of, and a paragraph on it. |
| `states` | What is true of the resource. Each is an id, or `{id, name}`. |
| `views` | What the party that asks can tell of the resource from the answers it got. `{"id": ..., "unknown": true}` is a view in which that party cannot tell how its request went. |
| `start` | The situation the resource starts in, `{state, view}`, or a list of them. |
| `events` | What can happen. `kind` is `operation`, `retry`, `cancel` or `fault`. A retry may name the operation it `retries`. |
| `rules` | What is to happen in which cells. |
| `invariants` | What always holds, each an `id` and what it `says`. |
| `recovery` | The ways out of the unknown views. |
| `mutations` | Deliberate breaks of the code that the tests are to catch. |
| `paths` | The files and folders whose change makes the evidence stale. A rule and an invariant take `paths` of their own too. See [the paths of a contract](#the-paths-of-a-contract). |
| `repository` | For a contract of the project's folder, the repository its evidence is measured in. |
| `model` | The contract's own [Quint model](#the-quint-model-of-a-contract), and the code that each part of it stands for. |
| `map`, `see` | `see` lists what the contract is about beside it, as a trace's does: `{"node"}`, `{"line": [from, to]}`, `{"state"}` or `{"place"}` of the map `map` names, the project's first unless given, or `{"code": "path:line"}`. A rule, an invariant and a way out take `see` too. |

A contract of `invariants` alone leaves out `states`, `views` and
`events`, all three of them. It has no table.

A situation is a state and a view together, as `placed/unknown`: the
order is placed, and the client does not know. A cell is a situation and
an event. The matrix is every state, at every view, at every event, so
the example has 2 × 3 × 3 = 18 cells.

A rule decides cells. `when` names the states and the views, each an
id, a list of ids, or left out for all of them, and `on` names the
events the same way. The rule then says one of two things. `expect`
gives the `answer`, in your own words, and `next`, the situation
afterwards, where what `next` leaves out stays as it was. `impossible`
gives the reason the event cannot happen there. A rule on a fault says
what holds after the request sent in that situation broke so. Two rules
that decide one cell are a problem, unless both say `impossible`. A
cell that no rule decides is undecided. The example decides 3 cells,
says that 2 are impossible, and leaves 13 undecided.

Not every undecided cell matters alike. Cox marks the situations the
rules reach: `start`, every situation a rule with `expect` is about,
and the situation each such rule leads to from there. A situation
whose cells are all impossible is left out. This counts too many
situations rather than too few, so a table that is half written hides
no unknown. With no `start`, every situation counts as reached. The
example reaches `absent/none`, `placed/placed` and `placed/unknown`,
which hold 5 of the 13 undecided cells. The table's heading counts
those 5, and `show_contract` lists them. The page folds the situations
the rules do not reach behind one line of the table.

An undecided cell matters most once a run did what it leaves open. When
a check of a trace finds a request that is such a cell, the page lists
it at its top among what [needs
attention](#what-the-contracts-page-says), marks the cell, and names the
trace, its step and what the check said in the cell's detail;
`show_contract` tells it too. It is evidence of no rule, so no record is
of it. It goes away when the trace is checked again after a rule decides
the cell, and is said to be out of date once the trace or the contract
changed since the check.

A way out says how the party that is stuck in an unknown view gets out
of it. `from` is the view, because that party cannot tell which state
is behind it. Cox therefore checks the way out in every state behind
the view. `by` is `query`, `retry`, `takeover`, `wait` or `person`.
`on` is the event the party takes. The rules must decide that event
there, and it must lead to a view that is not unknown, or to another
unknown situation that has a way out. A way out `by` a `person` with no
`on` hands the situation to a person. `within` is the deadline, as
`500ms`, `30s`, `5m`, `24h` or `2d`. Every unknown situation the rules
reach is to have a way out within a deadline. Cox tells which of them
has no way out, and which has ways out with no deadline.

A mutation is a break of one guard in the code, which a tool such as a
mutation tester makes to see whether the tests notice. `breaks` says
what is broken and `at` where, `protects` names the rules, the
invariants or the ways out the guard is for, and `fail` names the tests
that are to fail while the guard is broken.

The ids of rules, invariants, ways out and mutations are letters,
digits, `-`, `_` and `.`, and no two of them are the same. A key the
form does not have, an id nothing has, or two rules on one cell is a
problem. A contract with a problem is not drawn. The page shows every
problem instead, each with where it is in the file.

The evidence file is a list of records, one a line, so that the changes
of two branches merge:

```json
{ "records": [
  { "for": "retry-after-commit", "verdict": "conformant", "test": "orders::lost_answer_then_retry",
    "trace": "commit-lost", "commit": "3a4fe4ef", "at": "2026-12-14T09:12:40Z", "by": "cargo test" },
  { "for": "one-order-per-key", "verdict": "inconclusive", "test": "orders::concurrent_retries",
    "commit": "3a4fe4ef", "at": "2026-12-14T09:12:40Z", "by": "cargo test",
    "reason": "The test sends its two requests one after the other." },
  { "for": "skip-key-lookup", "result": "killed", "failed": ["orders::retry_twice"],
    "commit": "3a4fe4ef", "at": "2026-12-14T09:30:02Z", "by": "mutants" }
] }
```

| Key | What it says |
| --- | --- |
| `for` | The id the record is of, or a list of ids. |
| `verdict` | For a rule, an invariant or a way out: `conformant`, `non_conformant` or `inconclusive`. |
| `result`, `failed` | For a mutation: `killed`, `survived` or `not_run`, and the tests that failed with the guard broken. |
| `already_failing` | For a mutation whose tests were also run without the break: the tests that failed both times, `[]` for none. They are not in `failed`, and are no evidence of the mutation. Without the key, the baseline was not told. A Cox older than this key does not read a record that has it: it tells the record as one that does not read, and the other records still count. |
| `diff` | For a mutation: the change that broke the guard, as a unified diff. The page shows it with the result. A Cox older than this key does not read a record that has it, as with `already_failing`. |
| `commit`, `dirty` | The commit the check ran at. `"dirty": true` says that it ran on changes that were not committed. |
| `test`, `trace`, `by` | Where the record is from: the test, the trace, and the tool. A run of the contract is named by its file in `runs/` alone, and any other trace whole, as `show_trace` takes it. |
| `at`, `reason` | When, as an RFC 3339 date, and why the record says what it says. |

A record's verdict or result is a finding: it is what a check found,
and Cox shows it as written. A `non_conformant` record is a finding,
not a problem, and the contract is drawn with it. Write `inconclusive`
when a check cannot tell, and write no record rather than guess. The
targets of evidence are the rules that `expect` something, the
invariants and the ways out. A target with no record is unverified, and
a mutation with no record counts as not run. A rule that says
`impossible` is not a target, because no check can show what never
happens: it is counted neither among the targets nor as unverified. A
checked run that meets one of its cells has a `non_conformant`
record of the rule, and that record is shown and counted as any
other. A record that does not read, or that
is for an id the contract does not have, is told with where it is, and
the other records still count. When the whole file does not read, the
page says that the evidence is not known. It does not say that every
rule is unverified.

Verdicts are never folded into one. An invariant with one conformant
record and one non-conformant record is shown with both. Of the records
with the same `test`, `trace` and `by` for one id, the last by `at` is
the current one. The earlier records are kept, and shown as earlier
runs. A tool that writes evidence replaces the records with its own `by`
and leaves the others.

What a check found of a run is a record as well, shown and counted with
these: its `by` is `cox check`, its `trace` the run, and its `reason`
what the check saw. It is kept in the run's check, and not in this file,
where `cox check` writes the results of mutations alone. A record of a
trace with that `by` in this file is of an earlier Cox: it is told as a
problem and counts for nothing, and the next check of the contract takes
it out.

Freshness is a second question beside the verdict: does the record
still hold of the code as it is now? Each record is fresh, stale or
unknown, and unknown is never counted as fresh.

| Freshness | When |
| --- | --- |
| Stale | A watched file differs between the record's `commit` and the commit checked out; a watched file has changes that are not committed; or the record's rule, invariant, way out or mutation is not written in the contract as it was at that commit. Cox names the files. |
| Unknown | The record has no `commit`, or says `dirty`; the repository does not have that commit; nothing is watched; or the contract is measured in no repository, as when the directory it names has no Git. Cox gives the reason. |
| Fresh | None of the above. |

A contract is measured in one repository, so that a record's `commit`
means one thing. A repository's contract is measured in that
repository, as the chat has it checked out. A contract of the project's
folder is measured in the `repository` it names. With none, the
freshness of all its records is unknown, unless the project's folder is
itself a Git checkout. It is unknown too when `directories/<repository>`
is there and is no Git repository, as in a copy made to try a mutation:
the contract is read and checked all the same. When there is no such
directory, the contract does not read, as its name may be misspelt. A
record's target watches the contract's `paths`, its own `paths`, and
the file a mutation breaks.

#### The paths of a contract

Every path in a contract is written from the folder that holds
`contracts`: the contract's `paths`, the `paths` of a rule or an
invariant, the file a mutation breaks `at`, and `{"code": "path:line"}`
in `see`. For a repository's contract that folder is the repository's
top, so its paths read `src/orders/`. For a contract of the project's
folder it is the project's folder, so a path of the repository it names
starts with `directories/<repository>/`:

```json
{
  "title": "Place an order",
  "repository": "shop",
  "paths": ["directories/shop/src/orders/"],
  "states": ["absent", "placed"],
  "views": ["none", "placed"],
  "events": [{ "id": "place", "kind": "operation" }],
  "rules": [
    { "id": "place-new", "when": { "state": "absent", "view": "none" }, "on": "place",
      "expect": { "answer": "201", "next": { "state": "placed", "view": "placed" } },
      "paths": ["directories/shop/src/web/cart.ts"],
      "see": [{ "code": "directories/shop/src/orders/service.ts:40" }] }
  ],
  "mutations": [
    { "id": "skip-key-lookup", "breaks": "Insert without looking the key up.",
      "at": "directories/shop/src/orders/service.ts:44", "protects": ["place-new"], "fail": ["orders::retry_twice"] }
  ]
}
```

The page and `show_contract` tell paths the same way: what is watched,
what each rule, invariant, way out and mutation watches, and the files
that made a record stale are each written as the contract would write
them. A path that is not in the repository the
contract is measured in is not watched, and is listed as outside it. A
path that was written from the repository's top by mistake, as
`src/orders/` in the contract above, is not read either: Cox lists
it apart, with what to write instead. A file under it is still watched
when something else names it, as a mutation's `at` does.

The files Cox writes itself are never watched, even under a folder that
`paths` names, as with `"paths": ["."]`: a contract's `evidence.json`
and `model/`, a check's file (`<name>.check.json`), and a trace taken in
from a history (one that says `about.history`). They are what was found
of the code or of the contract, not the code a record was verified
against. So writing them, and committing them, leaves every record as
fresh as it was. The contract's own file, a trace or a lens that a
person or a model checker wrote, and a history's own files are watched
as any other file under `paths`.

The page shows a change to a watched file within a few seconds, and
asks Git nothing while nothing changes. A contract that watches more
than 2000 files and folders, as one whose `paths` is `["."]`, is shown
a change to one past the first 2000 within 30 seconds. They are counted
in the order the contract names them, its `paths` first as they are
written, and the files of a folder by name: write what matters most
first, before a folder of many files. What Git
ignores, as the folder of a build, is not looked at. A file that is
committed though a `.gitignore` names it is looked at only when `paths`
names the file itself.

A contract reads in a project with no map: `see` is then drawn as its
text.

#### What the Contracts page says

The page reads from top to bottom. After the title comes whether the
contract is all right now: that something is broken, that there are
things to look at, or that nothing needs attention, which is said only
when everything the contract names was checked and the evidence is of
the code as it is now. For a contract of a [pattern](#verification-patterns)
it says how many of its properties are broken, or that all of them hold.
Under it is a list of what to look at, in this order:

| Kind | What it is |
| --- | --- |
| Broken | A run did not go as the contract says. It is counted by what went wrong: the records of one trace, or else of one test, are one thing, and so is a property of a [pattern](#verification-patterns) in one scenario, with what its rules, its model and its code come to. `Model` and `Code` say which side broke: a trace whose `about.source` is `model_check` tells of the model, and any other of the code. |
| The code and the contract part | By the rules a contract of a pattern states, a property breaks, and the code does something else that keeps it: decide which is right. |
| No rule decides it | A checked trace met an undecided cell. An undecided cell that no trace met is not in the list: the table's heading counts it. |
| Not verified | Items with no record and mutations that were not run. For a pattern the scenarios that no run of the code shows, those run in one of their two ways alone, and those the model was not run for. Also the properties that Quint was not asked about in the contract's [own model](#the-quint-model-of-a-contract). |
| Out of date | Records that are stale, with the files that changed. For a pattern also a model's run of an earlier contract, and code that no longer has what the contract says it rests on. Also a model of its own that changed since Quint ran it, and a text that `model` names and that is gone. |
| Could not tell | Records that say `inconclusive`. |
| Tests let it pass | A mutation that survived. |
| No way out | A situation whose outcome the asker cannot tell, with no way out, or with none within a deadline. |
| Not known | What Cox cannot tell: evidence that does not read, records of nothing in the contract, freshness that is unknown, a path written wrong, and a file that a contract of a pattern rests on and whose changes are not seen. |

Next is what the contract protects and how each case came out: the
invariants, the decision table and the ways out. "How this is
formalised" is folded under that. It says what the states, the views,
the events and the rules are and how each is told from a run. "Backing
and watch" is next, with the mutations, the files watched and the
records. "Runs" comes last: each opens in place, as
[a trace](#traces). Choosing an item or a cell shows all that is told of
it beside the page, or at its bottom on a narrow screen. Esc closes it.
A contract of a pattern is shown by its properties instead, with its
runs last too: see
[what the page shows of a pattern](#what-the-page-shows-of-a-pattern).

The list of contracts says the same kinds in a few words each, from the
contract's file, its evidence and the checks of its runs alone. It does
not ask Git and reads no run, so what is out of date and what the model
says are told only once a contract is opened.
Of a contract of a pattern it plays the rules, and tells what they
break.

The agent's `show_contract` tool opens a contract on the page. It takes
the contract's name and, as `at`, where to open it: the id of a rule,
an invariant, a way out or a mutation, a situation as `placed/unknown`,
or a cell as `placed/unknown/retry`. It answers what the page shows:
first what needs attention, in the page's order and sentences, then for
a contract of a pattern each property and scenario with what the rules,
the model and the code came to, the counts of the matrix, the evidence by record, the targets
that are unverified by id, the freshness and its reasons, the unknown
situations and their ways out, and what is at `at`. For a contract that does not read, it answers the problems and
how a contract is written, so an agent drafts a contract by showing it
and reading the answer. The conversation keeps a row for each contract
the agent showed, which opens it there again: on the stage, or on the
phone, over the chat, where coxd serves the page with no window open.

What a contract cannot say: an `answer` is text that Cox does not
compare with what the code answers; a contract has one resource and one
asking party, so two clients that see different things need two
contracts; a deadline is timed only in a trace that is checked; and
Cox runs no test and no mutation, so a contract with no evidence file
shows what was decided, and nothing about whether the code does it.

### Verification patterns

Some ways to fail are the same in every project, as an answer that is
lost and a request sent again. A verification pattern is what Cox knows
of one. A contract names the pattern and says what must hold and how its
own code goes about it, and Cox works out the rest: in which situations
each thing is to be tried, what the code's own rules come to in each,
how a run is judged, and a test that plays them. Cox has one pattern,
`idempotent-retry`: an operation that is sent again when no answer
comes.

Such a contract has three layers: what must hold of what someone wants,
the `subject` and the `invariants`; how the code and the world around it
work, the `world`, each thing a switch; and what the tests count and run
with, the `grounding`:

```json
{
  "pattern": "idempotent-retry",
  "title": "Place an order",
  "paths": ["src/orders/"],
  "operation": "POST /orders",
  "subject": { "id": "intent", "says": "One wish of a customer to order" },
  "invariants": [
    { "id": "no-duplicate-order", "says": "One wish makes no second order",
      "keeps": "at_most_once", "of": "order" },
    { "id": "no-dropped-order", "says": "Who is told that the order is placed has one",
      "keeps": "once_acknowledged", "of": "order" },
    { "id": "order-and-receipt-match", "says": "Each order has its receipt email",
      "keeps": "matches", "of": "receipt", "per": "order" }
  ],
  "world": {
    "person": { "id": "customer", "name": "Customer", "new_intent_same_body": true,
                "same_body_elsewhere": false,
                "retry_on_error": { "is": "manual", "within": "10m" } },
    "client": { "id": "client", "name": "Shop page", "place": "browser",
                "identifies_intent": "none", "double_tap_guard": true,
                "timeout": "10s", "auto_retry": 0 },
    "network": { "faults": ["request_lost", "answer_lost_closed", "answer_lost_silent"] },
    "server": { "id": "api", "name": "Orders API", "place": "server",
                "dedup": {
                  "match_by": "body",
                  "window": "24h",
                  "when": { "is": "undelivered_only",
                            "why": "The same books may be ordered again on purpose.",
                            "at": { "code": "src/orders/rules.ts:22-26", "has": "replays: \"undelivered\"" } } },
                "same_tx": true }
  },
  "grounding": {
    "counts": [
      { "id": "order", "name": "Order", "effect": "commit", "reads": "`GET /orders`" },
      { "id": "receipt", "name": "Receipt email", "effect": "irreversible", "reads": "`outbox.length`" }
    ],
    "ran_with": [{ "name": "Database", "is": "SQLite in memory" }],
    "inputs": [{ "stands_for": "disconnect", "by": "`AbortController`" }]
  }
}
```

| Key | What it says |
| --- | --- |
| `operation` | What the client asks, as `POST /orders`. |
| `subject` | What one intent is: the thing someone wants, however many times it is sent. `note` says more of it. |
| `invariants` | What must hold: the properties. Their ids have no `.`. |
| `world` | The switches, from the table below. |
| `grounding.counts` | What a test counts, each a `commit` or `irreversible`. `reads` says how it is read back. |
| `grounding.ran_with` | What the runs were made with, each a `name` and what it `is`. |
| `grounding.inputs` | What plays, `by` what, the part that each `stands_for`: `client`, `network`, `disconnect` or `clock`. |
| `grounding.real` | The parts of the real code that the runs go through: each with an `id`, a `name`, what it `says` it does, the lines it is `at`, and how it `reacts` in a scenario, as `"reacts": { "answer-lost-closed": { "says": "...", "at": ... } }`. |
| `title`, `about`, `paths`, `repository`, `map`, `see`, `model`, `mutations` | As in any contract. A mutation protects a property, `no-duplicate-order`, or one scenario of it, `no-duplicate-order.answer-lost-closed`. |

| `keeps` | What must hold |
| --- | --- |
| `at_most_once` | One intent makes no more than one `of`, however it goes. |
| `once_acknowledged` | An intent whose answer was read has one `of` or more: it was not taken for another intent and dropped. |
| `matches` | There are `times` of `of` for each `per`, one unless given. |

| Switch | Values | What it says |
| --- | --- | --- |
| `person.new_intent_same_body` | `true`, `false` | Whether the same thing is asked for again on purpose, which is a new intent. |
| `person.same_body_elsewhere` | `true`, `false` | Whether another terminal asks for the same thing. |
| `person.retry_on_error` | `manual`, `never` | Whether whoever sees an error sends again. `within`, beside `is`, says how long after the first send they still do: with none, there is no limit. |
| `client.identifies_intent` | `none`, `key_per_intent` | What a request tells of its intent. |
| `client.double_tap_guard` | `true`, `false` | Whether a second tap sends nothing while a send is under way. |
| `client.timeout` | a time | How long the client waits for an answer. |
| `client.auto_retry` | 0 or more | How many times the client sends again by itself. |
| `network.faults` | a list | What may go wrong, from the table below. |
| `server.dedup.match_by` | `body`, `key` | What makes a request the same as one before. `key` needs `key_per_intent`. |
| `server.dedup.window` | a time | How long the server looks back for the answer it kept. |
| `server.dedup.when` | `undelivered_only`, `any`, `never` | Which kept answer it gives again: only one it saw was not delivered, any, or none. |
| `server.same_tx` | `true`, `false` | Whether all that a request makes is written at once. |

Every switch is to be said. Its value is written bare, or in an object
that says what it rests on:

| Key | What it says |
| --- | --- |
| `is` | The value. |
| `says`, `why` | What the switch means here, in your own words, and why it is so. |
| `at` | The lines of the code it is read from, one place or a list of them: `code` as `src/orders/rules.ts:22-26`. With `has`, a text that those lines are to have, Cox tells when they no longer do. `"comment": true` says that the ground is a comment, which no test holds to what the code does. |

A file that a contract rests on and does not watch, through `paths`,
is told too: a change to it would make nothing out of date. No path of
`paths` watches a file outside the repository the contract is measured
in, as the code of a client that has a repository of its own: a record
names a commit of the one repository alone. Give such a place a `has`.
Cox then tells once its lines no longer have that text, and sees no
other change of the file.

| Fault | What happens |
| --- | --- |
| `request_lost` | The request is lost before the server reads it. |
| `answer_lost_closed` | The answer is lost, and the server sees that the client is gone. |
| `answer_lost_silent` | The answer is lost on a connection that still looks open to the server. |
| `request_late` | A request is handled only after the client gave it up. |
| `request_twice` | The network delivers one request twice. |

From the switches follow the scenarios, the situations that each
property is to be tried in:

| Scenario | When a contract has it | What it tries |
| --- | --- | --- |
| `normal` | Always. | Every property. |
| `request-lost` | The fault is listed, and something sends again. | `at_most_once`. Also with the resend lost too. |
| `answer-lost-closed` | The same. | `at_most_once`. Also with the resend's answer lost too, while a third send comes within the window. |
| `answer-lost-silent` | The same. | `at_most_once`. |
| `request-late` | The same. | `at_most_once`. |
| `request-twice` | The fault is listed, or there is no `double_tap_guard`. | `at_most_once`. |
| `resend-late` | `retry_on_error` is `manual`, and a lost answer is listed. | `at_most_once`. The resend comes `within` after the first send, or 1 s after the window when that is sooner. |
| `same-again` | `new_intent_same_body`. | `once_acknowledged`. |
| `other-terminal` | `same_body_elsewhere`. | `once_acknowledged`. |

Each property in each scenario that tries it is a target of evidence of
its own, as `no-duplicate-order.answer-lost-silent`, and so is the
property alone, `no-duplicate-order`, which every run says something of.
There are no states, no events and no ways out, so the page draws no
table of them.

How a property stands in a scenario is told from three things: what the
contract's own rules come to when Cox plays them, what the model found,
and the runs of the code. The first that fits:

| Status | What it means |
| --- | --- |
| Broken | A run of the code breaks the property, or the contract's rules do and no run says otherwise. What is to change is the contract's rules when they break it, and the code when it does not do what they say. |
| The code and the contract part | By the contract's rules the property breaks, and the code does something else that keeps it. Decide which is right. |
| Out of date | It was run, and the code changed since, or its check no longer stands. |
| Run in part | It is to be run in two ways, and one of them was not. |
| Not verified | No run of the code shows it, with why. |
| Verified | Each way to run it was run, and checked, and the property held. |

A property is as its worst scenario is. A run that breaks a property in
a scenario that does not try it, or with several things gone wrong at
once, is listed under the property as one more that is broken, and so is
what the model breaks it by with everything at once.

A run of the contract is a trace that says only what happened. Cox
makes the steps, the messages, the beliefs, the binding and the verdict
from it:

```json
{
  "title": "The answer is lost, and the client sends again",
  "run_of": "place-order",
  "about": { "source": "fault_injection" },
  "events": [
    { "at": 0, "event": "sent", "n": 1 },
    { "at": 3, "event": "handled", "n": 1, "how": "ran", "counts": { "order": 1, "receipt": 1 }, "answer": "201 order o1" },
    { "at": 5, "event": "answer_lost", "n": 1, "how": "silent" },
    { "at": 10000, "event": "gave_up", "n": 1 },
    { "at": 10000, "event": "sent", "n": 2 },
    { "at": 10003, "event": "handled", "n": 2, "how": "kept", "counts": { "order": 1, "receipt": 1 }, "answer": "201 order o1" },
    { "at": 10006, "event": "answered", "n": 2 }
  ]
}
```

| Event | What it says |
| --- | --- |
| `sent` | The client sends the request, for the `n`th time. `intent` is which intent it is of, and `from` which terminal it is sent from, each counted from 1 and 1 unless given. `body` is what it sent, if that is told. |
| `request_lost`, `request_doubled` | The network lost request `n`, or made a copy of it. |
| `handled` | The server handled request `n`: `how` is `ran` when it did the work, `kept` when it gave the answer it kept. `counts` is how many of each there are afterwards, of all intents together, read back. `answer` is what it answered. |
| `answer_lost` | The answer to request `n` was lost: `how` is `closed` when the server saw the client gone, and `silent` when it did not. |
| `answered`, `gave_up` | The client read the answer to request `n`, or gave it up. |
| `counted` | The `counts` read back once more, for what comes after the answer. |
| `stopped` | The server stopped between its writes as it handled request `n`, with the `counts` it left. Only the model's runs have it. |

Cox judges each property on its own, from the `counts` alone: what
`handled` adds is of the intent of that send. The run's verdict is the
worst of them. Which scenario a run is of follows from what happened in
it, not from its file's name. A run that ends before the client has an
answer, or while a request is on its way, shows nothing: it is
`inconclusive`, unless it broke a property already. So is a run of two
intents for what was made after the last request was handled, as no one
can tell which intent made it. A run written by hand shows nothing of
the code. `at`, `note` and
`see` are as in any trace. A history of a run is the same in JSON
Lines: a header with `run_of`, then an event a line. A run is drawn as
the same figure as its contract has of it, with why the server did each
thing by the contract's rules, and where it did something else. The
timeline is a button away.

`show_trace` also answers what the other runs of the contract say of
what went wrong in this one, on two sides: `Model`, whether the
contract's rules keep the properties there, and `Code`, whether what was
built does. A run whose `about.source` is `model_check` is the model's,
and any other is the code's. Several runs of one side give the strictest
result. The result is the run's verdict, or its check's where that is
stricter. A word beside a side says what to know of it:

| Word | Meaning |
| --- | --- |
| not run | There is no such run yet. |
| not asked | The model is asked of each scenario of the contract, and this is none of them, as a run in which two things went wrong. |
| out of date | The model of the contract as it is now did not make the run. Run the model again, or delete the run if the contract no longer has its scenario. |
| by hand | The run's `about.source` is `hand`, or is not said, so it shows nothing of the code. It counts only when the side has no other run. |
| check out of date | The run or the contract changed since the check, which the result leaves out. Check the run again. |

`cox --check <contract> --model` tries the contract before there is any
code, and so does the agent's `check_contract` tool with `model`. Of the
contract above:

```
the model of the contract place-order:
  no-duplicate-order.normal              no break found in 10000 random runs of up to 20 steps: place-order/model/no-duplicate-order.normal
  no-duplicate-order.request-lost        no break found in 10000 random runs of up to 20 steps: place-order/model/no-duplicate-order.request-lost
  no-duplicate-order.answer-lost-closed  no break found in 10000 random runs of up to 20 steps: place-order/model/no-duplicate-order.answer-lost-closed
  no-duplicate-order.answer-lost-silent  breaks: place-order/model/no-duplicate-order.answer-lost-silent
  no-duplicate-order.resend-late         no break found in 10000 random runs of up to 20 steps: place-order/model/no-duplicate-order.resend-late
  no-dropped-order.normal                no break found in 10000 random runs of up to 20 steps: place-order/model/no-dropped-order.normal
  no-dropped-order.same-again            no break found in 10000 random runs of up to 20 steps: place-order/model/no-dropped-order.same-again
  order-and-receipt-match.normal         no break found in 10000 random runs of up to 20 steps: place-order/model/order-and-receipt-match.normal
  no-dropped-order                       no break found in 10000 random runs of up to 20 steps: place-order/model/no-dropped-order
```

It asks, for each property in each scenario, whether a server that does
what the contract says can still break it, and then, of a property that
broke in none, the same with everything the contract lists at once. Cox
runs
[Quint](https://quint.sh): `quint` on the `PATH`, else the one `npx`
fetches. Where npm may not write its own cache, as in an agent's
sandbox, Cox gives it one in the temporary folder, which only you may
open. The cache is kept, so only the first run there needs the network,
to reach npm's registry. It writes a run of each as
`contracts/<contract>/model/<property>.<scenario>.json`: one that breaks
the property, or one in which the scenario happened and nothing broke.
The runs of the model before are deleted, so the folder holds those of
the contract as it is now. A file there that Cox did not write is left.
The runs are random, so finding none proves nothing. The
model is made from the contract alone, so it shows nothing of the code,
and no evidence is written of it, nor when one of its runs is checked.
Cox plays the contract's rules itself too, and refuses a run of the
model that they do not make. The exit status is 1 when a property
breaks.

`cox --check <contract> --test-helper <file.ts>` writes a file of
TypeScript for the tests of the server, with the contract's runs in it.
It plays whoever asks, the client and the network against the server, in
each way to run each scenario, and writes each run as a history:

```ts
import { test } from "node:test";
import { run } from "./retry.ts";

run({
  test,
  out: "target/histories",
  now: (ms) => clock.set(ms),
  world: async () => {
    const app = await freshApp();
    return {
      send: ({ signal, handled, intent, from }) =>
        app.terminal(from).placeOrder({ signal, handled }),
      counts: async () => ({ order: await app.orders(), receipt: await app.receipts() }),
    };
  },
});
```

```sh
cox --check place-order --test-helper test/retry.ts
node --test test/
cox --check place-order --history target/histories/place-order/*.jsonl
```

The helper writes each run as `<out>/<contract>/<run>.jsonl`, and first
deletes the histories it wrote there before.

`send` gives the server one request and answers `{ ok, says }`. It
calls `handled("ran")` right after the commit, or `handled("kept")`
where the server finds the answer it kept. `intent` says which intent
the request is of, and `from` which terminal sends it, each counted from
1: a client that makes a key for each intent makes it of `intent`.
`counts` counts what there is of all intents together. Write the helper
again when the contract changes: Cox writes over a helper, and over no
other file.

A contract of the form before this one, with `client`, `server`,
`effects` and `faults` at its top, is refused, with where each of them
went.

What the pattern leaves out: two requests handled at the same time, and
a server that refuses.

#### What the page shows of a pattern

The Map page shows a contract of a pattern with the map above it, its
[properties](#verification-patterns) at the left and the code at the
right, so that each is read against the others:

- Over them, the map draws the parts the contract is of side by side, or
  leaves them where they are and fades the rest, as chosen at its top.
  A box expanded side by side opens there, on what in it the contract
  names, or else on what in it leads to the other parts, or on all of it
  where nothing does.
- At the left is each property to keep: how it stands, what the model
  says of it, and its scenarios. A name in it that stands for something
  in the code can be pressed.
- "All pairings" lists what of the model is what in the code and where on
  the map, and what is taken for granted of libraries and the world
  around. A row opens the lines of both, with what is the same on each
  side in one color and number, and what the code has nothing for.
- "Quint" is the model as it is written, with the code of the line
  pointed at under it.
- "Scenario checks" shows a scenario's run as a figure of the client, the
  network and the server, whether the model agrees, why it went so, and
  what to change. The change named is the fewest switches that keep the
  property and break no other.
- The pane at the right tells of the part of the map that is chosen: the
  switches read from its code, the properties it has a say in, and how
  each is tried there, by the contract's tests, by unit tests, and by
  mutations. With none chosen it lists the switches of the contract.

Pointing at a row, a name, a switch or a part of the map marks what goes
with it in the others, and moves nothing. A click keeps it marked, opens
the map at it, and scrolls to it; Escape lets it go. The lower pane's
edge can be dragged, and a double click puts it back.

Lines of code are read when the page asks, from files of the project
alone: a path or a link that leaves the project's folder is said not to
be read. A long range is cut to 60 lines around the text its `has`
names. When the lines no longer have that text, the page says so beside
them, and what rests on them is out of date.

The address says what is shown, so a link can name it:

| Address | What it opens |
| --- | --- |
| `cox://map/#/contracts` | The list of the contracts and the traces. |
| `cox://map/#/contract/<contract>` | The contract. |
| `cox://map/#/contract/<contract>:<property>` | The property, at its worst scenario. |
| `cox://map/#/contract/<contract>:<property>.<scenario>` | The property at that scenario, as in `#/contract/place-order:no-duplicate-order.answer-lost-silent`. |
| `cox://map/#/contract/<contract>:world.<switch>` | The switch, as in `#/contract/place-order:world.server.dedup.when`. |
| `cox://map/#/contract/<contract>:model.<pair>` | What of the model is what in the code, by its id. |
| `cox://map/#/trace/<trace>:<step>` | The trace, at that step. |

The addresses of before, under `cox://contract/` and `cox://trace/`, go
there.

On the phone the page shows the same, one under the other, and a tap
does what a click does. The paths, the runs and the other pages it names
are text, not links.

### The Quint model of a contract

Any contract can have a [Quint](https://quint.sh) model of its own, with
or without a pattern. It is a `.qnt` file in the contract's folder, and
`model` in `contract.json` says which `val` each invariant is, and which
code each definition stands for. The page then shows the two beside each
other. On the stage, the Quint is read by its
[language server](#language-servers), as the code of a function is: rest
on a name to be told what it is, and press it to go to where it is
defined.

```json
"model": {
  "file": "place_order.qnt",
  "main": "place_order_now",
  "scenes": [{ "module": "place_order_unguarded", "says": "Nothing looks for an order of the intent" }],
  "properties": { "no-duplicate-order": "noDuplicateOrder" },
  "reaches": { "no-duplicate-order": ["hasOrder", { "val": "hasOrder", "scene": "place_order_unguarded" }] },
  "pairs": [
    { "id": "orders", "symbols": ["orders"],
      "code": { "name": "Cart.orders", "type": "Order[]" },
      "see": [{ "state": "orders" }],
      "links": [
        { "says": "What was ordered", "quint": [{ "in": "Order", "has": "body: str" }],
          "code": [{ "code": "src/orders/types.ts", "has": "lines: readonly Line[]" }] },
        { "says": "The intent", "quint": ["intent: int"], "gap": true,
          "note": "No field has it", "tag": "Model only", "symbols": ["Order.intent"] }
      ] }
  ],
  "assumptions": [
    { "id": "timeout", "symbols": ["TIMEOUT_MS"], "code": { "name": "REQUEST_TIMEOUT_MS" },
      "test": "The times of the sends",
      "links": [{ "says": "How long it waits", "quint": ["TIMEOUT_MS = 10000"],
                  "code": [{ "code": "directories/web/src/client.ts", "has": "REQUEST_TIMEOUT_MS = 10_000" }] }] },
    { "id": "clock", "symbols": ["clock"], "state": "substituted", "test": "A fake clock" }
  ],
  "observed": [{ "id": "orders", "quint": "orders.size()", "by": "`GET /orders`", "says": "Orders" }]
}
```

| Key | What it says |
| --- | --- |
| `file` | The model, a `.qnt` file of the contract's folder. It may [import other files](#a-model-of-several-files). |
| `main` | The module that is run: the one that gives every constant its value. |
| `scenes` | The other modules of the model that `--model` runs beside `main`, each `{module, says}`: one for each thing that may happen, as a day on which nothing fails, or one fault alone. `says` is what happens in it; left out, the page calls it by its module. `main` is not listed. A module that is not in the model, or is listed twice, refuses the check. |
| `properties` | The `val` that says each invariant, by the invariant's id. The page shows the `val` as the file has it, under what the invariant `says`. |
| `reaches` | By an invariant's id, the `val`s of the model that each say a state the invariant speaks of, as `val hasOrder = orders.size() > 0`. Where the invariant holds, `--model` looks for a run that reaches each: with none, the invariant may hold only because nothing happened. One written as `{ "val": "hasPaid", "scene": "normal" }` is looked for in that module alone, which is `main` or one of `scenes`, and whether the invariant holds there or not: so an invariant that a fault breaks has the run that shows what it speaks of on a day without the fault. They are `val`s of their own, and none of `properties`. A `val` that is not in the model, a `scene` that is not run, or an id that `properties` does not have, refuses the check. |
| `checker` | What `--model` asks of the model: `"sim"`, Quint's simulator, which tries runs, or `"tlc"`, TLC, which [searches every state](#a-model-searched-in-every-state). Left out, it is the simulator, or TLC when a property is a `temporal`. |
| `actors` | The boxes the model is of, each `{id, name, role}`, and `module`, `map`, `states`, `observes`, `faults` and `note` if it has them. See [the structure of a model](#the-structure-of-a-model). |
| `boundaries` | What passes between two actors, each `{id, from, to, direction, sync, faults}`, and `module`, `states` and `evidence` if it has them. |
| `actions` | By an action's name, between which actors it passes, as `{from, to, role, label}`, for the page to draw a run in lanes. |
| `shared` | Files of JSON that say `actors`, `boundaries` and `actions` for several contracts, each by its path from the contract's folder. See [a structure in common](#a-structure-in-common). |
| `pairs` | The parts of your own code, each with the definitions that stand for it. |
| `assumptions` | What the model takes for granted of libraries and of the world around, in the same form. |
| `observed` | What a test reads, `by` what, and the expression of the model, `quint`, that it is. |

| Key of a pair or an assumption | What it says |
| --- | --- |
| `symbols` | The definitions it is of, by name: a constant, a type, one of a type's variants, a variable, a `val`, a `def` or an action, or a field as `Order.intent`. The page shows the first. |
| `code` | What the code calls it, a `name` and a `type`. Left out, the first text that its links find in the code. |
| `says`, `why` | What it means here, and why it is so. |
| `see` | Where it is on the Map, as in any contract. |
| `links` | What in the model is what in the code, one by one. |
| `switches`, `scenarios` | Of a contract of a pattern: the switches and the scenarios that it decides. A switch brings its scenarios. |
| `state` | Of an assumption, why no change of the code would tell that it fails: `unconfirmed`, nobody tried it on the real thing, or `substituted`, a test puts something else in its place. |
| `test` | How a test has it. |

A link has what it `says`, the texts of the model as `quint`, and the
texts of the code as `code`. With `gap`, the code has nothing for it, and
`note` and `tag` say so in your words. `symbols` names what of the pair
the link is of, when that is not all.

No line number is written. Cox looks each text up in the files as they
are now, and follows it as they change. A text is to be in the file once.
When it is there more often, say more of its line, or where: of the
model, `{"in": "Order", "has": "body: str"}` names the definition or the
module it is in, and of the code, `"code": "src/orders/rules.ts:22-26"`
names the lines to look in first. A text that is not found is told on the
page and by `show_contract`, with the pair it is of, under what
[needs attention](#what-the-contracts-page-says).

A check refuses a contract whose own `model` names what is not there.
`cox --check <contract>`, `cox-check <contract>` and the agent's
`check_contract` tool with a contract's name end with the exit status 2,
write nothing and take no history in, when any of these is so:

- A text of `code` is not in its file, its file does not read, or the
  text is there more than once and no lines say which. This holds for the
  `code` of `actions`, of `stores` and of `outside` too, and for a text that no line
  near below it ends as its `until` says.
- The model's file does not read or has no module `main`, a `val` of
  `properties` or a name of `symbols` is not in it, or a text of `quint`
  is not there or is there more than once. The same holds for what
  [the objects](#a-model-by-its-objects) name: an `object`, the action of
  `like`, a text of `contrasts`, a `property`, a `store` and a `gap_id`.
- A name of `scenarios` or `switches` is none of the contract's.
- In a repository with `.cox/kcl.mod`, a module of the model is an actor
  or a boundary under [a name the Map has not](#modules-by-the-names-of-the-map).
- The Map has no node, state, place or line that `see` names.

The reason names each, with its pair, and then the runs that cannot be
checked, if there are any:

```
cox: `model` in contracts/place-order/contract.json names what is not there, or is there more than once:
- `lines: readonly Line[]` is not in src/orders/types.ts any more, for orders
- place_order.qnt has no `noDuplicateOrder`, which is to say no-duplicate-order
- the Map has no state `orders`, for orders
```

`--model` refuses for the model's side alone, all but the first and the
last of these, before Quint runs: it shows nothing of the code or of what
`see` names. A check of one run, as `<contract>/<run>`, and of a trace of
`traces/` does not look at `model`. A contract with no `model` of its own is never
refused for this, nor is one for what its pattern's model names.

How each pair is watched follows from the files that it names:

| State | What it means |
| --- | --- |
| `watched` | Every file is watched through `paths`, so that a change makes the evidence stale. |
| `by_text` | A file is in another repository. Cox tells once the text is gone from it, and sees no other change. |
| `not_watched` | A file is in the repository the contract is measured in, and no path of `paths` watches it. Add it. |
| `unconfirmed`, `substituted` | What the assumption says of itself. |
| `not_said` | The pair names no code, and says nothing of itself. |
| `comment` | Only a comment of the code says it, so that no test does. |
| `outside` | A file is in another repository, and only its lines are named. Say a text of it in `has`. |
| `unknown` | The contract is measured in no repository. |

What a pair affects is not written either. A property is affected
directly by a pair whose symbol is in its `val`, and indirectly by one
that a definition or an action goes by which makes or changes a variable
in it.

`cox --check <contract> --model` has Quint look for a run that breaks
each `val` of `properties`, and prints a line for each after what it
found of the pattern's model, if the contract names a pattern:

```
  no-duplicate-order (noDuplicateOrder)  breaks, in 5 steps
```

With `scenes`, each `val` is tried in `main` and in each scene, at most
eight runs of Quint at once. A property that two faults break is then
told with a run of each, where `main`, which has every fault, shows only
the first one found. The check prints each property with the modules it
breaks in, then each module with the runs that break a property in it:

```
  no-duplicate-order (noDuplicateOrder)  breaks in 2 of 3: answer_lost, resend_late
  in answer_lost: The answer is lost
    no-duplicate-order (noDuplicateOrder)  breaks, in 3 steps
      1. seat(t = "T2")
      ...
```

The page shows each scene on the property's card, and under what the
property stands against: the scenes it holds in, each one it breaks in
with the steps of that run, and those not run yet. The check exits 1 when
a property breaks in `main` or in any scene.

With `reaches`, a property that holds in a module has a run looked for
there that reaches each state listed for it, the shortest that is found.
The check prints the modules a run reaches the state in, and warns of a
state that no run reaches in any module the property holds in:

```
  no-duplicate-order (noDuplicateOrder)  no break found in 10000 random runs of up to 20 steps
    reaches hasOrder, in 1 step: place
warning: paid-total-stands (paidTotalStands) holds, but no run reaches hasPaid, ...
```

Such a property may hold only because what it speaks of never happens.
It is a warning: the check still exits 0, as a random run that reaches
no such state does not prove that there is none. The page shows the
module as "Not reached" on the property's card and among what is not
verified, and `show_contract` tells it as what needs attention.

A state listed with a `scene` is looked for in that module alone, and
in no other, whether the property holds there or breaks:

```json
"reaches": { "paid-total-stands": ["hasPaid", { "val": "showsSlipPaid", "scene": "normal" }] }
```

So a property that breaks in general, as with a fault, keeps the run
that comes to what it speaks of where it is to be kept. The check prints
it under the property, the page shows it under the scene, beside the run
that breaks the property there if one does, and a state that no run
reaches in its scene is warned of in the same way.

A switch is a constant of the model that something is said to hold only
with, as `TABLE_CHECK implies not(inUse)`, anywhere in the model's
files. For each switch that a module gives `true`, the check runs that
module once more with the switch given `false`, for the `val`s that hold
in it: in a module it makes of yours in its own copy of the model, so
you write no `without_…` module, and `contract.json` names no switch.
A module that gives a switch `true` more than once, or not at all, is
not run without it. The modules are run in the order `main`, then
`scenes`, and a `val` that breaks without a switch in one is not tried
without it in those after: one run tells that the switch guards it, and
is the one that is kept. After the properties, the check prints what
each switch came to:

```
  with one switch off, in each module that gives it `true`, of what holds there:
    TABLE_CHECK  guards one-open-visit-per-table (oneOpenVisitPerTable): breaks in normal (2 steps)
    NOOP         no property breaks without it
    LOOKUP       not decided: no property holds with it on
warning: no property breaks with NOOP off in the 2 modules that give it `true`, ...
```

A property that breaks with a switch off alone holds: that is what the
switch guards, and the check does not fail for it. A switch that no
property breaks without may guard nothing that a property says: it is a
warning, the check still exits 0, and `show_contract` tells it as what
needs attention. One that every property breaks with, in each module
that gives it `true`, is not decided, and no warning. The page counts on
a property's card the switches it breaks without, of all the model has,
and shows each under what the property stands against, with the run
that breaks it. A switch that no property breaks without is shown too,
on the card of each property that an operation with the switch has to
do with; one that guards another property is not, and a card with no
switch to show counts none.

A `bool` constant that a module gives `true` and the model uses, but
before no `implies`, as in `if (DEADLINE_CHECK and late) …`, is no
switch, so no run turns it off alone. The check says so in a line that
begins `note:`, as such a constant may be a check that nothing tries
without. It is no warning and changes no exit status: a constant that
makes something go wrong, and guards nothing, is written so on purpose.

After the properties, the check looks for a run that takes each action
that the `step` of a module chooses among, so that one the model can
never take is known. An action that only chooses among others stands for
those. A run that breaks a property or reaches a state, and takes the
action on its way, is that run up to it, and is not looked for again:

```
  a run takes 18 of its 19 actions: none takes dropAbosEvent
```

An action that no run takes is not a failure: the check exits as the
properties say. No more searches are begun 15 minutes after the first,
or in a module where one fails. The check warns of a module that has
actions left, and keeps what was found. Where a branch of `step` takes
from several `any { … }` at once, their actions are not told apart.

What it found is kept in `contracts/<contract>/model/vals.jsonl`, a line
for each `val` in each module, with a run that breaks the `val`, for the
page to show, and that run as Quint wrote it in
`model/itf/<module>.<val>.itf.json`. A state of `reaches` has a line of
its own, with `"seeks": "reach"`, and the run that reaches it is kept
the same way, for what plays it in the code. An action has one with
`"seeks": "take"`, and its run in the line alone. What was found with a
switch off has a line of its own, with `"off": "<switch>"`, and its run
is `model/itf/<module>.off-<switch>.<val>.itf.json`. It counts until the
model's file, or a file it imports, changes. As with a pattern's model,
finding no run proves nothing, and no evidence is written.

The check prints each file it wrote. The runs in `model/itf` that are as
they were are told in one line, as `contracts/<contract>/model/itf/: 108
files as they were`; one that is new, changed or deleted has a line of
its own.

#### A model searched in every state

The simulator tries runs, so it can break a `val` and cannot break a
`temporal`, which says that something comes to happen, as
`temporal everySlipLands = always(queued implies eventually(printed))`.
A property whose definition is a `temporal` is one of liveness, and a
model with one is searched by TLC in every state it can come to. So is
a model that says `"checker": "tlc"`, whose `val`s then hold in every
state, not only in the runs that were tried. `"checker": "sim"` with a
`temporal` property is a problem of the contract.

TLC needs `java` on the `PATH`, or in `JAVA_HOME`, and the Apalache that
Quint fetches into `~/.quint` the first time it verifies: Cox takes TLC
from its `apalache.jar`. `COX_APALACHE_JAR` names another. The **Tools**
pane of the settings card shows which `java` and which jar run, and
chooses another of each. See [The tools Cox runs](#the-tools-cox-runs).
With either missing, the check says which, and decides nothing.

Each property is asked in `main` and in each scene, a search of its own
each. Several go at once, one for every two processors and six at most,
and what they find is the same as one after another. A search that takes
more than five minutes is given up.
The check says how the run that breaks a property ends:

```
the model of the contract print:
  every-slip-lands (livenessA)     breaks in 2 of 4: NoTimeout, RetryForever
  no-double-print (noDoublePrint)  breaks in 1 of 4: RetryOnTimeout
  in NoTimeout: No timeout
    every-slip-lands (livenessA)     breaks, in 5 steps, after which nothing more happens
      1. issue
      ...
  in RetryForever: Tries again for ever
    every-slip-lands (livenessA)     breaks, in 9 steps, the last of which leads back to the state after step 6, forever
      ...
```

A line of `vals.jsonl` that TLC found says more than one of the
simulator:

| Key | What it says |
| --- | --- |
| `checker` | `"tlc"`. A line of the simulator has no such key. |
| `distinct_states` | How many states the search came to. |
| `ending` | How the run that breaks the property ends: `"violation"`, in a state that breaks it; `"stuttering"`, in a state after which nothing more happens; or `{"loop_to": N}`, with a step that leads back to the state of step `N`, forever. Step 0 is the first state. |
| `state`, of a step | Every variable of the model after the step, beside `changes`, which has those the step changed. |

TLC writes no run as Quint does, so such a line has no file in
`model/itf`. Reaching a state of `reaches` is asked of TLC as breaking
its opposite, and the switches are turned off as for the simulator.

#### The structure of a model

A model may say what it is of: who takes part, and what passes between
them. With it, the page shows the contract as a workbench: the
properties and a run that breaks one, drawn in a lane for each actor,
below the map, and beside it the actor or the boundary chosen on the map,
with its state as the model has it. Every key is optional, and a model
that says none of it is shown as before.

```json
"model": {
  "actors": [
    { "id": "oes", "name": "OES", "role": "system", "module": "Oes", "map": "oes",
      "states": ["Oes::slips", { "var": "Oes::watching", "kind": "volatile", "says": "The slips it waits for" }],
      "faults": [{ "name": "Restarted", "status": "active", "actions": ["restart"] }] },
    { "id": "printer", "name": "Printer", "role": "outside", "module": "Printer", "map": "printers",
      "observes": [{ "name": "Sheets of paper", "var": "Printer::paper", "says": "What came out of it" }] },
    { "id": "staff", "name": "Store staff", "role": "person", "map": "staff", "note": "Starts a print, and sees the paper" }
  ],
  "boundaries": [
    { "id": "oes-printer", "from": "oes", "to": "printer", "map": ["oes", "printers"],
      "direction": "both", "sync": "async", "irreversible": true,
      "module": "Wire", "states": [{ "var": "Wire::sent", "kind": "outbound" }],
      "evidence": {
        "irreversible": { "abstract": "The paper only grows", "basis": "What is printed stays printed",
          "refs": ["src/printer/driver.ts:53-60"] }
      },
      "faults": [
        { "name": "No answer", "status": "active", "detail": "The answer is dropped",
          "basis": "The shop's network drops requests", "refs": ["src/printer/poll.ts:82-96"],
          "actions": ["dropAnswer"] },
        { "name": "Delivered twice", "status": "off" }
      ] }
  ],
  "actions": {
    "sendJob": { "from": "oes", "to": "printer", "role": "system", "label": "Send the job" },
    "dropAnswer": { "from": "printer", "to": "oes", "role": "fault", "reply": true, "lost": true,
      "boundary": "oes-printer", "fault": "No answer" }
  }
}
```

| Key of an actor | What it says |
| --- | --- |
| `id`, `name` | What the rest of the model calls it by, and what the page calls it. |
| `role` | `"system"`, what the contract is of; `"outside"`, what it speaks with; or `"person"`, who starts things and sees what comes of them, with no boundary to it. |
| `module` | The module of the model that is it, or the name the main module imports a copy of one by, as `HandyWire` of `import Wire(NAME = "handy") as HandyWire`: two copies of one module are then two parts, each told by its own name, as `HandyWire::outbound`. Its variables are the actor's. |
| `map` | The node of the [map](#maps) that it is. Choosing the actor on the page shows the node. |
| `states` | The variables of the model that are its state to those who use it, as `Oes::slips`, or as `{var, kind, badge, says, note}` to say more of one: `kind` is how it is kept, one of `"persist"`, `"volatile"`, `"config"`, `"observed"`, `"outbound"` and `"inbound"`, `badge` a word to show beside its name, and `says` and `note` what it is. What it keeps beside them is not shown. |
| `observes` | What is seen of it from outside, each `{name, var, says}`: `var` is the variable of the model that says it, or a `val` with no argument that is computed of a state, as `Oes::alerted`. |
| `faults` | What may go wrong in the actor itself, as its being restarted, each as [a fault of a boundary](#the-structure-of-a-model). |
| `note` | What else to say of it. |

| Key of a boundary | What it says |
| --- | --- |
| `from`, `to` | The two actors, by id. Neither is a `person`. |
| `map` | The two nodes of the map it runs between. |
| `direction` | `"one_way"` or `"both"`. |
| `sync` | `"sync"`, where the sender waits for the answer, or `"async"`. |
| `irreversible` | Whether what passes cannot be taken back, as a printed slip. Left out, `false`. |
| `module` | The module of the model that is what passes, where the model has one. |
| `states` | The variables that are what is on its way, as an actor's `states`. |
| `evidence` | Why the model takes the boundary so, by `direction`, `sync` and `irreversible`: each `{abstract, basis, refs}`, how the model says it, what of the world makes it so, and where the code shows it. |
| `faults` | What may go wrong there, each `{name, status}`: `status` is `"active"` when the model does it, `"partial"` when it does a part of it, and `"off"` when it does not. `detail` says how, `basis` why it is thought to happen, and `refs` where the code shows it. `actions` names the actions of the model that are the fault, so that the page lights it at a step of a run that takes one. An `id` is what an action's `fault` may name it by; left out, that is its `name`. |

`correlation`, `protocol` and a fault's `handled_by` are read as before,
and the page shows none of them.

An action of `actions` has its `role`: `"system"`, `"external"`, `"fault"`
or `"bad"`, the step that breaks the property. `reply` says it is an
answer, which is drawn with a dashed arrow, and `lost` that it does not
arrive. `boundary` is the boundary it passes over, by id, and `fault` the
fault it is. `code` lists the functions of the code it enters, in the
order they run, each as a link's `code` is: where one hands over by a
channel, a wire or another process, name what takes it as the next. An
empty `code` says that none of the code runs at it, as at a crash. A
`QuintMove` of the package `cox` takes `code` from version 0.4.0 on, whose
tag is `kcl-cox-v0.4.0`. An action that is not named there is put in the
lane of the actor whose module's variables it changes.

An action is one message, from one actor to another, or what one of them
does by itself: each step of a run is one arrow. What passes a message on
does so in an action of its own.

For each of `states`, the page is told what the model makes of the
variable. One that keeps one of several states, as a `type` of variants
or a record with a field of one, is drawn as a state machine: its states
in the order the type declares them, and a transition for each action of
its module that takes it from one to another, by what the action asks
for and what it sets. Any other is shown with the actions that change
it. A property is listed with each actor and boundary whose variables it
reads.

The tab **Scenarios · Verify** starts with the runs of the model:
**Counterexamples**, each run that breaks a property, and **Scenarios**,
each state of `reaches` with the run that comes to it, once however many
properties list it. The first that has steps is open, and pressing another
plays it in its place: in the lanes, and on the map with the state after each
step. A state no run comes to is listed as not reached. Name in `reaches`
the states where an exchange settles, as an answer heard, so that a
contract nothing breaks can be read by its scenarios.

Folded under the run are **Properties**, how each stands and in which
module, and **Model sanity checks**: which actions no counterexample and
no scenario takes, which no run takes at all, and what turning each switch
off came to. A model that names no actor and no boundary has no lanes, and
no such tab.

A contract opens on the map in the innermost box that holds all of its
actors and boundaries. One with an actor outside of the system opens with
the system collapsed: who uses it, the system and what is around it. One
whose actors are all inside opens with the boxes around them expanded, as
collapsed they would be one card. An actor with no `map` does not count, and
a contract with no part on the map opens with the system expanded.

From there, `+` on the map or on the sequence expands a box, and `−`
collapses it, on both. A link to a part inside a box expands the boxes it is
in. With no part chosen, the pane at the right tells of the first boundary
drawn as the contract opens, or if none is, of the first.

After a step, the map writes what an actor holds at the actor's own card. On
a box that is collapsed it writes what that box holds, where the box is an
actor itself, and names no actor inside it and nothing that one holds, nor
what a boundary inside it carries: expand the box to see them.

A box expanded on the map has lanes for the parts in it that take part,
under a band with its name. Several boxes can be expanded at once, and a
box is expanded and collapsed on the sequence too: `+` on its lane, and
`−` on its band. The lanes stand from left to right as the map draws
their boxes, and those of one column from the top down. The lanes of a
box expanded take the place its own lane had, and the others stay in
order. A step with code in a box expanded is a frame, as wide as the
lanes it goes between. At its top is what each actor does, as the
operations of its module by the actor's name on the map, and what that
changed. Parts inside a collapsed box are left out of both, and a
boundary with one end inside one is called by the box's name. In it, in
order and numbered `4.1`, `4.2` and so on under step 4, are:

- **The step of the contract**, a thick arrow with the action's `label`,
  from the part that sends it to the part it comes to first.
- **A call**, a thin arrow from the function that calls to the one called,
  or a box on the lane of one that no function before it calls.
- **Handed over**, a dotted arrow, where a function does not call the next
  one itself, as by a channel, a wire or another process. `Types`, or `T`, says
  the types that the one takes and the other names, and nothing where the
  code of both names none.
- **`+3`**, the other calls of a function, which are drawn once it is
  pressed.

`−` at the top of a frame collapses that step alone into one arrow, and `+`
on the arrow expands it again, with the boxes that takes. While those are
inside a box that is collapsed, `+` expands that one first, and pressed
again what is in it.

The functions of a step are what its action's `code` names, in its order.
Of an action without it, they are those of the links written in the action
itself, or where there are none, of the `pairs` that name it or what it
calls. Those have no order, so nothing is said to be handed over. A function
that a step ends with and the next step enters too is told once. See [What
a function calls](#what-a-function-calls).

A box collapsed around some of the actors is one lane for them all, so
that with the system collapsed, a run is what passes between the system
and what is outside of it. A step inside the box is not drawn, and the
step before it says how many follow, as `+2 inside`. A fault is drawn,
and so are the step the run ends with and the first of those that go round
for ever. While a box is collapsed, no operation and no variable that is
of no actor or boundary is written under a step, as the action of the
module that joins them.

Steps are counted as the contract opens. The number of steps of a run, in
the lists and in `Step 2 / 4`, is how many are drawn then, and those are
steps 1, 2 and on. A step drawn only once a box is expanded is called after
the last one before it, as `2a` and `2b` after step 2, or `0a` where none is
before it. What it does in the code is then `2a.1`. So a step keeps its
number whatever is expanded or collapsed. A contract whose actors are all in one
box is counted with that box expanded, and one with no part on the map by
every step of the model. The [check of the model](#the-quint-model-of-a-contract)
tells every step of the model too, as do the files it keeps, so it may
say more steps than the page.

It is a problem of the contract when two actors, or two boundaries, have
one id; when a boundary ends at what is no actor, or at a `person`; when
an actor's `module` is no module of the model, nor a name the main
module imports one by; when one of `states` is no variable of the model;
when an action's `boundary` is no boundary; and when `handled_by` or
`actions` names what is no action of the model.

##### Modules by the names of the Map

A contract that a repository declares in `.cox/`, with a `.cox/kcl.mod`,
brings no name of its own to the Map: the module that is an actor or a
boundary is called by the id the Map has for it, in Quint's case.

| Module | Its name | For example |
| --- | --- | --- |
| Of an actor | The id of its component, or of a component inside it | `coding_agents` is `CodingAgents` |
| Of a boundary | The id of its interface | `daemon_wire` is `DaemonWire` |

A module that is called so needs no `module` of its `ContractActor`, and
no `quint_module` of its `C4Role` or its `BoundaryProfile`: Cox finds it
by its name. Say one only for a component inside the actor.

Each module with a `var` that a run has goes by the name of one of these
parts, or of a component inside an actor. A copy goes by the name it is
imported by: `import Wire(NAME = "window") as DaemonWire`. The main module itself, and a module with no `var`, as one
of types, guards or promises, go by any name.

The page draws a contract that breaks this, with each such module under
what [needs attention](#what-the-contracts-page-says), and a check refuses
it. A `contract.json`, and a repository that says its contracts by
`.ael/ext/cox.k`, call their modules by any name.

##### A second model, one level in

A contract that a repository declares in `.cox/` can have a second model,
of the same promises seen closer: one of its actors, as the system, in the
parts it is made of, with what passes between them and how each of them
fails. `inside` of `QuintContract` says it, from version 0.7.0 of the
package `cox` on, whose tag is `kcl-cox-v0.7.0`:

```python
cox.QuintContract("order") {
    # The first model: `actors`, `boundaries`, `actions` and so on.
    inside = cox.QuintInside {
        of = cox.component("shop")
        file = "specs/order/containers/verify.qnt"
        main = "OrderContainersVerify"
        actors = [
            cox.ContractActor {comp = cox.component("handy")}
            cox.ContractActor {comp = cox.component("orders")}
            cox.ContractActor {comp = cox.component("printer_driver")}
        ]
        boundaries = [
            cox.interface("handy_api")
            cox.ContractBoundary {
                interface = cox.interface("slip_queue")
                faults = [cox.Fault {name = "A slip is lost", status = "active", actions = ["slipLost"]}]
            }
        ]
        reaches = {"no_duplicate_order" = ["orderStored"]}
    }
}
```

| Key of `inside` | What it says |
| --- | --- |
| `of` | The actor of the contract that opens onto the second model. |
| `file`, `main`, `checker` | The second model. Its file is in a folder of its own, as the runs of each model are kept beside it. `checker` is `"tlc"` unless it says another. |
| `actors`, `boundaries`, `actions`, `pairs`, `assumptions`, `unverified` | As those of the contract. `of` is no actor here: the parts of it are. |
| `reaches` | By the id of each invariant the contract checks, the `val`s that say a state it speaks of in this model. Each invariant has one at least. |

The `val` of each invariant is the one its `QuintCheck` names, in both
models: have both import the module that says the promises, so that the two
are held to the same words. What a `QuintCheck` says it `reaches` and
`observes` is of the first model alone.

A boundary of either model is an interface, told by its
`BoundaryProfile`, or a `ContractBoundary`, which says `states`, `faults`
or `actions` of its own in place of the profile's. Use it where the two
models keep other variables on one interface, call its actions by other
names, or break it in other ways.

What is sent over such an interface at one step can be taken at a later
one, with others between. `flight = True` on a `ContractBoundary` draws each
message over it from the step that sends it to the one that takes it. Where
that is the next step, the message is one arrow with an open head, and the
step that takes it is a box on the lane of the receiver. Where other steps
come between, the arrow turns down beside that lane, goes past them, and turns
in at the step that takes it, which says the number of the one that sent it,
as `from 12`:

```python
cox.ContractBoundary {
    interface = cox.interface("slip_queue")
    flight = True
    states = [cox.QuintState {var = "SlipQueue::outbound", kind = "outbound"}]
}
```

A message is what a step adds to a variable of the kind `outbound` or
`inbound`, a set or a list, and it has arrived at the step that takes it out
again. That step goes `from` and `to` the same two as the one that sent it:
its `label` says what the receiver does, and that of the first what is sent.
One that goes on from the receiver to another, as it passes the message on,
has taken it too. Where the step that takes it out is `lost`, or is of one
actor alone, as of a receiver that crashes, the arrow is dashed and ends
short of the other lane at `✕`, or, with steps between, goes down to it beside
that lane. One that no step takes out ends at `…` under
the last step. A `flight` with no such variable is a problem of the contract.

On the page, the contract opens with its first model. `+` on the box `of`,
on the map or on the sequence, shows the second: its runs, its parts and
what may go wrong in them. `+` on a part inside expands its steps into the
functions of the code, and `−` on the box goes back to the first model. A
run that both models have, by the name of its `val`, stays open. A contract
with no `inside` has its steps expanded into the code at once.

`cox --check <contract> --model` tries the first model and then the second,
and fails when a property breaks in either. The second can be tried alone
by the name `<contract>.inside`. A list names the contract once, and counts
what needs attention in both.

##### A structure in common

Contracts that speak of the same actors over the same boundary say them
once, in a file of JSON that each names in `shared`:

```json
"model": {
  "file": "print_slip.qnt",
  "shared": ["../shared/oes_printers.json"],
  "actors": [{ "id": "oes", "name": "OES", "role": "system", "module": "OesSlip" }]
}
```

The file has `actors`, `boundaries` and `actions`, as a model has them. A
path is from the contract's folder, and stays within the project. The
contract's own come first; what it says itself of an actor or a boundary
of the same `id`, or of an action of the same name, stands in place of
the file's. A file that is not there, or does not read, is a problem of
the contract. A folder that holds such files alone, with no
`contract.json`, is no contract.

#### A model by its objects

The page reads a model by its objects. An object is a type of records
that a variable of the model keeps, or a variable that an action changes
by itself. Cox reads them from the `.qnt` file alone, so that a contract
that says nothing of them has them too:

- Each object has the operations on it: the actions that create a record
  of it, change fields of it or remove one. An action that only calls
  another is an entry of that one, and an action that others call is a
  part of them.
- Each operation is told clause by clause: what it asks for before it is
  taken, and what it changes. A clause `SWITCH implies X` is shown as `X`
  when `main` gives the constant `SWITCH` the value `true`.
- Each property has the fields that its `val` reads, through the
  definitions it uses, and the operations that change them.

`model` can add to what Cox reads. Every key here is optional:

```json
"model": {
  "pairs": [
    { "id": "place", "symbols": ["place"], "role": "Place", "object": "Order",
      "links": [
        { "says": "The cart is open", "role": "precondition", "gap_id": "G1", "store": "table",
          "quint": ["isOpen(cart)"],
          "code": [{ "code": "src/orders/rules.ts", "has": "if (cart.closed) {", "until": "}" }] }
      ] }
  ],
  "stores": [
    { "id": "table", "says": "One row of `orders` for each order",
      "code": [{ "code": "src/orders/store.ts", "has": "INSERT INTO orders" }] }
  ],
  "outside": [
    { "id": "import", "object": "Order", "kind": "entry", "says": "The nightly import makes orders",
      "role": "Place", "like": "place", "note": "It does not look at the cart", "gap_id": "G2",
      "code": [{ "code": "src/orders/import.ts", "has": "insertOrder(row)" }] }
  ],
  "unverified": [
    { "property": "no-duplicate-order", "says": "Two requests that arrive at once",
      "note": "No test sends two", "gap_id": "G1" }
  ],
  "contrasts": [
    { "property": "no-duplicate-order", "object": "Order",
      "guard": { "in": "isGivenAgain", "has": "at >= now - WITHIN_MS", "says": "The last 30 seconds" },
      "read": { "in": "noDuplicateOrder", "has": "o.intent == i", "says": "All of the day" },
      "same": false, "says": "A request sent again later is not seen", "gap_id": "G3" }
  ]
}
```

| Key of a pair | What it says |
| --- | --- |
| `role` | What the page calls the operations of the pair, in place of create, update or remove. |
| `object` | The object that the pair's operations are of first, when that is not the first of them in the file. |

| Key of a link | What it says |
| --- | --- |
| `role` | What the code is to the model: `precondition`, `result`, `stored`, `structure`, `reference`, or `unguarded`, code that changes without asking for what the model asks for. |
| `gap_id` | The gap that the link is, as you number them. |
| `store` | The `id` of the one of `stores` that the code goes through. |

| Key of a text of `code` | What it says |
| --- | --- |
| `until` | How the line begins that ends what `has` begins, without the spaces before it. Cox shows the lines from `has` to the first such line, which is to be at most 40 lines below. It needs `has`. |

| Key of `model` | What it says |
| --- | --- |
| `stores` | Where the code keeps what the model has as its variables: an `id`, what it `says`, and the texts of the `code`. |
| `outside` | What the code does to an object that the model has no action for. `kind` is `entry`, another way into an operation of the model, or `outside`, an operation that the model has none of. `object` names the object, `like` the action it is most like, and `role`, `note`, `gap_id` and `code` are as those of a pair and a link. |
| `unverified` | What no run of the model or of the code tells of a `property`, an invariant by its id: what it `says`, a `note`, and the `gap_id` of the link, the entry of `outside` or the contrast that it is about. |
| `contrasts` | Where an operation and a property look at an `object` differently. `guard` is the text of the model that the operation asks for, and `read` the text that the `property` reads: each names the definition it is `in`, the text it `has` there once, and what that `says`. `same` says whether the two look at the same. |

#### A model of several files

The model can take modules from other `.qnt` files with Quint's
`import … from`, as types of its own in a file beside it, or what
several contracts say alike in one file for all of them:

```quint
module place_order {
  import types.* from "./lib/types"
  import retry(MOST = 2).* from "../shared/retry"
  // …
}
```

```
contracts/
  place-order/
    contract.json
    place_order.qnt     the file `model.file` names
    lib/types.qnt
  shared/
    retry.qnt           no contract: a folder with no `contract.json`
```

Quint reads `<path>.qnt` from the folder of the file that has the
import, so write the path without `.qnt`. A file that is imported can
import others in the same way.

[`quint/wire.qnt`](../quint/wire.qnt) is a module for the wire of a
boundary, the way out and the way back between two parties, with the
losses that happen on it. The file in Cox's repository is the original.
Quint has no package manager, so copy the one file into the specs of
your repository, and import it once for each boundary, each under a name
of its own:

```quint
import Wire(NAME = "handy") as HandyWire from "../wire"
import Wire(NAME = "billing") as BillingWire from "../wire"
```

- **Where a file can be.** Anywhere in the project's folder. Cox refuses
  a path that leads out of it, as `../../../elsewhere`, a path from the
  root of the disk, and a link that leads out of it.
- **What is refused.** Files that import each other in a circle, which
  Quint refuses too, a file that is not there, and a model of more than
  64 files. The page says which import it is, as
  `../shared/retry.qnt is not there (place_order.qnt imports it)`, and
  shows no file of the model until it is put right. A check of the
  contract, and `--model`, are refused with the same line.
- **The page.** It shows the files one after the other, the one that
  `file` names first, each under its path from the contract's folder.
- **`symbols` and `quint`.** A name is looked up in all the files. When
  two of them define it, it is the one of the file that comes first. A
  text of `quint` is to be in all of them once, unless `in` names its
  definition.
- **`--model`.** Quint is given a copy of all the files, each where the
  others import it from. What it found counts until any of them changes.

A contract that names a pattern and has no `model` is told in the same
form: the model is the pattern's own, its pairs are made from the
switches and from `grounding`, and the texts of the code are those of
each `at`. So such a contract needs no change. Write a model of its own
when the pattern's words are too far from the code to be read beside it.

### Plugins

A plugin is a folder with an `index.html`, and optionally a
`plugin.json` naming its `title`. The stage's bar shows a button for it,
which opens it at `cox://<name>/`. The page reads what Cox knows as JSON
from `cox://api/...`, and draws in Cox's colors by linking
`cox://api/theme.css`, or `theme.css` beside its page, unless it has a
file of that name. Cox's own plugins, in
[`crates/cox/plugins`](../crates/cox/plugins), show how;
[`plugins.rs`](../crates/cox/src/stage/plugins.rs) lists what
`cox://api/` answers.

A plugin reads what Cox knows of every project, so Cox serves its page
with a Content Security Policy:

- Put scripts in files beside the page. A `<script>` with code in the
  page, and an `onclick` attribute, do not run. Styles in the page work.
- The page loads scripts, styles, pictures and fonts only from `cox:`
  addresses, and `fetch` reaches only `cox:` addresses. Pictures can
  also be `data:` and `blob:` addresses.
- The policy does not stop a page from sending its tab to another
  address.

A project's plugin needs a name of its own. Cox does not serve a folder
named as one of its own plugins, such as `plugins/wiki`.

## Environment variables

| Variable | Meaning |
| --- | --- |
| `RUST_LOG` | What Cox writes to standard error. Errors only by default. |
| `COX_LOG` | What Cox keeps in its log files in `logs` in the data folder. By default, what Cox does down to `debug`, without what you typed, what an agent said, and what a page or a program showed: the [targets the telemetry never sends](#telemetry) are kept from `info` up only. `COX_LOG=info,cox=debug` keeps those too, as every message between Cox and an agent. An installed Cox takes it from your login shell. |
| `COX_CHROMIUM_LOG` | What the stage's Chromium keeps in `logs/<run>.chromium.log` in the data folder, besides its errors: Chromium's `--vmodule`, as `device_event_log_impl=1` for passkeys, Bluetooth and USB devices. Only the errors by default. |
| `COX_REGISTRY` | Another ACP Registry to fetch, such as a mirror. |
| `COX_AEL_BIN`, `COX_KCL_BIN` | The `ael` and the `kcl` that read a repository with `.ael/kcl.mod`, each by its path. Unless named, Cox runs the one chosen on the **Tools** pane of the settings card, the one on its `PATH`, or downloads the release it is built for. The variable wins over the pane's choice. See [The tools Cox runs](#the-tools-cox-runs). |
| `COX_APALACHE_JAR` | The `apalache.jar` that TLC is taken from, in place of the one Quint fetched into `~/.quint`, and of the one chosen on the **Tools** pane of the settings card. See [A model searched in every state](#a-model-searched-in-every-state). |
| `JAVA_HOME` | The JDK whose `bin/java` runs TLC, in place of the `java` chosen on the **Tools** pane of the settings card. |
| `QUINT_HOME` | Where Quint keeps the Apalache it fetches, which Cox looks for `apalache.jar` in, in place of `~/.quint`. |
| `HF_HOME` | Where Hugging Face's tools keep what they download, which Cox looks for models to [translate with](#translating-with-an-engine) in, in place of `~/.cache/huggingface`. |
| `OTEL_METRIC_EXPORT_INTERVAL` | How often `coxd` and the window send their [telemetry](#telemetry), in milliseconds, when it is on. `60000` by default. |
| `COX_SERVER_<NAME>_VERSION`, `COX_SERVER_<NAME>_SOURCE` | The version, and the source, of the language server `<name>` that Cox gets. See [Where Cox gets a server](#where-cox-gets-a-server). |
| `ANDROID_HOME`, `ANDROID_SDK_ROOT` | The Android SDK whose emulator and `adb` Cox runs. The **Android** pane of the settings card chooses the same, as `android.sdk` in `settings.json`, and the variable wins. |
| `ANDROID_AVD_HOME`, `ANDROID_EMULATOR_HOME`, `ANDROID_USER_HOME` | Where Cox finds the Android virtual devices. The **Android** pane of the settings card chooses the same, as `android.avd` in `settings.json`, and the variable wins. |
