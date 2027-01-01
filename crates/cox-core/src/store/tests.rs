use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, params};

use super::schema::{UPGRADES, VERSION};
use super::turns::STARTS;
use super::*;
use crate::diff::Line;
use crate::entry::{Content, Entry, Step, StepState, ToolCallResult, Wake, WokenBy};
use crate::folder::moved::Moved;
use crate::peer::{Handle, Order, Seq};
use crate::tabs::{KeptTab, KeptTabs};

/// A folder of its own for a test, removed once dropped.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().unwrap()
}

#[test]
fn every_text_of_a_store_another_writes_is_told() {
    let dir = scratch();
    let path = dir.path().join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    let chat = store.add_chat(None, "Fix the cart").unwrap();
    let entry = Entry::Media {
        file: "0123456789abcdef0123456789abcdef.png".to_owned(),
        kind: crate::entry::MediaKind::Image,
        from: "/tmp/shot.png".to_owned(),
        caption: None,
        size: None,
    };
    store.keep_entry(chat, 0, &entry).unwrap();

    let mut told = Vec::new();
    Store::every_text(&path, |text| {
        told.push(String::from_utf8_lossy(text).into_owned());
    })
    .unwrap();

    assert!(told.iter().any(|text| text == "Fix the cart"), "{told:?}");
    assert!(
        told.iter()
            .any(|text| text.contains("0123456789abcdef0123456789abcdef.png")),
        "{told:?}"
    );
    assert!(Store::every_text(&dir.path().join("none.sqlite"), |_| {}).is_err());
}

#[test]
fn a_link_to_a_chat_names_the_chat_it_was_written_for() {
    for number in [0, 12, i64::MAX] {
        let chat = ChatId(number);
        assert_eq!(ChatId::of_link(&chat.link()), Some(chat));
    }
    assert_eq!(ChatId(12).link(), "cox://kept/12");
}

#[test]
fn only_an_address_a_link_to_a_chat_has_names_one() {
    for not_a_link in [
        "cox://kept/",
        "cox://kept/x",
        "cox://kept/12/",
        "cox://kept/12x",
        "cox://kept/-12",
        "cox://kept/+12",
        "cox://kept/12?at=3",
        "cox://kept/12#3",
        "cox://kept/ 12",
        "cox://kept/99999999999999999999",
        "cox://chat/12",
        "COX://kept/12",
        "https://kept/12",
        "kept/12",
        "12",
        "",
    ] {
        assert_eq!(ChatId::of_link(not_a_link), None, "{not_a_link:?}");
    }
}

#[test]
fn keeps_projects_and_chats_in_the_order_they_were_opened() {
    let store = Store::in_memory().unwrap();
    let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
    let notes = store.project(Path::new("/notes"), "notes").unwrap();
    assert_eq!(store.project(Path::new("/src/cox"), "again").unwrap(), cox);

    let first = store.add_chat(Some(notes), "Chat 1").unwrap();
    let second = store.add_chat(None, "Chat 1").unwrap();
    let third = store.add_chat(Some(cox), "Chat 1").unwrap();

    assert_eq!(
        store.projects().unwrap(),
        [
            KeptProject {
                id: cox,
                folder: "/src/cox".into(),
                name: "cox".to_owned(),
                archived: false,
                about: None,
            },
            KeptProject {
                id: notes,
                folder: "/notes".into(),
                name: "notes".to_owned(),
                archived: false,
                about: None,
            },
        ]
    );
    let chats: Vec<_> = store
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| (chat.id, chat.project))
        .collect();
    assert_eq!(
        chats,
        [(first, Some(notes)), (second, None), (third, Some(cox))]
    );
}

#[test]
fn keeps_a_chats_name_and_whether_it_is_put_away() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let kept = |store: &Store| {
        store
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| (chat.name, chat.named, chat.archived))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kept(&store),
        [
            ("Chat 1".to_owned(), Named::Numbered, false),
            ("Chat 2".to_owned(), Named::Numbered, false),
        ]
    );

    store
        .name_chat(chat, "Fix the tests", Named::Agent)
        .unwrap();
    store.archive_chat(other, true).unwrap();
    assert_eq!(
        kept(&store),
        [
            ("Fix the tests".to_owned(), Named::Agent, false),
            ("Chat 2".to_owned(), Named::Numbered, true),
        ]
    );
}

#[test]
fn keeps_whether_the_agent_that_opened_a_chat_heard_its_report_past_closing() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let reports = |path: &Path| {
        Store::open(path)
            .unwrap()
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| chat.report)
            .collect::<Vec<_>>()
    };
    let child = {
        let store = Store::open(&path).unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        store
            .add_chat_under(parent, None, "Chat 2", None, None)
            .unwrap()
    };
    assert_eq!(reports(&path), [None, None]);

    Store::open(&path)
        .unwrap()
        .keep_report(child, Some("pending"))
        .unwrap();
    assert_eq!(reports(&path), [None, Some("pending".to_owned())]);

    Store::open(&path)
        .unwrap()
        .keep_report(child, None)
        .unwrap();
    assert_eq!(reports(&path), [None, None]);
}

#[test]
fn keeps_that_a_chat_shows_the_human_a_page_until_it_is_marked_done() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let shows = |path: &Path| {
        Store::open(path)
            .unwrap()
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| chat.shows)
            .collect::<Vec<_>>()
    };
    let store = Store::open(&path).unwrap();
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let child = store
        .add_chat_under(parent, None, "Chat 2", None, None)
        .unwrap();
    assert_eq!(shows(&path), [false, false]);

    store.keep_shows_page(child).unwrap();
    assert_eq!(shows(&path), [false, true], "past closing");

    store.resolve_chat(child, None).unwrap();
    assert_eq!(shows(&path), [false, true], "reopened, it had none to lose");

    store
        .resolve_chat(child, Some(Resolved::now(ResolvedBy::Human)))
        .unwrap();
    assert_eq!(shows(&path), [false, false]);
}

#[test]
fn a_chat_an_agent_opened_before_cox_kept_whose_it_is_stays_that_agent_s_unless_a_sketch() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    {
        let store = Store::open(&path).unwrap();
        let parent = store.add_chat(None, "Chat 1").unwrap();
        store
            .add_chat_under(parent, None, "Chat 2", None, None)
            .unwrap();
        store
            .add_chat_under(parent, None, "Chat 3", Some(r#"{"sketch":null}"#), None)
            .unwrap();
        store
            .add_chat_under(parent, None, "Chat 4", Some(r#"{"sketch":"empty"}"#), None)
            .unwrap();
    }
    // As the Cox of version 29 left it.
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "ALTER TABLE chats DROP COLUMN shows;
                 DROP INDEX starts;
                 DROP TABLE habits;
                 DROP INDEX woke;
                 DROP TABLE wakes;
                 DROP TABLE standing;
                 DROP TABLE guests;
                 DROP TABLE outbox;
                 DROP TABLE away;
                 DROP INDEX entries_since;
                 ALTER TABLE chats DROP COLUMN rev;
                 ALTER TABLE entries DROP COLUMN rev;
                 ALTER TABLE turns DROP COLUMN rev;
                 ALTER TABLE chats DROP COLUMN report;
                 PRAGMA user_version = 29;",
        )
        .unwrap();

    let reports: Vec<_> = Store::open(&path)
        .unwrap()
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| chat.report)
        .collect();
    let working = Some("working".to_owned());
    assert_eq!(reports, [None, working.clone(), working, None]);
}

#[test]
fn keeps_whether_a_chat_is_resolved_and_by_whom_past_closing() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let resolved = |path: &Path| {
        Store::open(path)
            .unwrap()
            .chats()
            .unwrap()
            .into_iter()
            .map(|chat| chat.resolved)
            .collect::<Vec<_>>()
    };
    let (chat, other) = {
        let store = Store::open(&path).unwrap();
        (
            store.add_chat(None, "Chat 1").unwrap(),
            store.add_chat(None, "Chat 2").unwrap(),
        )
    };
    assert_eq!(resolved(&path), [None, None]);

    let by_human = Resolved {
        at: 1_000,
        by: ResolvedBy::Human,
    };
    let by_agent = Resolved {
        at: 2_000,
        by: ResolvedBy::Agent,
    };
    {
        let store = Store::open(&path).unwrap();
        store.resolve_chat(chat, Some(by_human)).unwrap();
        store.resolve_chat(chat, Some(by_human)).unwrap();
        store.resolve_chat(other, Some(by_agent)).unwrap();
    }
    assert_eq!(resolved(&path), [Some(by_human), Some(by_agent)]);

    Store::open(&path)
        .unwrap()
        .resolve_chat(other, None)
        .unwrap();
    assert_eq!(resolved(&path), [Some(by_human), None]);
}

#[test]
fn keeps_the_chat_shown_last_of_each_project_and_the_project_chosen_last() {
    let folder = scratch();
    let path = folder.path().join("chats.sqlite");
    let (cox, second, own) = {
        let store = Store::open(&path).unwrap();
        let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
        let first = store.add_chat(Some(cox), "Chat 1").unwrap();
        let second = store.add_chat(Some(cox), "Chat 2").unwrap();
        let own = store.add_chat(None, "Chat 1").unwrap();
        assert_eq!(store.shown().unwrap(), []);
        store.keep_shown(Some(cox), Some(first)).unwrap();
        store.keep_shown(Some(cox), Some(second)).unwrap();
        store.keep_shown(None, Some(own)).unwrap();
        // Choosing the project again with no chat shown keeps the
        // chat of it shown before.
        store.keep_shown(Some(cox), None).unwrap();
        (cox, second, own)
    };
    let shown: Vec<_> = Store::open(&path)
        .unwrap()
        .shown()
        .unwrap()
        .into_iter()
        .map(|shown| (shown.project, shown.chat))
        .collect();
    assert_eq!(shown, [(None, Some(own)), (Some(cox), Some(second))]);
}

#[test]
fn keeps_how_and_when_each_turn_ended_until_its_project_goes() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/src/app"), "app").unwrap();
    let chat = store.add_chat(Some(app), "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let stopped = TurnEnd {
        at: 20,
        how: Ended::Stopped,
        why: None,
    };
    let done = TurnEnd {
        at: 10,
        how: Ended::Done,
        why: None,
    };
    store.keep_turn_end(chat, &stopped).unwrap();
    store.keep_turn_end(chat, &done).unwrap();
    store
        .keep_turn_end(
            other,
            &TurnEnd {
                at: 15,
                how: Ended::Failed,
                why: Some("lost".to_owned()),
            },
        )
        .unwrap();

    assert_eq!(store.turns(chat).unwrap(), [done, stopped]);
    assert_eq!(Ended::from_word("what a newer Cox says"), Ended::Other);

    store.delete_project(app).unwrap();
    assert_eq!(store.turns(chat).unwrap(), []);
    assert_eq!(store.turns(other).unwrap().len(), 1);
    assert_eq!(store.turns(other).unwrap()[0].why.as_deref(), Some("lost"));
}

#[test]
fn a_chat_is_cut_off_by_its_last_turn_or_by_coxd_going_after_a_line() {
    let store = Store::in_memory().unwrap();
    let end = |at, how| TurnEnd { at, how, why: None };
    let chat = |name| store.add_chat(None, name).unwrap();
    let later = now() + 60_000;

    // Its last turn hit a limit, though one before it was done.
    let limited = chat("limited");
    store.keep_turn_end(limited, &end(10, Ended::Done)).unwrap();
    let hit = TurnEnd {
        at: 20,
        how: Ended::Limited,
        why: Some("You've hit your limit".to_owned()),
    };
    store.keep_turn_end(limited, &hit).unwrap();
    // Failed once, then done: not cut off now.
    let again = chat("again");
    store.keep_turn_end(again, &end(10, Ended::Failed)).unwrap();
    store
        .keep_turn_end(again, &end(later, Ended::Done))
        .unwrap();
    // Stopped by the human, or refused: not cut off.
    let stopped = chat("stopped");
    store
        .keep_turn_end(stopped, &end(10, Ended::Stopped))
        .unwrap();
    let refused = chat("refused");
    store
        .keep_turn_end(refused, &end(10, Ended::Refused))
        .unwrap();
    // Sent a line after its last turn ended, with no end after it:
    // coxd went as it ran.
    let went = chat("went");
    store.keep_turn_end(went, &end(10, Ended::Done)).unwrap();
    store
        .keep_entry(went, 0, &Entry::Human("Go on.".to_owned()))
        .unwrap();
    store
        .keep_entry(went, 1, &Entry::Reply("Half".to_owned()))
        .unwrap();
    // Done after its line, or only replying since: not cut off.
    let replied = chat("replied");
    store
        .keep_entry(replied, 0, &Entry::Human("Hi.".to_owned()))
        .unwrap();
    store
        .keep_turn_end(replied, &end(later, Ended::Done))
        .unwrap();
    // Cut off, but marked done.
    let resolved = chat("resolved");
    store
        .keep_turn_end(resolved, &end(10, Ended::Failed))
        .unwrap();
    store
        .resolve_chat(
            resolved,
            Some(Resolved {
                at: 30,
                by: ResolvedBy::Human,
            }),
        )
        .unwrap();
    // Never a turn kept, as of an older Cox, opened before any turn's
    // end was kept.
    let old = chat("old");
    store
        .keep_entry(old, 0, &Entry::Human("Hi.".to_owned()))
        .unwrap();
    store
        .connection
        .execute("UPDATE chats SET created = 5 WHERE id = ?1", [old.0])
        .unwrap();
    // Sent its first line, with no end after it: coxd went as its
    // first turn ran.
    let first = chat("first");
    store
        .keep_entry(first, 0, &Entry::Human("Look.".to_owned()))
        .unwrap();
    // Opened, and sent nothing yet.
    chat("unsent");
    // Its turn hit a limit, then it was sent a line, with no end
    // after it: coxd went as that turn ran.
    let again_went = chat("again went");
    store
        .keep_turn_end(again_went, &end(10, Ended::Limited))
        .unwrap();
    store
        .keep_entry(again_went, 0, &Entry::Human("Go on.".to_owned()))
        .unwrap();

    // Woken, with no end after it: coxd went as the wake's turn ran.
    let woken = chat("woken");
    let wake = Wake {
        at: 0,
        by: WokenBy::Schedule {
            name: "hourly".to_owned(),
        },
        line: "Look.".to_owned(),
    };
    store.keep_entry(woken, 0, &Entry::Wake(wake)).unwrap();

    let cut = store.cut_off().unwrap();
    assert_eq!(cut.len(), 5, "{cut:?}");
    assert_eq!(cut[0], (limited, hit));
    for (at, chat) in [(1, went), (2, first), (3, again_went), (4, woken)] {
        assert_eq!(cut[at].0, chat);
        assert_eq!(cut[at].1.how, Ended::Closed);
        assert_eq!(cut[at].1.why.as_deref(), Some(COXD_WENT));
        assert!(cut[at].1.at > 10);
    }
    assert!(Ended::Limited.cuts_off() && Ended::Closed.cuts_off());
    assert!(!Ended::Done.cuts_off() && !Ended::Stopped.cuts_off());
}

#[test]
fn no_chat_is_cut_off_in_what_a_cox_that_kept_no_turn_s_end_kept() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    store
        .keep_entry(chat, 0, &Entry::Human("hello".to_owned()))
        .unwrap();

    assert_eq!(store.cut_off().unwrap(), []);
}

#[test]
fn a_project_deleted_forgets_the_chat_shown_of_it() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/src/app"), "app").unwrap();
    let chat = store.add_chat(Some(app), "Chat 1").unwrap();
    store.keep_shown(Some(app), Some(chat)).unwrap();
    store.keep_shown(None, None).unwrap();

    store.delete_project(app).unwrap();

    let shown: Vec<_> = store
        .shown()
        .unwrap()
        .into_iter()
        .map(|shown| (shown.project, shown.chat))
        .collect();
    assert_eq!(shown, [(None, None)]);
}

#[test]
fn a_chat_last_moved_when_its_last_entry_was_written_or_else_when_opened() {
    let store = Store::in_memory().unwrap();
    let quiet = store.add_chat(None, "Chat 1").unwrap();
    let said = store.add_chat(None, "Chat 2").unwrap();
    store
        .keep_entry(said, 0, &Entry::Human("first".to_owned()))
        .unwrap();
    store
        .connection
        .execute("UPDATE entries SET at = 5000 WHERE chat = ?1", [said.0])
        .unwrap();
    store
        .connection
        .execute("UPDATE chats SET created = 1000", [])
        .unwrap();

    let active: Vec<_> = store
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| (chat.id, chat.active))
        .collect();
    assert_eq!(active, [(quiet, 1000), (said, 5000)]);
}

#[test]
fn keeps_each_entry_as_it_last_was() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let call = |result| Entry::ToolCall {
        id: "call-1".to_owned(),
        title: "Edit x.txt".to_owned(),
        command: false,
        about: None,
        content: vec![Content::Diff {
            path: "/work/x.txt".to_owned(),
            lines: vec![Line::Removed("one".to_owned()), Line::Added("1".to_owned())],
        }],
        result,
    };

    store
        .keep_entry(chat, 0, &Entry::Human("edit".to_owned()))
        .unwrap();
    store.keep_entry(chat, 1, &call(None)).unwrap();
    store
        .keep_entry(chat, 2, &Entry::Reply("Done".to_owned()))
        .unwrap();
    store
        .keep_entry(chat, 1, &call(Some(ToolCallResult::Completed)))
        .unwrap();
    store
        .keep_entry(other, 0, &Entry::Note("[EndTurn]".to_owned()))
        .unwrap();

    assert_eq!(
        store.entries(chat).unwrap(),
        [
            Entry::Human("edit".to_owned()),
            call(Some(ToolCallResult::Completed)),
            Entry::Reply("Done".to_owned()),
        ]
    );
}

#[test]
fn keeps_what_the_agent_thought_and_planned() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let said = [
        Entry::Thought("Read it first.".to_owned()),
        Entry::Plan(vec![
            Step {
                text: "Read the code".to_owned(),
                state: StepState::Completed,
                since: None,
                started: None,
                id: None,
            },
            Step {
                text: "Fix it".to_owned(),
                state: StepState::InProgress,
                since: None,
                started: None,
                id: None,
            },
        ]),
    ];
    for (number, entry) in said.iter().enumerate() {
        store.keep_entry(chat, number, entry).unwrap();
    }

    assert_eq!(store.entries(chat).unwrap(), said);
}

#[test]
fn keeps_the_stage_of_a_folder_with_the_chat_of_each_tab() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let folder = Path::new("/work");
    assert_eq!(store.stage(folder).unwrap(), None);

    let tabs = KeptTabs {
        tabs: vec![
            KeptTab::Files {
                open: Vec::new(),
                checkouts: Vec::new(),
                branches: Vec::new(),
                shown: None,
            },
            KeptTab::Markdown {
                path: "/work/plan.md".into(),
            },
        ],
        shown: 1,
        owners: vec![None, Some(chat)],
        ids: Vec::new(),
        given: None,
    };
    store.keep_stage(folder, &tabs).unwrap();
    assert_eq!(store.stage(folder).unwrap(), Some(tabs.clone()));
    let shown = KeptTabs { shown: 0, ..tabs };
    store.keep_stage(folder, &shown).unwrap();
    assert_eq!(store.stage(folder).unwrap(), Some(shown));
    assert_eq!(store.stage(Path::new("/elsewhere")).unwrap(), None);
}

#[test]
fn the_stage_of_a_project_takes_in_those_its_worktrees_had_once() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let project = Path::new("/work/shop");
    let page = |url: &str| KeptTab::Page {
        url: url.to_owned(),
        title: String::new(),
    };
    let kept = |tabs: Vec<KeptTab>, owner: Option<ChatId>| KeptTabs {
        owners: vec![owner; tabs.len()],
        tabs,
        ..KeptTabs::default()
    };
    store
        .keep_stage(project, &kept(vec![page("https://staging/")], None))
        .unwrap();
    let fix = Path::new("/work/shop/worktrees/app/fix");
    store
        .keep_stage(fix, &kept(vec![page("file:///mock.html")], Some(chat)))
        .unwrap();
    let add = Path::new("/work/shop/worktrees/app/add");
    store
        .keep_stage(add, &kept(vec![page("http://localhost/")], None))
        .unwrap();
    // Not where Cox makes a worktree of the project.
    let apart = Path::new("/work/shop/worktrees/app/fix/src");
    store.keep_stage(apart, &KeptTabs::default()).unwrap();
    let other = Path::new("/work/other/worktrees/app/fix");
    store.keep_stage(other, &KeptTabs::default()).unwrap();

    let all = store.stage(project).unwrap().unwrap();

    assert_eq!(
        all.tabs,
        [
            page("https://staging/"),
            page("http://localhost/"),
            page("file:///mock.html")
        ]
    );
    let owners: Vec<_> = (0..3).map(|index| all.owner(index)).collect();
    assert_eq!(owners, [None, None, Some(chat)]);
    let mut ids: Vec<_> = (0..3).map(|index| all.id(index)).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3, "no two tabs go by the same name");
    assert_eq!(all.shown, 0);

    assert_eq!(store.stage(project).unwrap(), Some(all), "once");
    assert_eq!(store.stage_kept(fix).unwrap(), None);
    assert_eq!(store.stage_kept(add).unwrap(), None);
    assert!(store.stage_kept(apart).unwrap().is_some());
    assert!(store.stage_kept(other).unwrap().is_some());
}

#[test]
fn the_stage_of_a_project_takes_in_its_worktrees_tabs_but_the_page_each_showed_first() {
    let store = Store::in_memory().unwrap();
    let project = Path::new("/work/shop");
    let page = |url: &str| KeptTab::Page {
        url: url.to_owned(),
        title: String::new(),
    };
    let activity = || page("cox://activity/");
    store
        .keep_stage(
            project,
            &KeptTabs {
                tabs: vec![activity()],
                ..KeptTabs::default()
            },
        )
        .unwrap();
    let mut chats = Vec::new();
    for name in ["add", "fix", "tidy"] {
        let chat = store.add_chat(None, name).unwrap();
        chats.push(chat);
        let worktree = project.join("worktrees/app").join(name);
        let tabs = KeptTabs {
            tabs: vec![
                activity(),
                KeptTab::Markdown {
                    path: worktree.join("plan.md"),
                },
                page(&format!("http://localhost/{name}")),
            ],
            owners: vec![None, Some(chat), None],
            shown: 1,
            ..KeptTabs::default()
        };
        store.keep_stage(&worktree, &tabs).unwrap();
    }

    let all = store.stage(project).unwrap().unwrap();

    let plan = |name: &str| KeptTab::Markdown {
        path: project.join("worktrees/app").join(name).join("plan.md"),
    };
    assert_eq!(
        all.tabs,
        [
            activity(),
            plan("add"),
            page("http://localhost/add"),
            plan("fix"),
            page("http://localhost/fix"),
            plan("tidy"),
            page("http://localhost/tidy"),
        ]
    );
    let owners: Vec<_> = (0..7).map(|index| all.owner(index)).collect();
    assert_eq!(
        owners,
        [
            None,
            Some(chats[0]),
            None,
            Some(chats[1]),
            None,
            Some(chats[2]),
            None
        ]
    );
    assert_eq!(all.shown, 0, "the tab shown stays");
    for name in ["add", "fix", "tidy"] {
        let worktree = project.join("worktrees/app").join(name);
        assert_eq!(store.stage_kept(&worktree).unwrap(), None);
    }
    assert_eq!(store.stage(project).unwrap(), Some(all), "once");
}

#[test]
fn a_stage_kept_with_a_page_of_cox_many_times_has_it_once_from_then_on() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let folder = Path::new("/work/shop");
    let kept = |shown: usize| -> KeptTabs {
        serde_json::from_str(&format!(
            r#"{{"tabs":[{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"https://docs/","title":"Docs"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"terminal":{{"title":"sh"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"cox://map/","title":"Map"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"page":{{"url":"cox://map/","title":"Map"}}}},{{"page":{{"url":"cox://activity/","title":"Activity"}}}},{{"markdown":{{"path":"/work/shop/plan.md"}}}}],"shown":{shown},"owners":[null,null,null,{chat},null,null,null,null,null,{chat}],"ids":[1,3,4,6,7,9,12,13,15,16],"given":20}}"#,
            chat = chat.0,
        ))
        .unwrap()
    };
    let names = |tabs: &KeptTabs| -> Vec<String> {
        (0..tabs.tabs.len())
            .map(|index| tabs.id(index).to_string())
            .collect()
    };

    // The tab shown is one of the page's, a late one.
    store.keep_stage(folder, &kept(6)).unwrap();
    let once = store.stage(folder).unwrap().unwrap();
    assert_eq!(names(&once), ["1", "3", "6", "9", "16"]);
    assert_eq!(
        once.tabs
            .iter()
            .filter(|tab| tab.seeing().name() == "activity")
            .count(),
        1
    );
    let owners: Vec<_> = (0..5).map(|index| once.owner(index)).collect();
    assert_eq!(owners, [None, None, Some(chat), None, Some(chat)]);
    assert_eq!(once.shown, 0, "the page that stays is shown");
    assert_eq!(once.given, kept(6).given);
    assert_eq!(store.stage_kept(folder).unwrap(), Some(once.clone()));
    let wrote = store.connection.total_changes();
    assert_eq!(store.stage(folder).unwrap(), Some(once));
    assert_eq!(store.connection.total_changes(), wrote, "kept once");

    // The tab shown is another, after many of the page's.
    store.keep_stage(folder, &kept(9)).unwrap();
    let once = store.stage(folder).unwrap().unwrap();
    assert_eq!(names(&once), ["1", "3", "6", "9", "16"]);
    assert_eq!(once.shown, 4, "the tab shown is shown still");
    assert_eq!(
        once.tabs[4],
        KeptTab::Markdown {
            path: "/work/shop/plan.md".into()
        }
    );
    assert_eq!(store.stage_kept(folder).unwrap(), Some(once));
}

#[test]
fn a_stage_keeps_a_web_page_twice_and_the_pages_of_its_chats() {
    let store = Store::in_memory().unwrap();
    let one = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let folder = Path::new("/work/shop");
    let page = |url: &str| KeptTab::Page {
        url: url.to_owned(),
        title: String::new(),
    };
    let tabs = KeptTabs {
        tabs: vec![
            page("https://docs/"),
            page("https://docs/"),
            page("cox://map/"),
            page("cox://map/"),
        ],
        owners: vec![None, None, Some(one), Some(other)],
        shown: 3,
        ..KeptTabs::default()
    };
    store.keep_stage(folder, &tabs).unwrap();

    assert_eq!(store.stage(folder).unwrap(), Some(tabs));
}

#[test]
fn a_stage_kept_before_its_tabs_had_names_has_a_page_of_cox_once_too() {
    let store = Store::in_memory().unwrap();
    let folder = Path::new("/work/shop");
    let kept: KeptTabs = serde_json::from_str(
        r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},"mac_windows",{"page":{"url":"cox://activity/","title":"Activity"}},"android_devices"],"shown":3}"#,
    )
    .unwrap();
    store.keep_stage(folder, &kept).unwrap();

    let once = store.stage(folder).unwrap().unwrap();

    let ids: Vec<String> = (0..3).map(|index| once.id(index).to_string()).collect();
    assert_eq!(ids, ["1", "2", "4"], "their places, as they were named by");
    assert_eq!(once.shown, 2);
    assert_eq!(
        crate::tabs::TabIds::past(&once).give().to_string(),
        "5",
        "past the place of the page that is gone"
    );
    assert_eq!(store.stage(folder).unwrap(), Some(once));
}

#[test]
fn a_project_with_no_stage_of_its_own_takes_in_its_worktree_s() {
    let store = Store::in_memory().unwrap();
    let project = Path::new("/work/shop");
    assert_eq!(store.stage(project).unwrap(), None);
    let tabs = KeptTabs {
        tabs: vec![KeptTab::MacWindows],
        ..KeptTabs::default()
    };
    store
        .keep_stage(Path::new("/work/shop/worktrees/app/fix"), &tabs)
        .unwrap();

    let all = store.stage(project).unwrap().unwrap();

    assert_eq!(all.tabs, tabs.tabs);
}

#[test]
fn a_project_is_archived_and_deleted_with_its_chats() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/work/app"), "app").unwrap();
    let notes = store.project(Path::new("/work/notes"), "notes").unwrap();
    let opener = store.add_chat(Some(app), "Chat 1").unwrap();
    store
        .add_chat_under(opener, Some(app), "Chat 2", None, None)
        .unwrap();
    let elsewhere = store
        .add_chat_under(opener, Some(notes), "Chat 1", None, None)
        .unwrap();
    store
        .keep_entry(opener, 0, &Entry::Human("hello".to_owned()))
        .unwrap();
    store
        .keep_stage(Path::new("/work/app"), &KeptTabs::default())
        .unwrap();

    store.archive_project(app, true).unwrap();
    let archived = |store: &Store| {
        store
            .projects()
            .unwrap()
            .into_iter()
            .map(|project| (project.name, project.archived))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        archived(&store),
        [("app".to_owned(), true), ("notes".to_owned(), false)]
    );
    store.archive_project(app, false).unwrap();
    assert_eq!(
        archived(&store),
        [("app".to_owned(), false), ("notes".to_owned(), false)]
    );

    store.delete_project(app).unwrap();
    assert_eq!(archived(&store), [("notes".to_owned(), false)]);
    let chats = store.chats().unwrap();
    assert_eq!(
        chats
            .iter()
            .map(|chat| (chat.id, chat.parent))
            .collect::<Vec<_>>(),
        [(elsewhere, None)]
    );
    assert_eq!(store.entries(opener).unwrap(), []);
    assert_eq!(store.stage(Path::new("/work/app")).unwrap(), None);
    // Its folder can be a project again.
    assert_ne!(store.project(Path::new("/work/app"), "app").unwrap(), app);
}

#[test]
fn keeps_what_a_project_is() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/work/app"), "app").unwrap();
    let about = |store: &Store| store.projects().unwrap()[0].about.clone();
    assert_eq!(about(&store), None);
    store
        .keep_about(app, Some("A shop that sells tea."))
        .unwrap();
    assert_eq!(about(&store).as_deref(), Some("A shop that sells tea."));
    // It moves with the project's folder.
    store
        .move_project(app, Path::new("/work/tea"), "tea")
        .unwrap();
    assert_eq!(about(&store).as_deref(), Some("A shop that sells tea."));
    store.keep_about(app, None).unwrap();
    assert_eq!(about(&store), None);
}

#[test]
fn keeps_the_pull_requests_a_project_holds_and_how_each_stood() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let (app, opener) = {
        let store = Store::open(&path).unwrap();
        let app = store.project(Path::new("/work/app"), "app").unwrap();
        let opener = store.add_chat(Some(app), "ship").unwrap();
        store
            .keep_pull(Some(app), "o/app", 7, Some(opener), 100)
            .unwrap();
        store.keep_pull(None, "o/cox", 8, None, 200).unwrap();
        // Kept once: the first that saw it opened it.
        store.keep_pull(Some(app), "o/app", 7, None, 300).unwrap();
        store
            .keep_pull_status("o/app", 7, &"failed".to_owned(), None)
            .unwrap();
        store
            .keep_pull_status("o/cox", 8, &"merged".to_owned(), Some(1_000))
            .unwrap();
        (app, opener)
    };

    // It holds them past a restart.
    let store = Store::open(&path).unwrap();
    let pulls = store.pulls::<String>(0).unwrap();
    assert_eq!(
        pulls,
        [
            KeptPull {
                project: Some(app),
                repo: "o/app".to_owned(),
                number: 7,
                author: Some(opener),
                added: 100,
                status: Some("failed".to_owned()),
            },
            KeptPull {
                project: None,
                repo: "o/cox".to_owned(),
                number: 8,
                author: None,
                added: 200,
                status: Some("merged".to_owned()),
            },
        ]
    );
    // One merged or closed long ago is left out.
    let open: Vec<u64> = store
        .pulls::<String>(2_000)
        .unwrap()
        .into_iter()
        .map(|pull| pull.number)
        .collect();
    assert_eq!(open, [7]);
    // They go with the project.
    store.delete_project(app).unwrap();
    assert_eq!(store.pulls::<String>(0).unwrap().len(), 1);
}

#[test]
fn a_pull_request_found_with_no_chat_takes_the_chat_seen_to_open_it_once() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/work/app"), "app").unwrap();
    let shop = store.project(Path::new("/work/shop"), "shop").unwrap();
    let opener = store.add_chat(Some(app), "ship").unwrap();
    let other = store.add_chat(Some(app), "other").unwrap();
    store.keep_pull(Some(shop), "o/app", 7, None, 100).unwrap();
    store
        .keep_pull_author(Some(app), "o/app", 7, opener)
        .unwrap();
    // Not again: the first chat seen to open it keeps it.
    store
        .keep_pull_author(Some(app), "o/app", 7, other)
        .unwrap();
    let [pull] = &store.pulls::<String>(0).unwrap()[..] else {
        panic!();
    };
    assert_eq!((pull.project, pull.author), (Some(app), Some(opener)));
}

#[test]
fn keeps_the_branch_each_directory_of_a_project_is_compared_with() {
    let store = Store::in_memory().unwrap();
    let app = store.project(Path::new("/work/app"), "app").unwrap();
    let shop = store.project(Path::new("/work/shop"), "shop").unwrap();
    let bases = |store: &Store, folder: &str| store.bases(Path::new(folder)).unwrap();
    store.keep_base(app, "web", Some("origin/main")).unwrap();
    store.keep_base(app, "web", Some("origin/release")).unwrap();
    store.keep_base(app, "", Some("develop")).unwrap();
    store.keep_base(shop, "web", Some("main")).unwrap();

    assert_eq!(
        bases(&store, "/work/app"),
        [
            (String::new(), "develop".to_owned()),
            ("web".to_owned(), "origin/release".to_owned()),
        ]
    );
    assert_eq!(bases(&store, "/elsewhere"), []);
    // They move with the project's folder.
    store
        .move_project(app, Path::new("/work/tea"), "tea")
        .unwrap();
    assert_eq!(bases(&store, "/work/tea").len(), 2);
    store.keep_base(app, "", None).unwrap();
    assert_eq!(
        bases(&store, "/work/tea"),
        [("web".to_owned(), "origin/release".to_owned())]
    );
    // And go with it.
    store.delete_project(app).unwrap();
    assert_eq!(bases(&store, "/work/tea"), []);
    assert_eq!(bases(&store, "/work/shop").len(), 1);
}

#[test]
fn the_tabs_of_a_stage_follow_a_folder_in_it_that_moved() {
    let store = Store::in_memory().unwrap();
    let folder = Path::new("/work/app");
    let tabs = |path: &str| KeptTabs {
        tabs: vec![
            KeptTab::File {
                path: path.into(),
                lines: None,
                branch: None,
            },
            KeptTab::Markdown {
                path: "/work/app/directories/lib/plan.md".into(),
            },
        ],
        shown: 0,
        owners: vec![None, None],
        ids: Vec::new(),
        given: None,
    };
    store
        .keep_stage(folder, &tabs("/work/app/directories/app/src/main.rs"))
        .unwrap();
    let moved = Moved {
        from: Path::new("/work/app/directories/app"),
        to: Path::new("/work/app/directories/shop"),
    };
    store.move_in_stage(folder, moved).unwrap();
    assert_eq!(
        store.stage(folder).unwrap(),
        Some(tabs("/work/app/directories/shop/src/main.rs"))
    );
    // A folder with no stage kept has none still.
    store.move_in_stage(Path::new("/elsewhere"), moved).unwrap();
    assert_eq!(store.stage(Path::new("/elsewhere")).unwrap(), None);
}

#[test]
fn a_project_moves_to_another_folder_with_its_stage() {
    let store = Store::in_memory().unwrap();
    let project = store.project(Path::new("/work/app"), "app").unwrap();
    let other = store.project(Path::new("/work/other"), "other").unwrap();
    let chat = store.add_chat(Some(project), "Chat 1").unwrap();
    store.keep_session(chat, "s-1").unwrap();
    let tabs = KeptTabs {
        tabs: vec![KeptTab::Markdown {
            path: "/work/app/plan.md".into(),
        }],
        shown: 0,
        owners: vec![Some(chat)],
        ids: Vec::new(),
        given: None,
    };
    store.keep_stage(Path::new("/work/app"), &tabs).unwrap();

    assert!(
        store
            .move_project(project, Path::new("/work/other"), "other")
            .is_err()
    );
    store
        .move_project(project, Path::new("/src/app-2"), "app-2")
        .unwrap();
    let projects = store.projects().unwrap();
    assert_eq!(projects[0].folder, Path::new("/src/app-2"));
    assert_eq!(projects[0].name, "app-2");
    assert_eq!(projects[1].id, other);
    assert_eq!(store.stage(Path::new("/work/app")).unwrap(), None);
    let moved = KeptTabs {
        tabs: vec![KeptTab::Markdown {
            path: "/src/app-2/plan.md".into(),
        }],
        ..tabs
    };
    assert_eq!(store.stage(Path::new("/src/app-2")).unwrap(), Some(moved));
    // The chat stays the project's, and its session is the daemon's
    // to forget.
    assert_eq!(store.chats().unwrap()[0].project, Some(project));
    store.forget_session(chat).unwrap();
    assert_eq!(store.session(chat).unwrap(), None);
}

#[test]
fn keeps_the_session_of_a_chats_agent() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.session(chat).unwrap(), None);

    store.keep_session(chat, "session-1").unwrap();
    assert_eq!(store.session(chat).unwrap().as_deref(), Some("session-1"));
}

#[test]
fn keeps_where_a_chats_session_runs_subagents() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.subagents(chat).unwrap(), None);

    store.keep_subagents(chat, "chats").unwrap();
    assert_eq!(store.subagents(chat).unwrap().as_deref(), Some("chats"));
}

#[test]
fn reads_what_an_earlier_cox_kept_of_its_merge_button_as_a_note() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let human = Entry::Human("fix it".to_owned());
    let asked = Entry::Cox("Merge it.".to_owned());
    store.keep_entry(chat, 0, &human).unwrap();
    store
        .connection
        .execute(
            r#"INSERT INTO entries (chat, number, at, entry) VALUES (?1, 1, 0, '"merge"')"#,
            params![chat.0],
        )
        .unwrap();
    store.keep_entry(chat, 2, &asked).unwrap();
    let note = Entry::Note("You asked the agent to merge what it made.".to_owned());

    assert_eq!(
        store.entries(chat).unwrap(),
        [human, note.clone(), asked.clone()]
    );
    assert_eq!(store.turn_after(chat, 0).unwrap(), (vec![note], true));
}

/// Puts `entry`, as an earlier Cox wrote it, as the `number`th of `chat`.
fn keep_written(store: &Store, chat: ChatId, number: i64, entry: &str) {
    store
        .connection
        .execute(
            "INSERT INTO entries (chat, number, at, entry) VALUES (?1, ?2, 0, ?3)",
            params![chat.0, number, entry],
        )
        .unwrap();
}

#[test]
fn reads_the_chat_of_an_earlier_cox_that_worked_toward_a_goal() {
    use crate::entry::CheckState;
    let store = Store::in_memory().unwrap();
    let toward_command = store.add_chat(None, "Chat 1").unwrap();
    let toward_words = store.add_chat(None, "Chat 2").unwrap();
    store
        .connection
        .execute_batch(
            "UPDATE chats SET goal_command = 'cargo xtask ci' WHERE id = 1;
                 UPDATE chats SET goal_words = 'The greeting names the user.' WHERE id = 2;",
        )
        .unwrap();
    let written = [
        r#"{"human":"fix it"}"#,
        r#"{"note":"Goal: until `cargo xtask ci` passes."}"#,
        r#"{"proposal":{"goal":"$ make","why":"make builds it","answer":null}}"#,
        r#"{"proposal":{"goal":"The greeting names the user.","why":null,"answer":"changed"}}"#,
        r#"{"proposal":{"goal":"$ make test","why":null,"answer":"set"}}"#,
        r#"{"proposal":{"goal":"$ make all","why":"it builds all","answer":"dismissed"}}"#,
        r#"{"checks":[{"name":"goal","state":"failed","said":"exit code 2"},{"name":"lint","state":"waiting"}]}"#,
        r#"{"cox":"Goal not met: `cargo xtask ci` exit code 2. Go on until it passes."}"#,
        r#"{"checks":[{"name":"goal","state":"passed"}]}"#,
        r#"{"note":"Goal met: `cargo xtask ci` passed."}"#,
        r#"{"event":{"on":"goal.met","checks":[{"name":"docs","state":"passed"}]}}"#,
        r#"{"keep":{"why":"The goal is met.","kept":true}}"#,
    ];
    for (number, entry) in (0..).zip(written) {
        keep_written(&store, toward_command, number, entry);
    }

    let chats = store.chats().unwrap();
    assert_eq!(
        chats.iter().map(|chat| chat.id).collect::<Vec<_>>(),
        [toward_command, toward_words]
    );
    let note = |said: &str| Entry::Note(said.to_owned());
    let check = |name: &str, state, said: Option<&str>| crate::entry::Check {
        name: name.to_owned(),
        state,
        said: said.map(str::to_owned),
    };
    let read = [
        Entry::Human("fix it".to_owned()),
        note("Goal: until `cargo xtask ci` passes."),
        note("The agent proposed a goal for the chat: $ make (make builds it)"),
        note(
            "The agent proposed a goal for the chat, and you changed it and set that: \
                 The greeting names the user.",
        ),
        note("The agent proposed a goal for the chat, and you set it: $ make test"),
        note(
            "The agent proposed a goal for the chat, and you dismissed it: \
                 $ make all (it builds all)",
        ),
        Entry::Checks(vec![
            check("goal", CheckState::Failed, Some("exit code 2")),
            check("lint", CheckState::Waiting, None),
        ]),
        Entry::Cox("Goal not met: `cargo xtask ci` exit code 2. Go on until it passes.".to_owned()),
        Entry::Checks(vec![check("goal", CheckState::Passed, None)]),
        note("Goal met: `cargo xtask ci` passed."),
        Entry::Event {
            on: "goal.met".to_owned(),
            checks: vec![check("docs", CheckState::Passed, None)],
        },
        Entry::Keep {
            why: "The goal is met.".to_owned(),
            chat: None,
            kept: Some(true),
        },
    ];
    assert_eq!(store.entries(toward_command).unwrap(), read);
    // The database keeps what the earlier Cox wrote, for it to read
    // again.
    let kept: Vec<String> = store
        .connection
        .prepare("SELECT entry FROM entries WHERE chat = ?1 ORDER BY number")
        .unwrap()
        .query_map([toward_command.0], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(kept, written);
    let goals: (Option<String>, Option<String>) = store
        .connection
        .query_row(
            "SELECT (SELECT goal_command FROM chats WHERE id = 1),
                        (SELECT goal_words FROM chats WHERE id = 2)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        goals,
        (
            Some("cargo xtask ci".to_owned()),
            Some("The greeting names the user.".to_owned())
        )
    );
}

#[test]
fn reads_the_last_plan_of_each_chat_as_it_was_kept_with_it() {
    let store = Store::in_memory().unwrap();
    let planned = store.add_chat(None, "Chat 1").unwrap();
    let quiet = store.add_chat(None, "Chat 2").unwrap();
    let step = |text: &str, state| Step {
        text: text.to_owned(),
        state,
        since: None,
        started: None,
        id: None,
    };
    let first = vec![step("Read", StepState::Completed)];
    let last = vec![
        step("Read", StepState::Completed),
        step("Fix", StepState::InProgress),
    ];
    let entries = [
        Entry::Human("plan it".to_owned()),
        Entry::Plan(first),
        Entry::Reply("done".to_owned()),
        Entry::Human("again".to_owned()),
        Entry::Plan(last.clone()),
        Entry::Reply("on it".to_owned()),
    ];
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(planned, number, entry).unwrap();
    }
    store
        .keep_entry(quiet, 0, &Entry::Human("hi".to_owned()))
        .unwrap();

    let plans = store.plans().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(
        (plans[0].chat, plans[0].number, &plans[0].steps),
        (planned, 4, &last)
    );
    // A plan before it kept again does not take its place.
    store
        .keep_entry(planned, 1, &Entry::Plan(Vec::new()))
        .unwrap();
    assert_eq!(store.plans().unwrap()[0].number, 4);
}

#[test]
fn reads_each_step_of_a_chats_plans_as_the_last_plan_that_had_it_says() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let step = |id: u64, text: &str, state, started: Option<i64>, since: i64| Step {
        text: text.to_owned(),
        state,
        since: Some(since),
        started,
        id: Some(id),
    };
    let plans = [
        Entry::Plan(vec![
            step(1, "Read", StepState::InProgress, Some(10), 10),
            step(2, "Fix", StepState::Pending, None, 10),
        ]),
        Entry::Human("again".to_owned()),
        Entry::Plan(vec![
            // Its start is kept once a plan tells none.
            step(1, "Read the code", StepState::Completed, None, 20),
            step(3, "Lint", StepState::Completed, None, 20),
        ]),
    ];
    for (number, entry) in plans.iter().enumerate() {
        store.keep_entry(chat, number, entry).unwrap();
    }
    store
        .keep_entry(
            other,
            0,
            &Entry::Plan(vec![step(1, "Elsewhere", StepState::Pending, None, 5)]),
        )
        .unwrap();
    // The plan of the turn, kept again as it goes: it reads as it
    // stands.
    store
        .keep_entry(
            chat,
            2,
            &Entry::Plan(vec![
                step(1, "Read the code", StepState::Completed, None, 20),
                step(3, "Lint", StepState::InProgress, Some(30), 30),
            ]),
        )
        .unwrap();

    let steps = store.steps(chat).unwrap();

    assert_eq!(
        steps,
        [
            KeptStep {
                id: 1,
                text: "Read the code".to_owned(),
                started: Some(10),
                done: Some(20),
            },
            // Gone from the last plan, as the plan before it had it.
            KeptStep {
                id: 2,
                text: "Fix".to_owned(),
                started: None,
                done: None,
            },
            KeptStep {
                id: 3,
                text: "Lint".to_owned(),
                started: Some(30),
                done: None,
            },
        ]
    );
}

#[test]
fn reads_what_moved_since_a_time() {
    let store = Store::in_memory().unwrap();
    let busy = store.add_chat(None, "Chat 1").unwrap();
    let quiet = store.add_chat(None, "Chat 2").unwrap();
    let reported = store.add_chat(None, "Chat 3").unwrap();
    let step = |text: &str, state, since| Step {
        text: text.to_owned(),
        state,
        since,
        started: None,
        id: None,
    };
    let known = |text: &str, state, since, id| Step {
        id: Some(id),
        ..step(text, state, since)
    };
    let since = now();
    // Done before, in a turn before, and kept so in the next.
    let read = known("Read", StepState::Completed, Some(since - 60_000), 1);
    let entries = [
        Entry::Plan(vec![
            read.clone(),
            known("Fix", StepState::InProgress, Some(since), 2),
        ]),
        Entry::Human("again".to_owned()),
        Entry::Plan(vec![
            read,
            // Done, then left out of the plans after: done still.
            known("Fix", StepState::Completed, Some(since + 1), 2),
            // Done as an older Cox kept it, with no id or stamp.
            step("Old", StepState::Completed, None),
            known("Test", StepState::InProgress, Some(since + 2), 4),
            known("Lint", StepState::Completed, Some(since + 2), 5),
        ]),
        Entry::Human("go on".to_owned()),
        Entry::Plan(vec![
            known("Test", StepState::Completed, Some(since + 3), 4),
            // Done before, and not now.
            known("Lint", StepState::InProgress, Some(since + 3), 5),
        ]),
        Entry::Human("reword it".to_owned()),
        // Reworded, done as it was: done once, as it reads now.
        Entry::Plan(vec![known(
            "Test the parser",
            StepState::Completed,
            Some(since + 3),
            4,
        )]),
        Entry::Reply("testing".to_owned()),
    ];
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(busy, number, entry).unwrap();
    }
    store
        .connection
        .execute(
            r#"INSERT INTO entries (chat, number, at, entry) VALUES (?1, 0, ?2, '{"note":"old"}')"#,
            params![quiet.0, since - 60_000],
        )
        .unwrap();
    store
        .keep_entry(reported, 0, &Entry::Reply("done".to_owned()))
        .unwrap();
    store
        .resolve_chat(reported, Some(Resolved::now(ResolvedBy::Agent)))
        .unwrap();

    let moved = store.progress(since).unwrap();

    assert_eq!(
        moved
            .active
            .iter()
            .map(|(chat, _)| *chat)
            .collect::<Vec<_>>(),
        [busy, reported]
    );
    assert_eq!(
        moved.done,
        [
            (busy, "Fix".to_owned(), since + 1),
            (busy, "Test the parser".to_owned(), since + 3)
        ]
    );
    assert_eq!(
        moved
            .resolved
            .iter()
            .map(|(chat, resolved)| (*chat, resolved.by))
            .collect::<Vec<_>>(),
        [(reported, ResolvedBy::Agent)]
    );
    let plan: String = store
        .connection
        .query_row(
            "EXPLAIN QUERY PLAN SELECT chat FROM steps INDEXED BY steps_done
                 WHERE done IS NOT NULL AND done >= 1",
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(plan.contains("steps_done"), "read by the index: {plan}");
}

#[test]
fn reads_what_tells_a_chats_story_with_when_each_was_written() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let commits = Entry::Commits(Vec::new());
    let revised = Entry::PlanRevised(crate::entry::Revision::between(&[], &[], &[]));
    let check = |name: &str| crate::entry::Check {
        name: name.to_owned(),
        state: crate::entry::CheckState::Passed,
        said: None,
    };
    let checks = Entry::Checks(vec![check("goal")]);
    let event = Entry::Event {
        on: "goal.met".to_owned(),
        checks: vec![check("docs")],
    };
    let entries = [
        Entry::Note("instructions".to_owned()),
        Entry::Human("split the parser".to_owned()),
        // Its steps are read apart (see `Store::steps`).
        Entry::Plan(Vec::new()),
        revised.clone(),
        Entry::Reply("reading".to_owned()),
        Entry::Human("and the lexer".to_owned()),
        commits.clone(),
        checks.clone(),
        event.clone(),
    ];
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(chat, number, entry).unwrap();
    }
    store
        .keep_entry(other, 0, &Entry::Human("elsewhere".to_owned()))
        .unwrap();

    let told: Vec<Entry> = store
        .milestones(chat)
        .unwrap()
        .into_iter()
        .map(|(at, entry)| {
            assert!(at > 0, "each with when");
            entry
        })
        .collect();
    assert_eq!(
        told,
        [
            Entry::Human("split the parser".to_owned()),
            revised,
            commits,
            checks,
            event
        ]
    );
    let plan: String = store
        .connection
        .query_row(
            r#"EXPLAIN QUERY PLAN SELECT number FROM entries INDEXED BY milestones
                 WHERE chat = 1 AND (entry LIKE '{"human":%' OR entry LIKE '{"plan_revised":%'
                 OR entry LIKE '{"question":%' OR entry LIKE '{"commits":%'
                 OR entry LIKE '{"checks":%' OR entry LIKE '{"event":%')"#,
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(plan.contains("milestones"), "read by the index: {plan}");
}

/// A command the agent runs, `line`, as its entry keeps it, as the
/// `id`th call, ended as `result`, once it did.
fn command(id: &str, line: &str, result: Option<ToolCallResult>) -> Entry {
    Entry::ToolCall {
        id: id.to_owned(),
        title: line.to_owned(),
        command: true,
        about: None,
        content: vec![Content::Text(format!("ran {line}"))],
        result,
    }
}

/// When the command of the `number`th entry of `chat` started and
/// ended, as kept.
fn ran_at(store: &Store, chat: ChatId, number: i64) -> (i64, Option<i64>, Option<String>) {
    store
        .connection
        .query_row(
            "SELECT started, ended, result FROM commands WHERE chat = ?1 AND number = ?2",
            params![chat.0, number],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
}

#[test]
fn an_entry_is_read_with_when_it_was_first_kept_however_often_it_is_written() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let before = now();

    store
        .keep_entry_at(chat, 0, &Entry::Human("run it".to_owned()), 1_000)
        .unwrap();
    store
        .keep_entry_at(chat, 1, &command("1", "cargo test", None), 2_000)
        .unwrap();
    store
        .keep_entry(chat, 2, &Entry::Reply("Do".to_owned()))
        .unwrap();
    // Each written again, later, as a reply that goes on arriving.
    store
        .keep_entry_at(
            chat,
            1,
            &command("1", "cargo test", Some(ToolCallResult::Completed)),
            5_000,
        )
        .unwrap();
    store
        .keep_entry_at(chat, 2, &Entry::Reply("Done".to_owned()), 1)
        .unwrap();

    let kept = store.entries_at(chat).unwrap();
    assert_eq!(
        kept.iter()
            .map(|(_, entry)| entry.clone())
            .collect::<Vec<_>>(),
        store.entries(chat).unwrap()
    );
    assert_eq!(kept[0].0, 1_000);
    assert_eq!(kept[1].0, 2_000);
    assert!(
        kept[2].0 >= before,
        "kept with no time, it is kept as of now"
    );
    assert_eq!(kept[2].1, Entry::Reply("Done".to_owned()));
}

#[test]
fn a_command_starts_as_it_is_told_and_ends_as_it_ends() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let unstarted = |store: &Store| {
        store
            .connection
            .execute("UPDATE commands SET started = 0", [])
            .unwrap();
    };
    // The agent tells a placeholder first, as it writes the command.
    store
        .keep_entry(chat, 0, &command("1", "Terminal", None))
        .unwrap();
    assert_eq!(ran_at(&store, chat, 0).1, None);
    unstarted(&store);

    // The command, once written, starts it anew; told again as it
    // was, it goes on.
    store
        .keep_entry(chat, 0, &command("1", "cargo test", None))
        .unwrap();
    let started = ran_at(&store, chat, 0).0;
    assert!(started > 0, "started anew");
    unstarted(&store);
    store
        .keep_entry(chat, 0, &command("1", "cargo test", None))
        .unwrap();
    assert_eq!(ran_at(&store, chat, 0).0, 0, "went on");

    store
        .keep_entry(
            chat,
            0,
            &command("1", "cargo test", Some(ToolCallResult::Failed)),
        )
        .unwrap();
    let (started, ended, result) = ran_at(&store, chat, 0);
    assert_eq!(started, 0, "an end starts nothing");
    assert!(ended.is_some_and(|ended| ended > 0));
    assert_eq!(result.as_deref(), Some("failed"));

    // Told anew once it ended, it ended as it did.
    store
        .keep_entry(
            chat,
            0,
            &command("1", "cargo test -p a", Some(ToolCallResult::Failed)),
        )
        .unwrap();
    assert_eq!(ran_at(&store, chat, 0), (started, ended, result));
    assert_eq!(
        store.entry(chat, 0).unwrap(),
        Some(command(
            "1",
            "cargo test -p a",
            Some(ToolCallResult::Failed)
        ))
    );
}

#[test]
fn reads_the_commands_that_ran_long_or_failed_by_their_steps() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let done = Some(ToolCallResult::Completed);
    let entries = [
        Entry::Human("fix it".to_owned()),
        Entry::Reply("Now I test.\n\nThen more.".to_owned()),
        command("1", "cargo test", done),
        Entry::Thought("hm".to_owned()),
        command("2", "ls", done),
        command("3", "false", Some(ToolCallResult::Failed)),
        Entry::Reply("Then I lint.".to_owned()),
        command("4", "cargo clippy", Some(ToolCallResult::Cancelled)),
        Entry::Human("again".to_owned()),
        command("5", "cargo build", done),
        command("6", "sleep 60", None),
    ];
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(chat, number, entry).unwrap();
    }
    store
        .keep_entry(other, 0, &command("1", "cargo test", done))
        .unwrap();
    // How long each ran: 9 s, 1 s, 1 s, 30 s, 12 s.
    for (number, secs) in [(2, 9), (4, 1), (5, 1), (7, 30), (9, 12)] {
        store
            .connection
            .execute(
                "UPDATE commands SET started = 1000, ended = 1000 + ?3 * 1000
                     WHERE chat = ?1 AND number = ?2",
                params![chat.0, number, secs],
            )
            .unwrap();
    }

    let runs = store.ran(chat, 9_000).unwrap();

    let told: Vec<(Option<&str>, usize, Vec<&str>)> = runs
        .iter()
        .map(|run| {
            (
                run.said.as_deref(),
                run.of,
                run.commands
                    .iter()
                    .map(|command| command.line.as_str())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (
                Some("Now I test.\n\nThen more."),
                3,
                vec!["cargo test", "false"]
            ),
            (Some("Then I lint."), 1, vec!["cargo clippy"]),
            // After the human's line, before the agent said anything;
            // the one that runs yet is counted, not told.
            (None, 2, vec!["cargo build"]),
        ]
    );
    let test = &runs[0].commands[0];
    assert_eq!(
        (test.number, test.started, test.ended, test.result),
        (2, 1000, Some(10_000), ToolCallResult::Completed)
    );
    assert_eq!(test.content, [Content::Text("ran cargo test".to_owned())]);
    assert_eq!(runs[1].commands[0].result, ToolCallResult::Cancelled);
}

#[test]
fn the_commands_kept_before_tell_how_they_failed_through_the_upgrade() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 25);
    let entries = [
        Entry::Human("fix it".to_owned()),
        Entry::Reply("Now I test.".to_owned()),
        command("1", "cargo test", Some(ToolCallResult::Failed)),
        command("2", "cargo build", Some(ToolCallResult::Completed)),
        Entry::ToolCall {
            id: "3".to_owned(),
            title: "Read a.rs".to_owned(),
            command: false,
            about: None,
            content: Vec::new(),
            result: Some(ToolCallResult::Failed),
        },
        command("4", "sleep 60", None),
    ];
    {
        let connection = Connection::open(&path).unwrap();
        for (number, entry) in entries.iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, 7, ?2)",
                    params![
                        i64::try_from(number).unwrap(),
                        serde_json::to_string(entry).unwrap()
                    ],
                )
                .unwrap();
        }
    }

    let store = Store::open(&path).unwrap();

    let chat = store.chats().unwrap()[0].id;
    // No end was kept: of those that ended, the one that failed.
    let runs = store.ran(chat, 0).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].said.as_deref(), Some("Now I test."));
    assert_eq!(runs[0].of, 3);
    let failed = &runs[0].commands[0];
    assert_eq!(
        (failed.line.as_str(), failed.started, failed.ended),
        ("cargo test", 7, None)
    );
    // It goes on as a command kept now is, from where it was.
    store
        .keep_entry(
            chat,
            5,
            &command("4", "sleep 60", Some(ToolCallResult::Failed)),
        )
        .unwrap();
    assert_eq!(store.ran(chat, 0).unwrap()[0].commands.len(), 2);
}

#[test]
fn reads_the_thread_of_a_step_the_human_wrote_on() {
    use crate::entry::OnStep;
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let on = |id: u64, text: &str| {
        Entry::OnStep(OnStep {
            id,
            text: text.to_owned(),
        })
    };
    let entries = [
        Entry::Human("plan it".to_owned()),
        Entry::Reply("planned".to_owned()),
        Entry::Human("keep the old flag?".to_owned()),
        on(1, "Rename the setting"),
        Entry::Reply("Yes, kept.".to_owned()),
        Entry::Note("a note".to_owned()),
        Entry::Reply("Done.".to_owned()),
        Entry::Human("something else".to_owned()),
        Entry::Reply("other".to_owned()),
        Entry::Human("skip it".to_owned()),
        on(2, "Test"),
        Entry::Reply("Skipped.".to_owned()),
        Entry::Human("and say so".to_owned()),
        on(1, "Rename the setting, keeping the old"),
    ];
    for (number, entry) in entries.iter().enumerate() {
        store.keep_entry(chat, number, entry).unwrap();
    }

    assert_eq!(store.on_steps(chat).unwrap(), [(1, 2), (2, 1)]);
    let thread: Vec<(Sayer, String, usize)> = store
        .thread(chat, 1)
        .unwrap()
        .into_iter()
        .map(|said| (said.by, said.text, said.number))
        .collect();
    assert_eq!(
        thread,
        [
            (Sayer::Human, "keep the old flag?".to_owned(), 2),
            (Sayer::Agent, "Yes, kept.\n\nDone.".to_owned(), 4),
            (Sayer::Human, "and say so".to_owned(), 12),
        ]
    );
    assert_eq!(store.thread(chat, 3).unwrap(), []);
    let plan: String = store
        .connection
        .query_row(
            r#"EXPLAIN QUERY PLAN SELECT entry FROM entries INDEXED BY on_steps
                 WHERE chat = 1 AND entry LIKE '{"on_step":%' ORDER BY number"#,
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(plan.contains("on_steps"), "read by the index: {plan}");
}

#[test]
fn keeps_the_plan_a_chat_started_its_last_line_with() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.baseline(chat).unwrap(), None);

    let steps = ["Read the code".to_owned(), "Fix the greeting".to_owned()];
    store.keep_baseline(chat, Some(&steps)).unwrap();
    assert_eq!(store.baseline(chat).unwrap().as_deref(), Some(&steps[..]));
    store.keep_baseline(chat, None).unwrap();
    assert_eq!(store.baseline(chat).unwrap(), None);
}

#[test]
fn keeps_the_commands_of_a_chats_agent() {
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Command {
        name: String,
    }
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.commands::<Command>(chat).unwrap(), []);

    let commands = [Command {
        name: "review".to_owned(),
    }];
    store.keep_commands(chat, &commands).unwrap();
    assert_eq!(store.commands::<Command>(chat).unwrap(), commands);
    store.keep_commands::<Command>(chat, &[]).unwrap();
    assert_eq!(store.commands::<Command>(chat).unwrap(), []);
}

#[test]
fn keeps_what_a_chats_agent_spent_once_it_told() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.chats().unwrap()[0].spent, None);

    store
        .keep_spent(chat, &serde_json::json!({ "session": 91_728 }))
        .unwrap();
    assert_eq!(
        store.chats().unwrap()[0].spent.as_deref(),
        Some(r#"{"session":91728}"#)
    );
}

#[test]
fn keeps_the_settings_of_a_chats_session_and_the_last_choices() {
    use crate::settings::{Choice, Setting};
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.settings(chat).unwrap(), []);

    let settings = [Setting {
        id: "model".to_owned(),
        name: "Model".to_owned(),
        description: None,
        category: Some("model".to_owned()),
        value: "small".to_owned(),
        choices: vec![Choice {
            id: "small".to_owned(),
            name: "Small".to_owned(),
            description: Some("Quick".to_owned()),
            group: None,
        }],
    }];
    store.keep_settings(chat, &settings).unwrap();
    assert_eq!(store.settings(chat).unwrap(), settings);

    assert_eq!(store.choices("claude").unwrap(), []);
    store.keep_choice("claude", "model", "large").unwrap();
    store.keep_choice("claude", "effort", "high").unwrap();
    store.keep_choice("codex", "model", "fast").unwrap();
    store.keep_choice("claude", "model", "small").unwrap();
    assert_eq!(
        store.choices("claude").unwrap(),
        [
            ("model".to_owned(), "small".to_owned()),
            ("effort".to_owned(), "high".to_owned())
        ]
    );
    assert_eq!(
        store.choices("codex").unwrap(),
        [("model".to_owned(), "fast".to_owned())]
    );
}

#[test]
fn keeps_the_agent_of_a_chat_and_forgets_what_the_one_before_had() {
    use crate::settings::Setting;
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.agent(chat).unwrap(), None);
    store.keep_session(chat, "session-1").unwrap();
    let setting = Setting {
        id: "model".to_owned(),
        name: "Model".to_owned(),
        description: None,
        category: None,
        value: "small".to_owned(),
        choices: Vec::new(),
    };
    store.keep_settings(chat, &[setting]).unwrap();
    store.keep_commands(chat, &["review"]).unwrap();

    store.keep_agent(chat, "codex").unwrap();
    assert_eq!(store.agent(chat).unwrap().as_deref(), Some("codex"));
    assert_eq!(store.session(chat).unwrap(), None);
    assert_eq!(store.settings(chat).unwrap(), []);
    assert_eq!(
        store.commands::<String>(chat).unwrap(),
        Vec::<String>::new()
    );
    // A chat its agent opens talks to the same agent.
    let child = store
        .add_chat_under(chat, None, "Chat 2", None, None)
        .unwrap();
    assert_eq!(store.agent(child).unwrap().as_deref(), Some("codex"));
    // Unless it is opened to talk to another.
    let other = store
        .add_chat_under(chat, None, "Chat 3", None, Some("claude"))
        .unwrap();
    assert_eq!(store.agent(other).unwrap().as_deref(), Some("claude"));
    assert_eq!(store.agent(chat).unwrap().as_deref(), Some("codex"));
}

#[test]
fn keeps_a_new_setup_and_forgets_the_session() {
    let store = Store::in_memory().unwrap();
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let chat = store
        .add_chat_under(
            parent,
            None,
            "Chat 2",
            Some(r#"{"folder":"/sketches/a-1"}"#),
            None,
        )
        .unwrap();
    store.keep_session(chat, "session-1").unwrap();

    store.keep_setup(chat, Some("{}")).unwrap();
    let setup = |store: &Store| {
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|kept| kept.id == chat)
            .unwrap()
            .setup
    };
    assert_eq!(setup(&store).as_deref(), Some("{}"));
    assert_eq!(store.session(chat).unwrap(), None);
    store.keep_setup(chat, None).unwrap();
    assert_eq!(setup(&store), None);
}

#[test]
fn keeps_which_chat_opened_a_chat_and_how_its_agent_is_set_up() {
    let store = Store::in_memory().unwrap();
    let cox = store.project(Path::new("/src/cox"), "cox").unwrap();
    let parent = store.add_chat(Some(cox), "Chat 1").unwrap();
    let child = store
        .add_chat_under(
            parent,
            Some(cox),
            "Chat 2",
            Some(r#"{"stage":"look"}"#),
            None,
        )
        .unwrap();
    let plain = store
        .add_chat_under(parent, Some(cox), "Chat 3", None, None)
        .unwrap();

    let chats: Vec<_> = store
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| (chat.id, chat.parent, chat.setup))
        .collect();
    assert_eq!(
        chats,
        [
            (parent, None, None),
            (child, Some(parent), Some(r#"{"stage":"look"}"#.to_owned())),
            (plain, Some(parent), None),
        ]
    );
}

fn handle(written: &str) -> Handle {
    written.parse().unwrap()
}

#[test]
fn a_chat_run_for_a_home_is_kept_once_with_its_first_order_taken() {
    let store = Store::in_memory().unwrap();
    let project = store.project(Path::new("/src/cox"), "cox").unwrap();
    let guest = handle("home-1/42");

    let chat = store
        .add_guest(
            &guest,
            Some(project),
            "Fix",
            Some("{}"),
            Some("claude"),
            "[1]",
        )
        .unwrap();
    assert!(
        store
            .add_guest(&guest, Some(project), "Fix again", None, None, "[]")
            .is_err(),
        "one chat for a handle"
    );

    assert_eq!(
        store.guests().unwrap(),
        [KeptGuest {
            handle: guest,
            chat,
            taken: Seq::OPEN,
            held: "[]".to_owned(),
            doing: "[1]".to_owned(),
        }]
    );
    let kept: Vec<_> = store.chats().unwrap();
    assert_eq!(kept.len(), 1, "the chat that was not kept left no row");
    assert_eq!(
        (kept[0].name.as_str(), kept[0].setup.as_deref()),
        ("Fix", Some("{}"))
    );
    assert_eq!(store.agent(chat).unwrap().as_deref(), Some("claude"));
}

#[test]
fn an_order_is_taken_once_and_only_after_the_one_before_it() {
    let store = Store::in_memory().unwrap();
    let guest = handle("home-1/42");
    store
        .add_guest(&guest, None, "Fix", None, None, "[1]")
        .unwrap();

    assert!(store.take(&guest, Seq(2), "[2]", "[]").unwrap());
    assert!(
        !store.take(&guest, Seq(2), "[]", "[9]").unwrap(),
        "taken already"
    );
    assert!(
        !store.take(&guest, Seq(1), "[]", "[9]").unwrap(),
        "taken before"
    );
    assert!(
        !store.take(&guest, Seq(4), "[]", "[9]").unwrap(),
        "3 is not taken yet"
    );
    assert!(!store.take(&guest, Seq(0), "[]", "[9]").unwrap());
    let kept = &store.guests().unwrap()[0];
    assert_eq!(
        (kept.held.as_str(), kept.doing.as_str()),
        ("[2]", "[]"),
        "what is held, and being done, changes with an order taken, and only then"
    );
    assert!(store.take(&guest, Seq(3), "[2]", "[3]").unwrap());
    assert!(
        !store
            .take(&handle("home-1/43"), Seq(1), "[]", "[9]")
            .unwrap(),
        "no chat runs for it"
    );
    let kept = &store.guests().unwrap()[0];
    assert_eq!(kept.doing, "[3]", "kept in the write that took it");
    store.keep_held(&guest, "[]", "[2]").unwrap();
    let kept = &store.guests().unwrap()[0];
    assert_eq!(
        (kept.taken, kept.held.as_str(), kept.doing.as_str()),
        (Seq(3), "[]", "[2]")
    );
}

#[test]
fn a_chat_counts_the_turns_that_ended() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    assert_eq!(store.turns_ended(chat).unwrap(), 0);
    store
        .keep_turn_end(chat, &TurnEnd::now(Ended::Done, None))
        .unwrap();
    store
        .keep_turn_end(chat, &TurnEnd::now(Ended::Stopped, None))
        .unwrap();
    assert_eq!(store.turns_ended(chat).unwrap(), 2);
}

/// The numbers of the entries `batch` holds, each with the entry.
fn written_in(batch: &Batch) -> Vec<(usize, Entry)> {
    batch
        .entries
        .iter()
        .map(|written| {
            (
                written.number,
                serde_json::from_str(&written.entry).unwrap(),
            )
        })
        .collect()
}

#[test]
fn what_follows_a_chat_reads_an_entry_written_again_once_as_it_last_was() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let other = store.add_chat(None, "Chat 2").unwrap();
    let reply = |text: &str| Entry::Reply(text.to_owned());
    let human = Entry::Human("go".to_owned());
    let done = TurnEnd {
        at: 7,
        how: Ended::Done,
        why: None,
    };

    store.keep_entry(chat, 0, &human).unwrap();
    store.keep_entry(chat, 1, &reply("Wor")).unwrap();
    let met = store.since(chat, Rev::default()).unwrap();
    assert_eq!(
        written_in(&met),
        [(0, human.clone()), (1, reply("Wor"))],
        "all of it, from no count"
    );

    for text in ["Work", "Working", "Working on it."] {
        store.keep_entry(chat, 1, &reply(text)).unwrap();
    }
    store.keep_turn_end(chat, &done).unwrap();
    store.keep_entry(other, 0, &reply("elsewhere")).unwrap();

    let all = store.since(chat, Rev::default()).unwrap();
    assert_eq!(written_in(&all), [(0, human), (1, reply("Working on it."))]);
    assert_eq!(all.turns, std::slice::from_ref(&done));
    let past = store.since(chat, met.to).unwrap();
    assert_eq!((past.from, past.to), (met.to, all.to));
    assert_eq!(
        written_in(&past),
        [(1, reply("Working on it."))],
        "only what was written since"
    );
    assert_eq!(past.turns, [done]);
    assert!(met.to < all.to);

    let last = store.since(chat, all.to).unwrap();
    assert_eq!(
        last,
        Batch {
            from: all.to,
            to: all.to,
            entries: Vec::new(),
            turns: Vec::new(),
        }
    );
}

#[test]
fn what_follows_a_chat_reads_when_its_commands_ran() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    store
        .keep_entry(chat, 0, &Entry::Reply("I run the tests.".to_owned()))
        .unwrap();
    store
        .keep_entry(chat, 1, &command("1", "cargo test", None))
        .unwrap();
    store
        .keep_entry(
            chat,
            1,
            &command("1", "cargo test", Some(ToolCallResult::Failed)),
        )
        .unwrap();

    let batch = store.since(chat, Rev::default()).unwrap();
    let (started, ended, result) = ran_at(&store, chat, 1);
    assert_eq!(
        batch
            .entries
            .iter()
            .map(|written| written.ran.clone())
            .collect::<Vec<_>>(),
        [
            None,
            Some(Ran {
                step: Some(0),
                started,
                ended,
                result,
            }),
        ]
    );
    assert!(ended.is_some());
}

#[test]
fn a_write_that_fails_is_not_counted() {
    let store = Store::in_memory().unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    store
        .keep_entry(chat, 0, &Entry::Human("go".to_owned()))
        .unwrap();
    let before = store.since(chat, Rev::default()).unwrap();

    // No store keeps an entry at a place past what `SQLite` counts to.
    store
        .keep_entry(chat, usize::MAX, &Entry::Human("lost".to_owned()))
        .unwrap_err();
    assert_eq!(store.since(chat, Rev::default()).unwrap(), before);
}

#[test]
fn the_entries_and_turns_kept_before_are_followed_from_the_start_through_the_upgrade() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 30);
    let human = Entry::Human("go".to_owned());
    let reply = Entry::Reply("Done".to_owned());
    {
        let connection = Connection::open(&path).unwrap();
        for (number, entry) in [&human, &reply].into_iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, 5, ?2)",
                    params![
                        i64::try_from(number).unwrap(),
                        serde_json::to_string(entry).unwrap()
                    ],
                )
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO turns (chat, at, how) VALUES (1, 6, 'done')",
                [],
            )
            .unwrap();
    }
    let done = TurnEnd {
        at: 6,
        how: Ended::Done,
        why: None,
    };

    let store = Store::open(&path).unwrap();
    let chat = store.chats().unwrap()[0].id;
    assert_eq!(store.entries(chat).unwrap(), [human.clone(), reply.clone()]);
    assert_eq!(store.turns(chat).unwrap(), std::slice::from_ref(&done));
    let kept = store.since(chat, Rev::default()).unwrap();
    assert_eq!(written_in(&kept), [(0, human), (1, reply)]);
    assert_eq!(kept.turns, [done]);
    assert_eq!(store.since(chat, kept.to).unwrap().entries, []);

    let more = Entry::Human("and then?".to_owned());
    store.keep_entry(chat, 2, &more).unwrap();
    assert_eq!(
        written_in(&store.since(chat, kept.to).unwrap()),
        [(2, more)]
    );
}

/// A chat a store runs, with what an agent does in a turn written to
/// it: a line, a reply written as it grows, a plan, a command and the
/// turn's end.
fn chat_with_a_turn(runner: &Store) -> ChatId {
    let chat = runner.add_chat(None, "Chat 1").unwrap();
    let plan = |state| {
        Entry::Plan(vec![Step {
            id: Some(1),
            text: "Run the tests".to_owned(),
            state,
            since: Some(40),
            started: Some(30),
        }])
    };
    runner
        .keep_entry(chat, 0, &Entry::Human("go".to_owned()))
        .unwrap();
    for text in ["I", "I run", "I run the tests."] {
        runner
            .keep_entry(chat, 1, &Entry::Reply(text.to_owned()))
            .unwrap();
    }
    runner
        .keep_entry(chat, 2, &plan(StepState::InProgress))
        .unwrap();
    runner
        .keep_entry(chat, 3, &command("1", "cargo test", None))
        .unwrap();
    runner
        .keep_entry(
            chat,
            3,
            &command("1", "cargo test", Some(ToolCallResult::Completed)),
        )
        .unwrap();
    runner
        .keep_entry(chat, 2, &plan(StepState::Completed))
        .unwrap();
    runner
        .keep_turn_end(chat, &TurnEnd::now(Ended::Done, None))
        .unwrap();
    chat
}

/// One more turn of the chat [`chat_with_a_turn`] made, which writes
/// its reply again and adds an entry.
fn another_turn(runner: &Store, chat: ChatId) {
    runner
        .keep_entry(chat, 1, &Entry::Reply("I ran the tests.".to_owned()))
        .unwrap();
    runner
        .keep_entry(chat, 4, &Entry::Human("and then?".to_owned()))
        .unwrap();
    runner
        .keep_turn_end(chat, &TurnEnd::now(Ended::Stopped, Some("why".to_owned())))
        .unwrap();
}

/// A copy, with nothing in it yet, of a chat that runs elsewhere.
fn copy_in(home: &Store) -> Away {
    let parent = home.add_chat(None, "Chat 1").unwrap();
    home.add_chat_away(parent, None, "Chat 2", None, None, "sub", &[])
        .unwrap()
}

/// How far the copy `away` is written.
fn cursor(home: &Store, away: Away) -> Rev {
    let copies = home.away().unwrap();
    copies.iter().find(|copy| copy.chat == away).unwrap().cursor
}

/// What a window reads of a chat: its entries, the ends of its turns,
/// the steps of its plans, and when each of its commands ran.
type Read = (
    Vec<Entry>,
    Vec<TurnEnd>,
    Vec<KeptStep>,
    Vec<(i64, Option<i64>, Option<String>)>,
);

fn read(store: &Store, chat: ChatId) -> Read {
    let entries = store.entries(chat).unwrap();
    let ran = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry, Entry::ToolCall { command: true, .. }))
        .map(|(number, _)| ran_at(store, chat, i64::try_from(number).unwrap()))
        .collect();
    (
        entries,
        store.turns(chat).unwrap(),
        store.steps(chat).unwrap(),
        ran,
    )
}

#[test]
fn a_copy_holds_what_the_chat_holds_where_it_runs() {
    let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
    let chat = chat_with_a_turn(&runner);
    let away = copy_in(&home);
    assert_eq!(cursor(&home, away), Rev::default());

    let first = runner.since(chat, Rev::default()).unwrap();
    assert_eq!(
        home.keep_synced(away, &first).unwrap(),
        Synced::Applied {
            changed: vec![0, 1, 3, 2]
        },
        "each entry once, in the order they were last written"
    );
    assert_eq!(read(&home, away.chat()), read(&runner, chat));
    assert_eq!(cursor(&home, away), first.to);
    assert_eq!(
        home.plans().unwrap()[0].steps,
        runner.plans().unwrap()[0].steps
    );

    another_turn(&runner, chat);
    let second = runner.since(chat, cursor(&home, away)).unwrap();
    assert_eq!(
        home.keep_synced(away, &second).unwrap(),
        Synced::Applied {
            changed: vec![1, 4]
        }
    );
    assert_eq!(read(&home, away.chat()), read(&runner, chat));

    // The copy can be followed as the chat is.
    let followed = home.since(away.chat(), first.to).unwrap();
    assert_eq!(followed, runner.since(chat, first.to).unwrap());
}

#[test]
fn a_batch_that_comes_twice_is_written_once() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let runner = Store::in_memory().unwrap();
    let chat = chat_with_a_turn(&runner);
    let batch = runner.since(chat, Rev::default()).unwrap();
    let away = {
        let home = Store::open(&path).unwrap();
        let away = copy_in(&home);
        assert!(matches!(
            home.keep_synced(away, &batch).unwrap(),
            Synced::Applied { .. }
        ));
        away
    };

    // Past closing too, as when Cox went before it said what it kept.
    let home = Store::open(&path).unwrap();
    assert_eq!(
        home.away().unwrap(),
        [KeptAway {
            chat: away,
            cursor: batch.to,
            machine: "sub".to_owned(),
            done: false,
            work: None,
            repository: None,
            seen: Seen::default(),
            fetched: None,
            past: 0,
            owes: false,
            awaited: Seq::default(),
            closing: false,
        }]
    );
    let once = read(&home, away.chat());
    assert_eq!(
        home.keep_synced(away, &batch).unwrap(),
        Synced::Stale { cursor: batch.to }
    );
    assert_eq!(read(&home, away.chat()), once);
    assert_eq!(once, read(&runner, chat));

    // With nothing written since, there is nothing to write twice.
    let nothing = runner.since(chat, batch.to).unwrap();
    for _ in 0..2 {
        assert_eq!(
            home.keep_synced(away, &nothing).unwrap(),
            Synced::Applied {
                changed: Vec::new()
            }
        );
    }
    assert_eq!(read(&home, away.chat()), once);
}

#[test]
fn a_batch_that_does_not_start_where_the_copy_ends_is_refused() {
    let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
    let chat = chat_with_a_turn(&runner);
    let away = copy_in(&home);
    let first = runner.since(chat, Rev::default()).unwrap();
    another_turn(&runner, chat);
    let second = runner.since(chat, first.to).unwrap();
    let empty = read(&home, away.chat());

    // The later one first: the copy lacks what is before it.
    assert_eq!(
        home.keep_synced(away, &second).unwrap(),
        Synced::Stale {
            cursor: Rev::default()
        }
    );
    assert_eq!(read(&home, away.chat()), empty);
    assert_eq!(cursor(&home, away), Rev::default());

    for batch in [&first, &second] {
        assert!(matches!(
            home.keep_synced(away, batch).unwrap(),
            Synced::Applied { .. }
        ));
    }
    // The earlier one after the later: the copy holds it already.
    assert_eq!(
        home.keep_synced(away, &first).unwrap(),
        Synced::Stale { cursor: second.to }
    );
    assert_eq!(read(&home, away.chat()), read(&runner, chat));
    assert_eq!(cursor(&home, away), second.to);
}

#[test]
fn a_batch_that_fails_halfway_leaves_the_copy_and_its_cursor_as_they_were() {
    let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
    let chat = chat_with_a_turn(&runner);
    let away = copy_in(&home);
    let first = runner.since(chat, Rev::default()).unwrap();
    assert!(matches!(
        home.keep_synced(away, &first).unwrap(),
        Synced::Applied { .. }
    ));
    let before = read(&home, away.chat());
    another_turn(&runner, chat);
    let second = runner.since(chat, first.to).unwrap();

    // Its entries are written, then one no store keeps, at a place
    // past what `SQLite` counts to, stops the write before its end.
    let mut broken = second.clone();
    broken.entries.push(Written {
        number: usize::MAX,
        ..second.entries[0].clone()
    });
    home.keep_synced(away, &broken).unwrap_err();
    assert_eq!(read(&home, away.chat()), before);
    assert_eq!(cursor(&home, away), first.to);
    assert_eq!(home.since(away.chat(), first.to).unwrap().entries, []);

    assert_eq!(
        home.keep_synced(away, &second).unwrap(),
        Synced::Applied {
            changed: vec![1, 4]
        }
    );
    assert_eq!(read(&home, away.chat()), read(&runner, chat));
}

#[test]
fn a_batch_that_cannot_be_what_was_written_since_is_refused() {
    let (runner, home) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
    let chat = chat_with_a_turn(&runner);
    let away = copy_in(&home);
    let first = runner.since(chat, Rev::default()).unwrap();

    // Rows between a count and the same count would be written again
    // each time the batch came.
    let nowhere = Batch {
        to: first.from,
        ..first.clone()
    };
    home.keep_synced(away, &nowhere).unwrap_err();
    assert!(matches!(
        home.keep_synced(away, &first).unwrap(),
        Synced::Applied { .. }
    ));
    let backwards = Batch {
        from: first.to,
        to: first.from,
        entries: Vec::new(),
        turns: Vec::new(),
    };
    home.keep_synced(away, &backwards).unwrap_err();
    assert_eq!(cursor(&home, away), first.to);
    assert_eq!(read(&home, away.chat()), read(&runner, chat));
}

#[test]
fn a_copy_keeps_an_entry_this_cox_cannot_read_as_it_was_written() {
    let home = Store::in_memory().unwrap();
    let away = copy_in(&home);
    let newer = Written {
        number: 0,
        at: 5,
        entry: r#"{"plan":"as a newer Cox writes one","hologram":{"depth":3}}"#.to_owned(),
        ran: None,
    };
    let batch = Batch {
        from: Rev::default(),
        to: Rev(4),
        entries: vec![newer.clone()],
        turns: Vec::new(),
    };

    assert_eq!(
        home.keep_synced(away, &batch).unwrap(),
        Synced::Applied { changed: vec![0] }
    );
    let kept = home.since(away.chat(), Rev::default()).unwrap();
    assert_eq!((kept.to, kept.entries), (Rev(4), vec![newer]));
}

#[test]
fn a_copy_is_kept_with_its_opening_owed_and_each_order_after_it_once_until_taken() {
    let home = Store::in_memory().unwrap();
    let parent = home.add_chat(None, "Chat 1").unwrap();
    let open: Order = serde_json::from_value(serde_json::json!({
        "order": "open",
        "project": "shop",
        "title": "Fix",
        "first_line": "Fix it.",
        "opened_by": "Chat 1",
        "work": {"directory": "app", "branch": "fix", "from": "61790c6"},
    }))
    .unwrap();
    let away = home
        .add_chat_away(
            parent,
            None,
            "Chat 2",
            None,
            None,
            "sub",
            std::slice::from_ref(&open),
        )
        .unwrap();
    let line = |text: &str| Order::Line {
        text: text.to_owned(),
        attached: Vec::new(),
        from: crate::peer::Speaker::Parent,
    };
    assert_eq!(home.owed(away).unwrap(), [(Seq::OPEN, open.clone())]);
    let [opened] = home.away().unwrap().try_into().unwrap();
    assert_eq!(
        (opened.fetched.as_deref(), opened.awaited),
        (Some("61790c6"), Seq::OPEN),
        "fetched at the commit it starts from, and at work until opened"
    );
    assert_eq!(home.owe(away, &line("Go on.")).unwrap(), Seq(2));
    assert_eq!(home.owe(away, &line("Finish.")).unwrap(), Seq(3));
    assert_eq!(
        home.away().unwrap()[0].awaited,
        Seq(3),
        "the last line owed"
    );

    home.took(away, Seq(2)).unwrap();
    assert_eq!(home.owed(away).unwrap(), [(Seq(3), line("Finish."))]);
    home.took(away, Seq(2)).unwrap();
    assert_eq!(
        home.owed(away).unwrap().len(),
        1,
        "taken twice, forgotten once"
    );
    home.took(away, Seq(3)).unwrap();
    assert_eq!(
        home.owe(away, &Order::Stop).unwrap(),
        Seq(4),
        "after the last"
    );

    let seen = Seen {
        stood: Some("idle".to_owned()),
        turns: 2,
        back: Some("Fetched `cox-sub/fix` at `abc123`.".to_owned()),
    };
    home.keep_seen(away, Some("pending"), &seen).unwrap();
    home.keep_fetched(away, "abc123", 1).unwrap();
    home.keep_repository(away, Path::new("/sub/shop/directories/app"))
        .unwrap();
    let [kept] = home.away().unwrap().try_into().unwrap();
    assert_eq!(kept.work.unwrap().branch, "fix");
    assert_eq!(
        kept.repository.as_deref(),
        Some(Path::new("/sub/shop/directories/app"))
    );
    assert_eq!(
        (kept.seen, kept.fetched.as_deref(), kept.past),
        (seen, Some("abc123"), 1)
    );
    assert_eq!(
        home.chats().unwrap()[1].report.as_deref(),
        Some("pending"),
        "the report is kept with how it stood"
    );
    assert!(kept.owes);
    assert_eq!(kept.awaited, Seq::default(), "its lines were taken");
    home.took(away, Seq(4)).unwrap();
    assert!(!home.away().unwrap()[0].owes);
}

#[test]
fn a_copy_is_owed_its_closing_once_until_a_line_sets_it_to_work_again() {
    let home = Store::in_memory().unwrap();
    let away = copy_in(&home);
    let close = |have: &str| Order::Close {
        have: Some(have.to_owned()),
    };
    assert!(home.owe_close(away, Some("abc123")).unwrap());
    assert!(
        !home.owe_close(away, Some("abc123")).unwrap(),
        "owed once, whoever owes it"
    );
    assert_eq!(home.owed(away).unwrap(), [(Seq(1), close("abc123"))]);
    assert!(home.away().unwrap()[0].closing);

    let line = Order::Line {
        text: "Go on.".to_owned(),
        attached: Vec::new(),
        from: crate::peer::Speaker::Parent,
    };
    home.owe(away, &line).unwrap();
    assert!(
        home.owe_close(away, Some("def456")).unwrap(),
        "a line set it to work again"
    );
    assert_eq!(home.owed(away).unwrap().len(), 3);

    home.owe_nothing(away).unwrap();
    assert_eq!(home.owed(away).unwrap(), []);
    assert!(!home.owe_close(away, None).unwrap(), "nothing to close");

    home.forget_away(away).unwrap();
    assert_eq!(home.away().unwrap(), []);
    assert_eq!(home.chats().unwrap().len(), 1, "its parent is left");
}

#[test]
fn a_closing_taken_and_not_done_is_owed_again_with_a_place_of_its_own() {
    let home = Store::in_memory().unwrap();
    let away = copy_in(&home);
    assert!(home.owe_close(away, Some("abc123")).unwrap());
    assert!(!home.owe_close_again(away, Seq(0), None).unwrap());
    assert_eq!(home.owed(away).unwrap().len(), 1, "not taken yet");

    assert!(home.owe_close_again(away, Seq(1), Some("abc123")).unwrap());
    let close = Order::Close {
        have: Some("abc123".to_owned()),
    };
    let again = [(Seq(2), close)];
    assert_eq!(
        home.owed(away).unwrap(),
        again,
        "the place after the one taken, which is not taken again"
    );
    assert!(home.away().unwrap()[0].closing);
    assert!(!home.owe_close_again(away, Seq(1), None).unwrap());
    assert_eq!(home.owed(away).unwrap(), again, "owed already");
}

#[test]
fn a_chat_open_where_its_home_gave_up_on_it_is_owed_its_closing_as_the_next_order_taken() {
    let home = Store::in_memory().unwrap();
    let away = copy_in(&home);
    for _ in 0..3 {
        home.owe(away, &Order::Stop).unwrap();
    }
    home.owe_nothing(away).unwrap();

    assert!(home.owe_close_again(away, Seq(1), None).unwrap());
    assert_eq!(
        home.owed(away).unwrap(),
        [(Seq(2), Order::Close { have: None })],
        "the Cox there took only the first, and takes no order before the second"
    );
}

#[test]
fn a_copy_whose_opening_cannot_be_owed_is_not_kept() {
    let home = Store::in_memory().unwrap();
    let parent = home.add_chat(None, "Chat 1").unwrap();
    // The place its opening would take is taken already.
    home.connection
        .execute_batch(
            "PRAGMA foreign_keys = OFF;
                 INSERT INTO outbox (chat, seq, owed) VALUES (2, 1, '{}');",
        )
        .unwrap();
    home.add_chat_away(parent, None, "Chat 2", None, None, "sub", &[Order::Stop])
        .unwrap_err();
    assert_eq!(home.away().unwrap(), []);
    assert_eq!(home.chats().unwrap().len(), 1, "no row without its opening");
}

#[test]
fn only_what_the_chat_holds_where_it_runs_is_written_to_a_copy() {
    let home = Store::in_memory().unwrap();
    let project = home.project(Path::new("/work/app"), "app").unwrap();
    let parent = home.add_chat(Some(project), "Chat 1").unwrap();
    let away = home
        .add_chat_away(parent, Some(project), "Chat 2", None, None, "sub", &[])
        .unwrap();
    let chats = home.chats().unwrap();
    assert_eq!(
        chats
            .iter()
            .map(|chat| (chat.id, chat.parent))
            .collect::<Vec<_>>(),
        [(parent, None), (away.chat(), Some(parent))]
    );

    home.keep_entry(away.chat(), 0, &Entry::Human("go".to_owned()))
        .unwrap_err();
    home.keep_entry(away.chat(), 0, &command("1", "cargo test", None))
        .unwrap_err();
    home.keep_entry(away.chat(), 0, &Entry::Plan(Vec::new()))
        .unwrap_err();
    home.keep_turn_end(away.chat(), &TurnEnd::now(Ended::Done, None))
        .unwrap_err();
    assert_eq!(
        read(&home, away.chat()),
        (Vec::new(), Vec::new(), Vec::new(), Vec::new())
    );
    assert_eq!(home.plans().unwrap(), []);
    assert_eq!(cursor(&home, away), Rev::default());

    // The copy goes with its project, and is then no copy to write.
    home.delete_project(project).unwrap();
    assert_eq!(home.away().unwrap(), []);
    let nothing = Batch {
        from: Rev::default(),
        to: Rev::default(),
        entries: Vec::new(),
        turns: Vec::new(),
    };
    home.keep_synced(away, &nothing).unwrap_err();
}

/// The tables as the first Cox to keep chats made them, at version 1.
const FIRST_TABLES: &str = "
        CREATE TABLE projects (
            id INTEGER PRIMARY KEY,
            folder TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL
        );
        CREATE TABLE chats (
            id INTEGER PRIMARY KEY,
            project INTEGER REFERENCES projects (id),
            name TEXT NOT NULL,
            created INTEGER NOT NULL,
            tabs TEXT
        );
        CREATE TABLE entries (
            chat INTEGER NOT NULL REFERENCES chats (id),
            number INTEGER NOT NULL,
            at INTEGER NOT NULL,
            entry TEXT NOT NULL,
            PRIMARY KEY (chat, number)
        ) WITHOUT ROWID;";

/// Makes the database at `path` as the Cox of `version` left it, with
/// the project `/src/cox` and a chat in it.
fn database_of_version(path: &Path, version: usize) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(FIRST_TABLES).unwrap();
    for upgrade in &UPGRADES[..version - 1] {
        connection.execute_batch(upgrade).unwrap();
    }
    connection
        .execute_batch(&format!(
            "INSERT INTO projects (folder, name) VALUES ('/src/cox', 'cox');
                 INSERT INTO chats (project, name, created) VALUES (1, 'Chat 1', 0);
                 PRAGMA user_version = {version};"
        ))
        .unwrap();
}

/// Each table of the database at `path`, with its columns and the
/// tables they refer to, as `SQLite` describes them.
fn tables(path: &Path) -> Vec<(String, Vec<String>)> {
    let connection = Connection::open(path).unwrap();
    let names: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    names
        .into_iter()
        .map(|name| {
            let described = |pragma: &str| -> Vec<String> {
                let mut statement = connection
                    .prepare(&format!("SELECT * FROM pragma_{pragma}('{name}')"))
                    .unwrap();
                let width = statement.column_count();
                statement
                    .query_map([], |row| {
                        (0..width)
                            .map(|at| row.get::<_, rusqlite::types::Value>(at))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .unwrap()
                    .map(|row| format!("{pragma} {:?}", row.unwrap()))
                    .collect()
            };
            let mut columns = described("table_info");
            columns.extend(described("foreign_key_list"));
            (name, columns)
        })
        .collect()
}

#[test]
fn a_database_of_every_earlier_version_is_upgraded_to_the_tables_of_a_new_one() {
    let directory = scratch();
    let new = directory.path().join("new.sqlite");
    drop(Store::open(&new).unwrap());
    let version = usize::try_from(VERSION).unwrap();

    for earlier in 1..version {
        let path = directory.path().join(format!("{earlier}.sqlite"));
        database_of_version(&path, earlier);
        drop(Store::open(&path).unwrap());
        assert_eq!(
            tables(&path),
            tables(&new),
            "the tables of version {earlier}, upgraded"
        );
    }
}

#[test]
fn the_standing_thread_is_made_once_however_often_it_is_asked_for() {
    let store = Store::in_memory().unwrap();
    assert_eq!(store.standing().unwrap(), None);

    let made = store.make_standing("Cox").unwrap();
    let again = store.make_standing("Another").unwrap();

    assert_eq!(again, made);
    assert_eq!(store.standing().unwrap(), Some(made.clone()));
    assert_eq!(made.name, "Cox");
    assert_eq!(made.named, Named::Human);
    assert_eq!(made.project, None);
    assert_eq!(made.parent, None);
    let rows: i64 = store
        .connection
        .query_row("SELECT COUNT(*) FROM chats", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1, "asking again keeps no second chat");
}

#[test]
fn what_ended_unseen_in_the_standing_thread_is_kept() {
    let store = Store::in_memory().unwrap();
    assert_eq!(store.standing_unseen().unwrap(), Unseen::default());
    store.make_standing("Cox").unwrap();
    assert_eq!(store.standing_unseen().unwrap(), Unseen::default());

    let unseen = Unseen {
        found: 2,
        reported: 1,
    };
    store.keep_standing_unseen(unseen).unwrap();

    assert_eq!(store.standing_unseen().unwrap(), unseen);
}

#[test]
fn a_booked_wake_is_kept_until_it_is_forgotten_and_its_number_is_given_once() {
    let store = Store::in_memory().unwrap();
    assert_eq!(store.booked_wakes().unwrap(), []);

    let later = store.book_wake(2_000, "look at the review", 10).unwrap();
    let sooner = store.book_wake(1_000, "look at CI", 20).unwrap();

    assert_eq!(
        store.booked_wakes().unwrap(),
        [sooner.clone(), later.clone()],
        "the one due first first"
    );
    assert!(store.unbook_wake(sooner.id).unwrap());
    assert!(!store.unbook_wake(sooner.id).unwrap(), "it is gone");
    assert!(store.unbook_wake(later.id).unwrap());
    let next = store.book_wake(3_000, "look again", 30).unwrap();
    assert!(next.id > later.id, "no number names two wakes");
}

#[test]
fn a_habit_is_kept_until_it_is_removed_and_its_number_is_given_once() {
    let store = Store::in_memory().unwrap();
    assert_eq!(store.habits().unwrap(), []);
    let learned = Wrote::Thread {
        said: "always in Japanese".to_owned(),
    };

    let first = store
        .keep_habit("Confirm before a merge.", &Wrote::Human, 10)
        .unwrap();
    let second = store
        .keep_habit("Report in Japanese.", &learned, 20)
        .unwrap();

    assert_eq!(second.by, learned);
    assert_eq!(
        store.habits().unwrap(),
        [first.clone(), second.clone()],
        "the first kept first, each with who wrote it"
    );
    assert!(
        store
            .change_habit(
                second.id,
                "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}",
                &Wrote::Human,
                30
            )
            .unwrap()
    );
    assert_eq!(
        store.habits().unwrap()[1],
        Habit {
            id: second.id,
            text:
                "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}"
                    .to_owned(),
            by: Wrote::Human,
            kept: 30,
        },
        "whoever wrote it last, and when"
    );
    assert!(store.remove_habit(first.id).unwrap());
    assert!(!store.remove_habit(first.id).unwrap(), "it is gone");
    assert!(
        !store
            .change_habit(first.id, "Again.", &Wrote::Human, 40)
            .unwrap()
    );
    assert!(store.remove_habit(second.id).unwrap());
    let next = store
        .keep_habit("Read Slack, never post.", &Wrote::Human, 50)
        .unwrap();
    assert!(next.id > second.id, "no number names two habits");
}

#[test]
fn a_habit_is_kept_with_the_human_s_words_only_when_the_thread_wrote_it() {
    let store = Store::in_memory().unwrap();
    let keep = |by: &str, said: Option<&str>| {
        store.connection.execute(
            "INSERT INTO habits (text, by, said, kept) VALUES ('A rule.', ?1, ?2, 0)",
            params![by, said],
        )
    };

    assert!(keep("thread", None).is_err(), "the thread's, from no words");
    assert!(
        keep("human", Some("words")).is_err(),
        "the human's, from words"
    );
    assert!(keep("agent", None).is_err(), "written by no one Cox knows");
    assert!(keep("thread", Some("words")).is_ok());
    assert!(keep("human", None).is_ok());
}

#[test]
fn the_wakes_of_a_span_of_time_are_read_by_when_they_woke_each_with_its_turn() {
    let store = Store::in_memory().unwrap();
    let thread = store.make_standing("Cox").unwrap().id;
    let watch = |at: i64| {
        Entry::Wake(Wake {
            at,
            by: WokenBy::Schedule {
                name: "watch".to_owned(),
            },
            line: "Look.".to_owned(),
        })
    };
    let said = [
        watch(1_000),
        Entry::Reply("NOTHING TO TELL".to_owned()),
        Entry::Human("and the review?".to_owned()),
        Entry::Reply("None yet.".to_owned()),
        watch(2_000),
        Entry::Thought("CI is red.".to_owned()),
        Entry::Reply("CI failed on #540.".to_owned()),
        watch(3_000),
    ];
    for (number, entry) in said.iter().enumerate() {
        store.keep_entry(thread, number, entry).unwrap();
    }
    // Another chat's entries are none of its.
    let other = store.add_chat(None, "Chat 1").unwrap();
    store.keep_entry(other, 0, &watch(1_500)).unwrap();

    let places = |from, to| -> Vec<usize> {
        let went = store.woke(thread, from, to).unwrap();
        went.into_iter().map(|(number, _)| number).collect()
    };
    assert_eq!(places(0, 10_000), [0, 4, 7]);
    assert_eq!(
        places(1_000, 2_000),
        [0],
        "from the start, until before the end"
    );
    assert_eq!(places(1_001, 3_001), [4, 7]);
    assert_eq!(places(5_000, 9_000), [0usize; 0]);
    let (_, second) = store.woke(thread, 2_000, 2_001).unwrap().remove(0);
    assert_eq!(Entry::Wake(second), said[4]);

    // A turn is what follows its wake until the next line or wake.
    assert_eq!(
        store.turn_after(thread, 0).unwrap(),
        (said[1..2].to_vec(), true)
    );
    assert_eq!(
        store.turn_after(thread, 4).unwrap(),
        (said[5..7].to_vec(), true)
    );
    assert_eq!(store.turn_after(thread, 7).unwrap(), (Vec::new(), false));
    // It reads the index, not every entry of the chat.
    let plan: Vec<String> = store
        .connection
        .prepare(
            r#"EXPLAIN QUERY PLAN SELECT number, entry FROM entries INDEXED BY woke
                 WHERE chat = ?1 AND entry LIKE '{"wake":%'
                 AND entry ->> '$.wake.at' >= ?2 AND entry ->> '$.wake.at' < ?3"#,
        )
        .unwrap()
        .query_map(params![thread.0, 0, 1], |row| row.get(3))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        plan.iter()
            .any(|step| step.contains("USING INDEX woke (chat=? AND <expr>>? AND <expr><?)")),
        "{plan:?}"
    );
}

#[test]
fn the_turns_that_ran_in_a_span_are_read_each_under_the_chat_it_was_opened_from() {
    let store = Store::in_memory().unwrap();
    let thread = store.make_standing("Cox").unwrap().id;
    let shop = store.project(Path::new("/src/shop"), "shop").unwrap();
    let work = store.add_chat(Some(shop), "Fix the cart").unwrap();
    let helper = store
        .add_chat_under(work, Some(shop), "Run the tests", None, None)
        .unwrap();
    let deeper = store
        .add_chat_under(helper, Some(shop), "Read the log", None, None)
        .unwrap();
    let own = store
        .add_chat_under(thread, None, "Look at the mail", None, None)
        .unwrap();
    let said = |chat, number, entry: Entry, at| {
        store.keep_entry_at(chat, number, &entry, at).unwrap();
    };
    let ended = |chat, at| {
        let end = TurnEnd {
            at,
            how: Ended::Done,
            why: None,
        };
        store.keep_turn_end(chat, &end).unwrap();
    };
    let human = |line: &str| Entry::Human(line.to_owned());
    let reports = Entry::Reports(crate::entry::Reports {
        of: Vec::new(),
        line: "The tests pass.".to_owned(),
    });
    said(work, 0, human("Fix the cart."), 1_000);
    said(work, 1, Entry::Reply("On it.".to_owned()), 1_100);
    said(work, 2, human("And the total."), 1_500);
    ended(work, 2_000);
    said(
        work,
        3,
        Entry::Cox("The goal is not met.".to_owned()),
        3_000,
    );
    ended(work, 4_000);
    said(helper, 0, human("Run the tests."), 1_200);
    ended(helper, 2_500);
    said(deeper, 0, human("Read the log."), 5_000);
    said(own, 0, reports, 6_000);
    said(thread, 0, human("How is the cart?"), 1_000);
    ended(thread, 1_100);

    let turn = |root, title: &str, project: Option<&str>, chat, from, until| WorkedTurn {
        root,
        title: title.to_owned(),
        project: project.map(str::to_owned),
        chat,
        from,
        until,
    };
    let under_work =
        |chat, from, until| turn(work, "Fix the cart", Some("shop"), chat, from, until);
    let read = |from, to, running: &[ChatId]| {
        let mut turns = store.worked(from, to, running).unwrap();
        turns.sort_by_key(|turn| (turn.from, turn.chat.0));
        turns
    };
    assert_eq!(
        read(0, 10_000, &[deeper, own, thread, work]),
        [
            under_work(work, 1_000, Some(2_000)),
            under_work(helper, 1_200, Some(2_500)),
            under_work(work, 3_000, Some(4_000)),
            under_work(deeper, 5_000, None),
            turn(own, "Look at the mail", None, own, 6_000, None),
        ]
    );
    assert_eq!(
        read(2_000, 3_000, &[]),
        [under_work(helper, 1_200, Some(2_500))]
    );
    assert_eq!(
        read(1_300, 1_400, &[]),
        [
            under_work(work, 1_000, Some(2_000)),
            under_work(helper, 1_200, Some(2_500)),
        ]
    );
    assert_eq!(
        read(2_600, 5_000, &[deeper]),
        [under_work(work, 3_000, Some(4_000))]
    );
    assert_eq!(read(2_600, 5_001, &[deeper]).len(), 2);
}

#[test]
fn the_start_of_a_turn_is_read_by_the_index_not_from_every_entry_of_its_chat() {
    let store = Store::in_memory().unwrap();
    let work = store.add_chat(None, "Chat 1").unwrap();

    let plan: Vec<String> = store
        .connection
        .prepare(&format!(
            "EXPLAIN QUERY PLAN SELECT min(at) FROM entries INDEXED BY starts
                 WHERE chat = ?1 AND at > ?2 AND at <= ?3 AND {STARTS}"
        ))
        .unwrap()
        .query_map(params![work.0, 0, 1], |row| row.get(3))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        plan.iter()
            .any(|step| step.contains("INDEX starts (chat=? AND at>? AND at<?)")),
        "{plan:?}"
    );
}

#[test]
fn a_database_of_the_version_before_reads_the_turns_that_ran_once_upgraded() {
    let directory = scratch();
    let path = directory.path().join("before.sqlite");
    database_of_version(&path, usize::try_from(VERSION).unwrap() - 1);
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            r#"INSERT INTO entries (chat, number, at, entry) VALUES (1, 0, 1000, '{"human":"Hi."}');
                 INSERT INTO turns (chat, at, how) VALUES (1, 2000, 'done');"#,
        )
        .unwrap();

    let store = Store::open(&path).unwrap();

    let turns = store.worked(0, 10_000, &[]).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!((turns[0].from, turns[0].until), (1_000, Some(2_000)));
    assert_eq!(turns[0].project.as_deref(), Some("cox"));
}

#[test]
fn a_second_standing_thread_cannot_be_written() {
    let store = Store::in_memory().unwrap();
    store.make_standing("Cox").unwrap();
    let other = store.add_chat(None, "Chat 1").unwrap();

    let second = store
        .connection
        .execute("INSERT INTO standing (one, chat) VALUES (2, ?1)", [other.0]);

    assert!(second.is_err());
}

#[test]
fn the_standing_thread_is_not_among_the_chats() {
    let store = Store::in_memory().unwrap();
    let before = store.add_chat(None, "Chat 1").unwrap();
    let standing = store.make_standing("Cox").unwrap().id;
    let after = store.add_chat(None, "Chat 2").unwrap();
    store
        .keep_entry(standing, 0, &Entry::Human("hello".to_owned()))
        .unwrap();
    store
        .keep_entry(after, 0, &Entry::Human("hello".to_owned()))
        .unwrap();

    let listed: Vec<ChatId> = store.chats().unwrap().iter().map(|chat| chat.id).collect();
    assert_eq!(listed, [before, after]);
    let opened: Vec<ChatId> = store
        .opened()
        .unwrap()
        .iter()
        .map(|(chat, _)| *chat)
        .collect();
    assert_eq!(opened, [before, after]);
    let active: Vec<ChatId> = store
        .progress(0)
        .unwrap()
        .active
        .iter()
        .map(|(chat, _)| *chat)
        .collect();
    assert_eq!(active, [after]);
    assert_eq!(
        store.entries(standing).unwrap(),
        [Entry::Human("hello".to_owned())],
        "its conversation is kept as any chat's"
    );
}

#[test]
fn the_standing_thread_is_neither_put_away_nor_marked_done_nor_moved() {
    let store = Store::in_memory().unwrap();
    let project = store.project(Path::new("/src/cox"), "cox").unwrap();
    let chat = store.add_chat(None, "Chat 1").unwrap();
    let made = store.make_standing("Cox").unwrap();

    assert!(store.archive_chat(made.id, true).is_err());
    assert!(
        store
            .resolve_chat(made.id, Some(Resolved::now(ResolvedBy::Human)))
            .is_err()
    );
    assert!(store.move_chat(made.id, Some(project)).is_err());
    assert_eq!(store.standing().unwrap(), Some(made));

    store.archive_chat(chat, true).unwrap();
    store
        .resolve_chat(chat, Some(Resolved::now(ResolvedBy::Human)))
        .unwrap();
    store.move_chat(chat, Some(project)).unwrap();
    let kept = &store.chats().unwrap()[0];
    assert!(kept.archived && kept.resolved.is_some());
    assert_eq!(kept.project, Some(project));
}

#[test]
fn a_store_of_version_35_gets_a_standing_thread_and_keeps_its_chats() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 35);

    let store = Store::open(&path).unwrap();

    assert_eq!(store.standing().unwrap(), None);
    let made = store.make_standing("Cox").unwrap();
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].name, "Chat 1");
    assert_ne!(chats[0].id, made.id);
}

#[test]
fn the_projects_and_chats_of_an_earlier_cox_are_kept_through_the_upgrade() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 1);

    let store = Store::open(&path).unwrap();
    let projects = store.projects().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].folder, Path::new("/src/cox"));
    assert!(!projects[0].archived);
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].name, "Chat 1");
    assert_eq!(chats[0].project, Some(projects[0].id));
    assert_eq!(chats[0].named, Named::Numbered);
    assert!(!chats[0].archived);
    assert_eq!(chats[0].parent, None);
}

#[test]
fn the_plans_kept_before_are_read_as_kept_through_the_upgrade() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 23);
    let step = |id: Option<u64>, text: &str, state, since: i64| Step {
        text: text.to_owned(),
        state,
        since: Some(since),
        started: Some(since),
        id,
    };
    let entries = [
        Entry::Plan(vec![
            step(Some(1), "Read", StepState::InProgress, 10),
            step(Some(2), "Fix", StepState::Pending, 10),
            step(None, "Older", StepState::Completed, 10),
        ]),
        Entry::Human("again".to_owned()),
        Entry::Plan(vec![
            step(Some(1), "Read the code", StepState::Completed, 20),
            step(Some(2), "Fix", StepState::InProgress, 20),
        ]),
    ];
    {
        let connection = Connection::open(&path).unwrap();
        for (number, entry) in entries.iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, ?2, ?3)",
                    params![
                        i64::try_from(number).unwrap(),
                        now(),
                        serde_json::to_string(entry).unwrap()
                    ],
                )
                .unwrap();
        }
    }

    let store = Store::open(&path).unwrap();

    let plans = store.plans().unwrap();
    assert_eq!(
        plans
            .iter()
            .map(|plan| (plan.number, plan.steps.len()))
            .collect::<Vec<_>>(),
        [(2, 2)]
    );
    assert_eq!(
        store.steps(plans[0].chat).unwrap(),
        [
            KeptStep {
                id: 1,
                text: "Read the code".to_owned(),
                started: Some(20),
                done: Some(20),
            },
            KeptStep {
                id: 2,
                text: "Fix".to_owned(),
                started: Some(20),
                done: None,
            },
        ]
    );
    assert_eq!(
        store.progress(0).unwrap().done,
        [(plans[0].chat, "Read the code".to_owned(), 20)]
    );
}

#[test]
fn the_checks_kept_before_tell_the_story_through_the_upgrade() {
    use crate::entry::{Check, CheckState};
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 24);
    let checks = Entry::Checks(vec![Check {
        name: "goal".to_owned(),
        state: CheckState::Failed,
        said: Some("1 test failed".to_owned()),
    }]);
    let entries = [
        Entry::Human("fix it".to_owned()),
        Entry::Reply("Done.".to_owned()),
        checks.clone(),
    ];
    {
        let connection = Connection::open(&path).unwrap();
        for (number, entry) in entries.iter().enumerate() {
            connection
                .execute(
                    "INSERT INTO entries (chat, number, at, entry) VALUES (1, ?1, ?2, ?3)",
                    params![
                        i64::try_from(number).unwrap(),
                        now(),
                        serde_json::to_string(entry).unwrap()
                    ],
                )
                .unwrap();
        }
    }

    let store = Store::open(&path).unwrap();

    let chat = store.chats().unwrap()[0].id;
    let told: Vec<Entry> = store
        .milestones(chat)
        .unwrap()
        .into_iter()
        .map(|(_, entry)| entry)
        .collect();
    assert_eq!(told, [Entry::Human("fix it".to_owned()), checks]);
}

#[test]
fn a_database_upgraded_opens_again_as_it_is() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    database_of_version(&path, 1);
    drop(Store::open(&path).unwrap());

    let again = Store::open(&path);

    assert!(again.is_ok(), "{:#}", again.err().unwrap());
    assert_eq!(again.unwrap().chats().unwrap().len(), 1);
}

#[test]
fn a_write_waits_for_another_cox_writing_the_same_database() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    let other = Connection::open(&path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    // The other Cox holds its write well under the time a write waits.
    let finishing = std::thread::spawn(move || {
        // allow-sleep: the other Cox holds its write a while, under the time a write waits
        std::thread::sleep(Duration::from_millis(200));
        other.execute_batch("COMMIT").unwrap();
    });

    let kept = store.project(Path::new("/src/cox"), "cox");

    finishing.join().unwrap();
    assert!(kept.is_ok(), "{kept:?}");
    assert_eq!(store.projects().unwrap().len(), 1);
}

#[test]
fn what_is_kept_lasts_past_closing_the_database() {
    let directory = scratch();
    let path = directory.path().join("kept").join("chats.sqlite");
    {
        let store = Store::open(&path).unwrap();
        let project = store.project(Path::new("/src/cox"), "cox").unwrap();
        let chat = store.add_chat(Some(project), "Chat 1").unwrap();
        store
            .keep_entry(chat, 0, &Entry::Human("hello".to_owned()))
            .unwrap();
    }

    let store = Store::open(&path).unwrap();
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].name, "Chat 1");
    assert_eq!(
        store.entries(chats[0].id).unwrap(),
        [Entry::Human("hello".to_owned())]
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_database_from_a_newer_cox_is_refused() {
    let directory = scratch();
    let path = directory.path().join("chats.sqlite");
    drop(Store::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", VERSION + 1)
        .unwrap();

    let error = Store::open(&path).err().expect("the database is refused");
    assert!(format!("{error:#}").contains("newer Cox"), "{error:#}");
    assert_eq!(
        error.downcast_ref::<Newer>(),
        Some(&Newer {
            version: VERSION + 1
        })
    );
    let version: i64 = Connection::open(&path)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, VERSION + 1, "it is left as it was");
}
