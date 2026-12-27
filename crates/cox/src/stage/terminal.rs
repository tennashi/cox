//! A tab of the stage that is a terminal: a shell the human types into,
//! or a command the agent runs with Cox's tool for that (see
//! [`coxd::agent::mcp`]), which the human watches run, and can type into too.
//!
//! The terminal is `alacritty_terminal`'s: it runs the program on a
//! pseudoterminal, reads what the program writes on a thread of its own,
//! and keeps the grid of cells that makes. The tab draws the grid, and
//! sends the program the human's keys, the text their input method
//! commits, and what they paste. The wheel scrolls back through what
//! scrolled off, and a drag selects text to copy.
//!
//! A command the agent runs answers, once it ends, what its terminal shows
//! and how it ended. When the agent stops waiting for it, as when the
//! human stops the agent's turn, the command gets an interrupt, as from
//! Control-C.
//!
//! The program, its pseudoterminal and its colors are
//! [`coxd::programs::terminal`]'s, which runs a command with no tab too.
//!
//! - [`keys`] says what the program gets for the human's keys and pastes.
//! - [`grid`] draws the grid.

mod grid;
mod keys;

use std::borrow::Cow;
use std::ops::Range;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event, WindowSize};
use alacritty_terminal::event_loop::{EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Direction as Way};
use alacritty_terminal::index::{Column, Line, Point as Cell, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::search::RegexSearch;
use alacritty_terminal::term::{Term, TermMode};
use cox_core::entry::Attachment;
use cox_core::tabs::KeptTab;
use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, FocusHandle, Focusable, IntoElement,
    KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, Subscription, Task, UTF16Selection, Window, div, point,
    prelude::*, px, rgb,
};
use tokio::sync::oneshot;

use self::grid::{Grid, Laid, whole_cells};
use self::keys::{key_bytes, pasted};
use crate::chat::region::{self, Described};
use crate::stage::look::{self, Looks};
use crate::stage::tabs::tab::Shows;
use crate::ui::Copy;
use crate::ui::input::Paste;
use crate::ui::text::drag::{self, Dragging, Drags};
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::text::selected::{self, Selected};
use crate::ui::text::translation::Written;
use crate::vim::keymap::Motion;
use crate::vim::search::{Direction, Find};
use crate::vim::{Move, Region, Visual};
use coxd::agent::mcp::{Ended, Ran};
use coxd::host::paths::shortened;
use coxd::programs::terminal::colors::color_at;
use coxd::programs::terminal::pty::{Listener, START_SIZE, Size};
use coxd::programs::terminal::{Program, Running, START_CELL, ended_of, text_of};
use coxd::reading::theme::{ACCENT, BORDER, DIM, FAILED};

pub(crate) const KEY_CONTEXT: &str = "Terminal";

/// How often a command the agent runs looks whether the agent still waits
/// for it.
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// Binds the keys of the tab: copying and pasting with the secondary key,
/// which is Command on macOS. Elsewhere it is Control, which the program
/// gets as it does in any terminal, so there Shift goes with it, and the
/// window's own Control keys go to the program too.
pub fn bind_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-c", Copy, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-v", Paste, Some(KEY_CONTEXT)),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-c", Copy, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-v", Paste, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-n", gpui::NoAction, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-t", gpui::NoAction, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-p", gpui::NoAction, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-\\", gpui::NoAction, Some(KEY_CONTEXT)),
    ]);
}

pub struct Terminal {
    program: Program,
    cwd: PathBuf,
    term: Arc<FairMutex<Term<Listener>>>,
    pty: EventLoopSender,
    size: Size,
    window_size: WindowSize,
    laid: Option<Laid>,
    /// What the program calls its terminal, if it said.
    title: Option<String>,
    /// How the program exited, once it did.
    status: Option<ExitStatus>,
    /// How the program ended, once it did.
    ended: Option<Ended>,
    /// Where a command the agent runs answers, until it ends.
    answer: Option<oneshot::Sender<Result<Ran, String>>>,
    /// Text the input method is composing, if any.
    composing: Option<String>,
    /// Lines of a wheel scroll not scrolled yet.
    scrolling: f32,
    /// A drag that selects, while the button is held.
    dragging: Dragging,
    focus_handle: FocusHandle,
    /// Tells Vim's keys when the tab gets the keyboard, once drawn.
    focused: Option<Subscription>,
    /// Who looks at the terminal from away from the window.
    looks: Looks,
    /// Answers the look that waits, once the terminal may answer again.
    answering: Option<Task<()>>,
    /// The program's end of the pseudoterminal, held open while the tab
    /// lasts.
    _held: OwnedFd,
    _events: Task<()>,
    _watch: Option<Task<()>>,
}

impl Terminal {
    /// A tab showing `running`, which answers `answer` once it ends.
    pub fn new(
        running: Running,
        answer: Option<oneshot::Sender<Result<Ran, String>>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let Running {
            program,
            cwd,
            term,
            pty,
            mut events,
            held,
        } = running;
        let heard = cx.spawn(async move |this, cx| {
            while let Some(event) = events.recv().await {
                if this
                    .update(cx, |terminal, cx| terminal.heard(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let watch = answer.is_some().then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(WATCH_EVERY).await;
                    match this.update(cx, |terminal, _| terminal.watch()) {
                        Ok(true) => {}
                        _ => break,
                    }
                }
            })
        });
        Self {
            program,
            cwd,
            term,
            pty,
            size: START_SIZE,
            window_size: START_SIZE.window_size(START_CELL.0, START_CELL.1),
            laid: None,
            title: None,
            status: None,
            ended: None,
            answer,
            composing: None,
            scrolling: 0.,
            dragging: Dragging::default(),
            focus_handle: cx.focus_handle(),
            focused: None,
            looks: Looks::starting(),
            answering: None,
            _held: held,
            _events: heard,
            _watch: watch,
        }
    }

    #[must_use]
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The folder its program started in.
    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// How the program ended, once it did.
    #[must_use]
    pub fn ended(&self) -> Option<Ended> {
        self.ended
    }

    /// What the terminal shows, with what scrolled off, as text: a line
    /// the terminal wrapped is one line.
    #[must_use]
    pub fn text(&self) -> String {
        text_of(&self.term.lock())
    }

    /// The last `count` lines of what the terminal shows, as
    /// [`Self::text`] gives them.
    #[must_use]
    pub fn last_lines(&self, count: usize) -> String {
        let text = self.text();
        let lines: Vec<_> = text.lines().collect();
        lines[lines.len().saturating_sub(count)..].join("\n")
    }

    /// A look from away from the window, which saw the terminal at
    /// `after`, waits from now for it to show something else (see
    /// [`Looks`]).
    pub fn look(&mut self, after: u64, answer: look::Answer, cx: &mut Context<Self>) {
        self.looks.look(after, 0, answer);
        self.answer_look(cx);
    }

    /// Answers the look that waits, if the terminal shows something else
    /// than it saw: now, or once the terminal may answer again.
    fn answer_look(&mut self, cx: &mut Context<Self>) {
        let term = &self.term;
        let wait = self.looks.answer(Instant::now(), || text_of(&term.lock()));
        self.answering = wait.map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, Self::answer_look);
            })
        });
    }

    /// The text selected.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }

    /// How many lines back through what scrolled off the terminal shows.
    #[must_use]
    pub fn scrolled_back(&self) -> usize {
        self.term.lock().grid().display_offset()
    }

    /// Whether it runs a shell the human opened, rather than a command.
    #[must_use]
    pub const fn runs_a_shell(&self) -> bool {
        matches!(self.program, Program::Shell)
    }

    /// What the terminal tells of itself.
    fn heard(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Wakeup => {
                self.looks.changed();
                self.answer_look(cx);
            }
            Event::MouseCursorDirty | Event::CursorBlinkingChange => {}
            Event::Title(title) => self.title = Some(title),
            Event::ResetTitle => self.title = None,
            Event::PtyWrite(text) => self.write(text.into_bytes()),
            Event::ClipboardStore(_, text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            // Programs do not read the clipboard: the default keeps them
            // from asking.
            Event::ClipboardLoad(..) | Event::Bell => return,
            Event::ColorRequest(index, format) => {
                let color = color_at(index, self.term.lock().colors());
                self.write(format(color).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => self.write(format(self.window_size).into_bytes()),
            Event::ChildExit(status) => self.status = Some(status),
            Event::Exit => {
                self.exited();
                cx.emit(Exited);
            }
        }
        cx.notify();
    }

    /// The program ended, and the terminal holds all it wrote.
    fn exited(&mut self) {
        let ended = ended_of(self.status);
        self.ended = Some(ended);
        self.answer(ended);
    }

    /// Answers the agent how its command went, if it waits.
    fn answer(&mut self, ended: Ended) {
        if let Some(answer) = self.answer.take() {
            let output = self.text();
            let _ = answer.send(Ok(Ran { output, ended }));
        }
    }

    /// Looks whether the agent still waits for its command, and interrupts
    /// the command if not. Answers whether to look again.
    fn watch(&mut self) -> bool {
        match &self.answer {
            Some(answer) if answer.is_closed() => {
                self.answer = None;
                self.write(b"\x03".to_vec());
                false
            }
            Some(_) => true,
            None => false,
        }
    }

    /// Sends `bytes` to the program.
    fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let _ = self.pty.send(Msg::Input(bytes.into()));
    }

    /// Sends what the human typed to the program: the terminal shows its
    /// end again, with nothing selected.
    fn type_in(&mut self, bytes: impl Into<Cow<'static, [u8]>>, cx: &mut Context<Self>) {
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.write(bytes);
        cx.notify();
    }

    /// Fits the terminal to `size`, in cells of `cell`.
    fn resize(&mut self, size: Size, cell: gpui::Size<Pixels>) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.window_size = size.window_size(cell.width.into(), cell.height.into());
        self.term.lock().resize(size);
        let _ = self.pty.send(Msg::Resize(self.window_size));
    }

    /// Keeps what the input method composes, and says whether it does.
    fn compose(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        crate::ui::composing::note(cx.entity_id(), text.is_some(), cx);
        self.composing = text;
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // While the input method composes, the keys are its own.
        if self.composing.is_some() {
            return;
        }
        let mode = *self.term.lock().mode();
        if let Some(bytes) = key_bytes(&event.keystroke, mode) {
            self.type_in(bytes, cx);
            cx.stop_propagation();
        }
    }

    /// What the rows of the terminal under `over`, a stretch of a region
    /// in the window's points, say, as the last frame drew them.
    fn described(&self, over: Bounds<Pixels>) -> Option<Described> {
        let laid = self.laid?;
        let term = self.term.lock();
        // A cell is in the region when its middle is, and at least one is.
        let cells = |from: Pixels, to: Pixels, cell: Pixels, most: usize| {
            let first = whole_cells((from / cell).round()).min(most - 1);
            let last = whole_cells((to / cell).round() - 1.).clamp(first, most - 1);
            (first, last)
        };
        let (left, right) = cells(
            over.origin.x - laid.origin.x,
            over.origin.x + over.size.width - laid.origin.x,
            laid.cell.width,
            term.columns(),
        );
        let (top, bottom) = cells(
            over.origin.y - laid.origin.y,
            over.origin.y + over.size.height - laid.origin.y,
            laid.cell.height,
            term.screen_lines(),
        );
        let offset = i32::try_from(term.grid().display_offset()).unwrap_or(0);
        let rows: Vec<String> = (top..=bottom)
            .map(|row| {
                let line = Line(i32::try_from(row).unwrap_or(0) - offset);
                term.bounds_to_string(
                    Cell::new(line, Column(left)),
                    Cell::new(line, Column(right)),
                )
                .trim_end()
                .to_owned()
            })
            .collect();
        drop(term);
        let title = self.title();
        Some(Described {
            text: format!(
                "rows {}-{} and columns {}-{} of the terminal `{title}`, as it shows them:\n\n{}",
                top + 1,
                bottom + 1,
                left + 1,
                right + 1,
                region::fenced(&rows.join("\n"))
            ),
            name: title,
        })
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.type_in(pasted(&text, bracketed), cx);
    }

    /// The cell under `position`, and which half of it.
    fn cell_at(&self, position: Point<Pixels>) -> Option<(Cell, Side)> {
        let laid = self.laid?;
        let x = (position.x - laid.origin.x) / laid.cell.width;
        let y = (position.y - laid.origin.y) / laid.cell.height;
        let term = self.term.lock();
        let column = whole_cells(x).min(term.columns() - 1);
        let line = whole_cells(y).min(term.screen_lines() - 1);
        let line = i32::try_from(line).unwrap_or(0)
            - i32::try_from(term.grid().display_offset()).unwrap_or(0);
        let side = if x.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        Some((Cell::new(Line(line), Column(column)), side))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        crate::vim::typing(Region::Terminal, window, cx);
        let Some((cell, side)) = self.cell_at(event.position) else {
            return;
        };
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3.. => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.term.lock().selection = Some(Selection::new(kind, cell, side));
        self.dragging.start(event.position);
        cx.notify();
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let mut term = self.term.lock();
        // A click with no drag selects nothing.
        if term.selection.as_ref().is_some_and(Selection::is_empty) {
            term.selection = None;
            cx.notify();
        }
    }

    fn scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line = self.laid.map_or(px(START_CELL.1), |laid| laid.cell.height);
        self.scrolling += match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => pixels.y / line,
        };
        let lines = self.scrolling.trunc();
        if lines == 0. {
            return;
        }
        self.scrolling -= lines;
        let lines = whole_lines(lines);
        let mut term = self.term.lock();
        let mode = *term.mode();
        if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // A full-screen program, such as a pager, scrolls itself.
            let key = if lines > 0 { "A" } else { "B" };
            let prefix = if mode.contains(TermMode::APP_CURSOR) {
                "\x1bO"
            } else {
                "\x1b["
            };
            drop(term);
            let times = usize::try_from(lines.unsigned_abs()).unwrap_or(0);
            self.write(format!("{prefix}{key}").repeat(times).into_bytes());
        } else {
            term.scroll_display(Scroll::Delta(lines));
        }
        cx.notify();
    }

    /// Scrolls back through what scrolled off, or forward, as Vim's keys
    /// ask in normal mode.
    fn move_by_keys(&mut self, motion: &Move, _: &mut Window, cx: &mut Context<Self>) {
        let times = i32::try_from(motion.times()).unwrap_or(i32::MAX);
        let mut term = self.term.lock();
        let half = i32::try_from(term.screen_lines() / 2).unwrap_or(1);
        term.scroll_display(match motion.motion {
            Motion::Down => Scroll::Delta(times.saturating_neg()),
            Motion::Up => Scroll::Delta(times),
            Motion::HalfDown => Scroll::Delta(half.saturating_mul(times).saturating_neg()),
            Motion::HalfUp => Scroll::Delta(half.saturating_mul(times)),
            Motion::Top => Scroll::Top,
            Motion::Bottom => Scroll::Bottom,
        });
        drop(term);
        cx.notify();
    }

    /// Selects the next match of the text Vim's `/` or `n` asks for, and
    /// scrolls to it: after the match selected, or else from the top of
    /// what shows, or before it, from the bottom, going round.
    fn find(&mut self, find: &Find, _: &mut Window, cx: &mut Context<Self>) {
        let Ok(mut regex) = RegexSearch::new(&literal(&find.text)) else {
            return;
        };
        let mut term = self.term.lock();
        let selected = term
            .selection
            .as_ref()
            .and_then(|selection| selection.to_range(&term));
        let top = -i32::try_from(term.grid().display_offset()).unwrap_or(0);
        let bottom = top + i32::try_from(term.screen_lines()).unwrap_or(1) - 1;
        let (origin, way, side) = match find.direction {
            Direction::Forward => (
                selected.map_or(Cell::new(Line(top), Column(0)), |range| {
                    range.end.add(&*term, Boundary::None, 1)
                }),
                Way::Right,
                Side::Left,
            ),
            Direction::Backward => (
                selected.map_or(Cell::new(Line(bottom), term.last_column()), |range| {
                    range.start.sub(&*term, Boundary::None, 1)
                }),
                Way::Left,
                Side::Right,
            ),
        };
        if let Some(found) = term.search_next(&mut regex, origin, way, side, None) {
            let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
            selection.update(*found.end(), Side::Right);
            term.selection = Some(selection);
            term.scroll_to_point(*found.start());
        }
        drop(term);
        cx.notify();
    }

    /// Makes the selection whole lines, for Vim's `V`.
    fn select_lines(&mut self, _: &Visual, _: &mut Window, cx: &mut Context<Self>) {
        let mut term = self.term.lock();
        let Some(range) = term
            .selection
            .as_ref()
            .and_then(|selection| selection.to_range(&term))
        else {
            return;
        };
        let mut lines = Selection::new(SelectionType::Lines, range.start, Side::Left);
        lines.update(range.end, Side::Right);
        term.selection = Some(lines);
        drop(term);
        cx.notify();
    }

    fn render_bar(&self) -> impl IntoElement {
        let (what, state) = match &self.program {
            Program::Command(command) => {
                let state = match self.ended {
                    None => ("running".to_owned(), DIM),
                    Some(Ended::Exited(0)) => (Ended::Exited(0).to_string(), ACCENT),
                    Some(ended) => (ended.to_string(), FAILED),
                };
                (
                    format!("$ {}", command.lines().next().unwrap_or_default()),
                    Some(state),
                )
            }
            Program::Shell => {
                let state = self.ended.map(|_| ("exited".to_owned(), DIM));
                (shortened(&self.cwd), state)
            }
        };
        div()
            .flex()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_color(rgb(DIM))
            .child(
                div()
                    .debug_selector(|| "terminal-program".to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(what)),
            )
            .children(state.map(|(state, color)| {
                div()
                    .debug_selector(|| "terminal-state".to_owned())
                    .flex_shrink_0()
                    .text_color(rgb(color))
                    .child(state)
            }))
    }
}

/// A pattern that matches `text` as it is typed.
fn literal(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len());
    for letter in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(letter) {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a wheel scrolls a few lines at a time"
)]
fn whole_lines(lines: f32) -> i32 {
    lines as i32
}

impl Drop for Terminal {
    /// The program goes with its tab: the terminal hangs up on it. A
    /// command the agent waits for answers what it printed so far.
    fn drop(&mut self) {
        self.answer(Ended::Closed);
        let _ = self.pty.send(Msg::Shutdown);
    }
}

impl Shows for Terminal {
    /// The command, or what the shell calls its terminal.
    fn title(&self) -> String {
        match &self.program {
            Program::Command(command) => command.lines().next().unwrap_or_default().to_owned(),
            Program::Shell => self
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| "Terminal".to_owned()),
        }
    }

    fn kept(&self) -> KeptTab {
        KeptTab::Terminal {
            title: self.title(),
        }
    }
}

/// The terminal's program ended.
pub struct Exited;

impl gpui::EventEmitter<Exited> for Terminal {}

impl Selected for Terminal {
    fn chosen_text(&self) -> String {
        self.selected_text().unwrap_or_default()
    }

    /// The text selected, with the terminal it is from, by what it runs.
    fn attachment(&self) -> Option<Attachment> {
        Some(Attachment {
            label: self.title(),
            uri: "cox://terminal".to_owned(),
            text: self.chosen_text(),
            picture: None,
        })
    }
}

impl Focusable for Terminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// What the input method tells the tab, or GPUI itself for plain typing.
/// The program keeps the text, so the tab only remembers what is being
/// composed.
impl EntityInputHandler for Terminal {
    fn text_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self
            .composing
            .as_ref()
            .map_or(0, |text| text.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.composing
            .as_ref()
            .map(|text| 0..text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.compose(None, cx);
        cx.notify();
    }

    /// Final text: typed characters, or a composition the input method
    /// committed.
    fn replace_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compose(None, cx);
        if !text.is_empty() {
            self.type_in(text.as_bytes().to_vec(), cx);
        }
        cx.notify();
    }

    /// Text the input method is still composing.
    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compose((!new_text.is_empty()).then(|| new_text.to_owned()), cx);
        cx.notify();
    }

    /// Where the input method puts its candidate window: at the cursor.
    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let laid = self.laid?;
        let term = self.term.lock();
        let cursor = term.grid().cursor.point;
        let line = cursor.line.0 + i32::try_from(term.grid().display_offset()).unwrap_or(0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "cell counts are far below what f32 keeps exactly"
        )]
        let origin = point(
            laid.cell.width * cursor.column.0 as f32,
            laid.cell.height * line as f32,
        );
        Some(Bounds {
            origin: laid.origin + origin,
            size: laid.cell,
        })
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focused.is_none() {
            self.focused = Some(crate::vim::follow_focus(
                Region::Terminal,
                &self.focus_handle,
                window,
                cx,
            ));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_bar())
            .child(
                div()
                    .id("terminal")
                    .debug_selector(|| "terminal".to_owned())
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.focus_handle)
                    .key_context(KEY_CONTEXT)
                    .on_key_down(cx.listener(Self::key_down))
                    .map(|terminal| selected::on_actions(terminal, cx))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::move_by_keys))
                    .on_action(cx.listener(Self::find))
                    .on_action(cx.listener(Self::select_lines))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|terminal, _, window, cx| {
                            let text = terminal.selected_text().unwrap_or_default();
                            let handed = terminal.attachment();
                            if crate::ui::text::translation::offer(
                                &text,
                                Written::Plain,
                                handed,
                                window,
                                cx,
                            ) {
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_scroll_wheel(cx.listener(Self::scroll))
                    .cursor_text()
                    .child(Grid {
                        terminal: cx.entity(),
                    })
                    .child(region::mark({
                        let terminal = cx.weak_entity();
                        move |_, over, cx| terminal.upgrade()?.read(cx).described(over)
                    }))
                    .children(drag::follow(&self.dragging, cx)),
            )
    }
}

impl Drags for Terminal {
    fn dragging(&mut self) -> &mut Dragging {
        &mut self.dragging
    }

    fn select_to(&mut self, position: Point<Pixels>, _: &mut Context<Self>) -> bool {
        let Some((cell, side)) = self.cell_at(position) else {
            return false;
        };
        let mut term = self.term.lock();
        let was = term
            .selection
            .as_ref()
            .and_then(|selection| selection.to_range(&term));
        let Some(selection) = term.selection.as_mut() else {
            return false;
        };
        selection.update(cell, side);
        term.selection
            .as_ref()
            .and_then(|selection| selection.to_range(&term))
            != was
    }

    fn scroll_by(&mut self, distance: Pixels, _: &mut Context<Self>) {
        let line = self.laid.map_or(px(START_CELL.1), |laid| laid.cell.height);
        let mut term = self.term.lock();
        // A full-screen program, such as a pager, keeps nothing that
        // scrolled off.
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        self.scrolling -= distance / line;
        let lines = self.scrolling.trunc();
        self.scrolling -= lines;
        term.scroll_display(Scroll::Delta(whole_lines(lines)));
    }
}
