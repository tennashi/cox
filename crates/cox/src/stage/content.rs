//! What the stage asks of what a tab shows, whichever kind it is
//! ([`Shows`]), or of a file, as Markdown or as it is written
//! ([`ShowsFile`]), and what the kinds draw alike: the heading they open
//! with ([`heading`]), and what the agent does over them ([`pointer`]).
//! Each kind stands on this, and knows neither the tabs nor the stage.

pub mod heading;
pub(super) mod pointer;

use std::path::{Path, PathBuf};

use cox_core::tabs::{KeptTab, Lines, OnBranch};
use gpui::{Context, EventEmitter, Focusable, Render};

use crate::ui::LinkClicked;

/// What a tab shows, whichever kind it is.
pub trait Shows: Render + Focusable + 'static {
    /// The name the tab goes by.
    fn title(&self) -> String;

    /// The tab as it is kept, for a closed chat's stage to open again.
    fn kept(&self) -> KeptTab;
}

/// What a tab showing a file shows, as Markdown or as it is written: the
/// stage shows a file the same way whichever it is, on the tab showing it
/// already or a new one, and opens the links clicked in it.
pub(in crate::stage) trait ShowsFile: Shows + EventEmitter<LinkClicked> {
    /// A tab showing the file at `path`, an absolute path, which says
    /// `text`, at `lines` if it shows lines, for a chat working in `cwd`.
    fn open(
        cwd: &Path,
        path: PathBuf,
        text: &str,
        lines: Option<Lines>,
        cx: &mut Context<Self>,
    ) -> Self;

    /// The file, as an absolute path.
    fn path(&self) -> &Path;

    /// The branch no checkout has the file is of, read from Git, if it is
    /// of one: then it is not the file on disk at its path.
    fn branch(&self) -> Option<&OnBranch> {
        None
    }

    /// Shows `text`, which the file says now, at `lines` if it shows lines.
    fn show(&mut self, text: &str, lines: Option<Lines>, cx: &mut Context<Self>);
}
