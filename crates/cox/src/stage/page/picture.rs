//! The browser's picture of the page, painted over the tab, and the
//! human's mouse over it, which goes to the page. The picture arrives
//! from CEF as BGRA pixels whenever the page changes; each frame uploads
//! the newest as a GPUI image and paints it, with the dropdown of a
//! `<select>`, which arrives as a picture of its own, over it where CEF
//! says it goes, and the agent's pointer over both. The human's cursor
//! over it is the one the page asks for, as a pointing hand over a link.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    IntoElement, LayoutId, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    RenderImage, ScrollDelta, ScrollWheelEvent, Style, Window, fill, point, px, relative, rgb,
    size,
};

use super::Page;
use super::keys::modifiers;
use crate::stage::asked::pointer::paint_agent;
use cox_browser::{Cursor, Frame, MouseButton};
use coxd::reading::theme::{CARD_INNER_RADIUS, RAISED};

/// How many logical pixels one line of a wheel scroll moves the page.
const LINE_HEIGHT: f32 = 40.;

impl Page {
    /// Called from paint: tells the browser the stage's size, and picks up
    /// the newest picture.
    fn prepare_frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> Option<Arc<RenderImage>> {
        self.browser.resize(
            whole_pixels(bounds.size.width),
            whole_pixels(bounds.size.height),
            window.scale_factor(),
        );
        if let Some(image) = upload(self.browser.take_frame())
            && let Some(old) = self.image.replace(image)
        {
            window.drop_image(old).ok();
        }
        self.image.clone()
    }

    /// Called from paint: picks up the popup's newest picture, and where
    /// it goes over the stage, while one is open.
    #[expect(
        clippy::cast_precision_loss,
        reason = "pixel counts are far below what f32 keeps exactly"
    )]
    fn prepare_popup(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> Option<(Arc<RenderImage>, Bounds<Pixels>)> {
        let Some(rect) = self.browser.popup() else {
            if let Some(old) = self.popup.take() {
                window.drop_image(old).ok();
            }
            return None;
        };
        if let Some(image) = upload(self.browser.take_popup_frame())
            && let Some(old) = self.popup.replace(image)
        {
            window.drop_image(old).ok();
        }
        let popup = Bounds {
            origin: bounds.origin + point(px(rect.x as f32), px(rect.y as f32)),
            size: size(px(rect.width as f32), px(rect.height as f32)),
        };
        self.popup.clone().map(|image| (image, popup))
    }
}

/// A picture from CEF as a GPUI image. GPUI keeps images as BGRA too, so
/// the bytes go in as they are.
fn upload(frame: Option<Frame>) -> Option<Arc<RenderImage>> {
    let frame = frame?;
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// A position in the window, as a position in the stage in whole logical
/// pixels.
fn in_stage(position: Point<Pixels>, bounds: Bounds<Pixels>) -> (i32, i32) {
    (
        whole_pixels(position.x - bounds.origin.x),
        whole_pixels(position.y - bounds.origin.y),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pixel counts fit in i32; rounding is the point"
)]
fn whole_pixels(pixels: Pixels) -> i32 {
    f32::from(pixels).round() as i32
}

/// Where the picture goes: at its own size from the stage's top left
/// corner, so a picture painted for another size is cut off or leaves a
/// gap rather than being stretched.
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel counts are far below what f32 keeps exactly"
)]
fn image_bounds(image: &RenderImage, bounds: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    let painted = image.size(0);
    Bounds {
        origin: bounds.origin,
        size: size(
            px(painted.width.0 as f32 / scale),
            px(painted.height.0 as f32 / scale),
        ),
    }
}

fn button(button: gpui::MouseButton) -> Option<MouseButton> {
    match button {
        gpui::MouseButton::Left => Some(MouseButton::Left),
        gpui::MouseButton::Middle => Some(MouseButton::Middle),
        gpui::MouseButton::Right => Some(MouseButton::Right),
        gpui::MouseButton::Navigate(_) => None,
    }
}

/// The bit a button has among those pressed on the page.
const fn bit(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => 1,
        MouseButton::Middle => 2,
        MouseButton::Right => 4,
    }
}

fn clicks(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// The cursor GPUI draws for the one the page asks for.
fn cursor_style(cursor: Cursor) -> CursorStyle {
    match cursor {
        Cursor::Arrow => CursorStyle::Arrow,
        Cursor::Hand => CursorStyle::PointingHand,
        Cursor::Text => CursorStyle::IBeam,
        Cursor::VerticalText => CursorStyle::IBeamCursorForVerticalLayout,
        Cursor::Crosshair => CursorStyle::Crosshair,
        Cursor::Grab => CursorStyle::OpenHand,
        Cursor::Grabbing => CursorStyle::ClosedHand,
        Cursor::ResizeLeftRight => CursorStyle::ResizeLeftRight,
        Cursor::ResizeUpDown => CursorStyle::ResizeUpDown,
        Cursor::ResizeUpLeftDownRight => CursorStyle::ResizeUpLeftDownRight,
        Cursor::ResizeUpRightDownLeft => CursorStyle::ResizeUpRightDownLeft,
        Cursor::ResizeColumn => CursorStyle::ResizeColumn,
        Cursor::ResizeRow => CursorStyle::ResizeRow,
        Cursor::NotAllowed => CursorStyle::OperationNotAllowed,
        Cursor::ContextMenu => CursorStyle::ContextualMenu,
        Cursor::Copy => CursorStyle::DragCopy,
        Cursor::Link => CursorStyle::DragLink,
        Cursor::None => CursorStyle::None,
    }
}

/// Paints the browser's picture and sends mouse events over it to the page.
pub(super) struct Picture {
    pub(super) page: Entity<Page>,
}

impl Picture {
    /// Paints the page, the popup over it, and the agent's pointer over
    /// both.
    fn paint_page(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (image, popup, look) = self.page.update(cx, |page, _| {
            page.origin = bounds.origin;
            (
                page.prepare_frame(bounds, window),
                page.prepare_popup(bounds, window),
                page.look.clone(),
            )
        });
        // The page fills the stage's card to its foot, so its corners
        // there are round as the card's are.
        let corners = Corners {
            bottom_left: px(CARD_INNER_RADIUS),
            bottom_right: px(CARD_INNER_RADIUS),
            ..Corners::default()
        };
        window.paint_quad(fill(bounds, rgb(RAISED)).corner_radii(corners));
        if let Some(image) = image {
            let at = image_bounds(&image, bounds, window.scale_factor());
            window.paint_image(at, corners, image, 0, false).ok();
        }
        if let Some((image, popup)) = popup {
            window
                .paint_image(popup, Corners::default(), image, 0, false)
                .ok();
        }
        if let Some(look) = look {
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                paint_agent(&look, bounds, window);
            });
            if look.next_change.is_zero() {
                window.request_animation_frame();
            }
        }
    }
}

/// Sends the page the buttons pressed over its picture, at `bounds` and
/// `hitbox`, with the moves of the mouse over it, and, of a press that
/// began on it, the moves and the release wherever they are.
fn hear_buttons(
    bounds: Bounds<Pixels>,
    hitbox: &Hitbox,
    focus_handle: gpui::FocusHandle,
    browser: &cox_browser::Browser,
    pressed: Rc<Cell<u8>>,
    window: &mut Window,
) {
    let hovered = hitbox.clone();
    let target = browser.clone();
    let held = Rc::clone(&pressed);
    window.on_mouse_event(
        move |event: &MouseDownEvent, phase: DispatchPhase, window, _| {
            if !phase.bubble() || !hovered.is_hovered(window) {
                return;
            }
            // The page has to have the keyboard before the click
            // reaches it, for the field it lands in to show its caret:
            // the focus of the window moves only on the next frame.
            window.focus(&focus_handle);
            target.focus();
            if let Some(button) = button(event.button) {
                held.set(held.get() | bit(button));
                let (x, y) = in_stage(event.position, bounds);
                target.mouse_down(
                    x,
                    y,
                    button,
                    clicks(event.click_count),
                    modifiers(event.modifiers),
                );
            }
        },
    );

    // A button let go anywhere ends a press that began on the page;
    // one pressed on what lies over the page, or beside it, was never
    // the page's.
    let target = browser.clone();
    let held = Rc::clone(&pressed);
    window.on_mouse_event(move |event: &MouseUpEvent, phase: DispatchPhase, _, _| {
        if !phase.bubble() {
            return;
        }
        if let Some(button) = button(event.button) {
            if held.get() & bit(button) == 0 {
                return;
            }
            held.set(held.get() & !bit(button));
            let (x, y) = in_stage(event.position, bounds);
            target.mouse_up(
                x,
                y,
                button,
                clicks(event.click_count),
                modifiers(event.modifiers),
            );
        }
    });

    let hovered = hitbox.clone();
    let target = browser.clone();
    let held = pressed;
    window.on_mouse_event(
        move |event: &MouseMoveEvent, phase: DispatchPhase, window, _| {
            // Moves outside the stage matter only while dragging from it.
            if event.pressed_button.is_none() {
                // A release the window never heard of, as one outside it.
                held.set(0);
            }
            if !phase.bubble() || (!hovered.is_hovered(window) && held.get() == 0) {
                return;
            }
            let (x, y) = in_stage(event.position, bounds);
            let pressed = event.pressed_button.and_then(button);
            target.mouse_move(x, y, pressed, modifiers(event.modifiers));
        },
    );
}

impl IntoElement for Picture {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Picture {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus_handle, browser, pressed) = {
            let page = self.page.read(cx);
            (
                page.focus_handle.clone(),
                page.browser.clone(),
                Rc::clone(&page.pressed),
            )
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.page.clone()),
            cx,
        );

        self.paint_page(bounds, window, cx);
        window.set_cursor_style(cursor_style(browser.cursor()), hitbox);
        // The page draws its next picture as the window draws this frame,
        // and, while it is lively, at every frame after (see
        // `cox_browser`'s `frames`).
        browser.begin_frame();
        if browser.is_lively() {
            window.request_animation_frame();
        }

        hear_buttons(bounds, hitbox, focus_handle, &browser, pressed, window);

        let hovered = hitbox.clone();
        window.on_mouse_event(
            move |event: &ScrollWheelEvent, phase: DispatchPhase, window, _| {
                if !phase.bubble() || !hovered.should_handle_scroll(window) {
                    return;
                }
                let delta = match event.delta {
                    ScrollDelta::Pixels(delta) => delta,
                    ScrollDelta::Lines(lines) => {
                        point(px(lines.x * LINE_HEIGHT), px(lines.y * LINE_HEIGHT))
                    }
                };
                let (x, y) = in_stage(event.position, bounds);
                browser.wheel(
                    x,
                    y,
                    f32::from(delta.x),
                    f32::from(delta.y),
                    modifiers(event.modifiers),
                );
            },
        );
    }
}
