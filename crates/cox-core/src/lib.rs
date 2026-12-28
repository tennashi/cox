//! What Cox keeps of the human's work, without GPUI or CEF: the projects,
//! the chats in them, and what each chat showed, for the human to read
//! again once it is closed.
//!
//! - [`entry`] is what a chat's conversation shows, entry by entry, and
//!   [`diff`] the lines a change to a file shows in it.
//! - [`settings`] is what a chat's agent lets the human choose of its
//!   session, such as its model.
//! - [`tabs`] is what is kept of a chat's stage.
//! - [`list`] is a list of which one item is shown, as a stage's tabs
//!   are, and a window's chats.
//! - [`store`] keeps all of it in `SQLite`.
//! - [`peer`] is what two coxds say to each other about a chat that one
//!   runs for the other.
//! - [`moved`] makes what is kept of a folder name where it moved, and
//!   [`folder`] says when a folder is taken.
//! - [`address`] decodes an address's escapes, and [`quit`] is how a
//!   signal, or anything else that cannot quit right away, asks Cox to.
//! - [`secret`] is a secret Cox makes, which whoever holds it is let in
//!   by.
//! - [`stroke`] is a key an agent presses in a window of the Mac, with
//!   the modifiers held.

pub mod address;
pub mod diff;
pub mod entry;
pub mod folder;
pub mod list;
pub mod moved;
pub mod peer;
pub mod quit;
pub mod secret;
pub mod settings;
pub mod store;
pub mod stroke;
pub mod tabs;
