//! What the window and coxd share, without GPUI or CEF: what Cox keeps of
//! the human's work, as the projects, the chats in them, and what each
//! chat showed, for the human to read again once it is closed; where it
//! keeps that; and how Cox looks.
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
//! - [`folder`] says when a folder is taken, and makes what is kept of
//!   one name where it moved.
//! - [`address`] decodes an address's escapes, and [`quit`] is how a
//!   signal, or anything else that cannot quit right away, asks Cox to.
//! - [`storage`] says where this Cox keeps what lasts across its runs,
//!   and [`storage::scratch`] what it keeps only while it runs.
//! - [`secret`] is a secret Cox makes and keeps there, which whoever
//!   holds it is let in by, as a phone and the agents' browser tools.
//! - [`home`] is the human's home directory, and how paths are written
//!   from it.
//! - [`theme`] is how Cox looks, which the window and the page coxd serves
//!   a phone share.
//! - [`stroke`] is a key an agent presses in a window of the Mac, with
//!   the modifiers held.

pub mod address;
pub mod diff;
pub mod entry;
pub mod folder;
pub mod home;
pub mod list;
pub mod peer;
pub mod quit;
pub mod secret;
pub mod settings;
pub mod storage;
pub mod store;
pub mod stroke;
pub mod tabs;
pub mod theme;
