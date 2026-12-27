//! A tab of the stage that shows a Markdown file, drawn as the
//! conversation draws replies, for the human to read beside the
//! conversation. The agent opens it with Cox's tool for that (see
//! [`coxd::agent::mcp`]).
//!
//! The tab follows the file as it changes (see [`crate::stage::files::follow`]). The
//! human selects and copies its text
//! as in the conversation, and a click on a link asks for the link to open
//! on the stage.

use std::path::{Path, PathBuf};

use cox_core::entry::Attachment;
use cox_core::tabs::{KeptTab, Lines};
use gpui::{
    App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Task, Window, div, point,
    prelude::*, px, rgb,
};

use crate::chat::region::{self, Described};
use crate::stage::files::follow::{self, Follows};
use crate::stage::files::tree;
use crate::stage::tabs::tab::{Shows, ShowsFile, TabContent};
use crate::ui::markdown::{self, Block};
use crate::ui::text::Reading;
use crate::ui::text::drag::{self, Dragging, Drags};
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::text::selected::{self, Selected};
use crate::ui::text::translation::Written;
use crate::ui::{Copy, LinkClicked};
use crate::vim::search::{Direction, Find};
use crate::vim::{Move, NextEntry, PreviousEntry};
use coxd::host::paths::shortened;
use coxd::host::storage::Stamp;
use coxd::reading::theme::{BORDER, DIM, FAILED};

pub(crate) const KEY_CONTEXT: &str = "Document";

/// How wide the text grows, at most.
const TEXT_WIDTH: f32 = 760.;

/// Binds the keys of the tab.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("secondary-c", Copy, Some(KEY_CONTEXT))]);
}

impl EventEmitter<LinkClicked> for Document {}

pub struct Document {
    /// The file, as an absolute path.
    path: PathBuf,
    text: String,
    blocks: Vec<Block>,
    /// The file's, as the tab last read it, or `None` until the tab
    /// looks at the file.
    stamp: Option<Stamp>,
    /// Why the file could not be read the last time the tab looked, if it
    /// could not.
    unread: Option<String>,
    reading: Reading,
    /// A drag that selects in the text, while the button is held.
    dragging: Dragging,
    scroll: ScrollHandle,
    focus_handle: FocusHandle,
    _follow: Task<()>,
}

impl Document {
    /// A tab showing the file at `path`, an absolute path, which says
    /// `text`.
    pub fn new(path: PathBuf, text: String, cx: &mut Context<Self>) -> Self {
        Self {
            blocks: markdown::parse(&text),
            path,
            text,
            stamp: None,
            unread: None,
            reading: Reading::default(),
            dragging: Dragging::default(),
            scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            _follow: follow::follow(cx),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text shown.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text selected.
    #[must_use]
    pub fn selected_text(&self) -> String {
        self.reading.selected_text()
    }

    /// Shows `text`, which the file says now.
    pub fn show(&mut self, text: String, cx: &mut Context<Self>) {
        // The tab looks at the file again, which may have changed since.
        self.stamp = None;
        self.unread = None;
        self.set_text(text);
        cx.notify();
    }

    fn set_text(&mut self, text: String) {
        if text != self.text {
            self.blocks = markdown::parse(&text);
            self.text = text;
            // What was selected is of pieces of text that are gone.
            self.reading.deselect();
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        window.prevent_default();
        self.reading.press(event);
        if self.reading.selecting() {
            self.dragging.start(event.position);
        }
        cx.notify();
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(url) = self.reading.release(event.position) {
            cx.emit(LinkClicked(url.to_string()));
        }
    }

    /// Scrolls as Vim's keys ask.
    fn move_by_keys(&mut self, motion: &Move, window: &mut Window, cx: &mut Context<Self>) {
        motion.scroll(&self.scroll, window.line_height());
        cx.notify();
    }

    /// Selects the next match of what Vim's `/` or `n` looks for, and
    /// scrolls it into sight.
    fn find_text(&mut self, find: &Find, _: &mut Window, cx: &mut Context<Self>) {
        let found = self.reading.find(&find.text, find.direction);
        self.bring_into_sight(found, cx);
    }

    /// Selects the next block of the document (`]]`), or with nothing
    /// selected the first in sight, and scrolls it into sight.
    fn next_block(&mut self, _: &NextEntry, _: &mut Window, cx: &mut Context<Self>) {
        let found = self.reading.select_piece(Direction::Forward);
        self.bring_into_sight(found, cx);
    }

    /// Selects the block before (`[[`), or with nothing selected the
    /// first in sight, and scrolls it into sight.
    fn previous_block(&mut self, _: &PreviousEntry, _: &mut Window, cx: &mut Context<Self>) {
        let found = self.reading.select_piece(Direction::Backward);
        self.bring_into_sight(found, cx);
    }

    /// Scrolls `at`, where the text selected starts, a third of the way
    /// down, if something was selected.
    fn bring_into_sight(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(at) = at else {
            return;
        };
        let offset = self.scroll.offset();
        let view = self.scroll.bounds();
        let most = self.scroll.max_offset().height;
        let down = at.y - view.origin.y - offset.y - view.size.height / 3.;
        self.scroll
            .set_offset(point(offset.x, -down.clamp(px(0.), most.max(px(0.)))));
        cx.notify();
    }
}

impl Follows for Document {
    fn followed(&self) -> (PathBuf, Option<Stamp>) {
        (self.path.clone(), self.stamp)
    }

    fn looked(&mut self, looked: std::io::Result<(Stamp, String)>, cx: &mut Context<Self>) {
        match looked {
            Ok((stamp, text)) => {
                self.stamp = Some(stamp);
                self.unread = None;
                self.set_text(text);
            }
            Err(error) => self.unread = Some(error.to_string()),
        }
        cx.notify();
    }
}

impl Shows for Document {
    /// The file's name.
    fn title(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    fn kept(&self) -> KeptTab {
        KeptTab::Markdown {
            path: self.path.clone(),
        }
    }
}

impl ShowsFile for Document {
    fn open(_: &Path, path: PathBuf, text: &str, _: Option<Lines>, cx: &mut Context<Self>) -> Self {
        Self::new(path, text.to_owned(), cx)
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn show(&mut self, text: &str, _: Option<Lines>, cx: &mut Context<Self>) {
        self.show(text.to_owned(), cx);
    }

    fn content(this: Entity<Self>) -> TabContent {
        TabContent::Document(this)
    }

    fn of(content: &TabContent) -> Option<&Entity<Self>> {
        match content {
            TabContent::Document(document) => Some(document),
            TabContent::Page { .. }
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Terminal(_)
            | TabContent::Android(_)
            | TabContent::Devices(_)
            | TabContent::MacWindow(_)
            | TabContent::Windows(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_) => None,
        }
    }
}

impl Selected for Document {
    fn chosen_text(&self) -> String {
        self.selected_text()
    }

    fn written(&self) -> Written {
        Written::Markdown
    }

    /// The text selected, with the file it is from.
    fn attachment(&self) -> Option<Attachment> {
        Some(crate::chat::hand::of_file(
            &self.path,
            None,
            self.selected_text(),
        ))
    }
}

impl Focusable for Document {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Document {
    /// What the file is, and the text of it under `over`, a stretch of a
    /// region in the window's points.
    fn described(&self, over: Bounds<Pixels>) -> Described {
        let text = self.reading.text_within(over);
        let shown = if text.trim().is_empty() {
            String::new()
        } else {
            format!(", where it reads:\n\n{}", region::fenced(text.trim()))
        };
        Described {
            name: crate::chat::hand::of_file(&self.path, None, String::new()).label,
            text: format!(
                "the Markdown file {}, drawn as Markdown in a tab{shown}",
                self.path.display()
            ),
        }
    }
}

impl Render for Document {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The frame lays the text out again.
        self.reading.clear();
        let text = self
            .reading
            .writer(0)
            .blocks(&self.blocks)
            .debug_selector(|| "document-text".to_owned());
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_color(rgb(DIM))
            .when(tree::is_folded(cx), |bar| {
                bar.child(tree::unfold_button("unfold-files"))
            })
            .child(
                div()
                    .debug_selector(|| "document-path".to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(shortened(&self.path))),
            )
            .children(self.unread.as_ref().map(|error| {
                div()
                    .flex_shrink_0()
                    .text_color(rgb(FAILED))
                    .child(format!("cannot read: {error}"))
            }));
        div()
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .map(|document| selected::on_actions(document, cx))
            .on_action(cx.listener(Self::move_by_keys))
            .on_action(cx.listener(Self::find_text))
            .on_action(cx.listener(Self::next_block))
            .on_action(cx.listener(Self::previous_block))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("document")
                            .debug_selector(|| "document".to_owned())
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|document, _, window, cx| {
                                    let text = document.selected_text();
                                    let handed = document.attachment();
                                    if crate::ui::text::translation::offer(
                                        &text,
                                        Written::Markdown,
                                        handed,
                                        window,
                                        cx,
                                    ) {
                                        cx.stop_propagation();
                                    }
                                }),
                            )
                            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|document, _, _, _| document.reading.stop()),
                            )
                            .child(div().max_w(px(TEXT_WIDTH)).px_4().py_3().child(text)),
                    )
                    .children(drag::follow(&self.dragging, cx)),
            )
            .child(region::mark({
                let document = cx.weak_entity();
                move |_, over, cx| Some(document.upgrade()?.read(cx).described(over))
            }))
    }
}

impl Drags for Document {
    fn dragging(&mut self) -> &mut Dragging {
        &mut self.dragging
    }

    fn select_to(&mut self, position: Point<Pixels>, _: &mut Context<Self>) -> bool {
        self.reading.drag(position)
    }

    fn scroll_by(&mut self, distance: Pixels, _: &mut Context<Self>) {
        let offset = self.scroll.offset();
        let most = self.scroll.max_offset().height;
        let to = (offset.y - distance).clamp(-most.max(px(0.)), px(0.));
        self.scroll.set_offset(point(offset.x, to));
    }
}
