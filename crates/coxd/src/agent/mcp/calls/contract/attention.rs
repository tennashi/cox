//! What `show_contract` leads with: what of a contract needs attention,
//! in the page's sentences and order, and how each property of a
//! pattern's contract stands.

use std::fmt::Write as _;

use super::{TOLD, verdict_word};
use crate::contract::{Attention, Contract, Needs, Patterned};
use crate::pattern::{Model, OfCode, OfScenario, Proven, Status};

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
        Needs::Mismatch => "Code and contract part",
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

/// The page's list of a pattern's contract: each property, with how it
/// stands in each scenario, and what is not run yet.
pub(super) fn properties(pattern: &Patterned) -> String {
    let mut text = "Each property, and how it stands in each scenario. The rules are the \
                    contract's own, the model tries them, and the code is what was built:"
        .to_owned();
    for property in &pattern.properties {
        let _ = write!(
            text,
            "\n- {}: {}. {} ({})",
            property.id,
            status(property.status),
            property.says,
            property.holds
        );
        if let Some(together) = &property.together {
            let _ = write!(
                text,
                " With all of it at once, the model {}.",
                model(together)
            );
        }
        for scenario in &property.scenarios {
            let _ = write!(text, "\n  - {}", in_scenario(scenario));
        }
    }
    text
}

fn in_scenario(scenario: &OfScenario) -> String {
    let mut text = format!(
        "{}: {}. {}.",
        scenario.target,
        status(scenario.status),
        scenario.name
    );
    if let Some(made) = &scenario.made {
        let _ = write!(text, " Made: {made}.");
    }
    if let Some(because) = &scenario.because {
        let _ = write!(text, " {}", because.says);
        if !because.vars.is_empty() {
            let _ = write!(text, " ({})", because.vars.join(", "));
        }
    }
    let _ = write!(
        text,
        " Rules: {}. Model: {}. Code: {}.",
        verdict_word(scenario.rules),
        model(&scenario.model),
        code(&scenario.runs)
    );
    if scenario.status == Status::Partial {
        let missing: Vec<&str> = scenario
            .missing
            .iter()
            .map(|one| one.says.as_str())
            .collect();
        let _ = write!(text, " Not run: {}.", missing.join("; "));
    }
    if let Some(why) = &scenario.why_not {
        let _ = write!(text, " {}", why.en);
    }
    if let Some(fix) = &scenario.fix {
        let _ = write!(text, " {}", fix.says);
    }
    text
}

/// Each status as the page names it.
fn status(status: Status) -> &'static str {
    match status {
        Status::Broken => "broken",
        Status::Mismatch => "the code and the contract part",
        Status::Stale => "out of date",
        Status::Partial => "run in part",
        Status::NotVerified => "not verified",
        Status::Verified => "verified",
    }
}

fn model(model: &Model) -> String {
    match model {
        Model::NotRun => "not run".to_owned(),
        Model::Old { trace } => {
            format!("run on an earlier contract, so it does not count, in {trace}")
        }
        Model::Holds { trace } => format!("no break found, in {trace}"),
        Model::Breaks { trace } => format!("breaks, in {trace}"),
    }
}

fn code(runs: &[OfCode]) -> String {
    if runs.is_empty() {
        return "not run".to_owned();
    }
    let runs: Vec<String> = (runs.iter())
        .map(|run| {
            let evidence = match &run.evidence {
                Proven::Fresh => String::new(),
                Proven::Stale { why, .. } => format!(", out of date: {}", why.en),
                Proven::None => ", not checked".to_owned(),
                Proven::ByHand => ", but written by hand, so it does not count".to_owned(),
            };
            format!("{} in {}{evidence}", verdict_word(run.is), run.trace)
        })
        .collect();
    runs.join("; ")
}
