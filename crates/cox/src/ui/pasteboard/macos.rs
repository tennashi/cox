//! The Mac's pasteboards, read and written by Cox itself: gpui answers
//! the text of one that holds any and never its picture, nor the files
//! copied in the Finder, which come with their names as text.

use std::path::{Path, PathBuf};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypeString,
    NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSString, NSURL};

use super::Held;

/// The types a picture's bytes are read as, by the names the system
/// knows them by, in the order they are looked for. TIFF comes last: a
/// pasteboard that holds a picture in another format answers it as TIFF
/// too, made from it, and the picture as it was copied is the one to
/// take.
const PICTURES: [(&str, image::ImageFormat); 5] = [
    ("public.png", image::ImageFormat::Png),
    ("public.jpeg", image::ImageFormat::Jpeg),
    ("com.compuserve.gif", image::ImageFormat::Gif),
    ("org.webmproject.webp", image::ImageFormat::WebP),
    ("public.tiff", image::ImageFormat::Tiff),
];

/// The pasteboard the human copies to.
pub(super) fn general() -> Retained<NSPasteboard> {
    NSPasteboard::generalPasteboard()
}

/// A pasteboard of a name of its own, which no other app reads.
pub(super) fn of_its_own() -> Retained<NSPasteboard> {
    NSPasteboard::pasteboardWithUniqueName()
}

/// Lets go of `pasteboard`, one [`of_its_own`], which the system keeps
/// until told.
pub(super) fn release(pasteboard: &NSPasteboard) {
    // SAFETY: `releaseGlobally` takes no arguments and answers nothing.
    let (): () = unsafe { msg_send![pasteboard, releaseGlobally] };
}

/// What `pasteboard` holds: the files of its items, its text, and its
/// picture's bytes, as PNG if it has them so.
pub(super) fn read(pasteboard: &NSPasteboard) -> Held {
    // SAFETY: the statics are AppKit's own names of its types.
    let (file_url, string) = unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypeString) };
    let files = pasteboard
        .pasteboardItems()
        .into_iter()
        .flat_map(|items| items.to_vec())
        .filter_map(|item| {
            let url = item.stringForType(file_url)?;
            path_of(&url)
        })
        .collect();
    let text = pasteboard
        .stringForType(string)
        .map(|text| text.to_string());
    let image = PICTURES
        .iter()
        .find_map(|(name, _)| pasteboard.dataForType(&NSString::from_str(name)))
        .map(|data| data.to_vec());
    Held { files, text, image }
}

/// The path of the file `url` names, as a pasteboard writes it: a
/// reference to the file, as the Finder copies one, is followed.
fn path_of(url: &NSString) -> Option<PathBuf> {
    let url = NSURL::URLWithString(url)?;
    let url = url.filePathURL().unwrap_or(url);
    Some(PathBuf::from(url.path()?.to_string()))
}

/// Puts `held` on `pasteboard`, in place of what it held: a file an
/// item, as the Finder copies them, then its text and its picture, the
/// picture as the type its bytes say.
pub(super) fn write(pasteboard: &NSPasteboard, held: &Held) {
    // SAFETY: the statics are AppKit's own names of its types.
    let (file_url, string) = unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypeString) };
    let mut items: Vec<Retained<NSPasteboardItem>> = held
        .files
        .iter()
        .filter_map(|file| {
            let url = url_of(file)?;
            let item = NSPasteboardItem::new();
            item.setString_forType(&url, file_url);
            Some(item)
        })
        .collect();
    if held.text.is_some() || held.image.is_some() {
        let item = NSPasteboardItem::new();
        if let Some(text) = &held.text {
            item.setString_forType(&NSString::from_str(text), string);
        }
        if let Some(image) = &held.image {
            let guessed = image::guess_format(image).ok();
            let (name, _) = PICTURES
                .iter()
                .find(|(_, format)| Some(*format) == guessed)
                .unwrap_or(&PICTURES[0]);
            item.setData_forType(&NSData::with_bytes(image), &NSString::from_str(name));
        }
        items.push(item);
    }
    let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = items
        .into_iter()
        .map(ProtocolObject::from_retained)
        .collect();
    pasteboard.clearContents();
    pasteboard.writeObjects(&NSArray::from_retained_slice(&items));
}

/// The `file:` address of `path`, as a pasteboard writes it.
fn url_of(path: &Path) -> Option<Retained<NSString>> {
    NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?)).absoluteString()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pasteboard of the test's own, let go as the test ends.
    struct Own(Retained<NSPasteboard>);

    impl Own {
        fn holding(held: &Held) -> Self {
            let own = Self(of_its_own());
            write(&own.0, held);
            own
        }
    }

    impl Drop for Own {
        fn drop(&mut self) {
            release(&self.0);
        }
    }

    fn picture(format: image::ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbImage::new(4, 4)
            .write_to(&mut std::io::Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    #[test]
    fn reads_the_files_copied_with_their_names_and_icon() {
        let held = Held {
            files: vec![
                PathBuf::from("/w/a shot.png"),
                PathBuf::from("/w/notes.txt"),
            ],
            text: Some("a shot.png\nnotes.txt".to_owned()),
            image: Some(picture(image::ImageFormat::Tiff)),
        };

        let own = Own::holding(&held);

        assert_eq!(read(&own.0), held);
    }

    #[test]
    fn reads_a_picture_copied_in_each_format() {
        for format in [
            image::ImageFormat::Png,
            image::ImageFormat::Tiff,
            image::ImageFormat::Jpeg,
            image::ImageFormat::Gif,
            image::ImageFormat::WebP,
        ] {
            let held = Held {
                image: Some(picture(format)),
                ..Held::default()
            };

            let own = Own::holding(&held);

            assert!(read(&own.0) == held, "{format:?} is read as it was copied");
        }
    }

    #[test]
    fn reads_text_copied_with_a_picture_of_it_and_text_alone() {
        let both = Held {
            files: Vec::new(),
            text: Some("1\t2".to_owned()),
            image: Some(picture(image::ImageFormat::Png)),
        };
        let words = Held {
            text: Some("words".to_owned()),
            ..Held::default()
        };

        assert_eq!(read(&Own::holding(&both).0), both);
        assert_eq!(read(&Own::holding(&words).0), words);
        assert_eq!(read(&Own::holding(&Held::default()).0), Held::default());
    }
}
