//! One chat, as coxd runs it, apart from how the window draws it.
//!
//! - [`conversation`] holds what the window's view shows and decides
//!   what the human's input means, in plain Rust, so it is tested
//!   without GPUI. `cox-core` keeps what it shows.
//! - [`bubbles`] reads a conversation as messages, as the standing
//!   thread shows it.
//! - [`judge`] is the agent that judges whether a chat's goal is met.
//! - [`sketch`] is a chat that tries something out apart from its
//!   project.
//! - [`mention`] is the files the human points the agent to with `@`.
//! - [`meter`] measures what the chat's agent does, for the telemetry.
//! - [`spent`] is what the chat's agent spent, as it told Cox.
//! - [`waits`] is what a turn's time went to: its agent's work, and its
//!   waits for the human and for subagents.

pub mod bubbles;
pub mod conversation;
pub mod handover;
pub mod judge;
pub mod mention;
pub mod meter;
pub mod sketch;
pub mod spent;
pub mod waits;
