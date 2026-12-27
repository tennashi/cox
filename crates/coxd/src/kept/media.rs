//! The pictures and videos shown in the conversations, as screenshots of
//! what an agent made, the files an agent showed on the stage, as a
//! report in Markdown, and the pictures the human hands an agent: Cox
//! keeps a copy of each, in its state (see [`Kept::Media`]), named after
//! what it holds, so that the conversation shows it as it was, on the Mac
//! and on the phone, whatever happens to the file it was shown from.
//!
//! A picture for an agent is kept by [`keep_picture`] alone, which makes
//! it one an agent takes: what formats and sizes those are is said here
//! and nowhere else.
//!
//! A copy is named by the entry that shows it, in the store of the chats.
//! Once nothing names it, as when the human deleted the project it was
//! shown in, coxd takes it away as it starts (see [`sweep`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use cox_core::entry::{MediaKind, Picture, PictureFormat};
use cox_core::store::Store;
use image::{DynamicImage, ImageFormat, ImageReader};
use sha2::{Digest as _, Sha256};

use crate::host::storage::{self, Kept};

/// The most a picture or a video shown may hold.
const MOST: u64 = 100 * 1024 * 1024;

/// The kinds of file shown, by their extensions, each with what it is and
/// its media type.
const KINDS: &[(&str, MediaKind, &str)] = &[
    ("png", MediaKind::Image, "image/png"),
    ("jpg", MediaKind::Image, "image/jpeg"),
    ("jpeg", MediaKind::Image, "image/jpeg"),
    ("gif", MediaKind::Image, "image/gif"),
    ("webp", MediaKind::Image, "image/webp"),
    ("mp4", MediaKind::Video, "video/mp4"),
    ("m4v", MediaKind::Video, "video/mp4"),
    ("mov", MediaKind::Video, "video/quicktime"),
    ("webm", MediaKind::Video, "video/webm"),
];

/// The kinds of text kept of a file an agent showed, by the extension of
/// the copy, each with its media type: Markdown, and any other text.
const TEXTS: &[(&str, &str)] = &[
    ("md", "text/markdown; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
];

/// The most of a file an agent showed that is kept: past it, the file is
/// shown on the stage alone.
const MOST_TEXT: usize = 2 * 1024 * 1024;

/// The longest edge, in pixels, of a picture kept for an agent.
const LONGEST_EDGE: u32 = 2000;

/// The most bytes such a picture holds: under 5 MB once it is base64.
const MOST_BYTES: usize = 3_500_000;

/// The shortest the longest edge of a picture is made to bring it under
/// [`MOST_BYTES`].
const SHORTEST_EDGE: u32 = 256;

/// The most memory reading a picture takes, in bytes.
const MOST_READING: u64 = 512 * 1024 * 1024;

/// How many characters name a copy, before its extension: the start of
/// the SHA-256 of what it holds, in hex.
const NAME: usize = 32;

/// How long a copy that nothing names stays, since it was last kept: a
/// picture the human handed stays unnamed until they send the line it
/// goes with.
const UNNAMED_FOR: Duration = Duration::from_hours(30 * 24);

/// Why bytes were not kept as a picture for an agent, in words for the
/// human.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// They are no picture Cox can read.
    NoPicture,
    /// They hold more than Cox reads, or the picture cannot be made small
    /// enough for an agent.
    TooBig,
    /// The file could not be read, as it says.
    NotRead(String),
    /// The copy could not be written, as it says.
    NotKept(String),
}

impl std::fmt::Display for Unfit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPicture => f.write_str("it is no picture Cox can read"),
            Self::TooBig => f.write_str("it is too big a picture to hand an agent"),
            Self::NotRead(error) => write!(f, "it could not be read: {error}"),
            Self::NotKept(error) => write!(f, "Cox could not keep it: {error}"),
        }
    }
}

impl std::error::Error for Unfit {}

/// A picture or a video kept to show: the name of the copy, and what it
/// is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub file: String,
    pub kind: MediaKind,
    /// Its width and height in pixels, for a picture Cox could read.
    pub size: Option<(u32, u32)>,
}

/// Keeps a copy of the picture or the video at `path` to show in a
/// conversation, in `folder`, or where Cox keeps them, and answers its
/// name and what it is, or why it cannot be shown.
///
/// # Errors
///
/// When the file is of no kind shown, too big, or cannot be read, or the
/// copy cannot be written.
pub fn keep(path: &Path, folder: Option<&Path>) -> Result<Shown, String> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or_default(str::to_ascii_lowercase);
    let Some(&(extension, kind, _)) = KINDS.iter().find(|(known, _, _)| *known == extension) else {
        let known: Vec<&str> = KINDS.iter().map(|(known, _, _)| *known).collect();
        return Err(format!(
            "{} is no picture or video Cox shows: it shows {}",
            path.display(),
            known.join(", ")
        ));
    };
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MOST + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 > MOST {
        return Err(format!(
            "{} holds more than {} MB, as much as Cox shows",
            path.display(),
            MOST / 1024 / 1024
        ));
    }
    let (file, copy) = keep_bytes(&bytes, extension, folder)?;
    let size = match kind {
        MediaKind::Image => image::image_dimensions(&copy).ok(),
        MediaKind::Video => None,
    };
    Ok(Shown { file, kind, size })
}

/// Keeps a copy of `text`, a file an agent showed, Markdown if it is
/// `markdown`, in `folder`, or where Cox keeps them, and answers the
/// copy's name.
///
/// # Errors
///
/// When the text is longer than Cox keeps, or the copy cannot be
/// written.
pub fn keep_text(text: &str, markdown: bool, folder: Option<&Path>) -> Result<String, String> {
    if text.len() > MOST_TEXT {
        return Err(format!(
            "it holds more than {} MB, as much as Cox keeps",
            MOST_TEXT / 1024 / 1024
        ));
    }
    let extension = if markdown { "md" } else { "txt" };
    keep_bytes(text.as_bytes(), extension, folder).map(|(file, _)| file)
}

/// Keeps a copy of `png`, a picture Cox made to show, as the icon an agent
/// proposes for its project, where Cox keeps them, and answers its name.
///
/// # Errors
///
/// When the copy cannot be written.
pub fn keep_png(png: &[u8]) -> Result<String, String> {
    keep_bytes(png, "png", None).map(|(file, _)| file)
}

/// Keeps `bytes` as a picture an agent takes, where Cox keeps them, and
/// answers it.
///
/// What comes back is PNG, JPEG, GIF or WebP, at most [`LONGEST_EDGE`]
/// pixels on its longest edge and [`MOST_BYTES`] long. Bytes already so
/// are kept as they are; others are read, made smaller and written again,
/// an animation as its first frame. The same bytes give the same picture,
/// and keeping them twice writes once. It reads the whole picture, which
/// takes a while: call it off the window's thread.
///
/// # Errors
///
/// When the bytes are no picture, cannot be made small enough, or the
/// copy cannot be written.
pub fn keep_picture(bytes: &[u8]) -> Result<Picture, Unfit> {
    let fitted = fit(bytes)?;
    let folder = storage::path(Kept::Media)
        .ok_or_else(|| Unfit::NotKept("Cox cannot tell where it keeps what lasts".to_owned()))?;
    let picture = Picture::named(digest(&fitted.bytes), fitted.format, fitted.size);
    write_once(&folder, picture.name(), &fitted.bytes).map_err(Unfit::NotKept)?;
    Ok(picture)
}

/// As [`keep_picture`], of the file at `path`.
///
/// # Errors
///
/// As [`keep_picture`], or when the file cannot be read.
pub fn keep_picture_file(path: &Path) -> Result<Picture, Unfit> {
    let file = std::fs::File::open(path).map_err(|error| Unfit::NotRead(error.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MOST + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Unfit::NotRead(error.to_string()))?;
    if bytes.len() as u64 > MOST {
        return Err(Unfit::TooBig);
    }
    keep_picture(&bytes)
}

/// Whether the file at `path` is a picture by its name, one
/// [`keep_picture_file`] may keep: what it holds is told only as it is
/// kept.
#[must_use]
pub fn looks_like_picture(path: &Path) -> bool {
    ImageFormat::from_path(path).is_ok_and(|format| format.reading_enabled())
}

/// Where `picture` is kept and its media type, to send an agent or to
/// draw: `None` only when Cox cannot tell where it keeps what lasts.
#[must_use]
pub fn block_of(picture: &Picture) -> Option<(PathBuf, &'static str)> {
    Some((
        storage::path(Kept::Media)?.join(picture.name()),
        picture.format().mime(),
    ))
}

/// A picture as an agent takes it.
struct Fitted<'a> {
    bytes: Cow<'a, [u8]>,
    format: PictureFormat,
    size: (u32, u32),
}

/// `bytes` as a picture an agent takes: themselves, when they are one
/// already, or else the picture read from them, made smaller and written
/// again.
fn fit(bytes: &[u8]) -> Result<Fitted<'_>, Unfit> {
    let guessed = image::guess_format(bytes).map_err(|_| Unfit::NoPicture)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), guessed);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MOST_READING);
    reader.limits(limits);
    // Read whole even when it goes as it is: one cut short reads as far as
    // its size, and an agent's API refuses the rest.
    let read = reader.decode().map_err(|error| match error {
        image::ImageError::Limits(_) => Unfit::TooBig,
        _ => Unfit::NoPicture,
    })?;
    let size = (read.width(), read.height());
    let taken = match guessed {
        ImageFormat::Png => Some(PictureFormat::Png),
        ImageFormat::Jpeg => Some(PictureFormat::Jpeg),
        ImageFormat::Gif => Some(PictureFormat::Gif),
        ImageFormat::WebP => Some(PictureFormat::Webp),
        _ => None,
    };
    if let Some(format) = taken
        && size.0.max(size.1) <= LONGEST_EDGE
        && bytes.len() <= MOST_BYTES
    {
        return Ok(Fitted {
            bytes: Cow::Borrowed(bytes),
            format,
            size,
        });
    }
    let mut edge = LONGEST_EDGE;
    while edge >= SHORTEST_EDGE {
        let scaled = if read.width().max(read.height()) > edge {
            Cow::Owned(read.resize(edge, edge, image::imageops::FilterType::Lanczos3))
        } else {
            Cow::Borrowed(&read)
        };
        let size = (scaled.width(), scaled.height());
        for format in [PictureFormat::Png, PictureFormat::Jpeg] {
            let written = written(&scaled, format)?;
            if written.len() <= MOST_BYTES {
                return Ok(Fitted {
                    bytes: Cow::Owned(written),
                    format,
                    size,
                });
            }
        }
        edge = edge * 3 / 4;
    }
    Err(Unfit::TooBig)
}

/// `picture` written as PNG, or as JPEG, over white where it is clear,
/// which JPEG cannot be.
fn written(picture: &DynamicImage, format: PictureFormat) -> Result<Vec<u8>, Unfit> {
    let mut bytes = Vec::new();
    let wrote = if format == PictureFormat::Jpeg {
        let mut opaque = picture.to_rgba8();
        for pixel in opaque.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel.0[..3] {
                let over_white = (u16::from(*channel) * alpha + 255 * (255 - alpha)) / 255;
                *channel = u8::try_from(over_white).unwrap_or(u8::MAX);
            }
        }
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
        DynamicImage::ImageRgba8(opaque)
            .into_rgb8()
            .write_with_encoder(encoder)
    } else {
        picture.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
    };
    wrote.map_err(|error| Unfit::NotKept(error.to_string()))?;
    Ok(bytes)
}

/// Keeps `bytes` in `folder`, or where Cox keeps them, named after what
/// they hold, with `extension`, and answers the copy's name and path.
fn keep_bytes(
    bytes: &[u8],
    extension: &str,
    folder: Option<&Path>,
) -> Result<(String, PathBuf), String> {
    let name = digest(bytes).iter().fold(String::new(), |mut name, byte| {
        let _ = write!(name, "{byte:02x}");
        name
    });
    let file = format!("{name}.{extension}");
    let folder = match folder {
        Some(folder) => folder.to_owned(),
        None => storage::path(Kept::Media).ok_or("Cox cannot tell where it keeps what lasts")?,
    };
    let copy = write_once(&folder, &file, bytes)?;
    Ok((file, copy))
}

/// What a copy of `bytes` is named after: the start of their SHA-256.
fn digest(bytes: &[u8]) -> [u8; 16] {
    let mut digest = [0; 16];
    digest.copy_from_slice(&Sha256::digest(bytes)[..16]);
    digest
}

/// Writes `bytes` as `file` in `folder`, unless it is there, and answers
/// where: whole or not at all, since a copy cut short under the name of
/// what it should hold would never be written again.
fn write_once(folder: &Path, file: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let copy = folder.join(file);
    if copy.exists() {
        // Kept anew, for [`sweep`], which may find nothing that names it
        // yet.
        let _ = std::fs::File::open(&copy).and_then(|kept| kept.set_modified(SystemTime::now()));
        return Ok(copy);
    }
    let partial = folder.join(format!(
        ".{file}.{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, &copy))
        .map_err(|error| {
            let _ = std::fs::remove_file(&partial);
            format!("{}: {error}", copy.display())
        })?;
    Ok(copy)
}

/// Where the copy named `file` is kept, if it is a name Cox gives one,
/// and its media type.
#[must_use]
pub fn kept(file: &str) -> Option<(PathBuf, &'static str)> {
    let (name, extension) = file.split_once('.')?;
    let well_named = name.len() == NAME && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    let mime = KINDS
        .iter()
        .find(|(known, _, _)| *known == extension)
        .map(|&(_, _, mime)| mime)
        .or_else(|| {
            TEXTS
                .iter()
                .find(|(known, _)| *known == extension)
                .map(|&(_, mime)| mime)
        })?;
    if !well_named {
        return None;
    }
    Some((storage::path(Kept::Media)?.join(file), mime))
}

/// Takes away the copies that nothing names any more, on a thread of its
/// own, as coxd starts: those kept longer ago than [`UNNAMED_FOR`] whose
/// names are nowhere in the store of the chats, nor in the files of
/// Cox's state beside it.
pub fn sweep() {
    let (Some(folder), Some(store)) = (storage::path(Kept::Media), storage::path(Kept::Chats))
    else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("coxd's media".to_owned())
        .spawn(move || sweep_in(&folder, &store, SystemTime::now()));
    if let Err(error) = spawned {
        tracing::warn!("the copies nothing shows any more stay: {error}");
    }
}

/// Takes away the copies in `folder` that were kept longer than
/// [`UNNAMED_FOR`] before `now`, and that neither `store` nor a JSON file
/// beside it names. None goes unless all of them were read.
fn sweep_in(folder: &Path, store: &Path, now: SystemTime) {
    let mut unnamed = kept_before(folder, now.checked_sub(UNNAMED_FOR).unwrap_or(now));
    if unnamed.is_empty() {
        return;
    }
    let mut read = |text: &[u8]| {
        // A name is as long a run of hex digits as [`NAME`], and a longer
        // run may hold one.
        for run in text
            .split(|byte| !byte.is_ascii_hexdigit())
            .filter(|run| run.len() >= NAME)
        {
            for written in run.windows(NAME) {
                let mut name = [0; NAME];
                name.copy_from_slice(written);
                name.make_ascii_lowercase();
                unnamed.remove(&name);
            }
        }
    };
    if let Err(error) = Store::every_text(store, &mut read) {
        tracing::warn!("the copies nothing shows any more stay: {error:#}");
        return;
    }
    let beside = store
        .parent()
        .and_then(|state| std::fs::read_dir(state).ok());
    for file in beside.into_iter().flatten().filter_map(Result::ok) {
        let file = file.path();
        if file.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        match std::fs::read(&file) {
            Ok(text) => read(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(
                    "the copies nothing shows any more stay: {}: {error}",
                    file.display()
                );
                return;
            }
        }
    }
    let (mut gone, mut held) = (0_u64, 0);
    for copy in unnamed.into_values() {
        let holds = std::fs::metadata(&copy).map_or(0, |metadata| metadata.len());
        match std::fs::remove_file(&copy) {
            Ok(()) => {
                gone += 1;
                held += holds;
            }
            Err(error) => tracing::warn!("{} stays: {error}", copy.display()),
        }
    }
    if gone > 0 {
        tracing::info!(
            "took away {gone} copies nothing shows any more, which held {} KB",
            held >> 10
        );
    }
}

/// The copies in `folder` last kept before `then`, by their names without
/// their extensions.
fn kept_before(folder: &Path, then: SystemTime) -> HashMap<[u8; NAME], PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name();
            let (name, _) = file.to_str()?.split_once('.')?;
            let name: [u8; NAME] = name.as_bytes().try_into().ok()?;
            let well_named = name
                .iter()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
            let old = entry.metadata().ok()?.modified().ok()? < then;
            (well_named && old).then(|| (name, entry.path()))
        })
        .collect()
}

/// The pictures and videos a command shows by printing them as Markdown
/// does, a line `![caption](path)` each, with their captions, if any: how
/// a trigger `by: shell` shows them in the conversation.
#[must_use]
pub fn printed(output: &str) -> Vec<(Option<String>, String)> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim().strip_prefix("![")?;
            let (caption, rest) = line.split_once("](")?;
            let path = rest.strip_suffix(')')?.trim();
            if path.is_empty() {
                return None;
            }
            let caption = Some(caption.trim().to_owned()).filter(|caption| !caption.is_empty());
            Some((caption, path.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    /// Has the copy named `file` be one last kept `ago` before now.
    fn kept_ago(file: &str, ago: Duration) {
        let (copy, _) = kept(file).unwrap();
        std::fs::File::open(copy)
            .unwrap()
            .set_modified(SystemTime::now() - ago)
            .unwrap();
    }

    /// A store of the chats where Cox keeps it, one of whose entries shows
    /// the copy named `file`.
    fn store_that_shows(file: &str) -> PathBuf {
        let path = storage::path(Kept::Chats).unwrap();
        let store = Store::open(&path).unwrap();
        let chat = store.add_chat(None, "A chat").unwrap();
        let entry = cox_core::entry::Entry::Media {
            file: file.to_owned(),
            kind: MediaKind::Image,
            from: "/tmp/shot.png".to_owned(),
            caption: None,
            size: None,
        };
        store.keep_entry(chat, 0, &entry).unwrap();
        path
    }

    #[test]
    fn a_copy_nothing_names_any_more_goes_once_it_was_kept_long_ago() {
        let dir = TempDir::new();
        storage::keep_on_this_thread(Some(dir.join("data")));
        let long = UNNAMED_FOR + Duration::from_hours(1);
        let shown = keep_text("shown in a chat", true, None).unwrap();
        let in_state = keep_text("named by a file of Cox's state", true, None).unwrap();
        let unnamed = keep_text("of a project the human deleted", true, None).unwrap();
        let handed = keep_text("handed just now, not sent yet", true, None).unwrap();
        for file in [&shown, &in_state, &unnamed] {
            kept_ago(file, long);
        }
        let store = store_that_shows(&shown);
        let history = storage::path(Kept::History).unwrap();
        std::fs::write(&history, format!(r#"["cox://api/media/{in_state}"]"#)).unwrap();
        let folder = storage::path(Kept::Media).unwrap();

        sweep_in(&folder, &store, SystemTime::now());

        let stays = |file: &str| kept(file).unwrap().0.is_file();
        assert!(stays(&shown) && stays(&in_state) && stays(&handed));
        assert!(!stays(&unnamed));
    }

    #[test]
    fn no_copy_goes_while_the_store_of_the_chats_cannot_be_read() {
        let dir = TempDir::new();
        storage::keep_on_this_thread(Some(dir.join("data")));
        let unnamed = keep_text("of a project the human deleted", true, None).unwrap();
        kept_ago(&unnamed, UNNAMED_FOR + Duration::from_hours(1));
        let folder = storage::path(Kept::Media).unwrap();

        sweep_in(
            &folder,
            &storage::path(Kept::Chats).unwrap(),
            SystemTime::now(),
        );

        assert!(kept(&unnamed).unwrap().0.is_file());
    }

    #[test]
    fn a_copy_kept_again_counts_as_kept_now() {
        let dir = TempDir::new();
        storage::keep_on_this_thread(Some(dir.join("data")));
        let file = keep_text("handed again", true, None).unwrap();
        kept_ago(&file, UNNAMED_FOR + Duration::from_hours(1));
        let store = store_that_shows("0123456789abcdef0123456789abcdef.png");
        let folder = storage::path(Kept::Media).unwrap();

        assert_eq!(keep_text("handed again", true, None).unwrap(), file);
        sweep_in(&folder, &store, SystemTime::now());

        assert!(kept(&file).unwrap().0.is_file());
    }

    #[test]
    fn keeps_the_text_of_a_file_shown_as_it_was() {
        let scratch = TempDir::new();

        let report = keep_text("# Report\n", true, Some(&scratch)).unwrap();
        let code = keep_text("fn main() {}\n", false, Some(&scratch)).unwrap();

        assert_eq!(Path::new(&report).extension(), Some("md".as_ref()));
        assert_eq!(Path::new(&code).extension(), Some("txt".as_ref()));
        assert_eq!(
            std::fs::read_to_string(scratch.join(&report)).unwrap(),
            "# Report\n"
        );
        assert_eq!(
            keep_text("# Report\n", true, Some(&scratch)).unwrap(),
            report
        );
        assert!(keep_text(&"x".repeat(MOST_TEXT + 1), false, Some(&scratch)).is_err());
        assert!(kept(&report).is_some_and(|(_, mime)| mime.starts_with("text/markdown")));
        assert!(kept(&code).is_some_and(|(_, mime)| mime.starts_with("text/plain")));
        assert!(kept("report.md").is_none());
    }

    #[test]
    fn keeps_a_copy_named_after_what_it_holds() {
        let scratch = TempDir::new();
        let shot = scratch.join("shot.PNG");
        std::fs::write(&shot, b"not really a png").unwrap();
        let folder = scratch.join("kept");

        let kept = keep(&shot, Some(&folder)).unwrap();

        assert_eq!(kept.kind, MediaKind::Image);
        assert_eq!(
            Path::new(&kept.file).extension(),
            Some(std::ffi::OsStr::new("png"))
        );
        assert_eq!(
            std::fs::read(folder.join(&kept.file)).unwrap(),
            b"not really a png"
        );
        assert_eq!(keep(&shot, Some(&folder)).unwrap(), kept);
        let notes = scratch.join("notes.txt");
        std::fs::write(&notes, "text").unwrap();
        assert!(keep(&notes, Some(&folder)).is_err());
        assert_eq!(kept.size, None);
    }

    #[test]
    fn says_how_big_a_picture_is() {
        let scratch = TempDir::new();
        let shot = scratch.join("wide.png");
        image::RgbImage::new(64, 16).save(&shot).unwrap();

        let kept = keep(&shot, Some(&scratch.join("kept"))).unwrap();

        assert_eq!(kept.size, Some((64, 16)));
    }

    /// A picture `width` by `height`, of one colour, as `format` writes it.
    fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30]))
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    /// Keeps what lasts in a folder of the test's own, and answers where
    /// its pictures go.
    fn kept_apart() -> (TempDir, PathBuf) {
        let scratch = TempDir::new();
        storage::keep_on_this_thread(Some(scratch.to_path_buf()));
        let folder = storage::path(Kept::Media).unwrap();
        (scratch, folder)
    }

    #[test]
    fn a_picture_an_agent_takes_is_kept_as_it_is() {
        let (_scratch, folder) = kept_apart();
        for (format, extension, mime) in [
            (ImageFormat::Png, "png", "image/png"),
            (ImageFormat::Jpeg, "jpg", "image/jpeg"),
            (ImageFormat::Gif, "gif", "image/gif"),
            (ImageFormat::WebP, "webp", "image/webp"),
        ] {
            let bytes = picture(12, 8, format);

            let kept = keep_picture(&bytes).unwrap();

            assert_eq!(kept.size(), (12, 8));
            assert_eq!(Path::new(kept.name()).extension(), Some(extension.as_ref()));
            assert_eq!(std::fs::read(folder.join(kept.name())).unwrap(), bytes);
            assert_eq!(block_of(&kept), Some((folder.join(kept.name()), mime)));
            assert_eq!(keep_picture(&bytes).unwrap(), kept);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    }

    #[test]
    fn a_picture_longer_than_an_agent_takes_is_kept_smaller() {
        let (_scratch, folder) = kept_apart();
        let bytes = picture(LONGEST_EDGE * 3, 6, ImageFormat::Png);

        let kept = keep_picture(&bytes).unwrap();

        assert_eq!(kept.size(), (LONGEST_EDGE, 2));
        let copy = folder.join(kept.name());
        assert_eq!(image::image_dimensions(&copy).unwrap(), kept.size());
        assert!(std::fs::metadata(&copy).unwrap().len() <= MOST_BYTES as u64);
    }

    #[test]
    fn a_picture_in_a_format_no_agent_takes_is_kept_as_png() {
        let (_scratch, folder) = kept_apart();
        for format in [ImageFormat::Tiff, ImageFormat::Bmp] {
            let kept = keep_picture(&picture(12, 8, format)).unwrap();

            assert_eq!(kept.format(), PictureFormat::Png);
            assert_eq!(kept.size(), (12, 8));
            let copy = std::fs::read(folder.join(kept.name())).unwrap();
            assert_eq!(image::guess_format(&copy).unwrap(), ImageFormat::Png);
        }
    }

    #[test]
    fn a_picture_too_long_as_png_is_kept_as_jpeg_over_white() {
        // Noise, which PNG cannot make small, half of it clear.
        let mut seed = 1_u32;
        let noisy = image::RgbaImage::from_fn(1200, 1200, |x, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [red, green, blue, _] = seed.to_be_bytes();
            image::Rgba([red, green, blue, if x < 600 { 255 } else { 0 }])
        });
        let mut bytes = Vec::new();
        noisy
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        assert!(bytes.len() > MOST_BYTES);

        let fitted = fit(&bytes).unwrap();

        assert_eq!(fitted.format, PictureFormat::Jpeg);
        assert_eq!(fitted.size, (1200, 1200));
        assert!(fitted.bytes.len() <= MOST_BYTES);
        let read = image::load_from_memory(&fitted.bytes).unwrap().into_rgb8();
        let clear = read.get_pixel(900, 600);
        assert!(clear.0.iter().all(|channel| *channel > 240), "{clear:?}");
    }

    #[test]
    fn what_is_no_picture_is_not_kept() {
        let (_scratch, folder) = kept_apart();
        let whole = picture(64, 64, ImageFormat::Png);

        assert_eq!(keep_picture(b"only words"), Err(Unfit::NoPicture));
        assert_eq!(
            keep_picture(&whole[..whole.len() / 2]),
            Err(Unfit::NoPicture)
        );
        assert_eq!(keep_picture(&[]), Err(Unfit::NoPicture));
        assert!(!folder.exists());
    }

    #[test]
    fn a_file_is_kept_by_what_it_holds_whatever_it_is_named() {
        let (scratch, _folder) = kept_apart();
        let named_wrong = scratch.join("shot.png");
        std::fs::write(&named_wrong, picture(12, 8, ImageFormat::Jpeg)).unwrap();
        let notes = scratch.join("notes.png");
        std::fs::write(&notes, "words").unwrap();

        let kept = keep_picture_file(&named_wrong).unwrap();

        assert_eq!(kept.format(), PictureFormat::Jpeg);
        assert!(looks_like_picture(&notes));
        assert!(looks_like_picture(Path::new("/w/Photo.JPEG")));
        assert!(!looks_like_picture(Path::new("/w/notes.txt")));
        assert!(!looks_like_picture(Path::new("/w/png")));
        assert_eq!(keep_picture_file(&notes), Err(Unfit::NoPicture));
        assert!(matches!(
            keep_picture_file(&scratch.join("gone.png")),
            Err(Unfit::NotRead(_))
        ));
    }

    #[test]
    fn every_format_of_a_picture_for_an_agent_is_a_kind_shown() {
        for format in PictureFormat::ALL {
            assert!(
                KINDS.contains(&(format.extension(), MediaKind::Image, format.mime())),
                "{format:?}"
            );
        }
    }

    #[test]
    fn finds_only_the_names_it_gives() {
        assert!(
            kept("0123456789abcdef0123456789abcdef.mp4")
                .is_some_and(|(_, mime)| mime == "video/mp4")
        );
        assert_eq!(kept("../chats.sqlite"), None);
        assert_eq!(kept("0123456789abcdef0123456789abcdef.sqlite"), None);
        assert_eq!(kept("x/../0123456789abcdef0123456789abcdef.png"), None);
    }

    #[test]
    fn finds_what_a_command_shows_as_markdown_does() {
        assert_eq!(
            printed(
                "built\n![The greeting](shots/greeting.png)\n  ![](demo.mp4)\nnot ![this](x.png) one"
            ),
            [
                (
                    Some("The greeting".to_owned()),
                    "shots/greeting.png".to_owned()
                ),
                (None, "demo.mp4".to_owned()),
            ]
        );
    }
}
