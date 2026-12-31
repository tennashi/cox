//! What a phone's page posts, for coxd to do.
//!
//! What the human does on the page, as sending a line or answering what the
//! agent asks, it posts to `/act?kept=<number>`, a [`ToDaemon`] as JSON,
//! as the window says it, which coxd does as the window's (see
//! [`done_on_the_page`] for which). A picture the human picks for a line
//! it posts to `/picture?name=<its file's name>`, as the bytes it holds,
//! which coxd keeps as one an agent takes and answers as what hands it,
//! an [`Attachment`] as JSON, for the page to send with the line as it
//! is: the page names no file itself (see [`handed_on_the_page`]).
//!
//! Code the page has the text of alone, as a block in what an agent said,
//! it posts to `/colors`, as `{"path": "src/a.rs", "text": ...}`, or
//! `{"language": "rust", "text": ...}`, and is answered the colors of its
//! lines, as `{"colors": [...]}`, or null of a language the editor does
//! not know (see [`colored`]).
//!
//! From its top, what goes on in every project, it posts to
//! `/activity/resume?kept=<number>` to have a chat whose turn was cut off
//! go on, and to `/activity/fix?kept=<number>`, with the pull request, as
//! `{"repo": ..., "number": ...}`, to have the chat that opened it fix its
//! CI, each a line coxd sends the chat as the human's, as the window's
//! page has it sent, and refused where that page's is (see
//! [`crate::chats::activity::resume`] and [`crate::chats::activity::fix`]).

use std::path::PathBuf;

use bytes::Bytes;
use cox_core::entry::Attachment;
use cox_editor::language::Language;
use hyper::body::Incoming;
use hyper::header;
use hyper::{Request, Response, StatusCode};

use super::answers::{Body, TEXT, answer, blocking, told_as_json};
use super::push::{self, Subscription};
use super::{Page, chat_asked, stage, text_asked};
use crate::chats::activity;
use crate::daemon::Internal;
use crate::daemon::wire::ToDaemon;
use crate::host::telemetry::instruments;
use crate::kept::media::Unfit;
use crate::reading::colors;

impl Page {
    /// Has the chat kept as `kept` go on from where its turn was cut off,
    /// or, with a pull request in `body`, as `{"repo": ..., "number":
    /// ...}`, fix the CI of that pull request, which its agent opened: by
    /// the line the window's Activity page would have it sent, as the
    /// human's, unless that page would send none (see
    /// [`activity::resume`] and [`activity::fix`]).
    async fn say(&self, kept: Option<i64>, body: Option<&[u8]>) -> Response<Body> {
        #[derive(serde::Deserialize)]
        struct Pull {
            repo: String,
            number: u64,
        }
        let pull = match body.map(serde_json::from_slice::<Pull>) {
            None => None,
            Some(Ok(pull)) => Some(pull),
            Some(Err(_)) => return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood"),
        };
        let Some(kept) = kept else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "No chat");
        };
        let Some(key) = self.key_of(kept).await else {
            return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
        };
        let Some((told, _)) = self.standing().await else {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        };
        let (say, refused) = match pull {
            Some(Pull { repo, number }) => (
                activity::fix(&told, &activity::Fix { key, repo, number }),
                "Its CI did not fail, or another chat opened it",
            ),
            None => (
                activity::resume(&told, &activity::Resume { key }),
                "Its turn was not cut off, or it is at work, or asks you something",
            ),
        };
        let Some(say) = say else {
            return answer(StatusCode::CONFLICT, TEXT, refused);
        };
        let message = ToDaemon::Submit {
            key: say.key,
            text: say.text,
            attached: Vec::new(),
            step: say.step,
        };
        if self.internal.send(Internal::Act { message }).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }

    /// Does what the page posted, as `request` says it, from the page
    /// itself: at `/act`, what the human did on it, in the chat the query
    /// names, if it is done in one; at `/activity/resume` and
    /// `/activity/fix`, what its Activity has a chat do (see
    /// [`Self::say`]); at `/push`, where to
    /// push to the phone; at `/push/end`, where to push no more; at
    /// `/picture`, a picture to keep for a line (see [`picture`]); at
    /// `/colors`, code to tell the colors of (see [`colored`]); and at
    /// `/telemetry`, what the page measured of itself, which coxd takes
    /// only while it sends its own (see
    /// [`crate::host::telemetry::Telemetry::report`]).
    pub(super) async fn posted(&self, request: Request<Incoming>) -> Response<Body> {
        if !self.paired(&request) {
            return answer(StatusCode::UNAUTHORIZED, TEXT, "Not paired");
        }
        if !from_the_page(&request) {
            return answer(StatusCode::FORBIDDEN, TEXT, "Not from the page");
        }
        let path = request.uri().path().to_owned();
        let kept = chat_asked(&request);
        // What it names, read before its body is taken.
        let tab = match path.as_str() {
            stage::SERVE => Some(self.tab_asked(&request).await),
            _ => None,
        };
        let reports = path == "/telemetry";
        if reports && !self.telemetry.on() {
            return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
        }
        let client = client_of(request.headers());
        let named = text_asked(&request, "name");
        let (most, too_long) = match path.as_str() {
            "/telemetry" => (MOST_REPORT, "Too long".to_owned()),
            "/picture" => (MOST_PICTURE, Unfit::TooBig.to_string()),
            "/colors" => (MOST_CODE, "Too long".to_owned()),
            _ => (MOST, "Too long".to_owned()),
        };
        let body = http_body_util::Limited::new(request.into_body(), most);
        let Ok(body) = http_body_util::BodyExt::collect(body).await else {
            return answer(StatusCode::PAYLOAD_TOO_LARGE, TEXT, too_long);
        };
        let body = body.to_bytes();
        match path.as_str() {
            "/act" => self.act(kept, &body).await,
            "/picture" => picture(named, body).await,
            "/colors" => colored(&body).await,
            "/activity/resume" => self.say(kept, None).await,
            "/activity/fix" => self.say(kept, Some(&body)).await,
            "/push" => self.subscribe(&body),
            "/push/end" => self.unsubscribe(&body),
            stage::SERVE => match tab {
                Some(Ok((of, tab))) => self.stage_serve(of, tab, &body).await,
                Some(Err((status, why))) => answer(status, TEXT, why),
                None => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
            },
            "/telemetry" => {
                self.telemetry.report(&body, client);
                answer(StatusCode::NO_CONTENT, TEXT, "")
            }
            _ => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
        }
    }

    /// Pushes to the phone where `body` says, a `PushSubscription` as
    /// JSON, from now on.
    fn subscribe(&self, body: &[u8]) -> Response<Body> {
        let Some(pushes) = &self.phones.pushes else {
            return answer(StatusCode::NOT_FOUND, TEXT, "coxd pushes nothing");
        };
        let Ok(subscription) = serde_json::from_slice::<Subscription>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        let service = push::service(&subscription.endpoint);
        match pushes.borrow_mut().subscribe(subscription) {
            Ok(()) => {
                tracing::info!(service, "a phone asked to be told of the chats");
                answer(StatusCode::NO_CONTENT, TEXT, "")
            }
            Err(why) => answer(StatusCode::BAD_REQUEST, TEXT, why),
        }
    }

    /// Pushes no more where `body` says, `{"endpoint": ...}`.
    fn unsubscribe(&self, body: &[u8]) -> Response<Body> {
        #[derive(serde::Deserialize)]
        struct Ended {
            endpoint: String,
        }
        let Some(pushes) = &self.phones.pushes else {
            return answer(StatusCode::NOT_FOUND, TEXT, "coxd pushes nothing");
        };
        let Ok(ended) = serde_json::from_slice::<Ended>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        pushes.borrow_mut().unsubscribe(&ended.endpoint);
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }

    /// Does what the human did on the page, as `body` says it, a
    /// [`ToDaemon`] as JSON, as the window would: only what the page
    /// does, and what it does in a chat, in the chat kept as `kept`,
    /// whichever key the page says.
    async fn act(&self, kept: Option<i64>, body: &[u8]) -> Response<Body> {
        let Ok(mut message) = serde_json::from_slice::<ToDaemon>(body) else {
            return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
        };
        match done_on_the_page(&mut message) {
            None => return answer(StatusCode::FORBIDDEN, TEXT, "Not done from the phone"),
            Some(Done::Apart) => {}
            Some(Done::In(key)) => {
                let Some(kept) = kept else {
                    return answer(StatusCode::BAD_REQUEST, TEXT, "No chat");
                };
                let Some(found) = self.key_of(kept).await else {
                    return answer(StatusCode::NOT_FOUND, TEXT, "No such chat");
                };
                *key = found;
            }
        }
        if self.internal.send(Internal::Act { message }).is_err() {
            return answer(StatusCode::SERVICE_UNAVAILABLE, TEXT, "coxd is stopping");
        }
        answer(StatusCode::NO_CONTENT, TEXT, "")
    }
}

/// How long what the page does may be, as a line sent, at most.
pub(super) const MOST: usize = 256 * 1024;

/// How long a picture the page uploads may be, at most: a photo as a
/// phone's camera writes it, which is some 3 MB at 12 megapixels and
/// some 20 MB at 48 or 50, with room to spare.
/// [`crate::kept::media::keep_picture`] then makes it as small as an agent
/// takes.
const MOST_PICTURE: usize = 32 * 1024 * 1024;

/// How long the code the page asks the colors of may be, at most, as
/// JSON: as much as has colors, and room for what JSON escapes in it.
pub(super) const MOST_CODE: usize = 2 * colors::MOST;

/// How long a report of what the page measured may be, at most: a page
/// reports a few hundred measurements at most, of some thirty bytes each.
pub(super) const MOST_REPORT: usize = 32 * 1024;

/// The kind of phone that sent `headers`, as its browser names itself: a
/// value of [`instruments::CLIENT`], or [`instruments::OTHER`].
fn client_of(headers: &hyper::HeaderMap) -> &'static str {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        .unwrap_or_default();
    if agent.contains("iPhone") || agent.contains("iPad") {
        "ios"
    } else if agent.contains("Android") {
        "android"
    } else {
        instruments::OTHER
    }
}

/// Whether `request` comes from the page itself, and not from another
/// page that the phone's browser, or the Mac's, has open: the page says
/// so in a header of its own, which another page could send only after
/// asking, as browsers have it, and which nothing here answers; and
/// where the browser says which page it comes from, it is this one.
fn from_the_page(request: &Request<Incoming>) -> bool {
    let headers = request.headers();
    let said = headers.get("x-cox").is_some_and(|said| said == "phone");
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok());
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let same_origin = match origin {
        None => true,
        Some(origin) => origin
            .split_once("://")
            .is_some_and(|(_, at)| Some(at) == host),
    };
    said && same_origin
}

/// Keeps the picture `body` holds for the human's next line, and answers
/// what hands it to an agent, an [`Attachment`] as JSON, labelled `name`,
/// as the file the human picked is named, or by its size; or why it is
/// not kept, in words for the human.
async fn picture(name: Option<String>, body: Bytes) -> Response<Body> {
    let kept = match blocking(move || crate::kept::media::keep_picture(&body)).await {
        Ok(kept) => kept,
        Err(error) => Err(Unfit::NotKept(error.to_string())),
    };
    let picture = match kept {
        Ok(picture) => picture,
        Err(unfit) => {
            let status = match unfit {
                Unfit::NoPicture => StatusCode::BAD_REQUEST,
                Unfit::TooBig => StatusCode::PAYLOAD_TOO_LARGE,
                Unfit::NotRead(_) | Unfit::NotKept(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            return answer(status, TEXT, unfit.to_string());
        }
    };
    let label = name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            let (width, height) = picture.size();
            format!("Picture {width}×{height}")
        });
    match serde_json::to_string(&Attachment::picture(label, picture)) {
        Ok(handed) => answer(StatusCode::OK, "application/json", handed),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// The colors of the lines of the code `body` holds, as JSON (see
/// [`colors::of_text`]): of its `text`, in the `language` a block of
/// Markdown names, or in that of a file at `path`, which is a name alone,
/// and no file is read.
async fn colored(body: &[u8]) -> Response<Body> {
    #[derive(serde::Deserialize)]
    struct Code {
        #[serde(flatten)]
        named: Named,
        text: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Named {
        Path(PathBuf),
        Language(String),
    }
    let Ok(Code { named, text }) = serde_json::from_slice(body) else {
        return answer(StatusCode::BAD_REQUEST, TEXT, "Not understood");
    };
    told_as_json(move || {
        let language = match &named {
            Named::Path(path) => Language::of_path(path),
            Named::Language(name) => Language::named(name),
        };
        let colors = colors::of_text(language, &text);
        serde_json::to_string(&serde_json::json!({ "colors": colors }))
    })
    .await
}

/// Whether the page may hand `attachment` with a line: only a picture
/// alone that Cox keeps a copy of, as coxd answers the page one it
/// uploaded (see [`picture`]). What the window hands besides, as the
/// lines of a file, coxd would take from the page unchecked.
fn handed_on_the_page(attachment: &Attachment) -> bool {
    attachment.picture.as_ref().is_some_and(|picture| {
        *attachment == Attachment::picture(attachment.label.clone(), picture.clone())
            && crate::kept::media::block_of(picture).is_some_and(|(copy, _)| copy.is_file())
    })
}

/// What the phone does, as its page does it.
pub(super) enum Done<'a> {
    /// In the chat whose key it holds.
    In(&'a mut u64),
    /// In no chat, as opening one.
    Apart,
}

/// What the phone does in `message`, if it may: what its page does, and
/// nothing of the window's own, as what the stage carried out, or a line
/// with anything handed but what the page hands (see
/// [`handed_on_the_page`]).
pub(super) fn done_on_the_page(message: &mut ToDaemon) -> Option<Done<'_>> {
    match message {
        ToDaemon::Submit { key, attached, .. } => attached
            .iter()
            .all(handed_on_the_page)
            .then_some(Done::In(key)),
        ToDaemon::Choose { key, .. }
        | ToDaemon::AnswerQuestion { key, .. }
        | ToDaemon::TakeBack { key, .. }
        | ToDaemon::Stop { key }
        | ToDaemon::AnswerProposal { key, .. }
        | ToDaemon::AnswerKeep { key, .. }
        | ToDaemon::Set { key, .. }
        | ToDaemon::SwitchAgent { key, .. }
        | ToDaemon::Resolve { key, .. }
        | ToDaemon::Archive { key, .. } => Some(Done::In(key)),
        ToDaemon::NewChat { .. }
        | ToDaemon::NewProjectAside
        | ToDaemon::Unbook { .. }
        | ToDaemon::Habit(_) => Some(Done::Apart),
        _ => None,
    }
}
