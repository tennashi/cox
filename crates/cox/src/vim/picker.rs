//! A part of the window with no cursor of its own, where Vim's keys move
//! a selection over its rows: the rail of projects, the list of chats,
//! and the stage's column of tabs.

use gpui::{Context, FocusHandle, Window};

use super::keymap::Pick;

/// The keyboard's place in a part whose rows Vim's keys pick from.
pub struct Picker {
    pub focus: FocusHandle,
    /// The place of the row selected among the part's rows.
    pub at: usize,
}

impl Picker {
    pub fn new<T>(cx: &mut Context<T>) -> Self {
        Self {
            focus: cx.focus_handle(),
            at: 0,
        }
    }

    /// The place of the row selected among `rows` rows, while the part
    /// has the keyboard.
    #[must_use]
    pub fn picked(&self, rows: usize, window: &Window) -> Option<usize> {
        (rows > 0 && self.focus.is_focused(window)).then(|| self.at.min(rows - 1))
    }

    /// Moves the selection as `pick` says, `count` times, among `rows`
    /// rows.
    pub fn pick(&mut self, pick: Pick, count: usize, rows: usize) {
        self.at = moved(self.at, pick, count, rows);
    }
}

/// Where `pick`, `count` times, moves the selection at `at` among `rows`
/// rows.
#[must_use]
pub fn moved(at: usize, pick: Pick, count: usize, rows: usize) -> usize {
    let last = rows.saturating_sub(1);
    let at = at.min(last);
    match pick {
        Pick::Down => at.saturating_add(count).min(last),
        Pick::Up => at.saturating_sub(count),
        Pick::First => 0,
        Pick::Last => last,
    }
}

#[cfg(test)]
mod tests {
    use super::moved;
    use crate::vim::keymap::Pick;

    #[test]
    fn a_selection_stays_among_the_rows() {
        assert_eq!(moved(0, Pick::Down, 3, 5), 3);
        assert_eq!(moved(3, Pick::Down, 9, 5), 4);
        assert_eq!(moved(4, Pick::Up, 1, 2), 0);
        assert_eq!(moved(0, Pick::Last, 1, 5), 4);
        assert_eq!(moved(4, Pick::First, 1, 5), 0);
        assert_eq!(moved(0, Pick::Down, 1, 0), 0);
    }
}
