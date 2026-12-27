//! The tabs of the stage that show the files of the chat's project: a file
//! as it is written, a Markdown file as the conversation draws replies,
//! and what changed, with the tree and the chooser a file is found by,
//! and the language servers asked what the code means.

pub mod changes;
pub(super) mod chooser;
pub mod code;
pub mod document;
pub mod follow;
pub mod servers;
pub mod tree;
