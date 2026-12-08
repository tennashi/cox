//! What is looked at on the stage from away from the window, as from
//! the human's phone, which coxd asks the window for (see
//! `FromDaemon::Look`): a look names a tab, and is answered what the tab
//! shows, or why nothing of it is shown. The window opens nothing for a
//! look, and shows the human nothing of it.

use cox_core::tabs::TabId;
use coxd::daemon::wire::{Looked, Unlooked};
use gpui::Context;

use crate::stage::Stage;
use crate::stage::tab::TabContent;

impl Stage {
    /// Answers `answer` what the tab named `tab` shows, for a look from
    /// away from the window, as the human's phone's: that the stage has
    /// no such tab, or that the tab is of a kind that tells nothing of
    /// itself as it goes.
    pub fn look(
        &mut self,
        tab: TabId,
        answer: tokio::sync::oneshot::Sender<Result<Looked, Unlooked>>,
        _cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|one| one.id == tab) else {
            let _ = answer.send(Err(Unlooked::NoTab));
            return;
        };
        match &tab.content {
            TabContent::Page { .. }
            | TabContent::Document(_)
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Terminal(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_)
            | TabContent::Android(_)
            | TabContent::Devices(_)
            | TabContent::MacWindow(_)
            | TabContent::Windows(_) => {
                let _ = answer.send(Err(Unlooked::NotLive));
            }
        }
    }
}
