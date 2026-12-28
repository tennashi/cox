//! The human's habits, through the daemon: what the standing thread's
//! agent is sent of them.

use cox_core::store::{Habit, Wrote};

use super::wire::HabitEdit;
use super::*;

/// "Do it again with poteto-mode. Always do so from now on", as the human says it in Japanese.
const REDO_AND_ALWAYS: &str = "poteto-mode \u{3067}\u{3084}\u{308a}\u{76f4}\u{3057}\u{3066}\u{3002}\u{4eca}\u{5f8c}\u{306f}\u{5fc5}\u{305a}\u{305d}\u{3046}\u{3057}\u{3066}";

/// "Report in Japanese. And no need to confirm."
const TWO_ASKS: &str = "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{306b}\u{3057}\u{3066}\u{3002}\u{305d}\u{308c}\u{3068}\u{78ba}\u{8a8d}\u{306f}\u{8981}\u{3089}\u{306a}\u{3044}";

/// A habit in Japanese: "Write reports in Japanese."
const REPORTS: &str =
    "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}";

/// "Reports always in Japanese", the words it was learned from.
const ALWAYS_JAPANESE: &str =
    "\u{5831}\u{544a}\u{306f}\u{5fc5}\u{305a}\u{65e5}\u{672c}\u{8a9e}\u{3067}";

/// "Always do so from now on."
const ALWAYS_SO: &str = "\u{4eca}\u{5f8c}\u{306f}\u{5fc5}\u{305a}\u{305d}\u{3046}\u{3057}\u{3066}";

/// "Kept as a habit.", an agent's answer.
const KEPT_IT: &str =
    "\u{7656}\u{3068}\u{3057}\u{3066}\u{6b8b}\u{3057}\u{307e}\u{3057}\u{305f}\u{3002}";

/// "Report in Japanese."
const IN_JAPANESE: &str =
    "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{306b}\u{3057}\u{3066}";

/// "No need to confirm."
const NO_CONFIRMING: &str = "\u{78ba}\u{8a8d}\u{306f}\u{8981}\u{3089}\u{306a}\u{3044}";

/// "The shop is fine.", an agent's answer.
const SHOP_IS_FINE: &str = "\u{30b7}\u{30e7}\u{30c3}\u{30d7}\u{306f}\u{554f}\u{984c}\u{3042}\u{308a}\u{307e}\u{305b}\u{3093}\u{3002}";

/// Has the agent of the chat `key` do `edit` to the human's habits, as
/// `keep_habit` and `drop_habit` do, from the human's words `said`.
fn edits(daemon: &mut Daemon, key: u64, edit: HabitEdit, said: &str) -> Result<String, String> {
    let (answer, mut done) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::Habit {
            edit,
            said: said.to_owned(),
            answer,
        },
    );
    done.try_recv().unwrap()
}

fn keep(text: &str) -> HabitEdit {
    HabitEdit::Keep {
        text: text.to_owned(),
    }
}

/// What Cox noted in the conversation of the chat `key`, beside its
/// turns.
fn noted(daemon: &mut Daemon, key: u64) -> Vec<String> {
    let entries = daemon.chat(key).unwrap().conversation().entries();
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Aside(note) => Some(note.clone()),
            _ => None,
        })
        .collect()
}

/// What the habits are told under while none holds, and while some do.
const NONE_YET: &str = "The human's habits, as Cox keeps them for you: none yet.";
const WHOLE: &str = "This is the whole list as it stands";

#[test]
fn while_none_holds_the_thread_is_told_how_one_is_kept_with_its_first_line_alone() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let thread = float_opens(&mut daemon);

        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;

        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.starts_with("hello\n\n[Cox tells you with this line: ")
                && line.contains(&format!("\n\n{NONE_YET}"))
                && line.contains("keep it with keep_habit, in their language")
                && line.contains("drop it with drop_habit")
                && line.ends_with(']'),
            "{line}"
        );
        thread_ends(&agents, "Hello.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "and again");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["and again"]);
    });
}

#[test]
fn the_habits_the_store_keeps_are_told_with_the_first_line_after_coxd_starts() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        store.make_standing(standing::NAME).unwrap();
        store
            .keep_habit("Confirm before a merge.", &Wrote::Human, 0)
            .unwrap();
        let learned = Wrote::Thread {
            said: ALWAYS_JAPANESE.to_owned(),
        };
        store.keep_habit(REPORTS, &learned, 0).unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);

        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;

        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.contains(WHOLE)
                && line.contains(&format!(
                    "\n\n- habit 1: Confirm before a merge.\n- habit 2: {REPORTS}\n\n"
                ))
                && !line.contains(NONE_YET),
            "{line}"
        );
        // The conversation keeps the human's words alone.
        let entries = daemon.chat(thread).unwrap().conversation().entries();
        assert_eq!(entries, [Entry::Human("hello".to_owned())]);
    });
}

#[test]
fn the_standing_thread_keeps_changes_and_drops_a_habit_on_the_human_s_words() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let thread = float_opens(&mut daemon);
        let rule = "When you hand work to a project's chat, start its prompt with \
                    /pstack:poteto-mode.";
        says(&mut daemon, thread, REDO_AND_ALWAYS);
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        let kept = edits(&mut daemon, thread, keep(rule), ALWAYS_SO).unwrap();

        assert_eq!(
            kept,
            format!(
                "Kept habit 1: {rule}\n\nThe human's habits, as they stand now:\n- habit 1: \
                 {rule}"
            )
        );
        let stored = daemon.store.habits().unwrap();
        let [
            Habit {
                id: 1, text, by, ..
            },
        ] = &stored[..]
        else {
            panic!("one habit is kept: {stored:?}");
        };
        assert_eq!(text, rule);
        assert_eq!(
            by,
            &Wrote::Thread {
                said: ALWAYS_SO.to_owned()
            }
        );
        assert_eq!(noted(&mut daemon, thread), [format!("Habit kept: {rule}")]);
        // Called again, it keeps nothing new and notes nothing.
        let again = edits(&mut daemon, thread, keep(rule), ALWAYS_SO).unwrap();
        assert!(again.starts_with("Habit 1 holds already"), "{again}");
        assert_eq!(daemon.store.habits().unwrap().len(), 1);
        assert_eq!(noted(&mut daemon, thread).len(), 1);

        // Its agent has the habits as the answer listed them: the next
        // line tells nothing.
        thread_ends(&agents, KEPT_IT);
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, TWO_ASKS);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), [TWO_ASKS]);

        let change = HabitEdit::Change {
            habit: 1,
            text: REPORTS.to_owned(),
        };
        let changed = edits(&mut daemon, thread, change, IN_JAPANESE).unwrap();
        assert!(
            changed.starts_with(&format!("Habit 1 now reads: {REPORTS}\n\n")),
            "{changed}"
        );
        let remove = HabitEdit::Remove { habit: 1 };
        let dropped = edits(&mut daemon, thread, remove.clone(), NO_CONFIRMING).unwrap();
        assert_eq!(
            dropped,
            format!("Dropped habit 1: {REPORTS}\n\nNo habit holds now.")
        );
        assert_eq!(daemon.store.habits().unwrap(), []);
        assert_eq!(
            noted(&mut daemon, thread),
            [
                format!("Habit kept: {rule}"),
                format!("Habit changed: {REPORTS}"),
                format!("Habit removed: {REPORTS}"),
            ]
        );
        let gone = edits(&mut daemon, thread, remove, NO_CONFIRMING).unwrap_err();
        assert!(gone.starts_with("No habit of that number holds"), "{gone}");
    });
}

#[test]
fn a_habit_is_kept_only_with_words_the_human_wrote_in_the_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        says(
            &mut daemon,
            thread,
            "Always confirm with me before a merge.",
        );
        pump(&mut daemon, &mut heard).await;

        let refused = edits(
            &mut daemon,
            thread,
            keep("Poll CI every hour."),
            "check CI every hour",
        )
        .unwrap_err();
        assert!(
            refused.starts_with("The human wrote no such words here") && refused.ends_with("kept."),
            "{refused}"
        );
        assert_eq!(daemon.store.habits().unwrap(), []);
        assert_eq!(noted(&mut daemon, thread), Vec::<String>::new());

        // No chat of a project keeps one, whatever its human wrote.
        let shop = keyed(&daemon, shop_chat.number());
        assert_eq!(
            edits(&mut daemon, shop, keep("Confirm before a merge."), "Always"),
            Err("only the human's standing thread keeps their habits".to_owned())
        );

        // Their own words, however spaced and quoted, keep it.
        let said = "\u{300c}Always  confirm with me\u{300d}";
        edits(&mut daemon, thread, keep("Confirm before a merge."), said).unwrap();
        assert_eq!(daemon.store.habits().unwrap().len(), 1);
    });
}

#[test]
fn a_habit_is_not_kept_in_a_turn_a_wake_started() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let thread = float_opens(&mut daemon);
        let said = "Look at CI in an hour, as you always should.";
        says(&mut daemon, thread, said);
        pump(&mut daemon, &mut heard).await;
        books(&mut daemon, 60, "Look at CI.", &at("09:00")).unwrap();
        thread_ends(&agents, "I look at 10:00.");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_booked(&at("10:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1, "the wake started a turn");

        // The human wrote the words, but did not start this turn.
        let refused = edits(&mut daemon, thread, keep("Look at CI each hour."), said).unwrap_err();
        assert!(
            refused.starts_with(
                "This turn started on what Cox told you, not on a line of the human's: keep, \
                 change or drop a habit only on what they say"
            ),
            "{refused}"
        );
        assert_eq!(daemon.store.habits().unwrap(), []);

        // In a turn a line of theirs starts, the same words keep it.
        thread_ends(&agents, "CI passed.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "Yes, keep that as a habit.");
        pump(&mut daemon, &mut heard).await;
        edits(&mut daemon, thread, keep("Look at CI each hour."), said).unwrap();
        assert_eq!(daemon.store.habits().unwrap().len(), 1);
    });
}

#[test]
fn a_habit_is_not_kept_in_a_turn_a_report_started() {
    on_daemon(async {
        // The thread's turn started on the report of a chat it opened,
        // which asks the human something.
        let mut asks = LookAsks::new().await;
        let thread = asks.thread;
        // What the human wrote to the thread before.
        let said = "work";

        let refused = edits(&mut asks.daemon, thread, keep("Always work."), said).unwrap_err();
        assert!(
            refused.starts_with("This turn started on what Cox told you"),
            "{refused}"
        );
        assert_eq!(asks.daemon.store.habits().unwrap(), []);

        asks.ends(0, "\"Look\" asks you something.").await;
        says(&mut asks.daemon, thread, "Keep that: always work.");
        asks.pump().await;
        edits(&mut asks.daemon, thread, keep("Always work."), said).unwrap();
        assert_eq!(asks.daemon.store.habits().unwrap().len(), 1);
    });
}

#[test]
fn the_habits_are_kept_as_coxd_starts_again_and_one_dropped_is_told_as_gone() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        says(
            &mut daemon,
            thread,
            "Always confirm before a merge, and never post to Slack.",
        );
        pump(&mut daemon, &mut heard).await;
        edits(
            &mut daemon,
            thread,
            keep("Confirm before a merge."),
            "Always confirm before a merge",
        )
        .unwrap();
        edits(
            &mut daemon,
            thread,
            keep("Read Slack, never post."),
            "never post to Slack",
        )
        .unwrap();
        thread_ends(&agents, "Kept both.");
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        // coxd starts again: its agent is told the list with its first
        // line, whether its session goes on or not.
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "Slack is fine to post to after all.");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        assert!(
            sent[0].contains(
                "\n\n- habit 1: Confirm before a merge.\n- habit 2: Read Slack, never post.\n\n"
            ),
            "{}",
            sent[0]
        );

        let remove = HabitEdit::Remove { habit: 2 };
        edits(&mut daemon, thread, remove, "Slack is fine to post to").unwrap();
        thread_ends(&agents, "Dropped.");
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        // What was dropped is in no list told from then on, and the list
        // says it is whole.
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        assert!(
            sent[0].contains(WHOLE)
                && sent[0].contains("\n\n- habit 1: Confirm before a merge.\n\n")
                && !sent[0].contains("Slack"),
            "{}",
            sent[0]
        );
    });
}

/// The human's habits, as the window and the phones were last listed
/// them: each by its number, with its text and whether the thread wrote
/// it.
fn listed(daemon: &mut Daemon) -> Vec<(i64, String, bool)> {
    daemon.settle();
    let row = daemon.listed.clone().unwrap().standing.unwrap();
    row.habits
        .into_iter()
        .map(|habit| {
            let learned = matches!(habit.by, Wrote::Thread { .. });
            (habit.id, habit.text, learned)
        })
        .collect()
}

#[test]
fn the_human_s_edits_hold_and_the_thread_is_told_the_list_with_its_next_line() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "Reports in Japanese, always.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);
        edits(
            &mut daemon,
            thread,
            keep("Report in Japanese."),
            "Reports in Japanese, always.",
        )
        .unwrap();
        thread_ends(&agents, "Kept.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            listed(&mut daemon),
            [(1, "Report in Japanese.".to_owned(), true)]
        );

        // The human keeps one, changes the thread's and takes theirs
        // back, in a turn of no one's, with no words to give.
        daemon.act(ToDaemon::Habit(keep("Confirm before a merge.")));
        daemon.act(ToDaemon::Habit(HabitEdit::Change {
            habit: 1,
            text: REPORTS.to_owned(),
        }));
        assert_eq!(
            listed(&mut daemon),
            [
                (1, REPORTS.to_owned(), false),
                (2, "Confirm before a merge.".to_owned(), false),
            ]
        );
        assert_eq!(daemon.store.habits().unwrap().len(), 2);
        daemon.act(ToDaemon::Habit(HabitEdit::Remove { habit: 2 }));
        // Done again, or to what does not hold, it does nothing.
        daemon.act(ToDaemon::Habit(HabitEdit::Remove { habit: 2 }));
        daemon.act(ToDaemon::Habit(HabitEdit::Change {
            habit: 7,
            text: "Nothing.".to_owned(),
        }));
        assert_eq!(listed(&mut daemon), [(1, REPORTS.to_owned(), false)]);
        // Cox notes only what the thread wrote.
        assert_eq!(
            noted(&mut daemon, thread),
            ["Habit kept: Report in Japanese."]
        );

        // Its agent is told the list as it stands with its next line,
        // whole, and not again while it stands.
        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.starts_with(
                "hello\n\n[Cox tells you with this line: The human's habits, as Cox keeps them \
                 for you: "
            ) && line.contains(WHOLE)
                && line.contains(&format!("\n\n- habit 1: {REPORTS}\n\n"))
                && !line.contains("merge"),
            "{line}"
        );
        thread_ends(&agents, "Hello.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "and again");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["and again"]);
    });
}

#[test]
fn the_human_keeps_a_habit_before_there_is_a_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _heard) = played_daemon(&home, &agents);

        daemon.act(ToDaemon::Habit(keep("Confirm before a merge.")));

        assert_eq!(
            listed(&mut daemon),
            [(1, "Confirm before a merge.".to_owned(), false)]
        );
        assert_eq!(daemon.store.habits().unwrap()[0].by, Wrote::Human);
    });
}

const PROJECTS: &str = "The human's projects, as they stand now: ";

fn ends(agents: &PlayedAgents, agent: usize, reply: &str) {
    tells(
        &agents.0.borrow()[agent],
        [
            AgentEvent::ReplyText(reply.to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
}

fn reports_the_human_reads(daemon: &mut Daemon, key: u64) -> Vec<Vec<entry::Report>> {
    let entries = daemon.chat(key).unwrap().conversation().entries();
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Reports(reports) => Some(reports.of.clone()),
            _ => None,
        })
        .collect()
}

fn look_found_it() -> entry::Report {
    entry::Report {
        name: "Look".to_owned(),
        stands: entry::Stands::Ended,
        said: Some("Found it.".to_owned()),
        ci: Vec::new(),
    }
}

#[test]
fn a_report_that_is_the_thread_s_first_line_as_coxd_starts_again_tells_what_a_line_would() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        daemon.act(ToDaemon::Habit(keep("Confirm before a merge.")));
        says(&mut daemon, thread, "look at the shop");
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        pump(&mut daemon, &mut heard).await;
        ends(&agents, 1, "Found it.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents).len(), 1, "not told yet");

        let (mut again, mut heard) = started_again(&daemon, &agents);
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;

        let sent = last_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the report went: {sent:?}");
        };
        assert!(
            line.starts_with(FOUND_IT)
                && line.contains(&format!("\n\n{PROJECTS}"))
                && line.contains("\n- shop, in ")
                && line.contains(WHOLE)
                && line.contains("\n\n- habit 1: Confirm before a merge.\n\n"),
            "{line}"
        );
        let thread = again.standing.as_ref().unwrap().key();
        assert_eq!(
            reports_the_human_reads(&mut again, thread),
            [[look_found_it()]]
        );

        thread_ends(&agents, "The shop is fine.");
        pump(&mut again, &mut heard).await;
        says(&mut again, thread, "and the notes?");
        pump(&mut again, &mut heard).await;
        let sent = last_prompts(&agents);
        assert!(
            sent[0].contains(PROJECTS) && !sent[0].contains("Look") && !sent[0].contains("habit"),
            "{sent:?}"
        );
        thread_ends(&agents, "Nothing runs there.");
        pump(&mut again, &mut heard).await;
        says(&mut again, thread, "thanks");
        pump(&mut again, &mut heard).await;
        assert_eq!(last_prompts(&agents), ["thanks"]);
    });
}

#[test]
fn a_report_tells_the_thread_the_habits_the_human_changed_since_and_none_that_stand() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "look at both");
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        runs_look(&mut daemon, thread, Some("notes")).unwrap();
        pump(&mut daemon, &mut heard).await;
        ends(&agents, 0, "Two chats look.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        daemon.act(ToDaemon::Habit(keep(REPORTS)));
        ends(&agents, 1, "Found it.");
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);

        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the report went: {sent:?}");
        };
        assert!(
            line.starts_with(FOUND_IT)
                && line.contains(WHOLE)
                && line.contains(&format!("\n\n- habit 1: {REPORTS}\n\n")),
            "{line}"
        );
        assert_eq!(
            reports_the_human_reads(&mut daemon, thread),
            [[look_found_it()]]
        );

        ends(&agents, 0, SHOP_IS_FINE);
        pump(&mut daemon, &mut heard).await;
        ends(&agents, 2, "Found it.");
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the other report went: {sent:?}");
        };
        assert!(
            line.starts_with(FOUND_IT) && !line.contains("habit") && !line.contains(NONE_YET),
            "{line}"
        );
        assert_eq!(
            reports_the_human_reads(&mut daemon, thread),
            [[look_found_it()], [look_found_it()]]
        );
    });
}

#[test]
fn a_report_to_a_chat_of_a_project_tells_it_nothing_of_the_projects_or_the_habits() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener
            .daemon
            .act(ToDaemon::Habit(keep("Confirm before a merge.")));

        opener.ends(0, "Found it.");
        opener.pump().await;

        let sent = opener.prompts();
        let [line] = &sent[..] else {
            panic!("the report went: {sent:?}");
        };
        assert!(
            line.starts_with(FOUND_IT) && !line.contains(PROJECTS) && !line.contains("habit"),
            "{line}"
        );
    });
}

fn compacts(agents: &PlayedAgents) {
    tells(
        &agents.0.borrow()[0],
        [AgentEvent::Compacted(cox_acp::Compaction {
            trigger: Some(cox_acp::CompactionTrigger::Automatic),
            before: Some(190_000),
            after: Some(20_000),
            took: None,
            failed: None,
        })],
    );
}

#[test]
fn once_its_agent_compacted_the_thread_is_told_all_that_holds_again_with_its_next_line_alone() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        daemon.act(ToDaemon::Habit(keep("Confirm before a merge.")));
        says(&mut daemon, thread, "Look at CI in an hour.");
        pump(&mut daemon, &mut heard).await;
        let now = at("09:00").with_time_zone(jiff::tz::TimeZone::system());
        books(&mut daemon, 60, "Look at CI.", &now).unwrap();
        thread_ends(&agents, "I look at 10:00.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        says(&mut daemon, thread, "thanks");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["thanks"]);

        compacts(&agents);
        thread_ends(&agents, "Welcome.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "and now?");
        pump(&mut daemon, &mut heard).await;

        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.starts_with(&format!(
                "and now?\n\n[Cox tells you with this line: {PROJECTS}"
            )) && line.contains("\n- shop, in ")
                && line.contains("\n\nThe wakes you booked, as they stand now")
                && line.contains("\n- wake 1, due ")
                && line.contains(WHOLE)
                && line.contains("\n\n- habit 1: Confirm before a merge.\n\n"),
            "{line}"
        );

        thread_ends(&agents, "Nothing new.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "good");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["good"]);
    });
}
