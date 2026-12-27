//! coxd, `cox --daemon`: what runs the chats and their agents apart from
//! the window, which only shows them and tells coxd what the human does.
//! It holds no GPUI and no CEF; the window, the `cox` crate, depends on
//! it, never the other way.
//!
//! The modules go from the top down, each using only what is below it:
//!
//! - [`daemon`] is coxd itself: it runs the chats, answers the windows
//!   and the phones, and starts each chat's agent; its `process::main` is
//!   what `cox --daemon` runs, and its `client` the window's side of the
//!   wire.
//! - [`machines`] is the other machines whose coxd runs chats for this
//!   one, and the connection to each.
//! - [`chats`] is the chats: [`chats::chat`] is one chat, apart from how
//!   the window draws it; [`chats::activity`] what goes on in the chats,
//!   as the Activity page of the window's stage and of the phone tells
//!   it, and [`chats::commands`] what their agents run, as it reads
//!   there; [`chats::needs`] what a chat needs of the human, which is all
//!   a number counts, in the window and on the phone; [`chats::trigger`]
//!   what runs, unasked, when something happens in a folder;
//!   [`chats::workflow`] what Cox tells a chat's agent in the human's
//!   place, which the human's workflow can say instead; and
//!   [`chats::schedule`] the agents the human has run on a schedule, a
//!   chat that coxd opens at the times they say.
//! - [`agent`] is a chat's agent: the ACP connection, and the tools Cox
//!   hands the agent.
//! - [`programs`] is the programs Cox runs beside the chats:
//!   [`programs::agents`] is the agents a chat can talk to, the command
//!   line's, the human's, and the ACP Registry's; [`programs::mcp`] the
//!   MCP servers the human lists, which every chat's agent is handed
//!   alike; [`programs::binaries`] which program on this machine runs an
//!   agent or a language server, those found, what Cox fetches, and the
//!   human's choice, and [`programs::tools`] the same of the tools Cox
//!   runs beside them, as `ael` and `java`; [`programs::process`] what
//!   Cox does as it starts a program, the agent's or a terminal's; and
//!   [`programs::terminal`] a program on a pseudoterminal, as a tab of
//!   the window's stage shows it, or as coxd runs it with none.
//! - [`settings`] is what the human sets of Cox itself.
//! - [`kept`] is what the chats leave for later: [`kept::wiki`] is the
//!   human's wiki, where the agents keep what they learned, for those of
//!   every project to find again; [`kept::raw`] what the agents read,
//!   kept as they read it, as the sources of research, apart from what is
//!   made of it; and [`kept::media`] the pictures and files the
//!   conversations show, kept as they were shown.
//! - [`project`] is a project's folder: [`project::repositories`] is the
//!   repositories of a folder Cox works in, and [`project::github`] the
//!   pull requests the agents open there, and their CI;
//!   [`project::worktrees`] the other checkouts of a project's
//!   repositories, which Cox makes for its chats and takes away once they
//!   are done; [`project::tree`] its files as a tree; and
//!   [`project::project_icon`] the icons the human gives the projects.
//! - [`map`] is the maps of a project drawn from the indexes of its
//!   code, which coxd makes and keeps, and from what its `.ael/` tells.
//! - [`contracts`] is what a project says its parts are to do, and
//!   whether they did: [`contracts::trace`] is the traces of a project,
//!   what its parts did step by step and what each believed meanwhile,
//!   read into what a page draws; [`contracts::contract`] the contracts
//!   of a project, what its operations are to do in each situation, read
//!   with their evidence into what a page draws; [`contracts::check`] the
//!   check of a trace against the contract it names; `pattern` what Cox
//!   knows of how programs fail, each one a short declaration and a
//!   short run, expanded into a contract and a trace; `named` how such
//!   files of a project are found and named, and `refs` what they point
//!   at on the Map and in the code.
//! - [`reading`] is how Cox reads to the human: [`reading::theme`] is how
//!   Cox looks, which the window and the page coxd serves a phone share;
//!   [`reading::diagram`] the Mermaid diagrams drawn in its colors; and
//!   [`reading::translate`] text read in the human's language.
//! - [`host`] is the machine Cox runs on: [`host::storage`] says where
//!   this Cox keeps what lasts across its runs, [`host::scratch`] what it
//!   keeps only while it runs, and [`host::trash`] where what the human
//!   takes away goes; [`host::secret`] is the secrets Cox keeps there,
//!   which a phone and the agents' browser tools are let in by;
//!   [`host::login`] takes in the login shell's environment, for a Cox
//!   the system opened, as from the Finder; [`host::logs`] is what Cox
//!   says of itself as it runs, and [`host::telemetry`] what it measures;
//!   [`host::hosting`] is the pages Cox hosts on the Mac's own address,
//!   the files of one folder of the home, for the stage to show as a
//!   site; [`host::home`] is the human's home directory, and
//!   [`host::paths`] how paths are written.

pub mod agent;
pub mod chats;
pub mod contracts;
pub mod daemon;
pub mod host;
pub mod kept;
pub mod machines;
pub mod map;
pub mod programs;
pub mod project;
pub mod reading;
pub mod settings;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;

pub use self::agent::mcp::draft_map_in_shell as draft_map;
pub use self::map::ael::placement;
pub use self::map::ael::structure::in_shell as map_drift;
