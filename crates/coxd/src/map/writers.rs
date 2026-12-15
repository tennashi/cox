//! Who writes each state of a map, as [`Maps`](super::Maps) drew it
//! last, kept in a file for what has no `Maps` to ask and must not wait
//! for a drawing: a contract names states of the map, and is told from
//! this file who writes them, in which files, and which writers the
//! map's vocabulary does not list (see [`crate::contract`]). The window
//! reads contracts in its own process, coxd draws the maps in its own,
//! and both keep what lasts in the same folder.
//!
//! One writer, `Maps`, after each drawing; any reader, any time: the file
//! is written whole beside itself and renamed, and only when what it
//! says changed, so that its size and time tell a reader that asks every
//! few seconds whether to read it again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cox_editor::map::generated::{Drift, DriftKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::{IndexState, Indexed, State, Told};

/// Who writes the states of one map, and what the map was drawn of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writers {
    /// The map's name, as `shop/use`.
    pub map: String,
    /// The sum of the vocabulary it was drawn from (see [`sum`]).
    pub vocabulary: String,
    /// The code it was drawn of, repository by repository.
    pub of: Vec<Of>,
    /// Whether the code of every language of every repository was in
    /// it: of a map that is not whole, the writers may be fewer than
    /// write, so no drift is told from them.
    pub whole: bool,
    /// Whether an index was being made as it was drawn: it is to be
    /// drawn again, to have that code in it.
    pub indexing: bool,
    /// The map's states, by id.
    pub states: BTreeMap<String, Written>,
}

/// The code of one repository that a map was drawn of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Of {
    /// The repository, by its folder from the project's, as
    /// `directories/cox`, or empty for the project's folder itself.
    pub directory: String,
    /// The commit that was checked out, if there was one.
    pub commit: Option<String>,
    /// The commits whose indexes the map was drawn from: `commit` alone
    /// once every index of it is made.
    pub drawn: Vec<String>,
}

/// A state of a map, and who writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub name: String,
    pub writers: Vec<Writer>,
}

/// The code of one node that writes a state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writer {
    pub node: String,
    /// The box that owns the code, if one does.
    #[serde(rename = "box")]
    pub owner: Option<String>,
    /// Whether the vocabulary lists it among the state's writers.
    pub listed: bool,
    /// Why it was agreed to leave it unlisted, if it was.
    pub agreed: Option<String>,
    /// Where it writes: each file from the project's folder, as
    /// `directories/shop/src/admin/refunds.ts`, and the line.
    pub sites: Vec<Site>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Site {
    pub file: String,
    pub line: usize,
}

impl Writer {
    /// The id of the drift the map tells of it, if it is not listed: the
    /// one of the box that owns its code, as `unlisted-write:orders|admin`.
    #[must_use]
    pub fn drift(&self, state: &str) -> String {
        format!(
            "unlisted-write:{state}|{}",
            self.owner.as_deref().unwrap_or(&self.node)
        )
    }
}

/// The sum of a vocabulary's text, as [`Writers::vocabulary`] has it.
#[must_use]
pub fn sum(vocabulary: &str) -> String {
    let sum = format!("{:x}", Sha256::digest(vocabulary.as_bytes()));
    sum[..16].to_owned()
}

/// The folder this Cox keeps the writers in, if it can tell where it
/// keeps what lasts.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    crate::storage::path(crate::storage::Kept::StateWriters)
}

/// The file in `folder` that keeps the writers of the map `map` of the
/// project in `root`.
#[must_use]
pub fn file(folder: &Path, root: &Path, map: &str) -> PathBuf {
    let mut of = Sha256::new();
    of.update(root.as_os_str().as_encoded_bytes());
    of.update([0]);
    of.update(map.as_bytes());
    let of = format!("{:x}", of.finalize());
    folder.join(format!("{}.json", &of[..24]))
}

/// The writers of the map `map` of the project in `root`, as kept in
/// `folder`; none before the map was drawn, and for a file that does not
/// read, as one of another Cox's making.
#[must_use]
pub fn kept(folder: &Path, root: &Path, map: &str) -> Option<Writers> {
    let text = std::fs::read(file(folder, root, map)).ok()?;
    serde_json::from_slice(&text).ok()
}

impl Writers {
    /// Who writes the `states` of the map `map`, drawn from the
    /// vocabulary of the sum `vocabulary` and from `indexes`, with the
    /// `drift` it tells, for why an unlisted writer was agreed to.
    fn of(
        map: &str,
        vocabulary: &str,
        indexes: &[Indexed],
        states: &[cox_editor::map::generated::State],
        drift: &[Drift],
    ) -> Self {
        let mut of: Vec<Of> = Vec::new();
        for indexed in indexes {
            let at = of
                .iter()
                .position(|of| of.directory == indexed.directory)
                .unwrap_or_else(|| {
                    of.push(Of {
                        directory: indexed.directory.clone(),
                        commit: indexed.commit.clone(),
                        drawn: Vec::new(),
                    });
                    of.len() - 1
                });
            if let Some(drawn) = &indexed.drawn
                && !of[at].drawn.contains(drawn)
            {
                of[at].drawn.push(drawn.clone());
            }
        }
        let agreed = |id: &str| {
            drift
                .iter()
                .find(|drift| drift.kind == DriftKind::UnlistedWrite && drift.id == id)
                .and_then(|drift| drift.agreed.clone())
        };
        let states = states
            .iter()
            .map(|state| {
                let writers = state
                    .writers
                    .iter()
                    .map(|writer| {
                        let mut sites: Vec<Site> = writer
                            .sites
                            .iter()
                            .map(|site| Site {
                                file: site.file.clone(),
                                line: site.line,
                            })
                            .collect();
                        sites.sort();
                        sites.dedup();
                        let mut writer = Writer {
                            node: writer.node.clone(),
                            owner: writer.owner.clone(),
                            listed: writer.listed,
                            agreed: None,
                            sites,
                        };
                        if !writer.listed {
                            writer.agreed = agreed(&writer.drift(&state.id));
                        }
                        writer
                    })
                    .collect();
                let written = Written {
                    name: state.name.clone(),
                    writers,
                };
                (state.id.clone(), written)
            })
            .collect();
        Self {
            map: map.to_owned(),
            vocabulary: vocabulary.to_owned(),
            of,
            whole: State::of(indexes) == State::Ready,
            indexing: indexes
                .iter()
                .any(|indexed| matches!(indexed.state, IndexState::Indexing { .. })),
            states,
        }
    }
}

/// Keeps in `folder` who writes the states of the map `told` tells,
/// drawn from the vocabulary of the sum `vocabulary`. A map with no
/// vocabulary that reads keeps nothing, and leaves what was kept.
pub(super) fn keep(folder: &Path, told: &Told, vocabulary: &str) {
    let (Some(name), Some(map)) = (&told.name, &told.map) else {
        return;
    };
    let writers = Writers::of(name, vocabulary, &told.indexes, &map.states, &map.drift);
    let Ok(text) = serde_json::to_vec(&writers) else {
        return;
    };
    let file = file(folder, &told.root, name);
    if std::fs::read(&file).is_ok_and(|kept| kept == text) {
        return;
    }
    // A reader never meets half a file: it is written beside itself,
    // then takes its name at once.
    let beside = file.with_extension(format!("{}.tmp", std::process::id()));
    let written = std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&beside, &text))
        .and_then(|()| std::fs::rename(&beside, &file));
    if let Err(error) = written {
        tracing::warn!(
            "the writers of the map {name} are not kept in {}: {error}",
            file.display()
        );
        let _ = std::fs::remove_file(&beside);
    }
}

#[cfg(test)]
mod tests {
    use cox_editor::map::generated::{self as generated, Write};

    use super::*;

    fn indexed(directory: &str, commit: &str, drawn: Option<&str>, state: IndexState) -> Indexed {
        Indexed {
            directory: directory.to_owned(),
            language: Some("Rust".to_owned()),
            indexer: Some("fake".to_owned()),
            commit: Some(commit.to_owned()),
            drawn: drawn.map(str::to_owned),
            note: None,
            state,
        }
    }

    fn writer(
        node: &str,
        owner: Option<&str>,
        listed: bool,
        sites: &[(&str, usize)],
    ) -> generated::Writer {
        generated::Writer {
            node: node.to_owned(),
            owner: owner.map(str::to_owned),
            listed,
            drivers: Vec::new(),
            sites: sites
                .iter()
                .map(|(file, line)| Write {
                    file: (*file).to_owned(),
                    line: *line,
                    within: String::new(),
                    function: None,
                    writes: "Store.items".to_owned(),
                    key: None,
                })
                .collect(),
        }
    }

    fn orders(writers: Vec<generated::Writer>) -> generated::State {
        generated::State {
            id: "orders".to_owned(),
            name: "Orders".to_owned(),
            node: "store".to_owned(),
            rule: None,
            types: Vec::new(),
            changing: Vec::new(),
            allowed: Vec::new(),
            drivers: None,
            writers,
        }
    }

    fn unlisted(id: &str, agreed: Option<&str>) -> Drift {
        Drift {
            id: id.to_owned(),
            kind: DriftKind::UnlistedWrite,
            nodes: Vec::new(),
            text: String::new(),
            count: None,
            at: Vec::new(),
            agreed: agreed.map(str::to_owned),
        }
    }

    #[test]
    fn each_states_writers_are_kept_with_where_they_write_and_whether_listed() {
        let states = [orders(vec![
            writer(
                "shop/Orders",
                Some("orders"),
                true,
                &[("directories/shop/src/orders/service.ts", 44)],
            ),
            writer(
                "shop/Refunds",
                Some("admin"),
                false,
                &[
                    ("directories/shop/src/admin/refunds.ts", 120),
                    ("directories/shop/src/admin/refunds.ts", 88),
                    ("directories/shop/src/admin/refunds.ts", 120),
                ],
            ),
            writer(
                "shop/tools",
                None,
                false,
                &[("directories/shop/tools/fix.ts", 3)],
            ),
        ])];
        let drift = [
            unlisted("unlisted-write:orders|admin", None),
            unlisted("unlisted-write:orders|shop/tools", Some("A one-off tool.")),
        ];
        let indexes = [indexed(
            "directories/shop",
            "c1",
            Some("c1"),
            IndexState::Ready,
        )];
        let kept = Writers::of("shop/use", "sum", &indexes, &states, &drift);

        assert_eq!(kept.map, "shop/use");
        assert!(kept.whole);
        assert!(!kept.indexing);
        let writers = &kept.states["orders"].writers;
        assert_eq!(kept.states["orders"].name, "Orders");
        let told: Vec<(&str, Option<&str>, bool, Option<&str>)> = writers
            .iter()
            .map(|writer| {
                (
                    writer.node.as_str(),
                    writer.owner.as_deref(),
                    writer.listed,
                    writer.agreed.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                ("shop/Orders", Some("orders"), true, None),
                ("shop/Refunds", Some("admin"), false, None),
                ("shop/tools", None, false, Some("A one-off tool.")),
            ]
        );
        let lines: Vec<usize> = writers[1].sites.iter().map(|site| site.line).collect();
        assert_eq!(lines, [88, 120]);
        assert_eq!(writers[1].drift("orders"), "unlisted-write:orders|admin");
        assert_eq!(
            writers[2].drift("orders"),
            "unlisted-write:orders|shop/tools"
        );
    }

    #[test]
    fn a_map_is_kept_with_the_commits_it_was_drawn_of_and_whether_it_is_whole() {
        let indexing = [
            indexed(
                "directories/shop",
                "c2",
                Some("c1"),
                IndexState::Indexing { since: 0 },
            ),
            indexed("directories/shop", "c2", Some("c2"), IndexState::Ready),
            indexed(
                "directories/api",
                "d1",
                None,
                IndexState::Indexing { since: 0 },
            ),
        ];
        let kept = Writers::of("use", "sum", &indexing, &[], &[]);
        assert!(!kept.whole);
        assert!(kept.indexing);
        assert_eq!(
            kept.of,
            [
                Of {
                    directory: "directories/shop".to_owned(),
                    commit: Some("c2".to_owned()),
                    drawn: vec!["c1".to_owned(), "c2".to_owned()],
                },
                Of {
                    directory: "directories/api".to_owned(),
                    commit: Some("d1".to_owned()),
                    drawn: Vec::new(),
                },
            ]
        );

        let failed = [indexed(
            "",
            "c1",
            None,
            IndexState::Failed {
                reason: "no".to_owned(),
            },
        )];
        let kept = Writers::of("use", "sum", &failed, &[], &[]);
        assert!(!kept.whole);
        assert!(!kept.indexing);
    }
}
