//! The tabs of the Mac's stages the human chose to have on the phone, in
//! the phone's list of a stage's tabs: one table, each tab chosen with
//! the port of the Mac's own address its page was at. What the relay
//! passes on, and what the tailnet is asked to hand to it, are the ports
//! of that table, and nothing else.
//!
//! The daemon alone chooses ([`Choosing`]): as the human turns a tab on
//! or off, and as a stage's tabs change, so that a tab closed, or gone to
//! another port, is chosen no more. The relay, the page and what follows
//! the tailnet only read ([`Chosen`]). The table is kept in memory, with
//! the page that serves the phone, so that a page turned off and on
//! again, and a coxd that starts, pass nothing on until the human
//! chooses again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cox_core::tabs::{KeptTab, KeptTabs, TabId};
use tokio::sync::watch;

use super::relay;

/// How long the phone waits for the tailnet to hand the relay the port of
/// a tab it turned on, before it is told of it anyway.
const WAITS: Duration = Duration::from_secs(8);

/// A tab, as the phone names it: by its stage's folder and the name the
/// stage gave it, which it gives no other tab after.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tab {
    pub stage: PathBuf,
    pub tab: TabId,
}

/// The tabs chosen, each with the port its page was at when it was.
type Table = BTreeMap<Tab, u16>;

/// Where a tab's page is on the Mac's own address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub port: u16,
    /// Its path there, with what follows it.
    pub path: String,
}

/// Why a tab is not chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unchosen {
    /// There is no such chat or project.
    NoStage,
    /// The stage has no such tab.
    NoTab,
    /// The tab is no page at the Mac's own address that the phone may
    /// be passed.
    NotLocal,
    /// No relay runs to pass it on.
    NoRelay,
}

/// The table's parts, for a page served on `page` whose relay listens on
/// `relay`: the daemon's, the readers', and that of what follows the
/// tailnet, which the phone waits for when coxd has the `tailnet` hand
/// the ports.
#[must_use]
pub fn chosen(page: u16, relay: u16, tailnet: bool) -> (Choosing, Chosen, Handing) {
    let (table, read) = watch::channel(Table::new());
    let (handing, handed) = watch::channel(BTreeSet::new());
    let chosen = Chosen {
        relay,
        never: [page, relay],
        table: read,
        handed,
        tailnet,
    };
    let choosing = Choosing {
        table,
        read: chosen.clone(),
    };
    (choosing, chosen, Handing(handing))
}

/// What chooses: the daemon's alone.
pub struct Choosing {
    table: watch::Sender<Table>,
    read: Chosen,
}

impl Choosing {
    /// What reads the table this writes.
    #[must_use]
    pub fn read(&self) -> &Chosen {
        &self.read
    }

    /// Chooses `tab`, as `tabs`, its stage's, have it now, and answers
    /// the port its page is at. Twice is once.
    ///
    /// # Errors
    ///
    /// When the stage has no such tab, or it is no page that may be
    /// passed on.
    pub fn turn_on<Of>(&self, tab: Tab, tabs: &KeptTabs<Of>) -> Result<u16, Unchosen> {
        let place = tabs.place(tab.tab).ok_or(Unchosen::NoTab)?;
        let local = (self.read.local(&tabs.tabs[place])).ok_or(Unchosen::NotLocal)?;
        self.table
            .send_if_modified(|table| table.insert(tab, local.port) != Some(local.port));
        Ok(local.port)
    }

    /// Chooses `tab` no more, and answers whether it was chosen: one that
    /// was not, or is there no more, is no error.
    pub(crate) fn turn_off(&self, tab: &Tab) -> bool {
        self.table
            .send_if_modified(|table| table.remove(tab).is_some())
    }

    /// Lets go of each tab chosen of the stage of `stage` that `tabs`,
    /// the stage's now, have no more, or have at another port, or as no
    /// page that may be passed on. Answers whether it let any go.
    pub(crate) fn follow<Of>(&self, stage: &Path, tabs: &KeptTabs<Of>) -> bool {
        self.table.send_if_modified(|table| {
            let before = table.len();
            table.retain(|tab, port| {
                tab.stage != stage
                    || tabs
                        .place(tab.tab)
                        .and_then(|place| self.read.local(&tabs.tabs[place]))
                        .is_some_and(|local| local.port == *port)
            });
            table.len() != before
        })
    }
}

/// What reads the tabs chosen: the relay's, the page's, and that of what
/// follows the tailnet.
#[derive(Clone)]
pub struct Chosen {
    /// The port the relay listens on.
    relay: u16,
    /// The ports never passed on: the page's, and the relay's own.
    never: [u16; 2],
    table: watch::Receiver<Table>,
    /// The ports the tailnet hands to the relay now.
    handed: watch::Receiver<BTreeSet<u16>>,
    /// Whether coxd has the tailnet hand the ports, so that the phone
    /// waits for it to.
    tailnet: bool,
}

impl Chosen {
    /// The port the relay listens on.
    #[must_use]
    pub fn relay(&self) -> u16 {
        self.relay
    }

    /// The one rule of which tabs can be chosen: where the page of `tab`
    /// is, for a page served over plain HTTP on the Mac's own address
    /// (see [`relay::on_the_mac`]), at a port the relay may pass on.
    #[must_use]
    pub fn local(&self, tab: &KeptTab) -> Option<Local> {
        let KeptTab::Page { url, .. } = tab else {
            return None;
        };
        let (port, path) = relay::on_the_mac(url)?;
        (!self.never.contains(&port) && port != 443).then_some(Local { port, path })
    }

    /// Whether `tab` is chosen.
    #[must_use]
    pub fn on(&self, tab: &Tab) -> bool {
        self.table.borrow().contains_key(tab)
    }

    /// Whether the relay passes on to `port`: while a tab chosen is at
    /// it.
    #[must_use]
    pub fn passes(&self, port: u16) -> bool {
        self.table.borrow().values().any(|at| *at == port)
    }

    /// Every port the relay passes on to.
    #[must_use]
    pub fn ports(&self) -> BTreeSet<u16> {
        self.table.borrow().values().copied().collect()
    }

    /// Until the tabs chosen change, or forever once nothing chooses any
    /// more.
    pub async fn changed(&mut self) {
        if self.table.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    /// Until the relay passes on to `port` no more, as nothing chosen is
    /// at it, or nothing chooses any more: what it still passes on there
    /// ends then, as a WebSocket.
    pub async fn until_closed(&self, port: u16) {
        let mut table = self.table.clone();
        let _ = table
            .wait_for(|table| table.values().all(|at| *at != port))
            .await;
    }

    /// Until the tailnet hands `port` to the relay, or for a while, if
    /// it does not: at once where the tailnet is the human's to set up.
    pub async fn until_handed(&self, port: u16) {
        if !self.tailnet {
            return;
        }
        let mut handed = self.handed.clone();
        let _ = tokio::time::timeout(WAITS, handed.wait_for(|handed| handed.contains(&port))).await;
    }
}

/// Where what follows the tailnet says which ports it hands to the relay.
pub struct Handing(watch::Sender<BTreeSet<u16>>);

impl Handing {
    /// The tailnet hands `ports` to the relay now.
    pub fn say(&self, ports: BTreeSet<u16>) {
        self.0.send_if_modified(|handed| {
            let changed = *handed != ports;
            *handed = ports;
            changed
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A stage's tabs, each a page at one of `urls`, named 1 and up.
    pub(crate) fn pages(urls: &[&str]) -> KeptTabs {
        let tabs: Vec<_> = urls
            .iter()
            .map(|url| serde_json::json!({ "page": { "url": url, "title": "" } }))
            .collect();
        let ids: Vec<u64> = (1..).take(urls.len()).collect();
        serde_json::from_value(serde_json::json!({ "tabs": tabs, "shown": 0, "ids": ids })).unwrap()
    }

    /// The tab named `tab` of the stage of `/app`.
    pub(crate) fn tab(tab: u64) -> Tab {
        Tab {
            stage: PathBuf::from("/app"),
            tab: serde_json::from_value(serde_json::json!(tab)).unwrap(),
        }
    }

    #[test]
    fn chooses_only_a_page_of_the_macs_own_address_that_may_be_passed_on() {
        let (choosing, chosen, _handing) = chosen(7421, 7422, false);
        let tabs = pages(&[
            "http://localhost:5173/shop?item=2",
            "https://example.com/",
            "http://127.0.0.1:7421/",
            "http://localhost:7422/",
            "http://localhost:443/",
            "file:///work/index.html",
        ]);

        assert_eq!(choosing.turn_on(tab(1), &tabs), Ok(5173));
        assert_eq!(choosing.turn_on(tab(1), &tabs), Ok(5173), "twice is once");
        for other in 2..=6 {
            assert_eq!(
                choosing.turn_on(tab(other), &tabs),
                Err(Unchosen::NotLocal),
                "{other}"
            );
        }
        assert_eq!(choosing.turn_on(tab(9), &tabs), Err(Unchosen::NoTab));
        assert_eq!(
            chosen.local(&tabs.tabs[0]),
            Some(Local {
                port: 5173,
                path: "/shop?item=2".to_owned()
            })
        );
        assert!(chosen.on(&tab(1)) && !chosen.on(&tab(2)));
        assert_eq!(chosen.ports(), BTreeSet::from([5173]));
        assert!(chosen.passes(5173) && !chosen.passes(7421) && !chosen.passes(3000));

        assert!(choosing.turn_off(&tab(1)));
        assert!(!choosing.turn_off(&tab(1)), "twice is once");
        assert!(!choosing.turn_off(&tab(9)), "a tab that is gone");
        assert_eq!(chosen.ports(), BTreeSet::new());
    }

    #[test]
    fn passes_a_port_on_while_any_tab_chosen_is_at_it() {
        let (choosing, chosen, _handing) = chosen(7421, 7422, false);
        let tabs = pages(&["http://localhost:7420/a/", "http://127.0.0.1:7420/b/"]);
        choosing.turn_on(tab(1), &tabs).unwrap();
        choosing.turn_on(tab(2), &tabs).unwrap();

        choosing.turn_off(&tab(1));
        assert!(chosen.passes(7420), "the other is on");
        assert!(!chosen.on(&tab(1)) && chosen.on(&tab(2)));
        choosing.turn_off(&tab(2));
        assert!(!chosen.passes(7420));
    }

    #[test]
    fn lets_go_of_a_tab_that_closed_or_left_its_port() {
        let (choosing, chosen, _handing) = chosen(7421, 7422, false);
        let stage = Path::new("/app");
        let tabs = pages(&[
            "http://localhost:5173/",
            "http://localhost:3000/",
            "http://localhost:8080/",
            "http://localhost:9000/",
        ]);
        for chosen in 1..=4 {
            choosing.turn_on(tab(chosen), &tabs).unwrap();
        }
        let other = Tab {
            stage: PathBuf::from("/other"),
            ..tab(1)
        };
        choosing.turn_on(other.clone(), &tabs).unwrap();

        assert!(!choosing.follow(stage, &tabs), "nothing changed");
        let mut now = pages(&[
            "http://localhost:5173/cart",
            "http://localhost:3001/",
            "https://accounts.example.com/",
        ]);
        now.given = tabs.ids.last().copied();
        assert!(choosing.follow(stage, &now));
        assert!(chosen.on(&tab(1)), "one that went on within its port stays");
        assert!(!chosen.on(&tab(2)), "one gone to another port is let go");
        assert!(!chosen.on(&tab(3)), "one gone out to the web is let go");
        assert!(!chosen.on(&tab(4)), "one closed is let go");
        assert!(chosen.on(&other), "another stage's stays");
        assert_eq!(chosen.ports(), BTreeSet::from([5173]));

        assert!(!choosing.follow(stage, &tabs));
        assert!(!chosen.on(&tab(2)), "back at its port, it stays off");
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_the_tailnet_only_where_coxd_asks_it() {
        let (_choosing, left, _handing) = chosen(7421, 7422, false);
        left.until_handed(5173).await;

        let (_choosing, asked, handing) = chosen(7421, 7422, true);
        let since = tokio::time::Instant::now();
        asked.until_handed(5173).await;
        assert_eq!(since.elapsed(), WAITS, "told anyway after a while");
        handing.say(BTreeSet::from([5173]));
        let since = tokio::time::Instant::now();
        asked.until_handed(5173).await;
        assert_eq!(since.elapsed(), Duration::ZERO);
    }

    #[tokio::test]
    async fn ends_what_is_passed_on_once_no_tab_chosen_is_at_its_port() {
        let (choosing, chosen, _handing) = chosen(7421, 7422, false);
        let tabs = pages(&["http://localhost:5173/"]);
        choosing.turn_on(tab(1), &tabs).unwrap();
        let mut closed = std::pin::pin!(chosen.until_closed(5173));
        assert!(futures_now(&mut closed).is_none(), "passed on while on");
        choosing.turn_off(&tab(1));
        closed.await;

        chosen.until_closed(3000).await;
        drop(choosing);
        chosen.until_closed(5173).await;
    }

    /// What `future` answers if it does at once.
    fn futures_now<F: Future>(future: &mut std::pin::Pin<&mut F>) -> Option<F::Output> {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match future.as_mut().poll(&mut context) {
            std::task::Poll::Ready(told) => Some(told),
            std::task::Poll::Pending => None,
        }
    }
}
