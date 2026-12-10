//! For whom the stage does what it does now, which decides whether it is
//! done in the human's sight: whether the tab it is done on is shown, and
//! takes the keyboard.

/// Who has the stage do what it does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Acting {
    /// The human, at the window.
    #[default]
    Human,
    /// The agent of this chat, showing the human something with Cox's
    /// tools, as a file or a command it runs; or a tab of the chat, which
    /// opens another.
    Shows(u64),
    /// The agent of this chat, driving its pages through the chat's
    /// relay.
    Drives(u64),
}

impl Acting {
    /// The chat `chat` showing the human something, or the human when
    /// `None`.
    pub(super) fn showing(chat: Option<u64>) -> Self {
        chat.map_or(Self::Human, Self::Shows)
    }

    /// The chat whose agent acts, or `None` for the human: whose the tabs
    /// opened now are.
    pub(super) fn chat(self) -> Option<u64> {
        match self {
            Self::Human => None,
            Self::Shows(chat) | Self::Drives(chat) => Some(chat),
        }
    }

    /// Whether what is done is in the human's sight, while `shown` is the
    /// chat shown last of those that work on the stage. What the human
    /// does is. What an agent shows them is if its chat is the one shown,
    /// or none was shown yet. What an agent drives never is: its pages
    /// change behind the tab shown, for the human to look at when they
    /// choose to.
    pub(super) fn in_sight(self, shown: Option<u64>) -> bool {
        match self {
            Self::Human => true,
            Self::Shows(chat) => shown.is_none_or(|shown| shown == chat),
            Self::Drives(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Acting;

    #[test]
    fn an_agent_driving_its_pages_leaves_the_tab_shown_whichever_chat_is_shown() {
        for shown in [None, Some(1), Some(2)] {
            assert!(!Acting::Drives(1).in_sight(shown), "{shown:?}");
        }
    }

    #[test]
    fn what_an_agent_shows_the_human_is_in_sight_while_its_chat_is_shown() {
        assert!(Acting::Shows(1).in_sight(Some(1)));
        assert!(Acting::Shows(1).in_sight(None));
        assert!(!Acting::Shows(1).in_sight(Some(2)));
    }

    #[test]
    fn what_the_human_does_is_in_sight() {
        for shown in [None, Some(1)] {
            assert!(Acting::Human.in_sight(shown), "{shown:?}");
        }
    }

    #[test]
    fn the_tabs_an_agent_opens_are_its_chats_however_it_opens_them() {
        assert_eq!(Acting::Drives(1).chat(), Some(1));
        assert_eq!(Acting::Shows(1).chat(), Some(1));
        assert_eq!(Acting::Human.chat(), None);
        assert_eq!(Acting::showing(Some(1)), Acting::Shows(1));
        assert_eq!(Acting::showing(None), Acting::Human);
    }
}
