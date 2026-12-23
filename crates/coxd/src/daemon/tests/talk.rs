//! The human's talk with the standing thread, through the daemon: what
//! the chats came to while they talk starts no turn of the thread, and
//! goes once the talk has rested.

use super::*;

/// A daemon with the projects `shop` and `notes` and the standing thread,
/// by its key, which the human wrote nothing to, and which opened a chat
/// `Look` in each project.
async fn thread_with_no_talk_opened_two(
    home: &Path,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>, u64) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let (store, _) = shop_and_notes(home);
    let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
    let thread = float_opens(&mut daemon);
    pump(&mut daemon, &mut heard).await;
    runs_look(&mut daemon, thread, Some("shop")).unwrap();
    runs_look(&mut daemon, thread, Some("notes")).unwrap();
    pump(&mut daemon, &mut heard).await;
    standing_prompts(agents);
    (daemon, heard, thread)
}

/// The prompts the standing thread's agent was sent since last asked,
/// whenever it started.
fn standing_prompts(agents: &PlayedAgents) -> Vec<String> {
    let mut agents = agents.0.borrow_mut();
    let Some(standing) = agents.iter_mut().find(|agent| agent.seat == Seat::Standing) else {
        return Vec::new();
    };
    std::iter::from_fn(|| standing.commands.try_recv().ok())
        .filter_map(|command| match command {
            crate::agent::Command::Prompt(prompt) => Some(prompt.text),
            _ => None,
        })
        .collect()
}

/// Has the agent of a chat of a project, the `nth` of those started, end
/// its turn, saying `said`.
fn project_ends(agents: &PlayedAgents, nth: usize, said: &str) {
    let agents = agents.0.borrow();
    let agent = agents
        .iter()
        .filter(|agent| agent.seat == Seat::Project)
        .nth(nth)
        .expect("its agent started");
    tells(
        agent,
        [
            AgentEvent::ReplyText(said.to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
}

#[test]
fn reports_that_come_while_the_human_talks_with_the_thread_go_in_one_turn_once_the_talk_rested() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _) = thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "look at both");
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        runs_look(&mut daemon, thread, Some("notes")).unwrap();
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "Two chats look.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);

        // Each chat ends while the talk has not rested: the thread waits
        // for a line, and none of Cox's starts a turn of it.
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        project_ends(&agents, 1, "Fixed it.");
        pump(&mut daemon, &mut heard).await;
        daemon.tell_reports(Instant::now() + standing::SETTLES / 2);
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());
        assert_eq!(
            daemon.chat(thread).unwrap().conversation().state(),
            State::Idle
        );

        talk_rested(&mut daemon);
        let sent = standing_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("both reports go in one line: {sent:?}");
        };
        let fixed = "The subagent \"Look\" ended its turn. It last said:\n\nFixed it.";
        assert!(
            line.starts_with(&format!("{FOUND_IT}\n\n{fixed}")),
            "{line}"
        );
        // Told, they are not told again.
        standing_ends(&agents, "Both looked.");
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());
    });
}

#[test]
fn the_end_of_a_turn_the_human_s_line_started_counts_the_talk_s_rest_anew() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _) = thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "look at the shop");
        let written = Instant::now();
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        pump(&mut daemon, &mut heard).await;
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "A chat looks.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);

        // The human reads the reply that just came: the rest is counted
        // from there, not from when they wrote the line it answers.
        daemon.tell_reports(written + standing::SETTLES);
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());

        talk_rested(&mut daemon);
        let sent = standing_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the report goes once the talk rested: {sent:?}");
        };
        assert!(line.starts_with(FOUND_IT), "{line}");
    });
}

#[test]
fn with_no_talk_a_report_starts_a_turn_of_the_thread_at_once() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, _) = thread_with_no_talk_opened_two(&home, &agents).await;

        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;

        let sent = standing_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the report went: {sent:?}");
        };
        assert!(line.starts_with(FOUND_IT), "{line}");
    });
}

#[test]
fn a_turn_of_the_thread_that_a_report_started_does_not_hold_the_next_report() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, _) = thread_with_no_talk_opened_two(&home, &agents).await;
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "The shop is fine.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);

        project_ends(&agents, 1, "Fixed it.");
        pump(&mut daemon, &mut heard).await;

        let sent = standing_prompts(&agents);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("Fixed it."), "{sent:?}");
    });
}

#[test]
fn the_human_s_answer_to_what_the_thread_asks_them_holds_the_next_report() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread) = thread_with_no_talk_opened_two(&home, &agents).await;
        // In the turn a report started, the thread asks the human, who
        // answers on its card.
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        let asks = |agents: &PlayedAgents| {
            let agents = agents.0.borrow();
            agents
                .iter()
                .position(|agent| agent.seat == Seat::Standing)
                .expect("its agent started")
        };
        tells(
            &agents.0.borrow()[asks(&agents)],
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            daemon.chat(thread).unwrap().conversation().state(),
            State::Asking
        );
        daemon.act(ToDaemon::Choose {
            key: thread,
            index: 1,
        });
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "Left the build as it is.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);

        project_ends(&agents, 1, "Fixed it.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());

        talk_rested(&mut daemon);
        let sent = standing_prompts(&agents);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("Fixed it."), "{sent:?}");
    });
}

#[test]
fn what_the_chats_came_to_stays_gathered_while_the_human_talks_with_the_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, _, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;

        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), [], "none goes into the talk");
        assert_eq!(daemon.gathered.happened().len(), 1, "it is held");

        gathered_and_rested(&mut daemon, "09:04");
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        let [(when, line)] = &woken[..] else {
            panic!("one wake tells it: {woken:?}");
        };
        assert_eq!(when, "09:04");
        assert!(
            line.contains("\n- \"work\" (chat 1), in shop: its turn ended at "),
            "{line}"
        );
        assert_eq!(daemon.gathered.happened(), []);
    });
}

#[test]
fn a_chat_of_a_project_hears_its_subagents_while_the_human_talks_with_the_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, shop, None).unwrap();
        pump(&mut daemon, &mut heard).await;
        project_ends(&agents, 0, "A chat looks.");
        pump(&mut daemon, &mut heard).await;
        prompts_of(&agents, 1);
        says(&mut daemon, thread, "and the notes?");
        pump(&mut daemon, &mut heard).await;

        project_ends(&agents, 1, "Found it.");
        pump(&mut daemon, &mut heard).await;

        let sent = prompts_of(&agents, 1);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].starts_with(FOUND_IT), "{sent:?}");
    });
}

#[test]
fn a_report_held_while_the_human_talked_with_the_thread_is_told_once_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _) = thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "look at the shop");
        pump(&mut daemon, &mut heard).await;
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "A chat looks.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(standing_prompts(&agents), Vec::<String>::new(), "held");

        let (mut again, mut heard) = started_again(&daemon, &agents);
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;

        let sent = last_prompts(&agents);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].starts_with(FOUND_IT), "{sent:?}");
    });
}

/// Has the agent of the chat `key` read what Cox holds of the chats kept
/// as `chats`, or of all that is held, as `held_reports` does.
fn reads_held(daemon: &mut Daemon, key: u64, chats: Option<Vec<i64>>) -> Result<String, String> {
    let (answer, mut told) = oneshot::channel();
    daemon.asked(key, ChatRequest::HeldReports { chats, answer });
    told.try_recv().unwrap()
}

/// A daemon with the standing thread, by its key, which the human talks
/// with, and two chats whose word is held behind the talk, by their
/// numbers: `Look`, which the thread opened in `shop` and which ended
/// saying `Found it.`, and the human's chat of `notes`, by its key too,
/// which ended saying `Noted.`.
async fn two_held(
    home: &Path,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>, u64, i64, (u64, i64)) {
    let (mut daemon, mut heard, thread, [_, notes]) =
        thread_beside_shop_and_notes(home, agents).await;
    says(&mut daemon, thread, "look at the shop");
    pump(&mut daemon, &mut heard).await;
    let look = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
    pump(&mut daemon, &mut heard).await;
    standing_ends(agents, "A chat looks.");
    pump(&mut daemon, &mut heard).await;
    project_ends(agents, 0, "Found it.");
    pump(&mut daemon, &mut heard).await;
    submit(&mut daemon, notes);
    pump(&mut daemon, &mut heard).await;
    last_ends(agents, "Noted.");
    pump(&mut daemon, &mut heard).await;
    standing_prompts(agents);
    let number = daemon.slot(notes).unwrap().kept.unwrap().number();
    (daemon, heard, thread, look, (notes, number))
}

#[test]
fn the_human_s_next_line_names_the_chats_held_once_and_not_what_they_came_to() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, look, (_, notes)) = two_held(&home, &agents).await;

        says(&mut daemon, thread, "and what else?");
        pump(&mut daemon, &mut heard).await;

        let sent = standing_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the line went: {sent:?}");
        };
        let named = format!(
            "{}\n- \"Look\" (chat {look}), in shop: its turn ended.\n- \"work\" (chat {notes}), \
             in notes: its turn ended.",
            standing::HELD
        );
        assert!(line.starts_with("and what else?\n\n"), "{line}");
        assert!(line.contains(&named), "{line}");
        assert!(
            !line.contains("Found it.") && !line.contains("Noted."),
            "{line}"
        );
        // It starts no turn by itself, and a further line names them no
        // more while they are the same.
        standing_ends(&agents, "Nothing else.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "thanks");
        pump(&mut daemon, &mut heard).await;
        let sent = standing_prompts(&agents);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(!sent[0].contains(standing::HELD), "{sent:?}");
    });
}

#[test]
fn a_wake_and_a_line_of_reports_do_not_name_the_chats_held() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _heard, ..) = two_held(&home, &agents).await;

        talk_rested(&mut daemon);

        let sent = standing_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("the report went: {sent:?}");
        };
        assert!(line.starts_with(FOUND_IT), "{line}");
        assert!(!line.contains(standing::HELD), "{line}");
    });
}

#[test]
fn what_the_thread_read_with_held_reports_is_not_told_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, look, (notes_key, notes)) =
            two_held(&home, &agents).await;
        says(&mut daemon, thread, "what did the look find?");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);

        // It reads the one it names, whole, and is told what is held
        // still.
        let read = reads_held(&mut daemon, thread, Some(vec![look])).unwrap();
        assert!(read.starts_with(FOUND_IT), "{read}");
        assert!(
            read.ends_with(&format!(
                "\n\nHeld still:\n- \"work\" (chat {notes}), in notes: its turn ended."
            )),
            "{read}"
        );
        // A chat that is not held is answered so, and only the thread
        // reads what is held.
        let read = reads_held(&mut daemon, thread, Some(vec![look])).unwrap();
        assert!(
            read.starts_with(&format!("Chat {look} is not held")),
            "{read}"
        );
        assert!(reads_held(&mut daemon, notes_key, None).is_err());

        // Its report read, the chat is told no more once the talk
        // rested, and the other is, in its wake.
        standing_ends(&agents, "It found it.");
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());
        gathered_and_rested(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        let [(_, line)] = &woken[..] else {
            panic!("one wake tells the other chat: {woken:?}");
        };
        assert!(
            line.contains(&format!(
                "\n- \"work\" (chat {notes}), in notes: its turn ended at "
            )),
            "{line}"
        );
        assert!(!line.contains("\"Look\""), "{line}");
    });
}

#[test]
fn a_chat_held_again_once_its_report_was_told_is_named_again_with_the_human_s_next_line() {
    use crate::github::CheckState;

    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _) = thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "ship the shop");
        pump(&mut daemon, &mut heard).await;
        let look = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "A chat ships it.");
        pump(&mut daemon, &mut heard).await;
        let opens = opens_423();
        tells(
            agents
                .0
                .borrow()
                .iter()
                .find(|agent| agent.seat == Seat::Project)
                .expect("its agent started"),
            [opens],
        );
        project_ends(&agents, 0, "Found it.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);
        let named = format!(
            "{}\n- \"Look\" (chat {look}), in shop: its turn ended.",
            standing::HELD
        );

        says(&mut daemon, thread, "what came in?");
        pump(&mut daemon, &mut heard).await;
        let sent = standing_prompts(&agents);
        assert!(sent[0].contains(&named), "{sent:?}");
        standing_ends(&agents, "A chat ended.");
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        let sent = standing_prompts(&agents);
        assert!(sent[0].starts_with(FOUND_IT), "{sent:?}");
        standing_ends(&agents, "It found it.");
        pump(&mut daemon, &mut heard).await;

        let (pull, status) = pull_423();
        let now = Instant::now();
        daemon.due_pulls(now);
        daemon.pulled(&pull, Ok(status(CheckState::Pending)), now);
        daemon.pulled(&pull, Ok(status(CheckState::Failed)), now);
        pump(&mut daemon, &mut heard).await;
        daemon.tell_reports(Instant::now() + standing::SETTLES / 2);
        assert_eq!(
            standing_prompts(&agents),
            Vec::<String>::new(),
            "how CI ended is held behind the talk"
        );

        says(&mut daemon, thread, "anything new?");
        pump(&mut daemon, &mut heard).await;
        let sent = standing_prompts(&agents);
        assert!(sent[0].contains(&named), "{sent:?}");
    });
}

#[test]
fn what_held_reports_cannot_answer_stays_held() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _heard, thread, ..) = two_held(&home, &agents).await;

        let (answer, told) = oneshot::channel();
        drop(told);
        daemon.asked(
            thread,
            ChatRequest::HeldReports {
                chats: None,
                answer,
            },
        );

        let read = reads_held(&mut daemon, thread, None).unwrap();
        assert!(read.starts_with(FOUND_IT), "{read}");
        assert!(read.contains("Noted."), "{read}");
    });
}

#[test]
fn all_that_is_held_read_with_held_reports_starts_no_turn_once_the_talk_rested() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _, (_, notes)) = two_held(&home, &agents).await;
        says(&mut daemon, thread, "what came in?");
        pump(&mut daemon, &mut heard).await;

        let read = reads_held(&mut daemon, thread, None).unwrap();
        assert!(read.starts_with(FOUND_IT), "{read}");
        assert!(
            read.contains(&format!(
                "- \"work\" (chat {notes}), in notes: its turn ended at "
            )) && read.contains("Noted.")
                && read.ends_with("\n\nNothing is held now."),
            "{read}"
        );
        assert_eq!(daemon.gathered.happened(), []);

        standing_ends(&agents, "Two chats ended.");
        pump(&mut daemon, &mut heard).await;
        standing_prompts(&agents);
        talk_rested(&mut daemon);
        gathered_and_rested(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(standing_prompts(&agents), Vec::<String>::new());
        assert_eq!(wakes(&mut daemon), []);
        // With nothing held, a line names none.
        says(&mut daemon, thread, "thanks");
        pump(&mut daemon, &mut heard).await;
        let sent = standing_prompts(&agents);
        assert!(!sent[0].contains(standing::HELD), "{sent:?}");
    });
}
