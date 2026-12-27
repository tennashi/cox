//! The tabs of the Mac's stages that the human has passed on to their
//! phone: a page served on the Mac's own address, as a web app being made
//! is, or one Cox hosts (see [`crate::host::hosting`]), which the stage shows
//! the phone as a picture alone until the human turns its tab on, in the
//! phone's list of the stage's tabs, to touch it there. The human's
//! paired phone alone reaches it, through the relay.
//!
//! The human alone turns a tab on. It stays on until they turn it off,
//! or the stage has it no more, or at another port, as when it closes
//! with a chat marked done: every change of a stage's tabs is kept in one
//! place, [`Daemon::keep_stage`], which lets go there. What is chosen is
//! kept in memory alone, with the phone's page (see
//! [`super::chosen`]).

use std::path::Path;

use cox_core::tabs::{KeptTabs, TabId};

use super::super::wire::FromDaemon;
use super::super::{Daemon, WhoseFolder};
use super::chosen::{Tab, Unchosen};

impl Daemon {
    /// Has the page of the tab `tab`, of the stage `of` names, passed on
    /// to the phone, `on`, or no more, as the human turned it there, and
    /// answers the port it is passed on at, once on. The tab is looked up
    /// and chosen in one step of the daemon's loop, so that no word of
    /// the window comes in between. Twice is once, and what was not
    /// chosen, or is there no more, is turned off without a word.
    ///
    /// # Errors
    ///
    /// When there is no such chat or project; or, to turn it on, no
    /// relay runs, the stage has no such tab, or it is no page served on
    /// the Mac's own address.
    pub(in crate::daemon) fn serve_tab(
        &self,
        of: WhoseFolder,
        tab: TabId,
        on: bool,
    ) -> Result<Option<u16>, Unchosen> {
        let stage = self.stage_of(of).ok_or(Unchosen::NoStage)?;
        let choosing = self.choosing();
        let tab = Tab { stage, tab };
        if !on {
            if choosing.is_some_and(|choosing| choosing.turn_off(&tab)) {
                tracing::info!(
                    stage = %tab.stage.display(),
                    tab = %tab.tab,
                    "a tab is passed on to the phone no more"
                );
                self.tell_phones(&FromDaemon::Staged {});
            }
            return Ok(None);
        }
        let choosing = choosing.ok_or(Unchosen::NoRelay)?;
        let tabs = self
            .kept_stage(&tab.stage)
            .inspect_err(|error| tracing::error!("the stage's tabs cannot be read: {error:#}"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let was = choosing.read().on(&tab);
        let port = choosing.turn_on(tab.clone(), &tabs)?;
        if !was {
            tracing::info!(
                stage = %tab.stage.display(),
                tab = %tab.tab,
                port,
                "a tab is passed on to the phone"
            );
            self.tell_phones(&FromDaemon::Staged {});
        }
        Ok(Some(port))
    }

    /// Keeps `tabs` as those of the stage of `folder`, lets go of what
    /// was passed on to the phone of the tabs it has no more, or at
    /// another port, and tells the phones that a stage changed. Nothing
    /// else keeps a stage's tabs, so that every way a tab goes, closed in
    /// the window, with a chat marked done, or with no window there, lets
    /// go alike.
    pub(in crate::daemon) fn keep_stage(&self, folder: &Path, tabs: &KeptTabs) {
        if let Err(error) = self.store.keep_stage(folder, tabs) {
            tracing::error!("the stage's tabs are not kept: {error:#}");
        }
        if self
            .choosing()
            .is_some_and(|choosing| choosing.follow(folder, tabs))
        {
            tracing::info!(
                stage = %folder.display(),
                "tabs the stage has no more are passed on to the phone no more"
            );
        }
        self.tell_phones(&FromDaemon::Staged {});
    }
}
