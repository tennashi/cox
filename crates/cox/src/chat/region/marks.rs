//! What the parts of the window say of a region over them: each part
//! marks where it is drawn with [`mark`], and says what of it a region
//! covers, as a [`Described`], once the human chose one.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Bounds, IntoElement, Pixels, Styled, canvas, px};

/// What a part of the window says of the region over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Described {
    /// What the chip names the part by, short: `main.rs:5-7`.
    pub name: String,
    /// What the agent is told of it: what the part is, and what of it the
    /// region covers.
    pub text: String,
}

/// What a part, drawn over the first bounds, says of the stretch of the
/// region over it, the second, both in the window's points, if it says
/// anything.
type Describe = Rc<dyn Fn(Bounds<Pixels>, Bounds<Pixels>, &App) -> Option<Described>>;

thread_local! {
    /// Where each part that says what is in a region was drawn in the
    /// last frame, in the order it was drawn.
    static MARKS: RefCell<Vec<(Bounds<Pixels>, Describe)>> = const { RefCell::new(Vec::new()) };
}

/// Forgets where the parts were drawn, as a frame starts drawing them
/// again: the window does, as it draws.
pub fn forget_marks() {
    MARKS.with(|marks| marks.borrow_mut().clear());
}

/// Marks where the element it is put in is drawn, as `describe` says what
/// of it a region covers, given where the element is drawn and the
/// stretch of the region over it: it takes the whole of the element,
/// which has to be `relative`, and draws nothing.
pub fn mark(
    describe: impl Fn(Bounds<Pixels>, Bounds<Pixels>, &App) -> Option<Described> + 'static,
) -> impl IntoElement {
    let describe: Describe = Rc::new(describe);
    canvas(
        move |bounds, _, _| {
            MARKS.with(|marks| marks.borrow_mut().push((bounds, describe)));
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// What the parts the region `region` covers say of it, in the order
/// they were drawn.
#[must_use]
pub fn described(region: Bounds<Pixels>, cx: &App) -> Vec<Described> {
    let marks: Vec<(Bounds<Pixels>, Describe)> = MARKS.with(|marks| marks.borrow().clone());
    marks
        .into_iter()
        .filter_map(|(bounds, describe)| {
            let over = bounds.intersect(&region);
            (over.size.width > px(0.) && over.size.height > px(0.))
                .then(|| describe(bounds, over, cx))
                .flatten()
        })
        .collect()
}

/// `text` in a Markdown code block, fenced with more backticks than any
/// run of them in it.
#[must_use]
pub fn fenced(text: &str) -> String {
    let longest = text
        .split(|letter| letter != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

/// `stretch`, from `start` to `end` along one way, where `whole` is
/// drawn from `from` to `from + along` that way: how far along it, in
/// the picture's `pixels` that way.
#[must_use]
pub fn along(
    (start, end): (Pixels, Pixels),
    (from, length): (Pixels, Pixels),
    pixels: u32,
) -> (u32, u32) {
    let at = |point: Pixels| {
        let across = ((point - from) / length).clamp(0., 1.);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "a picture's pixels fit in u32, and far below what f32 keeps exactly"
        )]
        let pixel = (across * pixels as f32).round() as u32;
        pixel
    };
    (at(start), at(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_is_longer_than_the_backticks_in_it() {
        assert_eq!(fenced("a"), "```\na\n```");
        assert_eq!(fenced("````x"), "`````\n````x\n`````");
    }

    #[test]
    fn a_stretch_is_in_the_picture_s_pixels() {
        assert_eq!(
            along((px(150.), px(250.)), (px(100.), px(400.)), 1200),
            (150, 450)
        );
        // Past the picture, it stops at its edges.
        assert_eq!(
            along((px(50.), px(600.)), (px(100.), px(400.)), 1200),
            (0, 1200)
        );
    }
}
