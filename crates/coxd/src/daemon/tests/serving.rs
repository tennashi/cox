//! The tabs the human has passed on to the phone, through the daemon.

use super::phone::chosen::Unchosen;
use super::*;

/// A daemon of a project with two chats, by their keys, whose phone's
/// page has a relay, with the project's folder, where its stage is, and
/// how often the phones were told a stage changed since last asked.
fn relaying(home: &Path) -> (Daemon, PathBuf, [u64; 2], impl FnMut() -> usize) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let store = Rc::new(Store::in_memory().unwrap());
    let folder = home.join("project");
    let project = store.project(&folder, "Project").unwrap();
    let chats = ["One", "Two"].map(|name| store.add_chat(Some(project), name).unwrap());
    let (mut daemon, _told) = daemon_of(&store, home);
    daemon.phone = Phone::Still(Some(phone::Serving::relaying()));
    let (phone, mut heard) = unbounded_channel();
    daemon.hear(Internal::View { id: 1, phone });
    let staged = move || {
        std::iter::from_fn(|| heard.try_recv().ok())
            .filter(|told| matches!(told, FromDaemon::Staged {}))
            .count()
    };
    let keys = chats.map(|chat| kept_as(&daemon, chat));
    (daemon, folder, keys, staged)
}

/// Has the window tell the daemon that the stage of `folder` has a page
/// at each of `pages`, named 1 and up, each of the chat beside it.
fn stage(daemon: &mut Daemon, folder: &Path, pages: &[(&str, Option<u64>)]) {
    let ids: Vec<u64> = (1..).take(pages.len()).collect();
    daemon.act(ToDaemon::Tabs {
        folder: folder.to_owned(),
        tabs: KeptTabs {
            tabs: (pages.iter())
                .map(|(url, _)| KeptTab::Page {
                    url: (*url).to_owned(),
                    title: String::new(),
                })
                .collect(),
            shown: 0,
            owners: pages.iter().map(|(_, owner)| *owner).collect(),
            ids: serde_json::from_value(serde_json::json!(ids)).unwrap(),
            given: None,
        },
    });
}

/// Turns the tab named `tab` of the stage `of` names on or off, as the
/// phone's page asks the daemon to.
fn serve(
    daemon: &mut Daemon,
    of: WhoseFolder,
    tab: u64,
    on: bool,
) -> Result<Option<u16>, Unchosen> {
    let (answer, mut served) = oneshot::channel();
    daemon.hear(Internal::Serve {
        of,
        tab: serde_json::from_value(serde_json::json!(tab)).unwrap(),
        on,
        answer,
    });
    served.try_recv().unwrap()
}

/// The ports the relay passes on to the phone.
fn passed(daemon: &Daemon) -> Vec<u16> {
    let choosing = daemon.choosing().expect("a relay runs");
    choosing.read().ports().into_iter().collect()
}

#[test]
fn passes_a_tab_on_to_the_phone_only_once_the_human_turns_it_on() {
    let home = TempDir::new();
    let (mut daemon, folder, [one, _], mut staged) = relaying(&home);
    let of = WhoseFolder::Chat(one);
    stage(
        &mut daemon,
        &folder,
        &[
            ("http://localhost:5173/shop", Some(one)),
            ("http://127.0.0.1:7420/mock/index.html", None),
            ("file:///work/index.html", None),
            ("https://example.com/", None),
        ],
    );
    staged();

    assert!(stage_told(&mut daemon, of).is_some());
    assert_eq!(passed(&daemon), [0u16; 0], "listing passes nothing on");

    assert_eq!(serve(&mut daemon, of, 1, true), Ok(Some(5173)));
    assert_eq!(passed(&daemon), [5173]);
    assert_eq!(staged(), 1, "the phones read the list again");
    assert_eq!(serve(&mut daemon, of, 1, true), Ok(Some(5173)), "again");
    assert_eq!(staged(), 0, "nothing changed");
    let project = daemon.projects[daemon.slot(one).unwrap().project].id;
    let by_project = WhoseFolder::Project(project.unwrap());
    assert_eq!(serve(&mut daemon, by_project, 2, true), Ok(Some(7420)));
    assert_eq!(passed(&daemon), [5173, 7420]);
    staged();

    assert_eq!(serve(&mut daemon, of, 3, true), Err(Unchosen::NotLocal));
    assert_eq!(serve(&mut daemon, of, 4, true), Err(Unchosen::NotLocal));
    assert_eq!(serve(&mut daemon, of, 9, true), Err(Unchosen::NoTab));
    let none = WhoseFolder::Chat(one + 100);
    assert_eq!(serve(&mut daemon, none, 1, true), Err(Unchosen::NoStage));
    assert_eq!(serve(&mut daemon, none, 1, false), Err(Unchosen::NoStage));
    assert_eq!(passed(&daemon), [5173, 7420]);
    assert_eq!(staged(), 0);

    assert_eq!(serve(&mut daemon, of, 1, false), Ok(None));
    assert_eq!(passed(&daemon), [7420]);
    assert_eq!(staged(), 1);
    assert_eq!(serve(&mut daemon, of, 1, false), Ok(None), "again");
    assert_eq!(serve(&mut daemon, of, 3, false), Ok(None), "never on");
    assert_eq!(serve(&mut daemon, of, 9, false), Ok(None), "no such tab");
    assert_eq!(passed(&daemon), [7420]);
    assert_eq!(staged(), 0);
}

#[test]
fn passes_a_tab_on_no_more_once_it_closes_or_leaves_its_port() {
    let home = TempDir::new();
    let (mut daemon, folder, [one, _], _staged) = relaying(&home);
    let of = WhoseFolder::Chat(one);
    let (shop, mock) = ("http://localhost:5173/shop", "http://localhost:7420/mock/");
    stage(&mut daemon, &folder, &[(shop, None), (mock, None)]);
    serve(&mut daemon, of, 1, true).unwrap();
    serve(&mut daemon, of, 2, true).unwrap();

    let cart = "http://localhost:5173/cart";
    stage(&mut daemon, &folder, &[(cart, None), (mock, None)]);
    assert_eq!(passed(&daemon), [5173, 7420], "within its port, it stays");

    let elsewhere = "http://localhost:3000/";
    stage(&mut daemon, &folder, &[(elsewhere, None), (mock, None)]);
    assert_eq!(passed(&daemon), [7420], "at another port, it is let go");
    stage(&mut daemon, &folder, &[(shop, None), (mock, None)]);
    assert_eq!(passed(&daemon), [7420], "back at its port, it stays off");

    stage(&mut daemon, &folder, &[(shop, None)]);
    assert_eq!(passed(&daemon), [0u16; 0], "closed, it is let go");
}

#[test]
fn a_chat_marked_done_has_no_tab_passed_on_to_the_phone_with_no_window_either() {
    let home = TempDir::new();
    let (mut daemon, folder, [one, two], _staged) = relaying(&home);
    stage(
        &mut daemon,
        &folder,
        &[
            ("http://localhost:5173/", Some(one)),
            ("http://localhost:3000/", Some(two)),
            ("http://localhost:8080/", Some(two)),
        ],
    );
    for tab in 1..=3 {
        serve(&mut daemon, WhoseFolder::Chat(one), tab, true).unwrap();
    }
    // No window is there to close the tabs.
    daemon.window = None;

    daemon.act(ToDaemon::Resolve {
        key: one,
        resolved: true,
    });

    assert_eq!(passed(&daemon), [3000, 8080], "the other chat's stay");
    let left = stage_told(&mut daemon, WhoseFolder::Chat(two)).unwrap();
    assert_eq!(left.tabs.tabs.len(), 2, "its tab is gone from the stage");

    daemon.act(ToDaemon::Archive {
        key: two,
        archived: true,
    });

    assert_eq!(passed(&daemon), [0u16; 0]);
}

#[test]
fn turns_nothing_on_while_no_relay_runs() {
    let home = TempDir::new();
    let (mut daemon, folder, [one, _], mut staged) = relaying(&home);
    let of = WhoseFolder::Chat(one);
    stage(&mut daemon, &folder, &[("http://localhost:5173/", None)]);
    staged();
    daemon.phone = Phone::Still(None);

    assert_eq!(serve(&mut daemon, of, 1, true), Err(Unchosen::NoRelay));
    assert_eq!(serve(&mut daemon, of, 1, false), Ok(None));
    assert_eq!(staged(), 0);
}
