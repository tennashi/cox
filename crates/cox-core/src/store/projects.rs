//! The projects kept: their folders, what the window showed of each
//! last, the branches and the pull requests they hold, and the tabs of
//! their stages.

use std::path::{Path, PathBuf};

use anyhow::bail;
use rusqlite::{OptionalExtension as _, params};

use super::{ChatId, ProjectId, Store, now};
use crate::folder::moved::Moved;
use crate::tabs::KeptTabs;

/// A pull request a project holds, as kept, with how it stood when last
/// read as `T`, once it was (see [`Store::pulls`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptPull<T> {
    /// `None` for one of Cox's own chats, in no project.
    pub project: Option<ProjectId>,
    /// The repository, as `owner/name`.
    pub repo: String,
    pub number: u64,
    /// The chat whose agent opened it, if it is kept.
    pub author: Option<ChatId>,
    /// When Cox first saw it, in milliseconds since the epoch.
    pub added: i64,
    pub status: Option<T>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptProject {
    pub id: ProjectId,
    /// The folder its chats work in.
    pub folder: PathBuf,
    pub name: String,
    /// Whether the human put it away, off the rail.
    pub archived: bool,
    /// What it is, in a sentence or two, if the human said.
    pub about: Option<String>,
}

/// The chat the window showed last of a project, and when the human chose
/// the project last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptShown {
    /// The project, or `None` for Cox's own.
    pub project: Option<ProjectId>,
    /// The chat of it shown last, once one was.
    pub chat: Option<ChatId>,
    /// When the human chose the project last, in milliseconds since the
    /// epoch.
    pub at: i64,
}

impl Store {
    /// The projects, in the order they were first opened.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn projects(&self) -> anyhow::Result<Vec<KeptProject>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, folder, name, archived, about FROM projects ORDER BY id")?;
        let projects = statement.query_map([], |row| {
            Ok(KeptProject {
                id: ProjectId(row.get(0)?),
                folder: PathBuf::from(row.get::<_, String>(1)?),
                name: row.get(2)?,
                archived: row.get(3)?,
                about: row.get(4)?,
            })
        })?;
        Ok(projects.collect::<Result<_, _>>()?)
    }

    /// The chat the window showed last of each project, and when the human
    /// chose each last, the project chosen last last.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn shown(&self) -> anyhow::Result<Vec<KeptShown>> {
        let mut statement = self
            .connection
            .prepare("SELECT project, chat, at FROM shown ORDER BY at, project")?;
        let rows = statement.query_map([], |row| {
            let project: i64 = row.get(0)?;
            Ok(KeptShown {
                project: (project != 0).then_some(ProjectId(project)),
                chat: row.get::<_, Option<i64>>(1)?.map(ChatId),
                at: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps that the human chose `project`, or Cox's own, now, showing
    /// `chat` of it, or, with none, keeping the chat of it shown before.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_shown(
        &self,
        project: Option<ProjectId>,
        chat: Option<ChatId>,
    ) -> anyhow::Result<()> {
        self.connection
            .prepare_cached(
                // Later than any chosen before, though the clock says the
                // same millisecond, or went back.
                "INSERT INTO shown (project, chat, at)
                 VALUES (?1, ?2, MAX(?3, COALESCE((SELECT MAX(at) + 1 FROM shown), 0)))
                 ON CONFLICT (project) DO UPDATE
                 SET chat = COALESCE(excluded.chat, chat), at = excluded.at",
            )?
            .execute(params![
                project.map_or(0, |project| project.0),
                chat.map(|chat| chat.0),
                now()
            ])?;
        Ok(())
    }

    /// The project of `folder`, kept as `name` first if it is not kept.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn project(&self, folder: &Path, name: &str) -> anyhow::Result<ProjectId> {
        // A folder whose name is not UTF-8 is kept as near as it can be.
        let folder = folder.to_string_lossy();
        let kept = self
            .connection
            .query_row(
                "SELECT id FROM projects WHERE folder = ?1",
                [&folder],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = kept {
            return Ok(ProjectId(id));
        }
        self.connection.execute(
            "INSERT INTO projects (folder, name) VALUES (?1, ?2)",
            params![folder, name],
        )?;
        Ok(ProjectId(self.connection.last_insert_rowid()))
    }

    /// Keeps that `project` works in `folder` from now on, named `name`,
    /// as when the human moved its folder there, with the tabs of the
    /// stage of the folder it worked in, each path in the folder moved
    /// with it.
    ///
    /// # Errors
    ///
    /// When another project works in `folder`, or the database cannot be
    /// written.
    pub fn move_project(
        &self,
        project: ProjectId,
        folder: &Path,
        name: &str,
    ) -> anyhow::Result<()> {
        let to = folder.to_string_lossy();
        let other: Option<i64> = self
            .connection
            .query_row(
                "SELECT id FROM projects WHERE folder = ?1 AND id != ?2",
                params![to, project.0],
                |row| row.get(0),
            )
            .optional()?;
        if other.is_some() {
            bail!("another project works in {}", folder.display());
        }
        let from: String = self.connection.query_row(
            "SELECT folder FROM projects WHERE id = ?1",
            [project.0],
            |row| row.get(0),
        )?;
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "UPDATE projects SET folder = ?2, name = ?3 WHERE id = ?1",
            params![project.0, to, name],
        )?;
        let tabs: Option<String> = transaction
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [&from],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(tabs) = tabs {
            let mut tabs: serde_json::Value = serde_json::from_str(&tabs)?;
            let moved = Moved {
                from: Path::new(&from),
                to: folder,
            };
            moved.json(&mut tabs);
            transaction.execute("DELETE FROM stages WHERE folder = ?1", [&from])?;
            transaction.execute(
                "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
                 ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
                params![to, serde_json::to_string(&tabs)?],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Keeps the tabs of the stage of `folder` naming where a folder in
    /// it moved, as `moved` says, as a directory of a project renamed.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn move_in_stage(&self, folder: &Path, moved: Moved<'_>) -> anyhow::Result<()> {
        let folder = folder.to_string_lossy();
        let tabs: Option<String> = self
            .connection
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [&folder],
                |row| row.get(0),
            )
            .optional()?;
        let Some(tabs) = tabs else {
            return Ok(());
        };
        let mut tabs: serde_json::Value = serde_json::from_str(&tabs)?;
        if moved.json(&mut tabs) {
            self.connection.execute(
                "UPDATE stages SET tabs = ?2 WHERE folder = ?1",
                params![folder, serde_json::to_string(&tabs)?],
            )?;
        }
        Ok(())
    }

    /// Keeps that the human put `project` away, off the rail, or brought it
    /// back.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn archive_project(&self, project: ProjectId, archived: bool) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE projects SET archived = ?2 WHERE id = ?1",
            params![project.0, archived],
        )?;
        Ok(())
    }

    /// Keeps `about` as what `project` is, or that it says nothing of what
    /// it is.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_about(&self, project: ProjectId, about: Option<&str>) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE projects SET about = ?2 WHERE id = ?1",
            params![project.0, about],
        )?;
        Ok(())
    }

    /// The branch the human chose to compare each directory of the project
    /// in `folder` with, by the directory's name, '' for the project's
    /// folder; none for a folder that is no project's.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn bases(&self, folder: &Path) -> anyhow::Result<Vec<(String, String)>> {
        let mut statement = self.connection.prepare(
            "SELECT directory, base FROM bases
             WHERE project = (SELECT id FROM projects WHERE folder = ?1)
             ORDER BY directory",
        )?;
        let bases = statement.query_map([folder.to_string_lossy()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        Ok(bases.collect::<Result<_, _>>()?)
    }

    /// Keeps the branch `base` as the one the human chose to compare the
    /// directory `directory` of `project` with, '' for the project's
    /// folder, or, with none, forgets the one they chose.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_base(
        &self,
        project: ProjectId,
        directory: &str,
        base: Option<&str>,
    ) -> anyhow::Result<()> {
        match base {
            Some(base) => self.connection.execute(
                "INSERT INTO bases (project, directory, base) VALUES (?1, ?2, ?3)
                 ON CONFLICT (project, directory) DO UPDATE SET base = excluded.base",
                params![project.0, directory, base],
            )?,
            None => self.connection.execute(
                "DELETE FROM bases WHERE project = ?1 AND directory = ?2",
                params![project.0, directory],
            )?,
        };
        Ok(())
    }

    /// The pull requests kept, of every project, the first seen first:
    /// those not merged or closed, and those that were since `since`, in
    /// milliseconds since the epoch, each with how it stood as `T` was
    /// written as JSON, if it was read.
    ///
    /// # Errors
    ///
    /// When the database cannot be read, or holds a status that is not a
    /// `T`.
    pub fn pulls<T: serde::de::DeserializeOwned>(
        &self,
        since: i64,
    ) -> anyhow::Result<Vec<KeptPull<T>>> {
        let mut statement = self.connection.prepare(
            "SELECT project, repo, number, author, added, status FROM pulls
             WHERE ended IS NULL OR ended >= ?1
             ORDER BY added, repo, number",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })?;
        let mut pulls = Vec::new();
        for row in rows {
            let (project, repo, number, author, added, status) = row?;
            pulls.push(KeptPull {
                project: project.map(ProjectId),
                repo,
                number: u64::try_from(number)?,
                author: author.map(ChatId),
                added,
                status: status
                    .map(|status| serde_json::from_str(&status))
                    .transpose()?,
            });
        }
        Ok(pulls)
    }

    /// Keeps the pull request `number` of `repo` as `project`'s, opened by
    /// the agent of `author`, first seen at `added`, unless it is kept
    /// already.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_pull(
        &self,
        project: Option<ProjectId>,
        repo: &str,
        number: u64,
        author: Option<ChatId>,
        added: i64,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "INSERT INTO pulls (project, repo, number, author, added) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (repo, number) DO NOTHING",
            params![
                project.map(|project| project.0),
                repo,
                i64::try_from(number)?,
                author.map(|author| author.0),
                added
            ],
        )?;
        Ok(())
    }

    /// Keeps the pull request `number` of `repo`, kept with no chat that
    /// opened it, as `project`'s, opened by the agent of `author`: one
    /// found on GitHub before the chat that opened it was seen to.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_pull_author(
        &self,
        project: Option<ProjectId>,
        repo: &str,
        number: u64,
        author: ChatId,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE pulls SET project = ?1, author = ?2
             WHERE repo = ?3 AND number = ?4 AND author IS NULL",
            params![
                project.map(|project| project.0),
                author.0,
                repo,
                i64::try_from(number)?
            ],
        )?;
        Ok(())
    }

    /// Keeps `status` as how the pull request `number` of `repo` stood when
    /// last read, as `T` is written as JSON, and `ended`, when it was
    /// merged or closed, once it was.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, or `status` cannot be written
    /// as JSON.
    pub fn keep_pull_status<T: serde::Serialize>(
        &self,
        repo: &str,
        number: u64,
        status: &T,
        ended: Option<i64>,
    ) -> anyhow::Result<()> {
        self.connection.execute(
            "UPDATE pulls SET status = ?3, ended = ?4 WHERE repo = ?1 AND number = ?2",
            params![
                repo,
                i64::try_from(number)?,
                serde_json::to_string(status)?,
                ended
            ],
        )?;
        Ok(())
    }

    /// Forgets `project`, its chats and what they showed, and the tabs
    /// of the stage of its folder, as when the human deletes it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written, leaving it as it was.
    pub fn delete_project(&self, project: ProjectId) -> anyhow::Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        let chats = "SELECT id FROM chats WHERE project = ?1";
        transaction.execute(
            &format!("DELETE FROM entries WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM turns WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM last_plans WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM steps WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM commands WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM outbox WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM away WHERE chat IN ({chats})"),
            [project.0],
        )?;
        transaction.execute(
            &format!("DELETE FROM guests WHERE chat IN ({chats})"),
            [project.0],
        )?;
        // A chat of another project, or of Cox's own, that one of these
        // opened forgets which did.
        transaction.execute(
            &format!(
                "UPDATE chats SET parent = NULL
                 WHERE parent IN ({chats}) AND (project IS NOT ?1)"
            ),
            [project.0],
        )?;
        transaction.execute(
            "UPDATE chats SET parent = NULL WHERE project = ?1",
            [project.0],
        )?;
        // Its pull requests go with it; one of another project that one
        // of its chats opened forgets which did.
        transaction.execute("DELETE FROM pulls WHERE project = ?1", [project.0])?;
        transaction.execute(
            &format!("UPDATE pulls SET author = NULL WHERE author IN ({chats})"),
            [project.0],
        )?;
        transaction.execute("DELETE FROM chats WHERE project = ?1", [project.0])?;
        transaction.execute(
            "DELETE FROM stages WHERE folder = (SELECT folder FROM projects WHERE id = ?1)",
            [project.0],
        )?;
        transaction.execute("DELETE FROM shown WHERE project = ?1", [project.0])?;
        transaction.execute("DELETE FROM bases WHERE project = ?1", [project.0])?;
        transaction.execute("DELETE FROM projects WHERE id = ?1", [project.0])?;
        transaction.commit()?;
        Ok(())
    }

    /// The tabs of the stage of `folder`, a project's, if it has one.
    /// The stages the worktrees of the project in `folder` had, each kept
    /// by the worktree's folder before the project's stage held their
    /// tabs, are taken into it first, and are gone from then on (see
    /// [`KeptTabs::absorb`]). A page of Cox's own is among the tabs once
    /// (see [`KeptTabs::without_repeats`]): a stage kept with one many
    /// times, as each worktree's stage brought its own along once, is
    /// kept with it once from then on.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written, or holds tabs this
    /// Cox cannot.
    pub fn stage(&self, folder: &Path) -> anyhow::Result<Option<KeptTabs>> {
        let own = self.stage_kept(folder)?;
        let mut within = folder
            .join(crate::tabs::WORKTREES)
            .to_string_lossy()
            .into_owned();
        within.push(std::path::MAIN_SEPARATOR);
        let mut rows = self.connection.prepare(
            "SELECT folder, tabs FROM stages
             WHERE substr(folder, 1, length(?1)) = ?1 ORDER BY folder",
        )?;
        // A row this Cox cannot read stays as it is.
        let of_worktrees: Vec<(String, KeptTabs)> = rows
            .query_map([&within], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?
            .into_iter()
            .filter(|(worktree, _)| crate::tabs::is_worktree_of(Path::new(worktree), folder))
            .filter_map(|(worktree, tabs)| Some((worktree, serde_json::from_str(&tabs).ok()?)))
            .collect();
        if of_worktrees.is_empty() {
            let Some(own) = own else {
                return Ok(None);
            };
            let had = own.tabs.len();
            let once = own.without_repeats();
            if once.tabs.len() != had {
                self.keep_stage(folder, &once)?;
            }
            return Ok(Some(once));
        }
        let mut all = own.unwrap_or_default();
        let transaction = self.connection.unchecked_transaction()?;
        for (worktree, tabs) in of_worktrees {
            all.absorb(tabs);
            transaction.execute("DELETE FROM stages WHERE folder = ?1", [worktree])?;
        }
        transaction.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![folder.to_string_lossy(), serde_json::to_string(&all)?],
        )?;
        transaction.commit()?;
        Ok(Some(all))
    }

    /// Takes into the stage of the project in `project` the tabs of the
    /// chats on the stages of `folders`, each kept by the folder a chat
    /// of the project works in apart from it, before the
    /// project's stage held them, and forgets those stages. A tab of no
    /// chat stays behind, as the page such a stage showed first, which
    /// the project's stage has of its own.
    ///
    /// # Errors
    ///
    /// When the database cannot be read or written.
    pub fn take_stages(&self, project: &Path, folders: &[PathBuf]) -> anyhow::Result<()> {
        let mut apart = Vec::new();
        for folder in folders {
            if let Some(tabs) = self.stage_kept(folder)? {
                apart.push((folder, tabs));
            }
        }
        if apart.is_empty() {
            return Ok(());
        }
        let mut all = self.stage(project)?.unwrap_or_default();
        let transaction = self.connection.unchecked_transaction()?;
        for (folder, tabs) in apart {
            all.absorb(tabs.of_chats());
            transaction.execute(
                "DELETE FROM stages WHERE folder = ?1",
                [folder.to_string_lossy()],
            )?;
        }
        transaction.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![project.to_string_lossy(), serde_json::to_string(&all)?],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The tabs kept as those of the stage of `folder`, if any are.
    pub(super) fn stage_kept(&self, folder: &Path) -> anyhow::Result<Option<KeptTabs>> {
        let tabs: Option<String> = self
            .connection
            .query_row(
                "SELECT tabs FROM stages WHERE folder = ?1",
                [folder.to_string_lossy()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(tabs.map(|tabs| serde_json::from_str(&tabs)).transpose()?)
    }

    /// Keeps `tabs` as those of the stage of `folder`.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub fn keep_stage(&self, folder: &Path, tabs: &KeptTabs) -> anyhow::Result<()> {
        self.connection.execute(
            "INSERT INTO stages (folder, tabs) VALUES (?1, ?2)
             ON CONFLICT (folder) DO UPDATE SET tabs = excluded.tabs",
            params![folder.to_string_lossy(), serde_json::to_string(tabs)?],
        )?;
        Ok(())
    }
}
