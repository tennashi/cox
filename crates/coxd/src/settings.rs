//! What the human sets of Cox itself, on the window's settings screen,
//! which lasts across runs in `settings.json`, where Cox keeps
//! what lasts (see [`cox_core::storage`]), as `{"home": "/home/me/Cox"}`.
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

mod file;
mod folders;
mod machines;
mod translation;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use cox_core::storage::Kept;
use serde_json::Value;

use self::file::keep_in;
pub use self::file::{keep, keep_within, kept, kept_within};
pub use self::folders::{
    DIRECTORIES, Folder, HOME, PROJECTS, folder_of, home_for_chats, home_for_chats_of, keep_home,
    pages, raw, raw_in_home, wiki, workflow,
};
pub use self::machines::{
    MACHINE_COX, MACHINE_DATA, MACHINES, Machine, MachineKey, MachineList, Unchanged, Wrong,
    add_machine, machine_list, remove_machine, set_machine,
};
pub use self::translation::{By, IDLE, PORT, Server, Start, Translation};
pub(crate) use self::translation::{NoWords, expanded_word, idle_of, url_of, words_of};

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

impl Saved {
    /// The settings this Cox keeps, or none when there are none, or they
    /// cannot be read, which is said.
    #[must_use]
    pub fn read() -> Self {
        cox_core::storage::path(Kept::Settings)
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
        Self::parse_for(bytes, cox_core::home::home().as_deref())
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

/// The port Cox hosts its pages on: what `settings.json` names, as
/// `{"pages": {"port": 7420}}`, or else [`crate::host::hosting::PORT`] for an
/// installed Cox, and 0, any the system picks, for any other, so that a
/// Cox being built runs beside the installed one.
#[must_use]
pub fn pages_port() -> u16 {
    pages_port_of(kept_within("pages", "port"), cox_core::storage::installed())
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

/// Keeps `agent`, by its name in `agents.json`, or the name the registry
/// gives it, as the agent a new chat talks to when the command line names
/// none, or, with none, names none, in this Cox's `settings.json`.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep_agent(agent: Option<&str>) -> anyhow::Result<()> {
    let file = cox_core::storage::path(Kept::Settings)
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
            let named = cox_core::home::expanded_in(kept?.get(key)?.as_str()?, user)?;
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
    Android::of(kept(ANDROID).as_ref(), cox_core::home::home().as_deref())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{Android, Saved, SearchEngine, Subagents, pages_port_of};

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
