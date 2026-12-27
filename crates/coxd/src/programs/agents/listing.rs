//! `agents.json` as the settings screen changes it: each agent's object
//! whole, so that what Cox does not know of it stays, written back as the
//! human would write it, for the human alone (mode 0600), since an
//! agent's `env` may hold a secret.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Map, Value};

/// The agents `agents.json` lists, in its order.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Listing {
    agents: Vec<Map<String, Value>>,
}

/// An agent as the settings screen shows it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub command: Vec<String>,
    /// The names of the variables its `env` sets, without their values,
    /// which may be secrets.
    pub sets: Vec<String>,
}

impl Listing {
    /// `agents.json` as it is now, with no agents when there is none.
    ///
    /// # Errors
    ///
    /// When Cox has no place for it, or it cannot be read as a list of
    /// agents.
    pub fn read() -> anyhow::Result<Self> {
        Self::read_from(&file()?)
    }

    fn read_from(file: &Path) -> anyhow::Result<Self> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", file.display()));
            }
        };
        crate::host::storage::tighten(file);
        let listed: Vec<Value> = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a list of agents", file.display()))?;
        let agents = listed
            .into_iter()
            .map(|agent| match agent {
                Value::Object(agent) => Ok(agent),
                _ => bail!("{} lists something that is not an agent", file.display()),
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self { agents })
    }

    /// Each agent's name and command, as the file has them, an agent with
    /// none having them empty, with the names of what its `env` sets.
    #[must_use]
    pub fn agents(&self) -> Vec<Listed> {
        self.agents
            .iter()
            .map(|agent| {
                let name = agent
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let command = agent
                    .get("command")
                    .and_then(Value::as_array)
                    .map_or_default(|words| {
                        words
                            .iter()
                            .filter_map(|word| word.as_str().map(str::to_owned))
                            .collect()
                    });
                Listed {
                    name,
                    command,
                    sets: env(agent).into_keys().collect(),
                }
            })
            .collect()
    }

    /// `command` with what the `env` of the agent named `name` sets ahead
    /// of it, as the agent runs it: `command` itself when no agent is
    /// named so, or it has no `env`.
    #[must_use]
    pub fn with_env(&self, name: &str, command: Vec<String>) -> Vec<String> {
        match self.position(name) {
            Some(at) => super::with_env(name, &env(&self.agents[at]), command),
            None => command,
        }
    }

    /// Lists the agent named `was`, or with none, a new one at the end, as
    /// `name`, running `command`.
    ///
    /// # Errors
    ///
    /// When there is no agent named `was`, or another agent is named
    /// `name` already.
    pub fn set(&mut self, was: Option<&str>, name: &str, command: &[String]) -> anyhow::Result<()> {
        let at = was.map(|was| self.position(was).context("agents.json lists it no more"));
        let at = at.transpose()?;
        if self.position(name).is_some_and(|other| Some(other) != at) {
            bail!("Another agent is named {name} already.");
        }
        let at = at.unwrap_or_else(|| {
            self.agents.push(Map::new());
            self.agents.len() - 1
        });
        let agent = &mut self.agents[at];
        agent.insert("name".to_owned(), Value::String(name.to_owned()));
        agent.insert(
            "command".to_owned(),
            Value::Array(command.iter().cloned().map(Value::String).collect()),
        );
        Ok(())
    }

    /// Takes the agent named `name` out of the list, if it has one.
    pub fn remove(&mut self, name: &str) {
        if let Some(at) = self.position(name) {
            self.agents.remove(at);
        }
    }

    /// Keeps the list as `agents.json`, for the human alone.
    ///
    /// # Errors
    ///
    /// When Cox has no place for it, or it cannot be written.
    pub fn keep(&self) -> anyhow::Result<()> {
        self.keep_in(&file()?)
    }

    fn keep_in(&self, file: &Path) -> anyhow::Result<()> {
        let listed: Vec<Value> = self.agents.iter().cloned().map(Value::Object).collect();
        let mut text = serde_json::to_string_pretty(&listed)?;
        text.push('\n');
        crate::host::storage::keep_secret(file, text.as_bytes())
            .with_context(|| format!("writing {}", file.display()))
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.agents
            .iter()
            .position(|agent| agent.get("name").and_then(Value::as_str) == Some(name))
    }
}

/// What the `env` of `agent` sets, a variable's name and its value: of
/// what it holds, the values that are text.
fn env(agent: &Map<String, Value>) -> BTreeMap<String, String> {
    agent
        .get("env")
        .and_then(Value::as_object)
        .map_or_default(|env| {
            env.iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                .collect()
        })
}

/// Where `agents.json` is.
fn file() -> anyhow::Result<PathBuf> {
    crate::host::storage::path(crate::host::storage::Kept::Agents)
        .context("there is no place to keep the agents")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|&word| word.to_owned()).collect()
    }

    /// The agent named `name` that runs `command` and sets nothing.
    fn listed(name: &str, command: &[&str]) -> Listed {
        Listed {
            name: name.to_owned(),
            command: words(command),
            sets: Vec::new(),
        }
    }

    /// An `agents.json` in a folder of the test's own that lists Codex
    /// with a note Cox does not know, and its path.
    fn listing_file() -> (TempDir, PathBuf) {
        let folder = TempDir::new();
        let file = folder.join("agents.json");
        fs::write(
            &file,
            r#"[{"name": "Codex", "command": ["codex-acp"], "note": "mine"}]"#,
        )
        .unwrap();
        (folder, file)
    }

    /// The listing of `file`, changed by `change`, as it reads once kept.
    fn kept(file: &Path, change: impl FnOnce(&mut Listing)) -> Listing {
        let mut listing = Listing::read_from(file).unwrap();
        change(&mut listing);
        listing.keep_in(file).unwrap();
        Listing::read_from(file).unwrap()
    }

    #[test]
    fn no_file_lists_no_agents() {
        let folder = TempDir::new();

        let listing = Listing::read_from(&folder.join("agents.json")).unwrap();

        assert_eq!(listing, Listing::default());
    }

    #[test]
    fn an_agent_added_is_kept_after_those_listed() {
        let (_folder, file) = listing_file();

        let listing = kept(&file, |listing| {
            listing
                .set(None, "Claude", &words(&["npx", "-y", "claude-agent-acp"]))
                .unwrap();
        });

        assert_eq!(
            listing.agents(),
            [
                listed("Codex", &["codex-acp"]),
                listed("Claude", &["npx", "-y", "claude-agent-acp"]),
            ]
        );
    }

    #[test]
    fn an_agent_changed_is_kept_in_its_place_with_what_cox_does_not_know() {
        let (_folder, file) = listing_file();

        let listing = kept(&file, |listing| {
            listing
                .set(Some("Codex"), "Codex CLI", &words(&["X=1", "codex-acp"]))
                .unwrap();
        });

        assert_eq!(
            listing.agents(),
            [listed("Codex CLI", &["X=1", "codex-acp"])]
        );
        assert_eq!(listing.agents[0]["note"], "mine");
    }

    #[test]
    fn an_agent_not_listed_cannot_be_changed() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();

        assert!(listing.set(Some("Gone"), "Gone", &[]).is_err());

        assert_eq!(listing.agents().len(), 1);
    }

    #[test]
    fn an_agent_cannot_take_the_name_of_another() {
        let (_folder, file) = listing_file();
        let mut listing = Listing::read_from(&file).unwrap();
        listing
            .set(None, "Claude", &words(&["claude-agent-acp"]))
            .unwrap();

        assert!(listing.set(None, "Claude", &[]).is_err());

        assert_eq!(listing.agents().len(), 2);
    }

    #[test]
    fn an_agent_removed_is_no_longer_listed() {
        let (_folder, file) = listing_file();

        let listing = kept(&file, |listing| listing.remove("Codex"));

        assert_eq!(listing.agents(), []);
    }

    #[test]
    fn an_agents_env_stays_as_the_agent_changes_and_shows_by_its_names_alone() {
        let (_folder, file) = listing_file();
        fs::write(
            &file,
            r#"[{"name": "Gemini", "command": ["gemini", "--acp"],
                 "env": {"GOOGLE_CLOUD_PROJECT": "my-project", "GEMINI_API_KEY": "s3cret"}}]"#,
        )
        .unwrap();

        let listing = kept(&file, |listing| {
            listing
                .set(Some("Gemini"), "Gemini CLI", &words(&["gemini", "--acp"]))
                .unwrap();
        });

        assert_eq!(
            listing.agents(),
            [Listed {
                sets: words(&["GEMINI_API_KEY", "GOOGLE_CLOUD_PROJECT"]),
                ..listed("Gemini CLI", &["gemini", "--acp"])
            }]
        );
        assert_eq!(
            listing.with_env("Gemini CLI", words(&["gemini", "--acp"])),
            words(&[
                "GEMINI_API_KEY=s3cret",
                "GOOGLE_CLOUD_PROJECT=my-project",
                "gemini",
                "--acp"
            ])
        );
        assert_eq!(
            listing.with_env("Gone", words(&["gemini"])),
            words(&["gemini"])
        );
    }

    #[test]
    fn the_file_is_kept_and_read_for_the_human_alone() {
        use std::os::unix::fs::PermissionsExt as _;

        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
        let (_folder, file) = listing_file();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

        let listing = Listing::read_from(&file).unwrap();
        assert_eq!(mode(&file), 0o600, "read");

        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        listing.keep_in(&file).unwrap();
        assert_eq!(mode(&file), 0o600, "kept");
    }

    #[test]
    fn a_file_that_is_not_a_list_cannot_be_read() {
        let (_folder, file) = listing_file();
        fs::write(&file, r#"{"name": "Codex"}"#).unwrap();

        assert!(Listing::read_from(&file).is_err());
    }
}
