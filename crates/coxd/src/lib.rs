//! coxd, `cox --daemon`: what runs the chats and their agents apart from
//! the window, which only shows them and tells coxd what the human does.
//! It holds no GPUI and no CEF; the window, the `cox` crate, depends on
//! it, never the other way.
//!
//! The modules go from the top down, each using only what is below it:
//!
//! - [`daemon`] is coxd itself: it runs the chats, answers the windows
//!   and the phones, and starts each chat's agent; its `main` is what
//!   `cox --daemon` runs, and its `client` the window's side of the wire.
//! - [`machines`] is the other machines whose coxd runs chats for this
//!   one, and the connection to each.
//! - [`activity`] is what goes on in the chats, as the Activity page of
//!   the window's stage and of the phone tells it, and [`commands`] what
//!   their agents run, as it reads there.
//! - [`needs`] is what a chat needs of the human, which is all a number
//!   counts, in the window and on the phone.
//! - [`trigger`] is what runs, unasked, when something happens in a
//!   folder.
//! - [`chat`] is one chat, apart from how the window draws it.
//! - [`agent`] is a chat's agent: the ACP connection, and the tools Cox
//!   hands the agent.
//! - [`workflow`] is what Cox tells a chat's agent in the human's place,
//!   which the human's workflow can say instead.
//! - [`schedule`] is the agents the human has run on a schedule, a chat
//!   that coxd opens at the times they say.
//! - [`terminal`] is a program on a pseudoterminal, as a tab of the
//!   window's stage shows it, or as coxd runs it with none.
//! - [`translate`] is text read in the human's language.
//! - [`project_icon`] is the icons the human gives the projects.
//! - [`agents`] is the agents a chat can talk to: the command line's,
//!   the human's, and the ACP Registry's.
//! - [`binaries`] is which program on this machine runs an agent or a
//!   language server: those found, what Cox fetches, and the human's
//!   choice. [`tools`] is the same of the tools Cox runs beside them, as
//!   `ael` and `java`.
//! - [`mcp`] is the MCP servers the human lists, which every chat's
//!   agent is handed alike.
//! - [`settings`] is what the human sets of Cox itself.
//! - [`wiki`] is the human's wiki, where the agents keep what they
//!   learned, for those of every project to find again.
//! - [`raw`] is what the agents read, kept as they read it, as the
//!   sources of research, apart from what is made of it.
//! - [`hosting`] is the pages Cox hosts on the Mac's own address, the
//!   files of one folder of the home, for the stage to show as a site.
//! - [`repositories`] is the repositories of a folder Cox works in, and
//!   [`github`] the pull requests the agents open there, and their CI;
//!   [`worktrees`] is the other checkouts of a project's repositories,
//!   which Cox makes for its chats and takes away once they are done.
//! - [`map`] is the maps of a project drawn from the indexes of its
//!   code, which coxd makes and keeps.
//! - [`trace`] is the traces of a project, what its parts did step by
//!   step and what each believed meanwhile, read into what a page draws.
//! - [`contract`] is the contracts of a project, what its operations
//!   are to do in each situation, read with their evidence into what a
//!   page draws.
//! - [`pattern`] is what Cox knows of how programs fail: each one a
//!   short declaration and a short run, expanded into a contract and a
//!   trace.
//! - [`named`] is how such files of a project are found and named, and
//!   [`refs`] what they point at on the Map and in the code.
//! - [`media`] is the pictures and files the conversations show, kept as
//!   they were shown.
//! - [`theme`] is how Cox looks, which the window and the page coxd
//!   serves a phone share, [`diagram`] the Mermaid diagrams drawn in its
//!   colors, and [`paths`] how paths are written.
//! - [`process`] is what Cox does as it starts a program, the agent's or
//!   a terminal's.
//! - [`storage`] says where this Cox keeps what lasts across its runs,
//!   [`scratch`] what it keeps only while it runs, and [`trash`] where
//!   what the human takes away goes.
//! - [`secret`] is the secrets Cox keeps there, which a phone and the
//!   agents' browser tools are let in by.
//! - [`login`] takes in the login shell's environment, for a Cox the
//!   system opened, as from the Finder.
//! - [`logs`] is what Cox says of itself as it runs.
//! - [`home`] is the human's home directory.

pub mod activity;
mod ael;
pub mod agent;
pub mod agents;
pub mod awake;
pub mod binaries;
pub mod chat;
pub mod check;
pub mod commands;
pub mod contract;
pub mod daemon;
pub mod diagram;
pub mod github;
pub mod home;
pub mod hosting;
pub mod japanese;
pub mod login;
pub mod logs;
pub mod machines;
pub mod map;
pub mod mcp;
pub mod media;
mod named;
pub mod needs;
pub mod paths;
mod pattern;
pub mod process;
pub mod project_icon;
pub mod raw;
mod refs;
pub mod repositories;
pub mod schedule;
pub mod scratch;
pub mod secret;
pub mod settings;
mod shelf;
pub mod socket;
pub mod storage;
pub mod telemetry;
pub mod terminal;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod theme;
pub mod tools;
pub mod trace;
pub mod translate;
pub mod trash;
pub mod tree;
pub mod trigger;
pub mod wiki;
pub mod workflow;
pub mod worktrees;

pub use self::ael::placement;
pub use self::ael::structure::in_shell as map_drift;
pub use self::agent::mcp::draft_map_in_shell as draft_map;
