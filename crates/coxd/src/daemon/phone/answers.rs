//! How coxd answers a phone: what an answer holds, what its headers say,
//! and what of it the phone keeps.
//!
//! What coxd answers the phone as text, as the page's files and the map,
//! megabytes of JSON, it packs with gzip for a browser that reads it so
//! (see [`packed`]): over the tailnet, the phone waits for each byte. The
//! stream of events it packs too, event by event, each sent whole as it
//! is told. The page's files it tags by what they hold, so that a phone
//! that holds one as it is, is answered that and no more (see
//! [`tagged`]). The page names its own files by the tag of them all, as
//! `/v/<tag>/main/start.js` (see [`cox_phone_page::versioned`]), and a
//! file asked for by the tag the page has is the phone's to keep without asking again: a start of
//! the page then asks coxd for the page alone, and not once more for each
//! file. A script names the scripts it imports from where it is, so by
//! the same tag. By another tag, a phone is sent on to the file by the
//! tag the page has now (see [`by_tag`]).

use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use cox_core::storage;
use cox_phone_page::{page_tag, tag_of};
use http_body::Frame;
use hyper::header::{self, HeaderValue};
use hyper::{Response, StatusCode};

use super::events::Events;

/// How long a phone keeps a file it asked for by the tag the file has: a
/// year, without asking again, since another file has another tag.
const KEPT_BY_ITS_TAG: &str = "private, max-age=31536000, immutable";

/// Runs `read`, which reads what coxd keeps, on a thread that may wait
/// for it, keeping what lasts where this thread was told to, if it was
/// (see [`storage::keep_on_this_thread`]).
pub(super) async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let data = storage::kept_on_this_thread();
    tokio::task::spawn_blocking(move || {
        if data.is_none() {
            return read();
        }
        storage::keep_on_this_thread(data);
        let read = read();
        storage::keep_on_this_thread(None);
        read
    })
    .await
}

/// What `read` tells, read off the server's thread, as the JSON a page
/// asked for.
pub(super) async fn told_as_json(
    read: impl FnOnce() -> serde_json::Result<String> + Send + 'static,
) -> Response<Body> {
    match blocking(read).await {
        Ok(Ok(told)) => answer(StatusCode::OK, "application/json", told),
        Ok(Err(error)) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, TEXT, error.to_string()),
    }
}

/// The type of the answers in words.
pub(super) const TEXT: &str = "text/plain; charset=utf-8";

/// The type of a file of a page, by the end of its name.
pub(super) fn kind_of(file: &str) -> &'static str {
    match file.rsplit_once('.').map(|(_, end)| end) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// Lets the phone's own page frame `response`, as it shows the Map page
/// over the chat; still no other page.
pub(super) fn frameable(response: &mut Response<Body>) {
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(FRAMED_POLICY),
    );
}

/// The picture or the video shown in a conversation kept as `file`, or
/// the part of it `range` asks for, as a phone's browser asks to play a
/// video.
pub(super) fn media(file: &str, range: Option<&HeaderValue>) -> Response<Body> {
    let Some((path, kind)) = crate::kept::media::kept(file) else {
        return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
    };
    let Ok(bytes) = std::fs::read(path) else {
        return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
    };
    let length = bytes.len();
    let asked = range
        .and_then(|range| range.to_str().ok())
        .and_then(|range| ranged(range, length));
    let mut response = match asked {
        Some((start, end)) => {
            let mut response = answer(
                StatusCode::PARTIAL_CONTENT,
                kind,
                Bytes::from(bytes).slice(start..=end),
            );
            if let Ok(range) = HeaderValue::from_str(&format!("bytes {start}-{end}/{length}")) {
                response.headers_mut().insert(header::CONTENT_RANGE, range);
            }
            response
        }
        None => answer(StatusCode::OK, kind, bytes),
    };
    let headers = response.headers_mut();
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    // What a copy holds never changes: its name is what it holds.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(KEPT_BY_ITS_TAG),
    );
    response
}

/// The first and last byte a `Range` header asks for, of a file of
/// `length` bytes, if it asks for one range Cox serves.
pub(super) fn ranged(range: &str, length: usize) -> Option<(usize, usize)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix: usize = suffix.parse().ok()?;
            (length.checked_sub(suffix.min(length))?, last)
        }
        (start, "") => (start.parse().ok()?, last),
        (start, end) => (start.parse().ok()?, end.parse::<usize>().ok()?.min(last)),
    };
    (start <= end).then_some((start, end))
}

/// Answers a phone that asks for the file at `file` by `tag`, with
/// `asked`, the headers of what it asked: by the tag of the page coxd
/// serves, the file, to keep and not ask for again, since another page
/// has another tag. By any other tag, as a page of a coxd before this
/// one names its files, it is sent on to the file by the tag the page
/// has now, and keeps nothing of that: the scripts of one page then all
/// come from this coxd, and the page loads itself again once it is told
/// the tag (see [`page_tag`]).
pub(super) fn by_tag(asked: &header::HeaderMap, tag: &str, file: &str) -> Response<Body> {
    let Some((kind, holds)) = cox_phone_page::named_by_tag(file) else {
        return kept_nowhere(answer(StatusCode::NOT_FOUND, TEXT, "Not found"));
    };
    if tag != page_tag() {
        let mut response = answer(StatusCode::TEMPORARY_REDIRECT, TEXT, "");
        if let Ok(to) = HeaderValue::from_str(&cox_phone_page::by_tag(file)) {
            response.headers_mut().insert(header::LOCATION, to);
        }
        return kept_nowhere(response);
    }
    let mut response = tagged(asked, None, answer(StatusCode::OK, kind, holds));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(KEPT_BY_ITS_TAG),
    );
    response
}

/// `response`, which a phone is to keep nowhere: what it is answered at a
/// path another coxd answers otherwise.
fn kept_nowhere(mut response: Response<Body>) -> Response<Body> {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// An answer of `status`, holding `text` of the type `kind`.
pub(super) fn answer(
    status: StatusCode,
    kind: &'static str,
    text: impl Into<Bytes>,
) -> Response<Body> {
    let mut response = Response::new(Body::Whole(Some(text.into())));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(PAGE_POLICY),
    );
    response
}

/// `response` with a tag of what it holds, when it is a file whole; or,
/// for a phone that `asked` for it holding what has that tag, the word
/// that what it holds is as it is, with nothing else. A file the phone
/// asked for by its path alone is asked for each time the page starts,
/// since coxd may be another by then. One it asked for by the tag the
/// file has, `version`, as the page names the window's colors (see
/// [`cox_phone_page::versioned`]), it is told to keep and not ask for
/// again; by a tag the file has no more, as a page before the human changed the colors names
/// it, it is answered as by the path alone, so that it keeps nothing
/// under a name that is not the file's.
///
/// The tag is a weak one: the same file packed with gzip goes by it too.
pub(super) fn tagged(
    asked: &header::HeaderMap,
    version: Option<&str>,
    mut response: Response<Body>,
) -> Response<Body> {
    let Body::Whole(Some(holds)) = response.body() else {
        return response;
    };
    if response.status() != StatusCode::OK {
        return response;
    }
    let sum = tag_of(holds);
    let tag = format!("\"{sum}\"");
    let held = asked
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|tags| tags.to_str().ok())
        .flat_map(|tags| tags.split(','))
        .map(str::trim)
        .any(|one| one == "*" || one.strip_prefix("W/").unwrap_or(one) == tag);
    if let Ok(tag) = HeaderValue::from_str(&format!("W/{tag}")) {
        response.headers_mut().insert(header::ETAG, tag);
    }
    if version == Some(sum.as_str()) {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(KEPT_BY_ITS_TAG),
        );
    }
    if held {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        *response.body_mut() = Body::Whole(None);
    }
    response
}

/// Whether the phone that sent `headers` reads an answer packed with
/// gzip, as every browser does.
pub(super) fn accepts_gzip(headers: &header::HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|codings| codings.to_str().ok())
        .flat_map(|codings| codings.split(','))
        .any(|coding| {
            let (name, weight) = coding.split_once(';').unwrap_or((coding, ""));
            let refused = weight
                .trim()
                .strip_prefix("q=")
                .and_then(|weight| weight.trim().parse::<f32>().ok())
                == Some(0.0);
            name.trim().eq_ignore_ascii_case("gzip") && !refused
        })
}

/// The fewest bytes of an answer worth packing.
pub(super) const PACKED_FROM: usize = 1024;

/// `response` packed with gzip, for a phone that reads it so (see
/// [`accepts_gzip`]), when it is text whole, as a page's file or JSON:
/// a map of megabytes, as Cox's own, is a tenth of itself packed, and
/// the phone waits for each byte of it. A picture or a video, packed
/// already, and a part of one go as they are. The stream of events is
/// packed as it is told (see [`Events::sent`]): the list of chats and a
/// conversation's first patch, hundreds of kilobytes each time a chat
/// opens, are a fifth of themselves packed.
pub(super) async fn packed(mut response: Response<Body>) -> Response<Body> {
    if response.status() == StatusCode::OK
        && let Body::Events(events) = response.body_mut()
    {
        events.gzip = Some(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
        return response;
    }
    let text = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| {
            kind.starts_with("text/") || kind.contains("json") || kind == "image/svg+xml"
        });
    if !text
        || response.status() != StatusCode::OK
        || response.headers().contains_key(header::CONTENT_ENCODING)
    {
        return response;
    }
    let Body::Whole(Some(plain)) = response.body() else {
        return response;
    };
    if plain.len() < PACKED_FROM {
        return response;
    }
    let plain = plain.clone();
    // Off the thread coxd answers every phone and window on: megabytes
    // take a tenth of a second.
    let gzip = tokio::task::spawn_blocking(move || {
        use std::io::Write as _;
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&plain)?;
        gzip.finish()
    });
    let Ok(Ok(gzip)) = gzip.await else {
        return response;
    };
    *response.body_mut() = Body::Whole(Some(gzip.into()));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    response
}

/// What the page may do: what the agents write shows as text, so the
/// page runs only its own script, and no page frames it, a page an agent
/// has served included. It draws pictures it holds itself, `blob:`, as those of a
/// tab of the stage it looks at.
pub(super) const PAGE_POLICY: &str = "default-src 'self'; img-src 'self' data: blob:; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'none'";

/// What a page the phone's page frames, as the Map page, may do: as
/// [`PAGE_POLICY`], but framed by the phone's page.
pub(super) const FRAMED_POLICY: &str = "default-src 'self'; img-src 'self' data:; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'self'";

/// What an answer holds: a file whole, or the stream of events.
pub(super) enum Body {
    Whole(Option<Bytes>),
    Events(Box<Events>),
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            Self::Whole(bytes) => Poll::Ready(bytes.take().map(|bytes| Ok(Frame::data(bytes)))),
            Self::Events(events) => events
                .poll(context)
                .map(|bytes| bytes.map(|bytes| Ok(Frame::data(bytes)))),
        }
    }

    fn size_hint(&self) -> http_body::SizeHint {
        match self {
            Self::Whole(bytes) => http_body::SizeHint::with_exact(
                bytes.as_ref().map_or(0, |bytes| bytes.len() as u64),
            ),
            Self::Events(_) => http_body::SizeHint::default(),
        }
    }
}
