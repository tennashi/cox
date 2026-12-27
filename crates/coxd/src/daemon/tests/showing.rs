//! A subagent that has something for the human to look at, a page it
//! showed them on the stage or serves to their phone, stays open once
//! its report is heard, until the human or the agent that opened it
//! marks it done; one that has nothing is marked done as before.

use super::phone::mocks::{Mocks, Served};
use super::*;
use crate::agent::mcp::PageSaid;
use crate::hosting::Hosting;

const MOCK: &str = "http://localhost:5173/mock";

/// A chat whose agent ran the subagent "Mock", with a window, and what
/// the window is told.
async fn with_window() -> (Opener, UnboundedReceiver<FromDaemon>) {
    let mut opener = Opener::new(&["Mock"]).await;
    let (window, told) = unbounded_channel();
    opener.daemon.window = Some(window);
    opener.prompts();
    (opener, told)
}

/// Has the agent of the chat `key` show the human the page [`MOCK`], and
/// answers how it went.
fn show_page(daemon: &mut Daemon, key: u64) -> Result<String, String> {
    show(daemon, key, PageSaid::Address(MOCK.to_owned()))
}

/// Has the agent of the chat `key` show the human `page`, and answers
/// the address shown, or why none is.
fn show(daemon: &mut Daemon, key: u64, page: PageSaid) -> Result<String, String> {
    let (answer, mut shown) = oneshot::channel();
    daemon.asked(key, ChatRequest::ShowPage { page, answer });
    shown.try_recv().unwrap()
}

/// Whether the store keeps that the chat `key` shows the human a page.
fn kept_shows(daemon: &Daemon, key: u64) -> bool {
    let kept = daemon.slot(key).unwrap().kept.unwrap();
    kept_chat(&daemon.store, kept).shows
}

/// Has `opener`'s daemon serve the phone, and answers what it serves.
fn serves_phone(opener: &mut Opener) -> Rc<Served> {
    let served = Rc::new(Served::default());
    opener.daemon.phone = Phone::Still(Some(phone::Serving::of_mocks(Mocks {
        port: 7423,
        served: Rc::clone(&served),
    })));
    served
}

/// A page in a folder `mock` of `home`.
fn a_page(home: &Path) -> PathBuf {
    let folder = home.join("mock");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), "<p>mock</p>").unwrap();
    folder.join("index.html")
}

#[test]
fn a_subagent_that_showed_the_human_a_page_stays_open_until_the_human_marks_it_done() {
    on_daemon(async {
        let (mut opener, mut told) = with_window().await;
        let mock = opener.subagents[0];

        assert_eq!(show_page(&mut opener.daemon, mock), Ok(MOCK.to_owned()));
        opener.ends(0, "The mock is on the stage.");
        opener.pump().await;
        opener.daemon.rest_heard(Instant::now() + QUIET);

        let asks: Vec<StageAsk> = std::iter::from_fn(|| told.try_recv().ok())
            .filter_map(|told| match told {
                FromDaemon::Stage { key, ask } if key == mock => Some(ask),
                _ => None,
            })
            .collect();
        assert_eq!(
            asks,
            [StageAsk::ShowPage {
                url: MOCK.to_owned()
            }]
        );
        let report = &opener.prompts()[0];
        assert!(
            report.contains("The mock is on the stage.")
                && report.contains(
                    "Its chat stays open, with the page it showed the human on the stage, for \
                     the human to look at"
                )
                && report.contains(&format!("resolve_chat, giving {}", opener.number(mock))),
            "{report}"
        );
        assert_eq!(resolved(&opener.daemon, mock), None, "its report was heard");
        assert!(kept_shows(&opener.daemon, mock));

        opener.daemon.act(ToDaemon::Resolve {
            key: mock,
            resolved: true,
        });

        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Human));
        assert!(!kept_shows(&opener.daemon, mock), "its tab closed with it");
    });
}

#[test]
fn a_subagent_that_showed_the_human_a_page_is_done_once_its_opener_marks_it_so() {
    on_daemon(async {
        let (mut opener, _told) = with_window().await;
        let mock = opener.subagents[0];
        show_page(&mut opener.daemon, mock).unwrap();
        opener.ends(0, "The mock is on the stage.");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, mock), None);

        let number = opener.number(mock);
        let marked = opener.daemon.resolve_chat(opener.key, number);

        assert!(marked.is_ok(), "{marked:?}");
        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Agent));
        assert!(!kept_shows(&opener.daemon, mock));

        // Sent a line after, it shows nothing any more: its tab closed.
        turn_ends(&opener.agents, 0, None);
        opener.pump().await;
        assert!(
            opener
                .daemon
                .go_on(mock, "Now build it.", Reopens::Continued)
        );
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, mock), None, "at work again");
        turn_ends(&opener.agents, 2, Some("Built."));
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_subagent_that_shows_the_human_files_and_changes_alone_is_done_as_its_report_is_heard() {
    on_daemon(async {
        let (mut opener, _told) = with_window().await;
        let mock = opener.subagents[0];
        opener.daemon.ask_stage(
            mock,
            ToolRequest::ShowChanges {
                folder: PathBuf::from("/"),
            },
        );
        opener.daemon.ask_stage(
            mock,
            ToolRequest::ShowMarkdown {
                path: PathBuf::from("/plan.md"),
                text: "# Plan\n".to_owned(),
            },
        );

        opener.ends(0, "Done.");
        opener.pump().await;

        let report = &opener.prompts()[0];
        assert!(!report.contains("stays open"), "{report}");
        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_page_is_shown_nowhere_with_no_window_and_holds_no_chat_open() {
    on_daemon(async {
        let mut opener = Opener::new(&["Mock"]).await;
        opener.daemon.window = None;
        let mock = opener.subagents[0];

        let shown = show_page(&mut opener.daemon, mock);

        assert_eq!(shown, Err(NO_STAGE.to_owned()));
        opener.ends(0, "No stage.");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_file_is_shown_where_cox_hosts_it_and_nowhere_else() {
    on_daemon(async {
        let (mut opener, mut told) = with_window().await;
        let mock = opener.subagents[0];
        let pages = opener.home.join("pages");
        let page = a_page(&pages);
        let outside = a_page(&opener.home.join("work"));
        opener.daemon.hosting = Hosting::start(0, {
            let pages = pages.clone();
            move || pages.clone()
        });
        let port = opener.daemon.hosting.listening().await;
        let file = |path: &Path, after: &str| PageSaid::File {
            path: path.to_owned(),
            after: after.to_owned(),
        };

        let hosted = format!("http://127.0.0.1:{port}/mock/index.html");
        let shown = show(&mut opener.daemon, mock, file(&page, "?item=2"));
        assert_eq!(shown, Ok(format!("{hosted}?item=2")));
        let folder = show(&mut opener.daemon, mock, file(&pages.join("mock"), ""));
        assert_eq!(folder, Ok(hosted.clone()));
        let asks: Vec<StageAsk> = std::iter::from_fn(|| told.try_recv().ok())
            .filter_map(|told| match told {
                FromDaemon::Stage { key, ask } if key == mock => Some(ask),
                _ => None,
            })
            .collect();
        assert_eq!(
            asks,
            [
                StageAsk::ShowPage {
                    url: format!("{hosted}?item=2")
                },
                StageAsk::ShowPage { url: hosted }
            ]
        );

        let refused = show(&mut opener.daemon, mock, file(&outside, "")).unwrap_err();
        assert!(
            refused.contains(&pages.display().to_string()) && refused.contains("Copy it there"),
            "{refused}"
        );
        assert!(told.try_recv().is_err(), "the stage is asked for nothing");
    });
}

#[test]
fn a_subagent_stays_open_while_it_serves_the_phone_a_page() {
    on_daemon(async {
        let (mut opener, _told) = with_window().await;
        let served = serves_phone(&mut opener);
        let mock = opener.subagents[0];
        let page = a_page(&opener.home);
        opener.daemon.serve_page(mock, &page, None).unwrap();

        opener.ends(0, "The mock is served.");
        opener.pump().await;
        opener.daemon.rest_heard(Instant::now() + QUIET);

        let report = &opener.prompts()[0];
        assert!(
            report.contains("Its chat stays open, with what it serves to the human's phone"),
            "{report}"
        );
        assert_eq!(resolved(&opener.daemon, mock), None);
        assert_eq!(served.of(mock).len(), 1);

        // Once it serves nothing, it is done as any other.
        let (answer, _stopped) = oneshot::channel();
        opener.daemon.asked(
            mock,
            ChatRequest::StopServing {
                named: None,
                at: None,
                answer,
            },
        );
        opener.daemon.rest_heard(Instant::now() + QUIET);

        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_subagent_that_serves_the_phone_a_page_serves_no_more_once_the_human_marks_it_done() {
    on_daemon(async {
        let (mut opener, _told) = with_window().await;
        let served = serves_phone(&mut opener);
        let mock = opener.subagents[0];
        let page = a_page(&opener.home);
        opener.daemon.serve_page(mock, &page, None).unwrap();
        opener.ends(0, "The mock is served.");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, mock), None);

        opener.daemon.act(ToDaemon::Resolve {
            key: mock,
            resolved: true,
        });

        assert_eq!(resolved(&opener.daemon, mock), Some(ResolvedBy::Human));
        assert_eq!(served.of(mock), []);
    });
}

#[test]
fn a_subagent_stays_open_while_one_it_opened_shows_the_human_a_page() {
    on_daemon(async {
        let (mut opener, _told) = with_window().await;
        let lead = opener.subagents[0];
        let (answer, mut made) = oneshot::channel();
        opener.daemon.asked(
            lead,
            ChatRequest::OpenChat {
                text: "mock it".to_owned(),
                title: Some("Page".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                within: Box::default(),
                brief: Box::default(),
                answer,
            },
        );
        let page = keyed(&opener.daemon, made.try_recv().unwrap().unwrap().number);
        opener.pump().await;
        show_page(&mut opener.daemon, page).unwrap();

        // The one below ends, which its opener hears as its own turn ends.
        turn_ends(&opener.agents, 2, Some("The mock is on the stage."));
        opener.pump().await;
        opener.ends(0, "It makes the mock.");
        opener.pump().await;
        opener.ends(0, "The mock waits for the human.");
        opener.pump().await;
        opener.daemon.rest_heard(Instant::now() + QUIET);

        assert_eq!(resolved(&opener.daemon, page), None);
        assert_eq!(
            resolved(&opener.daemon, lead),
            None,
            "done, it would take the one below with it"
        );
        let report = opener.prompts().pop().unwrap();
        assert!(
            report.contains("with what a subagent it opened has for the human"),
            "{report}"
        );

        opener.daemon.act(ToDaemon::Resolve {
            key: lead,
            resolved: true,
        });

        assert_eq!(resolved(&opener.daemon, lead), Some(ResolvedBy::Human));
        assert_eq!(resolved(&opener.daemon, page), Some(ResolvedBy::Human));
    });
}

#[test]
fn a_chat_that_showed_the_human_a_page_stays_open_past_a_coxd_that_starts_again() {
    let home = TempDir::new();
    storage::keep_on_this_thread(Some(home.join("data")));
    let store = Rc::new(Store::in_memory().unwrap());
    let project = store.project(&home.join("project"), "Project").unwrap();
    let opener = store.add_chat(Some(project), "Opener").unwrap();
    let [shows, plain] = ["Shows", "Plain"].map(|name| {
        let chat = store
            .add_chat_under(opener, Some(project), name, None, None)
            .unwrap();
        store.keep_report(chat, Some("heard")).unwrap();
        chat
    });
    store.keep_shows_page(shows).unwrap();

    let (mut daemon, _told) = daemon_of(&store, &home);
    daemon.rest_heard(Instant::now() + QUIET);

    assert_eq!(resolved(&daemon, kept_as(&daemon, shows)), None);
    assert_eq!(
        resolved(&daemon, kept_as(&daemon, plain)),
        Some(ResolvedBy::Agent)
    );
}
