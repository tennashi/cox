//! What the human sets of Cox itself, on the window's settings screen,
//! which lasts across runs in `settings.json`, where Cox keeps
//! what lasts (see [`crate::host::storage`]), as `{"home": "/home/me/Cox"}`.
//!
//! That is Cox's home: the folder Cox's own chats work in, which the
//! rail shows as Cox's icon. `--home` on the command line goes ahead of it for
//! the run, and without either, the home is `~/cox`. The file also says
//! where the human keeps how they work with Cox, whatever the project, as
//! `{"workflow": "~/dotfiles/cox"}`, and where their wiki is, as
//! `{"wiki": "~/notes/cox"}`, or else each in the home (see [`Folder`]),
//! and where what the agents read is kept, as `{"raw": "~/notes/raw"}`,
//! or else `raw` in the home (see [`raw`]),
//! and what language
//! they read it, and what they select, in, as `{"translation":
//! {"language": "Japanese"}}` (see [`translation`]), and the agent a new
//! chat talks to when the command line names none, by its name in
//! `agents.json`, as `{"agent": "Claude"}` (see [`agent`]), which
//! the human writes in it themselves, and whether the keys work as in
//! Vim, as `{"vim": true}`, and the engine the
//! words typed in the stage's + menu are searched with, as `{"search":
//! "https://duckduckgo.com/?q=%s"}` (see [`SearchEngine`]), and where a
//! chat's agent runs its subagents, as `{"subagents": "chats"}` (see
//! [`Subagents`]), and the agent the chat of a subagent talks to, as
//! `{"subagent_agent": "Claude Agent"}` (see [`subagent_agent`]), and
//! the other machines whose Cox may run chats for
//! this one, as `{"machines": [{"name": "sub", "ssh": "mac-mini"}]}`
//! (see [`Machine`]), and whether the standing thread is told of the
//! chats that end or ask, as `{"standing": {"chats": false}}`, and
//! woken as Cox starts again, as `{"standing": {"start": false}}` (see
//! [`Standing`]), and what the file of a run keeps of what Cox says, as
//! `{"log": "info,cox=debug"}` (see [`crate::host::logs`]), and the registry
//! Cox lists the agents of, as `{"registry":
//! "https://mirror.example.com/registry.json"}` (see [`crate::programs::agents`]),
//! and where the Android SDK and its virtual devices are, as `{"android":
//! {"sdk": "/opt/android-sdk", "avd": "/data/avd"}}` (see [`Android`]),
//! and the port Cox hosts the pages of the home's `pages` on, as
//! `{"pages": {"port": 7420}}` (see [`pages_port`]).
//!
//! The window reads the file again as it changes, as when the human
//! edits it while Cox runs (see `cox::settings::window`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, bail};
use serde_json::{Map, Value};

use crate::host::storage::Kept;
use crate::reading::translate::dialect::Dialect;
use crate::reading::translate::engines::Engine;

/// The folder Cox's own chats work in, in the home directory, unless
/// the human chose another.
pub const HOME: &str = "cox";

/// The settings as `settings.json` keeps them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Saved {
    /// Where Cox's own chats work, if the human chose it.
    pub home: Option<PathBuf>,
    /// The folder of the human's workflow, if they named one.
    pub workflow: Option<PathBuf>,
    /// The folder of the human's wiki, if they named one.
    pub wiki: Option<PathBuf>,
    /// The folder what the agents read is kept in, if they named one.
    pub raw: Option<PathBuf>,
    /// How the human reads the wiki, and what they select, in a language
    /// of their own, if they named one.
    pub translation: Option<Translation>,
    /// The agent a new chat talks to when the command line names none,
    /// as when Cox is opened from the Finder, the Dock or a launcher, if
    /// they named one.
    pub agent: Option<String>,
    /// Whether the keys work as in Vim, which the human turns on.
    pub vim: bool,
    /// Where the words typed after Vim's `t`, `:open` or `:tabopen` that
    /// are no URL, file or path are searched for, if the human named an
    /// engine.
    pub search: Option<SearchEngine>,
    /// Where a chat's agent runs the subagents it hands work to, for each
    /// chat whose session starts from now on: a chat keeps what its
    /// session started with.
    pub subagents: Subagents,
    /// The agent the chat of a subagent talks to, by its name or its id,
    /// when the agent that runs it names none, if the human named one: or
    /// else the agent of the chat that runs it.
    pub subagent_agent: Option<String>,
    /// The other machines whose Cox may run chats for this one, in the
    /// order the human listed them.
    pub machines: Vec<Machine>,
    /// What the standing thread does by itself.
    pub standing: Standing,
}

/// What the standing thread does by itself, as `settings.json` says:
/// `{"standing": {"chats": false, "start": false}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// Whether it is woken on the chats that end a turn or ask the human
    /// something (see `crate::daemon::standing`). On unless the human
    /// turns it off.
    pub chats: bool,
    /// Whether it is woken as Cox starts again, on the chats that
    /// stopped with the last Cox (see `crate::daemon::standing::start`). On unless
    /// the human turns it off.
    pub start: bool,
}

impl Default for Standing {
    fn default() -> Self {
        Self {
            chats: true,
            start: true,
        }
    }
}

impl Standing {
    /// What `value` says, as `settings.json` holds it: what is wrong with
    /// it is said, and stays as it is by default.
    fn of(value: &Value) -> Self {
        let on = |key: &str| match value.get(key) {
            None | Some(Value::Null) => true,
            Some(Value::Bool(on)) => *on,
            Some(_) => {
                tracing::error!("\"standing.{key}\" is neither true nor false");
                true
            }
        };
        if !value.is_object() {
            tracing::error!("\"standing\" is not as {{\"chats\": false}}");
        }
        Self {
            chats: on("chats"),
            start: on("start"),
        }
    }
}

/// Another machine whose Cox may run chats for this one, as
/// `settings.json` lists it: `{"name": "sub", "ssh": "mac-mini"}`,
/// with the rest as Cox is installed on a Mac. Cox reaches it with `ssh`
/// and runs its own Cox there only as the relay to the coxd there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// What the human and the agents call it, and what the branches
    /// fetched from it are named after, as `cox-sub/<branch>`: letters,
    /// digits, `-` and `_`.
    pub name: String,
    /// What `ssh` reaches it as: a host of `~/.ssh/config`, or of the
    /// tailnet. By default its name.
    pub ssh: String,
    /// Cox's program there, as a path there, whole or from `~`.
    pub cox: String,
    /// Cox's data folder there, as a path there, whole or from `~`.
    pub data: String,
    /// The permission mode the agents of its chats run in, as the agent
    /// names the choice, as Claude Code's `acceptEdits`; or the agent's
    /// own.
    pub permissions: Option<String>,
}

/// Where Cox's program is on a machine that names none: where `cargo
/// xtask install` puts it on a Mac.
pub const MACHINE_COX: &str = "~/Applications/Cox.app/Contents/MacOS/Cox";

/// Where Cox keeps what lasts on a machine that names no folder: where an
/// installed Cox keeps it on a Mac.
pub const MACHINE_DATA: &str = "~/Library/Application Support/Cox";

/// The key of `settings.json` that lists the other machines.
pub const MACHINES: &str = "machines";

/// What the settings screen changes of a machine once it is listed: a
/// key of its entry in `settings.json`. Its name is not among them, for
/// the chats it runs and the branches fetched from it are told by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineKey {
    /// What `ssh` reaches it as.
    Ssh,
    /// Cox's program there.
    Cox,
    /// Cox's data folder there.
    Data,
    /// The permission mode the agents of its chats run in.
    Permissions,
}

impl MachineKey {
    /// The keys, in the order the settings screen shows them.
    pub const ALL: [Self; 4] = [Self::Ssh, Self::Permissions, Self::Cox, Self::Data];

    /// The key, as `settings.json` has it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Cox => "cox",
            Self::Data => "data",
            Self::Permissions => "permissions",
        }
    }

    /// What holds of the machine called `name` when its entry has no such
    /// key, where that is something to write: the agent's own permission
    /// mode is not.
    #[must_use]
    pub const fn default_of(self, name: &str) -> Option<&str> {
        match self {
            Self::Ssh => Some(name),
            Self::Cox => Some(MACHINE_COX),
            Self::Data => Some(MACHINE_DATA),
            Self::Permissions => None,
        }
    }

    /// What `machine` has as this key, or nothing where it has the
    /// default: what its entry needs to say.
    #[must_use]
    pub fn given(self, machine: &Machine) -> Option<&str> {
        let has = match self {
            Self::Ssh => Some(machine.ssh.as_str()),
            Self::Cox => Some(machine.cox.as_str()),
            Self::Data => Some(machine.data.as_str()),
            Self::Permissions => machine.permissions.as_deref(),
        };
        has.filter(|has| Some(*has) != self.default_of(&machine.name))
    }
}

/// What is wrong with a machine as `settings.json` holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    /// Its name is not letters, digits, `-` and `_`, from a letter or a
    /// digit.
    Name,
    /// What it has as this key is not what the key takes.
    Key(MachineKey),
}

impl std::fmt::Display for Wrong {
    /// As the log says it of an entry of the file.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Name => "its \"name\" is not letters, digits, - and _",
            Self::Key(MachineKey::Ssh) => "its \"ssh\" is not a host",
            Self::Key(MachineKey::Cox) => "its \"cox\" is not a path from / or ~/",
            Self::Key(MachineKey::Data) => "its \"data\" is not a path from / or ~/",
            Self::Key(MachineKey::Permissions) => "its \"permissions\" is not a mode",
        })
    }
}

/// Why an entry of `machines` is no machine of the list.
enum LeftOut {
    /// It is wrong.
    Wrong(Wrong),
    /// A machine before it has this name, its own.
    Twice(String),
}

impl Machine {
    /// The machine `value`, as `settings.json` holds it.
    ///
    /// # Errors
    ///
    /// What is wrong with `value`.
    fn of(value: &Value) -> Result<Self, Wrong> {
        let word = |key: MachineKey| match value.get(key.key()) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(word)) if !word.trim().is_empty() => {
                Ok(Some(word.trim().to_owned()))
            }
            Some(_) => Err(Wrong::Key(key)),
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| {
                name.starts_with(|letter: char| letter.is_ascii_alphanumeric())
                    && name.chars().all(|letter| {
                        letter.is_ascii_alphanumeric() || letter == '-' || letter == '_'
                    })
            })
            .ok_or(Wrong::Name)?
            .to_owned();
        // A host from `-` would be read by ssh as an option.
        let ssh = word(MachineKey::Ssh)?.unwrap_or_else(|| name.clone());
        if ssh.starts_with('-') || ssh.contains(char::is_whitespace) {
            return Err(Wrong::Key(MachineKey::Ssh));
        }
        let path = |key: MachineKey, default: &str| {
            let path = word(key)?.unwrap_or_else(|| default.to_owned());
            if path.starts_with('/') || path.starts_with("~/") {
                Ok(path)
            } else {
                Err(Wrong::Key(key))
            }
        };
        let cox = path(MachineKey::Cox, MACHINE_COX)?;
        let data = path(MachineKey::Data, MACHINE_DATA)?;
        let permissions = word(MachineKey::Permissions)?;
        Ok(Self {
            name,
            ssh,
            cox,
            data,
            permissions,
        })
    }

    /// Each entry of `listed` as the machine it is, or why it is none of
    /// the list.
    fn each(listed: &[Value]) -> Vec<Result<Self, LeftOut>> {
        let mut names: Vec<String> = Vec::new();
        let each = listed.iter().map(|value| {
            let machine = Self::of(value).map_err(LeftOut::Wrong)?;
            if names.contains(&machine.name) {
                return Err(LeftOut::Twice(machine.name));
            }
            names.push(machine.name.clone());
            Ok(machine)
        });
        each.collect()
    }

    /// The machines `value` lists, as `settings.json` holds them: each
    /// that is wrong is said and left out, as is one named as one before.
    fn listed(value: &Value) -> Vec<Self> {
        let Some(listed) = value.as_array() else {
            tracing::error!("\"machines\" is not a list");
            return Vec::new();
        };
        let mut machines = Vec::new();
        for (index, machine) in Self::each(listed).into_iter().enumerate() {
            match machine {
                Ok(machine) => machines.push(machine),
                Err(LeftOut::Twice(name)) => {
                    tracing::error!("the machine \"{name}\" is listed twice: the first counts");
                }
                Err(LeftOut::Wrong(why)) => {
                    tracing::error!("machine {} of \"machines\" is left out: {why}", index + 1);
                }
            }
        }
        machines
    }
}

/// Where a chat's agent runs the subagents it hands work to, as
/// `settings.json` says: `{"subagents": "agent"}`, the default, or
/// `{"subagents": "chats"}`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Subagents {
    /// Where the agent runs them itself, with its own tool for them, as
    /// Claude Code's `Agent`, out of the human's sight.
    #[default]
    Agent,
    /// In chats of their own, under the chat that runs them, which the
    /// human sees and can step into: the agent's own tool for them is
    /// turned off, for Cox's `agent` to take its place.
    Chats,
}

impl Subagents {
    /// Its name, as `settings.json` and a chat's store say it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Chats => "chats",
        }
    }

    /// The one named `name`, if one is.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [Self::Agent, Self::Chats]
            .into_iter()
            .find(|subagents| subagents.name() == name)
    }
}

/// A search engine, as the address of its results with `%s` where the
/// words go, as `settings.json` says it: `{"search":
/// "https://duckduckgo.com/?q=%s"}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEngine(String);

impl Default for SearchEngine {
    fn default() -> Self {
        Self(DEFAULT_SEARCH.to_owned())
    }
}

/// The engine searched when the settings name none.
pub const DEFAULT_SEARCH: &str = "https://www.google.com/search?q=%s";

impl SearchEngine {
    /// The engine `text` names.
    ///
    /// # Errors
    ///
    /// What is wrong with `text`, for the human to read.
    pub fn of(text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        if !text.contains("%s") {
            return Err("Put %s where the words go.");
        }
        let url = url::Url::parse(&text.replace("%s", "words"))
            .map_err(|_| "Give the whole address, from https://.")?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err("Give the whole address, from https://.");
        }
        Ok(Self(text.to_owned()))
    }

    /// The address of the results for `words`, put where `%s` is, encoded
    /// as a form encodes them.
    #[must_use]
    pub fn url(&self, words: &str) -> String {
        let words: String = url::form_urlencoded::byte_serialize(words.trim().as_bytes()).collect();
        self.0.replace("%s", &words)
    }

    /// The engine's host, without `www.`, as `google.com`.
    #[must_use]
    pub fn host(&self) -> String {
        url::Url::parse(&self.0.replace("%s", "words"))
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .map_or_default(|host| {
                host.strip_prefix("www.")
                    .map_or_else(|| host.clone(), str::to_owned)
            })
    }

    /// The address, with `%s` where the words go.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How the human reads the wiki, which the agents write in English, and
/// what they select, in a language of their own, as `settings.json` says
/// it: `{"language": "Japanese", "agent": "Codex"}`, or `{"language":
/// "Japanese", "engine": "llama.cpp"}` (see [`crate::reading::translate`]).
/// `"off": true` turns translating off, and keeps the rest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Translation {
    /// The language, as the human names it, which English goes into, and
    /// the rest into English, as what translates is told it.
    pub language: String,
    /// What translates.
    pub by: By,
}

/// What translates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum By {
    /// An agent, by the name the human knows it by among the agents Cox
    /// knows; or `None` for the one a new chat talks to.
    Agent(Option<String>),
    /// A server that speaks `OpenAI`'s chat completions API, as the
    /// settings named one before they named engines.
    Server(Server),
    /// An inference engine, of which the translator finds what
    /// translates as it takes a text (see
    /// [`crate::reading::translate::engines::resolve`]).
    Engine(Engine),
}

/// A server that translates, as `settings.json` says it under
/// `translation`: one that runs already, as `{"url":
/// "http://127.0.0.1:1234", "model": "plamo-3-translate"}`, or one Cox
/// starts when there is something to translate, as `{"start":
/// ["llama-server", "-m", "~/models/x.gguf", "--port", "{port}"]}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Server {
    /// Its address, with or without the `/v1` its API is under, as the
    /// human wrote it: [`PORT`] in it stands for the port Cox finds for
    /// the server it starts.
    pub url: String,
    /// How Cox starts it; or `None` for a server someone else runs.
    pub start: Option<Start>,
    /// The model it is asked for, if the human names one.
    pub model: Option<String>,
    /// How its model is asked.
    pub dialect: Dialect,
}

/// How Cox starts a server that translates, and how long it keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Start {
    /// The program and its arguments, [`PORT`] in them standing for the
    /// port Cox finds, and a leading `~/` already the home directory.
    pub command: Vec<String>,
    /// How long the server stays with nothing to translate before Cox
    /// stops it.
    pub idle: Duration,
}

/// What stands for the port Cox finds for a server it starts, in the
/// server's address and in the words of its start command.
pub const PORT: &str = "{port}";

/// How long a server Cox started stays with nothing to translate, unless
/// the human says.
pub const IDLE: Duration = Duration::from_mins(5);

/// Why the words of a command are not read.
pub(crate) enum NoWords {
    /// They are not a list of words.
    NotWords,
    /// One starts with `~`, and there is no home directory for it to
    /// stand for.
    NoHome,
}

/// `word` with a leading `~/` as the home directory `user`, or nothing
/// when it starts so and there is none.
pub(crate) fn expanded_word(word: &str, user: Option<&Path>) -> Option<String> {
    let path = crate::host::home::expanded_in(word, user)?;
    Some(path.to_string_lossy().into_owned())
}

/// The words `value` lists, as those of a command, a leading `~/` of
/// each already the home directory `user`; or none when there is no
/// `value`.
pub(crate) fn words_of(
    value: Option<&Value>,
    user: Option<&Path>,
) -> Result<Option<Vec<String>>, NoWords> {
    let words = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(words)) => words,
        Some(_) => return Err(NoWords::NotWords),
    };
    let words: Option<Vec<&str>> = words.iter().map(Value::as_str).collect();
    let words = words.ok_or(NoWords::NotWords)?;
    let words: Option<Vec<String>> = words
        .into_iter()
        .map(|word| expanded_word(word, user))
        .collect();
    words.map(Some).ok_or(NoWords::NoHome)
}

/// How long a server Cox starts stays with nothing to translate, as
/// `value` says it in seconds, or as Cox has it with no `value`; or
/// nothing when `value` is no number of seconds.
pub(crate) fn idle_of(value: Option<&Value>) -> Option<Duration> {
    match value {
        None | Some(Value::Null) => Some(IDLE),
        Some(idle) => idle
            .as_u64()
            .filter(|seconds| *seconds > 0)
            .map(Duration::from_secs),
    }
}

/// The address `value` says, without the `/` it may end in, or none when
/// there is no `value`.
///
/// # Errors
///
/// When `value` is no address from `http://` or `https://`.
pub(crate) fn url_of(value: Option<&Value>) -> Result<Option<String>, ()> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(url)) => {
            let url = url.trim().trim_end_matches('/');
            let whole = url.starts_with("http://") || url.starts_with("https://");
            whole.then(|| Some(url.to_owned())).ok_or(())
        }
        Some(_) => Err(()),
    }
}

impl Translation {
    /// The translation `value`, as `settings.json` holds it, for a human
    /// whose home directory is `user`; or none where it names no
    /// language, or the human turned it off.
    ///
    /// # Errors
    ///
    /// What is wrong with `value`, for the human to read.
    pub(crate) fn read_for(
        value: &Value,
        user: Option<&Path>,
    ) -> Result<Option<Self>, &'static str> {
        if !value.is_object() {
            return Err("it is not as {\"language\": \"Japanese\"}");
        }
        if value
            .get("command")
            .is_some_and(|command| !command.is_null())
        {
            return Err(
                "its \"command\" is no longer read: name an \"engine\", or an \"agent\", instead",
            );
        }
        let name = |key: &str, wrong: &'static str| match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(name)) if !name.trim().is_empty() => Ok(Some(name.trim())),
            Some(_) => Err(wrong),
        };
        let agent = name("agent", "its \"agent\" is not the name of an agent")?;
        let engine = name("engine", "its \"engine\" is not the name of an engine")?;
        let server = value.get("server").filter(|server| !server.is_null());
        let by = match (engine, agent, server) {
            (Some(_), Some(_), _) => {
                return Err("it names both an \"agent\" and an \"engine\"");
            }
            (None, Some(_), Some(_)) => {
                return Err("it names both an \"agent\" and a \"server\"");
            }
            // The engine named goes ahead of a server still in the file.
            (Some(engine), None, _) => {
                let entry = value.get("engines").and_then(|engines| engines.get(engine));
                By::Engine(Engine::of(engine, entry, user)?)
            }
            (None, None, Some(server)) => By::Server(Server::of(server, user)?),
            (None, agent, None) => By::Agent(agent.map(str::to_owned)),
        };
        let off = match value.get("off") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(off)) => *off,
            Some(_) => return Err("its \"off\" is neither true nor false"),
        };
        let language = match value.get("language") {
            None | Some(Value::Null) => None,
            Some(Value::String(language)) => Some(language.trim()),
            Some(_) => return Err("its \"language\" is not the name of a language"),
        };
        let language = language.filter(|language| !language.is_empty() && !off);
        Ok(language.map(|language| Self {
            language: language.to_owned(),
            by,
        }))
    }
}

impl Server {
    /// The server `value`, as `settings.json` holds it, for a human whose
    /// home directory is `user`.
    ///
    /// # Errors
    ///
    /// What is wrong with `value`, for the human to read.
    pub(crate) fn of(value: &Value, user: Option<&Path>) -> Result<Self, &'static str> {
        if !value.is_object() {
            return Err("its \"server\" is not as {\"url\": \"http://127.0.0.1:1234\"}");
        }
        let command = match words_of(value.get("start"), user) {
            Ok(None) => None,
            Ok(Some(words)) if !words.is_empty() => Some(words),
            Ok(Some(_)) | Err(NoWords::NotWords) => {
                return Err("its \"server.start\" is not a list of words");
            }
            Err(NoWords::NoHome) => {
                return Err(
                    "there is no home directory for the ~ in its \"server.start\" to stand for",
                );
            }
        };
        let idle =
            idle_of(value.get("idle")).ok_or("its \"server.idle\" is not a number of seconds")?;
        let start = command.map(|command| Start { command, idle });
        let url = url_of(value.get("url"))
            .map_err(|()| "its \"server.url\" is not an address from http:// or https://")?;
        let url = match (url, &start) {
            (Some(url), None) if url.contains(PORT) => {
                return Err("its \"server.url\" has a {port}, and no \"start\" to find one for");
            }
            (Some(url), _) => url,
            (None, Some(_)) => format!("http://127.0.0.1:{PORT}"),
            (None, None) => return Err("its \"server\" has neither a \"url\" nor a \"start\""),
        };
        let model = match value.get("model") {
            None | Some(Value::Null) => None,
            Some(Value::String(model)) if !model.trim().is_empty() => Some(model.trim().to_owned()),
            Some(_) => return Err("its \"server.model\" is not the name of a model"),
        };
        // What said the dialect before the engines: a model chats unless
        // the settings say that it is a PLaMo Translate one.
        let dialect = match value.get("style") {
            None | Some(Value::Null) => Dialect::Chat,
            Some(Value::String(style)) if style == "plamo" => Dialect::Plamo,
            Some(_) => return Err("its \"server.style\" is not \"plamo\""),
        };
        Ok(Self {
            url,
            start,
            model,
            dialect,
        })
    }
}

impl Saved {
    /// The settings this Cox keeps, or none when there are none, or they
    /// cannot be read, which is said.
    #[must_use]
    pub fn read() -> Self {
        crate::host::storage::path(Kept::Settings)
            .map_or_else(Self::default, |file| Self::read_from(&file))
    }

    fn read_from(file: &Path) -> Self {
        match fs::read(file) {
            Ok(bytes) => Self::parse(&bytes).unwrap_or_else(|error| {
                tracing::error!("{} cannot be read: {error:#}", file.display());
                Self::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::error!("{} cannot be read: {error}", file.display());
                Self::default()
            }
        }
    }

    fn parse(bytes: &[u8]) -> anyhow::Result<Self> {
        Self::parse_for(bytes, crate::host::home::home().as_deref())
    }

    /// The settings `bytes` hold, for a human whose home directory is
    /// `user`, which the folders they name from `~` are in.
    fn parse_for(bytes: &[u8], user: Option<&Path>) -> anyhow::Result<Self> {
        let value: Value = serde_json::from_slice(bytes)?;
        let home = match value.get("home") {
            None | Some(Value::Null) => None,
            Some(Value::String(home)) => Some(PathBuf::from(home)),
            Some(_) => anyhow::bail!("\"home\" is not a path"),
        };
        // The human writes them in the file themselves, so what is wrong
        // with one is said, and the rest of the file still counts.
        let folder = |key: &str| match value.get(key) {
            None | Some(Value::Null) => None,
            Some(Value::String(folder)) => folder_of(folder, user)
                .inspect_err(|why| tracing::error!("\"{key}\" names no folder: {why}"))
                .ok(),
            Some(_) => {
                tracing::error!("\"{key}\" is not a path");
                None
            }
        };
        let workflow = folder("workflow");
        let wiki = folder("wiki");
        let raw = folder("raw");
        let translation = match value.get("translation") {
            None | Some(Value::Null) => None,
            Some(translation) => Translation::read_for(translation, user)
                .inspect_err(|why| tracing::error!("\"translation\" cannot be read: {why}"))
                .ok()
                .flatten(),
        };
        let agent = match value.get("agent") {
            None | Some(Value::Null) => None,
            Some(Value::String(agent)) if !agent.trim().is_empty() => Some(agent.trim().to_owned()),
            Some(_) => {
                tracing::error!("\"agent\" is not the name of an agent");
                None
            }
        };
        let vim = match value.get("vim") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(vim)) => *vim,
            Some(_) => {
                tracing::error!("\"vim\" is neither true nor false");
                false
            }
        };
        let search = match value.get("search") {
            None | Some(Value::Null) => None,
            Some(Value::String(search)) => SearchEngine::of(search)
                .inspect_err(|why| tracing::error!("\"search\" names no engine: {why}"))
                .ok(),
            Some(_) => {
                tracing::error!("\"search\" is not the address of an engine");
                None
            }
        };
        let subagents = match value.get("subagents") {
            None | Some(Value::Null) => Some(Subagents::Agent),
            Some(Value::String(name)) => Subagents::named(name),
            Some(_) => None,
        }
        .unwrap_or_else(|| {
            tracing::error!("\"subagents\" is neither \"agent\" nor \"chats\"");
            Subagents::Agent
        });
        let subagent_agent = match value.get("subagent_agent") {
            None | Some(Value::Null) => None,
            Some(Value::String(agent)) if !agent.trim().is_empty() => Some(agent.trim().to_owned()),
            Some(_) => {
                tracing::error!("\"subagent_agent\" is not the name of an agent");
                None
            }
        };
        let machines = match value.get(MACHINES) {
            None | Some(Value::Null) => Vec::new(),
            Some(listed) => Machine::listed(listed),
        };
        let standing = match value.get("standing") {
            None | Some(Value::Null) => Standing::default(),
            Some(standing) => Standing::of(standing),
        };
        Ok(Self {
            home,
            workflow,
            wiki,
            raw,
            translation,
            agent,
            vim,
            search,
            subagents,
            subagent_agent,
            machines,
            standing,
        })
    }
}

/// The folder of Cox's home the projects are in, each in a folder of
/// its own.
pub const PROJECTS: &str = "projects";

/// The folder of a project's directories, in its own.
pub const DIRECTORIES: &str = "directories";

/// Where Cox's own chats work: `home`, or `~/cox`, as an absolute
/// path, which the agent needs.
#[must_use]
pub fn home_for_chats(home: Option<PathBuf>) -> PathBuf {
    home_for_chats_of(home, crate::host::home::home())
}

/// Where Cox's own chats work as [`home_for_chats`] says, for a human
/// whose home directory is `user`, or, with none, in the system's
/// temporary files.
#[must_use]
pub fn home_for_chats_of(home: Option<PathBuf>, user: Option<PathBuf>) -> PathBuf {
    let home = home.unwrap_or_else(|| user.unwrap_or_else(std::env::temp_dir).join(HOME));
    std::path::absolute(&home).unwrap_or(home)
}

/// The agent a new chat talks to when the command line names none, by
/// the name `agents.json` lists it by: what `settings.json` names, as
/// `{"agent": "Claude"}`, if it names one.
#[must_use]
pub fn agent() -> Option<String> {
    Saved::read().agent
}

/// Whether the keys work as in Vim, as `settings.json` says with
/// `{"vim": true}`.
#[must_use]
pub fn vim() -> bool {
    Saved::read().vim
}

/// The engine the words typed after Vim's `t`, `:open` or `:tabopen` are
/// searched with: the one `settings.json` names, or else Google.
#[must_use]
pub fn search() -> SearchEngine {
    Saved::read().search.unwrap_or_default()
}

/// What the standing thread does by itself, as `settings.json` says now:
/// read each time, so that a change holds without Cox starting again.
#[must_use]
pub fn standing() -> Standing {
    Saved::read().standing
}

/// A folder the human keeps their own in, which `settings.json` names,
/// as a folder of their dotfiles or a vault of their notes, or else Cox
/// keeps in the home the settings set, as `~/cox/workflow`, where the
/// human sees it, and every Cox of theirs finds it, wherever it keeps
/// what lasts; but `--home` is for its run, and does not move it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// How the human works with Cox, whatever the project: its `COX.md`
    /// is what every chat's agent is told first (see
    /// [`crate::agent::instructions`]), and the rest what Cox says in
    /// their place (see [`crate::chats::workflow`]).
    Workflow,
    /// The human's wiki, where the agents keep what they learned (see
    /// [`crate::kept::wiki`]).
    Wiki,
}

impl Folder {
    /// The folders, in the order the settings screen shows them.
    pub const ALL: [Self; 2] = [Self::Workflow, Self::Wiki];

    /// Its key in `settings.json`, and its name in the home.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Workflow => "workflow",
            Self::Wiki => "wiki",
        }
    }

    fn named(self, saved: &Saved) -> Option<PathBuf> {
        match self {
            Self::Workflow => saved.workflow.clone(),
            Self::Wiki => saved.wiki.clone(),
        }
    }

    /// Where it is: what the settings name, or else the home's (see
    /// [`Self::in_home`]).
    #[must_use]
    pub fn path(self) -> PathBuf {
        let saved = Saved::read();
        self.named(&saved)
            .unwrap_or_else(|| self.in_home_of(saved.home))
    }

    /// Where it is when the settings name none: in the home.
    #[must_use]
    pub fn in_home(self) -> PathBuf {
        self.in_home_of(Saved::read().home)
    }

    fn in_home_of(self, home: Option<PathBuf>) -> PathBuf {
        home_for_chats(home).join(self.key())
    }
}

/// The folder where the human keeps how they work with Cox, whatever the
/// project (see [`Folder::Workflow`]).
#[must_use]
pub fn workflow() -> PathBuf {
    Folder::Workflow.path()
}

/// The folder of the human's wiki (see [`Folder::Wiki`]).
#[must_use]
pub fn wiki() -> PathBuf {
    Folder::Wiki.path()
}

/// The folder what the agents read is kept in (see [`crate::kept::raw`]): the
/// one the settings name, or else `raw` in the home.
#[must_use]
pub fn raw() -> PathBuf {
    let saved = Saved::read();
    saved
        .raw
        .unwrap_or_else(|| home_for_chats(saved.home).join(crate::kept::raw::RAW))
}

/// Where what the agents read is kept when the settings name no folder:
/// `raw` in the home.
#[must_use]
pub fn raw_in_home() -> PathBuf {
    home_for_chats(Saved::read().home).join(crate::kept::raw::RAW)
}

/// The folder whose pages Cox hosts (see [`crate::host::hosting`]): `pages` in
/// the home. No setting moves it alone.
#[must_use]
pub fn pages() -> PathBuf {
    home_for_chats(Saved::read().home).join(crate::host::hosting::PAGES)
}

/// The port Cox hosts its pages on: what `settings.json` names, as
/// `{"pages": {"port": 7420}}`, or else [`crate::host::hosting::PORT`] for an
/// installed Cox, and 0, any the system picks, for any other, so that a
/// Cox being built runs beside the installed one.
#[must_use]
pub fn pages_port() -> u16 {
    pages_port_of(
        kept_within("pages", "port"),
        crate::host::storage::installed(),
    )
}

/// The port [`pages_port`] answers, where the settings hold `said` as
/// the port, for a Cox that is `installed` or not: what is no port is
/// said, and is as none named.
fn pages_port_of(said: Option<Value>, installed: bool) -> u16 {
    let unsaid = if installed {
        crate::host::hosting::PORT
    } else {
        0
    };
    let Some(said) = said else {
        return unsaid;
    };
    said.as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or_else(|| {
            tracing::error!("\"pages.port\": {said} is no port");
            unsaid
        })
}

/// How the human reads the wiki, and what they select, in a language of
/// their own, if `settings.json` says (see [`Translation`]).
#[must_use]
pub fn translation() -> Option<Translation> {
    Saved::read().translation
}

/// Keeps `home` as where Cox's own chats work, in this Cox's
/// `settings.json`.
///
/// # Errors
///
/// When Cox has no place to keep it, the path is not UTF-8, or the file
/// cannot be read as settings or written.
pub fn keep_home(home: &Path) -> anyhow::Result<()> {
    let file = crate::host::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")?;
    keep_home_in(&file, home)
}

/// Keeps `home` in `file`, leaving the rest of what it holds as it was.
fn keep_home_in(file: &Path, home: &Path) -> anyhow::Result<()> {
    let home = home
        .to_str()
        .context("the folder's path is not UTF-8, which settings.json holds")?;
    keep_in(file, "home", Some(Value::String(home.to_owned())))
}

/// Keeps `agent`, by its name in `agents.json`, or the name the registry
/// gives it, as the agent a new chat talks to when the command line names
/// none, or, with none, names none, in this Cox's `settings.json`.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep_agent(agent: Option<&str>) -> anyhow::Result<()> {
    let file = crate::host::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")?;
    keep_in(
        &file,
        "agent",
        agent.map(|agent| Value::String(agent.to_owned())),
    )
}

/// The agent the chat of a subagent talks to when the agent that runs it
/// names none: what `settings.json` names, as `{"subagent_agent": "Claude
/// Agent"}`, if it names one.
#[must_use]
pub fn subagent_agent() -> Option<String> {
    Saved::read().subagent_agent
}

/// Keeps `agent`, by its name, as the agent the chat of a subagent talks
/// to when the agent that runs it names none, or, with none, names none,
/// for it to talk to the agent of the chat that runs it, in this Cox's
/// `settings.json`.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep_subagent_agent(agent: Option<&str>) -> anyhow::Result<()> {
    keep(
        "subagent_agent",
        agent.map(|agent| Value::String(agent.to_owned())),
    )
}

/// The key of `settings.json` that holds where Android's folders are.
pub const ANDROID: &str = "android";

/// Where the Android SDK and its virtual devices are, as the human chose
/// on the settings screen: `settings.json` keeps each as a whole path,
/// or one from `~`, `sdk` and `avd` of `android`. The environment's
/// variables that name the same, as `ANDROID_HOME` and
/// `ANDROID_AVD_HOME`, come before them, and with neither Cox looks
/// where Android Studio puts each.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Android {
    /// The SDK's folder, which has `emulator` and `platform-tools`.
    pub sdk: Option<PathBuf>,
    /// The folder of the virtual devices.
    pub avd: Option<PathBuf>,
}

impl Android {
    /// The key of the SDK's folder within [`ANDROID`].
    pub const SDK: &str = "sdk";

    /// The key of the virtual devices' folder within [`ANDROID`].
    pub const AVD: &str = "avd";

    /// What `kept`, the settings' `android`, names, for a human whose
    /// home directory is `user`: a folder that is not named by a whole
    /// path, or one from `~`, is left out.
    fn of(kept: Option<&Value>, user: Option<&Path>) -> Self {
        let folder = |key: &str| {
            let named = crate::host::home::expanded_in(kept?.get(key)?.as_str()?, user)?;
            named.is_absolute().then_some(named)
        };
        Self {
            sdk: folder(Self::SDK),
            avd: folder(Self::AVD),
        }
    }
}

/// Where the Android SDK and its virtual devices are, as `settings.json`
/// says now: read each time, so that a change holds without Cox starting
/// again.
#[must_use]
pub fn android() -> Android {
    Android::of(kept(ANDROID).as_ref(), crate::host::home::home().as_deref())
}

/// What this Cox's `settings.json` holds as `key`, as it is written, if
/// it holds it.
#[must_use]
pub fn kept(key: &str) -> Option<Value> {
    let file = crate::host::storage::path(Kept::Settings)?;
    let mut settings: Map<String, Value> = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    settings.remove(key).filter(|value| !value.is_null())
}

/// Keeps `value` as `key` in this Cox's `settings.json`, or takes `key`
/// out with none, leaving the rest of what it holds as it was.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep(key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let file = crate::host::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")?;
    keep_in(&file, key, value)
}

/// What this Cox's `settings.json` holds as `inner` of the object it
/// holds as `key`, as `chats` of `standing`, if it holds it.
#[must_use]
pub fn kept_within(key: &str, inner: &str) -> Option<Value> {
    let Value::Object(mut within) = kept(key)? else {
        return None;
    };
    within.remove(inner).filter(|value| !value.is_null())
}

/// Keeps `value` as `inner` of the object this Cox's `settings.json`
/// holds as `key`, or takes `inner` out with none, and `key` with it
/// once it holds nothing else, leaving the rest as it was.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep_within(key: &str, inner: &str, value: Option<Value>) -> anyhow::Result<()> {
    keep(key, within(kept(key), inner, value))
}

/// `kept`, what the settings hold as a key, with `value` as `inner` of
/// it, or without `inner`: none once it holds nothing.
fn within(kept: Option<Value>, inner: &str, value: Option<Value>) -> Option<Value> {
    let mut within = match kept {
        Some(Value::Object(within)) => within,
        _ => Map::new(),
    };
    match value {
        Some(value) => {
            within.insert(inner.to_owned(), value);
        }
        None => {
            within.remove(inner);
        }
    }
    (!within.is_empty()).then_some(Value::Object(within))
}

/// Keeps `value` as `key` of `file`, or takes `key` out with none,
/// leaving the rest of what it holds as it was.
///
/// # Errors
///
/// When `file` cannot be read as an object of settings, as when the human
/// left a mistake in it, which leaves it as it is, or it cannot be written.
fn keep_in(file: &Path, key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let mut settings = read_in(file)?;
    match value {
        Some(value) => {
            settings.insert(key.to_owned(), value);
        }
        None => {
            settings.remove(key);
        }
    }
    write_in(file, settings)
}

/// The settings `file` holds, or none when it is not there.
///
/// # Errors
///
/// When `file` cannot be read as an object of settings, as when the human
/// left a mistake in it.
fn read_in(file: &Path) -> anyhow::Result<Map<String, Value>> {
    match fs::read(file) {
        Ok(bytes) => {
            let read = serde_json::from_slice(&bytes)
                .with_context(|| format!("{} is not JSON, so it is left as it is", file.display()));
            let Value::Object(settings) = read? else {
                bail!(
                    "{} is not an object of settings, so it is left as it is",
                    file.display()
                );
            };
            Ok(settings)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(error) => Err(error).with_context(|| format!("reading {}", file.display())),
    }
}

/// Writes `settings` as what `file` holds.
fn write_in(file: &Path, settings: Map<String, Value>) -> anyhow::Result<()> {
    crate::host::storage::write_json(file, &Value::Object(settings))
        .with_context(|| format!("writing {}", file.display()))
}

/// The other machines as `settings.json` lists them now, for the
/// settings screen.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MachineList {
    /// The machines, in the order the human listed them.
    pub machines: Vec<Machine>,
    /// How many entries of the list are wrong, and so no machine. What
    /// the file has in place of a list counts as one.
    pub left_out: usize,
}

impl MachineList {
    /// What `kept`, the settings' `machines`, lists.
    fn of(kept: Option<&Value>) -> Self {
        let listed = match kept {
            None => return Self::default(),
            Some(Value::Array(listed)) => listed,
            Some(_) => {
                return Self {
                    machines: Vec::new(),
                    left_out: 1,
                };
            }
        };
        let mut list = Self::default();
        for machine in Machine::each(listed) {
            match machine {
                Ok(machine) => list.machines.push(machine),
                Err(LeftOut::Wrong(_)) => list.left_out += 1,
                Err(LeftOut::Twice(_)) => {}
            }
        }
        list
    }
}

/// The other machines as `settings.json` lists them now: read each time,
/// so that a change holds without Cox starting again.
#[must_use]
pub fn machine_list() -> MachineList {
    MachineList::of(kept(MACHINES).as_ref())
}

/// Why the machines `settings.json` lists stay as they were, for the
/// human to read.
#[derive(Debug)]
pub enum Unchanged {
    /// The machine would be one Cox leaves out.
    Wrong(Wrong),
    /// A machine has the name of the one to add already.
    Listed,
    /// No machine of the name is listed, as when another program took it
    /// out meanwhile.
    Unlisted,
    /// The file cannot be read as settings that list machines, or
    /// written.
    NotKept(anyhow::Error),
}

impl std::fmt::Display for Unchanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wrong(Wrong::Name) => {
                f.write_str("Name it in letters, digits, - and _, from a letter or a digit.")
            }
            Self::Wrong(Wrong::Key(MachineKey::Ssh)) => {
                f.write_str("Give a host, as ssh takes it, with no space in it.")
            }
            Self::Wrong(Wrong::Key(MachineKey::Cox | MachineKey::Data)) => {
                f.write_str("Give the whole path there, from / or from ~/.")
            }
            Self::Wrong(Wrong::Key(MachineKey::Permissions)) => {
                f.write_str("Give the mode as the agent names it.")
            }
            Self::Listed => f.write_str("A machine has that name already."),
            Self::Unlisted => f.write_str("settings.json lists no machine of that name now."),
            Self::NotKept(error) => write!(f, "Cox cannot keep it: {error:#}"),
        }
    }
}

/// Lists a machine called `name`, after the others, in this Cox's
/// `settings.json`: one `ssh` reaches as `ssh`, or as its name with
/// none, which is then not written.
///
/// # Errors
///
/// Why it is not listed, which leaves the file as it was.
pub fn add_machine(name: &str, ssh: Option<&str>) -> Result<(), Unchanged> {
    add_machine_in(&settings_file()?, name, ssh)
}

/// Keeps `value` as `key` of the machine called `name` in this Cox's
/// `settings.json`, or takes `key` out of its entry with none, with
/// nothing but spaces, or with what holds without it, leaving the rest of
/// the entry, the other entries and their order as they were.
///
/// # Errors
///
/// Why it is not kept, which leaves the file as it was.
pub fn set_machine(name: &str, key: MachineKey, value: Option<&str>) -> Result<(), Unchanged> {
    set_machine_in(&settings_file()?, name, key, value)
}

/// Takes the machine called `name` out of this Cox's `settings.json`,
/// with any entry after it that names it again, and `machines` with it
/// once it lists nothing.
///
/// # Errors
///
/// Why it is not taken out, which leaves the file as it was.
pub fn remove_machine(name: &str) -> Result<(), Unchanged> {
    remove_machine_in(&settings_file()?, name)
}

/// Where this Cox keeps its settings, for a change of its machines.
fn settings_file() -> Result<PathBuf, Unchanged> {
    crate::host::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")
        .map_err(Unchanged::NotKept)
}

fn add_machine_in(file: &Path, name: &str, ssh: Option<&str>) -> Result<(), Unchanged> {
    let name = name.trim();
    let mut entry = Map::new();
    entry.insert("name".to_owned(), name.into());
    let ssh = ssh.map(str::trim).filter(|ssh| !ssh.is_empty());
    if let Some(ssh) = ssh.filter(|ssh| *ssh != name) {
        entry.insert(MachineKey::Ssh.key().to_owned(), ssh.into());
    }
    let entry = Value::Object(entry);
    Machine::of(&entry).map_err(Unchanged::Wrong)?;
    change_machines_in(file, |listed| {
        if place(listed, name).is_some() {
            return Err(Unchanged::Listed);
        }
        listed.push(entry);
        Ok(())
    })
}

fn set_machine_in(
    file: &Path,
    name: &str,
    key: MachineKey,
    value: Option<&str>,
) -> Result<(), Unchanged> {
    let value = value
        .map(str::trim)
        .filter(|value| !value.is_empty() && Some(*value) != key.default_of(name));
    change_machines_in(file, |listed| {
        let at = place(listed, name).ok_or(Unchanged::Unlisted)?;
        let mut entry = listed[at].clone();
        let keys = entry.as_object_mut().ok_or(Unchanged::Unlisted)?;
        match value {
            Some(value) => {
                keys.insert(key.key().to_owned(), value.into());
            }
            None => {
                keys.remove(key.key());
            }
        }
        Machine::of(&entry).map_err(Unchanged::Wrong)?;
        listed[at] = entry;
        Ok(())
    })
}

fn remove_machine_in(file: &Path, name: &str) -> Result<(), Unchanged> {
    change_machines_in(file, |listed| {
        place(listed, name).ok_or(Unchanged::Unlisted)?;
        let mut each = Machine::each(listed).into_iter();
        listed.retain(|_| match each.next() {
            Some(Ok(machine)) => machine.name != name,
            Some(Err(LeftOut::Twice(twice))) => twice != name,
            Some(Err(LeftOut::Wrong(_))) | None => true,
        });
        Ok(())
    })
}

/// Where the machine called `name` is in `listed`, the entries of
/// `machines`.
fn place(listed: &[Value], name: &str) -> Option<usize> {
    let each = Machine::each(listed);
    each.iter()
        .position(|machine| matches!(machine, Ok(machine) if machine.name == name))
}

/// Changes the entries of `machines` in `file` as `change` does, leaving
/// the rest of what the file holds as it was, and takes `machines` out
/// once it has no entry. A `change` that refuses leaves the file as it
/// is, as does a `machines` that is no list.
fn change_machines_in(
    file: &Path,
    change: impl FnOnce(&mut Vec<Value>) -> Result<(), Unchanged>,
) -> Result<(), Unchanged> {
    let mut settings = read_in(file).map_err(Unchanged::NotKept)?;
    let mut listed = match settings.remove(MACHINES) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(listed)) => listed,
        Some(_) => {
            return Err(Unchanged::NotKept(anyhow::anyhow!(
                "\"machines\" of {} is not a list, so it is left as it is",
                file.display()
            )));
        }
    };
    change(&mut listed)?;
    if !listed.is_empty() {
        settings.insert(MACHINES.to_owned(), Value::Array(listed));
    }
    write_in(file, settings).map_err(Unchanged::NotKept)
}

/// The folder `text` names, as the human types it on the settings screen:
/// a whole path, or one from the home directory `user` that starts with
/// `~`. A folder that is not there yet is made when a chat first works in
/// it.
///
/// # Errors
///
/// What is wrong with `text`, for the human to read, when it names no
/// folder.
pub fn folder_of(text: &str, user: Option<&Path>) -> Result<PathBuf, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Give the folder's path.");
    }
    let path = crate::host::home::expanded_in(text, user)
        .ok_or("There is no home directory for ~ to stand for.")?;
    if !path.is_absolute() {
        return Err("Give the whole path, from / or from ~.");
    }
    if path.exists() && !path.is_dir() {
        return Err("That is a file, not a folder.");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{
        Android, By, IDLE, MACHINE_COX, MACHINE_DATA, Machine, MachineKey, MachineList, Saved,
        SearchEngine, Server, Start, Subagents, Translation, Unchanged, Wrong, add_machine_in,
        folder_of, keep_home_in, keep_in, pages_port_of, remove_machine_in, set_machine_in, within,
    };
    use crate::reading::translate::dialect::Dialect;
    use crate::reading::translate::engines::{Engine, How, Kind};
    use crate::testing::TempDir;
    use serde_json::json;

    #[test]
    fn hosts_the_pages_on_the_port_named_or_on_one_of_its_own() {
        assert_eq!(pages_port_of(None, true), crate::host::hosting::PORT);
        assert_eq!(pages_port_of(None, false), 0, "beside the installed Cox");
        assert_eq!(pages_port_of(Some(json!(8000)), true), 8000);
        assert_eq!(pages_port_of(Some(json!(8000)), false), 8000);
        assert_eq!(
            pages_port_of(Some(json!(70000)), true),
            crate::host::hosting::PORT
        );
        assert_eq!(pages_port_of(Some(json!("8000")), false), 0);
    }

    #[test]
    fn androids_folders_are_read_where_they_are_absolute_paths() {
        let user = Some(Path::new("/home/me"));
        let kept = json!({"sdk": "/opt/android-sdk", "avd": "~/avd"});
        assert_eq!(
            Android::of(Some(&kept), user),
            Android {
                sdk: Some(PathBuf::from("/opt/android-sdk")),
                avd: Some(PathBuf::from("/home/me/avd")),
            }
        );
        let only_sdk = Android {
            sdk: Some(PathBuf::from("/opt/android-sdk")),
            avd: None,
        };
        assert_eq!(Android::of(Some(&kept), None), only_sdk);
        let kept = json!({"sdk": "android-sdk", "avd": 3});
        assert_eq!(Android::of(Some(&kept), user), Android::default());
        assert_eq!(Android::of(Some(&json!("/opt")), user), Android::default());
        assert_eq!(Android::of(None, user), Android::default());
    }

    #[test]
    fn the_home_is_read_and_kept_beside_what_else_the_file_holds() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        assert_eq!(Saved::read_from(&file), Saved::default());

        keep_home_in(&file, Path::new("/work/one")).unwrap();
        assert_eq!(
            Saved::read_from(&file).home,
            Some(PathBuf::from("/work/one"))
        );

        std::fs::write(&file, r#"{"home": "/work/one", "later": 1}"#).unwrap();
        keep_home_in(&file, Path::new("/work/two")).unwrap();
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept["home"], "/work/two");
        assert_eq!(kept["later"], 1);

        keep_in(&file, "agent", Some("Claude".into())).unwrap();
        assert_eq!(Saved::read_from(&file).agent.as_deref(), Some("Claude"));
        keep_in(&file, "agent", None).unwrap();
        assert_eq!(Saved::read_from(&file).agent, None);
        assert_eq!(
            Saved::read_from(&file).home,
            Some(PathBuf::from("/work/two"))
        );
    }

    #[test]
    fn a_setting_kept_leaves_the_others_as_they_were() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        std::fs::write(
            &file,
            r#"{"agent": "Claude", "wiki": "~/notes", "raw": "~/raw",
                "phone": {"tailscale": false}, "translation": {"language": "Japanese"}}"#,
        )
        .unwrap();

        keep_in(&file, "home", Some("/work".into())).unwrap();
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            kept,
            serde_json::json!({"agent": "Claude", "wiki": "~/notes", "raw": "~/raw",
                "phone": {"tailscale": false}, "translation": {"language": "Japanese"},
                "home": "/work"})
        );
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_left_as_the_human_wrote_it() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        for written in [
            "{\"agent\": \"Claude\", \"wiki\": \"~/notes\",}\n",
            "[\"agent\", \"Claude\"]\n",
        ] {
            std::fs::write(&file, written).unwrap();
            let kept = keep_in(&file, "home", Some("/work".into()));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
            let error = format!("{:#}", kept.unwrap_err());
            assert!(error.contains("settings.json"), "{error}");
        }
    }

    #[test]
    fn a_home_that_is_not_a_path_is_not_read() {
        assert!(Saved::parse(br#"{"home": 3}"#).is_err());
        assert_eq!(Saved::parse(b"{}").unwrap(), Saved::default());
    }

    #[test]
    fn the_workflow_is_a_folder_named_whole_or_from_the_home_directory() {
        let saved = Saved::parse(br#"{"workflow": "/srv/cox"}"#).unwrap();
        assert_eq!(saved.workflow, Some(PathBuf::from("/srv/cox")));
        let user = Some(Path::new("/home/me"));
        let saved = Saved::parse_for(br#"{"workflow": "~/dotfiles/cox"}"#, user).unwrap();
        assert_eq!(saved.workflow, Some(PathBuf::from("/home/me/dotfiles/cox")));
        let saved = Saved::parse(br#"{"home": "/work", "workflow": "dotfiles"}"#).unwrap();
        assert_eq!(saved.home, Some(PathBuf::from("/work")));
        assert_eq!(saved.workflow, None);
        assert_eq!(Saved::parse(br#"{"workflow": 3}"#).unwrap().workflow, None);
    }

    #[test]
    fn a_value_within_a_key_is_kept_beside_the_rest_and_takes_the_key_out_with_it() {
        let kept = Some(json!({"endpoint": "http://127.0.0.1:4318", "logs": false}));
        assert_eq!(
            within(kept.clone(), "interval", Some(json!(30))),
            Some(json!({"endpoint": "http://127.0.0.1:4318", "logs": false, "interval": 30}))
        );
        assert_eq!(
            within(kept, "endpoint", None),
            Some(json!({"logs": false})),
            "the rest of the key stays"
        );
        assert_eq!(within(Some(json!({"chats": false})), "chats", None), None);
        assert_eq!(
            within(Some(json!(true)), "chats", Some(json!(false))),
            Some(json!({"chats": false})),
            "what is no object makes way"
        );
        assert_eq!(within(None, "chats", None), None);
    }

    #[test]
    fn the_standing_thread_is_told_of_the_chats_unless_the_human_says_not() {
        for bytes in [
            &b"{}"[..],
            br#"{"standing": {}}"#,
            br#"{"standing": {"chats": true}}"#,
            br#"{"standing": {"chats": "no"}}"#,
            br#"{"standing": false}"#,
        ] {
            assert!(Saved::parse(bytes).unwrap().standing.chats);
        }
        assert!(
            !Saved::parse(br#"{"standing": {"chats": false}}"#)
                .unwrap()
                .standing
                .chats
        );
    }

    #[test]
    fn subagents_run_as_chats_only_when_the_human_says_chats() {
        assert_eq!(
            Saved::parse(br#"{"subagents": "chats"}"#)
                .unwrap()
                .subagents,
            Subagents::Chats
        );
        for bytes in [
            &b"{}"[..],
            br#"{"subagents": "agent"}"#,
            br#"{"subagents": "tabs"}"#,
            br#"{"subagents": true}"#,
        ] {
            assert_eq!(Saved::parse(bytes).unwrap().subagents, Subagents::Agent);
        }
    }

    #[test]
    fn the_agent_of_the_subagents_chats_is_the_one_the_human_names() {
        let named = |bytes: &[u8]| Saved::parse(bytes).unwrap().subagent_agent;
        assert_eq!(
            named(br#"{"subagent_agent": " Claude Agent "}"#).as_deref(),
            Some("Claude Agent")
        );
        for bytes in [
            &b"{}"[..],
            br#"{"subagent_agent": null}"#,
            br#"{"subagent_agent": " "}"#,
            br#"{"subagent_agent": 3}"#,
        ] {
            assert_eq!(named(bytes), None);
        }
    }

    #[test]
    fn vim_is_on_only_when_the_human_says_true() {
        assert!(Saved::parse(br#"{"vim": true}"#).unwrap().vim);
        for bytes in [&b"{}"[..], br#"{"vim": false}"#, br#"{"vim": "yes"}"#] {
            assert!(!Saved::parse(bytes).unwrap().vim);
        }
    }

    #[test]
    fn the_agent_is_named() {
        let saved = Saved::parse(br#"{"agent": " Claude "}"#).unwrap();
        assert_eq!(saved.agent.as_deref(), Some("Claude"));
        for bytes in [
            br#"{"home": "/work", "agent": " "}"#.as_slice(),
            br#"{"home": "/work", "agent": ["npx", "agent"]}"#,
        ] {
            let saved = Saved::parse(bytes).unwrap();
            assert_eq!(saved.agent, None);
            assert_eq!(saved.home, Some(PathBuf::from("/work")));
        }
    }

    #[test]
    fn the_wiki_is_a_folder_as_the_workflow_is() {
        let saved = Saved::parse(br#"{"wiki": "/srv/notes", "workflow": "/srv/cox"}"#).unwrap();
        assert_eq!(saved.wiki, Some(PathBuf::from("/srv/notes")));
        assert_eq!(saved.workflow, Some(PathBuf::from("/srv/cox")));
        assert_eq!(Saved::parse(br#"{"wiki": "notes"}"#).unwrap().wiki, None);
        let saved = Saved::parse(br#"{"raw": "/srv/raw"}"#).unwrap();
        assert_eq!(saved.raw, Some(PathBuf::from("/srv/raw")));
    }

    #[test]
    fn the_wiki_is_read_by_an_engine_named_unless_translating_is_off() {
        let read = |translation: &str| {
            let settings = format!(r#"{{"translation": {translation}}}"#);
            let saved = Saved::parse_for(settings.as_bytes(), Some(Path::new("/home/me"))).unwrap();
            saved.translation
        };
        let by = |translation: &str| read(translation).map(|translation| translation.by);
        // An engine is named among those Cox knows, or those of "engines",
        // and goes ahead of a server still in the file.
        assert_eq!(
            by(r#"{"language": "ja", "engine": "Ollama"}"#),
            Some(By::Engine(Engine::of("Ollama", None, None).unwrap()))
        );
        let named = by(r#"{"language": "ja", "engine": "llama.cpp",
            "server": {"url": "http://127.0.0.1:1234"},
            "engines": {"llama.cpp": {"model": "~/models/a.gguf", "dialect": "plamo"},
                "broken": {}}}"#);
        assert_eq!(
            named,
            Some(By::Engine(Engine {
                name: "llama.cpp".to_owned(),
                how: How::Program {
                    kind: Kind::LlamaCpp,
                    binary: None,
                    args: Vec::new(),
                    idle: IDLE,
                },
                model: Some("/home/me/models/a.gguf".to_owned()),
                dialect: Some(Dialect::Plamo),
            }))
        );
        let own = by(r#"{"language": "ja", "engine": "vLLM",
            "engines": {"vLLM": {"url": "http://pon-home:8000/v1"}}}"#);
        let Some(By::Engine(own)) = own else {
            panic!("{own:?}");
        };
        assert_eq!(own.serves_at(), Some("http://pon-home:8000/v1"));
        // Turned off, or with no language, nothing is translated.
        for off in [
            r#"{"language": "ja", "off": true, "engine": "Ollama"}"#,
            r#"{"off": false, "engines": {"Ollama": {"model": "qwen3:8b"}}}"#,
        ] {
            assert_eq!(read(off), None, "{off}");
        }
        assert!(read(r#"{"language": "ja", "off": false}"#).is_some());
        for wrong in [
            r#"{"language": 3}"#,
            r#"{"language": "ja", "off": "yes"}"#,
            r#"{"language": "ja", "engine": 1}"#,
            r#"{"language": "ja", "engine": "gone"}"#,
            r#"{"language": "ja", "engine": "broken", "engines": {"broken": {}}}"#,
            r#"{"language": "ja", "engine": "Ollama", "agent": "Codex"}"#,
            r#"{"language": "ja", "engine": "Ollama", "engines": {"Ollama": {"url": "h"}}}"#,
        ] {
            let value: serde_json::Value = serde_json::from_str(wrong).unwrap();
            let read = Translation::read_for(&value, Some(Path::new("/home/me")));
            assert!(read.is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_wiki_is_read_in_a_language_by_an_agent_or_a_server() {
        let read = |translation: &str| {
            let settings = format!(r#"{{"home": "/work", "translation": {translation}}}"#);
            let saved = Saved::parse_for(settings.as_bytes(), Some(Path::new("/home/me"))).unwrap();
            // What is wrong with it is said, and the rest of the file counts.
            assert_eq!(saved.home, Some(PathBuf::from("/work")));
            saved.translation
        };
        let by = |translation: &str| read(translation).map(|translation| translation.by);
        assert_eq!(
            read(r#"{"language": " Japanese "}"#),
            Some(Translation {
                language: "Japanese".to_owned(),
                by: By::Agent(None),
            })
        );
        assert_eq!(
            by(r#"{"language": "Japanese", "agent": "Codex"}"#),
            Some(By::Agent(Some("Codex".to_owned())))
        );
        assert_eq!(
            by(r#"{"language": "ja", "server": {"url": "http://127.0.0.1:1234/v1/"}}"#),
            Some(By::Server(Server {
                url: "http://127.0.0.1:1234/v1".to_owned(),
                start: None,
                model: None,
                dialect: Dialect::Chat,
            }))
        );
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        assert_eq!(
            by(r#"{"language": "ja", "server": {
                "start": ["llama-server", "-m", "~/models/x.gguf", "--port", "{port}"],
                "idle": 60, "model": "plamo-3-translate", "style": "plamo"}}"#),
            Some(By::Server(Server {
                url: "http://127.0.0.1:{port}".to_owned(),
                start: Some(Start {
                    command: words(&[
                        "llama-server",
                        "-m",
                        "/home/me/models/x.gguf",
                        "--port",
                        "{port}"
                    ]),
                    idle: Duration::from_mins(1),
                }),
                model: Some("plamo-3-translate".to_owned()),
                dialect: Dialect::Plamo,
            }))
        );
        let started = by(r#"{"language": "ja", "server": {
                "start": ["serve"], "url": "http://localhost:{port}/v1"}}"#);
        assert_eq!(
            started,
            Some(By::Server(Server {
                url: "http://localhost:{port}/v1".to_owned(),
                start: Some(Start {
                    command: words(&["serve"]),
                    idle: IDLE,
                }),
                model: None,
                dialect: Dialect::Chat,
            }))
        );
        for wrong in [
            r"{}",
            r#"{"language": " "}"#,
            r#""Japanese""#,
            r#"{"language": "ja", "agent": 1}"#,
            r#"{"language": "ja", "command": ["plamo-translate"]}"#,
            r#"{"language": "ja", "agent": "Codex", "server": {"url": "http://h"}}"#,
            r#"{"language": "ja", "server": "http://h"}"#,
            r#"{"language": "ja", "server": {}}"#,
            r#"{"language": "ja", "server": {"url": "h:1234"}}"#,
            r#"{"language": "ja", "server": {"url": "http://h:{port}"}}"#,
            r#"{"language": "ja", "server": {"start": []}}"#,
            r#"{"language": "ja", "server": {"start": "llama-server"}}"#,
            r#"{"language": "ja", "server": {"start": ["serve", 1]}}"#,
            r#"{"language": "ja", "server": {"start": ["serve"], "idle": 0}}"#,
            r#"{"language": "ja", "server": {"start": ["serve"], "idle": "5m"}}"#,
            r#"{"language": "ja", "server": {"url": "http://h", "model": 1}}"#,
            r#"{"language": "ja", "server": {"url": "http://h", "style": "gemma"}}"#,
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        // With no home directory, a path from it names nothing.
        let homeless = Saved::parse_for(
            br#"{"translation": {"language": "ja", "server": {"start": ["~/bin/serve"]}}}"#,
            None,
        );
        assert_eq!(homeless.unwrap().translation, None);
    }

    #[test]
    fn a_machine_is_reached_by_its_name_and_runs_cox_as_a_mac_installs_it_unless_told() {
        let saved = Saved::parse(
            br#"{"machines": [
                {"name": "sub"},
                {"name": "linux-1", "ssh": "builder.tail1.ts.net",
                 "cox": "~/.local/bin/cox", "data": "/srv/cox", "permissions": "acceptEdits"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            saved.machines,
            [
                Machine {
                    name: "sub".to_owned(),
                    ssh: "sub".to_owned(),
                    cox: MACHINE_COX.to_owned(),
                    data: MACHINE_DATA.to_owned(),
                    permissions: None,
                },
                Machine {
                    name: "linux-1".to_owned(),
                    ssh: "builder.tail1.ts.net".to_owned(),
                    cox: "~/.local/bin/cox".to_owned(),
                    data: "/srv/cox".to_owned(),
                    permissions: Some("acceptEdits".to_owned()),
                },
            ]
        );
        assert_eq!(Saved::parse(b"{}").unwrap().machines, []);
    }

    #[test]
    fn a_machine_that_is_wrong_is_left_out_and_the_rest_count() {
        for wrong in [
            "{}",
            r#"{"name": ""}"#,
            r#"{"name": "../sub"}"#,
            r#"{"name": "-sub"}"#,
            r#"{"name": "sub", "ssh": "-oProxyCommand=sh"}"#,
            r#"{"name": "sub", "ssh": "a b"}"#,
            r#"{"name": "sub", "ssh": 1}"#,
            r#"{"name": "sub", "cox": "Cox.app"}"#,
            r#"{"name": "sub", "data": "data"}"#,
            r#"{"name": "sub", "permissions": true}"#,
            r#"{"name": "first", "ssh": "other"}"#,
        ] {
            let file =
                format!(r#"{{"home": "/work", "machines": [{{"name": "first"}}, {wrong}]}}"#);
            let saved = Saved::parse(file.as_bytes()).unwrap();
            assert_eq!(saved.machines.len(), 1, "{wrong}");
            assert_eq!(saved.machines[0].ssh, "first", "{wrong}");
            assert_eq!(saved.home, Some(PathBuf::from("/work")));
        }
        let saved = Saved::parse(br#"{"home": "/work", "machines": {"name": "sub"}}"#).unwrap();
        assert_eq!(saved.machines, []);
        assert_eq!(saved.home, Some(PathBuf::from("/work")));
    }

    /// What `file` holds, as JSON.
    fn held(file: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    #[test]
    fn a_machine_added_is_written_with_no_more_than_it_needs_and_is_listed() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"home": "/work"}"#).unwrap();

        add_machine_in(&file, " sub ", None).unwrap();
        add_machine_in(&file, "same", Some("same")).unwrap();
        add_machine_in(&file, "builder", Some(" ci@10.0.4.12 ")).unwrap();
        assert_eq!(
            held(&file),
            json!({"home": "/work", "machines": [
                {"name": "sub"},
                {"name": "same"},
                {"name": "builder", "ssh": "ci@10.0.4.12"},
            ]})
        );
        let listed = Saved::read_from(&file).machines;
        let reached: Vec<(&str, &str)> = listed
            .iter()
            .map(|machine| (machine.name.as_str(), machine.ssh.as_str()))
            .collect();
        assert_eq!(
            reached,
            [
                ("sub", "sub"),
                ("same", "same"),
                ("builder", "ci@10.0.4.12")
            ]
        );
        assert_eq!(listed[2].cox, MACHINE_COX);
        assert_eq!(listed[2].data, MACHINE_DATA);
    }

    #[test]
    fn a_machine_that_would_be_left_out_or_is_listed_already_is_not_added() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        let written = r#"{"machines": [{"name": "sub"}]}"#;
        std::fs::write(&file, written).unwrap();

        let refused = |name: &str, ssh: Option<&str>| {
            let refused = add_machine_in(&file, name, ssh).unwrap_err();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
            refused
        };
        assert!(matches!(refused("", None), Unchanged::Wrong(Wrong::Name)));
        assert!(matches!(
            refused("../sub", None),
            Unchanged::Wrong(Wrong::Name)
        ));
        assert!(matches!(
            refused("other", Some("-oProxyCommand=sh")),
            Unchanged::Wrong(Wrong::Key(MachineKey::Ssh))
        ));
        assert!(matches!(
            refused("sub", Some("mac-mini")),
            Unchanged::Listed
        ));
        assert_eq!(
            refused("other", Some("a b")).to_string(),
            "Give a host, as ssh takes it, with no space in it."
        );
    }

    #[test]
    fn a_change_of_a_machine_leaves_the_rest_of_the_list_as_it_was() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        std::fs::write(
            &file,
            r#"{"vim": true, "machines": [
                {"name": "first", "note": "the one in the hall"},
                {"name": "sub", "ssh": 1},
                "not a machine",
                {"name": "sub", "ssh": "mac-mini", "later": {"kept": true}}
            ]}"#,
        )
        .unwrap();
        let entry = |at: usize| held(&file)["machines"][at].clone();

        set_machine_in(&file, "sub", MachineKey::Ssh, Some(" mini.tail1.ts.net ")).unwrap();
        set_machine_in(&file, "sub", MachineKey::Permissions, Some("acceptEdits")).unwrap();
        set_machine_in(&file, "sub", MachineKey::Cox, Some("~/.local/bin/cox")).unwrap();
        set_machine_in(&file, "sub", MachineKey::Data, Some("/srv/cox")).unwrap();
        assert_eq!(
            held(&file),
            json!({"vim": true, "machines": [
                {"name": "first", "note": "the one in the hall"},
                {"name": "sub", "ssh": 1},
                "not a machine",
                {"name": "sub", "ssh": "mini.tail1.ts.net", "later": {"kept": true},
                 "permissions": "acceptEdits", "cox": "~/.local/bin/cox", "data": "/srv/cox"}
            ]})
        );
        assert_eq!(
            Saved::read_from(&file).machines[1],
            Machine {
                name: "sub".to_owned(),
                ssh: "mini.tail1.ts.net".to_owned(),
                cox: "~/.local/bin/cox".to_owned(),
                data: "/srv/cox".to_owned(),
                permissions: Some("acceptEdits".to_owned()),
            }
        );

        // Emptied, or given as what holds without it, a key goes.
        set_machine_in(&file, "sub", MachineKey::Ssh, Some("sub")).unwrap();
        set_machine_in(&file, "sub", MachineKey::Permissions, Some(" ")).unwrap();
        set_machine_in(&file, "sub", MachineKey::Cox, Some(MACHINE_COX)).unwrap();
        set_machine_in(&file, "sub", MachineKey::Data, None).unwrap();
        assert_eq!(entry(3), json!({"name": "sub", "later": {"kept": true}}));
        assert_eq!(
            entry(0),
            json!({"name": "first", "note": "the one in the hall"})
        );
        assert_eq!(entry(1), json!({"name": "sub", "ssh": 1}));
    }

    #[test]
    fn a_change_that_would_have_the_machine_left_out_is_refused_and_says_why() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        let written = r#"{"machines": [{"name": "sub", "data": "/srv/cox"}]}"#;
        std::fs::write(&file, written).unwrap();

        let refused = |name: &str, key: MachineKey, value: &str| {
            let refused = set_machine_in(&file, name, key, Some(value)).unwrap_err();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
            refused.to_string()
        };
        assert_eq!(
            refused("sub", MachineKey::Ssh, "-oProxyCommand=sh"),
            "Give a host, as ssh takes it, with no space in it."
        );
        for key in [MachineKey::Cox, MachineKey::Data] {
            assert_eq!(
                refused("sub", key, "Cox.app"),
                "Give the whole path there, from / or from ~/."
            );
        }
        assert_eq!(
            refused("other", MachineKey::Ssh, "mac-mini"),
            "settings.json lists no machine of that name now."
        );

        // What the file has in place of a list is the human's to mend.
        for written in [r#"{"machines": {"name": "sub"}}"#, "[]"] {
            std::fs::write(&file, written).unwrap();
            let adds = add_machine_in(&file, "other", None).unwrap_err();
            assert!(adds.to_string().contains("settings.json"), "{adds}");
            assert!(remove_machine_in(&file, "sub").is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
        }
    }

    #[test]
    fn a_machine_removed_goes_with_what_names_it_again_and_the_last_takes_the_list() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        std::fs::write(
            &file,
            r#"{"vim": true, "machines": [
                {"name": "sub"}, {"name": "sub", "ssh": 1}, {"name": "other"},
                {"name": "sub", "ssh": "mac-mini"}
            ]}"#,
        )
        .unwrap();

        remove_machine_in(&file, "sub").unwrap();
        assert_eq!(
            held(&file)["machines"],
            json!([{"name": "sub", "ssh": 1}, {"name": "other"}])
        );
        assert!(matches!(
            remove_machine_in(&file, "sub"),
            Err(Unchanged::Unlisted)
        ));

        std::fs::write(&file, r#"{"vim": true, "machines": [{"name": "other"}]}"#).unwrap();
        remove_machine_in(&file, "other").unwrap();
        assert_eq!(held(&file), json!({"vim": true}));
    }

    #[test]
    fn the_list_for_the_settings_counts_the_entries_that_are_no_machine() {
        let kept = json!([
            {"name": "sub"}, {"name": "sub", "ssh": "again"}, {"name": "-wrong"}, 3,
            {"name": "builder", "cox": "/opt/cox", "permissions": "acceptEdits"}
        ]);
        let list = MachineList::of(Some(&kept));
        let names: Vec<&str> = (list.machines.iter())
            .map(|machine| machine.name.as_str())
            .collect();
        assert_eq!(names, ["sub", "builder"]);
        assert_eq!(list.left_out, 2);
        let given = |key: MachineKey| key.given(&list.machines[1]);
        assert_eq!(given(MachineKey::Ssh), None);
        assert_eq!(given(MachineKey::Cox), Some("/opt/cox"));
        assert_eq!(given(MachineKey::Data), None);
        assert_eq!(given(MachineKey::Permissions), Some("acceptEdits"));

        assert_eq!(MachineList::of(None), MachineList::default());
        let no_list = MachineList::of(Some(&json!({"name": "sub"})));
        assert_eq!((no_list.machines.len(), no_list.left_out), (0, 1));
    }

    #[test]
    fn a_folder_is_typed_whole_or_from_the_home_directory() {
        let user = Path::new("/home/me");
        assert_eq!(folder_of("~", Some(user)), Ok(PathBuf::from("/home/me")));
        assert_eq!(
            folder_of(" ~/Work ", Some(user)),
            Ok(PathBuf::from("/home/me/Work"))
        );
        assert_eq!(
            folder_of("/srv/cox", Some(user)),
            Ok(PathBuf::from("/srv/cox"))
        );
        assert!(folder_of("Work", Some(user)).is_err());
        assert!(folder_of("~other/Work", Some(user)).is_err());
        assert!(folder_of("", Some(user)).is_err());
        assert!(folder_of("~/Work", None).is_err());
    }

    #[test]
    fn the_search_engine_is_google_unless_the_file_names_a_good_one() {
        assert_eq!(Saved::parse(b"{}").unwrap().search, None);
        assert_eq!(
            super::SearchEngine::default().url("a"),
            "https://www.google.com/search?q=a"
        );
        let saved = Saved::parse(br#"{"search": "https://duckduckgo.com/?q=%s"}"#).unwrap();
        assert_eq!(
            saved.search.map(|engine| engine.url("rust")),
            Some("https://duckduckgo.com/?q=rust".to_owned())
        );
        for wrong in [
            br#"{"home": "/work", "search": "https://duckduckgo.com/"}"#.as_slice(),
            br#"{"home": "/work", "search": "ftp://example.com/?q=%s"}"#,
            br#"{"home": "/work", "search": "duckduckgo.com/?q=%s"}"#,
            br#"{"home": "/work", "search": 3}"#,
        ] {
            let saved = Saved::parse(wrong).unwrap();
            assert_eq!(saved.search, None);
            assert_eq!(saved.home, Some(PathBuf::from("/work")));
        }
    }

    #[test]
    fn the_words_searched_are_encoded() {
        let engine = SearchEngine::of(" https://www.google.com/search?q=%s ").unwrap();
        assert_eq!(
            engine.url("rust & gpui"),
            "https://www.google.com/search?q=rust+%26+gpui"
        );
        assert_eq!(
            engine.url("\u{691c}\u{7d22}"),
            "https://www.google.com/search?q=%E6%A4%9C%E7%B4%A2"
        );
        assert_eq!(
            engine.url("a=b?c#d/e%"),
            "https://www.google.com/search?q=a%3Db%3Fc%23d%2Fe%25"
        );
        assert_eq!(engine.host(), "google.com");
        assert_eq!(
            SearchEngine::of("http://localhost:8080/s/%s")
                .unwrap()
                .host(),
            "localhost"
        );
        assert!(SearchEngine::of("javascript:alert(%s)").is_err());
    }
}
