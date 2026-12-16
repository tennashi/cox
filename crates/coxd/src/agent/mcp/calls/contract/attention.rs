//! What `show_contract` leads with: what of a contract needs attention,
//! in the page's sentences and order, and how each fault of a pattern's
//! contract came out.

use std::fmt::Write as _;

use super::{TOLD, verdict_word};
use crate::contract::{Attention, Contract, Needs, Patterned};
use crate::trace::{Doubt, Side};

/// What the page says first.
pub(super) fn attention(contract: &Contract) -> String {
    let headline = &contract.headline;
    let mut text = headline.says.clone();
    if contract.attention.is_empty() {
        if let Some(more) = &headline.more {
            let _ = write!(text, ". {more}");
        }
        return text;
    }
    if let Some(more) = &headline.more {
        let _ = write!(text, ", {more}");
    }
    text.push_str(".\nNeeds attention:");
    for one in &contract.attention {
        let _ = write!(text, "\n- {}", said(one));
    }
    text
}

fn said(one: &Attention) -> String {
    let mut text = format!("{}: {}", word(one.kind), one.says);
    if let Some(detail) = &one.detail {
        let _ = write!(text, " {detail}");
    }
    let sides = [("Model", one.model), ("Code", one.code)];
    for (name, is) in sides {
        if let Some(is) = is {
            let _ = write!(text, " {name}: {}.", verdict_word(is));
        }
    }
    for (head, all) in [
        (
            "See",
            one.links.iter().map(|link| link.text.as_str()).collect(),
        ),
        ("At", one.at.iter().map(String::as_str).collect::<Vec<_>>()),
    ] {
        if !all.is_empty() {
            let _ = write!(text, " {head} {}.", first(&all));
        }
    }
    text
}

/// The first [`TOLD`] of `all`, and how many more there are.
fn first(all: &[&str]) -> String {
    let more = all.len().saturating_sub(TOLD);
    let mut text = all[..all.len() - more].join(", ");
    if more > 0 {
        let _ = write!(text, " and {more} more");
    }
    text
}

/// Each kind as the page names it.
fn word(kind: Needs) -> &'static str {
    match kind {
        Needs::Broken => "Broken",
        Needs::Met => "No rule decides it",
        Needs::Unverified => "Not verified",
        Needs::Stale => "Out of date",
        Needs::Drift => "Map drift",
        Needs::Inconclusive => "Could not tell",
        Needs::Survived => "Tests let it pass",
        Needs::NoWayOut => "No way out",
        Needs::NotTold => "Not known",
    }
}

/// The page's table of a pattern's contract: each fault, with what the
/// model and the code made of it.
pub(super) fn faults(pattern: &Patterned) -> String {
    let mut text = format!(
        "Result for each fault, where one request is to make {}: Model says whether the design \
         holds, Code whether what was built does.",
        pattern.promised.expected
    );
    for fault in &pattern.faults {
        let paired = &fault.paired;
        let id = fault.id.as_ref();
        let _ = write!(
            text,
            "\n- {}{} Model: {}. Code: {}.",
            paired.says,
            id.map_or_else(String::new, |id| format!(" ({id})")),
            side(&paired.model),
            side(&paired.code)
        );
    }
    text
}

fn side(side: &Side) -> String {
    let (is, doubt, runs) = match side {
        Side::NotRun => return "not run".to_owned(),
        Side::NotAsked => return "not asked".to_owned(),
        Side::Ran { is, doubt, runs } => (*is, *doubt, runs),
    };
    let doubt = match doubt {
        None => "",
        Some(Doubt::Old) => ", but of an earlier contract, so it does not count",
        Some(Doubt::Hand) => ", but written by hand, so it does not count",
        Some(Doubt::Check) => ", with a check out of date",
    };
    let made = runs.first().map_or("", |run| &run.made);
    let names: Vec<&str> = runs.iter().map(|run| run.trace.as_str()).collect();
    format!(
        "{}{doubt}, made {made}, in {}",
        verdict_word(is),
        first(&names)
    )
}
