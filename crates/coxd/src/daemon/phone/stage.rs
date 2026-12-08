//! The stage of a folder, as a phone's page is told it: the tabs the
//! Mac's stage has there, and what coxd reads of one itself.
//!
//! The page lists the tabs on `/stage?kept=<number>`, of the stage where
//! that chat works, or `/stage?project=<number>`, of the project's own
//! folder: as coxd keeps them (see [`cox_core::tabs`]), in the window's
//! order, each by the name the window gave it, with what kind of tab it
//! is, what it goes by, the chat it is of, and how the phone sees it (see
//! [`KeptTab::seeing`]), which the page chooses what draws it by. What
//! coxd reads itself, as a file, what changed, a diagram or the map, the
//! page reads whether a window runs or not; what only the window has, as
//! a page's picture or a terminal's text, it lists, and says whether a
//! window runs.
//!
//! The page reads a tab on `/stage/read?…&tab=<name>`. It names the tab,
//! never a file or an address: coxd finds the tab among those kept and
//! reads what the tab itself is kept by, so that a paired phone reads
//! what the stage shows and nothing else of the Mac.
//!
//! What only the window has, the page looks at on
//! `/stage/look?…&tab=<name>&after=<seq>`, which coxd asks the window
//! for and holds until the tab shows something else than the page saw
//! at `seq`, or for a while (see [`Page::stage_look`]): the page asks
//! again as each answer comes, so that it shows the tab as it goes, with
//! one request at a time. A terminal is told so as text, and a page, a
//! Mac window and an Android device as a picture, no wider than the
//! page says it draws it, `&width=<pixels>`.

use std::collections::BTreeSet;
use std::path::Path;

use base64::Engine as _;
use cox_core::tabs::{KeptTab, Lines, OnBranch, Seeing, TabId};
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Request, Response, StatusCode};
use sha2::{Digest as _, Sha256};

use super::{
    Body, MOST_LINES, Page, Refused, Staged, TEXT, answer, drawn, relay, text_asked, told_changes,
};
use crate::daemon::wire::{Looked, Unlooked, View};
use crate::daemon::{Glance, Internal};
use crate::repositories::{MOST_OF_A_FILE, read_on_branch};

/// The most of a file's text the phone is told, in bytes, whatever its
/// lines: a file of one long line is cut too.
const MOST_TEXT: usize = 512 * 1024;

/// How many lines before those a file was shown at the phone is told,
/// of a file too long to tell whole.
const LEAD: usize = 200;

/// The widest picture of a tab the window is asked for, in pixels,
/// however wide the phone says it draws it: a phone's screen is no wider,
/// and a wider picture costs the window and the tailnet more for each.
const WIDEST: u32 = 1280;

/// How wide a picture is asked for a page that does not say how wide it
/// draws it: a phone's screen of 390 points at 2 pixels a point.
const WIDTH_UNSAID: u32 = 780;

/// The narrowest picture asked for, whatever the page says.
const NARROWEST: u32 = 160;

/// The header of a picture's answer that says the tab's `seq`, which
/// the page names in its next look.
pub(super) const SEQ: HeaderName = HeaderName::from_static("cox-seq");

impl Page {
    /// The tabs of the stage `request` names, `?kept=<number>` or
    /// `?project=<number>`, as JSON (see [`told`]). Told once the tailnet
    /// hands the ports of its pages of the Mac's own address to the
    /// relay, or after a while, if it does not, as `/pages` is.
    pub(super) async fn stage(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let staged = match self.asked_stage(request).await {
            Ok(staged) => staged,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let passed = self.passed(&staged).await;
        answer(StatusCode::OK, "application/json", told(&staged, &passed))
    }

    /// What the tab `request` names shows, `?kept=<number>` or
    /// `?project=<number>`, and `&tab=<name>`, as coxd reads it itself
    /// (see [`read`]), or 404 for a tab the stage has no more.
    pub(super) async fn stage_read(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(tab) = text_asked(request, "tab").and_then(|tab| tab.parse::<TabId>().ok()) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No tab");
        };
        let mut staged = match self.asked_stage(request).await {
            Ok(staged) => staged,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let Some(place) = staged.tabs.place(tab) else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such tab");
        };
        let tab = staged.tabs.tabs.swap_remove(place);
        read(tab, staged.folder).await
    }

    /// What the tab `request` names shows in the window now,
    /// `?kept=<number>` or `?project=<number>`, `&tab=<name>`, and
    /// `&after=<seq>`, the `seq` the page was last told, if any, and
    /// `&width=<pixels>`, how wide the page draws a picture, of which
    /// coxd asks at most [`WIDEST`]: held until the tab shows something
    /// else, and answered
    ///
    /// - 200, with `{"seq": …, "lines": […]}`, a terminal's last lines,
    ///   or with a picture of the tab as `image/jpeg`, its `seq` in the
    ///   header `Cox-Seq`;
    /// - 204, when the tab shows the same for as long as coxd waits;
    /// - 404, for a tab the stage has no more;
    /// - 409, with `{"why": …}`, when nothing shows it: no `"window"`
    ///   runs, or the one that ran went meanwhile; the window has not
    ///   made the `"stage"` since it started; or the tab is of a `"kind"`
    ///   the window tells nothing of as it goes.
    ///
    /// A page that asks no more, as it closes the connection, lets the
    /// look go.
    pub(super) async fn stage_look(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(tab) = text_asked(request, "tab").and_then(|tab| tab.parse::<TabId>().ok()) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No tab");
        };
        let after = text_asked(request, "after")
            .and_then(|after| after.parse::<u64>().ok())
            .unwrap_or(0);
        let width = text_asked(request, "width")
            .and_then(|width| width.parse::<u32>().ok())
            .map_or(WIDTH_UNSAID, |width| width.clamp(NARROWEST, WIDEST));
        let of = match self.whose(request).await {
            Ok(of) => of,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let (asked, glance) = tokio::sync::oneshot::channel();
        let look = Internal::Look {
            of,
            tab,
            after,
            width,
            answer: asked,
        };
        if self.internal.send(look).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let unseen = |why: &str| {
            answer(
                StatusCode::CONFLICT,
                "application/json",
                serde_json::json!({ "why": why }).to_string(),
            )
        };
        match glance.await {
            Ok(Some(Glance::Seen(Looked {
                seq,
                view: View::Text { lines },
            }))) => answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "seq": seq, "lines": lines }).to_string(),
            ),
            Ok(Some(Glance::Seen(Looked {
                seq,
                view: View::Picture { jpeg, .. },
            }))) => match base64::engine::general_purpose::STANDARD.decode(jpeg) {
                Ok(jpeg) => {
                    let mut pictured = answer(StatusCode::OK, "image/jpeg", jpeg);
                    pictured.headers_mut().insert(SEQ, HeaderValue::from(seq));
                    pictured
                }
                Err(_) => answer(StatusCode::BAD_GATEWAY, TEXT, "The window told no picture"),
            },
            Ok(Some(Glance::Same)) => answer(StatusCode::NO_CONTENT, TEXT, ""),
            Ok(Some(Glance::Refused(Unlooked::NoTab))) => {
                answer(StatusCode::NOT_FOUND, TEXT, "No such tab")
            }
            Ok(Some(Glance::Refused(Unlooked::NoStage))) => unseen("stage"),
            Ok(Some(Glance::Refused(Unlooked::NotLive))) => unseen("kind"),
            Ok(Some(Glance::NoWindow)) => unseen("window"),
            Ok(None) => answer(StatusCode::NOT_FOUND, TEXT, "No such chat or project"),
            Err(_) => answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping"),
        }
    }

    /// The stage `request` asks about, or the answer to one that names no
    /// chat or project there is.
    async fn asked_stage(&self, request: &Request<Incoming>) -> Result<Staged, Refused> {
        let of = self.whose(request).await?;
        self.staged(of).await
    }

    /// The ports of the Mac's own address the relay passes on to the
    /// phone, of those the pages of `staged` are served on, once the
    /// tailnet hands them to it.
    async fn passed(&self, staged: &Staged) -> BTreeSet<u16> {
        let Some(relayed) = &self.relayed else {
            return BTreeSet::new();
        };
        let mut ports: BTreeSet<u16> = staged
            .tabs
            .tabs
            .iter()
            .filter_map(|tab| Some(on_the_mac(tab)?.0))
            .collect();
        relayed
            .ports
            .want(relay::Wanting::Stage(staged.folder.clone()), ports.clone());
        ports.retain(|port| relayed.ports.passes(*port));
        relayed.ports.until_served(&ports).await;
        ports
    }
}

/// The port of the Mac's own address the page `tab` shows is served on,
/// and its path there, for a tab of such a page.
fn on_the_mac(tab: &KeptTab) -> Option<(u16, String)> {
    match tab {
        KeptTab::Page { url, .. } => relay::on_the_mac(url),
        _ => None,
    }
}

/// What kind of tab `tab` is, as it is kept, and what it goes by, as the
/// window's tab names it: a file under `folder` by its path from there.
fn named(tab: &KeptTab, folder: &Path) -> (&'static str, String) {
    let file = |path: &Path| {
        path.strip_prefix(folder)
            .unwrap_or(path)
            .display()
            .to_string()
    };
    match tab {
        KeptTab::Page { url, title } => {
            ("page", if title.is_empty() { url } else { title }.clone())
        }
        KeptTab::Markdown { path } => ("markdown", file(path)),
        KeptTab::Terminal { title } => (
            "terminal",
            if title.trim().is_empty() {
                "Terminal".to_owned()
            } else {
                title.clone()
            },
        ),
        KeptTab::File { path, branch, .. } => (
            "file",
            match branch {
                Some(on) => format!(
                    "{} · {}",
                    path.strip_prefix(&on.repository).unwrap_or(path).display(),
                    on.branch
                ),
                None => file(path),
            },
        ),
        KeptTab::Files { .. } => ("files", "Files".to_owned()),
        KeptTab::Changes { .. } => ("changes", "Changes".to_owned()),
        KeptTab::Flow { .. } => ("flow", "Flow".to_owned()),
        KeptTab::Android { device } => ("android", device.clone()),
        KeptTab::AndroidDevices => ("android_devices", "Android devices".to_owned()),
        KeptTab::MacWindow { app, title } => (
            "mac_window",
            if title.is_empty() {
                app.clone()
            } else {
                format!("{app} · {title}")
            },
        ),
        KeptTab::MacWindows => ("mac_windows", "Mac windows".to_owned()),
        KeptTab::Diagram { .. } => ("diagram", "Diagram".to_owned()),
    }
}

/// The stage `staged`, as the page is told it: whether a `window` runs;
/// the tab it shows, `shown`, by its name, while one does; and its
/// `tabs`, in the window's order, each its name, `id`, its `kind` and its
/// `label` (see [`named`]), the chat it is `of`, by the number the chat
/// is kept by, how it is `seen` (see [`Seeing::name`]), and, for a page
/// of the Mac's own address served on one of the ports `passed`, where
/// it `opens` on the phone, its port and path, as `/pages` tells it. With
/// a `tag` of what it says, for a page to tell whether it changed.
fn told(staged: &Staged, passed: &BTreeSet<u16>) -> String {
    let tabs = &staged.tabs;
    let rows: Vec<_> = tabs
        .tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| {
            let (kind, label) = named(tab, &staged.folder);
            let mut row = serde_json::json!({
                "id": tabs.id(index),
                "kind": kind,
                "label": label,
                "of": tabs.owner(index),
                "seen": tab.seeing().name(),
            });
            if let Some((port, path)) = on_the_mac(tab).filter(|(port, _)| passed.contains(port)) {
                row["opens"] = serde_json::json!({ "port": port, "path": path });
            }
            row
        })
        .collect();
    let shown = (staged.window && !tabs.tabs.is_empty())
        .then(|| tabs.id(tabs.shown.min(tabs.tabs.len() - 1)));
    let mut told = serde_json::json!({ "window": staged.window, "shown": shown, "tabs": rows });
    let sum = format!("{:x}", Sha256::digest(told.to_string()));
    told["tag"] = sum[..16].into();
    told.to_string()
}

/// What `tab`, of the stage of `folder`, shows, as coxd reads it itself,
/// as JSON that says how it is `seen` first:
///
/// - a Markdown file or a file's lines: its `text`, from the line `from`,
///   with the `lines` it was shown at, and whether it is `cut` (see
///   [`within`]), or an `error`, why it cannot be shown;
/// - what changed: as `/changes` tells it (see [`told_changes`]), or an
///   `error`;
/// - the map: where it is open, `at`, as the Map page's address has it
///   after `#`;
/// - what only the window has, or coxd does not read yet: nothing more.
///
/// But a diagram, which is told as the SVG itself, as `/diagram` draws
/// it.
async fn read(tab: KeptTab, folder: std::path::PathBuf) -> Response<Body> {
    let (_, label) = named(&tab, &folder);
    let seeing = tab.seeing();
    let seen = seeing.name();
    let told = match seeing {
        Seeing::Diagram { source } => return drawn(source.to_owned()).await,
        Seeing::Markdown { path } => text_told(path.to_owned(), None, None).await,
        Seeing::Read {
            path,
            lines,
            branch,
        } => text_told(path.to_owned(), lines, branch.cloned()).await,
        Seeing::Diff { folder } => {
            let folder = folder.to_owned();
            tokio::task::spawn_blocking(move || match cox_git::changes::read(&folder) {
                Ok(diff) => told_changes(&diff),
                Err(error) => serde_json::json!({ "error": error }),
            })
            .await
        }
        Seeing::Map { at } => Ok(serde_json::json!({ "at": at })),
        Seeing::Activity | Seeing::Picture | Seeing::Text | Seeing::Later => {
            Ok(serde_json::json!({}))
        }
    };
    match told {
        Ok(mut told) => {
            told["seen"] = seen.into();
            told["label"] = label.into();
            answer(StatusCode::OK, "application/json", told.to_string())
        }
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// What the file at `path` says, on disk or of the branch `branch`, as
/// the page is told it: the part of it [`within`] gives for `lines`, or
/// why it cannot be shown.
async fn text_told(
    path: std::path::PathBuf,
    lines: Option<Lines>,
    branch: Option<OnBranch>,
) -> Result<serde_json::Value, tokio::task::JoinError> {
    tokio::task::spawn_blocking(move || {
        let text = match &branch {
            Some(on) => read_on_branch(&path, on),
            None => on_disk(&path),
        };
        match text {
            Ok(text) => {
                let (from, text, cut) = within(&text, lines);
                serde_json::json!({
                    "from": from,
                    "lines": lines.map(|lines| [lines.first, lines.last]),
                    "text": text,
                    "cut": cut,
                })
            }
            Err(error) => serde_json::json!({ "error": error }),
        }
    })
    .await
}

/// What the file at `path` on disk says, or why it cannot be shown, as a
/// file of a branch says it (see [`read_on_branch`]).
fn on_disk(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path)
        .map_err(|error| error.to_string())?
        .len();
    if size > MOST_OF_A_FILE {
        return Err(format!("it is {size} bytes, too large to show"));
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|_| "it is not text, so it cannot be shown".to_owned())
}

/// The part of `text` the phone is told, the number of its first line,
/// and whether it leaves any of `text` out: all of it, unless it is more
/// than [`MOST_LINES`] lines, or [`MOST_TEXT`] bytes; then from the top,
/// or from [`LEAD`] lines before `lines`, which it was shown at, if they
/// would be left out otherwise.
fn within(text: &str, lines: Option<Lines>) -> (usize, &str, bool) {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .filter(|start| *start < text.len())
        .collect();
    let first = lines.map_or(0, |lines| {
        lines
            .first
            .saturating_sub(1 + LEAD)
            .min(starts.len().saturating_sub(MOST_LINES))
    });
    let from = starts.get(first).copied().unwrap_or(0);
    let mut to = starts
        .get(first + MOST_LINES)
        .copied()
        .unwrap_or(text.len());
    if to - from > MOST_TEXT {
        to = from + MOST_TEXT;
        while !text.is_char_boundary(to) {
            to -= 1;
        }
    }
    (first + 1, &text[from..to], from > 0 || to < text.len())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use cox_core::tabs::KeptTabs;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::super::tests::{ask, served};
    use super::*;
    use crate::daemon::{Internal, WhoseFolder};
    use crate::telemetry::Telemetry;
    use crate::testing::TempDir;

    const COOKIE: &str = "Cookie: cox_phone=secret\r\n";

    fn get(path: &str, cookie: &str) -> String {
        format!("GET {path} HTTP/1.1\r\nHost: x\r\n{cookie}Connection: close\r\n\r\n")
    }

    /// What the page answers a paired phone that asks for `path` of the
    /// chat kept as 12, whose key is 7, where the stage is `staged`: its
    /// head and what it holds.
    async fn asked(
        port: u16,
        heard: &mut UnboundedReceiver<Internal>,
        path: &str,
        staged: &Staged,
    ) -> (String, String) {
        let request = get(path, COOKIE);
        let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
        let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
            panic!("coxd is not asked the key of the chat kept as 12");
        };
        answer.send(Some(7)).unwrap();
        let Some(Internal::Tabs {
            of: WhoseFolder::Chat(7),
            answer,
        }) = heard.recv().await
        else {
            panic!("coxd is not asked the stage of the chat 7");
        };
        answer.send(Some(staged.clone())).unwrap();
        let told = told.await.unwrap();
        let (top, body) = told.split_once("\r\n\r\n").expect("the answer has a head");
        (top.to_owned(), body.to_owned())
    }

    /// The JSON the page answers, which it answers with 200.
    async fn json(
        port: u16,
        heard: &mut UnboundedReceiver<Internal>,
        path: &str,
        staged: &Staged,
    ) -> serde_json::Value {
        let (top, body) = asked(port, heard, path, staged).await;
        assert!(top.starts_with("HTTP/1.1 200"), "{path}: {top}");
        assert!(top.contains("content-type: application/json"), "{top}");
        serde_json::from_str(&body).unwrap()
    }

    fn tabs(tabs: serde_json::Value) -> KeptTabs<i64> {
        serde_json::from_value(tabs).unwrap()
    }

    /// A stage of every kind of tab, in `folder`, kept before tabs had
    /// names but for what `ids` gives them.
    fn every_kind(folder: &Path, window: bool, ids: &[u64]) -> Staged {
        let at = |file: &str| folder.join(file).display().to_string();
        Staged {
            folder: folder.to_path_buf(),
            window,
            tabs: tabs(serde_json::json!({
                "tabs": [
                    {"markdown": {"path": at("notes.md")}},
                    {"file": {"path": at("src/main.rs"), "lines": {"first": 2, "last": 3}}},
                    {"changes": {"folder": at("")}},
                    {"diagram": {"source": "graph TD\n  A --> B"}},
                    {"page": {"url": "cox://map/#use:shop/cart", "title": "Map"}},
                    {"page": {"url": "cox://activity/", "title": "Activity"}},
                    {"page": {"url": "https://example.com/", "title": "Example"}},
                    {"page": {"url": "http://localhost:5173/shop", "title": ""}},
                    {"terminal": {"title": "zsh"}},
                    {"mac_window": {"app": "Notes", "title": "List"}},
                    {"android": {"device": "Pixel"}},
                    "mac_windows",
                    "android_devices",
                    {"flow": {"call": "c1"}},
                    {"files": {"open": []}},
                ],
                "shown": 1,
                "owners": [12, null, 15],
                "ids": ids,
            })),
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lists_the_stages_tabs_to_a_paired_phone_alone() {
        let folder = TempDir::new();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            for path in ["/stage?kept=12", "/stage/read?kept=12&tab=1"] {
                let unpaired = ask(port, &get(path, ""), "").await;
                assert!(unpaired.starts_with("HTTP/1.1 401"), "{path}: {unpaired}");
            }
            let unnamed = ask(port, &get("/stage", COOKIE), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");

            // Tabs kept before they had names go by their places, in the
            // window's order.
            let staged = every_kind(&folder, true, &[]);
            let told = json(port, &mut heard, "/stage?kept=12", &staged).await;
            assert_eq!(told["window"], true);
            assert_eq!(told["shown"], 2);
            let rows: Vec<_> = told["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tab| {
                    (
                        tab["id"].as_u64().unwrap(),
                        tab["kind"].as_str().unwrap(),
                        tab["label"].as_str().unwrap(),
                        tab["seen"].as_str().unwrap(),
                    )
                })
                .collect();
            assert_eq!(
                rows,
                [
                    (1, "markdown", "notes.md", "markdown"),
                    (2, "file", "src/main.rs", "read"),
                    (3, "changes", "Changes", "diff"),
                    (4, "diagram", "Diagram", "diagram"),
                    (5, "page", "Map", "map"),
                    (6, "page", "Activity", "activity"),
                    (7, "page", "Example", "picture"),
                    (8, "page", "http://localhost:5173/shop", "picture"),
                    (9, "terminal", "zsh", "text"),
                    (10, "mac_window", "Notes · List", "picture"),
                    (11, "android", "Pixel", "picture"),
                    (12, "mac_windows", "Mac windows", "text"),
                    (13, "android_devices", "Android devices", "text"),
                    (14, "flow", "Flow", "later"),
                    (15, "files", "Files", "later"),
                ]
            );
            // Each is of the chat that opened it, by the number it is
            // kept by, or of none.
            assert_eq!(told["tabs"][0]["of"], 12);
            assert_eq!(told["tabs"][1]["of"], serde_json::Value::Null);
            assert_eq!(told["tabs"][2]["of"], 15);
            // Nothing relays: no page opens on the phone.
            assert!(
                told["tabs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|tab| tab.get("opens").is_none()),
                "{told}"
            );

            // With no window, the same tabs, none of them shown; and
            // another tag.
            let closed = every_kind(&folder, false, &[]);
            let without = json(port, &mut heard, "/stage?kept=12", &closed).await;
            assert_eq!(without["window"], false);
            assert_eq!(without["shown"], serde_json::Value::Null);
            assert_eq!(without["tabs"], told["tabs"]);
            assert_ne!(without["tag"], told["tag"]);
            let again = json(port, &mut heard, "/stage?kept=12", &closed).await;
            assert_eq!(again["tag"], without["tag"]);

            // The names the window gave are told, whatever the places.
            let ids: Vec<u64> = (0..15).map(|index| 40 - index).collect();
            let named = every_kind(&folder, true, &ids);
            let told = json(port, &mut heard, "/stage?kept=12", &named).await;
            assert_eq!(told["shown"], 39);
            assert_eq!(told["tabs"][0]["id"], 40);
            assert_eq!(told["tabs"][14]["id"], 26);
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    /// What the page answers `request`, to its end, as the bytes it
    /// sends: a picture's are not text.
    async fn asked_bytes(port: u16, request: &str) -> Vec<u8> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        answer
    }

    /// Asks for `path` of the chat kept as 12, whose key is 7, as a
    /// paired phone: what the page will answer, the look coxd is asked
    /// for, to answer, and how wide a picture it is asked for.
    async fn looking(
        port: u16,
        heard: &mut UnboundedReceiver<Internal>,
        path: &str,
    ) -> (
        tokio::task::JoinHandle<String>,
        tokio::sync::oneshot::Sender<Option<Glance>>,
        u32,
    ) {
        let request = get(path, COOKIE);
        let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
        let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
            panic!("coxd is not asked the key of the chat kept as 12");
        };
        answer.send(Some(7)).unwrap();
        let Some(Internal::Look {
            of: WhoseFolder::Chat(7),
            tab,
            after: 41,
            width,
            answer,
        }) = heard.recv().await
        else {
            panic!("coxd is not asked to look at the tab for the chat 7");
        };
        assert_eq!(tab.to_string(), "9");
        (told, answer, width)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn looks_at_a_tab_by_its_name_and_answers_how_the_look_went() {
        use tokio::io::AsyncWriteExt as _;

        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let path = "/stage/look?kept=12&tab=9&after=41";
            let unpaired = ask(port, &get(path, ""), "").await;
            assert!(unpaired.starts_with("HTTP/1.1 401"), "{unpaired}");
            let unnamed = ask(port, &get("/stage/look?kept=12", COOKIE), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");

            let seen = Glance::Seen(Looked {
                seq: 42,
                view: View::Text {
                    lines: vec!["$ make".to_owned(), "done".to_owned()],
                },
            });
            let answers = [
                (seen, "200", r#"{"seq":42,"lines":["$ make","done"]}"#),
                (Glance::Same, "204", ""),
                (Glance::Refused(Unlooked::NoTab), "404", "No such tab"),
                (Glance::NoWindow, "409", r#"{"why":"window"}"#),
                (
                    Glance::Refused(Unlooked::NoStage),
                    "409",
                    r#"{"why":"stage"}"#,
                ),
                (
                    Glance::Refused(Unlooked::NotLive),
                    "409",
                    r#"{"why":"kind"}"#,
                ),
            ];
            for (glance, status, body) in answers {
                let (told, answer, width) = looking(port, &mut heard, path).await;
                assert_eq!(width, WIDTH_UNSAID);
                answer.send(Some(glance)).unwrap();
                let told = told.await.unwrap();
                let (top, said) = told.split_once("\r\n\r\n").expect("the answer has a head");
                assert!(top.starts_with(&format!("HTTP/1.1 {status}")), "{top}");
                assert_eq!(said, body);
            }

            // A picture is answered as its bytes, with the tab's `seq`
            // beside them, and asked no wider than the page draws it,
            // nor than coxd asks at most.
            let jpeg = [0xff_u8, 0xd8, 0xff, 0xd9];
            let pictured = || {
                Glance::Seen(Looked {
                    seq: 43,
                    view: View::Picture {
                        width: 2,
                        height: 1,
                        jpeg: base64::engine::general_purpose::STANDARD.encode(jpeg),
                    },
                })
            };
            for (said, asked) in [("1170", 1170), ("4000", WIDEST), ("3", NARROWEST)] {
                let path = format!("{path}&width={said}");
                let request = get(&path, COOKIE);
                let told =
                    tokio::task::spawn_local(async move { asked_bytes(port, &request).await });
                let Some(Internal::Key { answer, .. }) = heard.recv().await else {
                    panic!("coxd is not asked the key of the chat");
                };
                answer.send(Some(7)).unwrap();
                let Some(Internal::Look { width, answer, .. }) = heard.recv().await else {
                    panic!("coxd is not asked to look");
                };
                assert_eq!(width, asked);
                answer.send(Some(pictured())).unwrap();
                let told = told.await.unwrap();
                let at = told
                    .windows(4)
                    .position(|four| four == b"\r\n\r\n")
                    .expect("the answer has a head");
                let top = String::from_utf8_lossy(&told[..at]).to_lowercase();
                assert!(top.starts_with("http/1.1 200"), "{top}");
                assert!(top.contains("content-type: image/jpeg"), "{top}");
                assert!(top.contains("cox-seq: 43"), "{top}");
                assert_eq!(told[at + 4..], jpeg);
            }

            // A page that asks no more lets the look go.
            let mut phone = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            phone.write_all(get(path, COOKIE).as_bytes()).await.unwrap();
            let Some(Internal::Key { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat");
            };
            answer.send(Some(7)).unwrap();
            let Some(Internal::Look { mut answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked to look");
            };
            drop(phone);
            answer.closed().await;
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn asks_the_stage_of_a_project_by_the_project() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let request = get("/stage?project=3&kept=12", COOKIE);
            let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Tabs { of, answer }) = heard.recv().await else {
                panic!("coxd is not asked the stage");
            };
            assert_eq!(of, WhoseFolder::Project(serde_json::from_str("3").unwrap()));
            answer.send(None).unwrap();
            let gone = told.await.unwrap();
            assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_a_tab_by_its_name_as_its_kind_is_seen() {
        let folder = TempDir::new();
        std::fs::write(folder.join("notes.md"), "# Notes\n\nA line.\n").unwrap();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {\n    run();\n}\n").unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let unnamed = ask(port, &get("/stage/read?kept=12", COOKIE), "").await;
            assert!(unnamed.starts_with("HTTP/1.1 400"), "{unnamed}");
            let ids: Vec<u64> = (0..15).map(|index| 40 - index).collect();
            let staged = every_kind(&folder, false, &ids);
            let read = |tab: u64| format!("/stage/read?kept=12&tab={tab}");

            let markdown = json(port, &mut heard, &read(40), &staged).await;
            assert_eq!(
                markdown,
                serde_json::json!({
                    "seen": "markdown", "label": "notes.md", "from": 1, "lines": null,
                    "text": "# Notes\n\nA line.\n", "cut": false,
                })
            );
            let file = json(port, &mut heard, &read(39), &staged).await;
            assert_eq!(
                file,
                serde_json::json!({
                    "seen": "read", "label": "src/main.rs", "from": 1, "lines": [2, 3],
                    "text": "fn main() {\n    run();\n}\n", "cut": false,
                })
            );
            // Out of Git, what changed says why it cannot be told, as
            // `/changes` does.
            let changes = json(port, &mut heard, &read(38), &staged).await;
            assert_eq!(changes["seen"], "diff");
            assert!(changes["error"].is_string(), "{changes}");

            let (top, svg) = asked(port, &mut heard, &read(37), &staged).await;
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            assert!(top.contains("content-type: image/svg+xml"), "{top}");
            assert!(svg.contains("<svg"), "{svg}");

            let map = json(port, &mut heard, &read(36), &staged).await;
            assert_eq!(
                map,
                serde_json::json!({ "seen": "map", "label": "Map", "at": "use:shop/cart" })
            );
            let activity = json(port, &mut heard, &read(35), &staged).await;
            assert_eq!(
                activity,
                serde_json::json!({ "seen": "activity", "label": "Activity" })
            );
            // What only the window has, and what coxd does not read yet,
            // says how it is seen and no more.
            for (tab, seen) in [(34, "picture"), (32, "text"), (27, "later"), (26, "later")] {
                let told = json(port, &mut heard, &read(tab), &staged).await;
                assert_eq!(told["seen"], seen, "{tab}");
                assert_eq!(told.as_object().unwrap().len(), 2, "{told}");
            }

            // A tab the stage has no more, as one named by its place
            // before.
            for gone in [1, 41] {
                let (top, _) = asked(port, &mut heard, &read(gone), &staged).await;
                assert!(top.starts_with("HTTP/1.1 404"), "{gone}: {top}");
            }

            // A file that is not there says so, where its text would be.
            std::fs::remove_file(folder.join("notes.md")).unwrap();
            let missing = json(port, &mut heard, &read(40), &staged).await;
            assert_eq!(missing["seen"], "markdown");
            assert!(missing["error"].is_string(), "{missing}");
            assert!(missing.get("text").is_none(), "{missing}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_what_changed_in_the_folder_the_tab_is_of() {
        let folder = TempDir::new();
        let git = |arguments: &[&str]| {
            let done = std::process::Command::new("git")
                .args(arguments)
                .current_dir(&*folder)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_SYSTEM", "/dev/null")
                .output()
                .unwrap();
            assert!(done.status.success(), "{arguments:?}: {done:?}");
        };
        std::fs::write(folder.join("a.txt"), "one\n").unwrap();
        git(&["init", "--quiet"]);
        git(&["add", "--all"]);
        git(&[
            "-c",
            "user.name=Cox",
            "-c",
            "user.email=cox@example.com",
            "commit",
            "--quiet",
            "-m",
            "First",
        ]);
        std::fs::write(folder.join("a.txt"), "one\ntwo\n").unwrap();
        let staged = Staged {
            // The stage is of another folder than the tab reads.
            folder: PathBuf::from("/elsewhere"),
            window: false,
            tabs: tabs(serde_json::json!({
                "tabs": [{"changes": {"folder": folder.display().to_string()}}],
                "shown": 0,
            })),
        };
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let told = json(port, &mut heard, "/stage/read?kept=12&tab=1", &staged).await;
            assert_eq!(told["seen"], "diff");
            assert_eq!(told["files"][0]["path"], "a.txt");
            assert_eq!(told["files"][0]["added"], 1);
            assert!(told["since"].is_string(), "{told}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[test]
    fn tells_a_long_file_in_part_around_the_lines_it_was_shown_at() {
        let short = "a\nb\n";
        assert_eq!(within(short, None), (1, short, false));
        assert_eq!(
            within(short, Some(Lines { first: 2, last: 2 })),
            (1, short, false)
        );
        assert_eq!(within("", None), (1, "", false));

        let numbers: Vec<String> = (1..=MOST_LINES + 1000).map(|n| n.to_string()).collect();
        let long = numbers.join("\n") + "\n";
        let (from, text, cut) = within(&long, None);
        assert_eq!((from, cut), (1, true));
        assert_eq!(text.lines().count(), MOST_LINES);
        assert!(text.starts_with("1\n2\n"), "from the top");

        // Shown near the end: the lines before the end, the lines shown
        // among them.
        let shown = Some(Lines {
            first: MOST_LINES + 900,
            last: MOST_LINES + 901,
        });
        let (from, text, cut) = within(&long, shown);
        assert_eq!((from, cut), (1001, true));
        assert!(text.starts_with("1001\n"), "{}", &text[..20]);
        assert!(text.ends_with(&format!("{}\n", MOST_LINES + 1000)));

        // Shown early: from the top still.
        let early = Some(Lines {
            first: 50,
            last: 60,
        });
        assert_eq!(within(&long, early).0, 1);

        // One long line is cut too, between two characters.
        let wide = "é".repeat(MOST_TEXT);
        let (from, text, cut) = within(&wide, None);
        assert_eq!((from, cut), (1, true));
        assert!(text.len() <= MOST_TEXT && text.len() >= MOST_TEXT - 1);
    }
}
