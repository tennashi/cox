//! The stage of a folder, as a phone's page is told it: the tabs the
//! Mac's stage has there, and what coxd reads of one itself.
//!
//! The page lists the tabs on `/stage?kept=<number>`, of the stage where
//! that chat works, or `/stage?project=<number>`, of the project's own
//! folder: as coxd keeps them (see [`cox_core::tabs`]), in the window's
//! order, each by the name the window gave it, with what kind of tab it
//! is, what it goes by, the chat it is of, and how the phone sees it (see
//! [`KeptTab::seeing`]), which the page chooses what draws it by, and,
//! of a page served on the Mac's own address, where it is there, and
//! whether the human chose to have it on the phone, to be touched there
//! (see [`super::chosen`]). Listing them chooses nothing: the page posts
//! to `/stage/serve?…&tab=<name>`, `{"on": true}` or `{"on": false}`, as
//! the human turns a tab on or off (see [`Page::stage_serve`]). What
//! coxd reads itself, as a file, what changed, a diagram, the map, the
//! tree of files or the flow of a tool call, the page reads whether a
//! window runs or not; what only the window has, as a page's picture or
//! a terminal's text, it lists, and says whether a window runs.
//!
//! The page reads a tab on `/stage/read?…&tab=<name>`. It names the tab,
//! never a file or an address: coxd finds the tab among those kept and
//! reads what the tab itself is kept by, so that a paired phone reads
//! what the stage shows and nothing else of the Mac. But below the tab
//! of the tree of files, where it names a folder or a file the tree
//! shows, `&path=<path>`, from the tree's top: what coxd takes from no
//! one's word (see [`tree_told`]).
//!
//! What only the window has, the page looks at on
//! `/stage/look?…&tab=<name>&after=<seq>`, which coxd asks the window
//! for and holds until the tab shows something else than the page saw
//! at `seq`, or for a while (see [`Page::stage_look`]): the page asks
//! again as each answer comes, so that it shows the tab as it goes, with
//! one request at a time. A terminal is told so as text, and a page, a
//! Mac window and an Android device as a picture, no wider than the
//! page says it draws it, `&width=<pixels>`.

use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use cox_core::tabs::{KeptTab, Lines, OnBranch, Seeing, TabId};
use cox_editor::language::Language;
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Request, Response, StatusCode};
use sha2::{Digest as _, Sha256};

use super::answers::{Body, TEXT, answer};
use super::chosen::{Chosen, Tab, Unchosen};
use super::reads::{MOST_LINES, changed_in, drawn};
use super::{Page, Refused, Staged, WhoseFolder, text_asked};
use crate::daemon::wire::{Looked, Unlooked, View};
use crate::daemon::{Glance, Internal};
use crate::host::logs::flow;
use crate::project::repositories::{read_on_branch, read_on_disk};
use crate::project::tree::{self, Choice};
use crate::reading::colors;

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

/// Where the page posts that the human turned a tab on or off.
pub(super) const SERVE: &str = "/stage/serve";

impl Page {
    /// The tabs of the stage `request` names, `?kept=<number>` or
    /// `?project=<number>`, as JSON (see [`told`]). It only reads: no
    /// tab is chosen by being listed.
    pub(super) async fn stage(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let staged = match self.asked_stage(request).await {
            Ok(staged) => staged,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let told = told(&staged, self.relayed.as_ref());
        answer(StatusCode::OK, "application/json", told)
    }

    /// The tab a post to [`SERVE`] names, `?kept=<number>` or
    /// `?project=<number>`, and `&tab=<name>`: never an address.
    pub(super) async fn tab_asked(
        &self,
        request: &Request<Incoming>,
    ) -> Result<(WhoseFolder, TabId), Refused> {
        let tab = text_asked(request, "tab")
            .and_then(|tab| tab.parse::<TabId>().ok())
            .ok_or((StatusCode::BAD_REQUEST, "No tab"))?;
        Ok((self.whose(request).await?, tab))
    }

    /// Has the tab `tab` of the stage `of` names passed on to the phone,
    /// or no more, as `body` says, `{"on": true}` or `{"on": false}`, in
    /// the human's place, and answers
    ///
    /// - 200, with `{"on": true, "port": …}`, once the tab is chosen and
    ///   the tailnet hands its port to the relay, or after a while, if
    ///   it does not; or with `{"on": false}`, whether the tab was
    ///   chosen or not, and whether the stage still has it or not;
    /// - 404, for a tab the stage has not, to turn on, or for a chat or
    ///   a project there is none of;
    /// - 409, with `{"why": …}`, when the tab cannot be turned on: it is
    ///   no `"page"` at the Mac's own address, or no `"relay"` runs.
    ///
    /// Either twice is as once.
    pub(super) async fn stage_serve(
        &self,
        of: WhoseFolder,
        tab: TabId,
        body: &[u8],
    ) -> Response<Body> {
        let on = serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .and_then(|said| said.get("on")?.as_bool());
        let Some(on) = on else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        let (asked, served) = tokio::sync::oneshot::channel();
        let serve = Internal::Serve {
            of,
            tab,
            on,
            answer: asked,
        };
        if self.internal.send(serve).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let cannot = |why: &str| {
            answer(
                StatusCode::CONFLICT,
                "application/json",
                serde_json::json!({ "why": why }).to_string(),
            )
        };
        let told = match served.await {
            Ok(Ok(Some(port))) => {
                if let Some(chosen) = &self.relayed {
                    chosen.until_handed(port).await;
                }
                serde_json::json!({ "on": true, "port": port })
            }
            Ok(Ok(None)) => serde_json::json!({ "on": false }),
            Ok(Err(Unchosen::NoStage)) => {
                return answer(StatusCode::NOT_FOUND, TEXT, "No such chat or project");
            }
            Ok(Err(Unchosen::NoTab)) => return answer(StatusCode::NOT_FOUND, TEXT, "No such tab"),
            Ok(Err(Unchosen::NotLocal)) => return cannot("page"),
            Ok(Err(Unchosen::NoRelay)) => return cannot("relay"),
            Err(_) => return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping"),
        };
        answer(StatusCode::OK, "application/json", told.to_string())
    }

    /// What the tab `request` names shows, `?kept=<number>` or
    /// `?project=<number>`, and `&tab=<name>`, as coxd reads it itself
    /// (see [`read`]), or 404 for a tab the stage has no more; of the
    /// tree of files, the folder or the file at `&path=<path>` from its
    /// top, or the top itself.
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
        let below = text_asked(request, "path").unwrap_or_default();
        read(tab, staged.folder, staged.logs, below).await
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
/// is kept by, how it is `seen` (see [`Seeing::name`]), and, for a tab
/// that can be chosen, as `chosen` says (see [`Chosen::local`]), where
/// its page is `local`: the `port` of the Mac's own address, its `path`
/// there, and whether the tab is `on`, chosen for the phone. With a `tag`
/// of what it says, for a page to tell whether it changed.
fn told(staged: &Staged, chosen: Option<&Chosen>) -> String {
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
            if let Some(chosen) = chosen
                && let Some(local) = chosen.local(tab)
            {
                let on = chosen.on(&Tab {
                    stage: staged.folder.clone(),
                    tab: tabs.id(index),
                });
                row["local"] =
                    serde_json::json!({ "port": local.port, "path": local.path, "on": on });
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
/// - what changed: as `/changes` tells it (see [`changed_in`]), or an
///   `error`;
/// - the map: where it is open, `at`, as the Map page's address has it
///   after `#`;
/// - the tree of files: what is at `below`, a path from its top, the
///   phone's own word (see [`tree_told`]);
/// - the flow of a tool call: its steps, as the runs kept in `logs` have
///   them (see [`flow_told`]), or an `error`;
/// - what only the window has: nothing more.
///
/// But a diagram, which is told as the SVG itself, as `/diagram` draws
/// it.
async fn read(
    tab: KeptTab,
    folder: PathBuf,
    logs: Option<PathBuf>,
    below: String,
) -> Response<Body> {
    let (_, label) = named(&tab, &folder);
    let seeing = tab.seeing();
    let seen = seeing.name();
    let told = match seeing {
        Seeing::Diagram { source } => return drawn(source.to_owned()).await,
        Seeing::Markdown { path } => text_told(path.to_owned(), None, None, true).await,
        Seeing::Read {
            path,
            lines,
            branch,
        } => text_told(path.to_owned(), lines, branch.cloned(), false).await,
        Seeing::Diff { folder } => {
            let folder = folder.to_owned();
            tokio::task::spawn_blocking(move || changed_in(&folder)).await
        }
        Seeing::Map { at } => Ok(serde_json::json!({ "at": at })),
        Seeing::Files {
            checkouts,
            branches,
            shown,
        } => {
            let (checkouts, branches) = (checkouts.to_vec(), branches.to_vec());
            let shown = shown.map(str::to_owned);
            let stage = folder.clone();
            let told = tokio::task::spawn_blocking(move || {
                let choice = Choice {
                    checkouts: &checkouts,
                    branches: &branches,
                    shown: shown.as_deref(),
                };
                tree_told(&choice.shown_in(&stage), &below)
            })
            .await;
            match told {
                Ok(Ok(told)) => Ok(told),
                Ok(Err((status, why))) => return answer(status, TEXT, why),
                Err(error) => Err(error),
            }
        }
        Seeing::Flow { call } => {
            let call = call.to_owned();
            tokio::task::spawn_blocking(move || flow_told(logs.as_deref(), &call)).await
        }
        Seeing::Activity | Seeing::Picture | Seeing::Text => Ok(serde_json::json!({})),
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
/// the page is told it: the part of it [`within`] gives for `lines`, with
/// the `colors` of each of its lines (see [`colors::of_lines`]), but of a
/// Markdown `document`, which the page draws as one; or why it cannot be
/// shown.
async fn text_told(
    path: PathBuf,
    lines: Option<Lines>,
    branch: Option<OnBranch>,
    document: bool,
) -> Result<serde_json::Value, tokio::task::JoinError> {
    tokio::task::spawn_blocking(move || text_of(&path, lines, branch.as_ref(), document)).await
}

/// What [`text_told`] tells; slow, as it reads the disk or runs Git.
fn text_of(
    path: &Path,
    lines: Option<Lines>,
    branch: Option<&OnBranch>,
    document: bool,
) -> serde_json::Value {
    let text = match branch {
        Some(on) => read_on_branch(path, on),
        None => read_on_disk(path),
    };
    match text {
        Ok(text) => {
            let (from, told, cut) = within(&text, lines);
            let language = Language::of_path(path).filter(|_| !document);
            let rows = (from - 1..).take(told.lines().count());
            serde_json::json!({
                "from": from,
                "lines": lines.map(|lines| [lines.first, lines.last]),
                "text": told,
                "colors": colors::of_lines(language, &text, rows),
                "cut": cut,
            })
        }
        Err(error) => serde_json::json!({ "error": error }),
    }
}

/// The flow of the tool call `call` through Cox, as the page is told
/// it, read from the newest of the runs kept in `logs` that names it
/// (see [`flow::read`]): the `call`, its `title`, if the agent gave it
/// one, the file of the `run`, by its name, and its `steps`, in order,
/// each how many milliseconds `after` the first it was taken, the lanes
/// it goes `from` and `to`, by their names, what was `said`, and the
/// `file` and `line` of Cox's code it was taken at, if the log says; or
/// an `error`, why it cannot be read. Slow, as it reads the runs.
fn flow_told(logs: Option<&Path>, call: &str) -> serde_json::Value {
    let read = logs
        .ok_or_else(|| flow::NO_LOGS.to_owned())
        .and_then(|logs| flow::read(logs, call));
    let flow = match read {
        Ok(flow) => flow,
        Err(error) => return serde_json::json!({ "error": error }),
    };
    let steps: Vec<_> = flow
        .steps
        .iter()
        .map(|step| {
            serde_json::json!({
                "after": u64::try_from(step.after.as_millis()).unwrap_or(u64::MAX),
                "from": step.from.name(),
                "to": step.to.name(),
                "said": step.said,
                "file": step.source.as_ref().map(|source| source.file.display().to_string()),
                "line": step.source.as_ref().map(|source| source.line),
            })
        })
        .collect();
    serde_json::json!({
        "call": flow.call,
        "title": flow.title,
        "run": tree::name_of(&flow.run),
        "steps": steps,
    })
}

/// The parts of the path `said` below the top of a tree, as a phone
/// names a folder or a file of it: none for the top itself. Nothing for
/// what is no such path: one from the file system's top, or one that
/// goes up, as with `..`.
fn below(said: &str) -> Option<Vec<&str>> {
    Path::new(said)
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect()
}

/// What is at `said`, a path from the top of the tree of files that
/// shows `root`, as the page is told it. The path is the phone's own
/// word, the one thing it names below a tab, so it is followed from the
/// top down through what the tree lists at each step, and no other way:
/// what the tree leaves out, as what Git ignores and Git's own folder,
/// is not there for the phone either.
///
/// - A folder: the tree's `root`, by its name, the `path`, and its
///   `entries`, in the tree's order, each its `name` and whether it is a
///   `folder`.
/// - A file: `root`, `path`, whether it is `markdown`, and its text, as
///   a tab of a file tells it (see [`text_of`]).
/// - Either, when it cannot be listed or shown: an `error` in their
///   place.
///
/// Of a branch no checkout has, both are read from Git, never from the
/// disk. Slow, as it reads the disk or runs Git.
///
/// # Errors
///
/// - 400, for what is no path below the top (see [`below`]);
/// - 404, for what the tree does not list;
/// - 403, for what is outside the top once the file system resolves
///   its links.
fn tree_told(root: &tree::Root, said: &str) -> Result<serde_json::Value, Refused> {
    let parts = below(said).ok_or((StatusCode::BAD_REQUEST, "No path below the tab's folder"))?;
    let commit = tree::commit_of(root);
    let unlisted = |error: String| serde_json::json!({ "root": root.name(), "path": parts.join("/"), "error": error });
    let mut at = root.top().to_owned();
    let mut folder = true;
    for part in &parts {
        if !folder {
            return Err((StatusCode::NOT_FOUND, "No such file"));
        }
        let listed = match tree::list(root, commit.as_deref(), &at) {
            Ok(listed) => listed,
            Err(error) => return Ok(unlisted(error)),
        };
        let entry = listed
            .into_iter()
            .find(|entry| entry.name == *part)
            .ok_or((StatusCode::NOT_FOUND, "No such file"))?;
        (at, folder) = (entry.path, entry.is_folder);
    }
    if root.branch().is_none() {
        let resolved =
            std::fs::canonicalize(&at).map_err(|_| (StatusCode::NOT_FOUND, "No such file"))?;
        if !resolved.starts_with(root.top()) {
            return Err((StatusCode::FORBIDDEN, "It is outside the tab's folder"));
        }
    }
    let mut told = if folder {
        match tree::list(root, commit.as_deref(), &at) {
            Ok(listed) => {
                let entries: Vec<_> = listed
                    .iter()
                    .map(|entry| serde_json::json!({ "name": entry.name, "folder": entry.is_folder }))
                    .collect();
                serde_json::json!({ "entries": entries })
            }
            Err(error) => return Ok(unlisted(error)),
        }
    } else {
        let markdown = at
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
        let mut told = text_of(&at, None, root.branch(), markdown);
        told["markdown"] = markdown.into();
        told
    };
    told["root"] = root.name().into();
    told["path"] = parts.join("/").into();
    Ok(told)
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
    use std::time::Duration;

    use cox_core::tabs::KeptTabs;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::super::chosen;
    use super::super::tests::{ask, served, served_relaying};
    use super::*;
    use crate::daemon::{Internal, WhoseFolder};
    use crate::host::telemetry::Telemetry;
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
            logs: None,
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
                    (14, "flow", "Flow", "flow"),
                    (15, "files", "Files", "files"),
                ]
            );
            // Each is of the chat that opened it, by the number it is
            // kept by, or of none.
            assert_eq!(told["tabs"][0]["of"], 12);
            assert_eq!(told["tabs"][1]["of"], serde_json::Value::Null);
            assert_eq!(told["tabs"][2]["of"], 15);
            assert!(
                told["tabs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|tab| tab.get("local").is_none()),
                "with no relay, no tab can be put on the phone: {told}"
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

    /// A post to [`SERVE`] of the chat kept as 12, with `query` after it
    /// and `headers`, that holds `body`.
    fn serve_posted(query: &str, headers: &str, body: &str) -> String {
        format!(
            "POST {SERVE}?kept=12{query} HTTP/1.1\r\nHost: x\r\n{headers}\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// What the page answers a paired phone's page that turns the tab 2
    /// of the chat kept as 12 on or off, as `body` says, where coxd
    /// answers `served`: its head and what it holds.
    async fn turned(
        port: u16,
        heard: &mut UnboundedReceiver<Internal>,
        on: bool,
        served: Result<Option<u16>, Unchosen>,
    ) -> (String, String) {
        let body = serde_json::json!({ "on": on }).to_string();
        let request = serve_posted("&tab=2", &format!("{COOKIE}X-Cox: phone\r\n"), &body);
        let told = tokio::task::spawn_local(async move { ask(port, &request, "").await });
        let Some(Internal::Key { number: 12, answer }) = heard.recv().await else {
            panic!("coxd is not asked the key of the chat kept as 12");
        };
        answer.send(Some(7)).unwrap();
        let Some(Internal::Serve {
            of: WhoseFolder::Chat(7),
            tab,
            on: asked,
            answer,
        }) = heard.recv().await
        else {
            panic!("coxd is not asked to pass the tab on");
        };
        assert_eq!(tab, chosen::tests::tab(2).tab);
        assert_eq!(asked, on);
        answer.send(served).unwrap();
        let told = told.await.unwrap();
        let (top, body) = told.split_once("\r\n\r\n").expect("the answer has a head");
        (top.to_owned(), body.to_owned())
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_which_tabs_can_be_put_on_the_phone_and_chooses_none_by_listing_them() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (choosing, chosen, _handing) = chosen::chosen(7421, 7422, false);
            let (port, mut heard) = served_relaying(Some(chosen.clone()), Telemetry::off()).await;
            let tabs = chosen::tests::pages(&[
                "https://example.com/",
                "http://localhost:5173/shop?item=2",
                "http://127.0.0.1:7420/mock/",
                "http://localhost:7421/",
                "file:///work/index.html",
            ]);
            let staged = Staged {
                folder: chosen::tests::tab(2).stage,
                window: true,
                logs: None,
                tabs: serde_json::from_value(serde_json::to_value(&tabs).unwrap()).unwrap(),
            };

            let told = json(port, &mut heard, "/stage?kept=12", &staged).await;
            let local: Vec<_> = told["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tab| tab.get("local").cloned())
                .collect();
            assert_eq!(
                local,
                [
                    None,
                    Some(serde_json::json!({"port": 5173, "path": "/shop?item=2", "on": false})),
                    Some(serde_json::json!({"port": 7420, "path": "/mock/", "on": false})),
                    None,
                    None,
                ]
            );
            assert!(chosen.ports().is_empty(), "listing passes nothing on");
            assert!(heard.try_recv().is_err(), "nor asks coxd to");

            choosing.turn_on(chosen::tests::tab(2), &tabs).unwrap();
            let on = json(port, &mut heard, "/stage?kept=12", &staged).await;
            assert_eq!(on["tabs"][1]["local"]["on"], true);
            assert_eq!(on["tabs"][2]["local"]["on"], false);
            assert_ne!(on["tag"], told["tag"], "the page sees it changed");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn turns_a_tab_on_or_off_for_the_paired_phones_page_alone() {
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (_choosing, chosen, _handing) = chosen::chosen(7421, 7422, false);
            let (port, mut heard) = served_relaying(Some(chosen), Telemetry::off()).await;
            let said = format!("{COOKIE}X-Cox: phone\r\n");
            for (query, headers, body, status) in [
                ("&tab=2", "X-Cox: phone\r\n", r#"{"on":true}"#, "401"),
                ("&tab=2", COOKIE, r#"{"on":true}"#, "403"),
                ("", said.as_str(), r#"{"on":true}"#, "400"),
                ("&tab=two", said.as_str(), r#"{"on":true}"#, "400"),
            ] {
                let refused = ask(port, &serve_posted(query, headers, body), "").await;
                let line = format!("HTTP/1.1 {status}");
                assert!(refused.starts_with(&line), "{status}: {refused}");
            }
            assert!(heard.try_recv().is_err(), "coxd is asked nothing");
            // What is not understood is refused once the chat is known.
            let request = serve_posted("&tab=2", &said, r#"{"on":"yes"}"#);
            let unclear = tokio::task::spawn_local(async move { ask(port, &request, "").await });
            let Some(Internal::Key { answer, .. }) = heard.recv().await else {
                panic!("coxd is not asked the key of the chat");
            };
            answer.send(Some(7)).unwrap();
            assert!(unclear.await.unwrap().starts_with("HTTP/1.1 400"));
            assert!(heard.try_recv().is_err(), "coxd is asked no more");

            let (top, body) = turned(port, &mut heard, true, Ok(Some(5173))).await;
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            let body: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(body, serde_json::json!({"on": true, "port": 5173}));
            let (top, body) = turned(port, &mut heard, false, Ok(None)).await;
            assert!(top.starts_with("HTTP/1.1 200"), "{top}");
            let body: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(body, serde_json::json!({"on": false}));

            for (why, status) in [(Unchosen::NoTab, "404"), (Unchosen::NoStage, "404")] {
                let (top, _) = turned(port, &mut heard, true, Err(why)).await;
                assert!(top.starts_with(&format!("HTTP/1.1 {status}")), "{top}");
            }
            for (why, word) in [(Unchosen::NotLocal, "page"), (Unchosen::NoRelay, "relay")] {
                let (top, body) = turned(port, &mut heard, true, Err(why)).await;
                assert!(top.starts_with("HTTP/1.1 409"), "{top}");
                let body: serde_json::Value = serde_json::from_str(&body).unwrap();
                assert_eq!(body, serde_json::json!({"why": word}));
            }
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
                    "text": "# Notes\n\nA line.\n", "colors": null, "cut": false,
                })
            );
            let file = json(port, &mut heard, &read(39), &staged).await;
            assert_eq!(
                file,
                serde_json::json!({
                    "seen": "read", "label": "src/main.rs", "from": 1, "lines": [2, 3],
                    "text": "fn main() {\n    run();\n}\n", "cut": false,
                    "colors": [
                        [[0, 2, "keyword"], [3, 7, "function"], [7, 9, "punctuation"], [10, 11, "punctuation"]],
                        [[4, 7, "function"], [7, 10, "punctuation"]],
                        [[0, 1, "punctuation"]],
                    ],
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
            // What only the window has says how it is seen and no more.
            for (tab, seen) in [(34, "picture"), (32, "text")] {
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

    /// Runs Git in `folder`, as a test's (see [`crate::testing::run_git`]).
    fn git(folder: &Path, arguments: &[&str]) {
        let done = crate::testing::run_git(folder, arguments);
        assert!(done.is_ok(), "{arguments:?}: {done:?}");
    }

    /// Commits every file of the repository at `folder`.
    fn commit(folder: &Path, message: &str) {
        git(folder, &["add", "--all"]);
        git(
            folder,
            &[
                "-c",
                "user.name=Cox",
                "-c",
                "user.email=cox@example.com",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        );
    }

    /// A stage of `folder` whose one tab is the tree of files, as `kept`
    /// keeps what it chose, with no window.
    fn tree_alone(folder: &Path, kept: &serde_json::Value) -> Staged {
        Staged {
            folder: folder.to_path_buf(),
            window: false,
            logs: None,
            tabs: tabs(serde_json::json!({ "tabs": [{ "files": kept }], "shown": 0 })),
        }
    }

    /// The names of the entries `told` lists, a folder's with `/` after.
    fn entries(told: &serde_json::Value) -> Vec<String> {
        told["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("no entries: {told}"))
            .iter()
            .map(|entry| {
                let name = entry["name"].as_str().unwrap();
                if entry["folder"] == true {
                    format!("{name}/")
                } else {
                    name.to_owned()
                }
            })
            .collect()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lists_the_tree_of_files_a_folder_at_a_time_and_reads_a_file_of_it() {
        let folder = TempDir::new();
        std::fs::create_dir_all(folder.join("src/ui")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(folder.join("src/ui/input.rs"), "// input\n").unwrap();
        std::fs::write(folder.join("README.md"), "# Read me\n").unwrap();
        std::fs::write(folder.join("b.txt"), "b\n").unwrap();
        std::fs::write(folder.join(".gitignore"), "/target\n").unwrap();
        std::fs::create_dir(folder.join("target")).unwrap();
        std::fs::write(folder.join("target/built"), "x").unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let read = |path: &str| format!("/stage/read?kept=12&tab=1&path={path}");
            // With a window or without one, as coxd reads it itself.
            for window in [false, true] {
                let staged = Staged {
                    window,
                    ..tree_alone(&folder, &serde_json::json!({ "open": [] }))
                };
                let top = json(port, &mut heard, "/stage/read?kept=12&tab=1", &staged).await;
                assert_eq!(top["seen"], "files");
                assert_eq!(top["path"], "");
                assert_eq!(top["root"], tree::name_of(&folder));
                // Folders first, then files, whatever their case; what
                // Git ignores is left out.
                assert_eq!(entries(&top), ["src/", ".gitignore", "b.txt", "README.md"]);

                let inner = json(port, &mut heard, &read("src"), &staged).await;
                assert_eq!(inner["path"], "src");
                assert_eq!(entries(&inner), ["ui/", "main.rs"]);
                let deeper = json(port, &mut heard, &read("src%2Fui"), &staged).await;
                assert_eq!(entries(&deeper), ["input.rs"]);

                let file = json(port, &mut heard, &read("src/main.rs"), &staged).await;
                assert_eq!(
                    file,
                    serde_json::json!({
                        "seen": "files", "label": "Files", "root": tree::name_of(&folder),
                        "path": "src/main.rs", "markdown": false, "from": 1, "lines": null,
                        "text": "fn main() {}\n", "cut": false,
                        "colors": [[
                            [0, 2, "keyword"], [3, 7, "function"], [7, 9, "punctuation"], [10, 12, "punctuation"],
                        ]],
                    })
                );
                let page = json(port, &mut heard, &read("README.md"), &staged).await;
                assert_eq!(page["markdown"], true);
                assert_eq!(page["text"], "# Read me\n");
                assert_eq!(page["colors"], serde_json::Value::Null);
                let plain = json(port, &mut heard, &read("b.txt"), &staged).await;
                assert_eq!(plain["colors"], serde_json::Value::Null);
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn reads_nothing_the_tree_does_not_show_under_its_top() {
        let outside = TempDir::new();
        std::fs::write(outside.join("secret.txt"), "secret\n").unwrap();
        let folder = TempDir::new();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(folder.join(".gitignore"), "/ignored\n").unwrap();
        std::fs::create_dir(folder.join("ignored")).unwrap();
        std::fs::write(folder.join("ignored/key"), "key\n").unwrap();
        std::fs::create_dir(folder.join(".git")).unwrap();
        std::fs::write(folder.join(".git/config"), "[core]\n").unwrap();
        std::os::unix::fs::symlink(&*outside, folder.join("out")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), folder.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(folder.join("src"), folder.join("inside")).unwrap();
        let above = format!(
            "..%2F{}%2Fsecret.txt",
            outside.file_name().unwrap().to_str().unwrap()
        );
        let whole = outside
            .join("secret.txt")
            .display()
            .to_string()
            .replace('/', "%2F");
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let staged = tree_alone(&folder, &serde_json::json!({ "open": [] }));
            let refused = [
                // Up from the top, wherever in the path.
                ("..", "400"),
                (above.as_str(), "400"),
                ("src%2F..%2F..", "400"),
                ("src%2F..%2Fsrc%2Fmain.rs", "400"),
                // From the file system's top.
                ("%2Fetc%2Fpasswd", "400"),
                (whole.as_str(), "400"),
                // Through a link out of the top: to a folder, into it,
                // and to a file.
                ("out", "403"),
                ("out%2Fsecret.txt", "403"),
                ("link.txt", "403"),
                // What the tree leaves out, and what is not there.
                ("ignored", "404"),
                ("ignored%2Fkey", "404"),
                (".git%2Fconfig", "404"),
                ("src%2Fnone.rs", "404"),
                ("src%2Fmain.rs%2Fmore", "404"),
            ];
            for (path, status) in refused {
                let asked_for = format!("/stage/read?kept=12&tab=1&path={path}");
                let (top, body) = asked(port, &mut heard, &asked_for, &staged).await;
                assert!(
                    top.starts_with(&format!("HTTP/1.1 {status}")),
                    "{path}: {top}"
                );
                assert!(
                    !body.contains("secret") && !body.contains("key\n"),
                    "{path}: {body}"
                );
            }
            // A link that stays under the top is a folder of the tree.
            let inside = json(
                port,
                &mut heard,
                "/stage/read?kept=12&tab=1&path=inside",
                &staged,
            )
            .await;
            assert_eq!(entries(&inside), ["main.rs"]);
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn reads_a_file_of_a_folder_reached_through_a_link() {
        let folder = TempDir::new();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        let links = TempDir::new();
        std::os::unix::fs::symlink(&*folder, links.join("project")).unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let staged = tree_alone(&links.join("project"), &serde_json::json!({ "open": [] }));
            let file = json(
                port,
                &mut heard,
                "/stage/read?kept=12&tab=1&path=src%2Fmain.rs",
                &staged,
            )
            .await;
            assert_eq!(file["text"], "fn main() {}\n", "{file}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lists_the_directory_the_tab_chose_and_a_branch_from_git_alone() {
        let project = TempDir::new();
        let app = project.join("directories/app");
        let lib = project.join("directories/lib");
        for (repository, file) in [(&app, "app.rs"), (&lib, "lib.rs")] {
            std::fs::create_dir_all(repository).unwrap();
            std::fs::write(repository.join(file), "// main\n").unwrap();
            git(repository, &["init", "--quiet", "--initial-branch=main"]);
            commit(repository, "First");
        }
        // A branch of `app` no checkout has, with a file of its own; and
        // a file on disk the branch has not.
        git(&app, &["checkout", "--quiet", "-b", "side"]);
        std::fs::create_dir(app.join("docs")).unwrap();
        std::fs::write(app.join("docs/side.md"), "# Side\n").unwrap();
        commit(&app, "Side");
        git(&app, &["checkout", "--quiet", "main"]);
        std::fs::write(app.join("disk.txt"), "on disk\n").unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let read = |path: &str| format!("/stage/read?kept=12&tab=1&path={path}");

            // Nothing chosen: the first directory, in its own checkout.
            let first = tree_alone(&project, &serde_json::json!({ "open": [] }));
            let told = json(port, &mut heard, &read(""), &first).await;
            assert_eq!(told["root"], "app");
            assert_eq!(entries(&told), ["app.rs", "disk.txt"]);

            let chosen = tree_alone(&project, &serde_json::json!({ "open": [], "shown": "lib" }));
            let told = json(port, &mut heard, &read(""), &chosen).await;
            assert_eq!(told["root"], "lib");
            assert_eq!(entries(&told), ["lib.rs"]);

            let branch = tree_alone(
                &project,
                &serde_json::json!({ "open": [], "branches": [["app", "side"]], "shown": "app" }),
            );
            let told = json(port, &mut heard, &read(""), &branch).await;
            assert_eq!(told["root"], "side");
            assert_eq!(entries(&told), ["docs/", "app.rs"]);
            let file = json(port, &mut heard, &read("docs/side.md"), &branch).await;
            assert_eq!(file["text"], "# Side\n");
            assert_eq!(file["markdown"], true);
            // What is on disk and not of the branch is not there.
            for gone in ["disk.txt", ".git%2Fconfig", ".git"] {
                let (top, _) = asked(port, &mut heard, &read(gone), &branch).await;
                assert!(top.starts_with("HTTP/1.1 404"), "{gone}: {top}");
            }
            let (top, _) = asked(port, &mut heard, &read("..%2Flib%2Flib.rs"), &branch).await;
            assert!(top.starts_with("HTTP/1.1 400"), "{top}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_the_flow_of_a_tool_call_from_the_runs_kept() {
        let logs = TempDir::new();
        std::fs::write(
            logs.join("20261101T100000Z-1.jsonl"),
            flow::tests::a_run().join("\n"),
        )
        .unwrap();
        let folder = TempDir::new();
        let flow_of = |call: &str, window: bool, logs: Option<&Path>| Staged {
            folder: folder.to_path_buf(),
            window,
            logs: logs.map(Path::to_path_buf),
            tabs: tabs(serde_json::json!({ "tabs": [{ "flow": { "call": call } }], "shown": 0 })),
        };
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let (port, mut heard) = served(Telemetry::off()).await;
            let path = "/stage/read?kept=12&tab=1";
            // With a window or without one, as coxd reads it itself.
            for window in [false, true] {
                let staged = flow_of("call-1", window, Some(&logs));
                let told = json(port, &mut heard, path, &staged).await;
                assert_eq!(told["seen"], "flow");
                assert_eq!(told["call"], "call-1");
                assert_eq!(told["title"], "Show the map");
                assert_eq!(told["run"], "20261101T100000Z-1.jsonl");
                let steps = told["steps"].as_array().unwrap();
                assert_eq!(steps.len(), 7);
                assert_eq!(steps[0]["after"], 0);
                assert_eq!(steps[0]["from"], "agent");
                assert_eq!(steps[0]["to"], "agent thread");
                assert_eq!(
                    steps[0]["said"],
                    "the agent says it calls `Show the map`, pending"
                );
                assert_eq!(steps[3]["after"], 3);
                assert_eq!(steps[3]["to"], "window");
                assert!(steps[3]["file"].is_string(), "{}", steps[3]);
                assert!(steps[3]["line"].is_u64(), "{}", steps[3]);
            }

            // A call no run names, and a Cox that keeps no log, say why
            // there is no flow, where its steps would be.
            for staged in [
                flow_of("call-9", false, Some(&logs)),
                flow_of("call-1", false, None),
            ] {
                let told = json(port, &mut heard, path, &staged).await;
                assert_eq!(told["seen"], "flow");
                assert!(told["error"].is_string(), "{told}");
                assert!(told.get("steps").is_none(), "{told}");
            }
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the page answers in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_what_changed_in_the_folder_the_tab_is_of() {
        let folder = TempDir::new();
        std::fs::write(folder.join("a.txt"), "one\n").unwrap();
        git(&folder, &["init", "--quiet", "--initial-branch=main"]);
        commit(&folder, "First");
        std::fs::write(folder.join("a.txt"), "one\ntwo\n").unwrap();
        let staged = Staged {
            // The stage is of another folder than the tab reads.
            folder: PathBuf::from("/elsewhere"),
            window: false,
            logs: None,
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
    fn a_file_told_in_part_has_the_colors_its_lines_have_in_all_of_it() {
        let folder = TempDir::new();
        let path = folder.join("long.rs");
        // One comment, which starts above what is told.
        let text = format!("/*\n{}*/\nfn a() {{}}\n", "x\n".repeat(MOST_LINES + 1000));
        std::fs::write(&path, &text).unwrap();
        let last = MOST_LINES + 1003;
        let told = text_of(&path, Some(Lines { first: last, last }), None, false);
        let (from, colors) = (&told["from"], told["colors"].as_array().unwrap());
        assert_eq!(*from, 1004);
        assert_eq!(colors.len(), MOST_LINES);
        assert_eq!(colors[0], serde_json::json!([[0, 1, "comment"]]));
        assert_eq!(
            colors[MOST_LINES - 1][0],
            serde_json::json!([0, 2, "keyword"])
        );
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
        let wide = "\u{e9}".repeat(MOST_TEXT);
        let (from, text, cut) = within(&wide, None);
        assert_eq!((from, cut), (1, true));
        assert!(text.len() <= MOST_TEXT && text.len() >= MOST_TEXT - 1);
    }
}
