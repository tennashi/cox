//! What a project says its parts are to do, and whether they did: its
//! contracts, its traces, the check of a trace against the contract it
//! names, and the patterns Cox knows of how programs fail.

pub mod check;
pub mod contract;
pub mod japanese;
pub(super) mod named;
pub(super) mod pattern;
pub(super) mod refs;
pub(super) mod shelf;
pub mod trace;
