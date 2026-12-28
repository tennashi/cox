//! The standing thread's tests: what it is told, when it is woken, and what
//! may be done to it.

use cox_core::entry::{Wake, WokenBy};
use jiff::Zoned;

use super::super::Project;
use super::super::wire::ProjectPull;
use super::booked::due;
use super::brief::{brief, project_named};
use super::direct::{DIRECT, DIRECT_TOLD, Did, Direct, WROTE_TOLD, direct_told, directly};
use super::gathered::{GATHERS, Gathered, Happened, What};
use super::glance::{GLANCE_STANDS, Glance, Glances, README_TOLD, first_paragraph, glance};
use super::held::HELD;
use super::pulse::came;
use super::told::{Brief, PROJECTS};
use super::*;
use crate::agent::mcp::When;
use crate::project::github::{CheckState, Mergeable, PullState, Review, Status};

#[test]
fn what_happens_in_the_chats_is_gathered_from_the_first_and_of_each_chat_the_last() {
    let happened = |chat, what| Happened {
        chat,
        what,
        at: Timestamp::UNIX_EPOCH,
    };
    let start = Instant::now();
    let mut gathered = Gathered::default();
    assert!(!gathered.due(start + GATHERS));

    assert!(gathered.note(happened(1, What::Asks { ask: Some(2) }), start));
    assert!(!gathered.note(happened(2, What::Ended), start + GATHERS / 2));
    assert!(!gathered.note(happened(1, What::Ended), start + GATHERS / 2));
    assert!(!gathered.due(start + GATHERS / 2));
    // Due from the first, though more came since.
    assert!(gathered.due(start + GATHERS));
    let held: Vec<(u64, What)> = gathered
        .happened()
        .iter()
        .map(|happened| (happened.chat, happened.what))
        .collect();
    assert_eq!(held, [(2, What::Ended), (1, What::Ended)]);

    gathered.clear();
    assert!(!gathered.due(start + GATHERS));
    assert!(gathered.note(happened(1, What::Ended), start));

    // What the human settled is forgotten, and with the last of it
    // when the first was.
    assert!(!gathered.note(happened(2, What::Ended), start));
    gathered.forget(1);
    assert!(gathered.due(start + GATHERS));
    gathered.forget(2);
    assert!(!gathered.due(start + GATHERS));
    assert!(gathered.note(happened(1, What::Ended), start));
}

#[test]
fn the_talk_has_settled_once_it_rested_since_it_last_moved_and_while_there_was_none() {
    let start = Instant::now();
    let mut talk = Talk::default();
    assert!(talk.settled(start), "no talk holds nothing back");

    talk.moved(start);
    assert!(!talk.settled(start));
    assert!(!talk.settled(start + SETTLES / 2));
    assert!(talk.settled(start + SETTLES));

    // Each move counts anew, and none moves it back.
    talk.moved(start + SETTLES / 2);
    talk.moved(start);
    assert!(!talk.settled(start + SETTLES));
    assert!(talk.settled(start + SETTLES / 2 + SETTLES));
}

#[test]
fn the_human_s_line_and_answer_to_the_thread_move_the_talk_and_nothing_to_another_chat() {
    let line = |key, text: &str| ToDaemon::Submit {
        key,
        text: text.to_owned(),
        attached: Vec::new(),
        step: None,
    };
    assert!(talks(&line(7, "hello"), 7));
    assert!(!talks(&line(7, "  "), 7), "an empty line says nothing");
    assert!(!talks(&line(8, "hello"), 7));
    assert!(talks(&ToDaemon::Choose { key: 7, index: 0 }, 7));
    assert!(!talks(&ToDaemon::Choose { key: 8, index: 0 }, 7));
    let answer = |key| ToDaemon::AnswerQuestion {
        key,
        answer: entry::QuestionAnswer::Declined,
    };
    assert!(talks(&answer(7), 7));
    assert!(!talks(&answer(8), 7));
    assert!(!talks(&ToDaemon::Stop { key: 7 }, 7));
    assert!(!talks(&ToDaemon::Float { open: true }, 7));
}

#[test]
fn the_chats_held_are_told_under_no_word_the_fake_agent_takes_for_a_cue() {
    // As [`STANCE`], it is in the thread's prompts in the window's
    // tests.
    for cue in ["wait", "questions", "permission"] {
        assert!(
            !HELD
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.to_lowercase().starts_with(cue)),
            "{cue}: {HELD}"
        );
    }
    assert!(HELD.contains("read it with held_reports"), "{HELD}");
    assert!(!HELD.contains("  "), "{HELD}");
}

#[test]
fn only_the_end_of_a_turn_the_human_s_line_started_moves_the_talk() {
    assert!(turn_talks(Some(&Entry::Human("hello".to_owned()))));
    assert!(!turn_talks(Some(&wake())));
    let reports = Entry::Reports(entry::Reports {
        of: Vec::new(),
        line: "The subagent ended its turn.".to_owned(),
    });
    assert!(!turn_talks(Some(&reports)));
    assert!(!turn_talks(None));
}

#[test]
fn the_stance_has_chats_named_to_the_human_by_title_and_holds_no_turn() {
    assert!(
        STANCE.contains("name each chat to them by its title"),
        "{STANCE}"
    );
    // The window tests' fake agent holds a turn whose prompt has a
    // word that starts with `wait`, and asks the human on one that
    // starts with `questions` or `permission`.
    for cue in ["wait", "questions", "permission"] {
        assert!(
            !STANCE
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.to_lowercase().starts_with(cue)),
            "{cue}: {STANCE}"
        );
    }
    // It books a wake to follow up, not to poll.
    assert!(
        STANCE.contains("book a wake of your own with wake_me")
            && STANCE.contains("Book none to poll"),
        "{STANCE}"
    );
    // It shows the human the chat their line went to.
    assert!(
        STANCE.contains("show them that chat in their window with show_chat"),
        "{STANCE}"
    );
    // An answer it passes on is the human's.
    assert!(
        STANCE.contains("Every answer you pass on comes from the human's own words"),
        "{STANCE}"
    );
}

#[test]
fn the_thread_is_told_to_link_each_chat_it_names_as_the_link_is_read() {
    let chat: cox_core::store::ChatId = serde_json::from_str("12").unwrap();
    let form = format!("`[title]({})`", chat.link().replace("12", "<number>"));
    // The stance is told as a session starts, the projects' head to
    // one that goes on too.
    for told in [STANCE, PROJECTS] {
        assert!(told.contains(&form), "{form}: {told}");
        // The window tests' fake agent echoes both and takes these
        // words of a prompt for cues.
        for cue in [
            "wait",
            "slow",
            "background",
            "compacts",
            "questions",
            "permission",
        ] {
            assert!(
                !told
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.to_lowercase().starts_with(cue)),
                "{cue}: {told}"
            );
        }
    }
}

#[test]
fn what_is_done_to_a_piece_of_work_is_not_done_to_the_thread() {
    let refused = |key: u64| {
        [
            ToDaemon::Shown {
                key: Some(key),
                project: 0,
            },
            ToDaemon::Archive {
                key,
                archived: true,
            },
            ToDaemon::Resolve {
                key,
                resolved: true,
            },
            ToDaemon::SaveToWiki { key },
        ]
    };

    for message in refused(7) {
        assert!(!takes(&message, 7), "{message:?}");
    }
    for message in refused(8) {
        assert!(takes(&message, 7), "of another chat: {message:?}");
    }
}

#[test]
fn what_one_does_in_a_conversation_is_done_in_the_thread() {
    let taken = [
        ToDaemon::Watch { key: 7 },
        ToDaemon::Submit {
            key: 7,
            text: "hello".to_owned(),
            attached: Vec::new(),
            step: None,
        },
        ToDaemon::Stop { key: 7 },
        ToDaemon::Shown {
            key: None,
            project: 0,
        },
        ToDaemon::Float { open: true },
        ToDaemon::Unbook { wake: 1 },
        ToDaemon::Pulse { from: 0, to: 1 },
        ToDaemon::Habit(wire::HabitEdit::Remove { habit: 1 }),
    ];

    for message in taken {
        assert!(takes(&message, 7), "{message:?}");
    }
}

#[test]
fn a_booked_wake_is_due_on_a_whole_minute_no_sooner_than_two_and_no_later_than_thirty_days() {
    let now: Zoned = "2026-12-01T09:00:40[UTC]".parse().unwrap();
    let due_at = |when: When| {
        due(&when, &now).map(|at| {
            at.to_zoned(TimeZone::UTC)
                .strftime("%m/%d %H:%M:%S")
                .to_string()
        })
    };
    let at = |text: &str| When::At(text.to_owned());

    // Up to the whole minute, as its time is shown.
    assert_eq!(due_at(When::In(2)).as_deref(), Ok("12/01 09:03:00"));
    assert_eq!(due_at(When::In(120)).as_deref(), Ok("12/01 11:01:00"));
    assert_eq!(due_at(at("09:30")).as_deref(), Ok("12/01 09:30:00"));
    assert_eq!(due_at(at("09:00")).as_deref(), Ok("12/02 09:00:00"));
    assert_eq!(
        due_at(at("2026-12-03 09:00")).as_deref(),
        Ok("12/03 09:00:00")
    );
    assert_eq!(
        due_at(at("2026-12-03T09:00:00")).as_deref(),
        Ok("12/03 09:00:00")
    );
    assert_eq!(
        due_at(When::In(30 * 24 * 60)).as_deref(),
        Ok("12/31 09:01:00")
    );

    for refused in [
        When::In(0),
        When::In(1),
        When::In(30 * 24 * 60 + 1),
        When::In(u64::MAX),
        at("09:02"),
        at("2026-11-30 09:00"),
        at("2027-02-01 09:00"),
        at("in two hours"),
    ] {
        let why = due_at(refused.clone()).unwrap_err();
        assert!(
            why.contains("2026-12-01 09:00") || why.starts_with("no such time"),
            "{refused:?} is refused with what time it is: {why}"
        );
    }
}

fn wake() -> Entry {
    Entry::Wake(Wake {
        at: 0,
        by: WokenBy::Schedule {
            name: "hourly".to_owned(),
        },
        line: "Look.".to_owned(),
    })
}

#[test]
fn a_wake_whose_reply_ends_with_the_quiet_line_found_nothing() {
    let wake = wake();
    let quiet = [
        "Checked 2 pull requests.\nNOTHING TO TELL",
        "Checked 2 pull requests.\n\nNOTHING TO TELL\n\n",
        "nothing to tell",
        "Checked.\n**NOTHING TO TELL**",
        "Checked.\n`NOTHING TO TELL`.",
    ];
    for told in quiet {
        assert_eq!(came(Some(&wake), Some(told)), Came::Quiet, "{told:?}");
    }

    let found = [
        "CI failed on #540.",
        "NOTHING TO TELL\nBut CI failed on #540.",
        "There is NOTHING TO TELL about #540",
    ];
    for told in found {
        assert_eq!(came(Some(&wake), Some(told)), Came::Found, "{told:?}");
    }
    assert_eq!(came(Some(&wake), None), Came::Found, "it told nothing");
}

#[test]
fn a_turn_no_wake_started_is_reported_whatever_it_ends_with() {
    let quiet = Some("NOTHING TO TELL");

    assert_eq!(
        came(Some(&Entry::Human("anything?".to_owned())), quiet),
        Came::Reported
    );
    assert_eq!(
        came(Some(&Entry::Cox("A report.".to_owned())), quiet),
        Came::Reported
    );
    assert_eq!(came(None, quiet), Came::Reported);
}

#[test]
fn only_asking_the_human_rings() {
    assert!(rings(true));
    assert!(!rings(false));
}

fn project(id: Option<i64>, name: &str) -> Project {
    Project {
        id: id.map(|id| serde_json::from_value(serde_json::json!(id)).unwrap()),
        name: name.to_owned(),
        folder: PathBuf::from("/projects").join(format!("{name}-{}", id.unwrap_or(0))),
        opened: 0,
        archived: false,
        about: None,
        deleted: false,
        last: None,
    }
}

/// An open pull request of the project at `project`, numbered
/// `number`, whose checks stand as `checks` says, each by its name.
fn pull(project: usize, number: u64, checks: &[(&str, CheckState)]) -> ProjectPull {
    ProjectPull {
        pull: crate::project::github::Pull {
            repo: "tea/shop".to_owned(),
            number,
        },
        project,
        status: Some(Status {
            title: format!("Pull {number}"),
            state: PullState::Open,
            head: "abc".to_owned(),
            checks: checks
                .iter()
                .map(|&(name, state)| crate::project::github::Check {
                    name: name.to_owned(),
                    state,
                    link: None,
                    ended: None,
                })
                .collect(),
            times: crate::project::github::Times::default(),
            review: None,
            mergeable: Mergeable::Unknown,
            size: None,
        }),
        author: None,
    }
}

#[test]
fn the_projects_are_told_with_how_each_pull_request_stands_and_what_they_have_none_of() {
    let projects = [
        project(None, "Cox"),
        project(Some(1), "shop"),
        project(Some(2), "notes"),
    ];
    let with = |mut pull: ProjectPull, change: fn(&mut Status)| {
        change(pull.status.as_mut().unwrap());
        pull
    };
    let failed = [
        ("build", CheckState::Passed),
        ("test", CheckState::Failed),
        ("lint", CheckState::Failed),
        ("docs", CheckState::Failed),
        ("e2e", CheckState::Failed),
    ];
    let pulls = [
        with(pull(1, 7, &[("test", CheckState::Pending)]), |status| {
            status.state = PullState::Draft;
        }),
        with(pull(1, 8, &[("test", CheckState::Passed)]), |status| {
            status.review = Some(Review::Required);
        }),
        with(pull(1, 9, &failed), |status| {
            status.review = Some(Review::ChangesRequested);
            status.mergeable = Mergeable::Conflicting;
        }),
        // Cox read nothing of its checks or its reviews: it tells none.
        pull(1, 10, &[]),
        with(pull(1, 11, &[]), |status| status.state = PullState::Merged),
        // One it did not read yet is not known to be open.
        ProjectPull {
            status: None,
            ..pull(1, 12, &[])
        },
    ];

    let told = brief(
        &projects,
        &[],
        &pulls,
        &Glances::default(),
        7,
        Instant::now(),
    );

    assert_eq!(
        told,
        "- shop, in /projects/shop-1\n  \
         open pull requests: tea/shop#7 \"Pull 7\" (a draft, CI runs); \
         tea/shop#8 \"Pull 8\" (CI passed, waits for a review); \
         tea/shop#9 \"Pull 9\" (CI failed: test, lint, docs and 1 more, changes requested, \
         conflicts with its base); \
         tea/shop#10 \"Pull 10\"\n  \
         chats at work or asking: none\n\
         - notes, in /projects/notes-2\n  \
         open pull requests: none that Cox follows\n  \
         chats at work or asking: none\n"
    );
    assert_eq!(
        brief(
            &projects[..1],
            &[],
            &[],
            &Glances::default(),
            7,
            Instant::now()
        ),
        "The human has no project yet.\n"
    );
}

#[test]
fn a_project_that_does_not_say_what_it_is_is_told_by_its_readme_and_last_commits() {
    use crate::testing::{TempDir, git};

    let home = TempDir::new();
    let folder = home.join("shop");
    let repository = folder.join(crate::settings::DIRECTORIES).join("app");
    std::fs::create_dir_all(&repository).unwrap();
    let long = "It takes orders. ".repeat(30);
    std::fs::write(
        repository.join("README.md"),
        format!(
            "# Shop\n\n[![CI](https://ci/badge.svg)](https://ci)\n\n<img src=\"logo.png\">\n\n\
             A shop that\nsells tea.\n{long}\n\n## Install\n\nRun it.\n"
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let ran = git(&repository).args(args).output().unwrap();
        assert!(ran.status.success(), "{args:?}");
    };
    run(&["init", "--quiet"]);
    for subject in ["one", "two", "three", "four"] {
        run(&["commit", "--quiet", "--allow-empty", "-m", subject]);
    }
    let projects = [
        project(None, "Cox"),
        Project {
            folder: folder.clone(),
            ..project(Some(1), "shop")
        },
        Project {
            folder: folder.clone(),
            about: Some("The human said.".to_owned()),
            ..project(Some(2), "said")
        },
    ];
    let mut glances = Glances::default();
    let now = Instant::now();

    // Only the one that says nothing is read, and once while what was
    // read stands.
    assert_eq!(glances.due(&projects, now), std::slice::from_ref(&folder));
    assert_eq!(
        glances.due(&projects, now + Duration::from_secs(59)),
        Vec::<PathBuf>::new()
    );

    let before = brief(&projects, &[], &[], &glances, 7, now);
    assert!(before.starts_with("- shop, in "), "{before}");
    assert!(!before.contains("README"), "nothing is read yet: {before}");

    let read = glance(&folder);
    let start = format!("A shop that sells tea. {long}");
    let cut: String = start.chars().take(README_TOLD).collect();
    assert_eq!(
        read,
        Glance {
            readme: Some(format!("{}…", cut.trim_end())),
            commits: ["four", "three", "two"].map(str::to_owned).to_vec(),
        }
    );
    glances.keep(folder.clone(), read);
    let told = brief(&projects, &[], &[], &glances, 7, now);
    assert!(
        told.contains(&format!(
            "- shop, in {}\n  its README starts: {}…\n  last commits: \"four\"; \
             \"three\"; \"two\"\n",
            folder.display(),
            cut.trim_end()
        )),
        "{told}"
    );
    assert!(
        told.contains("  about: The human said.\n  open pull requests"),
        "what the human set stands alone: {told}"
    );
    assert_eq!(
        glances.due(&projects, now + GLANCE_STANDS),
        [folder],
        "it is read again once that passed"
    );

    // A folder with neither tells neither.
    assert_eq!(glance(&home.join("nowhere")), Glance::default());
    assert_eq!(
        first_paragraph("# Title\n\nTitle 2\n=======\n\n![logo](a.png)\n"),
        None
    );
}

/// What there is to tell of the projects that stand as `projects`,
/// when the human did nothing in the chats directly.
fn told(projects: &str) -> Brief {
    Brief {
        projects: projects.to_owned(),
        direct: None,
        held: None,
        screen: None,
    }
}

/// A chat's slot, going by `key`, named `name`, of the project at
/// `project`, which the human did nothing in.
fn slot(key: u64, name: &str, project: usize) -> Slot {
    let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
    let mut slot = Standing::read(
        kept,
        key,
        None,
        Unseen::default(),
        Vec::new(),
        Habits::default(),
    )
    .slot;
    slot.name = name.to_owned();
    slot.project = project;
    slot.state = State::Idle;
    slot
}

#[test]
fn what_the_human_does_in_a_chat_directly_is_told_from_how_the_chat_stood() {
    let idle = slot(1, "Cart", 1);
    let busy = Slot {
        state: State::Busy,
        ..slot(2, "Tea", 1)
    };
    let done = Slot {
        resolved: Some(cox_core::store::Resolved {
            at: 0,
            by: cox_core::store::ResolvedBy::Human,
        }),
        ..slot(3, "Old", 1)
    };
    let put_away = slot(4, "Away", 1);
    let thread = slot(7, NAME, 0);
    let did = |message: ToDaemon| {
        directly(&message, Some(7), |key| {
            [&idle, &busy, &done, &put_away, &thread]
                .into_iter()
                .find(|slot| slot.key == key)
                .map(|slot| (slot, slot.key == 4))
        })
    };
    let says = |key: u64, text: &str| ToDaemon::Submit {
        key,
        text: text.to_owned(),
        attached: Vec::new(),
        step: None,
    };
    let resolve = |key, resolved| ToDaemon::Resolve { key, resolved };
    let archive = |key, archived| ToDaemon::Archive { key, archived };

    let wrote = |said: &str| Did::Wrote {
        said: said.to_owned(),
    };
    assert_eq!(
        did(says(1, " fix\nthe cart ")),
        Some((1, wrote("fix the cart")))
    );
    let long = "a".repeat(WROTE_TOLD + 1);
    assert_eq!(
        did(says(1, &long)),
        Some((1, wrote(&format!("{}\u{2026}", "a".repeat(WROTE_TOLD)))))
    );
    assert_eq!(did(says(1, " \n")), None);
    assert_eq!(did(ToDaemon::Stop { key: 2 }), Some((2, Did::Stopped)));
    assert_eq!(did(ToDaemon::Stop { key: 1 }), None);
    assert_eq!(did(resolve(1, true)), Some((1, Did::Resolved)));
    assert_eq!(did(resolve(3, true)), None);
    assert_eq!(did(resolve(3, false)), Some((3, Did::Reopened)));
    assert_eq!(did(resolve(1, false)), None);
    assert_eq!(did(archive(1, true)), Some((1, Did::Archived)));
    assert_eq!(did(archive(4, true)), None);
    assert_eq!(did(archive(4, false)), Some((4, Did::BroughtBack)));
    assert_eq!(did(archive(1, false)), None);
    // Nothing is asked where no conversation was read.
    assert_eq!(did(ToDaemon::Choose { key: 2, index: 0 }), None);
    // What is done to the thread, to a chat that is gone, or to none.
    assert_eq!(did(says(7, "hello")), None);
    assert_eq!(did(ToDaemon::Stop { key: 7 }), None);
    assert_eq!(did(says(9, "hello")), None);
    for message in [
        ToDaemon::Watch { key: 1 },
        ToDaemon::Shown {
            key: Some(1),
            project: 1,
        },
        ToDaemon::Rename {
            key: 1,
            name: "Carts".to_owned(),
        },
        ToDaemon::SaveToWiki { key: 1 },
        ToDaemon::Float { open: true },
        ToDaemon::NewProject(wire::Draft::default()),
    ] {
        assert_eq!(did(message.clone()), None, "{message:?}");
    }
}

#[test]
fn what_the_human_did_directly_is_told_the_last_first_since_a_line_last_told_it() {
    let projects = [project(None, "Cox"), project(Some(1), "shop")];
    let at = |second: i64| Timestamp::from_second(1_800_000_000 + second).unwrap();
    let did = |key: u64, name: &str, project: usize, second: i64, did: Did| Slot {
        direct: Some(Direct {
            at: at(second),
            did,
        }),
        ..slot(key, name, project)
    };
    let chats = vec![
        did(1, "Cart", 1, 60, Did::Stopped),
        did(
            2,
            "Tea",
            1,
            180,
            Did::Wrote {
                said: "more tea".to_owned(),
            },
        ),
        slot(3, "Untouched", 1),
        Slot {
            parent: Some(7),
            ..did(4, "Look", 0, 120, Did::Reopened)
        },
        // The thread's own is never told.
        did(7, NAME, 0, 240, Did::Stopped),
    ];
    let archived = [did(5, "Old", 1, 30, Did::Archived)];
    let told = |heard: i64| {
        direct_told(
            &projects,
            &chats,
            &archived,
            7,
            at(heard),
            &TimeZone::UTC,
            Instant::now(),
        )
    };

    let (all, to) = told(0).unwrap();
    assert_eq!(to, at(180));
    let clock = |second: i64| {
        at(second)
            .to_zoned(TimeZone::UTC)
            .strftime("%H:%M")
            .to_string()
    };
    assert_eq!(
        all,
        format!(
            "{DIRECT}\n\
             - \"Tea\" (chat 1), in shop, at {}: the human wrote it a line, which starts: \
             \"more tea\". It stands now: not at work\n\
             - \"Look\" (chat 1), in no project, at {}: the human reopened it. It is theirs \
             now, and reports to you no more. It stands now: not at work\n\
             - \"Cart\" (chat 1), in shop, at {}: the human stopped it. It stands now: not \
             at work\n\
             - \"Old\" (chat 1), in shop, at {}: the human archived it. It stands now: \
             archived",
            clock(180),
            clock(120),
            clock(60),
            clock(30)
        )
    );
    // Only what they did since.
    let (since, to) = told(60).unwrap();
    assert_eq!(to, at(180));
    assert_eq!(since.matches("\n- ").count(), 2, "{since}");
    assert_eq!(told(180), None);

    // The most at once, and how many it leaves out.
    let many: Vec<Slot> = (0..10_u32)
        .map(|chat| {
            did(
                10 + u64::from(chat),
                &format!("Chat {chat}"),
                1,
                60 + i64::from(chat),
                Did::Stopped,
            )
        })
        .collect();
    let (most, to) = direct_told(
        &projects,
        &many,
        &[],
        7,
        at(0),
        &TimeZone::UTC,
        Instant::now(),
    )
    .unwrap();
    assert_eq!(to, at(69));
    let rows: Vec<&str> = most.lines().filter(|row| row.starts_with("- ")).collect();
    assert_eq!(rows.len(), DIRECT_TOLD + 1);
    assert!(rows[0].starts_with("- \"Chat 9\""), "{most}");
    assert!(rows[DIRECT_TOLD - 1].starts_with("- \"Chat 2\""), "{most}");
    assert_eq!(rows[DIRECT_TOLD], "- and 2 more");
}

#[test]
fn what_the_human_did_directly_is_told_under_no_word_the_fake_agent_takes_for_a_cue() {
    for cue in ["wait", "questions", "permission"] {
        assert!(
            !DIRECT
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.to_lowercase().starts_with(cue)),
            "{cue}: {DIRECT}"
        );
    }
}

#[test]
fn a_line_tells_what_the_human_did_directly_once_it_went_whether_the_projects_changed_or_not() {
    let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
    let mut thread = Standing::read(
        kept,
        7,
        None,
        Unseen::default(),
        Vec::new(),
        Habits::default(),
    );
    thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
    let heard = thread.heard();
    let later = heard + jiff::SignedDuration::from_secs(60);
    let with = Brief {
        direct: Some(("They stopped a chat.".to_owned(), later)),
        ..told("- shop\n")
    };

    let line = thread.projects(&with, &TimeZone::UTC);
    assert_eq!(line.says.as_deref(), Some("They stopped a chat."));
    // A line that did not go told nothing.
    assert_eq!(thread.heard(), heard);
    thread.told(&line);
    assert_eq!(thread.heard(), later);
    // An agent that starts is told the projects again, and not what
    // the human did, which it was told once.
    thread.started();
    assert_eq!(thread.heard(), later);
    // A line that tells none of it leaves it there.
    thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
    assert_eq!(thread.heard(), later);
}

#[test]
fn a_line_tells_the_projects_when_they_differ_from_what_a_line_last_told() {
    let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
    let mut thread = Standing::read(
        kept,
        7,
        None,
        Unseen::default(),
        Vec::new(),
        Habits::default(),
    );

    let first = thread.projects(&told("- shop\n"), &TimeZone::UTC);
    assert!(
        first
            .says
            .as_deref()
            .is_some_and(|says| says.starts_with(&format!("{PROJECTS}\n\n- shop\n\n"))),
        "nothing was told yet"
    );
    // A line that did not go told nothing.
    assert!(
        thread
            .projects(&told("- shop\n"), &TimeZone::UTC)
            .says
            .is_some()
    );
    thread.told(&first);
    assert_eq!(
        thread.projects(&told("- shop\n"), &TimeZone::UTC).says,
        None
    );
    assert!(
        thread
            .projects(&told("- shop\n- notes\n"), &TimeZone::UTC)
            .says
            .is_some()
    );
    // An agent that starts has none of it.
    thread.started();
    assert!(
        thread
            .projects(&told("- shop\n"), &TimeZone::UTC)
            .says
            .is_some()
    );
}

#[test]
fn a_line_of_the_human_s_tells_what_the_window_shows_when_it_differs() {
    let kept = Store::in_memory().unwrap().make_standing(NAME).unwrap();
    let mut thread = Standing::read(
        kept,
        7,
        None,
        Unseen::default(),
        Vec::new(),
        Habits::default(),
    );
    thread.told(&thread.projects(&told("- shop\n"), &TimeZone::UTC));
    let shows = |chat: Option<&str>| {
        screen::Before::Screen(Box::new(screen::Screen {
            project: Some("shop".to_owned()),
            chat: chat.map(|title| (title.to_owned(), 12)),
            float: true,
            over: None,
            folder: PathBuf::from("/projects/shop"),
            tabs: 0,
            tab: None,
        }))
    };
    let gone = screen::Before::NoWindow;
    let with = |screen: Option<screen::Before>| Brief {
        screen,
        ..told("- shop\n")
    };
    let says = |thread: &Standing, brief: &Brief| thread.projects(brief, &TimeZone::UTC).says;

    // A line that is not the human's tells nothing of it, and while
    // no window was ever told, nothing is told of none.
    assert_eq!(says(&thread, &with(None)), None);
    assert_eq!(says(&thread, &with(Some(gone.clone()))), None);
    thread.told(&thread.projects(&with(Some(gone.clone())), &TimeZone::UTC));

    let chat = with(Some(shows(Some("Fix the cart"))));
    let first = thread.projects(&chat, &TimeZone::UTC);
    assert_eq!(first.says, Some(shows(Some("Fix the cart")).told()));
    // A line that did not go told nothing.
    assert!(says(&thread, &chat).is_some());
    thread.told(&first);
    assert_eq!(says(&thread, &chat), None);
    // A line of Cox's between leaves what was told as it was.
    thread.told(&thread.projects(&with(None), &TimeZone::UTC));
    assert_eq!(says(&thread, &chat), None);

    assert!(says(&thread, &with(Some(shows(None)))).is_some());
    assert_eq!(
        says(&thread, &with(Some(gone.clone()))),
        Some(screen::NO_WINDOW.to_owned()),
        "the window it was told went"
    );
    // An agent that starts has none of it.
    thread.started();
    assert!(says(&thread, &chat).is_some_and(|says| says.contains(screen::SCREEN)));
}

#[test]
fn a_chat_opens_in_the_one_project_told_that_has_the_name() {
    let projects = [
        project(None, "Cox"),
        project(Some(1), "shop"),
        Project {
            archived: true,
            ..project(Some(2), "put-away")
        },
        project(Some(3), "twin"),
        project(Some(4), "twin"),
        Project {
            deleted: true,
            ..project(Some(5), "gone")
        },
    ];
    let there = "The projects are: shop, twin, twin.";

    assert_eq!(project_named(&projects, Some("shop")), Ok(1));
    assert_eq!(project_named(&projects, Some(" shop ")), Ok(1));
    assert_eq!(
        project_named(&projects, None),
        Err(format!(
            "Say which project the chat opens in, by its name, as `project`. {there}"
        ))
    );
    for unknown in ["tea", "Cox", "put-away", "gone", "Shop"] {
        assert_eq!(
            project_named(&projects, Some(unknown)),
            Err(format!("No project is named \"{unknown}\". {there}"))
        );
    }
    assert_eq!(
        project_named(&projects, Some("twin")),
        Err(format!(
            "2 projects are named \"twin\", in /projects/twin-3 and /projects/twin-4: ask \
             the human which they mean, and to name them apart. {there}"
        ))
    );
    assert_eq!(
        project_named(&projects[..1], Some("shop")),
        Err(
            "The human has no project yet, so there is none to open a chat in: tell them so."
                .to_owned()
        )
    );
}

#[test]
fn its_setup_allows_reading_and_asks_of_the_rest() {
    use crate::agent::setup::{Asked, Decision};
    use cox_acp::ToolKind;

    let policy = setup().policy;
    let asked = |kind| Asked {
        title: "anything",
        kind: Some(kind),
        locations: &[],
        tool: None,
    };

    assert_eq!(policy.decide(asked(ToolKind::Read)), Some(Decision::Allow));
    assert_eq!(
        policy.decide(asked(ToolKind::Search)),
        Some(Decision::Allow)
    );
    assert_eq!(policy.decide(asked(ToolKind::Edit)), None);
    assert_eq!(policy.decide(asked(ToolKind::Execute)), None);
}
