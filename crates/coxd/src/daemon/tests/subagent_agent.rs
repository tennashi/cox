//! The agent the chat of a subagent talks to, through the daemon: the one
//! the agent that runs it names, or the settings do, or else its
//! opener's.

use super::*;

/// The agents a test plays: the one a chat starts with, `played`, and the
/// human's `Claude Agent` and `Codex`, the settings naming `for_subagents`
/// for the chats of subagents.
fn agents(for_subagents: Option<&'static str>) -> Rc<PlayedAgents> {
    Rc::new(PlayedAgents(
        std::cell::RefCell::default(),
        Others {
            own: vec!["Claude Agent", "Codex"],
            for_subagents,
        },
    ))
}

/// Has the agent of the chat `key` run a subagent titled `Look`, in the
/// project named `project`, talking to `agent` and running with `model`.
fn runs(
    daemon: &mut Daemon,
    key: u64,
    project: Option<&str>,
    agent: Option<&str>,
    model: Option<&str>,
) -> Result<OpenedChat, String> {
    let (answer, mut opened) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "look".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: agent.map(Into::into),
            model: model.map(Into::into),
            goal: None,
            sketch: None,
            within: Box::new(Within::Here {
                project: project.map(str::to_owned),
                directory: None,
                worktree: None,
            }),
            brief: Box::default(),
            answer,
        },
    );
    opened.try_recv().unwrap()
}

/// A daemon whose agents `agents` are, with a chat of the human's, at
/// work, and what it keeps.
async fn with_a_chat(
    home: &TempDir,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>, Rc<Store>, u64) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let store = Rc::new(Store::in_memory().unwrap());
    let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
    daemon.act(ToDaemon::NewChat { folder: None });
    pump(&mut daemon, &mut heard).await;
    let key = daemon.chats[0].key;
    submit(&mut daemon, key);
    pump(&mut daemon, &mut heard).await;
    (daemon, heard, store, key)
}

/// The id of the agent the chat numbered `number` is kept with.
fn kept_agent(store: &Store, number: i64) -> Option<String> {
    let chat = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|chat| chat.id.number() == number)
        .unwrap();
    store.agent(chat.id).unwrap()
}

#[test]
fn a_subagent_s_chat_talks_to_the_agent_its_opener_names_with_the_model_it_names() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = agents(None);
        let (mut daemon, mut heard, store, key) = with_a_chat(&home, &agents).await;

        // By its name, whatever the case.
        let opened = runs(&mut daemon, key, None, Some("claude agent"), Some("opus")).unwrap();
        pump(&mut daemon, &mut heard).await;

        assert_eq!(opened.agent.as_deref(), Some("Claude Agent"));
        assert_eq!(
            kept_agent(&store, opened.number).as_deref(),
            Some("Claude Agent")
        );
        let child = keyed(&daemon, opened.number);
        assert_eq!(daemon.chat(child).unwrap().agent_id(), "Claude Agent");
        let mut played = agents.0.borrow_mut();
        let [parent, worker] = &mut played[..] else {
            panic!("{} agents started", played.len());
        };
        assert_eq!(
            (parent.agent.as_str(), worker.agent.as_str()),
            ("played", "Claude Agent"),
            "the opener goes on with its own"
        );
        // The model is asked of the agent named, as its session offers it.
        let models: Vec<String> = std::iter::from_fn(|| worker.commands.try_recv().ok())
            .filter_map(|command| match command {
                crate::agent::Command::Model(model) => Some(model),
                _ => None,
            })
            .collect();
        assert_eq!(models, ["opus"]);
    });
}

#[test]
fn a_subagent_s_chat_talks_to_its_opener_s_agent_when_none_is_named() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = agents(None);
        let (mut daemon, mut heard, store, key) = with_a_chat(&home, &agents).await;

        let opened = runs(&mut daemon, key, None, None, None).unwrap();
        pump(&mut daemon, &mut heard).await;

        assert_eq!(opened.agent, None);
        assert_eq!(kept_agent(&store, opened.number), None);
        assert_eq!(agents.0.borrow()[1].agent, "played");
    });
}

#[test]
fn an_agent_cox_does_not_know_opens_no_chat_and_says_which_it_knows() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = agents(None);
        let (mut daemon, _heard, store, key) = with_a_chat(&home, &agents).await;

        let why = runs(&mut daemon, key, None, Some("Gemini"), None).unwrap_err();

        assert_eq!(
            why,
            "Cox knows no agent `Gemini`: it knows `played`, `Claude Agent`, `Codex`. Give one \
             of those as `agent`, or leave it out. Nothing was opened."
        );
        assert_eq!(daemon.chats.len(), 1);
        assert_eq!(store.chats().unwrap().len(), 1);
    });
}

#[test]
fn the_standing_thread_s_subagents_talk_to_the_agent_the_settings_name_for_them() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = agents(Some("claude agent"));
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        // Its agent names none.
        let set = runs(&mut daemon, thread, Some("shop"), None, None).unwrap();
        // The one it names is talked to, whatever the settings name.
        let named = runs(&mut daemon, thread, Some("shop"), Some("Codex"), None).unwrap();
        pump(&mut daemon, &mut heard).await;

        assert_eq!(set.agent.as_deref(), Some("Claude Agent"));
        assert_eq!(named.agent.as_deref(), Some("Codex"));
        let started: Vec<String> = agents
            .0
            .borrow()
            .iter()
            .map(|played| played.agent.clone())
            .collect();
        assert_eq!(started, ["played", "Claude Agent", "Codex"]);
        assert_eq!(
            kept_agent(&store, set.number).as_deref(),
            Some("Claude Agent")
        );
    });
}

#[test]
fn settings_that_name_an_agent_cox_does_not_know_leave_the_opener_s() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = agents(Some("Gemini"));
        let (mut daemon, mut heard, store, key) = with_a_chat(&home, &agents).await;

        let opened = runs(&mut daemon, key, None, None, None).unwrap();
        pump(&mut daemon, &mut heard).await;

        assert_eq!(opened.agent, None);
        assert_eq!(kept_agent(&store, opened.number), None);
        assert_eq!(agents.0.borrow()[1].agent, "played");
    });
}

#[test]
fn a_subagent_on_another_machine_is_to_talk_to_the_agent_named_by_its_id() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = agents(Some("Codex"));
        let (mut daemon, _heard, key) = shop_with_app(&home, &agents).await;
        crate::settings::keep(
            "machines",
            Some(serde_json::json!([{ "name": "sub", "ssh": "sub" }])),
        )
        .unwrap();
        let (said, _) = unbounded_channel();
        let me = cox_core::peer::Peer {
            install: "home-1".to_owned().try_into().unwrap(),
            speaks: cox_core::peer::SPEAKS,
            build: "a test".to_owned(),
        };
        daemon.machines = Some(Rc::new(crate::machines::Machines::new(
            Rc::clone(&daemon.store),
            me,
            Vec::new(),
            crate::machines::Dial::ssh(),
            said,
        )));
        let asked = |agent: Option<&str>| mirrors::OpenAway {
            text: "fix it".to_owned(),
            title: Some("Fix".to_owned()),
            setup: Setup::default(),
            agent: agent.map(str::to_owned),
            model: None,
            goal: None,
            machine: "sub".to_owned(),
            worktree: worktrees::Asked {
                directory: "app".to_owned(),
                branch: Some("fix".to_owned()),
                from: None,
            },
        };
        let agent_of = |daemon: &Daemon, agent: Option<&str>| {
            daemon
                .ready_away(key, asked(agent))
                .map(|(opening, _)| opening.spec.agent.clone())
                .map_err(|why| why.clone())
        };

        assert_eq!(
            agent_of(&daemon, Some("claude agent")),
            Ok(Some("Claude Agent".to_owned()))
        );
        assert_eq!(
            agent_of(&daemon, None),
            Ok(Some("Codex".to_owned())),
            "the one the settings name"
        );
        let why = agent_of(&daemon, Some("Gemini")).unwrap_err();
        assert!(why.starts_with("Cox knows no agent `Gemini`"), "{why}");
    });
}
