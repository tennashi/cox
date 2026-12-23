//! What the telemetry is told of work one chat's agent hands to another:
//! who a chat is in the tree of chats that opened each other.
//!
//! Nothing here is kept. A [`Role`] is worked out each time it is told,
//! from who opened each chat, which the store keeps, so a coxd that
//! starts again tells a chat as the one before it did.

use crate::telemetry::instruments::OTHER;

/// The chat a tree of chats starts from: the one no agent opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Top {
    /// The standing thread.
    Standing,
    /// A chat the human opened.
    Human,
}

/// Who a chat is, by the top of the tree of chats it is in and how far
/// under it the chat is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The top itself.
    Top(Top),
    /// A chat the top's agent opened.
    Child(Top),
    /// A chat an agent under the top's opened: what a subagent hands on
    /// in its turn is still work the top asked for.
    Below(Top),
    /// A chat this Cox runs for a Cox elsewhere, whose tree is there.
    Guest,
}

impl Role {
    /// Every role a label lists, which is each but [`Self::Guest`].
    pub const EACH: [Self; 6] = [
        Self::Top(Top::Standing),
        Self::Top(Top::Human),
        Self::Child(Top::Standing),
        Self::Below(Top::Standing),
        Self::Child(Top::Human),
        Self::Below(Top::Human),
    ];

    /// The role of a chat `under` chats below `top`: none for the top
    /// itself.
    #[must_use]
    pub const fn under(top: Top, under: usize) -> Self {
        match under {
            0 => Self::Top(top),
            1 => Self::Child(top),
            _ => Self::Below(top),
        }
    }

    /// The role as the label and the attribute `role` say it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Top(Top::Standing) => "standing",
            Self::Top(Top::Human) => "human",
            Self::Child(Top::Standing) => "child_of_standing",
            Self::Below(Top::Standing) => "below_standing",
            Self::Child(Top::Human) => "child_of_human",
            Self::Below(Top::Human) => "below_human",
            Self::Guest => OTHER,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_the_top_of_its_tree_and_how_far_under_it_the_chat_is() {
        let words = |top| [0, 1, 2, 7].map(|under| Role::under(top, under).word());
        assert_eq!(
            words(Top::Standing),
            [
                "standing",
                "child_of_standing",
                "below_standing",
                "below_standing"
            ]
        );
        assert_eq!(
            words(Top::Human),
            ["human", "child_of_human", "below_human", "below_human"]
        );
        assert_eq!(Role::Guest.word(), "other");
    }
}
