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
