//! A region of the window the human hands a chat, as a screenshot is
//! taken: "▭ region" under a chat's input, for that chat, or
//! [`AddRegionToChat`], for the chat that takes what is handed with a key,
//! lays a sheet over the window, where the human drags a rectangle, and
//! Escape gives up. The region goes to the chat as a picture, with what
//! the parts of the window it covers say of it, as each part marks where
//! it is drawn with [`mark`]: a tab of code the lines in it, a terminal
//! the text of its rows, a page its address and where on the page the
//! region is, an emulator's display or a Mac window where on it, in the
//! pixels the agent's tools take.

mod marks;

use cox_core::entry::{Attachment, Picture};
use gpui::{App, Bounds, KeyBinding, Pixels, Task, Window, actions, point, px, size};

pub use self::marks::{Described, along, described, fenced, forget_marks, mark};

actions!(
    cox,
    [
        /// Lays the sheet over the window to drag a region of it on, for
        /// the chat that takes what is handed with a key: the standing
        /// thread while its float has the keyboard, or else the chat shown.
        AddRegionToChat,
        /// Gives up the region being chosen.
        CancelRegion,
    ]
);

/// The keys of the sheet.
pub const KEY_CONTEXT: &str = "Region";

/// The smallest a region is, each way, in points: a click on the sheet
/// is no region.
const SMALLEST: f32 = 4.;

/// Binds the keys that lay the sheet, and give it up.
pub fn bind_keys(cx: &mut App) {
    // Control-Shift-L hands what is selected off macOS (see
    // `crate::chat::hand`), and Control-Alt-L locks the screen there.
    let keys = if cfg!(target_os = "macos") {
        "cmd-shift-l"
    } else {
        "ctrl-alt-shift-l"
    };
    cx.bind_keys([
        KeyBinding::new(keys, AddRegionToChat, None),
        KeyBinding::new("escape", CancelRegion, Some(KEY_CONTEXT)),
    ]);
}

/// The keys that lay the sheet, as a tooltip names them.
#[must_use]
pub fn keys() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘⇧L"
    } else {
        "Ctrl-Alt-Shift-L"
    }
}

/// The region between `from` and `to`, two corners of it, if it is big
/// enough to be one.
#[must_use]
pub fn between(from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) -> Option<Bounds<Pixels>> {
    let origin = point(from.x.min(to.x), from.y.min(to.y));
    let size = size((from.x - to.x).abs(), (from.y - to.y).abs());
    (size.width >= px(SMALLEST) && size.height >= px(SMALLEST)).then_some(Bounds { origin, size })
}

/// Takes the picture of `region`, in the window's points, as the screen
/// shows it, keeps it, and answers it, with what the parts under it say,
/// `described`, once it is taken: in a while, for the sheet to be gone
/// from the screen first.
pub fn take(
    region: Bounds<Pixels>,
    described: Vec<Described>,
    window: &Window,
    cx: &mut App,
) -> Task<Attachment> {
    let on_screen = Bounds {
        origin: crate::ui::screen::window_bounds(window, cx).origin + region.origin,
        size: region.size,
    };
    let scale = window.scale_factor();
    let background = cx.background_executor().clone();
    cx.spawn(async move |_| {
        background
            .timer(std::time::Duration::from_millis(250))
            .await;
        let kept = background
            .spawn(async move {
                let png = crate::ui::screen::capture(on_screen, scale)?;
                coxd::kept::media::keep_picture(&png).map_err(|unfit| unfit.to_string())
            })
            .await;
        attachment(region, &described, kept)
    })
}

/// What goes to the chat of `region`, in the window's points, under the
/// parts that say `described`: its picture, once `kept`, and what the
/// parts say; or, when the picture could not be taken, what they say and
/// why.
fn attachment(
    region: Bounds<Pixels>,
    described: &[Described],
    kept: Result<Picture, String>,
) -> Attachment {
    let names: Vec<&str> = described.iter().map(|part| part.name.as_str()).collect();
    let label = if names.is_empty() {
        "▭ Region".to_owned()
    } else {
        format!("▭ {}", names.join(", "))
    };
    let (x, y) = (f32::from(region.origin.x), f32::from(region.origin.y));
    let (width, height) = (f32::from(region.size.width), f32::from(region.size.height));
    let (picture, shown) = match kept {
        Ok(picture) => (Some(picture), "the picture after this shows it".to_owned()),
        Err(error) => (None, format!("its picture could not be taken: {error}")),
    };
    let mut text = format!(
        "A region of Cox's window the human chose, {width:.0}×{height:.0} points, \
        {x:.0} across and {y:.0} down from the window's top left corner; {shown}."
    );
    if !described.is_empty() {
        text.push_str(" It covers:");
        for part in described {
            text.push_str("\n\n- ");
            text.push_str(&part.text);
        }
    }
    Attachment {
        label,
        uri: "cox://region".to_owned(),
        text,
        picture,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cox_core::entry::PictureFormat;

    #[test]
    fn a_region_is_between_two_corners_either_way() {
        let region = between(point(px(30.), px(40.)), point(px(10.), px(20.)));
        assert_eq!(
            region,
            Some(Bounds {
                origin: point(px(10.), px(20.)),
                size: size(px(20.), px(20.)),
            })
        );
        assert_eq!(
            between(point(px(10.), px(10.)), point(px(12.), px(40.))),
            None
        );
    }

    #[test]
    fn says_where_the_region_is_and_what_it_covers() {
        let region = Bounds {
            origin: point(px(100.), px(50.)),
            size: size(px(320.), px(80.)),
        };
        let described = [Described {
            name: "main.rs:5-7".to_owned(),
            text: "lines 5-7 of /work/main.rs".to_owned(),
        }];
        let picture = Picture::named([1; 16], PictureFormat::Png, (640, 160));
        let attachment = attachment(region, &described, Ok(picture.clone()));
        assert_eq!(attachment.label, "▭ main.rs:5-7");
        assert_eq!(attachment.picture, Some(picture));
        assert_eq!(
            attachment.text,
            "A region of Cox's window the human chose, 320×80 points, 100 across and 50 down \
            from the window's top left corner; the picture after this shows it. It covers:\
            \n\n- lines 5-7 of /work/main.rs"
        );
    }

    #[test]
    fn a_region_whose_picture_failed_says_why() {
        let region = Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(10.), px(10.)),
        };
        let attachment = attachment(region, &[], Err("no screen".to_owned()));
        assert_eq!(attachment.label, "▭ Region");
        assert_eq!(attachment.picture, None);
        assert!(
            attachment
                .text
                .ends_with("its picture could not be taken: no screen.")
        );
    }
}
