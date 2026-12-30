//! The other machines whose Cox may run chats for this one, as
//! `settings.json` lists them, and the changes the settings screen makes
//! of the list (see [`Machine`]).

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use cox_core::storage::Kept;
use serde_json::{Map, Value};

use super::file::{kept, read_in, write_in};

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
    pub(super) fn listed(value: &Value) -> Vec<Self> {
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
    cox_core::storage::path(Kept::Settings)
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{
        MACHINE_COX, MACHINE_DATA, Machine, MachineKey, MachineList, Unchanged, Wrong,
        add_machine_in, remove_machine_in, set_machine_in,
    };
    use crate::settings::Saved;
    use crate::testing::TempDir;

    /// What `file` holds, as JSON.
    fn held(file: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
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
}
