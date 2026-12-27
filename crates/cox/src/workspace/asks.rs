//! What the window asks the daemon and waits to hear of: that it
//! settled, and the maps the stages' pages ask for.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Instant;

use gpui::{Context, Task};
use tokio::sync::oneshot;

use super::Workspace;
use coxd::daemon::Link;
use coxd::daemon::wire::ToDaemon;

/// What waits for the daemon's answers, by the numbers it was asked with.
pub(super) struct Asks {
    /// Where the asking goes.
    link: Link,
    /// What waits for the daemon to settle, by the number it was asked
    /// with.
    syncs: HashMap<u64, oneshot::Sender<()>>,
    last_sync: u64,
    /// Where the maps the stages' pages asked the daemon for go, by the
    /// number each was asked with (see [`crate::stage::plugins::map::told`]).
    /// When each was asked, for those no page waits for any longer, as of
    /// a coxd that went without answering, to be let go.
    maps: HashMap<u64, (Instant, mpsc::Sender<String>)>,
    last_map: u64,
    /// What asks the daemon for the maps the stages' pages ask for.
    _asking_maps: Task<()>,
}

impl Asks {
    /// Nothing asked yet, of the daemon `link` reaches: the maps the
    /// stages' pages ask for from now on are asked of it (see
    /// [`crate::stage::plugins::map::told`]).
    pub(super) fn new(link: Link, cx: &mut Context<Workspace>) -> Self {
        let mut maps = crate::stage::plugins::map::listen();
        let asking_maps = cx.spawn(async move |this, cx| {
            while let Some(ask) = maps.recv().await {
                if this
                    .update(cx, |workspace, _| workspace.asks.ask_map(ask))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            link,
            syncs: HashMap::new(),
            last_sync: 0,
            maps: HashMap::new(),
            last_map: 0,
            _asking_maps: asking_maps,
        }
    }

    /// Answers once the daemon has done all it was asked before, and the
    /// window has heard all it said of it.
    pub(super) fn sync(&mut self) -> oneshot::Receiver<()> {
        self.last_sync += 1;
        let (settled, heard) = oneshot::channel();
        self.syncs.insert(self.last_sync, settled);
        self.link.send(ToDaemon::Sync { id: self.last_sync });
        heard
    }

    /// Tells what waited for the daemon to settle, asked with `id`, that
    /// it did.
    pub(super) fn settled(&mut self, id: u64) {
        if let Some(settled) = self.syncs.remove(&id) {
            let _ = settled.send(());
        }
    }

    /// Asks the daemon for the map a page asks for, for its answer to go
    /// where the page waits for it.
    fn ask_map(&mut self, ask: crate::stage::plugins::map::Ask) {
        self.maps
            .retain(|_, (asked, _)| asked.elapsed() < crate::stage::plugins::map::PATIENCE);
        self.last_map += 1;
        self.maps
            .insert(self.last_map, (Instant::now(), ask.answer));
        self.link.send(ToDaemon::Map {
            id: self.last_map,
            folder: ask.folder,
            name: ask.name,
            again: ask.again,
            part: ask.part,
        });
    }

    /// Gives the page that asked for a map with `id` what the daemon
    /// `told` of it.
    pub(super) fn map_told(&mut self, id: u64, told: String) {
        if let Some((_, answer)) = self.maps.remove(&id) {
            let _ = answer.send(told);
        }
    }
}
