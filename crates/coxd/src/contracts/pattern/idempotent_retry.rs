//! A request that is sent again until it is answered, and one wish of a
//! person done as they meant it, however many times it is sent. The
//! client waits, gives up and sends again; the person asks for the same
//! thing once more, or somebody else does; the network loses, delays and
//! doubles; and the server looks back for the answer it kept, to tell a
//! resend from a new wish.
//!
//! - [`declared`] is the contract in its three layers, read by
//!   [`fields`], and the whole contract it stands for.
//! - [`scenario`] is the table of what may happen, and of what is sent
//!   then.
//! - [`rule`] is what the contract says its server does.
//! - [`run`] is what happened, and what it says of each property;
//!   [`run::steps`] is the trace it stands for, [`run::figure`] the run drawn side
//!   by side, and [`run::drawn`] what its page is told.
//! - [`status`] is how each property stands, by the rules and the runs.
//! - [`grounded`] is the code the contract rests on, [`advice`] what to
//!   change of its switches, and [`page`] all of it as its page shows it,
//!   with [`under`] where that shows a run.
//! - [`model`] is the same in Quint, for a simulator to try each scenario
//!   on, [`modelled`] that beside the code, and [`helper`] the client and the network for a test of the real
//!   server.
//!
//! What is left out on purpose: two requests handled at the same time,
//! and a server that refuses.
//!
//! A record of a contract's evidence is fresh while the text of its item
//! is as it was, and the texts of these items are written in
//! [`declared`]: a change of what a run is judged by is to change them,
//! so that no evidence is kept for something else.

mod advice;
mod declared;
mod fields;
mod grounded;
mod helper;
mod model;
mod modelled;
mod page;
mod rule;
mod run;
mod scenario;
mod status;
#[cfg(test)]
pub(super) mod tests;
mod under;
mod words;

pub(crate) use self::declared::{Declared, Ground, read};
pub use self::grounded::Grounded;
pub(crate) use self::helper::{filled, is_helper};
pub use self::model::Modelled;
pub(crate) use self::model::{
    Finds, Itf, Runs, STEPS, Search, Step, Tried, asks, made, searches, together,
};
pub(crate) use self::page::Given;
pub use self::page::{Case, Mutated, Page, Promise};
pub use self::run::drawn::Drawn;
pub(crate) use self::run::drawn::Told;
pub use self::run::figure::{Figure, Part};
pub(crate) use self::run::{Acts, Met, Run, acts};
pub(crate) use self::status::{By, Checking, Ran, Recorded, shows, standings};
pub use self::status::{Model, OfCode, OfScenario, Proven, Standing, Status};
pub use self::under::Under;
pub(crate) use self::under::under;
pub use self::words::Tone;
pub(crate) use self::words::{capitalized, listed};

/// Where what happened in a run is among the scenarios of `declared`, if
/// it is one of them.
pub(crate) fn place_of(declared: &Declared, met: &Met) -> Option<usize> {
    let scenario = met.scenario()?;
    scenario::Scenario::of(&declared.world).position(|one| one == scenario)
}

/// The pattern, as a contract names it.
pub(super) const ID: &str = "idempotent-retry";
