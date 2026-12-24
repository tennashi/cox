//! coxd over its socket: a window reaches it, one at a time, hears what
//! it says, and hears that it is gone once it stops.

use coxd::testing::scratch;
use coxd::testing::waits;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cox_core::entry::Attachment;
use cox_core::store::Store;
use cox_core::tabs::{KeptTab, KeptTabs};
use coxd::agent::Start;
use coxd::agent::setup::Seat;
use coxd::agents::Agents;
use coxd::chat::judge::Starts;
use coxd::daemon::client::{self, Connected};
use coxd::daemon::process::Chats;
use coxd::daemon::wire::{Asks, FromDaemon, Hello, ToDaemon, VERSION};
use coxd::daemon::{Spawned, Spawns};
use coxd::settings::Subagents;

/// Spawns no agent: the tests start no chat's agent, and judge no goal,
/// though a chat read from what is kept is given what would judge it.
struct NoAgents;

impl Spawns for NoAgents {
    fn agents(&self) -> Agents {
        Agents::new(vec!["fake".to_owned()], Vec::new(), Vec::new())
    }

    fn subagents(&self) -> Subagents {
        Subagents::Agent
    }

    fn chat(
        &self,
        _: PathBuf,
        _: Start,
        _: &str,
        _: Option<u16>,
        _: Seat,
        _: Subagents,
        _: bool,
    ) -> Spawned {
        unreachable!("no chat opens")
    }

    fn starts(&self, _: &str) -> Starts {
        Rc::new(|_, _| unreachable!("no goal is judged"))
    }
}

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    scratch::made(&format!("coxd-{name}"))
}

/// Runs coxd on `socket`, on a thread of its own, until it stops.
fn run(socket: &Path, home: &Path) -> std::thread::JoinHandle<anyhow::Result<()>> {
    run_keeping(socket, home, None)
}

/// Runs coxd like [`run`], keeping the chats in the store at `kept`, or
/// in memory.
fn run_keeping(
    socket: &Path,
    home: &Path,
    kept: Option<&Path>,
) -> std::thread::JoinHandle<anyhow::Result<()>> {
    let (socket, home) = (socket.to_owned(), home.to_owned());
    let kept = kept.map(Path::to_owned);
    std::thread::spawn(move || {
        coxd::daemon::process::run(
            &socket,
            home,
            move || {
                Ok(Chats::kept(match &kept {
                    Some(path) => Store::open(path).unwrap(),
                    None => Store::in_memory().unwrap(),
                }))
            },
            || Rc::new(NoAgents),
            &coxd::telemetry::Telemetry::off(),
            || {},
        )
    })
}

/// A window that does not wait, for coxd is of its build.
struct OfThisBuild;

impl client::Waiting for OfThisBuild {
    fn waits(&mut self, _chats: Option<&[coxd::daemon::wire::AtWork]>) {
        panic!("coxd is of the window's build");
    }

    fn chosen(&mut self, _within: std::time::Duration) -> Option<client::Choice> {
        None
    }

    fn stopping(&mut self) {
        panic!("coxd is of the window's build");
    }
}

/// Reaches coxd on `socket`, which runs already, as a window given
/// `home`, marking `gone` once coxd goes.
fn reach(socket: &Path, home: &Path, gone: &Arc<AtomicBool>) -> anyhow::Result<Connected> {
    let gone = Arc::clone(gone);
    let hello = Hello::new(Some(home.to_owned()), Vec::new(), Asks::Join);
    client::connect(
        socket,
        &hello,
        &|| Err(std::io::Error::other("coxd runs already")),
        &mut OfThisBuild,
        move || gone.store(true, Ordering::SeqCst),
    )
}

/// What coxd says until it answers the sync `id`.
fn until_settled(connected: &mut Connected, id: u64) -> Vec<FromDaemon> {
    let _ = connected.link.to.send(ToDaemon::Sync { id });
    let mut heard = Vec::new();
    loop {
        let message = connected.from_daemon.blocking_recv().expect("coxd answers");
        if message == (FromDaemon::Settled { id }) {
            return heard;
        }
        heard.push(message);
    }
}

#[test]
fn a_window_reaches_coxd_one_at_a_time_and_hears_when_it_stops() {
    let folder = folder("one");
    let socket = folder.join("run").join("coxd.sock");
    let home = folder.join("home");
    let coxd = run(&socket, &home);
    waits::until("coxd listens", || socket.exists());

    let gone = Arc::new(AtomicBool::new(false));
    let mut first = reach(&socket, &home, &gone).expect("the first window is welcome");
    let heard = until_settled(&mut first, 1);
    let Some(FromDaemon::Listing(listing)) = heard.first() else {
        panic!("coxd lists the chats first: {heard:?}");
    };
    assert_eq!(listing.projects[0].folder, home);
    assert_eq!(listing.chats, Vec::new());

    // Another window is not, while the first is there.
    let other = Arc::new(AtomicBool::new(false));
    let refused = reach(&socket, &home, &other)
        .err()
        .expect("another window is refused");
    assert!(
        refused.to_string().contains("another Cox window"),
        "{refused}"
    );

    // Once the first goes, coxd lets it go, and the next is welcome, and
    // is told of the chats again.
    drop(first);
    waits::until("the first window hears it was let go", || {
        gone.load(Ordering::SeqCst)
    });
    let mut next = None;
    waits::until("coxd lets the first window go", || {
        next = reach(&socket, &home, &other).ok();
        next.is_some()
    });
    let mut next = next.unwrap();
    assert!(matches!(
        until_settled(&mut next, 2).first(),
        Some(FromDaemon::Listing(_))
    ));

    // coxd stops once its socket is taken away, and the window hears so.
    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().expect("coxd stops as it should");
    waits::until("the window hears coxd is gone", || {
        other.load(Ordering::SeqCst)
    });

    // Only this coxd stopped, not the process: a program run from now
    // on, as for a coxd that runs beside it in a test, runs to its end.
    let ran = coxd::process::run_with_deadline(
        std::process::Command::new("sh").args(["-c", "sleep 0.2; echo ran"]),
        None,
        std::time::Duration::from_secs(30),
        |_| {},
    )
    .unwrap();
    assert!(ran.success(), "{ran:?}");
    assert_eq!(ran.stdout, b"ran\n");
}

#[test]
fn a_coxd_that_is_not_to_run_tells_the_window_why_and_stops() {
    let folder = folder("refused");
    let socket = folder.join("run").join("coxd.sock");
    let home = folder.join("home");
    let coxd = {
        let (socket, home) = (socket.clone(), home.clone());
        std::thread::spawn(move || {
            coxd::daemon::process::run(
                &socket,
                home,
                || Err(anyhow::anyhow!("the chats were kept by a newer Cox")),
                || Rc::new(NoAgents),
                &coxd::telemetry::Telemetry::off(),
                || {},
            )
        })
    };
    waits::until("coxd listens", || socket.exists());

    let gone = Arc::new(AtomicBool::new(false));
    let refused = reach(&socket, &home, &gone)
        .err()
        .expect("the window is not taken");

    let why = refused
        .downcast_ref::<client::Refused>()
        .expect("coxd said why it does not run");
    assert_eq!(why.0, "the chats were kept by a newer Cox");
    let ended = coxd.join().unwrap().expect_err("coxd did not run");
    assert_eq!(ended.to_string(), "the chats were kept by a newer Cox");
    assert!(!socket.exists(), "its socket is gone, for the next coxd");
}

#[test]
fn coxd_tells_the_window_why_nothing_of_the_chats_is_kept() {
    let folder = folder("unkept");
    let socket = folder.join("run").join("coxd.sock");
    let home = folder.join("home");
    let coxd = {
        let (socket, home) = (socket.clone(), home.clone());
        std::thread::spawn(move || {
            coxd::daemon::process::run(
                &socket,
                home,
                || {
                    Ok(Chats::unkept(
                        Store::in_memory().unwrap(),
                        "cannot open chats.sqlite".to_owned(),
                    ))
                },
                || Rc::new(NoAgents),
                &coxd::telemetry::Telemetry::off(),
                || {},
            )
        })
    };
    waits::until("coxd listens", || socket.exists());

    let gone = Arc::new(AtomicBool::new(false));
    let mut window = reach(&socket, &home, &gone).expect("the window is welcome");
    let heard = until_settled(&mut window, 1);

    let Some(FromDaemon::Listing(listing)) = heard.first() else {
        panic!("coxd lists the chats first: {heard:?}");
    };
    assert_eq!(listing.unkept.as_deref(), Some("cannot open chats.sqlite"));
    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().expect("coxd stops as it should");
}

fn page(url: &str) -> KeptTab {
    KeptTab::Page {
        url: url.to_owned(),
        title: String::new(),
    }
}

#[test]
fn the_chats_of_a_folder_share_its_stage() {
    let folder = folder("stage");
    let socket = folder.join("run").join("coxd.sock");
    let home = folder.join("home");
    let project = folder.join("project");
    let path = folder.join("chats.sqlite");
    // Two chats of a folder, whose stage has a tab of each.
    let store = Store::open(&path).unwrap();
    let kept_project = store.project(&project, "project").unwrap();
    let first = store.add_chat(Some(kept_project), "Chat 1").unwrap();
    let second = store.add_chat(Some(kept_project), "Chat 2").unwrap();
    store
        .keep_stage(
            &project,
            &KeptTabs {
                tabs: vec![
                    KeptTab::Files {
                        open: Vec::new(),
                        checkouts: Vec::new(),
                        branches: Vec::new(),
                        shown: None,
                    },
                    page("https://b/"),
                    page("https://a/"),
                ],
                shown: 0,
                owners: vec![Some(second), Some(second), Some(first)],
                ids: Vec::new(),
                given: None,
            },
        )
        .unwrap();
    let coxd = run_keeping(&socket, &home, Some(&path));
    waits::until("coxd listens", || socket.exists());
    let gone = Arc::new(AtomicBool::new(false));
    let mut window = reach(&socket, &home, &gone).expect("the window is welcome");
    let heard = until_settled(&mut window, 1);
    let Some(FromDaemon::Listing(listing)) = heard.first() else {
        panic!("coxd lists the chats first: {heard:?}");
    };
    let keys: Vec<u64> = listing.chats.iter().map(|chat| chat.key).collect();
    let [one, two] = keys[..] else {
        panic!("the two chats are listed: {listing:?}");
    };

    // The stage of the project's folder is as it was kept, each tab of
    // the chat it is of.
    let _ = window.link.to.send(ToDaemon::Watch { key: two });
    let told = until_settled(&mut window, 2)
        .into_iter()
        .find_map(|message| match message {
            FromDaemon::Tabs { key, tabs } if key == two => Some(tabs),
            _ => None,
        })
        .expect("coxd tells the stage's tabs");
    let shared = KeptTabs {
        tabs: vec![
            KeptTab::Files {
                open: Vec::new(),
                checkouts: Vec::new(),
                branches: Vec::new(),
                shown: None,
            },
            page("https://b/"),
            page("https://a/"),
        ],
        shown: 0,
        owners: vec![Some(two), Some(two), Some(one)],
        ids: Vec::new(),
        given: None,
    };
    assert_eq!(told, Some(shared.clone()));

    // The window keeps the stage as it changes, by its folder, and the
    // other chat of the folder gets it as it was kept.
    let changed = KeptTabs { shown: 2, ..shared };
    let _ = window.link.to.send(ToDaemon::Tabs {
        folder: project.clone(),
        tabs: changed.clone(),
    });
    let _ = window.link.to.send(ToDaemon::Watch { key: one });
    let told = until_settled(&mut window, 3)
        .into_iter()
        .find_map(|message| match message {
            FromDaemon::Tabs { key, tabs } if key == one => Some(tabs),
            _ => None,
        })
        .expect("coxd tells the stage's tabs");
    assert_eq!(told, Some(changed));
    let kept = store.stage(&project).unwrap().expect("the stage is kept");
    assert_eq!(kept.owners, vec![Some(second), Some(second), Some(first)]);

    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().unwrap();
}

#[test]
fn a_second_coxd_does_not_take_the_socket_of_one_that_runs() {
    let folder = folder("two");
    let socket = folder.join("coxd.sock");
    let coxd = run(&socket, &folder);
    waits::until("coxd listens", || socket.exists());
    waits::until("coxd answers", || {
        std::os::unix::net::UnixStream::connect(&socket).is_ok()
    });

    let second = run(&socket, &folder).join().unwrap();
    assert!(second.is_err(), "the second coxd stops at once");

    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().unwrap();
}

#[test]
fn what_the_window_and_coxd_say_reads_back_as_it_was() {
    let hello = Hello::new(
        Some(PathBuf::from("/tmp/home")),
        vec!["node".to_owned(), "agent.mjs".to_owned()],
        Asks::Join,
    );
    let line = serde_json::to_string(&hello).unwrap();
    assert!(!line.contains('\n'));
    assert_eq!(serde_json::from_str::<Hello>(&line).unwrap(), hello);
    for message in [
        FromDaemon::Joined(VERSION),
        FromDaemon::Welcome,
        FromDaemon::Taken,
        FromDaemon::Outdated,
        FromDaemon::Busy,
        FromDaemon::Settled { id: 3 },
        FromDaemon::Map {
            id: 4,
            told: r#"{"state":"ready"}"#.to_owned(),
        },
    ] {
        let line = serde_json::to_string(&message).unwrap();
        assert_eq!(serde_json::from_str::<FromDaemon>(&line).unwrap(), message);
    }
    let told = ToDaemon::Submit {
        key: 1,
        text: "two\nlines".to_owned(),
        attached: vec![Attachment {
            label: "main.rs:2-3".to_owned(),
            uri: "file:///work/src/main.rs#L2-3".to_owned(),
            text: "a\nb".to_owned(),
            picture: None,
        }],
        step: None,
    };
    let line = serde_json::to_string(&told).unwrap();
    assert!(!line.contains('\n'), "a message is one line");
    assert_eq!(serde_json::from_str::<ToDaemon>(&line).unwrap(), told);
    let asked = ToDaemon::Map {
        id: 4,
        folder: PathBuf::from("/work"),
        name: Some("use".to_owned()),
        again: true,
        part: coxd::map::Part::Type("cox/Chat".to_owned()),
    };
    let line = serde_json::to_string(&asked).unwrap();
    assert_eq!(serde_json::from_str::<ToDaemon>(&line).unwrap(), asked);
}

#[test]
fn a_window_is_told_the_map_it_asks_for() {
    let folder = folder("map");
    let socket = folder.join("run").join("coxd.sock");
    let home = folder.join("home");
    let project = folder.join("project");
    std::fs::create_dir_all(project.join("maps")).unwrap();
    std::fs::write(
        project.join("maps/shop.json"),
        r#"{ "says": "The shop", "nodes": { "shop": { "name": "Shop" } }, "top": { "center": "shop" } }"#,
    )
    .unwrap();
    let coxd = {
        let (socket, home) = (socket.clone(), home.clone());
        std::thread::spawn(move || {
            // Its indexes kept apart from the human's.
            scratch::data();
            coxd::daemon::process::run(
                &socket,
                home,
                || Ok(Chats::kept(Store::in_memory().unwrap())),
                || Rc::new(NoAgents),
                &coxd::telemetry::Telemetry::off(),
                || {},
            )
        })
    };
    waits::until("coxd listens", || socket.exists());
    let gone = Arc::new(AtomicBool::new(false));
    let mut window = reach(&socket, &home, &gone).expect("the window is welcome");
    let _ = window.link.to.send(ToDaemon::Map {
        id: 7,
        folder: project,
        name: None,
        again: false,
        part: coxd::map::Part::default(),
    });
    let told = loop {
        if let FromDaemon::Map { id: 7, told } =
            window.from_daemon.blocking_recv().expect("coxd answers")
        {
            break told;
        }
    };
    let told: serde_json::Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["name"], "shop");
    assert_eq!(told["maps"][0]["says"], "The shop");
    // The folder is no repository, so nothing of its code is indexed.
    assert_eq!(told["state"], "incomplete");
    assert_eq!(told["indexes"][0]["state"], "uncommitted");
    assert_eq!(told["map"]["top"]["center"], "shop");

    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().unwrap();
}
