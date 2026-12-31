//! What a phone is told of the chats as they change.
//!
//! The page follows the chats on `/events`, a stream of server-sent
//! events, each a [`FromDaemon`] as JSON: the [`FromDaemon::Listing`] of the projects
//! and chats, of which it is told what it reads, whenever that changes,
//! and not what it holds already, which it names by its tag,
//! `&listed=<tag>` (see [`listed`]), the [`FromDaemon::Patch`]es of the
//! chat named by `?kept=<number>`, or of the standing thread, which
//! coxd makes if there was none, for a page that asks for it with
//! `?standing`, all of it first, and the
//! [`FromDaemon::News`] of the chats that come to wait for the human;
//! but for what the conversation's tool calls show, which it asks for on
//! `/content` as the human opens one (see [`for_the_phone`]), and, of a
//! long conversation, for the entries before its last [`TAIL`], which it
//! asks for on `/entries` as the human reads back to them (see
//! [`opened`]), and which a page that holds them already, as it follows
//! the chat again, names on `/events` by the first it holds, `&from=<n>`,
//! to be told from there. The conversation told first has a tag too, and
//! a page that follows the chat again holding just that names it,
//! `&held=<tag>`, to be told, in a word, that it holds it as it is (see
//! [`first_told`]).
//!
//! A page outlives the coxd that served it, as one on a phone's home
//! screen, which has no button to load it again: it would go on as the
//! page of a coxd that tells it otherwise now. So the page says the tag
//! of all its files, and every stream of events tells first, in a word,
//! `{"Page":"<tag>"}`, the tag of the page coxd serves (see
//! [`page_tag`]); a page with another loads itself again, once for a
//! tag, with the line the human was writing.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bytes::Bytes;
use cox_core::diff::Line;
use cox_git::changes::Kind;
use cox_phone_page::{page_tag, tag_of};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Request, Response, StatusCode};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::answers::{Body, answer};
use super::{NOT_PAIRED, Page, chat_asked, listed, number_asked, text_asked};
use crate::chats::chat::conversation::{Content, Entry};
use crate::daemon::Internal;
use crate::daemon::wire::FromDaemon;
use crate::host::telemetry::{Histogram, Telemetry, instruments};
use crate::reading::colors;

impl Page {
    /// The stream of events of a phone that follows the chats, watching
    /// the conversation of the chat `request` names, `?kept=<number>`, if
    /// it names one there is, or that of the standing thread, made if
    /// there was none, when it asks for it, `?standing`.
    pub(super) async fn events(&self, request: &Request<Incoming>) -> Response<Body> {
        if !self.paired(request) {
            return answer(
                StatusCode::UNAUTHORIZED,
                "text/html; charset=utf-8",
                NOT_PAIRED,
            );
        }
        let chat = match chat_asked(request) {
            Some(kept) => self.key_of(kept).await,
            None if text_asked(request, "standing").is_some() => self.standing_key().await,
            None => None,
        };
        let holds = number_asked(request, "from").unwrap_or(usize::MAX);
        let listed = text_asked(request, "listed");
        let held = text_asked(request, "held");
        let id = LAST_PHONE.fetch_add(1, Ordering::Relaxed) + 1;
        let (phone, told) = unbounded_channel();
        let came = self.internal.send(Internal::View { id, phone }).is_ok()
            && self
                .internal
                .send(Internal::ViewChat { id, key: chat })
                .is_ok();
        if !came {
            return answer(
                StatusCode::SERVICE_UNAVAILABLE,
                "text/plain; charset=utf-8",
                "coxd is stopping",
            );
        }
        let events = Events {
            told,
            opened: false,
            holds,
            held,
            listed,
            page: Some(page_tag()),
            gzip: None,
            beat: tokio::time::interval(BEAT),
            id,
            internal: self.internal.clone(),
            telemetry: self.telemetry.clone(),
        };
        let mut response = Response::new(Body::Events(Box::new(events)));
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        );
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

/// How often the stream of events says something, even with nothing to
/// tell, so that what carries it, as `tailscale serve`, keeps it open.
const BEAT: Duration = Duration::from_secs(20);

/// The number of the last phone that followed the chats: one for every
/// page coxd serves, so that a phone of a page that stopped, as it goes,
/// is not taken for one of the page served after.
static LAST_PHONE: AtomicU64 = AtomicU64::new(0);

/// The stream of events a phone follows the chats on, until it goes.
pub(super) struct Events {
    told: UnboundedReceiver<FromDaemon>,
    /// Whether the phone was told the conversation it watches, which the
    /// first patch it is told is of, whole (see [`opened`]).
    opened: bool,
    /// The first place of that conversation the page holds already, as
    /// it follows the chat again, from which it is told it, or
    /// `usize::MAX` when it holds none.
    holds: usize,
    /// The tag of that conversation as the page holds it, when it holds
    /// it as it was first told and no otherwise (see [`first_told`]).
    held: Option<String>,
    /// The tag of the list of projects and chats the page holds, as it
    /// said as it came, or as it was last told here (see [`listed`]).
    listed: Option<String>,
    /// The tag of the page coxd serves, until the phone was told it,
    /// which it is first (see [`page_tag`]).
    page: Option<&'static str>,
    /// What packs the stream with gzip, for a phone that reads it so.
    pub(super) gzip: Option<flate2::write::GzEncoder<Vec<u8>>>,
    beat: tokio::time::Interval,
    id: u64,
    internal: UnboundedSender<Internal>,
    /// Where how large each event is, how long it took to write, and how
    /// many waited behind it goes, if anywhere.
    telemetry: Telemetry,
}

impl Events {
    pub(super) fn poll(&mut self, context: &mut Context<'_>) -> Poll<Option<Bytes>> {
        if let Some(tag) = self.page.take() {
            let event = format!("data: {{\"Page\":\"{tag}\"}}\n\n");
            return Poll::Ready(Some(self.sent(event.as_bytes())));
        }
        while let Poll::Ready(told) = self.told.poll_recv(context) {
            let Some(told) = told else {
                return Poll::Ready(self.ended());
            };
            if let Some(event) = self.told(told) {
                return Poll::Ready(Some(event));
            }
        }
        if self.beat.poll_tick(context).is_ready() {
            return Poll::Ready(Some(self.sent(b": beat\n\n")));
        }
        Poll::Pending
    }

    /// `event` as it goes to the phone: as it is, or packed with gzip, up
    /// to its end, so that a phone that reads the stream so reads the
    /// event whole as it comes, without waiting for the next.
    fn sent(&mut self, event: &[u8]) -> Bytes {
        use std::io::Write as _;
        let Some(gzip) = &mut self.gzip else {
            return Bytes::copy_from_slice(event);
        };
        // What it writes to holds whatever is written.
        let _ = gzip.write_all(event).and_then(|()| gzip.flush());
        Bytes::from(std::mem::take(gzip.get_mut()))
    }

    /// What ends the stream, once: the end of what gzip packed, if it
    /// packed it.
    fn ended(&mut self) -> Option<Bytes> {
        let end = self.gzip.take()?.finish().ok()?;
        Some(Bytes::from(end))
    }

    /// `told` as a server-sent event, a line of JSON, recording what
    /// telling it took; or nothing for a list of the projects and chats
    /// the page holds already, as it reads it (see [`listed`]): most of
    /// the times the window's list changes, as with each thing an agent
    /// spends, the page's does not.
    fn told(&mut self, told: FromDaemon) -> Option<Bytes> {
        let since = Instant::now();
        let waiting = self.told.len();
        let (kind, json) = match told {
            FromDaemon::Listing(listing) => match listed::listed(&listing) {
                Ok((_, tag)) if self.listed.as_ref() == Some(&tag) => return None,
                Ok((json, tag)) => {
                    self.listed = Some(tag);
                    ("listing", Ok(format!(r#"{{"Listing":{json}}}"#)))
                }
                Err(error) => ("listing", Err(error)),
            },
            told => {
                let opens = matches!(told, FromDaemon::Patch { .. }) && !self.opened;
                self.opened |= opens;
                let kind = match &told {
                    FromDaemon::Patch { .. } if opens => "patch_first",
                    FromDaemon::Patch { .. } => "patch",
                    FromDaemon::News { .. } => "news",
                    FromDaemon::Staged {} => "stage",
                    _ => instruments::OTHER,
                };
                let json = for_the_phone(told, opens.then_some(self.holds))
                    .and_then(|told| serde_json::to_string(&told));
                match json {
                    Ok(json) if opens => {
                        let (kind, json) = first_told(&json, self.held.take().as_deref());
                        (kind, Ok(json))
                    }
                    json => (kind, json),
                }
            }
        };
        let json = json.unwrap_or_else(|error| {
            tracing::error!("the phone cannot be told: {error}");
            "null".to_owned()
        });
        let event = format!("data: {json}\n\n");
        self.telemetry.amount(Histogram::SseQueue, waiting, &[]);
        self.telemetry
            .seconds(Histogram::SseEncodeDuration, since, &[kind]);
        let bytes = self.sent(event.as_bytes());
        self.telemetry
            .amount(Histogram::SseEventSize, bytes.len(), &[kind]);
        Some(bytes)
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let _ = self.internal.send(Internal::Unview { id: self.id });
    }
}

/// The conversation a phone opens, written as `json`, as the phone is
/// told it, and the kind of event that is: with a tag of what it says,
/// beside the patch; or, for a page that says it holds what has that tag,
/// `held`, the word that it holds the conversation as it is, and no more.
///
/// A page names the tag only while it holds the conversation as this
/// told it: it lets go of the tag with the next patch, which has none,
/// and as it reads back before what it was told. So what a page that
/// names the tag holds is what coxd would tell it now, when the tags
/// are the same, and what coxd tells it after goes on from there.
fn first_told(json: &str, held: Option<&str>) -> (&'static str, String) {
    let tag = tag_of(json.as_bytes());
    if held == Some(tag.as_str()) {
        return ("patch_held", r#"{"Held":{}}"#.to_owned());
    }
    // `json` is an object, which the tag goes into last.
    let patch = json.strip_suffix('}').unwrap_or(json);
    ("patch_first", format!(r#"{patch},"tag":"{tag}"}}"#))
}

/// `told` as the phone is told it: as the window is, but for what the
/// tool calls of a conversation show, and the permission requests
/// answered, of which it is told only how many things they show, as
/// `shows`, and asks for them on `/content` as the human opens one. In a
/// long chat, what they show, as the files the agent read and what its
/// commands printed, is the most of the conversation, which a phone
/// would wait for, and the human opens few of them.
///
/// The conversation the phone `opens`, of which it is told the whole
/// first, it is told the last of, as [`opened`] says, and where they
/// start, as `from`: `opens` is the first place of it the page holds
/// already, from which it is told it all, or `usize::MAX`. It is told
/// when those entries were said, and of no other.
pub(super) fn for_the_phone(
    told: FromDaemon,
    opens: Option<usize>,
) -> serde_json::Result<serde_json::Value> {
    let FromDaemon::Patch { key, mut patch } = told else {
        return serde_json::to_value(&told);
    };
    let mut entries = std::mem::take(&mut patch.entries);
    let from = opens.map(|holds| {
        let (from, last) = opened(std::mem::take(&mut entries), patch.len, holds);
        entries = last;
        from
    });
    if from.is_some() {
        let told: BTreeSet<usize> = entries.iter().map(|(at, _)| *at).collect();
        patch.times.retain(|(at, _)| told.contains(at));
    }
    let mut value = serde_json::to_value(FromDaemon::Patch { key, patch })?;
    let entries = entries
        .into_iter()
        .map(|(at, entry)| Ok(serde_json::json!([at, told_entry(entry)?])))
        .collect::<serde_json::Result<Vec<_>>>()?;
    value["Patch"]["patch"]["entries"] = entries.into();
    if let Some(from) = from {
        value["Patch"]["patch"]["from"] = from.into();
    }
    Ok(value)
}

/// The most entries of a conversation a phone is told as it opens it,
/// the last: about what it draws first, the last 40 places of it, as
/// many tool calls in a row fold into one. A long chat's thousands of
/// entries, told whole, the phone would wait seconds for, and draw few.
pub(super) const TAIL: usize = 200;

/// Of the `entries` of a conversation that holds `len`, those a phone is
/// told as it opens it, and where the last of them start: the last
/// [`TAIL`], or all from `holds`, the first the page holds already, as
/// it follows the chat again after it read back to there, so that what
/// it holds is told afresh, as it may have changed meanwhile; and,
/// before them, those the page reads all the conversation for, which it
/// would miss: the last line of the human's, the work they close after
/// it, as what the agent showed, and the last of what the agent asked;
/// and the agents the chat switched between.
fn opened(entries: Vec<(usize, Entry)>, len: usize, holds: usize) -> (usize, Vec<(usize, Entry)>) {
    let from = len.saturating_sub(TAIL).min(holds);
    if from == 0 {
        return (0, entries);
    }
    let last = |kind: fn(&Entry) -> bool| entries.iter().rposition(|(_, entry)| kind(entry));
    let human = last(|entry| matches!(entry, Entry::Human(_)));
    let mut read: BTreeSet<usize> = [
        human,
        last(|entry| matches!(entry, Entry::Plan(_))),
        last(|entry| matches!(entry, Entry::Permission { .. })),
        last(|entry| matches!(entry, Entry::Question { .. })),
    ]
    .into_iter()
    .flatten()
    .collect();
    for (place, (_, entry)) in entries.iter().enumerate() {
        let closed = human.is_some_and(|human| place > human)
            && matches!(
                entry,
                Entry::Media { .. }
                    | Entry::Shown { .. }
                    | Entry::MapShown { .. }
                    | Entry::TraceShown { .. }
                    | Entry::ContractShown { .. }
                    | Entry::PlanChanged { .. }
                    | Entry::Checks(_)
                    | Entry::Event { .. }
            );
        if closed || matches!(entry, Entry::Switched { .. }) {
            read.insert(place);
        }
    }
    let entries = entries
        .into_iter()
        .enumerate()
        .filter(|(place, (at, _))| *at >= from || read.contains(place))
        .map(|(_, entry)| entry)
        .collect();
    (from, entries)
}

/// `entry` as the phone is told it (see [`for_the_phone`]).
pub(super) fn told_entry(mut entry: Entry) -> serde_json::Result<serde_json::Value> {
    let asks = matches!(entry, Entry::Permission { chosen: None, .. });
    let content = match &mut entry {
        Entry::ToolCall { content, .. } | Entry::Permission { content, .. } => {
            Some(std::mem::take(content))
        }
        _ => None,
    };
    let mut value = serde_json::to_value(&entry)?;
    let fields = value
        .as_object_mut()
        .and_then(|value| value.values_mut().next())
        .and_then(serde_json::Value::as_object_mut);
    if let (Some(content), Some(fields)) = (content, fields) {
        if asks {
            fields.insert("content".to_owned(), told_content(&content)?);
        } else {
            let shows = content.iter().filter(|one| shows(one)).count();
            fields.remove("content");
            fields.insert("shows".to_owned(), shows.into());
        }
    }
    Ok(value)
}

/// `content`, what a tool call or a permission request shows, as the page
/// reads it: as the window is told it, but for a change to a file, which
/// has, beside its `lines`, the `colors` of each and the `words` that
/// changed within it (see [`colors::of_change`]).
pub(super) fn told_content(content: &[Content]) -> serde_json::Result<serde_json::Value> {
    let told = |one: &Content| {
        let mut told = serde_json::to_value(one)?;
        if let Content::Diff { path, lines } = one {
            let lines = lines.iter().map(|line| match line {
                Line::Same(text) => (Kind::Same, text.as_str()),
                Line::Removed(text) => (Kind::Removed, text.as_str()),
                Line::Added(text) => (Kind::Added, text.as_str()),
                Line::Skipped(_) => (Kind::Stretch, ""),
            });
            let change = colors::of_change(Path::new(path), &lines.collect::<Vec<_>>());
            told["diff"]["colors"] = serde_json::to_value(change.colors)?;
            told["diff"]["words"] = serde_json::to_value(change.words)?;
        }
        Ok(told)
    };
    content.iter().map(told).collect()
}

/// Whether the page shows `content`: what is not blank.
fn shows(content: &Content) -> bool {
    match content {
        Content::Text(text) => !text.trim().is_empty(),
        Content::Diff { .. } => true,
    }
}
