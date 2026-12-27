//! What Cox tells a chat's agent in the human's place at the turns of
//! their workflow: as the human asks it to keep what the chat learned in
//! their wiki (see [`crate::kept::wiki`]), as it asks an agent to draw a
//! project's icon (see [`crate::project::project_icon`]), as it tells an agent the
//! reports of the subagents it ran and did not wait for, and that CI ended
//! on a pull request it opened. Each is the human's to say: a file of
//! their workflow's folder (see [`crate::settings::workflow`]), as
//! `wiki/save.md`, or else Cox's own, in `workflow/` beside this file. A
//! file says where Cox puts what it knows then with a name in braces, as
//! `{name}`, and a name a text does not know stays as it is.

use std::path::Path;

use cox_core::entry::{Report, Stands};

use crate::agent::mcp::Waited;

/// A text Cox says at a turn of the human's workflow.
pub struct Text {
    /// Where the human keeps their own, in their workflow's folder.
    name: &'static str,
    /// Cox's own, for a human who keeps none.
    own: &'static str,
}

/// What a chat's agent is asked when the human asks it to keep what the
/// chat learned in their wiki.
pub const WIKI_SAVE: Text = Text {
    name: "wiki/save.md",
    own: include_str!("workflow/wiki/save.md"),
};

/// What the agent that draws a project's icon is asked (see
/// [`crate::project::project_icon::generate`]), with `{name}`, the project's name.
pub const ICON_GENERATE: Text = Text {
    name: "icon/generate.md",
    own: include_str!("workflow/icon/generate.md"),
};

/// What the agent that ran subagents is told, in a line of its own, of
/// those it did not wait for that came to something: `{reports}`, each as
/// [`SUBAGENT_ENDED`] or [`SUBAGENT_ASKS`] says.
pub const SUBAGENT_REPORTS: Text = Text {
    name: "subagent/reports.md",
    own: include_str!("workflow/subagent/reports.md"),
};

/// A subagent's report, in [`SUBAGENT_REPORTS`], once it ended its turn:
/// its chat's `{name}`, and what it last `{said}`. Its `{number}` is there
/// too, for a text the human keeps, though Cox's own leaves it out: the
/// human sees a chat only by its name.
pub const SUBAGENT_ENDED: Text = Text {
    name: "subagent/ended.md",
    own: include_str!("workflow/subagent/ended.md"),
};

/// A subagent's report, in [`SUBAGENT_REPORTS`], once it ended its turn
/// while what it runs in the `{background}` goes on, beside what
/// [`SUBAGENT_ENDED`] says.
pub const SUBAGENT_BACKGROUND: Text = Text {
    name: "subagent/background.md",
    own: include_str!("workflow/subagent/background.md"),
};

/// A subagent's report, in [`SUBAGENT_REPORTS`], once what it ran in the
/// background, as [`SUBAGENT_BACKGROUND`] told, ended, with what
/// [`SUBAGENT_ENDED`] says.
pub const SUBAGENT_SETTLED: Text = Text {
    name: "subagent/settled.md",
    own: include_str!("workflow/subagent/settled.md"),
};

/// What follows a subagent's report, in [`SUBAGENT_REPORTS`], once CI
/// ended on a pull request it opened: its `{url}` and `{title}`, how CI
/// ended, as its `{outcome}`, and the checks that `{failed}`, if any.
pub const SUBAGENT_CI: Text = Text {
    name: "subagent/ci.md",
    own: include_str!("workflow/subagent/ci.md"),
};

/// What the agent of a chat the human opened is told, in a line of its
/// own, once CI ended on a pull request it opened: its `{number}`,
/// `{title}` and `{url}`, how CI ended, as its `{outcome}`, and the checks
/// that `{failed}`, with their links, if any.
pub const CI_ENDED: Text = Text {
    name: "ci/ended.md",
    own: include_str!("workflow/ci/ended.md"),
};

/// A subagent's report, in [`SUBAGENT_REPORTS`], as it waits for the human
/// to answer what it `{asking}`, beside what [`SUBAGENT_ENDED`] says.
pub const SUBAGENT_ASKS: Text = Text {
    name: "subagent/asks.md",
    own: include_str!("workflow/subagent/asks.md"),
};

/// What the prompt `make_map` has an agent do, as the agent's client
/// offers it, as a slash command: make the C4 map of the repository with
/// the human, with who uses the system and what is around it as
/// `{around}`. How the files of such a map are written follows it,
/// whoever wrote the text.
pub const MAP_MAKE: Text = Text {
    name: "map/make.md",
    own: include_str!("workflow/map/make.md"),
};

/// What the prompt `draft_map` has an agent do: make the C4 map of the
/// repository with the human from what Cox reads of it, with who uses
/// the system and what is around it as `{around}`. Nothing follows it:
/// the tool `draft_map` tells the form of what the agent answers.
pub const MAP_DRAFT: Text = Text {
    name: "map/draft.md",
    own: include_str!("workflow/map/draft.md"),
};

/// What the prompt `make_contract` has an agent do: make the contract
/// `{name}` with the human, which is `{about}`. The form of a contract
/// follows it, whoever wrote the text.
pub const CONTRACT_MAKE: Text = Text {
    name: "contract/make.md",
    own: include_str!("workflow/contract/make.md"),
};

/// How much of what a subagent last said its report in
/// [`SUBAGENT_REPORTS`] holds, in characters, from the start.
pub const REPORT_LENGTH: usize = 2000;

/// The report of the subagent in the chat `number`, named `name`, that
/// stands as `stands`, as [`SUBAGENT_REPORTS`] holds it: what it last said
/// cut to [`REPORT_LENGTH`], and what it runs in the background, if
/// anything runs, or, as `settled` says, that what the agent was told ran
/// there ended; then how CI ended on the pull requests it opened, if it
/// ended on any.
#[must_use]
pub fn subagent_report(number: i64, name: &str, stands: &Waited, settled: bool) -> String {
    let said = said_in_report(stands).unwrap_or_else(|| "(It said nothing.)".to_owned());
    let number = number.to_string();
    let mut values = vec![("number", number.as_str()), ("name", name), ("said", &said)];
    let background = crate::daemon::wire::told(&stands.background);
    let report = match stands.asking.as_deref() {
        Some(asking) => {
            values.push(("asking", asking));
            stands.with_ask(name, SUBAGENT_ASKS.say(&values))
        }
        None if !stands.background.is_empty() => {
            values.push(("background", &background));
            SUBAGENT_BACKGROUND.say(&values)
        }
        None if settled => SUBAGENT_SETTLED.say(&values),
        None => SUBAGENT_ENDED.say(&values),
    };
    stands.with_ci(report)
}

/// What the subagent that stands as `stands` last said, as its report
/// holds it: cut to [`REPORT_LENGTH`], with a mark of the cut.
fn said_in_report(stands: &Waited) -> Option<String> {
    let said = stands.said.as_deref()?;
    Some(match said.char_indices().nth(REPORT_LENGTH) {
        Some((end, _)) => format!("{}\u{2026}", said[..end].trim_end()),
        None => said.to_owned(),
    })
}

/// The report of the subagent named `name` that stands as `stands`, as
/// the conversation of the chat that opened it keeps it for the human
/// (see [`Entry::Reports`]): what [`subagent_report`] tells its agent,
/// less what Cox tells the agent alone.
///
/// [`Entry::Reports`]: cox_core::entry::Entry::Reports
#[must_use]
pub fn subagent_reported(name: &str, stands: &Waited) -> Report {
    Report {
        name: name.to_owned(),
        stands: match stands.asking.as_deref() {
            Some(asking) => Stands::Asks(asking.to_owned()),
            None if !stands.background.is_empty() => Stands::Works,
            None => Stands::Ended,
        },
        said: said_in_report(stands),
        ci: stands.ci.clone(),
    }
}

/// What the human wrote in the file at `path`, unless there is no such
/// file, or it says nothing.
fn human(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => Some(text),
        Ok(_) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            tracing::error!("cannot read {}: {error}", path.display());
            None
        }
    }
}

impl Text {
    /// The text, the human's or else Cox's, with `values` in place of the
    /// names they stand for.
    #[must_use]
    pub fn say(&self, values: &[(&str, &str)]) -> String {
        self.say_in(Some(crate::settings::workflow().as_path()), values)
    }

    /// As [`Self::say`], with the human's workflow in `workflow`.
    #[must_use]
    pub fn say_in(&self, workflow: Option<&Path>, values: &[(&str, &str)]) -> String {
        let human = workflow.and_then(|workflow| human(&workflow.join(self.name)));
        fill(human.as_deref().unwrap_or(self.own), values)
            .trim_end()
            .to_owned()
    }
}

/// `text` with each `{name}` of `values` in place, in one pass, so that a
/// value that holds a name in braces stays as it is.
#[must_use]
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        filled.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| {
            let name = &after[..close];
            values
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| (close, *value))
        });
        if let Some((close, value)) = value {
            filled.push_str(value);
            rest = &after[close + 1..];
        } else {
            filled.push('{');
            rest = after;
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_text_is_filled_in_once() {
        assert_eq!(
            fill(
                "in {folder}, {from}: {what} {unknown} {",
                &[
                    ("folder", "/t/{what}"),
                    ("from", "a worktree"),
                    ("what", "x")
                ]
            ),
            "in /t/{what}, a worktree: x {unknown} {"
        );
    }

    #[test]
    fn what_the_human_reads_of_a_report_is_who_how_it_stands_and_what_it_said() {
        let ended = Waited {
            said: Some("Fixed the cart.".to_owned()),
            ci: vec!["CI passed on the pull request it opened.".to_owned()],
            ..Waited::default()
        };
        assert_eq!(
            subagent_reported("Fix the cart", &ended),
            Report {
                name: "Fix the cart".to_owned(),
                stands: Stands::Ended,
                said: Some("Fixed the cart.".to_owned()),
                ci: vec!["CI passed on the pull request it opened.".to_owned()],
            }
        );
        // None of what the agent alone is told is in it.
        let told = subagent_report(7, "Fix the cart", &ended, false);
        assert!(told.contains("The subagent \"Fix the cart\" ended its turn."));
        assert!(!ended.said.as_deref().unwrap().contains("subagent"));

        let asks = Waited {
            asking: Some("permission to run ls".to_owned()),
            ..Waited::default()
        };
        let reported = subagent_reported("Look", &asks);
        assert_eq!(
            reported.stands,
            Stands::Asks("permission to run ls".to_owned())
        );
        assert_eq!(reported.said, None, "it said nothing");

        // What it said is cut as the agent's line cuts it.
        let long = Waited {
            said: Some("a".repeat(REPORT_LENGTH + 10)),
            ..Waited::default()
        };
        let said = subagent_reported("Look", &long).said.unwrap();
        assert_eq!(said.chars().count(), REPORT_LENGTH + 1);
        assert!(said.ends_with('\u{2026}'));
        assert!(subagent_report(7, "Look", &long, false).contains(&said));
    }

    #[test]
    fn the_human_s_text_goes_ahead_of_cox_s() {
        let folder = TempDir::new();
        let values = [("name", "Try"), ("said", "Tried it.")];

        let own = SUBAGENT_ENDED.say_in(Some(&folder), &values);
        assert!(
            own.starts_with("The subagent \"Try\" ended its turn."),
            "{own}"
        );

        std::fs::create_dir_all(folder.join("subagent")).unwrap();
        std::fs::write(
            folder.join(SUBAGENT_ENDED.name),
            "{name} is done: {said}\n\n",
        )
        .unwrap();
        assert_eq!(
            SUBAGENT_ENDED.say_in(Some(&folder), &values),
            "Try is done: Tried it."
        );
        // An empty file says nothing of the human's.
        std::fs::write(folder.join(SUBAGENT_ENDED.name), "\n").unwrap();
        assert_eq!(SUBAGENT_ENDED.say_in(Some(&folder), &values), own);
    }
}
