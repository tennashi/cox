//! What a phone's page reads as the human opens it, each as JSON: what a
//! chat's tool calls show, its entries before those the phone was told,
//! what changed where it works, what goes on in every project, and the
//! project's map, contracts and traces, with the Map page that shows them.
//!
//! The top of the page is what goes on in every project, as the window's
//! Activity page of the home tells it, beside the list of chats: the page
//! reads it on `/activity`, as JSON, which coxd puts together from the
//! chats as it lists them itself, with the code the window's page is told
//! by (see [`crate::chats::activity`]), so that it is there while no window is
//! open; and a chat's story, what it did when, on
//! `/activity/timeline?kept=<number>`, as the human opens it.
//!
//! The page shows, too, a map of the project the agent showed on the
//! stage, where it showed it, in a frame over the chat: the window's own
//! Map page, whose files coxd serves at `/map/` (see [`crate::map::PAGE`]),
//! with the window's colors beside them, and which reads the map of the
//! project where the chat its query names works, `?kept=<number>`, beside
//! itself, at `/map/api/map`, as the window's stage tells it at
//! `cox://api/map` (see [`map_asked`]). The human opens the same page
//! whenever they will, at the project's first map: from the head of a
//! chat of a project, and from a project's shelf on the list of chats,
//! which asks by the project, `?project=<number>`, for the map of the
//! project's own folder, not of a worktree one of its chats works in.
//!
//! A contract the agent showed opens the same way, at the place of it the
//! agent showed, on the same page, which reads the contracts of what its
//! query names at `/map/api/contract`, and one of them at
//! `/map/api/contract/<name>`, as the window's stage tells them at
//! `cox://api/contract` (see [`named_asked`]). So does a trace the agent
//! showed, at its step, which the page reads at `/map/api/trace/<name>`.
//! What opens the Contracts page coxd had, at `/contract/`, is sent to the
//! Map page (see [`moved`]). coxd reads them itself, so the page opens
//! with no window there. A contract whose freshness needs who writes a
//! state of a map coxd has not kept has coxd draw the map, which the
//! page is not made to wait for: it is told the freshness as it asks
//! again.

use std::path::PathBuf;

use bytes::Bytes;
use cox_core::theme;
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Request, Response, StatusCode};

use super::answers::{Body, TEXT, answer, blocking, frameable, kind_of};
use super::events::{TAIL, told_entry};
use super::{Page, Refused, number_asked, place_asked, text_asked};
use crate::chats::activity;
use crate::chats::commands::Why;
use crate::daemon::{Internal, Shows, WhoseFolder};

impl Page {
    /// What the tool call, or the permission request, `request` names
    /// shows, `?kept=<number>&at=<place>`, as JSON (see [`told_shows`]),
    /// which the stream of events leaves out (see
    /// [`super::events::for_the_phone`]).
    pub(super) async fn content(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(at) = place_asked(request) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No place");
        };
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let (asked, content) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Content {
                key,
                at,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(shows)) = self.telemetry.waited("content", content).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Nothing there");
        };
        answer(
            StatusCode::OK,
            "application/json",
            told_shows(&shows).to_string(),
        )
    }

    /// The entries before `before=<n>` of the conversation of the chat
    /// `request` names, `?kept=<number>`, as JSON, the last [`TAIL`] of them
    /// at most, as the phone reads back through a long one: where they
    /// start, `from`, and each with its place, as
    /// [`super::events::for_the_phone`] tells them, and, as `times`, when each was first said, with its place, of
    /// those that is known of.
    pub(super) async fn entries(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some(before) = number_asked(request, "before") else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No place");
        };
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let from = before.saturating_sub(TAIL);
        let (asked, entries) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Entries {
                key,
                from,
                to: before,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(entries)) = self.telemetry.waited("entries", entries).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        let times: Vec<(usize, i64)> = entries
            .iter()
            .zip(from..)
            .filter_map(|((_, said), at)| Some((at, (*said)?)))
            .collect();
        let told = entries
            .into_iter()
            .zip(from..)
            .map(|((entry, _), at)| Ok(serde_json::json!([at, told_entry(entry)?])))
            .collect::<serde_json::Result<Vec<_>>>();
        match told {
            Ok(told) => answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "from": from, "entries": told, "times": times }).to_string(),
            ),
            Err(error) => answer(
                StatusCode::INTERNAL_SERVER_ERROR,
                TEXT,
                format!("The entries cannot be told: {error}"),
            ),
        }
    }

    /// The wakes of the standing thread in the span of time `request`
    /// names, `?from=<ms>&to=<ms>`, in milliseconds since the epoch, as
    /// JSON, as the window's float is told them for its ruler (see
    /// [`crate::daemon::wire::Pulse`]).
    pub(super) async fn pulse(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let time = |name| text_asked(request, name).and_then(|at| at.parse::<i64>().ok());
        let (Some(from), Some(to)) = (time("from"), time("to")) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No span");
        };
        let (asked, pulse) = tokio::sync::oneshot::channel();
        let sent = self.internal.send(Internal::Pulse {
            from,
            to,
            answer: asked,
        });
        if sent.is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(pulse) = self.telemetry.waited("pulse", pulse).await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        match serde_json::to_string(&pulse) {
            Ok(told) => answer(StatusCode::OK, "application/json", told),
            Err(error) => answer(
                StatusCode::INTERNAL_SERVER_ERROR,
                TEXT,
                format!("The wakes cannot be told: {error}"),
            ),
        }
    }

    /// What changed where the chat `request` names works, `?kept=<number>`,
    /// as JSON, as the window's "Changes" tab shows it (see
    /// [`told_changes`]).
    pub(super) async fn changes(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let key = match self.chat_named(request).await {
            Ok(key) => key,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let (asked, folder) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Folder {
                of: WhoseFolder::Chat(key),
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(folder)) = self.telemetry.waited("folder", folder).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        match tokio::task::spawn_blocking(move || cox_git::changes::read(&folder)).await {
            Ok(Ok(diff)) => answer(
                StatusCode::OK,
                "application/json",
                told_changes(&diff).to_string(),
            ),
            Ok(Err(error)) => answer(
                StatusCode::OK,
                "application/json",
                serde_json::json!({ "error": error }).to_string(),
            ),
            Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        }
    }

    /// The Mermaid diagram `request` holds, `?source=<source>`, as an SVG
    /// in the window's colors, as the window draws it (see
    /// [`crate::reading::diagram`]).
    pub(super) async fn diagram(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let query = request.uri().query().unwrap_or_default();
        let Some(source) = url::form_urlencoded::parse(query.as_bytes())
            .find_map(|(name, value)| (name == "source").then(|| value.into_owned()))
        else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No diagram");
        };
        let mut response = drawn(source).await;
        if response.status() == StatusCode::OK {
            // The same source draws the same diagram.
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=86400"),
            );
        }
        response
    }

    /// The map of the project `request` names, `?project=<number>`, or
    /// of where the chat it names works, `?kept=<number>`, as JSON, as
    /// the window's Map page is told it:
    /// the project's first, or the one the path names after `api/map/`,
    /// drawn again after a failed index when the path says `again/`
    /// before the name (see [`map_asked`]); or the part of it the query
    /// asks for (see [`crate::map::Part::asked`]).
    pub(super) async fn map(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let Some((name, again)) = map_asked(request.uri().path()) else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        };
        let of = match self.whose(request).await {
            Ok(of) => of,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let part = crate::map::Part::asked(request.uri().query().unwrap_or_default());
        let (asked, drawn) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Map {
                of,
                name,
                again,
                part,
                answer: asked,
            })
            .is_err()
        {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        let Ok(Some(told)) = self.telemetry.waited("map", drawn).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat or project");
        };
        answer(StatusCode::OK, "application/json", told)
    }

    /// The trace the path names after `api/trace/`, of the project
    /// `request` names (see [`Self::whose`]), read and drawn as JSON (see [`crate::contracts::trace::told`]); without the trace when the query
    /// gives the tag of what the page has, `seen=<tag>`, and it is the
    /// same.
    pub(super) async fn trace(&self, request: &Request<Incoming>) -> Response<Body> {
        let (asked_for, _, folder) = match self.named(request, TRACE_API).await {
            Ok(named) => named,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let Asked::Named(name) = asked_for else {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        };
        let seen = text_asked(request, "seen");
        told_as_json(move || {
            serde_json::to_string(&crate::contracts::trace::told(
                &folder,
                &name,
                seen.as_deref(),
            ))
        })
        .await
    }

    /// The contracts of the project `request` names (see
    /// [`Self::whose`]), as JSON, as the window's Map page is told them (see [`crate::contracts::contract::listed`]); or the one the
    /// path names after `api/contract/`, with its evidence (see
    /// [`crate::contracts::contract::told`]), without either when the query's
    /// `seen=<tag>` is the tag still.
    pub(super) async fn contract(&self, request: &Request<Incoming>) -> Response<Body> {
        let (asked_for, _, folder) = match self.named(request, CONTRACT_API).await {
            Ok(named) => named,
            Err((status, why)) => return answer(status, TEXT, why),
        };
        let seen = text_asked(request, "seen");
        told_as_json(move || match asked_for {
            Asked::Listed => serde_json::to_string(&crate::contracts::contract::listed(
                &folder,
                seen.as_deref(),
            )),
            Asked::Named(name) => {
                let told = crate::contracts::contract::told(&folder, &name, seen.as_deref());
                serde_json::to_string(&told)
            }
        })
        .await
    }

    /// What a page asks for under `api` at `request`'s path, whose folder
    /// its query names (see [`Self::whose`]), and that folder; or the
    /// answer to a phone that is not paired, to a path that asks for
    /// nothing of `api`, or to a chat or a project there is none of.
    async fn named(
        &self,
        request: &Request<Incoming>,
        api: &str,
    ) -> Result<(Asked, WhoseFolder, PathBuf), Refused> {
        if !self.paired(request) {
            return Err((StatusCode::UNAUTHORIZED, "Not paired"));
        }
        let Some(asked_for) = named_asked(request.uri().path(), api) else {
            return Err((StatusCode::NOT_FOUND, "Not found"));
        };
        let of = self.whose(request).await?;
        let (asked, folder) = tokio::sync::oneshot::channel();
        if self
            .internal
            .send(Internal::Folder { of, answer: asked })
            .is_err()
        {
            return Err((StatusCode::SERVICE_UNAVAILABLE, "coxd is stopping"));
        }
        let Ok(Some(folder)) = self.telemetry.waited("folder", folder).await else {
            return Err((StatusCode::NOT_FOUND, "No such chat or project"));
        };
        Ok((asked_for, of, folder))
    }

    /// What goes on in every project, as JSON, as the window's Activity
    /// page of the home is told it (see [`activity::told`]), from the
    /// chats as coxd lists them, whether a window is open or not; or, at
    /// `/activity/timeline`, the story of the chat `request` names,
    /// `?kept=<number>` (see [`activity::timeline`]), null when coxd
    /// keeps nothing of it.
    pub(super) async fn activity(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        let of = if request.uri().path() == "/activity/timeline" {
            match self.chat_named(request).await {
                Ok(key) => Some(key),
                Err((status, why)) => return answer(status, TEXT, why),
            }
        } else {
            None
        };
        let Some((told, now)) = self.standing().await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        let read = move || match of {
            None => activity::told(&told, &told.home, &|key| {
                now.iter()
                    .find(|(chat, _)| *chat == key)
                    .map(|(_, now)| now.clone())
            }),
            Some(key) => told
                .chats
                .iter()
                .find(|chat| chat.key == key)
                .and_then(|chat| chat.kept)
                .map_or(serde_json::Value::Null, |chat| {
                    activity::timeline(&told, &activity::Of { chat })
                }),
        };
        match blocking(read).await {
            Ok(told) => answer(StatusCode::OK, "application/json", told.to_string()),
            Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        }
    }
}

/// The Mermaid diagram `source`, as an SVG in the window's colors, or why
/// it cannot be drawn.
pub(super) async fn drawn(source: String) -> Response<Body> {
    // Drawing it reads the system's fonts the first time.
    match tokio::task::spawn_blocking(move || crate::reading::diagram::svg(&source)).await {
        Ok(Ok(svg)) => answer(StatusCode::OK, "image/svg+xml", svg),
        Ok(Err(error)) => answer(StatusCode::UNPROCESSABLE_ENTITY, TEXT, format!("{error:#}")),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// The most lines of what changed the phone is told, in all: the files
/// past them are told by their paths and counts alone, as the window's
/// tab would scroll to them.
pub(super) const MOST_LINES: usize = 4000;

/// What changed, as `diff` says it, as the page is told it: what the
/// files changed since, and each file, with how it changed, the lines it
/// gained and lost, and its lines, but past [`MOST_LINES`], where a file
/// is `cut` instead.
pub(super) fn told_changes(diff: &cox_git::changes::Diff) -> serde_json::Value {
    use cox_git::changes::Kind;
    let mut left = MOST_LINES;
    let files: Vec<_> = diff
        .files
        .iter()
        .map(|file| {
            let cut = file.lines.len() > left;
            let lines: Vec<_> = if cut {
                Vec::new()
            } else {
                left -= file.lines.len();
                file.lines
                    .iter()
                    .map(|line| {
                        let kind = match line.kind {
                            Kind::Stretch => "stretch",
                            Kind::Same => "same",
                            Kind::Added => "added",
                            Kind::Removed => "removed",
                        };
                        serde_json::json!({
                            "kind": kind,
                            "old": line.old,
                            "new": line.new,
                            "text": line.text,
                        })
                    })
                    .collect()
            };
            serde_json::json!({
                "path": file.path,
                "was": file.was,
                "how": file.how.letter().to_string(),
                "binary": file.binary,
                "added": file.added,
                "removed": file.removed,
                "cut": cut,
                "lines": lines,
            })
        })
        .collect();
    serde_json::json!({ "since": diff.since.said(), "files": files })
}

/// The map the phone's Map page asks for at `path`, under [`MAP_API`]:
/// the map's name, if the path names one, and whether to draw it again
/// after a failed index, as the window's stage has them at
/// `cox://api/map[/again]/<name>`; or nothing of a path that is not of
/// a map.
pub(super) fn map_asked(path: &str) -> Option<(Option<String>, bool)> {
    let rest = path.strip_prefix(MAP_API)?;
    if rest.is_empty() {
        return Some((None, false));
    }
    let rest = rest.strip_prefix('/')?;
    let (again, name) = match rest.strip_prefix("again/") {
        Some(name) => (true, name),
        None => (false, rest),
    };
    if name.contains('/') {
        return None;
    }
    let name = (!name.is_empty()).then(|| cox_core::address::percent_decoded(name));
    Some((name, again))
}

/// Where the Map page reads its map, beside itself, at `/map/`.
const MAP_API: &str = "/map/api/map";

/// Where it reads the contracts, and a trace.
pub(super) const CONTRACT_API: &str = "/map/api/contract";

pub(super) const TRACE_API: &str = "/map/api/trace";

/// Where the Contracts page was, which a phone's page open since before
/// the Map page had the contracts still opens.
pub(super) const CONTRACTS: &str = "/contract/";

/// The files of a page of the window's stage, each by its name.
type Files = &'static [(&'static str, &'static [u8])];

/// What the Map page asks for of the contracts or the traces.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// All of them, each glanced at.
    Listed,
    /// The one of this name, drawn.
    Named(String),
}

/// What a page asks for at `path` under `api`, as the window's stage has
/// it at `cox://api/contract[/<name>]` and `cox://api/trace/<name>`;
/// or nothing of a path that is not of `api`.
pub(super) fn named_asked(path: &str, api: &str) -> Option<Asked> {
    let rest = path.strip_prefix(api)?;
    let name = if rest.is_empty() {
        rest
    } else {
        rest.strip_prefix('/')?
    };
    if name.contains('/') {
        return None;
    }
    Some(if name.is_empty() {
        Asked::Listed
    } else {
        Asked::Named(cox_core::address::percent_decoded(name))
    })
}

/// What `read` tells, read off the server's thread, as the JSON a page
/// asked for.
async fn told_as_json(
    read: impl FnOnce() -> serde_json::Result<String> + Send + 'static,
) -> Response<Body> {
    match blocking(read).await {
        Ok(Ok(told)) => answer(StatusCode::OK, "application/json", told),
        Ok(Err(error)) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// What a tool call, or a permission request, `shows`, as the page reads
/// it: its `content`, and the `command` it is of, or null: its `line`, as
/// the agent gave it, to copy, it laid out, as `shown`, and why it runs,
/// as what the agent said it is `about`, or else `said` before it asked.
fn told_shows(shows: &Shows) -> serde_json::Value {
    let command = shows.command.as_ref().map(|(command, folder)| {
        let (about, said) = match &command.why {
            Some(Why::About(about)) => (Some(about), None),
            Some(Why::Said(said)) => (None, Some(said)),
            None => (None, None),
        };
        serde_json::json!({
            "line": command.line,
            "about": about,
            "said": said,
            "shown": command.laid_out(folder),
        })
    });
    serde_json::json!({ "content": shows.content, "command": command })
}

/// The file `file` of the page whose files are `page`, as the window's
/// stage serves it at the page's `cox:` address, and the window's colors beside it, as `theme.css`; the page itself for
/// none. The phone's page shows it in a frame, over the chat.
pub(super) fn framed_page(page: Files, file: &str) -> Response<Body> {
    let file = if file.is_empty() { "index.html" } else { file };
    let mut response = if file == "theme.css" {
        answer(StatusCode::OK, "text/css; charset=utf-8", theme::css())
    } else {
        match page.iter().find(|(at, _)| *at == file) {
            Some((at, bytes)) => answer(StatusCode::OK, kind_of(at), Bytes::from_static(bytes)),
            None => return answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
        }
    };
    frameable(&mut response);
    response
}

/// Sends what opens the Contracts page with `query` to the Map page. The
/// browser keeps the hash, which says the contract as that page had it and
/// is not sent to coxd, so the query says whose it is.
pub(super) fn moved(query: Option<&str>) -> Response<Body> {
    let mut response = answer(StatusCode::SEE_OTHER, TEXT, "Moved");
    let to = format!("/map/?{}&was=contract", query.unwrap_or_default());
    if let Ok(to) = HeaderValue::from_str(&to) {
        response.headers_mut().insert(header::LOCATION, to);
    }
    response
}

/// The icon the human gave the project kept by the number `project`, as
/// the rail draws it, if it has one.
pub(super) fn project_icon(project: &str) -> Response<Body> {
    match crate::project::project_icon::named(project).and_then(|path| std::fs::read(path).ok()) {
        Some(bytes) => answer(StatusCode::OK, "image/png", bytes),
        None => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
    }
}
