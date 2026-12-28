//! What the human has open in the window, through the daemon: the
//! standing thread is told it with the human's line, as it changes,
//! which starts no turn of it, and its agent reads it with `see_screen`,
//! which asks the window only to look.

use cox_core::tabs::KeptTab;

use super::*;
use crate::agent::mcp::{Sees, Sight};
use crate::daemon::standing::screen::{NO_WINDOW, SCREEN};
use crate::daemon::wire::{Over, View};

/// A window comes to `daemon`, and what it is told from then on.
fn window_opens(daemon: &mut Daemon) -> UnboundedReceiver<FromDaemon> {
    let (window, told) = unbounded_channel();
    daemon.window = Some(window);
    told
}

/// The window shows the chat `key` of `daemon`, with its project.
fn shows(daemon: &mut Daemon, key: u64) {
    let project = daemon.slot(key).unwrap().project;
    daemon.act(ToDaemon::Shown {
        key: Some(key),
        project,
    });
}

/// The stage of `folder` has the tabs `tabs`, named from 1, and shows
/// the last of them.
fn stages(daemon: &mut Daemon, folder: &Path, tabs: Vec<KeptTab>) {
    let ids: Vec<u64> = (1..=tabs.len() as u64).collect();
    daemon.act(ToDaemon::Tabs {
        folder: folder.to_path_buf(),
        tabs: KeptTabs {
            shown: tabs.len().saturating_sub(1),
            owners: Vec::new(),
            ids: serde_json::from_value(serde_json::json!(ids)).unwrap(),
            given: None,
            tabs,
        },
    });
}

fn map() -> KeptTab {
    KeptTab::Page {
        url: "cox://map/#c4/coxd".to_owned(),
        title: "Map".to_owned(),
    }
}

fn terminal() -> KeptTab {
    KeptTab::Terminal {
        title: "make".to_owned(),
    }
}

/// The one prompt the thread's agent was sent since last asked, by a
/// line of the human's, `said`.
async fn told_with(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    thread: u64,
    said: &str,
) -> String {
    says(daemon, thread, said);
    pump(daemon, heard).await;
    let sent = thread_prompts(agents);
    let [line] = &sent[..] else {
        panic!("the line starts one turn: {sent:?}");
    };
    thread_ends(agents, "Seen.");
    pump(daemon, heard).await;
    line.clone()
}

#[test]
fn the_thread_is_told_what_the_window_shows_with_the_human_s_line_and_no_turn_starts_on_it() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        let shop_folder = home.join("shop");

        // With no window, as from the phone, and none told before:
        // nothing of a screen.
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "anything new?").await;
        assert!(
            !line.contains(SCREEN) && !line.contains(NO_WINDOW),
            "{line}"
        );

        // A window shows a chat, a tab, and the settings over them:
        // none of it starts a turn of the thread.
        let _told = window_opens(&mut daemon);
        shows(&mut daemon, shop);
        stages(&mut daemon, &shop_folder, vec![terminal(), map()]);
        daemon.act(ToDaemon::Over {
            over: Some(Over::Settings),
        });
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        gathered_and_rested(&mut daemon, "10:00");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), Vec::<String>::new());
        assert_eq!(
            daemon.chat(thread).unwrap().conversation().state(),
            State::Idle
        );

        // The human's next line tells it, as it stands then.
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "what is this?").await;
        let screen = format!(
            "{SCREEN}\n\
             - project chosen: shop, in {}\n\
             - chat shown: \"Chat\" (chat {})\n\
             - tab shown on the stage, of 2: Cox's own page \"map\" (cox://map/#c4/coxd)\n\
             - open over all of it: the settings\n\
             - the float of their conversation with you is open",
            shop_folder.display(),
            daemon.slot(shop).unwrap().kept.unwrap().number(),
        );
        assert!(line.contains(&screen), "{line}");

        // Told, it is not told again until it differs.
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "and now?").await;
        assert!(!line.contains(SCREEN), "{line}");
        daemon.act(ToDaemon::Over { over: None });
        stages(&mut daemon, &shop_folder, vec![map(), terminal()]);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), Vec::<String>::new());
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "and this?").await;
        assert!(
            line.contains("- tab shown on the stage, of 2: a terminal, titled \"make\""),
            "{line}"
        );
        assert!(!line.contains("open over all of it"), "{line}");

        // The window goes: the thread is told so once, having been told
        // a window.
        daemon.detach();
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "from my phone").await;
        assert!(line.contains(NO_WINDOW) && !line.contains(SCREEN), "{line}");
        let line = told_with(&mut daemon, &mut heard, &agents, thread, "again").await;
        assert!(!line.contains(NO_WINDOW), "{line}");
    });
}

#[test]
fn a_line_that_is_not_the_human_s_tells_nothing_of_the_window() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        let _told = window_opens(&mut daemon);
        shows(&mut daemon, shop);
        stages(&mut daemon, &home.join("shop"), vec![map()]);

        let wake = daemon.standing_projects(thread).unwrap();
        assert!(
            wake.says
                .as_deref()
                .is_none_or(|says| !says.contains(SCREEN)),
            "{:?}",
            wake.says
        );
        let talking = daemon.standing_projects_talking(thread).unwrap();
        assert!(
            talking
                .says
                .as_deref()
                .is_some_and(|says| says.contains(SCREEN)),
            "{:?}",
            talking.says
        );
        pump(&mut daemon, &mut heard).await;
    });
}

/// Has the agent of the chat `key` call `see_screen`, for `what`.
fn sees(daemon: &mut Daemon, key: u64, what: Sees) -> oneshot::Receiver<Result<Sight, String>> {
    let (answer, seen) = oneshot::channel();
    daemon.asked(key, ChatRequest::SeeScreen { what, answer });
    seen
}

/// What the window was told since last asked, but the lists of chats.
fn window_told(told: &mut UnboundedReceiver<FromDaemon>) -> Vec<FromDaemon> {
    std::iter::from_fn(|| told.try_recv().ok())
        .filter(|told| !matches!(told, FromDaemon::Listing(_) | FromDaemon::Patch { .. }))
        .collect()
}

fn picture() -> Looked {
    Looked {
        seq: 9,
        view: View::Picture {
            width: 1440,
            height: 900,
            jpeg: "anBlZw==".to_owned(),
        },
    }
}

/// A daemon with the standing thread, by its key, and a window that
/// shows the chat of the project `shop`, by its key, with what the
/// window is told from then on.
async fn thread_with_a_window_on_shop(
    home: &Path,
    agents: &Rc<PlayedAgents>,
) -> (
    Daemon,
    UnboundedReceiver<Internal>,
    UnboundedReceiver<FromDaemon>,
    u64,
    u64,
) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let (mut daemon, heard, thread, [shop, _]) = thread_beside_shop_and_notes(home, agents).await;
    let mut told = window_opens(&mut daemon);
    shows(&mut daemon, shop);
    window_told(&mut told);
    (daemon, heard, told, thread, shop)
}

#[test]
fn the_thread_s_agent_sees_what_the_window_has_of_a_tab_or_of_itself_and_the_window_only_looks() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, mut told, thread, _) =
            thread_with_a_window_on_shop(&home, &agents).await;
        let shop_folder = home.join("shop");

        // A page, as the map: the window is asked to look at the tab
        // shown, and its picture is the agent's.
        stages(&mut daemon, &shop_folder, vec![terminal(), map()]);
        let seen = sees(&mut daemon, thread, Sees::Tab);
        let asked = window_told(&mut told);
        let [
            FromDaemon::Look {
                id,
                folder,
                tab,
                after: 0,
                ..
            },
        ] = &asked[..]
        else {
            panic!("the window is asked to look, and nothing else: {asked:?}");
        };
        assert_eq!(
            (folder.as_path(), tab.to_string().as_str()),
            (&*shop_folder, "2")
        );
        daemon.act(ToDaemon::Looked {
            id: *id,
            looked: Ok(picture()),
        });
        let sight = seen.await.unwrap().unwrap();
        assert_eq!(sight.jpeg.as_deref(), Some("anBlZw=="));
        assert!(
            sight
                .text
                .starts_with("Cox's window on the Mac shows now:\n- project chosen: shop"),
            "{}",
            sight.text
        );
        assert!(
            sight
                .text
                .ends_with("What the tab shows is the picture that follows, 1440 by 900 pixels."),
            "{}",
            sight.text
        );

        // A terminal: its last lines, as text.
        stages(&mut daemon, &shop_folder, vec![map(), terminal()]);
        let seen = sees(&mut daemon, thread, Sees::Tab);
        let asked = window_told(&mut told);
        let [FromDaemon::Look { id, .. }] = &asked[..] else {
            panic!("the window is asked to look, and nothing else: {asked:?}");
        };
        daemon.act(ToDaemon::Looked {
            id: *id,
            looked: Ok(Looked {
                seq: 3,
                view: View::Text {
                    lines: vec!["$ make".to_owned(), "error: no rule".to_owned()],
                },
            }),
        });
        let sight = seen.await.unwrap().unwrap();
        assert_eq!(sight.jpeg, None);
        assert!(
            sight
                .text
                .ends_with("What the tab shows, its last lines:\n$ make\nerror: no rule"),
            "{}",
            sight.text
        );

        // The whole window: the window is asked for a picture of itself.
        let seen = sees(&mut daemon, thread, Sees::Window);
        let asked = window_told(&mut told);
        let [FromDaemon::LookAtWindow { id, .. }] = &asked[..] else {
            panic!("the window is asked for its picture, and nothing else: {asked:?}");
        };
        daemon.act(ToDaemon::Looked {
            id: *id,
            looked: Ok(picture()),
        });
        let sight = seen.await.unwrap().unwrap();
        assert_eq!(sight.jpeg.as_deref(), Some("anBlZw=="));
        assert!(
            sight.text.contains("What the whole window shows"),
            "{}",
            sight.text
        );

        // A window that has no picture of itself says so.
        let seen = sees(&mut daemon, thread, Sees::Window);
        let asked = window_told(&mut told);
        let [FromDaemon::LookAtWindow { id, .. }] = &asked[..] else {
            panic!("the window is asked for its picture: {asked:?}");
        };
        daemon.act(ToDaemon::Looked {
            id: *id,
            looked: Err(Unlooked::NotLive),
        });
        let why = seen.await.unwrap().unwrap_err();
        assert!(why.contains("record the screen"), "{why}");

        pump(&mut daemon, &mut heard).await;
    });
}

#[test]
fn the_thread_s_agent_sees_what_coxd_reads_of_a_tab_itself_and_the_window_is_asked_nothing() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, mut told, thread, shop) =
            thread_with_a_window_on_shop(&home, &agents).await;
        let shop_folder = home.join("shop");

        // A file, and a Markdown file: coxd reads them, and asks the
        // window nothing.
        let cart = shop_folder.join("cart.rs");
        std::fs::write(&cart, "fn total() {}\n").unwrap();
        let notes = shop_folder.join("notes.md");
        std::fs::write(&notes, "# Notes\n").unwrap();
        for (tab, says) in [
            (
                KeptTab::File {
                    path: cart,
                    lines: None,
                    branch: None,
                },
                "Its 1 lines:\n     1  fn total() {}",
            ),
            (
                KeptTab::Markdown { path: notes },
                "Its 1 lines:\n     1  # Notes",
            ),
        ] {
            stages(&mut daemon, &shop_folder, vec![tab]);
            let sight = sees(&mut daemon, thread, Sees::Tab).await.unwrap().unwrap();
            assert!(sight.text.ends_with(says), "{}", sight.text);
            assert_eq!(sight.jpeg, None);
            assert_eq!(window_told(&mut told), Vec::new());
        }

        // What changed: coxd reads it from Git, here of a folder that is
        // in none.
        stages(
            &mut daemon,
            &shop_folder,
            vec![KeptTab::Changes {
                folder: shop_folder.clone(),
                checkouts: Vec::new(),
                branches: Vec::new(),
            }],
        );
        let sight = sees(&mut daemon, thread, Sees::Tab).await.unwrap().unwrap();
        assert!(
            sight
                .text
                .contains("- tab shown on the stage, of 1: what changed in the files of"),
            "{}",
            sight.text
        );
        assert_eq!(window_told(&mut told), Vec::new());

        // A stage with no tab: what the window shows, and no more.
        stages(&mut daemon, &shop_folder, Vec::new());
        let sight = sees(&mut daemon, thread, Sees::Tab).await.unwrap().unwrap();
        assert!(
            sight.text.ends_with("- tab shown on the stage: none, it has no tab\n- the float of their conversation with you is open"),
            "{}",
            sight.text
        );
        assert_eq!(window_told(&mut told), Vec::new());

        // It is the thread's alone.
        let why = sees(&mut daemon, shop, Sees::Tab)
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(why, "only the standing thread sees the human's screen");
        assert_eq!(window_told(&mut told), Vec::new());

        // With no window, as when the human writes from their phone, it
        // says so, whatever is asked.
        daemon.detach();
        for what in [Sees::Tab, Sees::Window] {
            let why = sees(&mut daemon, thread, what).await.unwrap().unwrap_err();
            assert_eq!(why, NO_WINDOW);
        }
        pump(&mut daemon, &mut heard).await;
    });
}
