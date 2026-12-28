//! The entries' tests: what folds into one place, what the human closes
//! the work on, and what a step is called.

use cox_core::entry::MediaKind;
use coxd::chats::chat::conversation::{self, Check, CheckState, Entry, StepState};

use super::checks::event_label;
use super::closing::closing;
use super::folds::{Fold, Folds};
use super::plan::drift_revision;
use super::timeline::{Shown, shown};
use super::work::{short, step_title};

fn call(id: &str) -> Entry {
    Entry::ToolCall {
        id: id.to_owned(),
        title: "ls".to_owned(),
        command: false,
        about: None,
        content: Vec::new(),
        result: None,
    }
}

#[test]
fn folds_tool_calls_in_a_row() {
    let entries = [
        Entry::Human("look".to_owned()),
        call("call-1"),
        Entry::Reply("one".to_owned()),
        call("call-2"),
        call("call-3"),
        call("call-4"),
        Entry::Reply("three".to_owned()),
        call("call-5"),
        call("call-6"),
    ];

    assert_eq!(
        shown(&entries, false),
        [
            Shown::Entry(0),
            Shown::Work(1..2),
            Shown::Entry(2),
            Shown::Work(3..6),
            Shown::Entry(6),
            Shown::Work(7..9),
        ]
    );
}

#[test]
fn folds_the_wakes_in_a_row_that_found_nothing_into_one_place() {
    let wake = || {
        Entry::Wake(conversation::Wake {
            at: 0,
            by: conversation::WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            line: "Look.".to_owned(),
        })
    };
    let nothing = || Entry::Reply(format!("Checked.\n\n{}", conversation::QUIET));
    let entries = [
        Entry::Human("look".to_owned()),
        Entry::Reply("Here.".to_owned()),
        wake(),
        nothing(),
        wake(),
        call("call-1"),
        nothing(),
        wake(),
        Entry::Reply("CI failed on #540.".to_owned()),
        wake(),
        nothing(),
    ];

    assert_eq!(
        shown(&entries, false),
        [
            Shown::Entry(0),
            Shown::Entry(1),
            Shown::Quiet(2..7),
            Shown::Entry(7),
            Shown::Entry(8),
            Shown::Quiet(9..11),
        ]
    );
    // The turn that runs shows as it arrives.
    assert_eq!(
        shown(&entries, true)[5..],
        [Shown::Entry(9), Shown::Entry(10)]
    );
}

#[test]
fn folds_thoughts_and_plans_with_the_tool_calls() {
    let entries = [
        Entry::Human("look".to_owned()),
        Entry::Thought("Look where?".to_owned()),
        Entry::Reply("Here.".to_owned()),
        Entry::Plan(Vec::new()),
        call("call-1"),
        Entry::Thought("Found it.".to_owned()),
        Entry::Reply("Done.".to_owned()),
    ];

    assert_eq!(
        shown(&entries, false),
        [
            Shown::Entry(0),
            Shown::Entry(1),
            Shown::Entry(2),
            Shown::Work(3..6),
            Shown::Entry(6),
        ]
    );
}

#[test]
fn a_change_of_the_plan_that_drifts_shows_on_the_drifts_card_alone() {
    let revision = |added: &str| {
        cox_core::entry::Revision::between(
            &[],
            &[cox_core::entry::Step {
                text: added.to_owned(),
                state: StepState::Pending,
                since: None,
                started: None,
                id: None,
            }],
            &[None],
        )
    };
    let entries = [
        Entry::Human("fix it".to_owned()),
        Entry::Reply("reading".to_owned()),
        Entry::PlanRevised(revision("Lint")),
        Entry::PlanChanged {
            added: vec!["Lint".to_owned()],
            removed: Vec::new(),
        },
        Entry::Reply("linting".to_owned()),
        Entry::PlanRevised(revision("Push")),
        Entry::Reply("pushing".to_owned()),
    ];

    assert_eq!(
        shown(&entries, false),
        [
            Shown::Entry(0),
            Shown::Entry(1),
            Shown::Entry(3),
            Shown::Entry(4),
            Shown::Entry(5),
            Shown::Entry(6),
        ]
    );
    assert_eq!(drift_revision(&entries, 3), Some(&revision("Lint")));
    // A receipt with no drift after it shows on its own line.
    assert_eq!(drift_revision(&entries, 6), None);
    assert_eq!(drift_revision(&entries, 4), None);
}

fn shown_media(file: &str) -> Entry {
    Entry::Media {
        file: file.to_owned(),
        kind: MediaKind::Image,
        from: "shot.png".to_owned(),
        caption: None,
        size: None,
    }
}

fn passed(name: &str) -> Check {
    Check {
        name: name.to_owned(),
        state: CheckState::Passed,
        said: None,
    }
}

#[test]
fn an_event_an_earlier_cox_kept_keeps_its_heading() {
    assert_eq!(event_label("goal.met"), "GOAL MET");
    assert_eq!(event_label("sketch.end"), "SKETCH ENDED");
    assert_eq!(event_label("wiki.written"), "WIKI WRITTEN");
}

#[test]
fn closes_the_work_of_the_last_line_on_what_it_showed_decided_and_checked() {
    let added = vec!["Fall back to there".to_owned()];
    let entries = [
        Entry::Human("first".to_owned()),
        shown_media("old"),
        Entry::Human("fix the greeting".to_owned()),
        call("call-1"),
        shown_media("new"),
        Entry::Shown {
            file: "0123.md".to_owned(),
            path: "docs/report.md".to_owned(),
            markdown: true,
            lines: None,
        },
        Entry::MapShown {
            map: None,
            at: vec!["shop".to_owned()],
        },
        Entry::TraceShown {
            trace: "order".to_owned(),
            step: Some(5),
        },
        Entry::ContractShown {
            contract: "order".to_owned(),
            at: Some("retry-after-commit".to_owned()),
        },
        Entry::PlanChanged {
            added: added.clone(),
            removed: Vec::new(),
        },
        Entry::Checks(vec![passed("smoke")]),
    ];

    let closing = closing(&entries).expect("the work closes");
    assert_eq!(closing.shown, [4, 5, 6, 7, 8]);
    assert_eq!(closing.decided, Some((added.as_slice(), &[][..])));
    assert_eq!(
        closing
            .checks
            .iter()
            .map(|check| check.name.as_str())
            .collect::<Vec<_>>(),
        ["smoke"]
    );
}

#[test]
fn closes_nothing_before_a_line_or_with_nothing_to_close_on() {
    assert_eq!(closing(&[shown_media("before")]), None);
    assert_eq!(
        closing(&[
            Entry::Human("what is this?".to_owned()),
            Entry::Reply("A greeter.".to_owned()),
            Entry::PlanChanged {
                added: Vec::new(),
                removed: Vec::new(),
            },
        ]),
        None
    );
}

#[test]
fn a_step_names_each_path_by_its_last_part() {
    assert_eq!(short("Read src/main.rs"), "Read main.rs");
    assert_eq!(short("`cargo test`"), "cargo test");
    assert_eq!(short("Edit `/home/me/app/src/a.rs`"), "Edit a.rs");
    assert_eq!(short("grep greeting src/"), "grep greeting src/");
    assert_eq!(
        short(r#"PATH="$HOME/.cargo/bin:$PATH" cargo test -p cox"#),
        r#"PATH="$HOME/.cargo/bin:$PATH" cargo test -p cox"#
    );
}

#[test]
fn a_command_s_step_says_what_it_is_for_or_else_its_gist() {
    let line = "cd /work/cox && python3 - <<'EOF'\nimport pathlib\nEOF\n";
    assert_eq!(
        step_title(line, true, Some("Patch the tests")),
        ("Patch the tests".to_owned(), true)
    );
    assert_eq!(
        step_title(line, true, None),
        ("python3 - <<'EOF'…".to_owned(), false)
    );
    assert_eq!(
        step_title("Read src/main.rs", false, Some("ignored")),
        ("Read main.rs".to_owned(), false)
    );
}

#[test]
fn a_fold_opens_and_closes_from_how_it_shows_at_first() {
    let mut folds = Folds::default();
    let fold = Fold::Content(3);
    assert!(!folds.is_open(fold, false));
    assert!(folds.is_open(fold, true));

    folds.flip(fold);
    assert!(folds.is_open(fold, false));
    assert!(!folds.is_open(fold, true));
    assert!(!folds.is_open(Fold::Work(3), false));

    folds.flip(fold);
    assert!(!folds.is_open(fold, false));
}
