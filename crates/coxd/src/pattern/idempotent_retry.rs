//! A request that is sent again until it is answered, and done once
//! however many times it is sent. The client waits, gives up and sends
//! the same request again; the network loses, delays and doubles what
//! they send each other; and the server keeps its answer for a while, to
//! give a resend that one instead of doing the work again.
//!
//! - [`declared`] is the contract's short form, and the table of cells
//!   it stands for.
//! - [`run`] is what happened, and what it comes to; [`steps`] is the
//!   trace it stands for, and [`drawn`] what its page is told.
//! - [`promised`] is the contract in plain words, for its page.
//! - [`model`] is the same two sides in Quint, for a simulator to try
//!   each fault on, and [`helper`] the client and the network for a test
//!   of the real server.
//!
//! What is left out on purpose: two requests at the same time, effects
//! that commit in parts, and a server that refuses.
//!
//! A record of a contract's evidence is fresh while the text of its item
//! is as it was, and the texts of these items are written here: a change
//! of what the pattern expects would make each project's evidence stale,
//! or, worse, keep it for something else. Such a change is a pattern of
//! another name.

mod declared;
mod drawn;
mod helper;
mod model;
mod promised;
mod run;
mod steps;
mod words;

pub(crate) use self::declared::{Declared, read};
pub use self::drawn::{Drawn, Holds, Modelled};
pub(crate) use self::helper::{filled, is_helper};
pub(crate) use self::model::{
    ALL, Finds, Itf, MODEL, STEPS, Search, asks, leaves_out, made, searches, together, tried,
};
pub use self::promised::{Formal, Promised};
pub(crate) use self::run::{Acts, Run, Wrong, acts};
pub(crate) use self::words::{capitalized, listed};

/// What went `wrong` in runs of `declared`, in a sentence for each.
pub(crate) fn says(declared: &Declared, wrong: &Wrong) -> String {
    drawn::Words::of(declared).went(wrong)
}

/// The pattern, as a contract names it.
pub(super) const ID: &str = "idempotent-retry";
