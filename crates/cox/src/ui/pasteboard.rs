//! What the clipboard holds that a chat takes as pictures, in place of
//! pasting text: picture files copied, as in the Finder, or a picture's
//! bytes, as a screenshot. [`held`] reads it once, and [`Held::pictures`]
//! says what of it a chat takes.
//!
//! On a Mac, Cox reads the pasteboard itself (see `pasteboard/macos.rs`), once
//! [`read_the_system`] said so, as the app does when it starts: a test
//! reads gpui's clipboard, which it keeps in memory. [`stage`] puts
//! something where the next [`held`] reads it in place of the human's
//! clipboard, which is left alone: how `cox --inspect paste` hands a chat
//! pictures beside the human.

use std::path::PathBuf;

use gpui::{App, ClipboardEntry, Global};

#[cfg(target_os = "macos")]
mod macos;

/// What the clipboard holds, read once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The files copied, as in the Finder, by their paths.
    pub files: Vec<PathBuf>,
    /// Its text, if it holds any.
    pub text: Option<String>,
    /// A picture's bytes, in whatever format the system gave them.
    pub image: Option<Vec<u8>>,
}

/// Where a picture the human hands a chat comes from, before it is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    /// Bytes from the clipboard.
    Bytes(Vec<u8>),
}

impl Source {
    /// The files at `paths`, as dropped on a chat.
    #[must_use]
    pub fn files(paths: &[PathBuf]) -> Vec<Self> {
        paths.iter().cloned().map(Self::File).collect()
    }
}

impl Held {
    /// What of it a chat takes as pictures, in place of pasting its text.
    ///
    /// The files, all of them, when one of them is a picture by its name:
    /// the chat keeps those that hold one and says which do not. Files of
    /// which none is paste as their names do, though the Finder copies an
    /// icon with them. With no files, its picture, when it came with no
    /// text, or with its address alone, as a browser copies a picture:
    /// text copied with a picture of itself, as from a spreadsheet, is
    /// what the human means to paste.
    #[must_use]
    pub fn pictures(self) -> Vec<Source> {
        if !self.files.is_empty() {
            return if self
                .files
                .iter()
                .any(|file| coxd::kept::media::looks_like_picture(file))
            {
                self.files.into_iter().map(Source::File).collect()
            } else {
                Vec::new()
            };
        }
        match (self.image, self.text) {
            (Some(image), None) => vec![Source::Bytes(image)],
            (Some(image), Some(text)) if is_address(&text) => vec![Source::Bytes(image)],
            _ => Vec::new(),
        }
    }
}

/// Whether `text` is an address and nothing else.
fn is_address(text: &str) -> bool {
    let text = text.trim();
    ["http://", "https://", "file://"]
        .iter()
        .any(|scheme| text.starts_with(scheme))
        && !text.contains(char::is_whitespace)
}

/// That Cox reads the system's clipboard itself, where it can.
struct System;

impl Global for System {}

/// Has [`held`] read the system's clipboard itself from now on, where Cox
/// can: on a Mac.
pub fn read_the_system(cx: &mut App) {
    cx.set_global(System);
}

/// What was [`stage`]d, until it is read: on a Mac, on a pasteboard of a
/// name of its own, so that reading it is reading a pasteboard.
#[cfg(target_os = "macos")]
struct Staged(objc2::rc::Retained<objc2_app_kit::NSPasteboard>);

#[cfg(not(target_os = "macos"))]
struct Staged(Held);

impl Global for Staged {}

/// Puts `held` where the next [`held`] reads it, once, in place of the
/// clipboard, which is left as it is.
#[cfg_attr(
    target_os = "macos",
    expect(
        clippy::needless_pass_by_value,
        reason = "kept as it is where there is no pasteboard to write it on"
    )
)]
pub fn stage(held: Held, cx: &mut App) {
    unstage(cx);
    #[cfg(target_os = "macos")]
    let staged = {
        let pasteboard = macos::of_its_own();
        macos::write(&pasteboard, &held);
        Staged(pasteboard)
    };
    #[cfg(not(target_os = "macos"))]
    let staged = Staged(held);
    cx.set_global(staged);
}

/// Takes what was [`stage`]d and not read, if anything, so that no later
/// paste of the human's reads it. Answers what it held.
pub fn unstage(cx: &mut App) -> Option<Held> {
    if !cx.has_global::<Staged>() {
        return None;
    }
    let Staged(staged) = cx.remove_global::<Staged>();
    #[cfg(target_os = "macos")]
    let staged = {
        let held = macos::read(&staged);
        macos::release(&staged);
        held
    };
    Some(staged)
}

/// Reads what was [`stage`]d, which is taken, or else the clipboard.
pub fn held(cx: &mut App) -> Held {
    if let Some(staged) = unstage(cx) {
        return staged;
    }
    #[cfg(target_os = "macos")]
    if cx.has_global::<System>() {
        return macos::read(&macos::general());
    }
    let mut held = Held::default();
    for entry in cx
        .read_from_clipboard()
        .into_iter()
        .flat_map(gpui::ClipboardItem::into_entries)
    {
        match entry {
            ClipboardEntry::String(text) => {
                held.text.get_or_insert_with(|| text.text().clone());
            }
            ClipboardEntry::Image(image) => {
                held.image.get_or_insert(image.bytes);
            }
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_chat_takes_as_pictures_what_the_human_means_as_pictures() {
        let image = || Some(b"a picture".to_vec());
        let text = |text: &str| Some(text.to_owned());
        let bytes = || vec![Source::Bytes(b"a picture".to_vec())];
        let cases = [
            // A screenshot.
            ((&[][..], None, image()), bytes()),
            // A picture a browser copied, with its address.
            (
                (&[][..], text("https://example.com/cat.png\n"), image()),
                bytes(),
            ),
            ((&[][..], text("file:///tmp/cat.png"), image()), bytes()),
            // Cells of a spreadsheet, copied with a picture of them.
            ((&[][..], text("1\t2\n3\t4"), image()), Vec::new()),
            (
                (&[][..], text("see https://example.com"), image()),
                Vec::new(),
            ),
            ((&[][..], text("words"), None), Vec::new()),
            ((&[][..], None, None), Vec::new()),
            // Files copied in the Finder, with their names and an icon.
            (
                (
                    &["/w/shot.PNG", "/w/notes.txt"][..],
                    text("shot.PNG\nnotes.txt"),
                    image(),
                ),
                Source::files(&files(&["/w/shot.PNG", "/w/notes.txt"])),
            ),
            (
                (&["/w/photo.jpeg"][..], None, None),
                Source::files(&files(&["/w/photo.jpeg"])),
            ),
            (
                (&["/w/notes.txt"][..], text("notes.txt"), image()),
                Vec::new(),
            ),
            ((&["/w/notes.txt"][..], None, image()), Vec::new()),
        ];
        for ((names, text, image), taken) in cases {
            let held = Held {
                files: files(names),
                text,
                image,
            };
            assert_eq!(held.clone().pictures(), taken, "{held:?}");
        }
    }
}
