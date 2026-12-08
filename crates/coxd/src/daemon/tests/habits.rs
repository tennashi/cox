//! The human's habits, through the daemon: what the standing thread's
//! agent is sent of them.

use cox_core::store::Wrote;

use super::*;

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
            said: "報告は必ず日本語で".to_owned(),
        };
        store
            .keep_habit("報告は日本語で書く。", &learned, 0)
            .unwrap();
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
                && line.contains(
                    "\n\n- habit 1: Confirm before a merge.\n- habit 2: 報告は日本語で書く。\n\n"
                )
                && !line.contains(NONE_YET),
            "{line}"
        );
        // The conversation keeps the human's words alone.
        let entries = daemon.chat(thread).unwrap().conversation().entries();
        assert_eq!(entries, [Entry::Human("hello".to_owned())]);
    });
}
