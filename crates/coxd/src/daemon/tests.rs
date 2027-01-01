//! The daemon's tests: what it does with what the window, the phones and
//! its chats' agents say, with agents that are played.

use crate::chats::chat::handover::Brief;
use crate::map::ael::placement::Placement;
use std::time::Duration;

use cox_core::entry::{Check, CheckState, ToolCallResult};
use cox_core::tabs::KeptTab;

use super::chat::GOES_ON_QUIET;
use super::subagents::took_away;
use super::wire::Version;
use super::*;
use crate::agent::mcp::{Gives, OpenedChat, Relayed, Stopped, Subagent, Took, Went};
use crate::chats::chat::waits::Wait;
use crate::host::telemetry::testing::{Collector, Held, Series, Spanned, labels};
use crate::testing::TempDir;

mod habits;
mod listing;
mod making;
mod screen;
mod serving;
mod showing;
mod subagent_agent;
mod talk;
mod window_let_go;

/// No agents, for a daemon whose chats stay closed.
struct NoAgents;

impl Spawns for NoAgents {
    fn agents(&self) -> Agents {
        Agents::new(Vec::new(), Vec::new(), Vec::new())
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
        unreachable!("no chat's agent starts")
    }

    fn starts(&self, _: &str) -> Starts {
        Rc::new(|_, _| unreachable!("no judge starts"))
    }
}

/// The wait of an agent that asks how a chat stands, in a test that
/// tells nothing of how long it waited.
fn no_wait() -> Wait {
    Wait::for_subagent(std::future::ready(())).0
}

#[test]
fn telemetry_lists_every_name_the_main_loop_hears_something_by() {
    let listed = crate::host::telemetry::instruments::EVENT.listed();
    let heard = [FROM_WINDOW, FROM_HOME, FROM_MACHINE];
    for name in Internal::NAMES.iter().chain(&heard) {
        assert!(
            listed.contains(name),
            "telemetry would tell {name} as other: list it in instruments::EVENT"
        );
    }
    for name in listed {
        assert!(
            Internal::NAMES.contains(name) || heard.contains(name),
            "the main loop hears nothing by {name}"
        );
    }
}

#[test]
fn the_phone_reaches_the_chat_it_named_after_coxd_starts_again() {
    let store = Rc::new(Store::in_memory().unwrap());
    let gone = store.project(Path::new("/tmp/cox-gone"), "Gone").unwrap();
    store.add_chat(Some(gone), "Before").unwrap();
    let here = store.project(Path::new("/tmp/cox-here"), "Here").unwrap();
    let named = store.add_chat(Some(here), "Named").unwrap();
    let next = store.add_chat(Some(here), "Next").unwrap();
    let home = TempDir::new();
    let start = || {
        Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(&store),
            Rc::new(NoAgents),
            unbounded_channel().0,
        )
    };
    let key_of = |daemon: &mut Daemon, kept: ChatId| {
        let (answer, key) = oneshot::channel();
        daemon.hear(Internal::Key {
            number: kept.number(),
            answer,
        });
        key.blocking_recv().unwrap()
    };

    let mut before = start();
    let held = key_of(&mut before, named).unwrap();
    drop(before);
    store.delete_project(gone).unwrap();
    let mut after = start();
    assert_eq!(
        key_of(&mut after, next),
        Some(held),
        "the key the phone held names another chat now"
    );

    let key = key_of(&mut after, named).unwrap();
    after.act(ToDaemon::Rename {
        key,
        name: "Meant for Named".to_owned(),
    });
    let kept: Vec<_> = store
        .chats()
        .unwrap()
        .into_iter()
        .map(|chat| chat.name)
        .collect();
    assert_eq!(kept, ["Meant for Named", "Next"]);
    let none = store.add_chat(Some(here), "Not listed").unwrap();
    assert_eq!(key_of(&mut after, none), None);
}

#[test]
fn the_phone_is_told_how_the_chats_stand_with_no_window() {
    let store = Rc::new(Store::in_memory().unwrap());
    let here = store.project(Path::new("/tmp/cox-here"), "Here").unwrap();
    let named = store.add_chat(Some(here), "Named").unwrap();
    let own = store.add_chat(None, "Own").unwrap();
    let home = TempDir::new();
    // No window ever comes: the phone asks first.
    let mut daemon = Daemon::new(
        home.to_path_buf(),
        false,
        Rc::clone(&store),
        Rc::new(NoAgents),
        unbounded_channel().0,
    );

    let (answer, standing) = oneshot::channel();
    daemon.hear(Internal::Activity { answer });
    let (told, now) = standing.blocking_recv().unwrap();

    assert_eq!(told.home, *home);
    assert_eq!(told.shown, None);
    assert_eq!(
        told.projects
            .iter()
            .map(|(folder, name)| (folder.as_path(), name.as_str()))
            .collect::<Vec<_>>(),
        [(&*home, "Cox"), (Path::new("/tmp/cox-here"), "Here")]
    );
    let chats: Vec<_> = told
        .chats
        .iter()
        .map(|chat| (chat.kept, chat.name.as_str(), chat.project.as_path()))
        .collect();
    assert_eq!(chats.len(), 2, "{chats:?}");
    assert!(chats.contains(&(Some(named), "Named", Path::new("/tmp/cox-here"))));
    assert!(chats.contains(&(Some(own), "Own", &*home)));
    // None is at work, or asks: none tells what it does now.
    assert!(now.is_empty(), "{now:?}");
}

/// A project's folder whose repository `shop` declares a map, read
/// already: whatever thread draws it runs no program.
fn folder_with_map() -> TempDir {
    let shop = crate::map::ael::tests::Shop::new();
    shop.ael().read();
    shop.into_folder()
}

/// What `daemon` tells the phone of the map `name` of `of`.
fn map_told(daemon: &mut Daemon, of: WhoseFolder, name: Option<&str>) -> Option<serde_json::Value> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let told = tokio::task::LocalSet::new().block_on(&runtime, async {
        let (answer, told) = oneshot::channel();
        daemon.hear(Internal::Map {
            of,
            name: name.map(str::to_owned),
            again: false,
            part: crate::map::Part::default(),
            answer,
        });
        told.await.unwrap()
    });
    told.map(|told| serde_json::from_str(&told).unwrap())
}

/// A daemon of `store` that draws maps, keeping what it makes in `home`.
fn daemon_with_maps(store: &Rc<Store>, home: &TempDir) -> Daemon {
    let (mut daemon, _) = daemon_of(store, home);
    daemon.maps = Some(crate::map::Maps::new(
        home.join("indexes"),
        Some(home.join("scratch")),
        Vec::new(),
    ));
    daemon
}

#[test]
fn the_phone_is_told_the_map_of_the_project_the_chat_works_in() {
    let folder = folder_with_map();
    let (store, chat) = one_chat(&folder);
    let home = TempDir::new();
    let mut daemon = daemon_with_maps(&store, &home);
    let key = key_of(&mut daemon, chat);

    let told = map_told(&mut daemon, WhoseFolder::Chat(key), None).unwrap();
    assert_eq!(told["root"], folder.display().to_string());
    assert_eq!(told["name"], "shop/ael");
    assert_eq!(told["map"]["top"]["center"], "shop");
    let other = map_told(&mut daemon, WhoseFolder::Chat(key), Some("other")).unwrap();
    assert_eq!(other["state"], "none");
    assert_eq!(
        map_told(&mut daemon, WhoseFolder::Chat(key + 1), None),
        None,
        "no chat, no map"
    );
}

#[test]
fn the_phone_is_told_the_map_of_a_project_from_its_own_folder_not_its_chat_s_worktree() {
    let folder = folder_with_map();
    let worktree = folder_with_map();
    let (store, chat) = one_chat(&folder);
    let project = kept_chat(&store, chat).project.unwrap();
    let home = TempDir::new();
    let mut daemon = daemon_with_maps(&store, &home);
    let key = key_of(&mut daemon, chat);
    daemon.slot_mut(key).unwrap().setup = Some(Setup {
        folder: Some(worktree.to_path_buf()),
        ..Setup::default()
    });

    let of_chat = map_told(&mut daemon, WhoseFolder::Chat(key), None).unwrap();
    assert_eq!(of_chat["root"], worktree.display().to_string());
    assert_eq!(of_chat["name"], "shop/ael");
    let of_project = map_told(&mut daemon, WhoseFolder::Project(project), None).unwrap();
    assert_eq!(of_project["root"], folder.display().to_string());
    assert_eq!(of_project["name"], "shop/ael");

    let other = TempDir::new();
    let gone = store.project(&other, "Other").unwrap();
    assert_eq!(
        map_told(&mut daemon, WhoseFolder::Project(gone), None),
        None,
        "no project the daemon lists, no map"
    );
}

/// What `daemon` tells the phone of the stage of `of`.
fn stage_told(daemon: &mut Daemon, of: WhoseFolder) -> Option<Staged> {
    let (answer, told) = oneshot::channel();
    daemon.hear(Internal::Tabs { of, answer });
    told.blocking_recv().unwrap()
}

#[test]
fn the_phone_is_told_the_stage_of_a_folder_as_the_window_kept_it_while_no_window_runs_too() {
    let folder = TempDir::new();
    let apart = TempDir::new();
    let (store, chat) = one_chat(&folder);
    let project = kept_chat(&store, chat).project.unwrap();
    let home = TempDir::new();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let terminal = |title: &str| KeptTab::Terminal {
        title: title.to_owned(),
    };
    // The window keeps the tabs under the names it gave them, each of
    // a chat by its key.
    daemon.act(ToDaemon::Tabs {
        folder: folder.to_path_buf(),
        tabs: KeptTabs {
            tabs: vec![terminal("zsh"), terminal("top")],
            shown: 1,
            owners: vec![Some(key), None],
            ids: serde_json::from_str("[4, 9]").unwrap(),
            given: None,
        },
    });

    // The phone is told them under those names, each of a chat by the
    // number it is kept by.
    let staged = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
    assert_eq!(staged.folder, folder.path());
    assert!(staged.window);
    assert_eq!(
        serde_json::to_value(&staged.tabs).unwrap(),
        serde_json::json!({
            "tabs": [{"terminal": {"title": "zsh"}}, {"terminal": {"title": "top"}}],
            "shown": 1,
            "owners": [chat.number(), null],
            "ids": [4, 9],
        })
    );
    assert_eq!(
        stage_told(&mut daemon, WhoseFolder::Project(project)),
        Some(staged.clone())
    );

    // With no window, the same tabs, as they were kept.
    daemon.window = None;
    let closed = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
    assert!(!closed.window);
    assert_eq!(closed.tabs, staged.tabs);

    // A chat that works in a worktree of the project is on the
    // project's stage still.
    daemon.slot_mut(key).unwrap().setup = Some(Setup {
        folder: Some(folder.join(worktrees::WORKTREES).join("app").join("fix")),
        ..Setup::default()
    });
    let within = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
    assert_eq!(within.folder, folder.path());
    assert_eq!(within.tabs, staged.tabs);

    // A chat that works apart from the project is on
    // the project's stage too, which takes in the chat's tabs that the
    // stage of that folder kept before, and not the tabs of no chat.
    daemon.slot_mut(key).unwrap().setup = Some(Setup {
        folder: Some(apart.to_path_buf()),
        ..Setup::default()
    });
    daemon.act(ToDaemon::Tabs {
        folder: apart.to_path_buf(),
        tabs: KeptTabs {
            tabs: vec![terminal("first"), terminal("mock")],
            shown: 1,
            owners: vec![None, Some(key)],
            ids: serde_json::from_str("[1, 2]").unwrap(),
            given: None,
        },
    });
    let apart = stage_told(&mut daemon, WhoseFolder::Chat(key)).unwrap();
    assert_eq!(apart.folder, folder.path());
    assert_eq!(
        apart.tabs.tabs,
        [terminal("zsh"), terminal("top"), terminal("mock")]
    );
    assert_eq!(
        apart.tabs.owners,
        [Some(chat.number()), None, Some(chat.number())]
    );
    assert_eq!(apart.tabs.shown, 1, "the tab shown stays");
    for of in [WhoseFolder::Project(project), WhoseFolder::Chat(key)] {
        let again = stage_told(&mut daemon, of).unwrap();
        assert_eq!(again, apart, "taken in once");
    }

    assert_eq!(stage_told(&mut daemon, WhoseFolder::Chat(key + 1)), None);
}

#[test]
fn a_phone_is_told_that_a_stage_changed_as_its_tabs_do_and_as_the_window_comes_and_goes() {
    let folder = TempDir::new();
    let (store, _chat) = one_chat(&folder);
    let home = TempDir::new();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let (phone, mut heard) = unbounded_channel();
    daemon.hear(Internal::View { id: 1, phone });
    let mut told = || {
        std::iter::from_fn(|| heard.try_recv().ok())
            .filter(|told| matches!(told, FromDaemon::Staged {}))
            .count()
    };
    assert_eq!(told(), 0);

    daemon.act(ToDaemon::Tabs {
        folder: folder.to_path_buf(),
        tabs: KeptTabs::default(),
    });
    assert_eq!(told(), 1, "the window kept other tabs");
    daemon.detach();
    assert_eq!(told(), 1, "the window went");
    assert_eq!(
        window_comes(&mut daemon, 2, wire::VERSION),
        FromDaemon::Joined(wire::VERSION)
    );
    assert_eq!(told(), 1, "a window came");
}

/// What `daemon` told the window next of a look: to look, or to
/// look no more.
fn told_of_a_look(told: &mut UnboundedReceiver<FromDaemon>) -> Option<FromDaemon> {
    std::iter::from_fn(|| told.try_recv().ok())
        .find(|told| matches!(told, FromDaemon::Look { .. } | FromDaemon::Cancel { .. }))
}

#[test]
fn a_look_from_the_phone_is_the_windows_to_answer_until_coxd_waited_long_enough() {
    let folder = TempDir::new();
    let (store, chat) = one_chat(&folder);
    let home = TempDir::new();
    let (mut daemon, mut told) = daemon_of(&store, &home);
    let (internal, mut heard) = unbounded_channel();
    daemon.internal = internal;
    let key = key_of(&mut daemon, chat);
    let test = async {
        let tab: TabId = "3".parse().unwrap();
        let look = |daemon: &mut Daemon, of, after| {
            let (answer, glance) = oneshot::channel();
            daemon.hear(Internal::Look {
                of,
                tab,
                after,
                width: 780,
                answer,
            });
            glance
        };
        let of = WhoseFolder::Chat(key);

        // The window is asked, by the folder and the tab's name, and
        // what it answers is the phone's.
        let glance = look(&mut daemon, of, 4);
        let Some(FromDaemon::Look {
            id,
            folder: asked,
            tab: named,
            after: 4,
            width: 780,
        }) = told_of_a_look(&mut told)
        else {
            panic!("the window is not asked to look");
        };
        assert_eq!((asked.as_path(), named), (folder.path(), tab));
        let looked = Looked {
            seq: 5,
            view: wire::View::Text {
                lines: vec!["$ make".to_owned()],
            },
        };
        daemon.act(ToDaemon::Looked {
            id,
            looked: Ok(looked.clone()),
        });
        assert_eq!(glance.await.unwrap(), Some(Glance::Seen(looked)));

        // Why the window shows nothing of it is the phone's too.
        let glance = look(&mut daemon, of, 5);
        let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
            panic!("the window is not asked to look");
        };
        daemon.act(ToDaemon::Looked {
            id,
            looked: Err(Unlooked::NoTab),
        });
        assert_eq!(
            glance.await.unwrap(),
            Some(Glance::Refused(Unlooked::NoTab))
        );
        assert_eq!(told_of_a_look(&mut told), None, "an answered look is over");

        // A tab that shows the same for as long as coxd waits: the
        // phone is told so, and the window to look no more. What the
        // window answers after that is no one's.
        daemon.look_for = Duration::from_millis(20);
        let glance = look(&mut daemon, of, 5);
        let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
            panic!("the window is not asked to look");
        };
        assert_eq!(glance.await.unwrap(), Some(Glance::Same));
        daemon.hear(heard.recv().await.unwrap());
        assert_eq!(told_of_a_look(&mut told), Some(FromDaemon::Cancel { id }));
        daemon.act(ToDaemon::Looked {
            id,
            looked: Err(Unlooked::NoTab),
        });

        // A phone that waits no more: the window is told at once.
        daemon.look_for = LOOK_FOR;
        let glance = look(&mut daemon, of, 5);
        let Some(FromDaemon::Look { id, .. }) = told_of_a_look(&mut told) else {
            panic!("the window is not asked to look");
        };
        drop(glance);
        daemon.hear(heard.recv().await.unwrap());
        assert_eq!(told_of_a_look(&mut told), Some(FromDaemon::Cancel { id }));

        // The window goes while a look waits: no window runs, as the
        // next look is told at once, with no one asked.
        let glance = look(&mut daemon, of, 5);
        daemon.detach();
        assert_eq!(glance.await.unwrap(), Some(Glance::NoWindow));
        let glance = look(&mut daemon, of, 5);
        assert_eq!(glance.await.unwrap(), Some(Glance::NoWindow));
        assert!(daemon.looking.is_empty() && heard.try_recv().is_err());

        // A chat there is none of has no stage to look at.
        let glance = look(&mut daemon, WhoseFolder::Chat(key + 1), 0);
        assert_eq!(glance.await.unwrap(), None);
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, async {
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("each look is answered in time");
    });
}

#[test]
fn a_map_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
    let folder = TempDir::new();
    let (store, chat) = one_chat(&folder);
    let home = TempDir::new();
    let (mut daemon, mut told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let at = vec!["shop".to_owned(), "shop/cart/Cart".to_owned()];

    daemon.hear(Internal::Stage {
        key,
        request: ToolRequest::ShowMap {
            map: Some("use".to_owned()),
            at: at.clone(),
        },
    });

    let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
    assert_eq!(
        entries.last(),
        Some(&Entry::MapShown {
            map: Some("use".to_owned()),
            at: at.clone(),
        })
    );
    let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
        FromDaemon::Stage {
            key: of,
            ask: StageAsk::ShowMap { map, at },
        } => Some((of, map, at)),
        _ => None,
    });
    assert_eq!(shown, Some((key, Some("use".to_owned()), at)));
}

#[test]
fn a_trace_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
    let folder = TempDir::new();
    let (store, chat) = one_chat(&folder);
    let home = TempDir::new();
    let (mut daemon, mut told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);

    daemon.hear(Internal::Stage {
        key,
        request: ToolRequest::ShowTrace {
            trace: "order".to_owned(),
            step: Some(5),
        },
    });

    let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
    assert_eq!(
        entries.last(),
        Some(&Entry::TraceShown {
            trace: "order".to_owned(),
            step: Some(5),
        })
    );
    let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
        FromDaemon::Stage {
            key: of,
            ask: StageAsk::ShowTrace { trace, step },
        } => Some((of, trace, step)),
        _ => None,
    });
    assert_eq!(shown, Some((key, "order".to_owned(), Some(5))));
}

#[test]
fn a_contract_shown_is_noted_in_the_conversation_for_the_phone_and_shown_on_the_stage() {
    let folder = TempDir::new();
    let (store, chat) = one_chat(&folder);
    let home = TempDir::new();
    let (mut daemon, mut told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let at = Some("placed/unknown/retry".to_owned());

    daemon.hear(Internal::Stage {
        key,
        request: ToolRequest::ShowContract {
            contract: "shop/order".to_owned(),
            at: at.clone(),
        },
    });

    let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
    assert_eq!(
        entries.last(),
        Some(&Entry::ContractShown {
            contract: "shop/order".to_owned(),
            at: at.clone(),
        })
    );
    let shown = std::iter::from_fn(|| told.try_recv().ok()).find_map(|message| match message {
        FromDaemon::Stage {
            key: of,
            ask: StageAsk::ShowContract { contract, at },
        } => Some((of, contract, at)),
        _ => None,
    });
    assert_eq!(shown, Some((key, "shop/order".to_owned(), at)));
}

/// A daemon of `store`, whose home is `home` and whose chats stay
/// closed, and what it tells the window.
fn daemon_of(store: &Rc<Store>, home: &Path) -> (Daemon, UnboundedReceiver<FromDaemon>) {
    let mut daemon = Daemon::new(
        home.to_path_buf(),
        false,
        Rc::clone(store),
        Rc::new(NoAgents),
        unbounded_channel().0,
    );
    let (window, told) = unbounded_channel();
    daemon.window = Some(window);
    (daemon, told)
}

/// As [`daemon_of`], of chats whose agents start and say nothing.
fn daemon_of_silent(store: &Rc<Store>, home: &Path) -> (Daemon, UnboundedReceiver<FromDaemon>) {
    let mut daemon = Daemon::new(
        home.to_path_buf(),
        false,
        Rc::clone(store),
        Rc::new(PlayedAgents::default()),
        unbounded_channel().0,
    );
    let (window, told) = unbounded_channel();
    daemon.window = Some(window);
    (daemon, told)
}

/// The key of the chat kept as `number`, the number an agent's tools
/// name it by.
fn keyed(daemon: &Daemon, number: i64) -> u64 {
    daemon
        .chats
        .iter()
        .chain(&daemon.archived)
        .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
        .unwrap()
        .key
}

/// The key the daemon lists the chat kept as `kept` by.
fn key_of(daemon: &mut Daemon, kept: ChatId) -> u64 {
    let (answer, key) = oneshot::channel();
    daemon.hear(Internal::Key {
        number: kept.number(),
        answer,
    });
    key.blocking_recv().unwrap().unwrap()
}

/// A store with a project in `folder` and one chat of it, `Chat`.
fn one_chat(folder: &Path) -> (Rc<Store>, ChatId) {
    let store = Rc::new(Store::in_memory().unwrap());
    let project = store.project(folder, "Project").unwrap();
    let chat = store.add_chat(Some(project), "Chat").unwrap();
    (store, chat)
}

fn kept_chat(store: &Store, chat: ChatId) -> cox_core::store::KeptChat {
    store
        .chats()
        .unwrap()
        .into_iter()
        .find(|kept| kept.id == chat)
        .unwrap()
}

#[test]
fn a_chat_the_human_renames_is_kept_by_that_name() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);

    daemon.act(ToDaemon::Rename {
        key,
        name: "Renamed".to_owned(),
    });

    assert_eq!(kept_chat(&store, chat).name, "Renamed");
}

#[test]
fn a_chat_put_away_is_kept_archived() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);

    daemon.act(ToDaemon::Archive {
        key,
        archived: true,
    });

    assert!(kept_chat(&store, chat).archived);
}

#[test]
fn a_chat_brought_back_from_the_archive_is_kept_listed() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    daemon.act(ToDaemon::Archive {
        key,
        archived: true,
    });

    daemon.act(ToDaemon::Archive {
        key,
        archived: false,
    });

    assert!(!kept_chat(&store, chat).archived);
}

#[test]
fn a_chat_put_away_is_found_by_the_number_it_is_kept_by_to_bring_it_back() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    daemon.act(ToDaemon::Archive {
        key,
        archived: true,
    });

    // As a phone's page names it, which holds no key of its own.
    let found = key_of(&mut daemon, chat);
    daemon.act(ToDaemon::Archive {
        key: found,
        archived: false,
    });

    assert_eq!(found, key);
    assert!(!kept_chat(&store, chat).archived);
    assert!(daemon.chats.iter().any(|slot| slot.key == key));
}

#[test]
fn the_standing_thread_is_not_marked_done() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _heard) = played_daemon(&home, &agents);
        let key = daemon.standing_made().unwrap();

        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });

        assert_eq!(daemon.slot(key).unwrap().resolved, None);
    });
}

#[test]
fn no_chat_opens_in_a_project_whose_folder_is_gone() {
    let home = TempDir::new();
    let gone = home.join("gone");
    let (store, _) = one_chat(&gone);
    let (mut daemon, _told) = daemon_of(&store, &home);

    daemon.act(ToDaemon::NewChat { folder: Some(gone) });

    assert_eq!(store.chats().unwrap().len(), 1, "no chat is kept");
}

/// The projects kept, by id, each with how many chats of it are kept.
fn kept_projects(store: &Store) -> Vec<(ProjectId, usize)> {
    let chats = store.chats().unwrap();
    store
        .projects()
        .unwrap()
        .into_iter()
        .map(|project| {
            let of = |chat: &&cox_core::store::KeptChat| chat.project == Some(project.id);
            (project.id, chats.iter().filter(of).count())
        })
        .collect()
}

#[test]
fn a_folder_opened_with_a_slash_after_it_is_of_its_project() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let folder = home.join("shop");
        std::fs::create_dir(&folder).unwrap();
        let (store, _) = one_chat(&folder);
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        let shop = store.projects().unwrap()[0].id;

        daemon.act(ToDaemon::Open {
            folder: Some(home.join("shop/")),
        });
        daemon.act(ToDaemon::NewChat {
            folder: Some(home.join("shop/")),
        });

        assert_eq!(kept_projects(&store), [(shop, 3)]);
    });
}

#[test]
fn a_project_is_made_as_its_draft_says_or_not_at_all() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = one_chat(&home.join("elsewhere"));
        let (mut daemon, mut told) = daemon_of_silent(&store, &home);
        let projects = home.join("projects");
        std::fs::create_dir_all(projects.join("taken")).unwrap();
        let draft = |name: &str| wire::Draft {
            name: Some(name.to_owned()),
            about: Some(" Sells teas. ".to_owned()),
            directory: Some("app".to_owned()),
            ael: Placement::Repository,
        };

        // A name a folder there has, or that is no folder's, makes none.
        for name in ["taken", "a/b", ".hidden"] {
            daemon.act(ToDaemon::NewProject(draft(name)));
        }
        daemon.settle();
        assert_eq!(store.projects().unwrap().len(), 1);
        assert!(!projects.join("a").exists() && !projects.join(".hidden").exists());

        daemon.act(ToDaemon::NewProject(draft(" shop ")));
        daemon.act(ToDaemon::NewProject(wire::Draft::default()));
        daemon.settle();

        let kept = store.projects().unwrap();
        let folders: Vec<_> = kept[1..].iter().map(|kept| kept.folder.clone()).collect();
        assert_eq!(
            folders,
            [projects.join("shop"), projects.join("untitled-1")]
        );
        assert!(folders.iter().all(|folder| folder.is_dir()));
        assert_eq!(kept[1].about.as_deref(), Some("Sells teas."));
        assert_eq!(kept[2].about, None);
        assert_eq!(Placement::of(&folders[0]), Placement::Repository);
        assert_eq!(Placement::of(&folders[1]), Placement::Project);
        // The window's card is told to make the first directory, of the
        // project that was given one alone.
        let mut directories = Vec::new();
        while let Ok(message) = told.try_recv() {
            if let FromDaemon::MakeDirectory { project, typed } = message {
                directories.push((project, typed));
            }
        }
        assert_eq!(directories, [(kept[1].id, "app".to_owned())]);
    });
}

#[test]
fn a_project_keeps_its_ael_where_the_human_chose_and_says_so_in_its_row() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        // A project that had its specification in a checkout before it
        // had a choice goes on reading it there.
        let folder = home.join("shop");
        std::fs::create_dir_all(folder.join("directories/app/.ael")).unwrap();
        std::fs::write(folder.join("directories/app/.ael/kcl.mod"), "").unwrap();
        let (store, _) = one_chat(&folder);
        let (mut daemon, mut told) = daemon_of_silent(&store, &home);
        let project = store.projects().unwrap()[0].id;
        assert_eq!(Placement::of(&folder), Placement::Repository);

        let mut rows = |daemon: &mut Daemon| {
            daemon.settle();
            let mut said = None;
            while let Ok(message) = told.try_recv() {
                if let FromDaemon::Listing(now) = message {
                    said = now
                        .projects
                        .iter()
                        .find(|row| row.id == Some(project))
                        .map(|row| row.ael);
                }
            }
            said
        };
        daemon.act(ToDaemon::KeepAel {
            project,
            ael: Placement::Project,
        });
        assert_eq!(rows(&mut daemon), Some(Placement::Project));
        assert_eq!(Placement::of(&folder), Placement::Project);
        assert!(folder.join("directories/app/.ael").is_dir());

        daemon.act(ToDaemon::KeepAel {
            project,
            ael: Placement::Repository,
        });
        assert_eq!(rows(&mut daemon), Some(Placement::Repository));
    });
}

#[test]
fn a_chat_opens_in_a_folder_again_in_a_new_project_once_its_project_was_deleted() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        crate::host::trash::keep_on_this_thread(Some(home.join("Trash")));
        let folder = home.join("shop");
        std::fs::create_dir(&folder).unwrap();
        let (store, _) = one_chat(&folder);
        let (mut daemon, mut told) = daemon_of_silent(&store, &home);
        let deleted = store.projects().unwrap()[0].id;
        daemon.act(ToDaemon::DeleteProject { project: deleted });
        std::fs::create_dir(&folder).unwrap();

        daemon.act(ToDaemon::Open {
            folder: Some(folder.clone()),
        });
        daemon.act(ToDaemon::NewChat {
            folder: Some(folder),
        });
        daemon.settle();

        let mut listing = None;
        while let Ok(message) = told.try_recv() {
            if let FromDaemon::Listing(now) = message {
                listing = Some(now);
            }
        }
        let listing = listing.expect("the window is told the list");
        let projects: Vec<usize> = listing.chats.iter().map(|chat| chat.project).collect();
        assert_eq!(projects.len(), 2, "two chats are listed");
        for project in projects {
            assert!(!listing.projects[project].deleted, "{:?}", listing.projects);
        }
    });
}

#[test]
fn the_window_is_told_the_tabs_a_folders_stage_had_as_they_were_kept() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, mut told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let tabs = KeptTabs {
        tabs: vec![KeptTab::Terminal {
            title: "zsh".to_owned(),
        }],
        shown: 0,
        owners: vec![Some(key)],
        ids: Vec::new(),
        given: None,
    };
    daemon.act(ToDaemon::Tabs {
        folder: home.to_path_buf(),
        tabs: tabs.clone(),
    });

    daemon.act(ToDaemon::StageOf {
        folder: home.to_path_buf(),
    });

    match told.try_recv() {
        Ok(FromDaemon::StageOf {
            folder,
            tabs: Some(kept),
        }) => {
            assert_eq!(folder, home.path());
            assert_eq!(kept, tabs);
        }
        _ => panic!("the window is not told the stage's tabs"),
    }
}

#[test]
fn a_chat_saves_to_the_wiki_while_it_waits_with_the_tool() {
    let without = Setup {
        tools: Some(vec!["show_file".to_owned()]),
        ..Setup::default()
    };

    assert!(saves_to_wiki(State::Idle, None));
    assert!(!saves_to_wiki(State::Busy, None));
    assert!(!saves_to_wiki(State::Idle, Some(&without)));
}

#[test]
fn a_chat_works_while_a_turn_runs_asks_stops_or_checks() {
    let working: Vec<_> = [
        State::Idle,
        State::Busy,
        State::Asking,
        State::Stopping,
        State::Checking,
        State::Closed,
    ]
    .into_iter()
    .filter(|&state| working(state))
    .collect();

    assert_eq!(
        working,
        [State::Busy, State::Asking, State::Stopping, State::Checking]
    );
}

#[test]
fn a_chat_asking_the_human_is_not_at_work() {
    let at_work: Vec<_> = [
        State::Idle,
        State::Busy,
        State::Asking,
        State::Stopping,
        State::Checking,
        State::Closed,
    ]
    .into_iter()
    .filter(|&state| at_work(state))
    .collect();

    assert_eq!(at_work, [State::Busy, State::Stopping, State::Checking]);
}

/// The ends of a chat's agent the test plays: what it is sent, kept
/// for the chat to send to, and where it tells what it does.
struct Played {
    commands: UnboundedReceiver<crate::agent::Command>,
    events: UnboundedSender<AgentEvent>,
    /// The session it was started to go on with, if any.
    resumes: Option<String>,
    /// Where it was started to work.
    cwd: PathBuf,
    /// Where its chat sits, which says which of Cox's tools it gets.
    seat: Seat,
    /// How it was set up, if its chat has a setup.
    setup: Option<Setup>,
    /// What it was told first, part by part.
    told: Vec<String>,
    /// The port its browser tools were given to reach the stage on,
    /// if any.
    stage_port: Option<u16>,
    /// The agent it stands for, by the id Cox keeps it by.
    agent: String,
    /// What its chat asks of its stage, as running a trigger's command in
    /// a terminal there, when the test plays the stage too.
    stage: Option<UnboundedReceiver<crate::agent::mcp::ToolRequest>>,
}

/// Agents the test plays, each kept as it starts, with what else the
/// daemon knows of agents.
#[derive(Default)]
struct PlayedAgents(std::cell::RefCell<Vec<Played>>, Others);

/// What a test has the daemon know beside the agent it plays, which a
/// chat starts with.
#[derive(Default)]
struct Others {
    /// The human's other agents, by name, each played as well.
    own: Vec<&'static str>,
    /// The agent the settings name for the chats of subagents.
    for_subagents: Option<&'static str>,
    /// Whether the test plays the stage of each chat, so that a chat has
    /// a terminal to run a trigger's command in.
    stage: bool,
}

impl Spawns for PlayedAgents {
    fn agents(&self) -> Agents {
        let own = self.1.own.iter().map(|name| Known {
            id: (*name).to_owned(),
            name: (*name).to_owned(),
            command: vec![name.to_lowercase()],
            listed: false,
            program: crate::programs::agents::Program::Named,
        });
        Agents::new(vec!["played".to_owned()], own.collect(), Vec::new())
    }

    fn subagents(&self) -> Subagents {
        Subagents::Agent
    }

    fn subagent_agent(&self) -> Option<String> {
        self.1.for_subagents.map(str::to_owned)
    }

    fn chat(
        &self,
        cwd: PathBuf,
        start: Start,
        agent: &str,
        stage_port: Option<u16>,
        seat: Seat,
        _: Subagents,
        _: bool,
    ) -> Spawned {
        let (commands, commands_got) = unbounded_channel();
        let (events_sent, events) = unbounded_channel();
        let (resumes, instructions, setup) = match start {
            Start::Again {
                session,
                instructions,
                setup,
                ..
            } => (session, instructions, setup),
            Start::New {
                instructions,
                setup,
            } => (None, instructions, setup),
        };
        let (tools, stage) = if self.1.stage {
            let (tools, stage) = unbounded_channel();
            (Some(tools), Some(stage))
        } else {
            (None, None)
        };
        self.0.borrow_mut().push(Played {
            commands: commands_got,
            events: events_sent,
            resumes,
            cwd: cwd.clone(),
            seat,
            setup,
            told: instructions.map_or_default(|instructions| instructions.prompts()),
            stage_port,
            agent: agent.to_owned(),
            stage,
        });
        Spawned {
            agent: Agent {
                commands,
                events,
                instructions: Vec::new(),
                setup: None,
                cwd,
                tools,
                chat_requests: None,
                thread: crate::agent::AgentThread::none(),
            },
            stage: None,
        }
    }

    fn starts(&self, _: &str) -> Starts {
        Rc::new(|_, _| unreachable!("no judge starts"))
    }
}

/// A daemon whose chats' agents `agents` plays, run as coxd runs it,
/// with no window yet, and what its chats' tasks tell it.
fn played_daemon(home: &Path, agents: &Rc<PlayedAgents>) -> (Daemon, UnboundedReceiver<Internal>) {
    played_daemon_of(home, agents, &Rc::new(Store::in_memory().unwrap()))
}

/// As [`played_daemon`], of what `store` keeps, as a coxd that starts
/// again reads it.
fn played_daemon_of(
    home: &Path,
    agents: &Rc<PlayedAgents>,
    store: &Rc<Store>,
) -> (Daemon, UnboundedReceiver<Internal>) {
    let (internal, heard) = unbounded_channel();
    let spawns: Rc<dyn Spawns> = agents.clone();
    let daemon = Daemon::new(
        home.to_path_buf(),
        false,
        Rc::clone(store),
        spawns,
        internal,
    );
    (daemon, heard)
}

/// Has the daemon hear what its chats' tasks told it by now, and
/// settle, as its loop does.
async fn pump(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>) {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    while let Ok(event) = heard.try_recv() {
        daemon.hear(event);
    }
    daemon.settle();
}

/// Has the daemon hear its events until each folder it makes for a chat
/// is made or is not, and settle.
async fn made(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>) {
    tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
        while !daemon.making.is_empty() {
            match heard.recv().await {
                Some(event) => daemon.hear(event),
                None => panic!("the daemon's events ended"),
            }
        }
    })
    .await
    .expect("Cox made the folders");
    pump(daemon, heard).await;
}

/// A window of `version` comes as the connection `id`, and is answered.
fn window_comes(daemon: &mut Daemon, id: u64, version: Version) -> FromDaemon {
    let hello = Hello {
        version: Some(version),
        ..Hello::default()
    };
    let (window, _told) = unbounded_channel();
    daemon.attach(id, hello, window)
}

fn on_daemon(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, test);
}

/// A relay the test plays in a window's place: whoever connects to
/// its port reads its name, until it is dropped.
struct NamedRelay {
    port: u16,
    _serving: Task,
}

fn named_relay(name: &'static str) -> NamedRelay {
    use tokio::io::AsyncWriteExt as _;

    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            stream.write_all(name.as_bytes()).await.ok();
        }
    });
    NamedRelay {
        port,
        _serving: serving,
    }
}

impl NamedRelay {
    /// Stops listening, and returns once its port refuses. A child
    /// that another test starts just then holds the listening socket
    /// until it runs its program, and whoever connects until then is
    /// let in and hung up on, not refused.
    async fn goes(self) {
        let to = (std::net::Ipv4Addr::LOCALHOST, self.port);
        drop(self);
        let refuses = async {
            while tokio::net::TcpStream::connect(to).await.is_ok() {
                // allow-sleep: polls the port until the deadline below
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(crate::testing::waits::GIVEN_UP, refuses)
            .await
            .expect("the port of a relay that went refuses");
    }
}

/// A window the test plays: it answers each relay the daemon asks it
/// for with the one it has, and counts them.
struct PlayedWindow {
    told: UnboundedReceiver<FromDaemon>,
    relay: Option<NamedRelay>,
    prepared: usize,
}

impl PlayedWindow {
    /// Comes as the connection `id`, with `relay` for its stages,
    /// leaving Cox's own chats where they work, which a window given
    /// no home moves to `~/cox`, there only on some machines.
    fn comes(daemon: &mut Daemon, id: u64, relay: NamedRelay) -> Self {
        let hello = Hello {
            home: Some(daemon.projects[0].folder.clone()),
            version: Some(wire::VERSION),
            ..Hello::default()
        };
        let (window, told) = unbounded_channel();
        assert_eq!(
            daemon.attach(id, hello, window),
            FromDaemon::Joined(wire::VERSION)
        );
        Self {
            told,
            relay: Some(relay),
            prepared: 0,
        }
    }

    /// Answers what the daemon asked of it by now.
    fn answers(&mut self, daemon: &mut Daemon) {
        while let Ok(told) = self.told.try_recv() {
            if let FromDaemon::Prepare { id, .. } = told {
                self.prepared += 1;
                let port = self.relay.as_ref().map(|relay| relay.port);
                daemon.act(ToDaemon::Prepared { id, port });
            }
        }
    }
}

/// What a connection to `port` reads until it ends, as the daemon
/// runs and `window`, if one is there, answers it; or nothing when no
/// one listens there.
async fn reads_through(
    port: u16,
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    mut window: Option<&mut PlayedWindow>,
) -> Option<String> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    // What the door lets in: an address that ends in the stage's secret.
    let secret = cox_core::secret::stage().expect("the stage's secret is kept");
    let asks = format!("GET /devtools/browser/{} HTTP/1.1\r\n\r\n", secret.told());
    let mut reading = tokio::task::spawn_local(async move {
        let to = (std::net::Ipv4Addr::LOCALHOST, port);
        let mut stream = tokio::net::TcpStream::connect(to).await.ok()?;
        stream.write_all(asks.as_bytes()).await.ok()?;
        let mut read = String::new();
        stream.read_to_string(&mut read).await.ok()?;
        Some(read)
    });
    let read = async {
        loop {
            tokio::select! {
                read = &mut reading => break read.unwrap(),
                Some(event) = heard.recv() => {
                    daemon.hear(event);
                    daemon.settle();
                    if let Some(window) = &mut window {
                        window.answers(daemon);
                    }
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), read)
        .await
        .expect("the connection ends or is refused")
}

/// Opens a chat whose agent drives its stage, and answers the port
/// its browser tools were given, once it started.
async fn stage_port_of_new_chat(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    mut window: Option<&mut PlayedWindow>,
) -> Option<u16> {
    daemon.act(ToDaemon::NewChat { folder: None });
    pump(daemon, heard).await;
    if let Some(window) = &mut window {
        window.answers(daemon);
    }
    pump(daemon, heard).await;
    let agents = agents.0.borrow();
    assert_eq!(agents.len(), 1, "the chat's agent started");
    agents[0].stage_port
}

#[test]
fn the_port_an_agent_was_given_reaches_the_stage_of_the_window_that_runs_now() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut first = PlayedWindow::comes(&mut daemon, 1, named_relay("first window"));
        let port = stage_port_of_new_chat(&mut daemon, &mut heard, &agents, Some(&mut first))
            .await
            .expect("an agent that drives the stage is given a port");

        for _ in 0..2 {
            let read = reads_through(port, &mut daemon, &mut heard, Some(&mut first)).await;
            assert_eq!(read.as_deref(), Some("first window"));
        }
        assert_eq!(first.prepared, 1, "a window is asked once for a chat");

        daemon.hear(Internal::Detach { id: 1 });
        drop(first);
        let read = reads_through(port, &mut daemon, &mut heard, None).await;
        assert_eq!(
            read.as_deref(),
            Some(""),
            "with no window, a connection ends at once"
        );

        let mut second = PlayedWindow::comes(&mut daemon, 2, named_relay("second window"));
        let read = reads_through(port, &mut daemon, &mut heard, Some(&mut second)).await;
        assert_eq!(
            read.as_deref(),
            Some("second window"),
            "the same port reaches the window that came"
        );

        let went = second.relay.replace(named_relay("second window, again"));
        went.expect("the window had a relay").goes().await;
        let read = reads_through(port, &mut daemon, &mut heard, Some(&mut second)).await;
        assert_eq!(
            read.as_deref(),
            Some("second window, again"),
            "a relay that went is asked for again"
        );
        assert_eq!(second.prepared, 2);
        assert_eq!(agents.0.borrow().len(), 1, "the agent never started again");
    });
}

#[test]
fn an_agent_started_with_no_window_reaches_the_stage_of_the_window_that_comes() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let port = stage_port_of_new_chat(&mut daemon, &mut heard, &agents, None)
            .await
            .expect("an agent that drives the stage is given a port");

        let mut window = PlayedWindow::comes(&mut daemon, 1, named_relay("the window"));
        let read = reads_through(port, &mut daemon, &mut heard, Some(&mut window)).await;
        assert_eq!(read.as_deref(), Some("the window"));
    });
}

/// Whether a chat whose agent works, as `works` has it do, in a daemon
/// whose window then went, is at work `later` from then.
fn at_work_once_the_window_went(
    later: Duration,
    works: impl FnOnce(&mut Daemon, u64, &Played),
) -> bool {
    let mut at_work = None;
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        assert_eq!(agents.0.borrow().len(), 1, "the chat's agent started");
        assert_eq!(
            window_comes(&mut daemon, 1, wire::VERSION),
            FromDaemon::Joined(wire::VERSION)
        );

        works(&mut daemon, key, &agents.0.borrow()[0]);
        pump(&mut daemon, &mut heard).await;
        daemon.hear(Internal::Detach { id: 1 });
        pump(&mut daemon, &mut heard).await;

        at_work = Some(daemon.slot(key).unwrap().at_work(Instant::now() + later));
    });
    at_work.unwrap()
}

#[test]
fn coxd_stops_for_a_window_of_another_build_though_a_chat_is_at_work() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.slot(key).unwrap().at_work(Instant::now()));

        let unlike = Version {
            protocol: wire::VERSION.protocol + 1,
            ..wire::VERSION
        };
        let alike = Version {
            daemon: wire::VERSION.daemon + 1,
            ..wire::VERSION
        };
        assert_eq!(window_comes(&mut daemon, 1, unlike), FromDaemon::Outdated);
        assert_eq!(
            window_comes(&mut daemon, 2, alike),
            FromDaemon::Joined(wire::VERSION),
            "a window that speaks alike joins coxd, at work or not"
        );
    });
}

#[test]
fn a_chat_is_at_work_on_a_turn_that_runs_after_the_window_went() {
    let at_work = at_work_once_the_window_went(Duration::ZERO, |daemon, key, _| {
        daemon.act(ToDaemon::Submit {
            key,
            text: "work".to_owned(),
            attached: Vec::new(),
            step: None,
        });
    });

    assert!(at_work);
}

#[test]
fn a_chat_whose_agent_goes_on_by_itself_is_at_work() {
    let at_work = at_work_once_the_window_went(Duration::ZERO, |daemon, key, agent| {
        daemon.act(ToDaemon::Submit {
            key,
            text: "work".to_owned(),
            attached: Vec::new(),
            step: None,
        });
        agent
            .events
            .send(AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn))
            .unwrap();
        agent.events.send(AgentEvent::WentOn).unwrap();
        agent
            .events
            .send(AgentEvent::ReplyText("The tests passed.".to_owned()))
            .unwrap();
    });

    assert!(at_work);
}

/// Has the agent `agent` tell `events`, as it sends them.
fn tells(agent: &Played, events: impl IntoIterator<Item = AgentEvent>) {
    for event in events {
        agent.events.send(event).unwrap();
    }
}

/// Has the human send the chat `key` a line, which starts a turn.
fn submit(daemon: &mut Daemon, key: u64) {
    daemon.act(ToDaemon::Submit {
        key,
        text: "work".to_owned(),
        attached: Vec::new(),
        step: None,
    });
}

/// A tool call the agent made, `id`, started, or ended as `result`.
fn tool_call(id: &str, result: Option<ToolCallResult>) -> AgentEvent {
    AgentEvent::ToolCall {
        id: id.to_owned(),
        title: Some("gh pr checks --watch".to_owned()),
        kind: None,
        content: None,
        result,
    }
}

/// Longer than an agent going on by itself may be quiet.
const QUIET: Duration = GOES_ON_QUIET.saturating_add(Duration::from_secs(1));

#[test]
fn a_chat_is_at_work_on_a_tool_call_its_agent_goes_on_with_however_quiet() {
    let at_work = at_work_once_the_window_went(QUIET, |daemon, key, agent| {
        submit(daemon, key);
        tells(
            agent,
            [
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                AgentEvent::WentOn,
                tool_call("watch", None),
            ],
        );
    });

    assert!(at_work);
}

#[test]
fn a_chat_is_at_work_on_a_task_that_runs_after_the_turn_ended() {
    let at_work = at_work_once_the_window_went(QUIET, |daemon, key, agent| {
        submit(daemon, key);
        tells(
            agent,
            [
                AgentEvent::Task(cox_acp::Task {
                    id: "ci".to_owned(),
                    running: true,
                    started: true,
                    ..cox_acp::Task::default()
                }),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
    });

    assert!(at_work);
}

#[test]
fn a_chat_is_at_work_no_more_once_the_tool_call_and_the_task_ended() {
    let at_work = at_work_once_the_window_went(QUIET, |daemon, key, agent| {
        submit(daemon, key);
        let task = |running| {
            AgentEvent::Task(cox_acp::Task {
                id: "ci".to_owned(),
                running,
                started: running,
                ..cox_acp::Task::default()
            })
        };
        tells(
            agent,
            [
                task(true),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                AgentEvent::WentOn,
                tool_call("watch", None),
                tool_call("watch", Some(ToolCallResult::Completed)),
                task(false),
            ],
        );
    });

    assert!(!at_work);
}

/// A chat the human works in, with no turn running, whose agent ran
/// the subagents `titles` in the background, each at work on its first
/// line, in a daemon whose agents the test plays: the chat's agent
/// first, then the subagents'.
struct Opener {
    daemon: Daemon,
    heard: UnboundedReceiver<Internal>,
    agents: Rc<PlayedAgents>,
    key: u64,
    subagents: Vec<u64>,
    home: TempDir,
}

impl Opener {
    async fn new(titles: &[&str]) -> Self {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        let mut subagents = Vec::new();
        for title in titles {
            let (answer, mut opened) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "look".to_owned(),
                    title: Some((*title).to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    within: Box::default(),
                    brief: Box::default(),
                    answer,
                },
            );
            subagents.push(keyed(&daemon, opened.try_recv().unwrap().unwrap().number));
        }
        let mut opener = Self {
            daemon,
            heard,
            agents,
            key,
            subagents,
            home,
        };
        opener.pump().await;
        opener
    }

    async fn pump(&mut self) {
        pump(&mut self.daemon, &mut self.heard).await;
    }

    /// The agent of the chat, or of its subagent `index`.
    fn agent(&self, index: Option<usize>) -> std::cell::Ref<'_, Played> {
        std::cell::Ref::map(self.agents.0.borrow(), |agents| {
            &agents[index.map_or(0, |index| index + 1)]
        })
    }

    /// Has the subagent `index` end its turn, saying `said`.
    fn ends(&self, index: usize, said: &str) {
        tells(
            &self.agent(Some(index)),
            [
                AgentEvent::ReplyText(said.to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
    }

    /// The lines the chat's agent was sent since last asked.
    fn prompts(&self) -> Vec<String> {
        let mut agents = self.agents.0.borrow_mut();
        let mut prompts = Vec::new();
        while let Ok(command) = agents[0].commands.try_recv() {
            if let crate::agent::Command::Prompt(prompt) = command {
                prompts.push(prompt.text);
            }
        }
        prompts
    }

    /// Asks how the subagent `index` stands, as `agent_report` does.
    fn wait(&mut self, index: usize) -> oneshot::Receiver<Result<Waited, String>> {
        let (answer, waited) = oneshot::channel();
        let number = self.number(self.subagents[index]);
        self.daemon.wait_chat(self.key, number, answer);
        waited
    }

    /// The number the chat `key` is kept by, as the agent's tools
    /// name it.
    fn number(&self, key: u64) -> i64 {
        self.daemon.number_of(key).unwrap()
    }
}

/// What the chat's agent is told of a subagent, "Look", that ended its
/// turn saying "Found it.", per the requirement.
const FOUND_IT: &str = "The subagent \"Look\" ended its turn. It last said:\n\nFound it.";

/// A daemon whose agents the test plays, with a chat of the project in
/// `home/shop`, whose directory `app` is a repository with a commit,
/// and the chat's key.
async fn shop_with_app(
    home: &TempDir,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>, u64) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let shop = home.join("shop");
    let app = shop.join(crate::settings::DIRECTORIES).join("app");
    std::fs::create_dir_all(&app).unwrap();
    crate::testing::run_git(&app, &["init", "--quiet", "-b", "main"]).unwrap();
    crate::testing::run_git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]).unwrap();
    let store = Rc::new(Store::in_memory().unwrap());
    store.project(&shop, "shop").unwrap();
    let (internal, mut heard) = unbounded_channel();
    let spawns: Rc<dyn Spawns> = agents.clone();
    let mut daemon = Daemon::new(home.to_path_buf(), false, store, spawns, internal);
    daemon.act(ToDaemon::NewChat { folder: Some(shop) });
    pump(&mut daemon, &mut heard).await;
    let key = daemon.chats.last().unwrap().key;
    (daemon, heard, key)
}

#[test]
fn a_subagent_given_a_worktree_works_in_one_cox_makes_marked_as_its_own() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (answer, mut opened) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "fix it".to_owned(),
                title: Some("Fix".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                within: Box::new(Within::Here {
                    project: None,
                    worktree: Some(worktrees::Asked {
                        directory: "app".to_owned(),
                        branch: Some("fix".to_owned()),
                        from: None,
                    }),
                }),
                brief: Box::default(),
                answer,
            },
        );
        made(&mut daemon, &mut heard).await;
        let number = keyed(&daemon, opened.try_recv().unwrap().unwrap().number);

        let shop = home.join("shop");
        let made = shop.join(worktrees::WORKTREES).join("app").join("fix");
        let slot = daemon.slot(number).unwrap();
        assert_eq!(
            slot.setup.as_ref().and_then(|setup| setup.folder.clone()),
            Some(made.clone())
        );
        let kept = slot.kept.unwrap().number();
        let listed = worktrees::of(&shop.join(crate::settings::DIRECTORIES).join("app"), &shop);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].made_for, Some(kept));
    });
}

#[test]
fn the_worktree_made_for_a_subagent_goes_once_it_is_done_and_it_is_told() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (answer, mut opened) = oneshot::channel();
        daemon.asked(
            key,
            ChatRequest::OpenChat {
                text: "look".to_owned(),
                title: Some("Look".to_owned()),
                setup: Setup::default(),
                agent: None,
                model: None,
                within: Box::new(Within::Here {
                    project: None,
                    worktree: Some(worktrees::Asked {
                        directory: "app".to_owned(),
                        branch: Some("look".to_owned()),
                        from: None,
                    }),
                }),
                brief: Box::default(),
                answer,
            },
        );
        made(&mut daemon, &mut heard).await;
        let number = keyed(&daemon, opened.try_recv().unwrap().unwrap().number);
        let made = home
            .join("shop")
            .join(worktrees::WORKTREES)
            .join("app")
            .join("look");
        assert!(made.exists());

        found_it(&mut daemon, &mut heard, &agents).await;
        daemon.resolve(number, ResolvedBy::Human);
        // Cox looks on a thread of its own, and says what it took away.
        let tidied = tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
            loop {
                match heard.recv().await {
                    Some(event @ Internal::Tidied { .. }) => break event,
                    Some(event) => daemon.hear(event),
                    None => panic!("the daemon's events ended"),
                }
            }
        })
        .await
        .expect("Cox looked which worktrees it may take away");
        daemon.hear(tidied);
        assert!(!daemon.tidying_now());

        assert!(!made.exists(), "the worktree is taken away");
        let notes: Vec<String> = daemon
            .chat(number)
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Note(note) | Entry::Aside(note) => Some(note.clone()),
                _ => None,
            })
            .collect();
        assert!(
            notes
                .iter()
                .any(|note| note.starts_with("Took away the worktree at ")
                    && note.ends_with("held nothing that is not elsewhere.")),
            "{notes:?}"
        );
    });
}

#[test]
fn a_subagent_s_report_stays_its_reply_once_cox_took_its_worktree_away() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (look, _) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let notes = notes_of(&mut daemon, look);
        assert!(
            notes
                .last()
                .is_some_and(|note| note.starts_with("Took away the worktree at ")),
            "Cox's note of it comes last in the chat: {notes:?}"
        );

        let (answer, mut waited) = oneshot::channel();
        let chat = daemon.number_of(look).unwrap();
        daemon.asked(
            key,
            ChatRequest::WaitChat {
                chat,
                wait: no_wait(),
                answer,
            },
        );

        let waited = waited.try_recv().unwrap().unwrap();
        assert_eq!(
            waited.said.as_deref(),
            Some("Found it."),
            "agent_report answers what its agent said, not Cox's note"
        );
    });
}

#[test]
fn the_tabs_of_a_chat_done_are_gone_from_its_stage_and_keep_no_worktree() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
        let shop = home.join("shop");
        let mock = made.join("mock.html");
        std::fs::write(&mock, "<h1>Mock</h1>").unwrap();
        let page = |url: String| KeptTab::Page {
            url,
            title: "Page".to_owned(),
        };
        let of_project = page("https://example.com/".to_owned());
        let of_parent = KeptTab::Terminal {
            title: "zsh".to_owned(),
        };
        let of_look = page(format!("file://{}", mock.display()));
        let owners = vec![None, Some(look), Some(key), Some(look)];
        daemon.act(ToDaemon::Tabs {
            folder: shop.clone(),
            tabs: KeptTabs {
                tabs: vec![
                    of_project.clone(),
                    of_look.clone(),
                    of_parent.clone(),
                    of_look,
                ],
                owners,
                shown: 3,
                ..KeptTabs::default()
            },
        });
        assert_eq!(daemon.stage_in(&shop).unwrap().tabs.len(), 4);

        // No window is there to close them: the chat's agent marks it
        // done as its turn ends.
        found_it(&mut daemon, &mut heard, &agents).await;
        assert_eq!(resolved(&daemon, look), Some(ResolvedBy::Agent));
        tidied(&mut daemon, &mut heard).await;

        let left = daemon.stage_in(&shop).unwrap();
        assert_eq!(left.tabs, [of_project.clone(), of_parent]);
        assert_eq!([left.owner(0), left.owner(1)], [None, Some(key)]);
        assert_eq!(left.shown, 1, "the tab before the one shown, which closed");
        assert!(!made.exists(), "a page of the chat keeps no worktree");

        // Opened again, the chat has none of them back.
        daemon.act(ToDaemon::Resolve {
            key: look,
            resolved: false,
        });
        assert_eq!(resolved(&daemon, look), None);
        assert_eq!(daemon.stage_in(&shop).unwrap(), left);

        // A chat the human archives is done too.
        daemon.archive(key, true);
        assert_eq!(daemon.stage_in(&shop).unwrap().tabs, [of_project]);
    });
}

#[test]
fn the_window_is_told_the_project_s_stage_for_a_chat_that_works_in_a_worktree() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
        let shop = home.join("shop");
        let terminal = KeptTab::Terminal {
            title: "zsh".to_owned(),
        };
        // What the worktree's stage had, before the project's held it.
        opens(&mut daemon, &made, vec![terminal.clone()], Some(look));

        assert_eq!(daemon.staged_in(daemon.slot(look).unwrap()), shop);
        let tabs = daemon.stage_in(&shop).unwrap();
        assert_eq!(tabs.tabs, [terminal]);
        assert_eq!(tabs.owner(0), Some(look));
    });
}

/// Has the window say that the stage of `folder` has `tabs` open, each
/// of the chat `key`, or of none.
fn opens(daemon: &mut Daemon, folder: &Path, tabs: Vec<KeptTab>, key: Option<u64>) {
    daemon.act(ToDaemon::Tabs {
        folder: folder.to_owned(),
        tabs: KeptTabs {
            owners: vec![key; tabs.len()],
            tabs,
            ..KeptTabs::default()
        },
    });
}

/// Has a subagent look in a worktree, as [`looks_in_a_worktree`]
/// does, and has its turn end and it marked done, so that Cox takes its worktree away;
/// answers its key and the worktree's folder, gone.
async fn looked_in_a_worktree_taken_away(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    home: &Path,
    key: u64,
) -> (u64, PathBuf) {
    let (number, made) = looks_in_a_worktree(daemon, heard, home, key).await;
    found_it(daemon, heard, agents).await;
    daemon.resolve(number, ResolvedBy::Human);
    tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
        while made.exists() || daemon.tidying_now() {
            match heard.recv().await {
                Some(event) => daemon.hear(event),
                None => panic!("the daemon's events ended"),
            }
        }
    })
    .await
    .expect("Cox took the worktree away");
    (number, made)
}

/// Opens, in the chat `key`, a subagent "Look" that works in a
/// worktree of `app` on the branch `look`; answers its key and the
/// worktree's folder.
async fn looks_in_a_worktree(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    home: &Path,
    key: u64,
) -> (u64, PathBuf) {
    let (answer, mut opened) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "look".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            within: Box::new(Within::Here {
                project: None,
                worktree: Some(worktrees::Asked {
                    directory: "app".to_owned(),
                    branch: Some("look".to_owned()),
                    from: None,
                }),
            }),
            brief: Box::default(),
            answer,
        },
    );
    made(daemon, heard).await;
    let number = keyed(daemon, opened.try_recv().unwrap().unwrap().number);
    let made = home
        .join("shop")
        .join(worktrees::WORKTREES)
        .join("app")
        .join("look");
    (number, made)
}

/// Has the agent that started last say it found it, and end its turn.
async fn found_it(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
) {
    tells(
        agents.0.borrow().last().unwrap(),
        [
            AgentEvent::ReplyText("Found it.".to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
    pump(daemon, heard).await;
}

/// The notes the chat `key` shows.
fn notes_of(daemon: &mut Daemon, key: u64) -> Vec<String> {
    daemon
        .chat(key)
        .unwrap()
        .conversation()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Note(note) | Entry::Aside(note) => Some(note.clone()),
            _ => None,
        })
        .collect()
}

/// Has the agent of the chat `key` continue its subagent "Look" with
/// `text`, as `agent_continue` does.
fn continue_look(daemon: &mut Daemon, key: u64, text: &str) -> Result<(i64, String), String> {
    let (answer, mut went_on) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::ContinueChat {
            subagent: Subagent::Title("Look".to_owned()),
            text: text.to_owned(),
            answer,
        },
    );
    went_on
        .try_recv()
        .unwrap()
        .map(|(number, name, _)| (number, name))
}

#[test]
fn a_subagent_continued_once_its_worktree_was_taken_away_has_it_made_again_first() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, made) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let kept = daemon.slot(number).unwrap().kept.unwrap().number();

        assert_eq!(
            continue_look(&mut daemon, key, "Go on."),
            Ok((kept, "Look".to_owned()))
        );

        assert!(made.exists(), "the worktree is made again");
        let app = home
            .join("shop")
            .join(crate::settings::DIRECTORIES)
            .join("app");
        let listed = worktrees::of(&app, &home.join("shop"));
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].branch.as_deref(), Some("look"));
        assert_eq!(listed[0].made_for, Some(kept), "Cox's again");
        assert_eq!(agents.0.borrow().last().unwrap().cwd, made);
        let notes = notes_of(&mut daemon, number);
        assert!(
            notes.iter().any(|note| note.starts_with(&format!(
                "Cox made the worktree this chat works in again, at {}, on its branch look, \
                     made again from its last commit ",
                made.display()
            ))),
            "{notes:?}"
        );
    });
}

#[test]
fn a_chat_whose_worktree_was_taken_away_starts_again_there_once_coxd_did() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, made) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let kept = daemon.slot(number).unwrap().kept;
        let store = Rc::clone(&daemon.store);
        drop(daemon);

        let (internal, _heard) = unbounded_channel();
        let spawns: Rc<dyn Spawns> = agents.clone();
        let mut after = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(&store),
            spawns,
            internal,
        );
        let look = after
            .chats
            .iter()
            .find(|slot| slot.kept == kept)
            .unwrap()
            .key;
        let row = after
            .slot(look)
            .unwrap()
            .row(&Talks::read(&after.spawns.agents(), &store));
        assert!(row.again, "it starts again, though its folder is gone");
        submit(&mut after, look);

        assert!(made.exists(), "the worktree is made again");
        assert_eq!(agents.0.borrow().last().unwrap().cwd, made);
        assert_eq!(
            after.chat(look).unwrap().conversation().state(),
            State::Busy
        );
    });
}

#[test]
fn a_chat_whose_worktree_was_taken_away_is_listed_as_taking_a_line() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, made) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let kept = daemon.slot(number).unwrap().kept;
        let store = Rc::clone(&daemon.store);
        drop(daemon);

        let (internal, _heard) = unbounded_channel();
        let spawns: Rc<dyn Spawns> = agents.clone();
        let after = Daemon::new(home.to_path_buf(), false, store, spawns, internal);
        let look = after.chats.iter().find(|slot| slot.kept == kept).unwrap();
        let row = after.row(look, &Talks::read(&after.spawns.agents(), &after.store));

        assert!(!made.exists());
        assert!(
            row.again,
            "a line sent makes its worktree again and starts its agent"
        );
    });
}

#[test]
fn the_phone_is_told_the_project_s_stage_of_a_chat_in_a_worktree_and_the_changes_where_it_works() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, made) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let shop = home.join("shop");
        let folder = |daemon: &mut Daemon| {
            let (answer, mut told) = oneshot::channel();
            daemon.hear(Internal::Folder {
                of: WhoseFolder::Chat(number),
                answer,
            });
            told.try_recv().unwrap()
        };
        let staged = |daemon: &mut Daemon| {
            let (answer, mut told) = oneshot::channel();
            daemon.hear(Internal::Tabs {
                of: WhoseFolder::Chat(number),
                answer,
            });
            told.try_recv().unwrap().map(|staged| staged.folder)
        };

        assert_eq!(folder(&mut daemon), Some(shop.clone()), "taken away");
        assert_eq!(staged(&mut daemon), Some(shop.clone()));

        std::fs::create_dir_all(&made).unwrap();
        assert_eq!(folder(&mut daemon), Some(made), "made again");
        assert_eq!(staged(&mut daemon), Some(shop), "the stage stays");
    });
}

#[test]
fn a_subagent_whose_worktree_cannot_be_made_again_does_not_start_and_says_why() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, made) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let app = home
            .join("shop")
            .join(crate::settings::DIRECTORIES)
            .join("app");
        std::fs::remove_dir_all(&app).unwrap();
        let started = agents.0.borrow().len();

        let refused = continue_look(&mut daemon, key, "Go on.").unwrap_err();

        assert_eq!(
            refused,
            "The subagent \"Look\" cannot start again: the worktree it works in is gone, and \
                 Cox cannot make it again: the project has no repository app in its directories."
        );
        assert!(!made.exists());
        assert_eq!(agents.0.borrow().len(), started, "no agent started");
        let notes = notes_of(&mut daemon, number);
        assert!(
            notes.iter().any(|note| note
                == &format!(
                    "The worktree this chat works in, at {}, is gone, and Cox cannot make it \
                         again, so its agent does not start: the project has no repository app \
                         in its directories.",
                    made.display()
                )),
            "{notes:?}"
        );
    });
}

#[test]
fn a_line_from_the_phone_to_a_chat_whose_agent_does_not_start_is_told_not_to_have_gone() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (number, _) =
            looked_in_a_worktree_taken_away(&mut daemon, &mut heard, &agents, &home, key).await;
        let app = home
            .join("shop")
            .join(crate::settings::DIRECTORIES)
            .join("app");
        std::fs::remove_dir_all(&app).unwrap();

        // The phone was answered that coxd has the line by now.
        daemon.hear(Internal::Act {
            message: ToDaemon::Submit {
                key: number,
                text: "And the cart?".to_owned(),
                attached: Vec::new(),
                step: None,
            },
        });

        let notes = notes_of(&mut daemon, number);
        assert_eq!(
            notes.last().map(String::as_str),
            Some("A line you sent did not go, as its agent does not run: And the cart?"),
            "{notes:?}"
        );
    });
}

/// The lines the agent `index` of those `agents` plays was sent since
/// last asked.
fn prompts_of(agents: &PlayedAgents, index: usize) -> Vec<String> {
    let mut agents = agents.0.borrow_mut();
    let mut prompts = Vec::new();
    while let Ok(command) = agents[index].commands.try_recv() {
        if let crate::agent::Command::Prompt(prompt) = command {
            prompts.push(prompt.text);
        }
    }
    prompts
}

/// Has the agent `index` of those `agents` plays end its turn, saying
/// `said`, if anything.
fn turn_ends(agents: &PlayedAgents, index: usize, said: Option<&str>) {
    let events = said
        .map(|said| AgentEvent::ReplyText(said.to_owned()))
        .into_iter()
        .chain([AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)]);
    tells(&agents.0.borrow()[index], events);
}

#[test]
fn a_subagent_whose_report_was_heard_as_it_went_on_by_itself_is_done_once_it_rests() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.prompts();
        tells(
            &opener.agent(Some(0)),
            [
                AgentEvent::ReplyText("Found it.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                AgentEvent::WentOn,
                AgentEvent::ReplyText("And the tests passed.".to_owned()),
            ],
        );
        opener.pump().await;

        assert_eq!(opener.prompts().len(), 1, "its report is told");
        assert_eq!(
            resolved(&opener.daemon, look),
            None,
            "it may go on by itself yet"
        );

        opener.daemon.rest_heard(Instant::now() + QUIET);

        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_subagent_done_that_the_human_reopens_stays_open() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

        opener.daemon.act(ToDaemon::Resolve {
            key: look,
            resolved: false,
        });
        opener.pump().await;
        opener.daemon.rest_heard(Instant::now() + QUIET);

        assert_eq!(resolved(&opener.daemon, look), None, "it is the human's");
    });
}

#[test]
fn a_subagent_done_that_is_sent_a_line_is_not_marked_done_under_its_turn() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

        assert!(opener.daemon.go_on(look, "Look again.", Reopens::Resumed));
        opener.daemon.rest_heard(Instant::now() + QUIET);

        assert_eq!(resolved(&opener.daemon, look), None, "its turn runs");
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), None, "at work");
    });
}

/// Has the daemon hear its events until Cox has looked what it may
/// take away of the chats done.
async fn tidied(daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>) {
    tokio::time::timeout(crate::testing::waits::GIVEN_UP, async {
        while daemon.tidying_now() {
            match heard.recv().await {
                Some(event) => daemon.hear(event),
                None => panic!("the daemon's events ended"),
            }
        }
    })
    .await
    .expect("Cox looked what it may take away");
    daemon.settle();
}

#[test]
fn an_agent_finds_a_subagent_by_its_title_among_its_own_or_by_its_number() {
    on_daemon(async {
        let opener = Opener::new(&["Look", "Fix", "Fix"]).await;
        let [look, fix, other_fix] = opener.subagents[..] else {
            panic!("{:?}", opener.subagents);
        };
        let find = |asking, subagent| opener.daemon.find_subagent(asking, &subagent);
        let title = |title: &str| Subagent::Title(title.to_owned());

        assert_eq!(
            find(opener.key, title("Look")),
            Ok((look, "Look".to_owned()))
        );
        assert_eq!(
            find(opener.key, Subagent::Number(opener.number(fix))),
            Ok((fix, "Fix".to_owned())),
            "the number still names it"
        );
        assert_eq!(
            find(opener.key, title("Fix")),
            Err(format!(
                "Several subagents of this chat are titled \"Fix\", with the numbers {} \
                     and {}: give agent_report the number of the one you mean as `chat`.",
                opener.number(fix),
                opener.number(other_fix)
            ))
        );
        assert_eq!(
            find(opener.key, title("Build")),
            Err(
                "No subagent of this chat is titled \"Build\". Its subagents go by \"Look\", \
                     \"Fix\", \"Fix\" now: give agent_report one of those, and name it so to the \
                     human."
                    .to_owned()
            )
        );
        assert_eq!(
            find(look, title("Fix")),
            Err("No subagent of this chat is titled \"Fix\": this chat opened none.".to_owned()),
            "a title names only a chat's own subagents"
        );
    });
}

#[test]
fn a_subagent_that_ends_while_its_opener_waits_starts_a_turn_of_the_opener_on_its_report() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();

        opener.ends(0, "Found it.");
        opener.pump().await;

        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
        assert!(prompts[0].contains("agent_report"), "{prompts:?}");
        assert_eq!(
            opener
                .daemon
                .chat(opener.key)
                .unwrap()
                .conversation()
                .state(),
            State::Busy
        );
        // agent_report still answers it, and nothing is told twice.
        let waited = opener.wait(0).await.unwrap().unwrap();
        assert_eq!(waited.said.as_deref(), Some("Found it."));
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(opener.prompts(), Vec::<String>::new());
    });
}

#[test]
fn an_opener_at_work_hears_a_subagent_s_report_once_its_turn_ends() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        assert_eq!(opener.prompts(), ["work"]);

        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(opener.prompts(), Vec::<String>::new(), "not into its turn");

        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
    });
}

#[test]
fn subagents_that_end_together_are_told_in_one_line() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look", "Fix"]).await;
        opener.prompts();

        opener.ends(0, "Found it.");
        opener.ends(1, "Fixed it.");
        opener.pump().await;

        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        let fixed = "The subagent \"Fix\" ended its turn. It last said:\n\nFixed it.";
        assert!(
            prompts[0].starts_with(&format!("{FOUND_IT}\n\n{fixed}")),
            "{prompts:?}"
        );
    });
}

#[test]
fn a_subagent_s_report_heard_with_agent_report_is_not_told() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let waited = opener.wait(0);

        opener.ends(0, "Found it.");
        opener.pump().await;

        assert_eq!(
            waited.await.unwrap().unwrap().said.as_deref(),
            Some("Found it.")
        );
        assert_eq!(opener.prompts(), Vec::<String>::new());
        // Asked again, it answers again.
        let again = opener.wait(0).await.unwrap().unwrap();
        assert_eq!(again.said.as_deref(), Some("Found it."));
    });
}

impl Opener {
    /// Has the chat's agent continue its subagent `subagent` with
    /// `text`, as `agent_continue` does.
    fn continues(&mut self, subagent: Subagent, text: &str) -> Result<(i64, String), String> {
        let (answer, mut went_on) = oneshot::channel();
        self.daemon.asked(
            self.key,
            ChatRequest::ContinueChat {
                subagent,
                text: text.to_owned(),
                answer,
            },
        );
        went_on
            .try_recv()
            .unwrap()
            .map(|(number, name, _)| (number, name))
    }

    /// Has the chat's agent stop its subagent `subagent`, for
    /// `reason`, as `agent_stop` does.
    fn stops(
        &mut self,
        subagent: Subagent,
        reason: Option<&str>,
    ) -> Result<(i64, String, Stopped), String> {
        let (answer, mut stopped) = oneshot::channel();
        self.daemon.asked(
            self.key,
            ChatRequest::StopChat {
                subagent,
                reason: reason.map(str::to_owned),
                answer,
            },
        );
        stopped.try_recv().unwrap()
    }

    /// Whether the agent `index` of all those played was asked to
    /// cancel its turn, among what it was sent since last asked.
    fn cancelled(&self, index: usize) -> bool {
        let mut agents = self.agents.0.borrow_mut();
        let mut cancelled = false;
        while let Ok(command) = agents[index].commands.try_recv() {
            cancelled |= matches!(command, crate::agent::Command::Cancel);
        }
        cancelled
    }

    /// The notes the chat `key` shows of who stopped it.
    fn notes(&mut self, key: u64) -> Vec<String> {
        self.daemon
            .chat(key)
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                cox_core::entry::Entry::Aside(note) if note.contains("stopped this chat") => {
                    Some(note.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// The lines the agent `index` of all those played was sent.
    fn prompts_of(&self, index: usize) -> Vec<String> {
        let mut agents = self.agents.0.borrow_mut();
        let mut prompts = Vec::new();
        while let Ok(command) = agents[index].commands.try_recv() {
            if let crate::agent::Command::Prompt(prompt) = command {
                prompts.push(prompt.text);
            }
        }
        prompts
    }
}

#[test]
fn a_subagent_cut_off_goes_on_in_its_own_chat_on_its_session_and_reports_to_its_opener() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        tells(
            &opener.agent(Some(0)),
            [
                AgentEvent::Opened {
                    id: "look-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::ReplyText("Half of it.".to_owned()),
                AgentEvent::Closed(Some("coxd went".to_owned())),
            ],
        );
        opener.pump().await;
        // The opener heard it was cut off, and its turn on that ended.
        opener.prompts();
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(opener.agents.0.borrow().len(), 2);

        assert_eq!(
            opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
            Ok((opener.number(look), "Look".to_owned()))
        );
        opener.pump().await;

        assert_eq!(
            opener.agents.0.borrow().len(),
            3,
            "the subagent's agent started again, in no new chat"
        );
        assert_eq!(opener.daemon.chats.len(), 2, "no chat opened");
        assert_eq!(
            opener.agent(Some(1)).resumes.as_deref(),
            Some("look-1"),
            "on its own session"
        );
        assert_eq!(opener.prompts_of(2), ["Go on."]);
        opener.ends(1, "All of it.");
        opener.pump().await;
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0]
                .starts_with("The subagent \"Look\" ended its turn. It last said:\n\nAll of it."),
            "{prompts:?}"
        );
    });
}

#[test]
fn a_chat_not_the_openers_own_is_not_continued() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];

        let (answer, mut went_on) = oneshot::channel();
        opener.daemon.asked(
            look,
            ChatRequest::ContinueChat {
                subagent: Subagent::Number(opener.number(opener.key)),
                text: "Go on.".to_owned(),
                answer,
            },
        );
        assert!(
            went_on.try_recv().unwrap().is_err(),
            "a subagent does not continue the chat that opened it"
        );
        assert_eq!(
            opener.continues(Subagent::Title("Fix".to_owned()), "Go on."),
            Err(
                "No subagent of this chat is titled \"Fix\". Its subagents go by \"Look\" \
                     now: give agent_continue one of those, and name it so to the human."
                    .to_owned()
            )
        );
    });
}

impl Opener {
    /// Has the chat's agent send its subagent `index` the line `text`,
    /// as `agent_continue` does, and answers how it took it.
    fn sends(&mut self, index: usize, text: &str) -> Result<Took, String> {
        let (answer, mut went_on) = oneshot::channel();
        let subagent = Subagent::Number(self.number(self.subagents[index]));
        let text = text.to_owned();
        self.daemon.asked(
            self.key,
            ChatRequest::ContinueChat {
                subagent,
                text,
                answer,
            },
        );
        match went_on.try_recv().unwrap()? {
            (_, _, Went::Sent(took)) => Ok(took),
            (_, _, went) => panic!("it went as to a chat of another's: {went:?}"),
        }
    }

    /// Has the agent of the subagent `index` say that it takes lines
    /// into its turns.
    fn steers(&self, index: usize) {
        tells(
            &self.agent(Some(index)),
            [AgentEvent::Opened {
                id: format!("session-{index}"),
                how: crate::agent::Opened::New,
                steers: true,
            }],
        );
    }

    /// The lines the agent of the subagent `index` was sent since last
    /// asked, each as its next line or into its turn.
    fn lines_of(&self, index: usize) -> Vec<Line> {
        let mut agents = self.agents.0.borrow_mut();
        std::iter::from_fn(|| agents[index + 1].commands.try_recv().ok())
            .filter_map(|command| match command {
                crate::agent::Command::Prompt(prompt) => Some(Line::Next(prompt.text)),
                crate::agent::Command::Steer(prompt) => Some(Line::Into(prompt.text)),
                _ => None,
            })
            .collect()
    }

    /// What the subagent `index` is to its opener: whose it is.
    fn report_of(&self, index: usize) -> Option<Report> {
        self.daemon
            .slot(self.subagents[index])
            .unwrap()
            .whose
            .report()
    }

    /// The entries of the conversation of the subagent `index`.
    fn entries_of(&mut self, index: usize) -> Vec<Entry> {
        let key = self.subagents[index];
        self.daemon
            .chat(key)
            .unwrap()
            .conversation()
            .entries()
            .to_vec()
    }
}

/// A line an agent was sent: as its next, or into the turn it takes.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Next(String),
    Into(String),
}

fn next(text: &str) -> Line {
    Line::Next(text.to_owned())
}

#[test]
fn a_line_for_a_subagent_at_work_goes_into_its_turn_and_one_report_comes() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.steers(0);
        opener.pump().await;
        opener.prompts();
        assert_eq!(opener.lines_of(0), [next("look")]);

        assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Steered));
        opener.pump().await;

        assert_eq!(
            opener.lines_of(0),
            [Line::Into("And the tests.".to_owned())]
        );
        let entries = opener.entries_of(0);
        assert!(
            entries.contains(&Entry::Cox("And the tests.".to_owned())),
            "kept as Cox's, not the human's: {entries:?}"
        );
        assert_eq!(opener.report_of(0), Some(Report::Working));
        assert_eq!(opener.prompts(), Vec::<String>::new(), "no report yet");

        // The agent side took the line, and the turn ends: one report.
        tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
        opener.ends(0, "Found it.");
        opener.pump().await;
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(prompts[0].starts_with(FOUND_IT), "{prompts:?}");
    });
}

#[test]
fn a_line_steered_as_the_turn_ended_starts_a_turn_and_no_report_comes_between() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.steers(0);
        opener.pump().await;
        opener.prompts();
        let waited = opener.wait(0);

        assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Steered));
        // The turn ended before the agent side heard the line.
        opener.ends(0, "Half of it.");
        opener.pump().await;

        assert_eq!(opener.prompts(), Vec::<String>::new(), "it goes on");
        assert_eq!(opener.report_of(0), Some(Report::Working));

        tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(
            waited.await.unwrap().unwrap().said.as_deref(),
            Some("Half of it.Found it."),
            "what waits hears the turn that took the line"
        );
        assert_eq!(opener.prompts(), Vec::<String>::new(), "heard already");
    });
}

#[test]
fn lines_for_a_subagent_whose_agent_takes_none_into_its_turn_go_in_order_once_it_ends() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        opener.lines_of(0);

        assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));
        assert_eq!(opener.sends(0, "Then the docs."), Ok(Took::Held));
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [], "not while the turn runs");
        let waited = opener.wait(0);

        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [next("And the tests.")]);
        assert_eq!(opener.prompts(), Vec::<String>::new(), "no report between");
        assert_eq!(opener.report_of(0), Some(Report::Working));

        opener.ends(0, "Tested it.");
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [next("Then the docs.")]);
        assert_eq!(opener.prompts(), Vec::<String>::new(), "no report between");

        opener.ends(0, "Wrote them.");
        opener.pump().await;
        assert_eq!(opener.lines_of(0), []);
        assert_eq!(
            waited.await.unwrap().unwrap().said.as_deref(),
            Some("Wrote them."),
            "what waits hears the turn that took the last line"
        );
        let entries = opener.entries_of(0);
        let told: Vec<&Entry> = entries
            .iter()
            .filter(|entry| matches!(entry, Entry::Cox(_)))
            .collect();
        assert_eq!(
            told,
            [
                &Entry::Cox("look".to_owned()),
                &Entry::Cox("And the tests.".to_owned()),
                &Entry::Cox("Then the docs.".to_owned()),
            ]
        );
    });
}

#[test]
fn a_line_for_a_subagent_at_work_in_the_background_goes_once_that_ended() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        opener.lines_of(0);
        let task = |running| {
            AgentEvent::Task(cox_acp::Task {
                id: "sleep".to_owned(),
                running,
                started: running,
                name: Some("sleep 120".to_owned()),
                description: None,
                kind: Some("shell".to_owned()),
            })
        };
        tells(&opener.agent(Some(0)), [task(true)]);
        opener.ends(0, "Started it.");
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 1, "it reported its turn");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;

        assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [], "not while the command runs");
        let waited = opener.wait(0);
        opener.pump().await;

        tells(&opener.agent(Some(0)), [task(false)]);
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [next("And the tests.")]);
        opener.daemon.hear(Internal::Settled {
            key: opener.subagents[0],
        });
        opener.pump().await;
        assert_eq!(
            opener.prompts(),
            Vec::<String>::new(),
            "it is at work again, so nothing is told of the background"
        );

        opener.ends(0, "Tested it.");
        opener.pump().await;
        assert_eq!(
            waited.await.unwrap().unwrap().said.as_deref(),
            Some("Tested it.")
        );
    });
}

#[test]
fn a_guest_at_work_takes_a_line_of_its_opener_s_into_its_turn_as_a_chat_here_does() {
    on_daemon(async {
        use cox_core::peer::Speaker;
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.lines_of(0);

        // An agent that takes no line into its turn: held by the guest.
        opener
            .daemon
            .guest_holds(look, &[("And the tests.", Speaker::Parent)]);
        opener.pump().await;
        assert_eq!(opener.lines_of(0), []);
        assert_eq!(opener.daemon.guest_held(look), ["And the tests."]);

        opener.steers(0);
        opener.pump().await;
        assert_eq!(
            opener.lines_of(0),
            [Line::Into("And the tests.".to_owned())]
        );
        assert_eq!(opener.daemon.guest_held(look), Vec::<String>::new());
        let entries = opener.entries_of(0);
        assert!(
            entries.contains(&Entry::Cox("And the tests.".to_owned())),
            "{entries:?}"
        );

        // A line of the human's waits for the turn to end, as before.
        opener
            .daemon
            .guest_holds(look, &[("Stop there.", Speaker::Human)]);
        opener.pump().await;
        assert_eq!(opener.lines_of(0), []);
        tells(&opener.agent(Some(0)), [AgentEvent::Steered]);
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [next("Stop there.")]);
    });
}

#[test]
fn a_line_a_guest_holds_for_its_background_work_is_being_done_until_it_goes() {
    on_daemon(async {
        use cox_core::peer::Speaker;
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.lines_of(0);
        let task = |running| {
            AgentEvent::Task(cox_acp::Task {
                id: "sleep".to_owned(),
                running,
                started: running,
                name: Some("sleep 120".to_owned()),
                description: None,
                kind: Some("shell".to_owned()),
            })
        };
        tells(&opener.agent(Some(0)), [task(true)]);
        opener.ends(0, "Started it.");
        opener.pump().await;

        opener
            .daemon
            .guest_holds(look, &[("And the tests.", Speaker::Parent)]);
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [], "not while the command runs");
        assert_eq!(opener.daemon.guest_held(look), Vec::<String>::new());
        assert_eq!(
            opener.daemon.guest_doing(look),
            1,
            "a coxd that stops now leaves it to be told of"
        );

        tells(&opener.agent(Some(0)), [task(false)]);
        opener.pump().await;
        opener.daemon.hear(Internal::Settled { key: look });
        opener.pump().await;
        assert_eq!(opener.lines_of(0), [next("And the tests.")]);
        assert_eq!(opener.daemon.guest_doing(look), 0);
    });
}

#[test]
fn a_line_for_a_copy_at_work_is_owed_its_machine_and_not_refused() {
    on_daemon(async {
        use cox_core::peer::{Order, Phase, Speaker};
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();
        store.keep_report(away.chat(), Some("working")).unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: there(Phase::Busy, 0),
        });
        daemon.settle();
        let opener = keyed(&daemon, parent.number());
        let copy = keyed(&daemon, away.chat().number());
        assert!(daemon.slot(copy).unwrap().at_work(Instant::now()));
        let before = store.owed(away).unwrap().len();

        let went = sends(
            &mut daemon,
            opener,
            Subagent::Number(away.chat().number()),
            "And the tests.",
        );

        assert!(
            matches!(&went, Ok((_, _, Went::Sent(Took::Owed(_))))),
            "this Cox reaches no machine here: {went:?}"
        );
        let owed = store.owed(away).unwrap();
        assert_eq!(owed.len(), before + 1);
        assert!(
            matches!(
                &owed.last().unwrap().1,
                Order::Line { text, from: Speaker::Parent, .. } if text == "And the tests."
            ),
            "its coxd steers or holds it: {owed:?}"
        );
        assert_eq!(took_away(peers::mirrors::Owed::Sent, true), Took::Away);
        assert_eq!(took_away(peers::mirrors::Owed::Sent, false), Took::Started);
    });
}

#[test]
fn a_subagent_that_asks_the_human_is_sent_nothing() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.steers(0);
        opener.pump().await;
        opener.lines_of(0);
        tells(&opener.agent(Some(0)), [asks_permission()]);
        opener.pump().await;

        assert_eq!(
            opener.sends(0, "And the tests."),
            Err(
                "The subagent \"Look\" waits for the human to answer: it goes on once they \
                     do. Get its report with agent_report, giving its title, then continue it."
                    .to_owned()
            )
        );
        assert_eq!(opener.lines_of(0), []);
        let entries = opener.entries_of(0);
        assert!(
            !entries.contains(&Entry::Cox("And the tests.".to_owned())),
            "{entries:?}"
        );
    });
}

#[test]
fn a_line_held_for_a_subagent_that_is_stopped_does_not_go_and_its_chat_says_so() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        opener.lines_of(0);
        assert_eq!(opener.sends(0, "And the tests."), Ok(Took::Held));

        opener
            .stops(Subagent::Title("Look".to_owned()), None)
            .unwrap();
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
        );
        opener.pump().await;

        assert_eq!(opener.lines_of(0), [], "it stays stopped");
        let entries = opener.entries_of(0);
        assert!(
            entries.contains(&Entry::Aside(
                "A line sent to this chat while it was at work did not go, as it was \
                     stopped: And the tests."
                    .to_owned()
            )),
            "{entries:?}"
        );
        let slot = opener.daemon.slot(opener.subagents[0]).unwrap();
        assert!(!slot.at_work(Instant::now()));
    });
}

#[test]
fn a_subagent_at_work_is_stopped_by_its_opener_and_goes_on_in_its_chat() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.prompts();
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::ReplyText("Half of it.".to_owned())],
        );
        opener.pump().await;

        assert_eq!(
            opener.stops(Subagent::Title("Look".to_owned()), Some("Wrong folder.")),
            Ok((opener.number(look), "Look".to_owned(), Stopped::Turn))
        );
        assert!(opener.cancelled(1), "its turn is cancelled");
        let opener_name = opener.daemon.slot(opener.key).unwrap().name.clone();
        assert_eq!(
            opener.notes(look),
            [format!(
                "The agent of \"{opener_name}\" stopped this chat: Wrong folder."
            )],
            "its chat shows the human who stopped it, and why"
        );
        let waited = opener.wait(0);
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
        );
        opener.pump().await;

        let waited = waited.await.unwrap().unwrap();
        assert_eq!(waited.reply.as_deref(), Some("Half of it."));
        assert_eq!(waited.said.as_deref(), Some("Stopped."));
        assert_eq!(
            opener.prompts(),
            Vec::<String>::new(),
            "heard as it stopped, so not told again"
        );
        assert!(opener.daemon.slot(look).is_some(), "its chat stays");
        assert_eq!(
            opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
            Ok((opener.number(look), "Look".to_owned()))
        );
        opener.pump().await;
        // Its report heard, it was done, its agent closed: it starts
        // again, in its own chat.
        assert_eq!(opener.daemon.chats.len(), 2, "no chat opened");
        let last = opener.agents.0.borrow().len() - 1;
        assert_eq!(opener.prompts_of(last), ["Go on."]);
    });
}

#[test]
fn a_subagent_waiting_for_the_human_is_stopped_and_its_question_goes() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        opener.pump().await;
        assert_eq!(opener.daemon.slot(look).unwrap().state, State::Asking);

        assert_eq!(
            opener.stops(Subagent::Number(opener.number(look)), None),
            Ok((opener.number(look), "Look".to_owned(), Stopped::Turn))
        );
        assert!(opener.cancelled(1), "which answers its question too");
        let opener_name = opener.daemon.slot(opener.key).unwrap().name.clone();
        assert_eq!(
            opener.notes(look),
            [format!("The agent of \"{opener_name}\" stopped this chat.")]
        );
        assert_eq!(
            opener.stops(Subagent::Number(opener.number(look)), None),
            Ok((opener.number(look), "Look".to_owned(), Stopped::Turn)),
            "stopping, it is the turn that stops still"
        );
    });
}

#[test]
fn a_subagent_not_at_work_or_not_the_openers_own_or_the_humans_is_not_stopped() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];

        let (answer, mut stopped) = oneshot::channel();
        opener.daemon.asked(
            look,
            ChatRequest::StopChat {
                subagent: Subagent::Number(opener.number(opener.key)),
                reason: None,
                answer,
            },
        );
        assert!(
            stopped.try_recv().unwrap().is_err(),
            "a subagent does not stop the chat that opened it"
        );
        assert_eq!(
            opener.stops(Subagent::Title("Fix".to_owned()), None),
            Err(
                "No subagent of this chat is titled \"Fix\". Its subagents go by \"Look\" \
                     now: give agent_stop one of those, and name it so to the human."
                    .to_owned()
            )
        );

        opener.daemon.slot_mut(look).unwrap().whose = Whose::Human;
        assert_eq!(
            opener.stops(Subagent::Title("Look".to_owned()), None),
            Err(
                "The human took the subagent \"Look\" over, so it is theirs to stop: ask \
                     them to."
                    .to_owned()
            )
        );
        assert!(!opener.cancelled(1), "nothing was stopped");

        opener.ends(0, "Found it.");
        opener.pump().await;
        opener.daemon.slot_mut(look).unwrap().whose = Whose::opened(Some(opener.key));
        assert_eq!(
            opener.stops(Subagent::Title("Look".to_owned()), Some("Enough.")),
            Ok((opener.number(look), "Look".to_owned(), Stopped::Nothing))
        );
        assert!(!opener.cancelled(1));
        assert_eq!(opener.notes(look), Vec::<String>::new(), "nothing to show");
    });
}

#[test]
fn what_a_subagent_runs_in_the_background_is_stopped_with_its_agent_to_start_again() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::Task(cox_acp::Task {
                id: "sleep".to_owned(),
                running: true,
                started: true,
                name: Some("sleep 120".to_owned()),
                description: Some("sleep 120".to_owned()),
                kind: Some("shell".to_owned()),
            })],
        );
        opener.ends(0, "Started it.");
        opener.pump().await;
        assert!(runs(&mut opener.daemon, look));

        assert_eq!(
            opener.stops(Subagent::Title("Look".to_owned()), None),
            Ok((opener.number(look), "Look".to_owned(), Stopped::Background))
        );
        assert!(!runs(&mut opener.daemon, look), "its agent is ended");
        opener.pump().await;
        let waited = opener.wait(0).await.unwrap().unwrap();
        assert_eq!(waited.background, [], "nothing runs");
        assert_eq!(waited.reply.as_deref(), Some("Started it."));

        assert_eq!(
            opener.continues(Subagent::Title("Look".to_owned()), "Go on."),
            Ok((opener.number(look), "Look".to_owned()))
        );
        opener.pump().await;
        assert_eq!(opener.agents.0.borrow().len(), 3, "started again");
        assert_eq!(opener.prompts_of(2), ["Go on."]);
    });
}

#[test]
fn an_archived_subagent_comes_back_under_its_opener_to_go_on() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        let look = opener.subagents[0];
        opener.ends(0, "Found it.");
        opener.pump().await;
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        opener.daemon.archive(look, true);
        opener.pump().await;
        assert!(opener.daemon.chats.iter().all(|slot| slot.key != look));

        assert_eq!(
            opener.continues(Subagent::Title("Look".to_owned()), "Look again."),
            Ok((opener.number(look), "Look".to_owned()))
        );

        assert!(opener.daemon.chats.iter().any(|slot| slot.key == look));
        assert!(
            !opener.daemon.reveals.contains(&look),
            "it does not take the human's eye"
        );
        opener.pump().await;
        let last = opener.agents.0.borrow().len() - 1;
        assert_eq!(last, 2, "done, its agent closed, and starts again");
        assert_eq!(opener.prompts_of(last), ["Look again."]);
    });
}

#[test]
fn a_subagent_at_work_in_the_background_is_told_so_and_again_once_that_settled() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let number = opener.subagents[0];
        let task = |running, name: Option<&str>| {
            AgentEvent::Task(cox_acp::Task {
                id: "sleep".to_owned(),
                running,
                started: running,
                name: name.map(str::to_owned),
                description: name.map(str::to_owned),
                kind: name.map(|_| "shell".to_owned()),
            })
        };
        tells(&opener.agent(Some(0)), [task(true, Some("sleep 120"))]);
        opener.ends(0, "Started it.");
        opener.pump().await;

        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0].starts_with(
                "The subagent \"Look\" ended its turn, but still works in the background: \
                     the background command \"sleep 120\". Cox tells you once that ends; to stop \
                     it, call agent_stop, giving its title. It last said:\n\nStarted it."
            ),
            "{prompts:?}"
        );
        let listed = opener.daemon.listed.clone().unwrap();
        let row = listed.chats.iter().find(|row| row.key == number).unwrap();
        assert_eq!(row.state, State::Idle);
        assert_eq!(
            row.background,
            [wire::Background {
                kind: wire::BackgroundKind::Command,
                name: "sleep 120".to_owned(),
                description: None,
            }]
        );
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;

        tells(&opener.agent(Some(0)), [task(false, None)]);
        opener.pump().await;
        assert_eq!(
            opener.prompts(),
            Vec::<String>::new(),
            "not until it settled"
        );
        let listed = opener.daemon.listed.clone().unwrap();
        let row = listed.chats.iter().find(|row| row.key == number).unwrap();
        assert_eq!(row.background, []);

        opener.daemon.hear(Internal::Settled { key: number });
        opener.pump().await;
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0].starts_with(
                "The subagent \"Look\" is done with what it ran in the background. It last \
                     said:\n\nStarted it."
            ),
            "{prompts:?}"
        );
        // It is told once.
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.daemon.hear(Internal::Settled { key: number });
        opener.pump().await;
        assert_eq!(opener.prompts(), Vec::<String>::new());
    });
}

#[test]
fn a_subagent_that_asks_the_human_is_told_as_asking() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();

        tells(
            &opener.agent(Some(0)),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        opener.pump().await;

        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0]
                .starts_with("The subagent \"Look\" waits for the human to answer: rm -rf build."),
            "{prompts:?}"
        );
    });
}

#[test]
fn archiving_the_opener_leaves_a_subagent_s_unheard_report_unread_for_the_human() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look", "Fix"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        opener.ends(0, "Found it.");
        opener.pump().await;
        let unread = |opener: &Opener| -> Vec<bool> {
            opener
                .subagents
                .iter()
                .map(|&key| opener.daemon.slot(key).unwrap().unread)
                .collect()
        };
        assert_eq!(unread(&opener), [false, false], "the agent's to hear");

        opener.daemon.act(ToDaemon::Archive {
            key: opener.key,
            archived: true,
        });
        opener.pump().await;
        assert_eq!(unread(&opener), [true, false], "the human's now");

        // The one at work waits for the human once it ends, and the
        // archived chat's agent hears of neither.
        opener.ends(1, "Fixed it.");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(unread(&opener), [true, true]);
        assert_eq!(opener.prompts(), ["work"]);
    });
}

#[test]
fn ci_that_ends_on_a_subagent_s_pull_request_is_told_once_to_the_human_and_the_opener() {
    use crate::project::github::{Check, CheckState, Pull, PullState, Status};
    on_daemon(async {
        let mut opener = Opener::new(&["Ship"]).await;
        let (window, mut told) = unbounded_channel();
        opener.daemon.window = Some(window);
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        tells(
            &opener.agent(Some(0)),
            [AgentEvent::ToolCall {
                id: "create".to_owned(),
                title: Some("git push -u origin b && gh pr create --draft --fill".to_owned()),
                kind: Some(cox_acp::ToolKind::Execute),
                content: Some(vec![cox_core::entry::Content::Text(
                    "https://github.com/tennashi/cox/pull/423\n".to_owned(),
                )]),
                result: Some(ToolCallResult::Completed),
            }],
        );
        opener.ends(0, "Opened the pull request.");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 2, "the line, then the report");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;

        let pull = Pull {
            repo: "tennashi/cox".to_owned(),
            number: 423,
        };
        let now = Instant::now();
        assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
        assert_eq!(opener.daemon.due_pulls(now), [], "read once at a time");
        let status = |state| Status {
            title: "Ship it".to_owned(),
            state: PullState::Draft,
            head: "a".to_owned(),
            checks: vec![Check {
                name: "ci (macos-latest)".to_owned(),
                state,
                link: None,
                ended: None,
            }],
            times: crate::project::github::Times::default(),
            review: None,
            mergeable: crate::project::github::Mergeable::Unknown,
            size: None,
        };
        for state in [CheckState::Pending, CheckState::Failed, CheckState::Failed] {
            opener.daemon.pulled(&pull, Ok(status(state)), now);
            opener.pump().await;
        }

        let mut news = Vec::new();
        while let Ok(message) = told.try_recv() {
            if let FromDaemon::News { key, body, .. } = message {
                news.push((key, body));
            }
        }
        let ship = opener.subagents[0];
        let ci: Vec<_> = news
            .iter()
            .filter(|(_, body)| body.starts_with("CI"))
            .collect();
        assert_eq!(ci, [&(ship, "CI failed on #423 Ship it".to_owned())]);
        let row = |opener: &Opener| {
            let slot = opener.daemon.slot(ship).unwrap();
            opener.daemon.pull_rows(&slot.pulls)
        };
        // Done once its report reached its opener, it stays so, and
        // waits for no one: its project holds how CI ended.
        assert_eq!(resolved(&opener.daemon, ship), Some(ResolvedBy::Agent));
        assert_eq!(row(&opener)[0].unseen, None);
        assert!(!row(&opener)[0].waits_on_ci());
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
                prompts[0].contains(
                    "CI failed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\"). Failed: ci (macos-latest)."
                ),
                "{}",
                prompts[0]
            );
    });
}

/// What an agent tells as it opens a pull request with `gh pr create`
/// in a command that cut what `gh` printed, its address too.
fn opens_cut() -> AgentEvent {
    AgentEvent::ToolCall {
        id: "create".to_owned(),
        title: Some(
            "git push -u origin ship && gh pr create --draft --fill 2>&1 | tail -3".to_owned(),
        ),
        kind: Some(cox_acp::ToolKind::Execute),
        content: Some(vec![cox_core::entry::Content::Text(
            "Warning: 1 uncommitted change\n\n\
                 Creating pull request for ship into main in tennashi/cox\n"
                .to_owned(),
        )]),
        result: Some(ToolCallResult::Completed),
    }
}

/// A chat of the project in `home/shop` (see [`shop_with_app`]), whose
/// repository `app` is `tennashi/cox` on GitHub, whose agent ran the
/// subagent "Ship" in the background, in a worktree of `app` on the
/// branch `ship` if `worktree`, or else in the project's folder; and
/// the project.
async fn shop_that_ships(worktree: bool) -> (Opener, ProjectId) {
    let home = TempDir::new();
    let agents = Rc::new(PlayedAgents::default());
    let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
    let (answer, mut number) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "ship it".to_owned(),
            title: Some("Ship".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            within: Box::new(Within::Here {
                project: None,
                worktree: worktree.then(|| worktrees::Asked {
                    directory: "app".to_owned(),
                    branch: Some("ship".to_owned()),
                    from: None,
                }),
            }),
            brief: Box::default(),
            answer,
        },
    );
    made(&mut daemon, &mut heard).await;
    let ship = keyed(&daemon, number.try_recv().unwrap().unwrap().number);
    let app = worktrees::directory_of(&home.join("shop"), "app");
    let origin = "https://github.com/tennashi/cox.git";
    crate::testing::run_git(&app, &["remote", "add", "origin", origin]).unwrap();
    let project = daemon.projects[daemon.slot(key).unwrap().project]
        .id
        .unwrap();
    let mut opener = Opener {
        daemon,
        heard,
        agents,
        key,
        subagents: vec![ship],
        home,
    };
    opener.pump().await;
    (opener, project)
}

/// The pull requests the projects hold, each by its number with the
/// chat that opened it, by its key.
fn authors(daemon: &Daemon) -> Vec<(u64, Option<u64>)> {
    daemon
        .project_pulls()
        .into_iter()
        .map(|held| (held.pull.number, held.author))
        .collect()
}

/// The pull requests kept, each by its number with whether a chat is
/// kept as the one that opened it.
fn kept_authors(daemon: &Daemon) -> Vec<(u64, bool)> {
    daemon
        .store
        .pulls::<crate::project::github::Status>(0)
        .unwrap()
        .into_iter()
        .map(|kept| (kept.number, kept.author.is_some()))
        .collect()
}

#[test]
fn a_subagent_s_pull_request_found_on_github_alone_is_its_by_its_branch_and_its_ci_is_told() {
    use crate::project::github::{CheckState, Pull};
    on_daemon(async {
        let (mut opener, project) = shop_that_ships(true).await;
        let (window, mut told) = unbounded_channel();
        opener.daemon.window = Some(window);
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        tells(&opener.agent(Some(0)), [opens_cut()]);
        opener.ends(0, "Opened the pull request.");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 2, "the line, then the report");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;

        // Its command printed no address: the chat is not seen to open
        // it.
        let now = Instant::now();
        assert_eq!(opener.daemon.due_pulls(now), []);

        // `gh` lists it, with one the human opened by hand, on a
        // branch no chat is on.
        let (pull, status) = pull_423();
        let by_hand = Pull {
            repo: pull.repo.clone(),
            number: 500,
        };
        let ship = opener.subagents[0];
        let kept = opener.daemon.slot(ship).unwrap().kept.unwrap().number();
        let listings = opener.daemon.due_listings(now);
        let [(listed, folders)] = &listings[..] else {
            panic!("{listings:?}");
        };
        assert_eq!(*listed, project);
        let (folder, chats) = opener.daemon.works_in(project);
        let on = pulls::chats_on(&folder, folders, &chats);
        assert_eq!(
            on,
            [(
                pull.repo.clone(),
                HashMap::from([("ship".to_owned(), vec![kept])])
            )]
        );
        let found = |pull: &Pull, head: &str| pulls::Found {
            pull: pull.clone(),
            head: head.to_owned(),
            on: on[0].1.get(head).cloned().unwrap_or_default(),
        };
        let read = vec![(
            pull.repo.clone(),
            Ok(vec![found(&pull, "ship"), found(&by_hand, "by-hand")]),
        )];
        opener.daemon.listed(project, read, now);
        assert_eq!(authors(&opener.daemon), [(423, Some(ship)), (500, None)]);
        assert_eq!(kept_authors(&opener.daemon), [(423, true), (500, false)]);

        // CI ends on both: of the subagent's, the human and the
        // opener hear once; of the other, no one.
        assert_eq!(
            opener.daemon.due_pulls(now),
            [pull.clone(), by_hand.clone()]
        );
        for state in [CheckState::Pending, CheckState::Passed, CheckState::Passed] {
            for pull in [&pull, &by_hand] {
                opener.daemon.pulled(pull, Ok(status(state)), now);
            }
            opener.pump().await;
        }
        let mut ci = Vec::new();
        while let Ok(message) = told.try_recv() {
            if let FromDaemon::News { key, body, .. } = message
                && body.starts_with("CI")
            {
                ci.push((key, body));
            }
        }
        assert_eq!(ci, [(ship, "CI passed on #423 Ship it".to_owned())]);
        let prompts = opener.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0].contains(
                "CI passed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\")."
            ),
            "{}",
            prompts[0]
        );
        assert!(!prompts[0].contains("pull/500"), "{}", prompts[0]);
    });
}

#[test]
fn a_pull_request_on_a_branch_two_chats_are_on_is_neither_s_until_one_is_seen_to_open_it() {
    on_daemon(async {
        let (mut opener, project) = shop_that_ships(false).await;
        let ship = opener.subagents[0];
        let kept = |opener: &Opener, key| opener.daemon.slot(key).unwrap().kept.unwrap().number();
        let (pull, _) = pull_423();
        let read = |opener: &Opener, head: &str| {
            vec![(
                pull.repo.clone(),
                Ok(vec![pulls::Found {
                    pull: pull.clone(),
                    head: head.to_owned(),
                    on: vec![kept(opener, opener.key), kept(opener, ship)],
                }]),
            )]
        };
        let now = Instant::now();

        // Both are on its branch, and neither ran `gh pr create`: Cox
        // does not guess.
        opener.daemon.listed(project, read(&opener, "ship"), now);
        assert_eq!(authors(&opener.daemon), [(423, None)]);
        assert_eq!(kept_authors(&opener.daemon), [(423, false)]);

        // One ran it, in a command that cut its address: listed
        // again, the pull request it holds already is that chat's.
        tells(&opener.agent(Some(0)), [opens_cut()]);
        opener.pump().await;
        assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
        opener.daemon.listed(project, read(&opener, "ship"), now);
        assert_eq!(authors(&opener.daemon), [(423, Some(ship))]);
        assert_eq!(kept_authors(&opener.daemon), [(423, true)]);
    });
}

#[test]
fn a_pull_request_on_a_branch_no_chat_is_on_is_the_chat_s_that_named_it_as_its_head() {
    on_daemon(async {
        let (mut opener, project) = shop_that_ships(false).await;
        let ship = opener.subagents[0];
        let (pull, _) = pull_423();
        let read = |head: &str| {
            vec![(
                pull.repo.clone(),
                Ok(vec![pulls::Found {
                    pull: pull.clone(),
                    head: head.to_owned(),
                    on: Vec::new(),
                }]),
            )]
        };
        let mut create = opens_cut();
        if let AgentEvent::ToolCall { title, .. } = &mut create {
            *title = Some("gh pr create --fill --head tennashi:ship | tail -1".to_owned());
        }
        tells(&opener.agent(Some(0)), [create]);
        opener.pump().await;
        let now = Instant::now();

        // Another branch than the one it named is not its.
        opener.daemon.listed(project, read("other"), now);
        assert_eq!(authors(&opener.daemon), [(423, None)]);

        opener.daemon.listed(project, read("ship"), now);
        assert_eq!(authors(&opener.daemon), [(423, Some(ship))]);
    });
}

/// What the agent tells as it opens the pull request #423 with
/// `gh pr create`.
fn opens_423() -> AgentEvent {
    AgentEvent::ToolCall {
        id: "create".to_owned(),
        title: Some("git push -u origin b && gh pr create --draft --fill".to_owned()),
        kind: Some(cox_acp::ToolKind::Execute),
        content: Some(vec![cox_core::entry::Content::Text(
            "https://github.com/tennashi/cox/pull/423\n".to_owned(),
        )]),
        result: Some(ToolCallResult::Completed),
    }
}

/// The pull request #423, and how it stands with its one check as
/// `state`.
fn pull_423() -> (
    crate::project::github::Pull,
    impl Fn(crate::project::github::CheckState) -> crate::project::github::Status,
) {
    use crate::project::github::{Check, Pull, PullState, Status};
    let pull = Pull {
        repo: "tennashi/cox".to_owned(),
        number: 423,
    };
    let status = |state| Status {
        title: "Ship it".to_owned(),
        state: PullState::Draft,
        head: "a".to_owned(),
        checks: vec![Check {
            name: "ci (macos-latest)".to_owned(),
            state,
            link: Some("https://github.com/tennashi/cox/actions/runs/1/job/2".to_owned()),
            ended: None,
        }],
        times: crate::project::github::Times::default(),
        review: None,
        mergeable: crate::project::github::Mergeable::Unknown,
        size: None,
    };
    (pull, status)
}

/// What the agent of a chat of the human's is told once CI failed on
/// #423.
const FAILED_ON_423: &str = "CI failed on the pull request this chat opened, #423 \
        \"Ship it\", https://github.com/tennashi/cox/pull/423. Failed: ci (macos-latest), \
        https://github.com/tennashi/cox/actions/runs/1/job/2.\n\nCox tells you this unasked, \
        once CI ends. Go on with what it leaves you to do: if the human asked you to merge it \
        once CI passes, merge it; if a check failed, find why and fix it. Tell the human what \
        you did.";

#[test]
fn the_agent_of_a_chat_of_the_human_s_is_told_once_each_time_ci_ends_and_goes_on() {
    use crate::project::github::CheckState;
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [
                opens_423(),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        chat.pump().await;
        assert_eq!(chat.prompts(), ["work"]);

        let (pull, status) = pull_423();
        let now = Instant::now();
        assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
        for state in [CheckState::Pending, CheckState::Failed, CheckState::Failed] {
            chat.daemon.pulled(&pull, Ok(status(state)), now);
            chat.pump().await;
        }
        assert_eq!(
            chat.prompts(),
            [FAILED_ON_423],
            "one line, which starts a turn"
        );
        assert_eq!(
            holds_423(&chat.daemon),
            (Some(CheckState::Failed), Some(chat.key))
        );
        assert_eq!(
            chat.daemon.chat(chat.key).unwrap().conversation().state(),
            State::Busy
        );

        tells(
            &chat.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        chat.pump().await;
        assert_eq!(chat.prompts(), Vec::<String>::new(), "told once");

        for state in [CheckState::Pending, CheckState::Passed, CheckState::Passed] {
            chat.daemon.pulled(&pull, Ok(status(state)), now);
            chat.pump().await;
        }
        let prompts = chat.prompts();
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0].starts_with(
                "CI passed on the pull request this chat opened, #423 \"Ship it\", \
                     https://github.com/tennashi/cox/pull/423.\n\n"
            ),
            "{}",
            prompts[0]
        );
    });
}

#[test]
fn the_agent_of_a_chat_of_the_human_s_at_work_is_told_ci_ended_once_its_turn_ends() {
    use crate::project::github::CheckState;
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(&chat.agent(None), [opens_423()]);
        chat.pump().await;
        assert_eq!(chat.prompts(), ["work"]);

        let (pull, status) = pull_423();
        let now = Instant::now();
        chat.daemon.due_pulls(now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Failed)), now);
        chat.pump().await;
        assert_eq!(
            chat.prompts(),
            Vec::<String>::new(),
            "not while its turn runs"
        );

        tells(
            &chat.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        chat.pump().await;
        assert_eq!(chat.prompts(), [FAILED_ON_423]);
    });
}

#[test]
fn an_archived_chat_of_the_human_s_is_not_told_ci_ended() {
    use crate::project::github::CheckState;
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [
                opens_423(),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        chat.pump().await;
        chat.prompts();
        let (pull, status) = pull_423();
        let now = Instant::now();
        chat.daemon.due_pulls(now);
        chat.daemon.act(ToDaemon::Archive {
            key: chat.key,
            archived: true,
        });

        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Failed)), now);
        chat.pump().await;
        assert_eq!(chat.prompts(), Vec::<String>::new());
    });
}

#[test]
fn an_agent_that_waits_for_a_subagent_s_report_hears_how_ci_ended_with_it() {
    use crate::project::github::CheckState;
    on_daemon(async {
        let mut opener = Opener::new(&["Ship"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        tells(&opener.agent(Some(0)), [opens_423()]);
        opener.ends(0, "Opened the pull request.");
        opener.pump().await;
        let mut waited = opener.wait(0);
        assert_eq!(waited.try_recv().unwrap().unwrap().ci, Vec::<String>::new());

        let (pull, status) = pull_423();
        let now = Instant::now();
        opener.daemon.due_pulls(now);
        opener
            .daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        opener
            .daemon
            .pulled(&pull, Ok(status(CheckState::Failed)), now);
        opener.pump().await;
        let mut waited = opener.wait(0);
        assert_eq!(
            waited.try_recv().unwrap().unwrap().ci,
            ["CI failed on the pull request it opened, \
                     https://github.com/tennashi/cox/pull/423 (\"Ship it\"). Failed: ci \
                     (macos-latest), https://github.com/tennashi/cox/actions/runs/1/job/2."]
        );

        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(
            opener.prompts(),
            ["work"],
            "heard already, so not told again"
        );
    });
}

/// When the chat `key` was marked done, and by whom, while it is.
fn resolved(daemon: &Daemon, key: u64) -> Option<ResolvedBy> {
    daemon
        .slot(key)
        .unwrap()
        .resolved
        .map(|resolved| resolved.by)
}

/// Whether the agent of the chat `key` runs.
fn runs(daemon: &mut Daemon, key: u64) -> bool {
    daemon.chat(key).unwrap().is_open()
}

/// The lines the last agent started was sent.
fn last_prompts(agents: &PlayedAgents) -> Vec<String> {
    let mut agents = agents.0.borrow_mut();
    let last = agents.last_mut().unwrap();
    let mut prompts = Vec::new();
    while let Ok(command) = last.commands.try_recv() {
        if let crate::agent::Command::Prompt(prompt) = command {
            prompts.push(prompt.text);
        }
    }
    prompts
}

#[test]
fn the_chat_shown_last_of_each_project_and_the_project_chosen_last_are_listed_past_a_restart() {
    let home = TempDir::new();
    let (store, older) = one_chat(&home);
    let project = kept_chat(&store, older).project;
    store.add_chat(project, "Newer").unwrap();
    let own = store.add_chat(None, "Own").unwrap();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let (older_key, own_key) = (key_of(&mut daemon, older), key_of(&mut daemon, own));
    daemon.act(ToDaemon::Shown {
        key: Some(older_key),
        project: 1,
    });
    daemon.act(ToDaemon::Shown {
        key: Some(own_key),
        project: 0,
    });

    let listed = |daemon: &mut Daemon| {
        daemon.listed = None;
        daemon.tell_listing();
        let listing = daemon.listed.clone().unwrap();
        let lasts: Vec<_> = listing
            .projects
            .iter()
            .map(|project| project.last)
            .collect();
        (lasts, listing.chosen)
    };
    let (mut again, _told) = daemon_of(&store, &home);
    let (older_again, own_again) = (key_of(&mut again, older), key_of(&mut again, own));
    assert_eq!(
        listed(&mut again),
        (vec![Some(own_again), Some(older_again)], 0),
        "Cox's own chosen last, each project with the chat of it shown last"
    );

    // The project chosen with no chat shown keeps the chat of it shown
    // before.
    again.act(ToDaemon::Shown {
        key: None,
        project: 1,
    });
    let (mut third, _told) = daemon_of(&store, &home);
    let (older_third, own_third) = (key_of(&mut third, older), key_of(&mut third, own));
    assert_eq!(
        listed(&mut third),
        (vec![Some(own_third), Some(older_third)], 1)
    );
}

#[test]
fn a_chat_listed_tells_when_it_last_moved() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let kept = kept_chat(&store, chat).active;
    daemon.listed = None;
    daemon.tell_listing();
    let listing = daemon.listed.clone().unwrap();
    assert_eq!(listing.chats[0].key, key);
    assert_eq!(
        listing.chats[0].active, kept,
        "as kept, before a turn moved it"
    );
}

#[test]
fn the_chats_told_leave_out_those_marked_done_and_say_how_many() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let project = daemon.slot(key).unwrap().project;

    daemon.act(ToDaemon::Resolve {
        key,
        resolved: true,
    });
    assert_eq!(
        daemon.chats_told(project, None),
        [
            "- and 1 chat marked done, left out here; read_chat and resolve_chat still take \
              its number"
        ]
    );

    daemon.act(ToDaemon::Resolve {
        key,
        resolved: false,
    });
    assert_eq!(
        daemon.chats_told(project, None),
        [format!("- chat {}: \"Chat\", closed", chat.number())],
        "reopened, it is told again"
    );
}

#[test]
fn chats_marked_done_do_not_push_older_chats_out_of_those_told() {
    let home = TempDir::new();
    let (store, _) = one_chat(&home);
    let folder = store.project(&home, "Project").unwrap();
    let open: Vec<ChatId> = (1..CHATS_TOLD)
        .map(|n| store.add_chat(Some(folder), &format!("Open {n}")).unwrap())
        .collect();
    let done: Vec<ChatId> = (0..CHATS_TOLD)
        .map(|n| store.add_chat(Some(folder), &format!("Done {n}")).unwrap())
        .collect();
    let (mut daemon, _told) = daemon_of(&store, &home);
    for &chat in &done {
        let key = key_of(&mut daemon, chat);
        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });
    }
    let first = key_of(&mut daemon, open[0]);
    let project = daemon.slot(first).unwrap().project;

    let told = daemon.chats_told(project, None);

    assert_eq!(told.len(), CHATS_TOLD + 1, "{told:#?}");
    assert!(
        told.iter().any(|line| line.contains("\"Chat\"")),
        "the oldest"
    );
    assert!(!told.iter().any(|line| line.contains("\"Done ")));
    assert_eq!(
        told.last().unwrap(),
        &format!(
            "- and {CHATS_TOLD} chats marked done, left out here; read_chat and \
                 resolve_chat still take their numbers"
        )
    );
}

#[test]
fn a_chat_whose_turn_hit_a_limit_is_cut_off_until_a_turn_ends_as_turns_do() {
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        let cut_off = |chat: &Opener| chat.daemon.slot(chat.key).unwrap().cut_off();
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [AgentEvent::TurnLimited("You've hit your limit".to_owned())],
        );
        chat.pump().await;
        let cut = cut_off(&chat).expect("cut off");
        assert_eq!(cut.how, cox_core::store::Ended::Limited);
        assert_eq!(cut.why.as_deref(), Some("You've hit your limit"));

        // At work again, it is not cut off; nor once the turn is done.
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        assert_eq!(cut_off(&chat), None, "at work");
        tells(
            &chat.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        chat.pump().await;
        assert_eq!(cut_off(&chat), None, "done");

        // Stopped, it is stopped, not cut off.
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
        );
        chat.pump().await;
        assert_eq!(cut_off(&chat), None, "stopped");
    });
}

#[test]
fn a_chat_cut_off_before_coxd_started_is_cut_off_until_marked_done() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    store
        .keep_turn_end(
            chat,
            &TurnEnd {
                at: 10,
                how: cox_core::store::Ended::Failed,
                why: Some("lost".to_owned()),
            },
        )
        .unwrap();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
    assert_eq!(cut.why.as_deref(), Some("lost"));

    daemon.act(ToDaemon::Resolve {
        key,
        resolved: true,
    });
    assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "marked done");
}

/// Has coxd start again on what `store` keeps, once the last went: a
/// daemon of it, which has the chats that coxd went under go on, as it
/// does as it serves (see [`Daemon::resume_cut_off`]).
async fn resumed_again(
    home: &Path,
    agents: &Rc<PlayedAgents>,
    store: &Rc<Store>,
) -> (Daemon, UnboundedReceiver<Internal>) {
    let (mut daemon, mut heard) = played_daemon_of(home, agents, store);
    daemon.resume_cut_off();
    pump(&mut daemon, &mut heard).await;
    (daemon, heard)
}

/// Opens a chat whose agent opens the session `session` and ends its
/// first turn, then is sent a second line, and is half-way through
/// it; answers what the chat is kept as, and which of the agents
/// `agents` plays is its.
async fn half_way(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    session: &str,
) -> (ChatId, usize) {
    daemon.act(ToDaemon::NewChat { folder: None });
    pump(daemon, heard).await;
    let key = daemon.chats.last().unwrap().key;
    submit(daemon, key);
    pump(daemon, heard).await;
    let agent = agents.0.borrow().len() - 1;
    tells(
        &agents.0.borrow()[agent],
        [
            AgentEvent::Opened {
                id: session.to_owned(),
                how: crate::agent::Opened::New,
                steers: false,
            },
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
    pump(daemon, heard).await;
    submit(daemon, key);
    pump(daemon, heard).await;
    tells(
        &agents.0.borrow()[agent],
        [AgentEvent::ReplyText("Half of it.".to_owned())],
    );
    pump(daemon, heard).await;
    (daemon.slot(key).unwrap().kept.unwrap(), agent)
}

/// What the chat kept as `kept` shows, as `daemon` reads it.
fn shown(daemon: &mut Daemon, kept: ChatId) -> Vec<Entry> {
    let key = keyed(daemon, kept.number());
    daemon.chat(key).unwrap().conversation().entries().to_vec()
}

#[test]
fn a_chat_coxd_went_under_goes_on_by_itself_once_as_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let (kept, _) = half_way(&mut daemon, &mut heard, &agents, "s-1").await;
        drop(daemon);

        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        assert_eq!(agents.0.borrow().len(), 2, "its agent started again");
        assert_eq!(
            agents.0.borrow()[1].resumes.as_deref(),
            Some("s-1"),
            "on its session"
        );
        assert_eq!(prompts_of(&agents, 1), [resume::GO_ON]);
        assert!(
            shown(&mut daemon, kept).ends_with(&[
                Entry::Aside(resume::RESUMED.to_owned()),
                Entry::Cox(resume::GO_ON.to_owned()),
            ]),
            "{:?}",
            shown(&mut daemon, kept)
        );
        let key = keyed(&daemon, kept.number());
        assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "at work");
        turn_ends(&agents, 1, Some("All of it."));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.slot(key).unwrap().cut_off(), None, "done");
        drop(daemon);

        let _again = resumed_again(&home, &agents, &store).await;
        assert_eq!(agents.0.borrow().len(), 2, "nothing to go on with");
    });
}

#[test]
fn a_chat_read_back_as_coxd_starts_again_tells_when_each_entry_was_said() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let (kept, _) = half_way(&mut daemon, &mut heard, &agents, "s-1").await;
        let key = keyed(&daemon, kept.number());
        let said = daemon.chat(key).unwrap().conversation().times().to_vec();
        assert!(!said.is_empty() && said.iter().all(Option::is_some));
        let rows: Vec<Option<i64>> = store
            .entries_at(kept)
            .unwrap()
            .into_iter()
            .map(|(at, _)| Some(at))
            .collect();
        assert_eq!(rows, said, "kept as of when the conversation said them");
        drop(daemon);

        let (mut daemon, _heard) = resumed_again(&home, &agents, &store).await;
        let key = keyed(&daemon, kept.number());
        let again = daemon.chat(key).unwrap().conversation().times().to_vec();
        assert_eq!(again[..said.len()], said);
    });
}

#[test]
fn a_chat_coxd_went_under_as_it_went_on_by_itself_waits_for_the_human() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let (kept, _) = half_way(&mut daemon, &mut heard, &agents, "s-1").await;
        drop(daemon);
        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        tells(
            &agents.0.borrow()[1],
            [AgentEvent::ReplyText("Half again.".to_owned())],
        );
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        for _ in 0..2 {
            let (daemon, _) = resumed_again(&home, &agents, &store).await;
            assert_eq!(agents.0.borrow().len(), 2, "not resumed again");
            let key = keyed(&daemon, kept.number());
            let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
            assert_eq!(cut.why.as_deref(), Some(cox_core::store::COXD_WENT));
        }
    });
}

#[test]
fn a_chat_cut_off_otherwise_or_asking_the_human_waits_for_the_human_as_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let (limited, agent) = half_way(&mut daemon, &mut heard, &agents, "limited").await;
        tells(
            &agents.0.borrow()[agent],
            [AgentEvent::TurnLimited("You've hit your limit".to_owned())],
        );
        let (failed, agent) = half_way(&mut daemon, &mut heard, &agents, "failed").await;
        tells(
            &agents.0.borrow()[agent],
            [AgentEvent::Closed(Some("boom".to_owned()))],
        );
        let (asking, agent) = half_way(&mut daemon, &mut heard, &agents, "asking").await;
        tells(
            &agents.0.borrow()[agent],
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        half_way(&mut daemon, &mut heard, &agents, "went").await;
        let (done, _) = half_way(&mut daemon, &mut heard, &agents, "done").await;
        pump(&mut daemon, &mut heard).await;
        let done_key = keyed(&daemon, done.number());
        daemon.act(ToDaemon::Resolve {
            key: done_key,
            resolved: true,
        });
        pump(&mut daemon, &mut heard).await;
        assert_eq!(agents.0.borrow().len(), 5);
        drop(daemon);

        let (mut daemon, _) = resumed_again(&home, &agents, &store).await;
        assert_eq!(agents.0.borrow().len(), 6, "one agent started again");
        assert_eq!(agents.0.borrow()[5].resumes.as_deref(), Some("went"));
        for (left, how) in [
            (limited, cox_core::store::Ended::Limited),
            (failed, cox_core::store::Ended::Closed),
            (asking, cox_core::store::Ended::Closed),
        ] {
            let key = keyed(&daemon, left.number());
            let cut = daemon.slot(key).unwrap().cut_off().expect("cut off");
            assert_eq!(cut.how, how, "{left:?}");
            assert!(
                !shown(&mut daemon, left).contains(&Entry::Aside(resume::RESUMED.to_owned())),
                "{left:?}"
            );
        }
    });
}

#[test]
fn a_subagent_coxd_went_under_goes_on_by_itself_and_reports_to_its_opener() {
    on_daemon(async {
        let opener = Opener::new(&["Look"]).await;
        // A turn ended before the subagent opened, as in a Cox that
        // has kept how turns end for a while.
        let opener_kept = opener.daemon.slot(opener.key).unwrap().kept.unwrap();
        opener
            .daemon
            .store
            .keep_turn_end(
                opener_kept,
                &TurnEnd {
                    at: 1,
                    how: cox_core::store::Ended::Done,
                    why: None,
                },
            )
            .unwrap();
        tells(
            &opener.agent(None),
            [AgentEvent::Opened {
                id: "opener-1".to_owned(),
                how: crate::agent::Opened::New,
                steers: false,
            }],
        );
        tells(
            &opener.agent(Some(0)),
            [
                AgentEvent::Opened {
                    id: "look-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::ReplyText("Half of it.".to_owned()),
            ],
        );
        let Opener {
            mut daemon,
            mut heard,
            agents,
            home,
            ..
        } = opener;
        pump(&mut daemon, &mut heard).await;
        let store = Rc::clone(&daemon.store);
        drop(daemon);

        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        assert_eq!(
            agents.0.borrow().len(),
            3,
            "only the subagent's agent started"
        );
        assert_eq!(agents.0.borrow()[2].resumes.as_deref(), Some("look-1"));
        assert_eq!(prompts_of(&agents, 2), [resume::GO_ON]);

        turn_ends(&agents, 2, Some("All of it."));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            agents.0.borrow().len(),
            4,
            "its opener's agent started again"
        );
        assert_eq!(agents.0.borrow()[3].resumes.as_deref(), Some("opener-1"));
        let prompts = prompts_of(&agents, 3);
        assert_eq!(prompts.len(), 1, "{prompts:?}");
        assert!(
            prompts[0]
                .starts_with("The subagent \"Look\" ended its turn. It last said:\n\nAll of it."),
            "{prompts:?}"
        );
    });
}

#[test]
fn a_chat_marked_done_is_kept_so_once_and_reopened_once() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);
    daemon.slot_mut(key).unwrap().unread = true;

    daemon.act(ToDaemon::Resolve {
        key,
        resolved: true,
    });
    let first = kept_chat(&store, chat).resolved.unwrap();
    daemon.act(ToDaemon::Resolve {
        key,
        resolved: true,
    });

    assert_eq!(first.by, ResolvedBy::Human);
    assert_eq!(kept_chat(&store, chat).resolved, Some(first), "marked once");
    assert!(!daemon.slot(key).unwrap().unread);
    let (mut again, _told) = daemon_of(&store, &home);
    let key_again = key_of(&mut again, chat);
    assert_eq!(
        again.slot(key_again).unwrap().resolved,
        Some(first),
        "done past coxd starting again"
    );

    for _ in 0..2 {
        daemon.act(ToDaemon::Resolve {
            key,
            resolved: false,
        });
        assert_eq!(kept_chat(&store, chat).resolved, None);
        assert_eq!(resolved(&daemon, key), None);
    }
}

/// What `does` said, as the file of a run keeps it: each line's
/// fields, with its level as `level`.
fn said(does: impl FnOnce()) -> Vec<serde_json::Value> {
    use tracing_subscriber::layer::SubscriberExt as _;
    let directory = TempDir::new();
    let path = directory.join("run.jsonl");
    let file = std::fs::File::create(&path).unwrap();
    let subscriber = tracing_subscriber::registry().with(crate::host::logs::kept(file));
    tracing::subscriber::with_default(subscriber, does);
    std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut line: serde_json::Value = serde_json::from_str(line).unwrap();
            let level = line["level"].take();
            let mut fields = line["fields"].take();
            fields["level"] = level;
            fields
        })
        .collect()
}

/// Those of `said` that say `message`.
fn saying<'said>(said: &'said [serde_json::Value], message: &str) -> Vec<&'said serde_json::Value> {
    said.iter()
        .filter(|line| line["message"] == message)
        .collect()
}

#[test]
fn the_log_says_who_marked_a_chat_done_and_why_it_is_reopened() {
    let home = TempDir::new();
    let (store, chat) = one_chat(&home);
    let (mut daemon, _told) = daemon_of(&store, &home);
    let key = key_of(&mut daemon, chat);

    let said = said(|| {
        daemon.act(ToDaemon::Resolve {
            key,
            resolved: true,
        });
        daemon.slot_mut(key).unwrap().resolved.as_mut().unwrap().at = 0;
        for _ in 0..2 {
            daemon.act(ToDaemon::Resolve {
                key,
                resolved: false,
            });
        }
    });

    let done = saying(&said, "a chat is marked done");
    assert_eq!(done.len(), 1, "{said:?}");
    assert_eq!(done[0]["level"], "INFO");
    assert_eq!(done[0]["chat"], chat.number());
    assert_eq!(done[0]["name"], "Chat");
    assert_eq!(done[0]["by"], "human");
    assert_eq!(done[0]["state"], "Closed");
    let reopened = saying(&said, "a chat marked done is reopened");
    assert_eq!(reopened.len(), 1, "one not done is not reopened: {said:?}");
    assert_eq!(reopened[0]["level"], "INFO");
    assert_eq!(reopened[0]["chat"], chat.number());
    assert_eq!(reopened[0]["name"], "Chat");
    assert_eq!(reopened[0]["cause"], "human");
    assert_eq!(reopened[0]["by"], "human");
    assert_eq!(reopened[0]["done_at"], "1970-01-01T00:00:00Z");
    assert!(reopened[0].get("was").is_none(), "{said:?}");
}

#[test]
fn the_log_says_a_chat_reopened_for_a_line_that_did_not_take_it() {
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        chat.daemon.act(ToDaemon::Resolve {
            key: chat.key,
            resolved: true,
        });
        chat.pump().await;
        let number = chat.daemon.number_of(chat.key).unwrap();
        let name = chat.daemon.slot(chat.key).unwrap().name.clone();

        let mut went = true;
        let said = said(|| went = chat.daemon.go_on(chat.key, "CI ended.", Reopens::CiEnded));

        assert!(!went, "its turn stops still, so it takes no line");
        assert_eq!(resolved(&chat.daemon, chat.key), None);
        let reopened = saying(&said, "a chat marked done is reopened");
        assert_eq!(reopened.len(), 1, "{said:?}");
        assert_eq!(reopened[0]["cause"], "ci_ended");
        assert_eq!(reopened[0]["by"], "human");
        let untold = saying(&said, "a chat reopened for a line did not take it");
        assert_eq!(untold.len(), 1, "{said:?}");
        assert_eq!(untold[0]["level"], "WARN");
        assert_eq!(untold[0]["chat"], number);
        assert_eq!(untold[0]["name"], name.as_str());
        assert_eq!(untold[0]["cause"], "ci_ended");
    });
}

#[test]
fn the_log_says_how_a_chat_reopened_by_its_agent_going_back_to_work_stood() {
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        chat.daemon.act(ToDaemon::Resolve {
            key: chat.key,
            resolved: true,
        });
        chat.pump().await;

        let turned = resolve::Turned::Back {
            was: State::Idle,
            now: State::Busy,
        };
        let said = said(|| chat.daemon.turned(vec![(chat.key, turned)]));

        let reopened = saying(&said, "a chat marked done is reopened");
        assert_eq!(reopened.len(), 1, "{said:?}");
        assert_eq!(reopened[0]["cause"], "turned_back");
        assert_eq!(reopened[0]["was"], "Idle");
        assert_eq!(reopened[0]["now"], "Busy");
    });
}

#[test]
fn a_chat_marked_done_at_work_stops_closes_and_goes_on_with_the_next_line() {
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        assert_eq!(chat.prompts(), ["work"]);

        chat.daemon.act(ToDaemon::Resolve {
            key: chat.key,
            resolved: true,
        });
        chat.pump().await;
        let cancel = std::iter::from_fn(|| chat.agents.0.borrow_mut()[0].commands.try_recv().ok())
            .any(|command| matches!(command, crate::agent::Command::Cancel));
        assert!(cancel, "asked to stop");
        assert_eq!(
            chat.daemon.chat(chat.key).unwrap().conversation().state(),
            State::Stopping
        );

        tells(
            &chat.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
        );
        chat.pump().await;
        assert!(!runs(&mut chat.daemon, chat.key), "closed once stopped");
        assert!(!chat.daemon.slot(chat.key).unwrap().unread);

        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        assert_eq!(resolved(&chat.daemon, chat.key), None, "a line reopens it");
        assert_eq!(chat.agents.0.borrow().len(), 2, "its agent started again");
        assert_eq!(last_prompts(&chat.agents), ["work"]);
    });
}

/// How the project of `daemon` holds #423, as the window lists it:
/// how its checks stand, as last read, and the chat that opened it.
fn holds_423(daemon: &Daemon) -> (Option<crate::project::github::CheckState>, Option<u64>) {
    let pulls = daemon.project_pulls();
    let [pull] = &pulls[..] else {
        panic!("{pulls:?}");
    };
    assert_eq!((pull.pull.number, pull.project), (423, 0));
    (
        pull.status
            .as_ref()
            .and_then(crate::project::github::Status::checks),
        pull.author,
    )
}

#[test]
fn ci_that_ends_in_a_chat_marked_done_leaves_it_done_and_its_project_holds_how_it_stands() {
    use crate::project::github::CheckState;
    for ended in [CheckState::Failed, CheckState::Passed] {
        on_daemon(async move {
            let mut chat = Opener::new(&[]).await;
            let (window, mut told) = unbounded_channel();
            chat.daemon.window = Some(window);
            submit(&mut chat.daemon, chat.key);
            chat.pump().await;
            tells(
                &chat.agent(None),
                [
                    opens_423(),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
            chat.pump().await;
            chat.prompts();
            chat.daemon.act(ToDaemon::Resolve {
                key: chat.key,
                resolved: true,
            });
            chat.pump().await;
            assert!(!runs(&mut chat.daemon, chat.key));

            let (pull, status) = pull_423();
            let now = Instant::now();
            assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
            for state in [CheckState::Pending, ended, ended] {
                chat.daemon.pulled(&pull, Ok(status(state)), now);
                chat.pump().await;
            }

            assert_eq!(
                resolved(&chat.daemon, chat.key),
                Some(ResolvedBy::Human),
                "still done"
            );
            assert!(!runs(&mut chat.daemon, chat.key), "its agent stays closed");
            assert_eq!(chat.prompts(), Vec::<String>::new(), "it hears nothing");
            assert_eq!(holds_423(&chat.daemon), (Some(ended), Some(chat.key)));
            let listed = std::iter::from_fn(|| told.try_recv().ok())
                .filter_map(|message| match message {
                    FromDaemon::Listing(listing) => Some(listing),
                    _ => None,
                })
                .last()
                .unwrap();
            assert_eq!(
                listed.pulls[0]
                    .status
                    .as_ref()
                    .and_then(crate::project::github::Status::checks),
                Some(ended)
            );
            let slot = chat.daemon.slot(chat.key).unwrap();
            assert_eq!(chat.daemon.pull_rows(&slot.pulls)[0].unseen, None);
        });
    }
}

#[test]
fn the_pull_requests_a_project_holds_and_how_each_stood_outlast_a_restart() {
    use crate::project::github::CheckState;
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [
                opens_423(),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        chat.pump().await;
        chat.prompts();
        let (pull, status) = pull_423();
        let now = Instant::now();
        chat.daemon.due_pulls(now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        assert_eq!(
            holds_423(&chat.daemon),
            (Some(CheckState::Pending), Some(chat.key))
        );

        // Another coxd, of the same store.
        let (internal, mut heard) = unbounded_channel();
        let mut again = Daemon::new(
            chat.daemon.projects[0].folder.clone(),
            false,
            Rc::clone(&chat.daemon.store),
            chat.agents.clone(),
            internal,
        );
        let key = again.chats[0].key;
        assert_eq!(holds_423(&again), (Some(CheckState::Pending), Some(key)));
        // It reads it again at once, without its chat's conversation,
        // and hears its CI ended while it was not running.
        let now = Instant::now();
        assert_eq!(again.due_pulls(now), std::slice::from_ref(&pull));
        again.pulled(&pull, Ok(status(CheckState::Failed)), now);
        assert_eq!(holds_423(&again), (Some(CheckState::Failed), Some(key)));
        assert_eq!(
            again.slot(key).unwrap().pulls.told.len(),
            1,
            "its open chat is to hear"
        );
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;
        assert_eq!(last_prompts(&chat.agents), [FAILED_ON_423]);
    });
}

/// Another coxd of the store of `daemon`, as one that starts once that
/// one went, with no window yet, and what its chats' tasks tell it.
fn started_again(
    daemon: &Daemon,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>) {
    let (internal, heard) = unbounded_channel();
    let again = Daemon::new(
        daemon.projects[0].folder.clone(),
        false,
        Rc::clone(&daemon.store),
        agents.clone(),
        internal,
    );
    (again, heard)
}

#[test]
fn a_chat_an_older_cox_kept_as_a_sketch_reads_as_one_set_up_to_work_in_its_folder() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (daemon, _heard, key) = shop_with_app(&home, &agents).await;
        let parent = daemon.slot(key).unwrap().kept.unwrap();
        let project = daemon.projects[daemon.slot(key).unwrap().project].id;
        let sketches = storage::path(storage::Kept::Sketches).unwrap();
        let there = sketches.join("shop-1");
        std::fs::create_dir_all(&there).unwrap();
        let gone = sketches.join("scratch-1");
        // As a Cox that had sketches kept them: what each started from,
        // its folder, and the calls kept to it.
        for (name, started, folder) in [("Tried", "project", &there), ("Mocked", "empty", &gone)] {
            let setup = serde_json::json!({
                "sketch": started,
                "folder": folder,
                "policy": { "allow": ["edit:*"], "reject": [], "within": folder },
            });
            daemon
                .store
                .add_chat_under(parent, project, name, Some(&setup.to_string()), None)
                .unwrap();
        }

        let (mut again, mut heard) = started_again(&daemon, &agents);
        pump(&mut again, &mut heard).await;

        for (name, folder) in [("Tried", &there), ("Mocked", &gone)] {
            let slot = again.slot(named(&again, name)).unwrap();
            assert_eq!(&again.cwd(slot), folder, "{name}");
            let setup = slot.setup.as_ref().unwrap();
            assert_eq!(setup.policy.within.as_ref(), Some(folder), "{name}");
            let row = serde_json::to_value(
                again.row(slot, &Talks::read(&again.spawns.agents(), &again.store)),
            )
            .unwrap();
            assert_eq!(row["setup"]["folder"], serde_json::json!(folder), "{name}");
            assert_eq!(row["setup"].get("sketch"), None, "{name}");
        }
        // Its folder is on disk still: Cox takes away nothing of a sketch.
        again.tidy_worktrees(Instant::now(), true);
        while again.tidying_now() {
            let event = heard.recv().await.expect("the daemon's events go on");
            again.hear(event);
        }
        assert!(there.is_dir());
    });
}

/// What a Cox that had goals kept of a chat that worked until `make`
/// passed, each entry as it wrote it.
const KEPT_TOWARD_A_GOAL: [&str; 11] = [
    r#"{"human":"fix it"}"#,
    r#"{"note":"Goal: until `make` passes."}"#,
    r#"{"proposal":{"goal":"$ make","why":null,"answer":null}}"#,
    r#"{"reply":"Done."}"#,
    r#"{"checks":[{"name":"goal","state":"failed","said":"exit code 2"}]}"#,
    r#"{"cox":"Goal not met: `make` exit code 2. Go on until it passes."}"#,
    r#"{"reply":"Fixed."}"#,
    r#"{"checks":[{"name":"goal","state":"passed"}]}"#,
    r#"{"note":"Goal met: `make` passed."}"#,
    r#"{"event":{"on":"goal.met","checks":[{"name":"docs","state":"passed"}]}}"#,
    r#"{"keep":{"why":"The goal is met.","kept":null}}"#,
];

/// A store kept in `home` as a Cox that had goals left it: the project
/// `shop`, with the chat "Toward a command", which worked until `make`
/// passed, and the chat "Toward words", whose goal an agent judged.
fn store_of_a_cox_with_goals(home: &Path) -> Rc<Store> {
    let shop = home.join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    let path = home.join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    let project = store.project(&shop, "shop").unwrap();
    let command = store.add_chat(Some(project), "Toward a command").unwrap();
    let words = store.add_chat(Some(project), "Toward words").unwrap();
    drop(store);
    let written = rusqlite::Connection::open(&path).unwrap();
    written
        .execute(
            "UPDATE chats SET goal_command = 'make' WHERE id = ?1",
            [command.number()],
        )
        .unwrap();
    written
        .execute(
            "UPDATE chats SET goal_words = 'The greeting names the user.' WHERE id = ?1",
            [words.number()],
        )
        .unwrap();
    for (number, entry) in (0..).zip(KEPT_TOWARD_A_GOAL) {
        written
            .execute(
                "INSERT INTO entries (chat, number, at, entry) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![command.number(), number, 1_000 + number, entry],
            )
            .unwrap();
    }
    drop(written);
    Rc::new(Store::open(&path).unwrap())
}

/// The entries of [`KEPT_TOWARD_A_GOAL`], as this Cox reads them.
fn read_toward_a_goal() -> Vec<Entry> {
    let note = |said: &str| Entry::Note(said.to_owned());
    let check = |name: &str, state, said: Option<&str>| Check {
        name: name.to_owned(),
        state,
        said: said.map(str::to_owned),
    };
    vec![
        Entry::Human("fix it".to_owned()),
        note("Goal: until `make` passes."),
        note("The agent proposed a goal for the chat: $ make"),
        Entry::Reply("Done.".to_owned()),
        Entry::Checks(vec![check("goal", CheckState::Failed, Some("exit code 2"))]),
        Entry::Cox("Goal not met: `make` exit code 2. Go on until it passes.".to_owned()),
        Entry::Reply("Fixed.".to_owned()),
        Entry::Checks(vec![check("goal", CheckState::Passed, None)]),
        note("Goal met: `make` passed."),
        Entry::Event {
            on: "goal.met".to_owned(),
            checks: vec![check("docs", CheckState::Passed, None)],
        },
        Entry::Keep {
            why: "The goal is met.".to_owned(),
            chat: None,
            kept: None,
        },
    ]
}

/// The chips of what ran as a turn of the chat `key` ended, or as
/// something else happened in it, line by line.
fn chips_of(daemon: &mut Daemon, key: u64) -> Vec<Vec<(String, CheckState)>> {
    let conversation = daemon.chat(key).unwrap().conversation();
    conversation
        .entries()
        .iter()
        .filter_map(Entry::checks)
        .map(|checks| {
            checks
                .iter()
                .map(|check| (check.name.clone(), check.state))
                .collect()
        })
        .collect()
}

#[test]
fn a_chat_an_older_cox_kept_with_a_goal_reads_and_takes_a_line_with_nothing_checked() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = store_of_a_cox_with_goals(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        pump(&mut daemon, &mut heard).await;

        let mut names: Vec<_> = daemon.chats.iter().map(|slot| slot.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["Toward a command", "Toward words"]);
        let talks = Talks::read(&daemon.spawns.agents(), &daemon.store);
        for name in ["Toward a command", "Toward words"] {
            let row = daemon.slot(named(&daemon, name)).unwrap().row(&talks);
            assert!(row.again, "{name}");
            // An open card that asks whether to keep what it learned
            // does not have the chat wait on the human.
            assert_eq!(
                crate::chats::needs::Needs::of(&crate::chats::needs::Stands::of(&row, false)),
                None,
                "{name}"
            );
            assert_eq!(serde_json::to_value(&row).unwrap().get("goal"), None);
        }

        let key = named(&daemon, "Toward a command");
        let kept = read_toward_a_goal();
        // The window is told them as the chat has them.
        let whole = daemon.chat(key).unwrap().conversation().whole();
        let told: Vec<Entry> = whole
            .entries
            .iter()
            .map(|(_, entry)| entry.clone())
            .collect();
        assert_eq!(told, kept);
        assert_eq!(serde_json::to_value(&whole).unwrap().get("goal"), None);
        // Another chat's agent reads it too.
        let reader = named(&daemon, "Toward words");
        let number = daemon.slot(key).unwrap().kept.unwrap().number();
        let read = daemon.read_chat(reader, number).unwrap();
        assert!(read.contains("fix it") && read.contains("Fixed."), "{read}");

        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(agents.0.borrow().len(), 1, "its agent starts again");
        assert_eq!(
            daemon.chat(key).unwrap().conversation().state(),
            State::Busy
        );
        turn_ends(&agents, 0, Some("Looked."));
        pump(&mut daemon, &mut heard).await;

        // The turn ends with nothing checked: the chat has no goal.
        let conversation = daemon.chat(key).unwrap().conversation();
        assert_eq!(conversation.state(), State::Idle);
        assert_eq!(conversation.entries()[..kept.len()], kept);
        let since = &conversation.entries()[kept.len()..];
        assert!(
            since.contains(&Entry::Human("work".to_owned())),
            "{since:?}"
        );
        assert!(
            since.contains(&Entry::Reply("Looked.".to_owned())),
            "{since:?}"
        );
        assert!(
            !since.iter().any(|entry| matches!(
                entry,
                Entry::Checks(_) | Entry::Event { .. } | Entry::Cox(_) | Entry::Keep { .. }
            )),
            "{since:?}"
        );
        assert!(
            !format!("{since:?}").to_lowercase().contains("goal"),
            "{since:?}"
        );
        // The card kept open is answered as any is.
        daemon.act(ToDaemon::AnswerKeep {
            key,
            index: kept.len() - 1,
            keep: false,
        });
        assert_eq!(
            daemon.chat(key).unwrap().conversation().entries()[kept.len() - 1],
            Entry::Keep {
                why: "The goal is met.".to_owned(),
                chat: None,
                kept: Some(false),
            }
        );
    });
}

#[test]
fn a_trigger_runs_as_a_turn_ends_in_a_chat_an_older_cox_kept_with_a_goal() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        workflow_with(
            &home,
            "test.md",
            "---\non: turn.end\nby: shell\n---\ncargo test\n",
        );
        let store = store_of_a_cox_with_goals(&home);
        let agents = Rc::new(PlayedAgents(
            std::cell::RefCell::default(),
            Others {
                stage: true,
                ..Others::default()
            },
        ));
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        pump(&mut daemon, &mut heard).await;
        let key = named(&daemon, "Toward a command");
        let before = chips_of(&mut daemon, key);
        assert_eq!(
            before,
            [
                vec![("goal".to_owned(), CheckState::Failed)],
                vec![("goal".to_owned(), CheckState::Passed)],
                vec![("docs".to_owned(), CheckState::Passed)],
            ]
        );

        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;
        turn_ends(&agents, 0, Some("Looked."));
        pump(&mut daemon, &mut heard).await;

        // The trigger's command runs, alone on its line of chips.
        let asked = agents.0.borrow_mut()[0].stage.as_mut().unwrap().try_recv();
        let Ok(crate::agent::mcp::ToolRequest::RunCommand {
            command, answer, ..
        }) = asked
        else {
            panic!("the chat's stage is asked to run the trigger's command");
        };
        assert_eq!(command, "cargo test");
        assert_eq!(
            daemon.chat(key).unwrap().conversation().state(),
            State::Checking
        );
        assert_eq!(
            chips_of(&mut daemon, key)[before.len()..],
            [vec![("test".to_owned(), CheckState::Running)]]
        );

        let ran = crate::agent::mcp::Ran {
            output: "test result: ok".to_owned(),
            ended: crate::agent::mcp::Ended::Exited(0),
        };
        answer.send(Ok(ran)).unwrap();
        pump(&mut daemon, &mut heard).await;

        assert_eq!(
            daemon.chat(key).unwrap().conversation().state(),
            State::Idle
        );
        let chips = chips_of(&mut daemon, key);
        assert_eq!(chips[..before.len()], before);
        assert_eq!(
            chips[before.len()..],
            [vec![("test".to_owned(), CheckState::Passed)]]
        );
        assert_eq!(
            prompts_of(&agents, 0).len(),
            1,
            "the agent is sent nothing more"
        );
    });
}

/// The key of the chat named `name`.
fn named(daemon: &Daemon, name: &str) -> u64 {
    let slot = daemon.chats.iter().chain(&daemon.archived);
    slot.clone().find(|slot| slot.name == name).unwrap().key
}

#[test]
fn the_number_agent_answered_names_the_same_chat_to_each_tool_once_coxd_starts_again() {
    on_daemon(async {
        let opener = Opener::new(&[]).await;
        let asking = opener.number(opener.key);
        // A chat kept and gone since leaves a number no chat has, so
        // that the chats kept after it are listed by other keys.
        let store = Rc::clone(&opener.daemon.store);
        let elsewhere = store
            .project(&opener.home.join("elsewhere"), "Elsewhere")
            .unwrap();
        store.add_chat(Some(elsewhere), "Gone").unwrap();
        let project = opener.daemon.projects[opener.daemon.slot(opener.key).unwrap().project].id;
        store.add_chat(project, "Later").unwrap();
        store.delete_project(elsewhere).unwrap();
        let (mut daemon, mut heard) = started_again(&opener.daemon, &opener.agents);
        pump(&mut daemon, &mut heard).await;
        let key = keyed(&daemon, asking);

        let mut numbers = Vec::new();
        for (title, said) in [("Look", "Found it."), ("Fix", "Fixed it.")] {
            let (answer, mut ran) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::OpenChat {
                    text: "look".to_owned(),
                    title: Some(title.to_owned()),
                    setup: Setup::default(),
                    agent: None,
                    model: None,
                    within: Box::default(),
                    brief: Box::default(),
                    answer,
                },
            );
            let ran = ran.try_recv().unwrap().unwrap();
            assert_ne!(
                named(&daemon, title).cast_signed(),
                ran.number,
                "agent answers the number the chat is kept by, not its key"
            );
            numbers.push(ran.number);
            pump(&mut daemon, &mut heard).await;
            let subagent = opener.agents.0.borrow().len() - 1;
            turn_ends(&opener.agents, subagent, Some(said));
            pump(&mut daemon, &mut heard).await;
        }

        let (mut again, mut heard) = started_again(&daemon, &opener.agents);
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;
        let key = keyed(&again, asking);
        for (number, title, said) in [
            (numbers[0], "Look", "Found it."),
            (numbers[1], "Fix", "Fixed it."),
        ] {
            for subagent in [Subagent::Title(title.to_owned()), Subagent::Number(number)] {
                let (answer, mut found) = oneshot::channel();
                again.asked(key, ChatRequest::FindSubagent { subagent, answer });
                assert_eq!(found.try_recv().unwrap(), Ok((number, title.to_owned())));
            }
            let (answer, mut waited) = oneshot::channel();
            again.asked(
                key,
                ChatRequest::WaitChat {
                    chat: number,
                    wait: no_wait(),
                    answer,
                },
            );
            assert_eq!(
                waited.try_recv().unwrap().unwrap().said.as_deref(),
                Some(said),
                "agent_report answers the chat of that number"
            );
            let read = again.read_chat(key, number).unwrap();
            assert!(read.contains(said), "read_chat reads the same chat: {read}");
        }

        let (answer, mut waited) = oneshot::channel();
        again.asked(
            key,
            ChatRequest::WaitChat {
                chat: 9999,
                wait: no_wait(),
                answer,
            },
        );
        assert_eq!(
            waited.try_recv().unwrap(),
            Err("This project has no chat 9999.".to_owned())
        );
    });
}

#[test]
fn a_subagent_s_report_left_pending_as_coxd_went_is_told_once_coxd_starts_again() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        // Its opener at work, the report waits for its turn to end.
        submit(&mut opener.daemon, opener.key);
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(opener.prompts(), ["work"], "not told yet");

        let (mut again, mut heard) = started_again(&opener.daemon, &opener.agents);
        let started = opener.agents.0.borrow().len();
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;

        // The opener's agent starts again on the report.
        assert_eq!(opener.agents.0.borrow().len(), started + 1);
        let told = last_prompts(&opener.agents);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with(FOUND_IT), "{told:?}");
        let look = named(&again, "Look");
        assert_eq!(
            resolved(&again, look),
            Some(ResolvedBy::Agent),
            "its report heard, it is done"
        );

        // Heard, it is not told again by a coxd that starts after.
        let (mut after, mut heard) = started_again(&again, &opener.agents);
        pump(&mut after, &mut heard).await;
        pump(&mut after, &mut heard).await;
        assert_eq!(
            opener.agents.0.borrow().len(),
            started + 1,
            "no agent starts to hear it again"
        );
    });
}

#[test]
fn a_report_the_opener_s_agent_did_not_start_again_to_take_stays_pending() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.ends(0, "Found it.");
        opener.pump().await;

        // A coxd in which the opener works in a worktree that is gone
        // and cannot be made again, so that its agent does not start.
        let (mut again, mut heard) = started_again(&opener.daemon, &opener.agents);
        let key = again.chats[0].key;
        let gone = opener
            .home
            .join("shop")
            .join(worktrees::WORKTREES)
            .join("app")
            .join("gone");
        again.slot_mut(key).unwrap().setup = Some(Setup {
            folder: Some(gone),
            ..Setup::default()
        });
        let started = opener.agents.0.borrow().len();
        pump(&mut again, &mut heard).await;
        pump(&mut again, &mut heard).await;

        assert_eq!(opener.agents.0.borrow().len(), started, "no agent started");
        let look = named(&again, "Look");
        assert_eq!(resolved(&again, look), None, "its report is not heard");
        let notes = notes_of(&mut again, key);
        let why = notes
            .iter()
            .filter(|note| note.contains("so its agent does not start"));
        assert_eq!(why.count(), 1, "said once, not on each look: {notes:?}");

        // Left pending, it is told by a coxd whose opener's agent
        // starts.
        let (mut after, mut heard) = started_again(&again, &opener.agents);
        pump(&mut after, &mut heard).await;
        pump(&mut after, &mut heard).await;
        assert_eq!(opener.agents.0.borrow().len(), started + 1);
        let told = last_prompts(&opener.agents);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with(FOUND_IT), "{told:?}");
    });
}

#[test]
fn the_human_s_pull_requests_found_on_github_are_held_once_and_go_once_closed() {
    use crate::project::github::{CheckState, Pull, PullState, Status};
    on_daemon(async {
        let mut chat = Opener::new(&[]).await;
        // A project with a repository among its directories.
        let folder = chat.home.join("app");
        let repository = folder.join(crate::settings::DIRECTORIES).join("cox");
        std::fs::create_dir_all(repository.join(".git")).unwrap();
        let index = chat.daemon.project(folder);
        let id = chat.daemon.projects[index].id.unwrap();

        // Listed once each while, and not while listed still.
        let now = Instant::now();
        let every = pulls::LIST_EVERY;
        assert_eq!(
            chat.daemon.due_listings(now),
            [(id, vec![repository.clone()])]
        );
        assert_eq!(chat.daemon.due_listings(now), []);
        assert_eq!(chat.daemon.due_listings(now + every), [], "listed still");

        let (pull, status) = pull_423();
        let other = Pull {
            repo: pull.repo.clone(),
            number: 500,
        };
        let listed = |pulls: &[&Pull]| {
            vec![(
                pull.repo.clone(),
                Ok(pulls
                    .iter()
                    .map(|&pull| pulls::Found {
                        pull: pull.clone(),
                        head: String::new(),
                        on: Vec::new(),
                    })
                    .collect()),
            )]
        };
        for _ in 0..2 {
            chat.daemon.listed(id, listed(&[&pull, &other]), now);
        }
        assert_eq!(
            chat.daemon.due_listings(now + 2 * every),
            [(id, vec![repository])]
        );
        let held = |daemon: &Daemon| -> Vec<(u64, usize, Option<u64>, Option<Status>)> {
            daemon
                .project_pulls()
                .into_iter()
                .map(|held| (held.pull.number, held.project, held.author, held.status))
                .collect()
        };
        // Held once each, with no chat that opened it.
        assert_eq!(
            held(&chat.daemon),
            [(423, index, None, None), (500, index, None, None)]
        );

        // A chat is seen to open one: held once still, now as its.
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        tells(
            &chat.agent(None),
            [
                opens_423(),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        chat.pump().await;
        chat.prompts();
        assert_eq!(chat.daemon.due_pulls(now), [pull.clone(), other.clone()]);
        assert_eq!(
            held(&chat.daemon),
            [(423, 0, Some(chat.key), None), (500, index, None, None)]
        );
        let kept: Vec<_> = chat
            .daemon
            .store
            .pulls::<Status>(0)
            .unwrap()
            .into_iter()
            .map(|kept| (kept.number, kept.author.is_some()))
            .collect();
        assert_eq!(kept, [(423, true), (500, false)]);

        // Once closed, it is read no more, nor held again as listed.
        let mut closed = status(CheckState::Passed);
        closed.state = PullState::Closed;
        chat.daemon.pulled(&other, Ok(closed.clone()), now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        chat.daemon.listed(id, listed(&[&pull, &other]), now);
        assert_eq!(chat.daemon.due_pulls(now + every), [pull]);
        let after = held(&chat.daemon);
        assert_eq!(after.len(), 2);
        assert_eq!(after[1], (500, index, None, Some(closed)));
    });
}

#[test]
fn a_subagent_is_done_once_its_report_reached_its_opener_and_stays_done_asked_again() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let look = opener.subagents[0];

        opener.ends(0, "Found it.");
        opener.pump().await;

        assert!(opener.prompts()[0].starts_with(FOUND_IT));
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
        assert!(!runs(&mut opener.daemon, look), "its agent closed");
        assert_eq!(resolved(&opener.daemon, opener.key), None);

        // Told by Cox, then asked with agent_report: nothing was sent
        // to it, so it stays done.
        let again = opener.wait(0).await.unwrap().unwrap();
        assert_eq!(again.said.as_deref(), Some("Found it."));
        assert_eq!(
            resolved(&opener.daemon, look),
            Some(ResolvedBy::Agent),
            "asked again"
        );
        opener.pump().await;
        assert!(!runs(&mut opener.daemon, look), "not started again");
    });
}

#[test]
fn a_subagent_asked_for_its_report_first_is_done_and_stays_done_asked_again() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let look = opener.subagents[0];
        let waited = opener.wait(0);
        assert_eq!(resolved(&opener.daemon, look), None, "at work");

        opener.ends(0, "Found it.");
        opener.pump().await;

        assert_eq!(
            waited.await.unwrap().unwrap().said.as_deref(),
            Some("Found it.")
        );
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
        opener.wait(0).await.unwrap().unwrap();
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_subagent_sent_a_line_with_agent_continue_reopens_and_is_done_after_its_next_report() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let look = opener.subagents[0];
        opener.ends(0, "Found it.");
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 1, "the report");
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));

        opener
            .continues(Subagent::Title("Look".to_owned()), "Look again.")
            .unwrap();
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), None, "sent a line");

        // Its agent started again, as the last of those played.
        let again = opener.agents.0.borrow().len() - 1;
        tells(
            &opener.agents.0.borrow()[again],
            [
                AgentEvent::ReplyText("Nothing more.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        opener.pump().await;
        assert_eq!(resolved(&opener.daemon, look), Some(ResolvedBy::Agent));
    });
}

#[test]
fn a_subagent_at_work_in_the_background_is_done_only_once_that_ended_was_told() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        let look = opener.subagents[0];
        let task = |running| {
            AgentEvent::Task(cox_acp::Task {
                id: "serve".to_owned(),
                running,
                started: running,
                name: Some("npm run dev".to_owned()),
                description: None,
                kind: Some("shell".to_owned()),
            })
        };
        tells(&opener.agent(Some(0)), [task(true)]);
        opener.ends(0, "Serving.");
        opener.pump().await;
        assert!(opener.prompts()[0].contains("still works in the background"));
        assert_eq!(resolved(&opener.daemon, look), None);
        tells(
            &opener.agent(None),
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );

        tells(&opener.agent(Some(0)), [task(false)]);
        opener.pump().await;
        opener.daemon.hear(Internal::Settled { key: look });
        opener.pump().await;
        assert_eq!(
            resolved(&opener.daemon, look),
            Some(ResolvedBy::Agent),
            "once what it ran ended was told"
        );
    });
}

/// Has the subagent of a chat open #423, and report while its CI
/// runs, which then ends as `ended`; answers whether it was done
/// while CI ran, and once its opener heard how CI ended, as it does
/// though the subagent is done.
async fn ci_ends_after_the_report(
    ended: crate::project::github::CheckState,
) -> [Option<ResolvedBy>; 2] {
    use crate::project::github::CheckState;
    let mut opener = Opener::new(&["Ship"]).await;
    opener.prompts();
    let ship = opener.subagents[0];
    tells(&opener.agent(Some(0)), [opens_423()]);
    opener.pump().await;
    let (pull, status) = pull_423();
    let now = Instant::now();
    assert_eq!(opener.daemon.due_pulls(now), std::slice::from_ref(&pull));
    opener
        .daemon
        .pulled(&pull, Ok(status(CheckState::Pending)), now);
    opener.ends(0, "Opened the pull request; its CI runs.");
    opener.pump().await;
    assert_eq!(opener.prompts().len(), 1, "the report");
    let running = resolved(&opener.daemon, ship);
    tells(
        &opener.agent(None),
        [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
    );
    opener.pump().await;

    opener.daemon.pulled(&pull, Ok(status(ended)), now);
    opener.pump().await;
    let prompts = opener.prompts();
    assert_eq!(prompts.len(), 1, "how CI ended: {prompts:?}");
    assert!(
        prompts[0].contains("on the pull request it opened"),
        "{prompts:?}"
    );
    assert!(!runs(&mut opener.daemon, ship), "not started again");
    [running, resolved(&opener.daemon, ship)]
}

#[test]
fn a_subagent_with_a_pull_request_is_done_once_its_report_reached_its_opener() {
    on_daemon(async {
        assert_eq!(
            Box::pin(ci_ends_after_the_report(
                crate::project::github::CheckState::Passed
            ))
            .await,
            [Some(ResolvedBy::Agent), Some(ResolvedBy::Agent)]
        );
    });
}

#[test]
fn a_subagent_whose_ci_failed_stays_done_and_its_opener_hears_it_failed() {
    on_daemon(async {
        assert_eq!(
            Box::pin(ci_ends_after_the_report(
                crate::project::github::CheckState::Failed
            ))
            .await,
            [Some(ResolvedBy::Agent), Some(ResolvedBy::Agent)]
        );
    });
}

#[test]
fn a_parent_marked_done_marks_its_subagents_done_but_those_at_work_or_asking() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look", "Fix", "Ask"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        opener.ends(0, "Found it.");
        tells(
            &opener.agent(Some(2)),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        opener.pump().await;
        assert_eq!(
            resolved(&opener.daemon, opener.subagents[0]),
            None,
            "unheard"
        );

        opener.daemon.act(ToDaemon::Resolve {
            key: opener.key,
            resolved: true,
        });
        opener.pump().await;

        let done: Vec<Option<ResolvedBy>> = opener
            .subagents
            .iter()
            .map(|&key| resolved(&opener.daemon, key))
            .collect();
        assert_eq!(done, [Some(ResolvedBy::Human), None, None]);
    });
}

#[test]
fn an_agent_renames_its_own_chat_unless_the_human_named_it() {
    on_daemon(async {
        let mut opener = Opener::new(&[]).await;
        let key = opener.key;
        let named = |daemon: &Daemon| {
            let slot = daemon.slot(key).unwrap();
            (slot.name.clone(), slot.named)
        };
        let title = |opener: &mut Opener, title: &str| {
            tells(&opener.agent(None), [AgentEvent::Titled(title.to_owned())]);
        };
        let rename = |daemon: &mut Daemon, name: &str| {
            let (answer, mut renamed) = oneshot::channel();
            daemon.asked(
                key,
                ChatRequest::RenameChat {
                    name: name.to_owned(),
                    answer,
                },
            );
            renamed.try_recv().unwrap()
        };
        title(&mut opener, "Fix the login");
        opener.pump().await;
        assert_eq!(
            named(&opener.daemon),
            ("Fix the login".to_owned(), Named::Agent)
        );

        let renamed = rename(&mut opener.daemon, " Cart totals ").unwrap();
        assert_eq!(renamed, "This chat is named \"Cart totals\" now.");
        assert_eq!(
            named(&opener.daemon),
            ("Cart totals".to_owned(), Named::Agent)
        );
        let kept = opener.daemon.slot(key).unwrap().kept.unwrap();
        let store = Rc::clone(&opener.daemon.store);
        assert_eq!(kept_chat(&store, kept).name, "Cart totals");
        // The session's title, told again as it was, is stale: the
        // name the agent gave the chat stays.
        title(&mut opener, "Fix the login");
        opener.pump().await;
        assert_eq!(
            named(&opener.daemon),
            ("Cart totals".to_owned(), Named::Agent)
        );
        // A title the agent gives its session anew names the chat.
        title(&mut opener, "Checkout");
        opener.pump().await;
        assert_eq!(named(&opener.daemon), ("Checkout".to_owned(), Named::Agent));
        let long = "a".repeat(NAME_LENGTH + 10);
        rename(&mut opener.daemon, &long).unwrap();
        assert_eq!(named(&opener.daemon).0.chars().count(), NAME_LENGTH);

        opener.daemon.act(ToDaemon::Rename {
            key,
            name: "Mine".to_owned(),
        });
        let refused = rename(&mut opener.daemon, "Cart totals").unwrap_err();
        assert_eq!(
            refused,
            "The human named this chat \"Mine\", so it keeps that name: leave it be."
        );
        assert_eq!(named(&opener.daemon), ("Mine".to_owned(), Named::Human));
        assert!(rename(&mut opener.daemon, " ").is_err());
    });
}

#[test]
fn an_agent_marks_another_chat_done_but_its_own_one_at_work_or_one_asking() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look", "Fix", "Ask"]).await;
        submit(&mut opener.daemon, opener.key);
        opener.pump().await;
        opener.ends(0, "Found it.");
        tells(
            &opener.agent(Some(2)),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        opener.pump().await;
        let number = |daemon: &Daemon, key: u64| daemon.slot(key).unwrap().kept.unwrap().number();
        let [look, fix, ask] = opener.subagents[..] else {
            panic!("three subagents");
        };
        // Fix, at work, asks to mark each chat done.
        let resolve = |daemon: &mut Daemon, chat: i64| {
            let (answer, mut resolved) = oneshot::channel();
            daemon.asked(fix, ChatRequest::ResolveChat { chat, answer });
            resolved.try_recv().unwrap()
        };
        let key = opener.key;
        let daemon = &mut opener.daemon;
        let [own, opener_number, ask_number, look_number] =
            [fix, key, ask, look].map(|key| number(daemon, key));

        let own = resolve(daemon, own).unwrap_err();
        assert!(
            own.ends_with("is this chat: the human marks it done, or Cox does once its work ends."),
            "{own}"
        );
        let at_work = resolve(daemon, opener_number).unwrap_err();
        assert!(at_work.contains("is at work"), "{at_work}");
        let asking = resolve(daemon, ask_number).unwrap_err();
        assert!(asking.contains("waits for the human"), "{asking}");
        let none = resolve(daemon, 999).unwrap_err();
        assert_eq!(none, "This project has no chat 999.");
        assert_eq!(resolved(daemon, fix), None);
        assert_eq!(resolved(daemon, key), None);
        assert_eq!(resolved(daemon, ask), None);

        let done = resolve(daemon, look_number).unwrap();
        assert_eq!(
            done,
            format!(
                "Marked the chat \"Look\" (chat {look_number}) done. Anything that arrives in it \
                     reopens it."
            )
        );
        assert_eq!(resolved(daemon, look), Some(ResolvedBy::Agent));
        let again = resolve(daemon, look_number).unwrap();
        assert!(again.ends_with("is marked done already."), "{again}");
        opener.pump().await;
        assert!(!runs(&mut opener.daemon, look), "its agent closed");
    });
}

#[test]
fn a_report_that_arrives_in_a_parent_marked_done_reopens_it() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.prompts();
        opener.daemon.act(ToDaemon::Resolve {
            key: opener.key,
            resolved: true,
        });
        opener.pump().await;
        assert!(!runs(&mut opener.daemon, opener.key));
        assert_eq!(
            resolved(&opener.daemon, opener.subagents[0]),
            None,
            "at work"
        );

        opener.ends(0, "Found it.");
        opener.pump().await;

        assert_eq!(resolved(&opener.daemon, opener.key), None);
        assert!(last_prompts(&opener.agents)[0].starts_with(FOUND_IT));
    });
}

/// How a copy stands where it runs, `state`, its coxd says, having
/// ended `turns_ended` of its turns.
fn there(state: cox_core::peer::Phase, turns_ended: u64) -> cox_core::peer::Stands {
    cox_core::peer::Stands {
        state,
        turns_ended,
        ..cox_core::peer::Stands::default()
    }
}

/// The lines Cox sent the agent of the chat `key`, in the human's place.
fn cox_lines(daemon: &mut Daemon, key: u64) -> Vec<String> {
    daemon
        .chat(key)
        .unwrap()
        .conversation()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Cox(text) => Some(text.clone()),
            Entry::Reports(reports) => Some(reports.line.clone()),
            _ => None,
        })
        .collect()
}

/// The opening of a chat on another machine, on the branch `fix-cart`
/// made from `from`.
fn opening(from: &str) -> cox_core::peer::Order {
    serde_json::from_value(serde_json::json!({
        "order": "open",
        "project": "shop",
        "title": "Copy",
        "first_line": "Fix the cart.",
        "opened_by": "Chat 1",
        "work": {"directory": "app", "branch": "fix-cart", "from": from},
    }))
    .unwrap()
}

#[test]
fn a_copy_the_human_took_is_news_once_for_each_turn_that_ended() {
    // What happens in a chat is gathered for the standing thread, on a
    // timer.
    on_daemon(async {
        use cox_core::peer::Phase;
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();
        let home = TempDir::new();
        let (mut daemon, mut told) = daemon_of(&store, &home);
        let key = keyed(&daemon, away.chat().number());
        assert!(matches!(daemon.slot(key).unwrap().whose, Whose::Human));
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: there(Phase::Busy, 0),
        });
        daemon.settle();
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: there(Phase::Idle, 1),
        });
        for _ in 0..5 {
            daemon.settle();
        }
        let mut news = 0;
        while let Ok(message) = told.try_recv() {
            if matches!(message, FromDaemon::News { key: of, .. } if of == key) {
                news += 1;
            }
        }
        assert_eq!(
            news, 1,
            "one turn ended there: told once, not on each settle"
        );
    });
}

#[test]
fn a_copy_that_comes_to_ask_the_human_is_reported_to_its_opener() {
    // What happens in a chat is gathered for the standing thread, on a
    // timer.
    on_daemon(async {
        use cox_core::peer::Phase;
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();
        store.keep_report(away.chat(), Some("working")).unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: there(Phase::Busy, 0),
        });
        daemon.review();
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: cox_core::peer::Stands {
                asking: Some("permission to run ls".to_owned()),
                ..there(Phase::Asking, 0)
            },
        });
        daemon.review();
        let opener = keyed(&daemon, parent.number());
        let told = cox_lines(&mut daemon, opener);
        assert!(
            told.iter().any(|told| told
                .contains("\"Copy\" waits for the human to answer: permission to run ls")),
            "its opener hears it, as of a subagent here: {told:?}"
        );
    });
}

#[test]
fn a_copy_whose_line_was_taken_but_set_nothing_to_work_is_reported_to_its_opener() {
    on_daemon(async {
        use cox_core::peer::{Order, Phase, Seq, Speaker};
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        let away = store
            .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
            .unwrap();
        store.keep_report(away.chat(), Some("heard")).unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        let key = keyed(&daemon, away.chat().number());
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: there(Phase::Idle, 1),
        });
        daemon.settle();
        let line = Order::Line {
            text: "Go on.".to_owned(),
            attached: Vec::new(),
            from: Speaker::Parent,
        };
        daemon.order_away(key, &line);
        let opener = keyed(&daemon, parent.number());
        if let Some(slot) = daemon.slot_mut(key) {
            slot.whose = Whose::opened(Some(opener));
        }
        daemon.settle();
        assert!(daemon.slot(key).unwrap().at_work(Instant::now()));

        // Its coxd took the line, but its agent did not start again.
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: cox_core::peer::Stands {
                taken: Seq(1),
                ..there(Phase::Closed, 1)
            },
        });
        daemon.settle();
        assert!(
            cox_lines(&mut daemon, opener)
                .iter()
                .any(|told| told.contains("The subagent \"Copy\"")),
            "its opener hears that it came to a stop"
        );
    });
}

#[test]
fn a_copy_not_heard_of_since_coxd_started_is_not_marked_done_with_its_parent() {
    let store = Rc::new(Store::in_memory().unwrap());
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let away = store
        .add_chat_away(parent, None, "Copy", None, None, "sub", &[])
        .unwrap();
    // It was at work there as the last coxd went.
    store.keep_report(away.chat(), Some("working")).unwrap();
    let home = TempDir::new();
    on_daemon(async {
        let (mut daemon, _told) = daemon_of(&store, &home);
        let child = keyed(&daemon, away.chat().number());
        let parent = keyed(&daemon, parent.number());
        // The human reads it.
        daemon.chat(child);
        daemon.settle();
        let (answer, mut waited) = oneshot::channel();
        daemon.wait_chat(parent, away.chat().number(), answer);
        assert!(
            waited.try_recv().is_err(),
            "agent_report waits for it, as for one at work"
        );
        daemon.resolve(parent, ResolvedBy::Human);
        assert_eq!(
            (
                daemon.slot(child).unwrap().resolved.is_some(),
                store.owed(away).unwrap().len()
            ),
            (false, 0),
            "how it stands there is not known yet: it may be at work, as it was"
        );
    });
}

#[test]
fn a_report_left_pending_as_coxd_went_says_what_came_back_once_it_starts_again() {
    use cox_core::peer::{Phase, Seq, Stands};
    let (from, fixed) = ("1111111aaaa", "2222222bbbb");
    let store = Rc::new(Store::in_memory().unwrap());
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let away = store
        .add_chat_away(parent, None, "Copy", None, None, "sub", &[opening(from)])
        .unwrap();
    store.took(away, Seq::OPEN).unwrap();
    store.keep_report(away.chat(), Some("working")).unwrap();
    let home = TempDir::new();
    on_daemon(async {
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (internal, mut heard) = unbounded_channel();
        let spawns: Rc<dyn Spawns> = agents.clone();
        let mut daemon = Daemon::new(
            home.to_path_buf(),
            false,
            Rc::clone(&store),
            spawns,
            internal,
        );
        let opener = keyed(&daemon, parent.number());
        let copy = keyed(&daemon, away.chat().number());
        submit(&mut daemon, opener);
        pump(&mut daemon, &mut heard).await;

        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: Stands {
                commit: Some(fixed.to_owned()),
                uncommitted: 1,
                taken: Seq::OPEN,
                ..there(Phase::Idle, 1)
            },
        });
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Fetched {
            away,
            fetched: Ok(crate::daemon::peers::machines::Fetched {
                commit: fixed.to_owned(),
                past: 1,
            }),
        });
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            daemon.slot(copy).unwrap().whose.report(),
            Some(Report::Pending),
            "its opener is at work, and hears it once its turn ends"
        );
    });

    let (mut again, _told) = daemon_of(&store, &home);
    let copy = keyed(&again, away.chat().number());
    assert_eq!(
        again.slot(copy).unwrap().whose.report(),
        Some(Report::Pending)
    );
    assert_eq!(
        again.stands(copy).unwrap().back.as_deref(),
        Some(
            "Fetched `cox-sub/fix-cart` at `2222222`, 1 commit past `1111111`; 1 file is \
                 left uncommitted on `sub`."
        ),
        "it says what came back as the last coxd heard it"
    );
}

#[test]
fn a_copy_done_is_owed_its_closing_once_however_often_coxd_starts() {
    use cox_core::peer::{Order, Seq};
    let store = Rc::new(Store::in_memory().unwrap());
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let away = store
        .add_chat_away(
            parent,
            None,
            "Copy",
            None,
            None,
            "sub",
            &[opening("1111111")],
        )
        .unwrap();
    store.took(away, Seq::OPEN).unwrap();
    store.keep_report(away.chat(), Some("heard")).unwrap();
    let home = TempDir::new();
    on_daemon(async {
        for _ in 0..2 {
            let (mut daemon, _told) = daemon_of_silent(&store, &home);
            let copy = keyed(&daemon, away.chat().number());
            daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
                away,
                stands: there(cox_core::peer::Phase::Idle, 1),
            });
            daemon.settle();
            daemon.resolve(copy, ResolvedBy::Human);
            daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Fetched {
                away,
                fetched: Err("it timed out".to_owned()),
            });
            daemon.settle();
        }
    });
    let closes = store
        .owed(away)
        .unwrap()
        .into_iter()
        .filter(|(_, order)| matches!(order, Order::Close { .. }))
        .count();
    assert_eq!(closes, 1);
}

/// A copy of a chat that runs on `sub`, on the branch `fix-cart` made
/// from `1111111`, opened there, which the chat `Chat 1` opened, whose
/// report it heard: answers the copy and the chat that opened it.
fn opened_away(store: &Store) -> (cox_core::store::Away, ChatId) {
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let away = store
        .add_chat_away(
            parent,
            None,
            "Copy",
            None,
            None,
            "sub",
            &[opening("1111111")],
        )
        .unwrap();
    store
        .keep_repository(away, Path::new("/sub/shop/directories/app"))
        .unwrap();
    store.took(away, cox_core::peer::Seq::OPEN).unwrap();
    store.keep_report(away.chat(), Some("heard")).unwrap();
    (away, parent)
}

#[test]
fn a_branch_away_whose_fetch_failed_is_reported_with_why_and_fetched_again_later() {
    use cox_core::peer::{Phase, Stands};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, async {
        let store = Rc::new(Store::in_memory().unwrap());
        let (away, parent) = opened_away(&store);
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        let copy = keyed(&daemon, away.chat().number());
        let opener = keyed(&daemon, parent.number());
        if let Some(slot) = daemon.slot_mut(copy) {
            slot.whose = Whose::opened(Some(opener));
        }
        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Mirrored {
            away,
            stands: Stands {
                commit: Some("2222222".to_owned()),
                ..there(Phase::Idle, 1)
            },
        });
        daemon.settle();
        assert!(
            daemon.slot(copy).unwrap().at_work(Instant::now()),
            "it is fetched"
        );

        daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Fetched {
            away,
            fetched: Err("ssh: connect to host sub port 22: Operation timed out".to_owned()),
        });
        daemon.settle();
        assert!(!daemon.slot(copy).unwrap().at_work(Instant::now()));
        assert!(
            cox_lines(&mut daemon, opener)
                .iter()
                .any(|told| told.contains(
                    "Its branch could not be fetched from `sub`: ssh: connect to host sub port \
                     22: Operation timed out"
                )),
            "its report says why"
        );
        let mut heard = daemon.away_heard.take().unwrap();
        assert!(heard.try_recv().is_err(), "not fetched again at once");
        // allow-sleep: the clock is the test's, paused, and only moves on
        tokio::time::sleep(Duration::from_mins(1)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(
            matches!(heard.try_recv(), Ok(peers::mirrors::AwaySaid::Refetch { key }) if key == copy),
            "fetched again once a while passed"
        );
    });
}

#[test]
fn a_copy_gone_where_it_ran_is_marked_done_and_reported_to_its_opener_once() {
    on_daemon(async {
        let store = Rc::new(Store::in_memory().unwrap());
        let (away, parent) = opened_away(&store);
        store
            .owe(
                away,
                &cox_core::peer::Order::Line {
                    text: "Go on.".to_owned(),
                    attached: Vec::new(),
                    from: cox_core::peer::Speaker::Parent,
                },
            )
            .unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of_silent(&store, &home);
        let copy = keyed(&daemon, away.chat().number());
        let opener = keyed(&daemon, parent.number());
        if let Some(slot) = daemon.slot_mut(copy) {
            slot.whose = Whose::opened(Some(opener));
        }
        for _ in 0..2 {
            daemon.hear_machine(crate::daemon::peers::machines::MachineSaid::Gone { away });
            daemon.settle();
        }
        let gone: Vec<String> = cox_lines(&mut daemon, opener)
            .into_iter()
            .filter(|told| told.contains("Its chat is gone from `sub`"))
            .collect();
        assert_eq!(gone.len(), 1, "{gone:?}");
        assert_ne!(
            daemon.slot(copy).unwrap().whose.report(),
            Some(Report::Pending),
            "nor owed it again"
        );
        assert!(daemon.slot(copy).unwrap().resolved.is_some());
        assert_eq!(store.owed(away).unwrap(), [], "nothing is owed it");
        assert!(store.away().unwrap()[0].closing, "nor its closing");
    });
}

#[test]
fn a_copy_whose_opening_never_reached_its_machine_is_not_kept() {
    let store = Rc::new(Store::in_memory().unwrap());
    let parent = store.add_chat(None, "Chat 1").unwrap();
    let away = store
        .add_chat_away(
            parent,
            None,
            "Copy",
            None,
            None,
            "sub",
            &[opening("1111111")],
        )
        .unwrap();
    let home = TempDir::new();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let copy = keyed(&daemon, away.chat().number());
    let (answer, answered) = oneshot::channel();
    let opened = crate::agent::mcp::OpenedChat {
        number: away.chat().number(),
        name: "Copy".to_owned(),
        withheld: crate::agent::setup::Withheld::default(),
        agent: None,
    };
    daemon.told_away(
        copy,
        peers::mirrors::Opened::NotSent("it cannot be reached: Host is down".to_owned()),
        opened,
        answer,
    );
    let why = answered.blocking_recv().unwrap().unwrap_err();
    assert!(
        why.starts_with("`sub` cannot take the subagent: it cannot be reached"),
        "{why}"
    );
    assert!(daemon.slot(copy).is_none());
    assert_eq!(store.away().unwrap(), []);
    assert_eq!(store.chats().unwrap().len(), 1);
}

#[test]
fn an_agent_that_waits_for_a_copy_whose_machine_cannot_be_reached_hears_so_after_a_while() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, async {
        let store = Rc::new(Store::in_memory().unwrap());
        let (away, parent) = opened_away(&store);
        store.keep_report(away.chat(), Some("working")).unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        let copy = keyed(&daemon, away.chat().number());
        let opener = keyed(&daemon, parent.number());
        // `sub` is left out of the settings.
        let (said, _) = unbounded_channel();
        let me = cox_core::peer::Peer {
            install: "home-1".to_owned().try_into().unwrap(),
            speaks: cox_core::peer::SPEAKS,
            build: "a test".to_owned(),
        };
        daemon.machines = Some(Rc::new(crate::daemon::peers::machines::Machines::new(
            Rc::clone(&store),
            me,
            Vec::new(),
            crate::daemon::peers::machines::Dial::ssh(),
            said,
        )));
        let mut heard = daemon.away_heard.take().unwrap();
        let (answer, mut answered) = oneshot::channel();
        daemon.wait_chat(opener, away.chat().number(), answer);
        assert!(answered.try_recv().is_err(), "it waits a while first");

        // allow-sleep: the clock is the test's, paused, and only moves on
        tokio::time::sleep(Duration::from_secs(10)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        while let Ok(said) = heard.try_recv() {
            daemon.hear_away(said);
        }
        let waited = answered.try_recv().unwrap().unwrap();
        let unreachable = waited.unreachable.unwrap();
        assert!(
            unreachable.starts_with("runs on `sub`, which Cox cannot reach since ")
                && unreachable.ends_with(
                    "(the settings list no machine named `sub`); it was at work as last \
                         heard of"
                ),
            "{unreachable}"
        );
        assert_eq!(
            daemon.slot(copy).unwrap().whose.report(),
            Some(Report::Working),
            "its report is owed still, once it is heard of"
        );
    });
}

/// Opens the standing thread, as the window's float opening does,
/// and answers its key.
fn float_opens(daemon: &mut Daemon) -> u64 {
    daemon.act(ToDaemon::Float { open: true });
    daemon.standing.as_ref().expect("the thread is made").key()
}

#[test]
fn the_standing_thread_is_in_no_list_of_chats_and_in_its_own() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let chat = daemon.chats[0].key;
        assert_eq!(daemon.listed.as_ref().unwrap().standing, None);

        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        let listing = daemon.listed.clone().unwrap();
        let listed: Vec<u64> = listing
            .chats
            .iter()
            .chain(&listing.archived)
            .map(|row| row.key)
            .collect();
        assert_eq!(listed, [chat], "the chat alone is listed");
        let row = listing.standing.expect("the thread is told apart");
        assert_eq!((row.key, row.name.as_str()), (thread, standing::NAME));
        assert_eq!(row.pill, wire::Pill::Works);
        assert_eq!(row.cwd, *home);
        // Nor is it a chat to what goes on, or to another chat's agent.
        let (answer, told) = oneshot::channel();
        daemon.hear(Internal::Activity { answer });
        let (told, _) = told.await.unwrap();
        assert_eq!(
            told.chats.iter().map(|chat| chat.key).collect::<Vec<_>>(),
            [chat]
        );
        assert!(daemon.read_chat(chat, row.kept.number()).is_err());
        assert_eq!(
            daemon.read_chat(thread, row.kept.number()).ok(),
            None,
            "nor to its own"
        );

        tells(
            &agents.0.borrow()[1],
            [
                AgentEvent::ReplyText("Two projects.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        let row = daemon.listed.clone().unwrap().standing.unwrap();
        assert_eq!(
            row.pill,
            wire::Pill::Unseen(Unseen {
                found: 0,
                reported: 1
            }),
            "no window is there to show its float"
        );
    });
}

#[test]
fn the_standing_thread_is_made_once_and_is_the_same_as_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        assert_eq!(
            float_opens(&mut daemon),
            thread,
            "opened again, it is the same"
        );
        let kept = store.standing().unwrap().unwrap().id;
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        tells(
            &agents.0.borrow()[0],
            [
                AgentEvent::Opened {
                    id: "standing-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.settle();
        let row = daemon.listed.clone().unwrap().standing.unwrap();
        assert_eq!(row.kept, kept, "read again, with nothing opening it");
        assert_eq!(store.standing().unwrap().unwrap().id, kept);
        submit(&mut daemon, row.key);
        pump(&mut daemon, &mut heard).await;

        let agents = agents.0.borrow();
        let (before, after) = (&agents[0], &agents[1]);
        assert_eq!(after.resumes.as_deref(), Some("standing-1"));
        assert_eq!((before.seat, after.seat), (Seat::Standing, Seat::Standing));
        assert_eq!(before.setup, Some(standing::setup()));
        assert_eq!(after.setup, before.setup);
        assert_eq!(after.cwd, before.cwd);
    });
}

#[test]
fn what_is_done_to_a_piece_of_work_is_refused_of_the_standing_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.act(ToDaemon::NewChat { folder: None });
        let chat = daemon.chats[0].key;
        let thread = float_opens(&mut daemon);
        pump(&mut daemon, &mut heard).await;
        let does = |daemon: &mut Daemon, key: u64| {
            daemon.act(ToDaemon::Shown {
                key: Some(key),
                project: 0,
            });
            daemon.act(ToDaemon::Resolve {
                key,
                resolved: true,
            });
            daemon.act(ToDaemon::Archive {
                key,
                archived: true,
            });
        };

        does(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        let listing = daemon.listed.clone().unwrap();
        assert_eq!(listing.standing.map(|row| row.key), Some(thread));
        assert_eq!(listing.archived, []);
        let kept = store.standing().unwrap().unwrap();
        assert!(!kept.archived && kept.resolved.is_none());
        assert_eq!(daemon.shown, None);
        assert!(
            store
                .shown()
                .unwrap()
                .iter()
                .all(|shown| shown.chat.is_none()),
            "it is not kept as the chat shown last"
        );

        // The same is done to a chat.
        does(&mut daemon, chat);
        pump(&mut daemon, &mut heard).await;
        let listing = daemon.listed.clone().unwrap();
        assert_eq!(daemon.shown, Some(chat));
        assert_eq!(listing.archived.len(), 1);
        assert!(listing.archived[0].resolved.is_some());
    });
}

#[test]
fn no_trigger_of_the_workflow_runs_on_a_turn_of_the_standing_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let triggers = home.join("workflow").join(crate::chats::trigger::TRIGGERS);
        std::fs::create_dir_all(&triggers).unwrap();
        std::fs::write(
            triggers.join("test.md"),
            "---\non: turn.end\nby: shell\n---\ncargo test\n",
        )
        .unwrap();
        std::fs::create_dir_all(home.join("data")).unwrap();
        std::fs::write(
            home.join("data").join(storage::Kept::Settings.place()),
            serde_json::json!({ "workflow": home.join("workflow") }).to_string(),
        )
        .unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        let chat = daemon.chats[0].key;
        let thread = float_opens(&mut daemon);
        pump(&mut daemon, &mut heard).await;

        for key in [chat, thread] {
            submit(&mut daemon, key);
        }
        pump(&mut daemon, &mut heard).await;
        for agent in agents.0.borrow().iter() {
            tells(agent, [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)]);
        }
        pump(&mut daemon, &mut heard).await;

        let checked = |daemon: &Daemon, key: u64| {
            let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
            chat.conversation()
                .entries()
                .iter()
                .any(|entry| matches!(entry, Entry::Checks(_)))
        };
        assert!(checked(&daemon, chat), "the chat's turn runs the trigger");
        assert!(!checked(&daemon, thread));
    });
}

#[test]
fn the_standing_threads_agent_is_told_what_it_is_and_every_project_the_human_has() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let (shop_in, notes_in) = (home.join("shop"), home.join("notes"));
        std::fs::create_dir_all(shop_in.join(crate::kept::wiki::PROJECT_WIKI)).unwrap();
        let shop = store.project(&shop_in, "shop").unwrap();
        store
            .keep_about(shop, Some("A shop that sells tea."))
            .unwrap();
        let away = store.project(Path::new("/src/away"), "put-away").unwrap();
        store.archive_project(away, true).unwrap();
        store.project(&notes_in, "notes").unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        // What it is, it is told as its session starts; the projects,
        // with the line, after the human's words.
        let told = agents.0.borrow()[0].told.join("\n\n");
        assert!(told.contains(standing::STANCE), "{told}");
        assert!(!told.contains("- shop, in"), "{told}");
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.starts_with(
                "work\n\n[Cox tells you with this line: The human's projects, as they \
                     stand now: "
            ),
            "{line}"
        );
        let projects_told = format!(
            "\n\n- shop, in {shop}\n  about: A shop that sells tea.\n  wiki: {shop}/wiki\n  \
                 open pull requests: none that Cox follows\n  chats at work or asking: none\n\
                 - notes, in {notes}\n  open pull requests: none that Cox follows\n  chats at \
                 work or asking: none\n\nThe human's habits, as Cox keeps them for you: none \
                 yet.",
            shop = shop_in.display(),
            notes = notes_in.display(),
        );
        assert!(
            line.contains(&projects_told) && line.ends_with(']'),
            "{projects_told}\nis not in:\n{line}"
        );
        assert!(!line.contains("put-away"), "{line}");
        assert!(
            !line.contains(&format!("- {COX}, in")),
            "Cox's own is no project: {line}"
        );
        // The conversation keeps the human's words alone.
        let entries = daemon
            .chat(thread)
            .unwrap()
            .conversation()
            .entries()
            .to_vec();
        assert!(
            entries.contains(&Entry::Human("work".to_owned())),
            "{entries:?}"
        );
    });
}

/// The prompts the standing thread's agent, the first started, was
/// sent since last asked.
fn thread_prompts(agents: &PlayedAgents) -> Vec<String> {
    let mut agents = agents.0.borrow_mut();
    std::iter::from_fn(|| agents[0].commands.try_recv().ok())
        .filter_map(|command| match command {
            crate::agent::Command::Prompt(prompt) => Some(prompt.text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_standing_thread_is_told_how_the_readme_starts_of_a_project_that_says_nothing() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        std::fs::write(home.join("shop/README.md"), "# Shop\n\nSells tea.\n").unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

        // It is read as the thread is first needed, apart from the
        // loop, which hears it once it is.
        let thread = float_opens(&mut daemon);
        for _ in 0..2 {
            let read = tokio::time::timeout(Duration::from_secs(30), heard.recv())
                .await
                .expect("each project that says nothing is read")
                .unwrap();
            assert!(matches!(read, Internal::Glanced { .. }), "{}", read.name());
            daemon.hear(read);
        }
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        let line = thread_prompts(&agents).join("\n");
        assert!(
            line.contains(&format!(
                "- shop, in {}\n  its README starts: Sells tea.\n  open pull requests",
                home.join("shop").display()
            )),
            "{line}"
        );
        assert!(
            line.contains(&format!(
                "- notes, in {}\n  open pull requests",
                home.join("notes").display()
            )),
            "one with no README is told with none: {line}"
        );
    });
}

#[test]
fn a_line_of_the_human_s_tells_the_standing_thread_the_projects_only_as_they_changed() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        let says = |daemon: &mut Daemon, text: &str| {
            daemon.act(ToDaemon::Submit {
                key: thread,
                text: text.to_owned(),
                attached: Vec::new(),
                step: None,
            });
        };
        let told = "[Cox tells you with this line: The human's projects";

        // Its first line tells them: no chat is at work, which it says.
        says(&mut daemon, "What was I doing?");
        pump(&mut daemon, &mut heard).await;
        let first = thread_prompts(&agents).join("\n");
        assert!(first.contains(told), "{first}");
        assert!(
            first.contains("- shop, in ") && first.contains("  chats at work or asking: none\n"),
            "{first}"
        );
        thread_ends(&agents, "Nothing.");
        pump(&mut daemon, &mut heard).await;

        // The next, and a wake, find them as told, and tell them no
        // more.
        says(&mut daemon, "And now?");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["And now?"]);
        thread_ends(&agents, "Nothing.");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        let woken = thread_prompts(&agents).join("\n");
        assert!(woken.starts_with("Woken by the schedule hourly"), "{woken}");
        assert!(!woken.contains("- shop, in "), "{woken}");
        thread_ends(&agents, "NOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;

        // A chat of the human's starts to work in a project: the next
        // line tells them again, with the chat's number and title.
        daemon.act(ToDaemon::Submit {
            key: keyed(&daemon, shop_chat.number()),
            text: "Fix the login.".to_owned(),
            attached: Vec::new(),
            step: None,
        });
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, "What goes on?");
        pump(&mut daemon, &mut heard).await;
        let third = thread_prompts(&agents).join("\n");
        assert!(
            third.starts_with("What goes on?\n\n[Cox tells you"),
            "{third}"
        );
        assert!(
            third.contains("  chats at work or asking: \"Fix the login.\" (chat 1, at work)\n"),
            "{third}"
        );
        thread_ends(&agents, "A chat works.");
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        // Its agent starts again, as coxd does, going on with its
        // session or not: its next line tells them, changed or not.
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = daemon.standing.as_ref().unwrap().key();
        daemon.act(ToDaemon::Submit {
            key: thread,
            text: "Still?".to_owned(),
            attached: Vec::new(),
            step: None,
        });
        pump(&mut daemon, &mut heard).await;
        let again = {
            let mut agents = agents.0.borrow_mut();
            let agent = agents.last_mut().unwrap();
            assert_eq!(agent.seat, Seat::Standing);
            std::iter::from_fn(|| agent.commands.try_recv().ok())
                .filter_map(|command| match command {
                    crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(again.starts_with("Still?\n\n[Cox tells you"), "{again}");
    });
}

/// A store with two projects, `shop` and `notes`, in folders of
/// `home`, each with a chat of the human's, `Chat`, and those chats.
fn shop_and_notes(home: &Path) -> (Rc<Store>, [ChatId; 2]) {
    let store = Rc::new(Store::in_memory().unwrap());
    let chats = ["shop", "notes"].map(|name| {
        let folder = home.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let project = store.project(&folder, name).unwrap();
        store.add_chat(Some(project), "Chat").unwrap()
    });
    (store, chats)
}

/// Has the standing thread's agent, or that of the chat `key`, run a
/// subagent titled `Look`, in the project it names as `project`.
fn runs_look(daemon: &mut Daemon, key: u64, project: Option<&str>) -> Result<OpenedChat, String> {
    let (answer, mut opened) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "look".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            within: Box::new(Within::Here {
                project: project.map(str::to_owned),
                worktree: None,
            }),
            brief: Box::default(),
            answer,
        },
    );
    opened.try_recv().unwrap()
}

#[test]
fn the_standing_thread_opens_a_chat_in_the_project_it_names_and_hears_its_report() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        let child = keyed(&daemon, number);
        pump(&mut daemon, &mut heard).await;

        // It is a chat of the project named, listed there as any chat,
        // project by project, with the thread as the chat it is under.
        let listing = daemon.listed.clone().unwrap();
        let listed: Vec<(usize, &str)> = listing
            .chats
            .iter()
            .map(|row| (row.project, row.name.as_str()))
            .collect();
        assert_eq!(listed, [(1, "Chat"), (1, "Look"), (2, "Chat")]);
        assert_eq!(daemon.projects[1].name, "shop");
        assert_eq!(listing.chats[1].parent, Some(thread));
        // It works in that project's folder, told what a chat of it is,
        // with what a chat of it gets, and nothing allowed with no
        // human to ask.
        {
            let agents = agents.0.borrow();
            let worker = &agents[1];
            assert_eq!(worker.cwd, home.join("shop"));
            assert_eq!(worker.seat, Seat::Project);
            let setup = worker
                .setup
                .clone()
                .expect("it is set up as its opener may");
            assert_eq!(setup.policy, Policy::default());
            assert_eq!((setup.stage, setup.tools), (StageUse::Drive, None));
            let told = worker.told.join("\n\n");
            assert!(!told.contains(standing::STANCE), "{told}");
        }
        let opened_by = daemon
            .slot(child)
            .and_then(|slot| slot.chat.as_ref())
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .any(|entry| matches!(entry, Entry::Aside(note) if note == "Opened by: Cox"));
        assert!(opened_by, "its conversation says who opened it");

        tells(
            &agents.0.borrow()[0],
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        pump(&mut daemon, &mut heard).await;
        let prompts = |agents: &PlayedAgents| {
            let mut agents = agents.0.borrow_mut();
            let mut prompts = Vec::new();
            while let Ok(command) = agents[0].commands.try_recv() {
                if let crate::agent::Command::Prompt(prompt) = command {
                    prompts.push(prompt.text);
                }
            }
            prompts
        };
        prompts(&agents);

        tells(
            &agents.0.borrow()[1],
            [
                AgentEvent::ReplyText("Found it.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(prompts(&agents), Vec::<String>::new(), "not into the talk");
        talk_rested(&mut daemon);

        let told = prompts(&agents);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with(FOUND_IT), "{}", told[0]);
        drop(daemon);

        // It is the thread's, and the project's, still once coxd
        // starts again.
        let (daemon, _) = played_daemon_of(&home, &agents, &store);
        let thread = daemon.standing.as_ref().unwrap().key();
        let child = daemon.slot(keyed(&daemon, number)).unwrap();
        assert_eq!((child.parent, child.project), (Some(thread), 1));
    });
}

#[test]
fn the_standing_thread_reaches_the_chats_it_opened_and_their_project_is_not_told_its_number() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        let child = keyed(&daemon, number);
        let peer = keyed(&daemon, shop_chat.number());
        pump(&mut daemon, &mut heard).await;
        let thread_number = store.standing().unwrap().unwrap().id.number();

        // The thread reads it, and finds it by its title and number,
        // as a subagent of its own.
        assert!(daemon.read_chat(thread, number).is_ok());
        assert_eq!(daemon.numbered(thread, number), Some(child));
        assert_eq!(
            daemon.find_subagent(thread, &Subagent::Title("Look".to_owned())),
            Ok((child, "Look".to_owned()))
        );
        let brief = daemon
            .standing_brief(thread, &jiff::tz::TimeZone::UTC)
            .projects;
        assert!(
            brief.ends_with(&format!(
                "Chats you opened, not marked done:\n- \"Look\", in shop (chat {number}, at work)\n"
            )),
            "{brief}"
        );

        // The project's other chats read it as any chat of theirs,
        // told who opened it by no number, since none reads the thread.
        assert!(daemon.read_chat(peer, number).is_ok());
        assert!(daemon.read_chat(peer, thread_number).is_err());
        let told = daemon.chats_told(1, Some(peer));
        assert_eq!(
            told,
            [format!(
                "- chat {number}: \"Look\", at work; opened by the human's standing thread"
            )]
        );
    });
}

#[test]
fn the_standing_thread_reads_every_chat_and_waits_for_and_marks_only_those_it_opened() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let (shop, notes) = (shop_chat.number(), notes_chat.number());
        daemon.act(ToDaemon::Submit {
            key: keyed(&daemon, shop),
            text: "Fix the login.".to_owned(),
            attached: Vec::new(),
            step: None,
        });
        pump(&mut daemon, &mut heard).await;
        daemon.act(ToDaemon::Resolve {
            key: keyed(&daemon, notes),
            resolved: true,
        });

        // It reads a chat of the human's in any project, at work or
        // marked done, by its number.
        let read = daemon.read_chat(thread, shop).unwrap();
        assert!(read.contains("Fix the login."), "{read}");
        assert_eq!(
            daemon.read_chat(thread, notes).as_deref(),
            Ok("Nothing was said in chat 2 yet.")
        );
        assert_eq!(
            daemon.read_chat(thread, 999),
            Err("No chat 999 is kept, in any project.".to_owned())
        );

        // What it did not open is not its to wait for or mark done.
        let not_its = "The chat \"Fix the login.\" (chat 1) is not a chat you opened: read \
                           it with read_chat, and send it a line with agent_continue. Only \
                           the chats you opened are yours to wait for, stop and mark done.";
        assert_eq!(daemon.numbered(thread, shop), None);
        assert_eq!(daemon.resolve_chat(thread, shop), Err(not_its.to_owned()));
        let (answer, mut waited) = oneshot::channel();
        daemon.asked(
            thread,
            ChatRequest::WaitChat {
                chat: shop,
                wait: no_wait(),
                answer,
            },
        );
        assert_eq!(waited.try_recv().unwrap().err().as_deref(), Some(not_its));

        // A chat of a project still reads only its project's.
        let peer = keyed(&daemon, shop);
        assert_eq!(
            daemon.read_chat(peer, notes),
            Err("This project has no chat 2.".to_owned())
        );
    });
}

/// Has the agent of the chat `key` show the human the chat kept as
/// `chat`, as `show_chat` does.
fn shows(daemon: &mut Daemon, key: u64, chat: i64) -> Result<String, String> {
    let (answer, mut shown) = oneshot::channel();
    daemon.asked(key, ChatRequest::ShowChat { chat, answer });
    shown.try_recv().unwrap()
}

/// The chats the window was told to show the human since they were
/// last read, each with whether the standing thread showed it.
fn revealed(told: &mut UnboundedReceiver<FromDaemon>) -> Vec<(u64, bool)> {
    std::iter::from_fn(|| told.try_recv().ok())
        .filter_map(|message| match message {
            FromDaemon::Reveal { key } => Some((key, false)),
            FromDaemon::ThreadShows { key } => Some((key, true)),
            _ => None,
        })
        .collect()
}

/// The standing thread, its float open in a window, in a turn a line
/// of the human's started, in which it opened the chat `Look` in
/// `shop`: the daemon, what its chats' tasks tell it, what it tells
/// the window, and the thread's key and the chat's number. The window
/// comes once the chat's agent started, so none is asked to prepare
/// a stage for it.
async fn thread_opened_look(
    home: &Path,
    agents: &Rc<PlayedAgents>,
) -> (
    Daemon,
    UnboundedReceiver<Internal>,
    UnboundedReceiver<FromDaemon>,
    u64,
    i64,
) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let (store, _) = shop_and_notes(home);
    let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
    let thread = float_opens(&mut daemon);
    submit(&mut daemon, thread);
    pump(&mut daemon, &mut heard).await;
    let look = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
    pump(&mut daemon, &mut heard).await;
    let (window, told) = unbounded_channel();
    daemon.window = Some(window);
    (daemon, heard, told, thread, look)
}

#[test]
fn the_standing_thread_shows_a_chat_in_the_window_the_human_talks_to_it_in() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, mut told, thread, look) =
            thread_opened_look(&home, &agents).await;
        let thread_number = daemon
            .standing
            .as_ref()
            .unwrap()
            .slot()
            .kept
            .unwrap()
            .number();

        // The chat it opened for the human's line, and one of theirs
        // in another project.
        assert_eq!(
            shows(&mut daemon, thread, look),
            Ok(format!(
                "Shown the chat \"Look\" (chat {look}), of the project \"shop\", in the \
                     human's window."
            ))
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(revealed(&mut told), [(keyed(&daemon, look), true)]);
        let notes = 2;
        let shown = shows(&mut daemon, thread, notes).unwrap();
        assert!(shown.contains("of the project \"notes\""), "{shown}");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(revealed(&mut told), [(keyed(&daemon, notes), true)]);

        // One the human archived comes back to the list, and is shown
        // as the thread's, not as the human's own choice.
        let archived = keyed(&daemon, notes);
        daemon.act(ToDaemon::Archive {
            key: archived,
            archived: true,
        });
        pump(&mut daemon, &mut heard).await;
        revealed(&mut told);
        assert!(shows(&mut daemon, thread, notes).is_ok());
        pump(&mut daemon, &mut heard).await;
        assert_eq!(revealed(&mut told), [(archived, true)]);
        assert!(
            daemon
                .listed
                .as_ref()
                .unwrap()
                .chats
                .iter()
                .any(|row| row.key == archived),
            "listed again, before the window is told to show it"
        );

        // No chat goes by the number, the thread's own neither, and
        // only the thread shows one.
        assert_eq!(
            shows(&mut daemon, thread, 999),
            Err("No chat 999 is kept, in any project.".to_owned())
        );
        assert!(shows(&mut daemon, thread, thread_number).is_err());
        let peer = keyed(&daemon, notes);
        let refused = shows(&mut daemon, peer, notes).unwrap_err();
        assert!(
            refused.starts_with("Only the human's standing thread"),
            "{refused}"
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(revealed(&mut told), []);
    });
}

#[test]
fn the_standing_thread_moves_no_window_the_human_does_not_talk_to_it_in() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, mut told, thread, look) =
            thread_opened_look(&home, &agents).await;
        let chat = keyed(&daemon, look);
        let mut shown = async |daemon: &mut Daemon| {
            let answered = shows(daemon, thread, look);
            pump(daemon, &mut heard).await;
            (answered, revealed(&mut told))
        };
        let unshown = |(answered, revealed): (Result<String, String>, Vec<(u64, bool)>),
                       why: &str| {
            let answered = answered.unwrap_err();
            assert!(answered.starts_with("Nothing was shown: "), "{answered}");
            assert!(answered.contains(why), "{answered}");
            assert_eq!(revealed, [], "{why}");
        };

        // The float put away: the human sees another part of Cox.
        daemon.act(ToDaemon::Float { open: false });
        unshown(
            shown(&mut daemon).await,
            "the human does not talk to you in the window now",
        );
        daemon.act(ToDaemon::Float { open: true });
        assert_eq!(shown(&mut daemon).await.1, [(chat, true)]);

        // Their last line came from their phone, the float open still.
        daemon.hear(Internal::Act {
            message: ToDaemon::Submit {
                key: thread,
                text: "And the cart?".to_owned(),
                attached: Vec::new(),
                step: None,
            },
        });
        unshown(shown(&mut daemon).await, "write from their phone");
        says(&mut daemon, thread, "Back at the Mac.");
        assert_eq!(shown(&mut daemon).await.1, [(chat, true)]);

        // The window went.
        daemon.detach();
        let answered = shows(&mut daemon, thread, look).unwrap_err();
        assert!(answered.starts_with("Nothing was shown: "), "{answered}");
        assert_eq!(daemon.thread_shows, [0; 0]);
    });
}

#[test]
fn the_standing_thread_moves_no_window_in_a_turn_cox_started() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, mut told, thread, look) =
            thread_opened_look(&home, &agents).await;

        // The thread's turn ends, then the chat's: its report starts
        // a turn of the thread, once the human's talk with it has
        // rested, with the float open still.
        tells(
            &agents.0.borrow()[0],
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        pump(&mut daemon, &mut heard).await;
        tells(
            &agents.0.borrow()[1],
            [
                AgentEvent::ReplyText("Looked.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        assert!(matches!(
            daemon.chat(thread).unwrap().conversation().turn_opener(),
            Some(Entry::Reports(_))
        ));
        revealed(&mut told);

        let answered = shows(&mut daemon, thread, look).unwrap_err();
        assert!(
            answered.starts_with(
                "Nothing was shown: this turn started on what Cox told you, not on a line \
                     of the human's"
            ),
            "{answered}"
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(revealed(&mut told), []);
    });
}

/// Has the agent of the chat `key` send the chat it names as
/// `subagent` the line `text`, as `agent_continue` does.
fn sends(
    daemon: &mut Daemon,
    key: u64,
    subagent: Subagent,
    text: &str,
) -> Result<(i64, String, Went), String> {
    let (answer, mut went_on) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::ContinueChat {
            subagent,
            text: text.to_owned(),
            answer,
        },
    );
    went_on.try_recv().unwrap()
}

#[test]
fn the_standing_thread_passes_word_to_a_chat_of_the_human_s_marked_as_its_own() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);
        let (shop, notes) = (shop_chat.number(), notes_chat.number());
        let (shop_key, notes_key) = (keyed(&daemon, shop), keyed(&daemon, notes));
        daemon.act(ToDaemon::Resolve {
            key: notes_key,
            resolved: true,
        });
        let passed = |project: &str| Went::Passed {
            project: project.to_owned(),
            took: Took::Started,
        };
        let word = "The human's standing thread, \"Cox\", which they talk to outside any \
                        project, passes this on to this chat:\n\nThe demo moved to Friday.";

        // The line goes to a chat the human opened, by its number, as
        // its agent's next turn, and shows there as the thread's.
        assert_eq!(
            sends(
                &mut daemon,
                thread,
                Subagent::Number(shop),
                "The demo moved to Friday."
            ),
            Ok((shop, "The demo moved to Friday.".to_owned(), passed("shop")))
        );
        pump(&mut daemon, &mut heard).await;
        let prompts_of = |agents: &PlayedAgents, agent: usize| -> Vec<String> {
            let mut agents = agents.0.borrow_mut();
            std::iter::from_fn(|| agents[agent].commands.try_recv().ok())
                .filter_map(|command| match command {
                    crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(prompts_of(&agents, 1), [word]);
        let entries = daemon
            .chat(shop_key)
            .unwrap()
            .conversation()
            .entries()
            .to_vec();
        assert!(
            entries.contains(&Entry::Cox(word.to_owned())),
            "{entries:?}"
        );
        // It stays the human's chat, opened by none.
        let slot = daemon.slot(shop_key).unwrap();
        assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));

        // What it replied is not reported to the thread, which reads it.
        tells(
            &agents.0.borrow()[1],
            [
                AgentEvent::ReplyText("Noted: Friday.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), Vec::<String>::new());
        let read = daemon.read_chat(thread, shop).unwrap();
        assert!(read.contains("Noted: Friday."), "{read}");

        // A chat marked done is reopened by the line.
        assert_eq!(
            sends(
                &mut daemon,
                thread,
                Subagent::Number(notes),
                "The demo moved to Friday."
            ),
            Ok((
                notes,
                "The demo moved to Friday.".to_owned(),
                passed("notes")
            ))
        );
        assert_eq!(daemon.slot(notes_key).unwrap().resolved, None);
    });
}

/// The lines the agent `index` of those `agents` plays was sent since
/// last asked: those that start a turn, then those steered into one.
fn lines_sent(agents: &PlayedAgents, index: usize) -> (Vec<String>, Vec<String>) {
    let mut agents = agents.0.borrow_mut();
    let (mut next, mut into) = (Vec::new(), Vec::new());
    while let Ok(command) = agents[index].commands.try_recv() {
        match command {
            crate::agent::Command::Prompt(prompt) => next.push(prompt.text),
            crate::agent::Command::Steer(prompt) => into.push(prompt.text),
            _ => {}
        }
    }
    (next, into)
}

/// What the lines the chat `key` holds unread say, the first first.
fn unread(daemon: &Daemon, key: u64) -> Vec<String> {
    let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
    let unread = chat.conversation().unread();
    unread.iter().map(|line| line.text.clone()).collect()
}

#[test]
fn the_human_s_lines_for_a_chat_at_work_wait_unread_and_start_its_next_turn() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        says(&mut daemon, key, "Fix the cart.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(lines_sent(&agents, 0).0, ["Fix the cart."]);

        says(&mut daemon, key, "And the tests.");
        says(&mut daemon, key, "Then the docs.");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(unread(&daemon, key), ["And the tests.", "Then the docs."]);
        assert_eq!(lines_sent(&agents, 0), (Vec::new(), Vec::new()));
        assert!(daemon.slot(key).unwrap().at_work(Instant::now()));

        let ended = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        tells(&agents.0.borrow()[0], [ended]);
        pump(&mut daemon, &mut heard).await;

        assert_eq!(unread(&daemon, key), Vec::<String>::new());
        assert_eq!(
            lines_sent(&agents, 0).0,
            ["And the tests.\n\nThen the docs."]
        );
        assert_eq!(daemon.slot(key).unwrap().state, State::Busy);
    });
}

#[test]
fn a_line_the_human_takes_back_or_stops_the_turn_under_starts_no_turn() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let key = daemon.chats.last().unwrap().key;
        says(&mut daemon, key, "Fix the cart.");
        says(&mut daemon, key, "And the tests.");
        says(&mut daemon, key, "Then the docs.");
        pump(&mut daemon, &mut heard).await;
        let chat = daemon.slot(key).unwrap().chat.as_ref().unwrap();
        let first = chat.conversation().unread()[0].id;

        daemon.act(ToDaemon::TakeBack {
            key,
            lines: vec![first],
        });
        pump(&mut daemon, &mut heard).await;
        assert_eq!(unread(&daemon, key), ["Then the docs."]);

        daemon.act(ToDaemon::Stop { key });
        let stopped = AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled);
        tells(&agents.0.borrow()[0], [stopped]);
        pump(&mut daemon, &mut heard).await;

        assert_eq!(unread(&daemon, key), Vec::<String>::new());
        assert_eq!(lines_sent(&agents, 0).0, ["Fix the cart."]);
        assert_eq!(daemon.slot(key).unwrap().state, State::Idle);
    });
}

#[test]
fn the_standing_thread_s_word_for_a_chat_at_work_is_held_or_goes_into_its_turn() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);
        let shop = shop_chat.number();
        let shop_key = keyed(&daemon, shop);
        let passes = |daemon: &mut Daemon, text: &str| {
            let (_, _, went) = sends(daemon, thread, Subagent::Number(shop), text).unwrap();
            went
        };
        let took = |took| Went::Passed {
            project: "shop".to_owned(),
            took,
        };
        let word = |text: &str| standing::word("Cox", text);
        assert_eq!(passes(&mut daemon, "The demo moved."), took(Took::Started));
        pump(&mut daemon, &mut heard).await;
        lines_sent(&agents, 1);

        // At work, with an agent that takes no line into its turn, it
        // holds the line, marked as the thread's, until its turn ends.
        assert_eq!(passes(&mut daemon, "And bring tea."), took(Took::Held));
        assert_eq!(lines_sent(&agents, 1), (Vec::new(), Vec::new()));
        turn_ends(&agents, 1, Some("Noted."));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            lines_sent(&agents, 1),
            (vec![word("And bring tea.")], Vec::new()),
            "the line held goes"
        );
        assert_eq!(thread_prompts(&agents), Vec::<String>::new(), "no report");

        // Once its agent takes lines into its turn, the next goes in,
        // marked the same, and the chat stays the human's.
        tells(
            &agents.0.borrow()[1],
            [AgentEvent::Opened {
                id: "shop-1".to_owned(),
                how: crate::agent::Opened::New,
                steers: true,
            }],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(passes(&mut daemon, "With milk."), took(Took::Steered));
        assert_eq!(
            lines_sent(&agents, 1),
            (Vec::new(), vec![word("With milk.")])
        );
        let conversation = daemon.chat(shop_key).unwrap().conversation();
        assert!(
            conversation
                .entries()
                .contains(&Entry::Cox(word("With milk."))),
            "kept as Cox's"
        );
        let slot = daemon.slot(shop_key).unwrap();
        assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));
        tells(&agents.0.borrow()[1], [AgentEvent::Steered]);
        turn_ends(&agents, 1, Some("Noted."));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), Vec::<String>::new(), "no report");
    });
}

#[test]
fn a_chat_the_standing_thread_did_not_open_takes_its_line_by_its_number_alone() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let notes = notes_chat.number();
        let shop_key = keyed(&daemon, shop_chat.number());

        // A chat it did not open goes by its number alone, and one
        // there is none of is said so.
        let by_title = sends(
            &mut daemon,
            thread,
            Subagent::Title("Chat".to_owned()),
            "Hello.",
        )
        .unwrap_err();
        assert!(
            by_title.ends_with("A chat you did not open goes by its number, as `chat`."),
            "{by_title}"
        );
        assert_eq!(
            sends(&mut daemon, thread, Subagent::Number(999), "Hello."),
            Err("No chat 999 is kept, in any project.".to_owned())
        );

        // Only the thread does: a project's chat sends a line to its
        // subagents alone.
        assert_eq!(
            sends(&mut daemon, shop_key, Subagent::Number(notes), "Hello."),
            Err("This project has no chat 2.".to_owned())
        );
    });
}

#[test]
fn a_chat_opens_in_another_project_only_as_the_standing_thread_names_one_there_is() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let peer = keyed(&daemon, shop_chat.number());
        let there = "The projects are: shop, notes.";

        assert_eq!(
            runs_look(&mut daemon, thread, None).err(),
            Some(format!(
                "Say which project the chat opens in, by its name, as `project`. {there}"
            )),
            "it is in no project a chat of its could open in"
        );
        assert_eq!(
            runs_look(&mut daemon, thread, Some("tea")).err(),
            Some(format!("No project is named \"tea\". {there}"))
        );
        assert_eq!(
            runs_look(&mut daemon, peer, Some("notes")).err().as_deref(),
            Some(
                "a subagent works in this chat's project: only the human's standing thread \
                     names another"
            )
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.chats.len(), 2, "none of those opened a chat");

        // A chat that names none opens its subagent in its own.
        let number = runs_look(&mut daemon, peer, None).unwrap().number;
        assert_eq!(daemon.slot(keyed(&daemon, number)).unwrap().project, 1);
    });
}

#[test]
fn a_phone_makes_the_standing_thread_and_reaches_it_by_its_number() {
    let store = Rc::new(Store::in_memory().unwrap());
    let home = TempDir::new();
    let (mut daemon, _told) = daemon_of(&store, &home);
    let asks = |daemon: &mut Daemon| {
        let (answer, key) = oneshot::channel();
        daemon.hear(Internal::Standing { answer });
        key.blocking_recv().unwrap().unwrap()
    };

    let thread = asks(&mut daemon);

    assert_eq!(asks(&mut daemon), thread);
    let listed = daemon.listed.clone().unwrap().standing.unwrap();
    assert_eq!(listed.key, thread, "the phone is told the list with it");
    assert_eq!(key_of(&mut daemon, listed.kept), thread);
    assert_eq!(store.chats().unwrap(), [], "no chat is kept for it");
}

/// A workflow in `home` whose one schedule, `hourly`, wakes the
/// standing thread on each hour, asking it to look, and the workflow's
/// folder.
fn hourly_wakes(home: &Path) -> PathBuf {
    let workflow = home.join("workflow");
    let triggers = workflow.join(crate::chats::trigger::TRIGGERS);
    std::fs::create_dir_all(&triggers).unwrap();
    std::fs::write(
        triggers.join("hourly.md"),
        "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: standing\n---\n\
             Look at what changed since {last}.\n",
    )
    .unwrap();
    workflow
}

/// The first of December 2026, at `time`, as `09:00`.
fn at(time: &str) -> jiff::Zoned {
    format!("2026-12-01T{time}:00[UTC]").parse().unwrap()
}

/// The wakes the standing thread's conversation keeps, each by the
/// time it woke, as `09:00`, and its line.
fn wakes(daemon: &mut Daemon) -> Vec<(String, String)> {
    let key = daemon.standing.as_ref().expect("the thread is made").key();
    let chat = daemon.chat(key).expect("its conversation is read");
    chat.conversation()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Wake(wake) => Some((
                jiff::Timestamp::from_millisecond(wake.at)
                    .unwrap()
                    .strftime("%H:%M")
                    .to_string(),
                wake.line.clone(),
            )),
            _ => None,
        })
        .collect()
}

/// Has the standing thread's agent, the last started, end its turn
/// saying `reply`.
fn thread_ends(agents: &PlayedAgents, reply: &str) {
    let agents = agents.0.borrow();
    tells(
        agents.last().expect("its agent started"),
        [
            AgentEvent::ReplyText(reply.to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
}

/// Has the agent of the chat `key` pass on, as `answer_chat` does, an
/// answer to the ask `ask` of the chat kept as `chat`, which the human
/// gave as `said`.
fn answers(
    daemon: &mut Daemon,
    key: u64,
    chat: i64,
    ask: usize,
    said: &str,
    gives: Gives,
) -> Result<String, String> {
    let (reply, mut went) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::AnswerChat {
            answer: Relayed {
                chat,
                ask,
                said: said.to_owned(),
                gives,
            },
            reply,
        },
    );
    went.try_recv().unwrap()
}

/// Has the human write `text` in the chat `key`.
fn says(daemon: &mut Daemon, key: u64, text: &str) {
    daemon.act(ToDaemon::Submit {
        key,
        text: text.to_owned(),
        attached: Vec::new(),
        step: None,
    });
}

/// The commands the agent `agent` was sent since they were last read
/// that answer what it asked.
fn answers_got(agents: &PlayedAgents, agent: usize) -> Vec<crate::agent::Command> {
    let mut agents = agents.0.borrow_mut();
    std::iter::from_fn(|| agents[agent].commands.try_recv().ok())
        .filter(|command| {
            matches!(
                command,
                crate::agent::Command::Answer(_) | crate::agent::Command::AnswerQuestion(_)
            )
        })
        .collect()
}

/// The standing thread and the chat `Look` it opened in `shop`, which
/// asks the human two questions on a card, its ask `ask`, as the
/// thread's agent, the first started, was sent the report of it, once
/// the human's talk with the thread had rested.
struct LookAsks {
    _home: TempDir,
    daemon: Daemon,
    heard: UnboundedReceiver<Internal>,
    agents: Rc<PlayedAgents>,
    thread: u64,
    child: u64,
    number: i64,
    ask: usize,
}

impl LookAsks {
    async fn new() -> Self {
        use cox_core::entry::{Question, QuestionOption};

        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        let number = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        let child = keyed(&daemon, number);
        pump(&mut daemon, &mut heard).await;
        let mut asks = Self {
            _home: home,
            daemon,
            heard,
            agents,
            thread,
            child,
            number,
            ask: 0,
        };
        asks.ends(0, "Opened \"Look\" in shop.").await;
        thread_prompts(&asks.agents);
        let option = |label: &str, description: Option<&str>| QuestionOption {
            label: label.to_owned(),
            description: description.map(str::to_owned),
        };
        let question = |header: &str, text: &str, options, multiple| Question {
            header: Some(header.to_owned()),
            text: Some(text.to_owned()),
            options,
            multiple,
            other: !multiple,
        };
        tells(
            &asks.agents.0.borrow()[1],
            [AgentEvent::Question {
                message: "Please answer the following questions.".to_owned(),
                questions: vec![
                    question(
                        "Passkey",
                        "Did the sign-in work?",
                        vec![
                            option("Worked", Some("Cox stayed up")),
                            option("Crashed", None),
                        ],
                        false,
                    ),
                    question(
                        "Sites",
                        "Which sites did you try?",
                        vec![option("GitHub", None), option("Google", None)],
                        true,
                    ),
                ],
            }],
        );
        asks.pump().await;
        talk_rested(&mut asks.daemon);
        let conversation = asks.daemon.chat(child).unwrap().conversation();
        asks.ask = conversation.asked_at().expect("it asks");
        asks
    }

    async fn pump(&mut self) {
        pump(&mut self.daemon, &mut self.heard).await;
    }

    /// The agent `agent`, the thread's being 0 and the chat's 1, ends
    /// its turn, saying `reply`.
    async fn ends(&mut self, agent: usize, reply: &str) {
        tells(
            &self.agents.0.borrow()[agent],
            [
                AgentEvent::ReplyText(reply.to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        self.pump().await;
    }

    /// Has the agent of the chat `key` pass on an answer to the card,
    /// to its ask `ask`, which the human gave as `said`.
    fn answers(
        &mut self,
        key: u64,
        ask: usize,
        said: &str,
        gives: Gives,
    ) -> Result<String, String> {
        answers(&mut self.daemon, key, self.number, ask, said, gives)
    }
}

/// The first option of the first question of [`LookAsks`], and both
/// of the second.
fn worked_on_both() -> Vec<cox_core::entry::Picked> {
    [vec![0], vec![0, 1]]
        .map(|chosen| cox_core::entry::Picked {
            chosen,
            other: None,
        })
        .to_vec()
}

#[test]
fn the_standing_thread_is_told_all_of_what_a_chat_asks_the_human() {
    on_daemon(async {
        let mut asks = LookAsks::new().await;
        let (thread, number, ask) = (asks.thread, asks.number, asks.ask);
        let asked = format!(
            "the chat \"Look\" asks the human (ask {ask}): Please answer the following \
                 questions.\n  question 1, \"Passkey\": Did the sign-in work? (takes one \
                 option, or the human's own words)\n    1. Worked: Cox stayed up\n    2. \
                 Crashed\n  question 2, \"Sites\": Which sites did you try? (takes any of the \
                 options)\n    1. GitHub\n    2. Google"
        );

        // Its report tells the thread all of what it asks, as reading
        // the chat and asking for its report do.
        let told = thread_prompts(&asks.agents);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains("The subagent \"Look\" waits for the human to answer"),
            "{}",
            told[0]
        );
        assert!(
            told[0].contains(&format!("In full, {asked}")),
            "{}",
            told[0]
        );
        let read = asks.daemon.read_chat(thread, number).unwrap();
        assert!(
            read.ends_with(&format!("It waits for the human to answer now: {asked}")),
            "{read}"
        );
        assert_eq!(
            asks.daemon.stands(asks.child).unwrap().asked.as_deref(),
            asked.strip_prefix("the chat \"Look\" ")
        );

        // No answer goes in a turn Cox started: the human has not
        // answered yet.
        let refused = asks
            .answers(thread, ask, "Worked", Gives::Picked(worked_on_both()))
            .unwrap_err();
        assert!(
            refused.starts_with(
                "This turn started on what Cox told you, not on a line of the human's"
            ),
            "{refused}"
        );
        assert_eq!(answers_got(&asks.agents, 1), []);
        asks.ends(0, "\"Look\" asks you: did the sign-in work?")
            .await;

        assert!(
            told[0].contains(&format!(
                "  chats at work or asking: \"Look\" (chat {number}, asks the human)\n  \
                     the chat \"Look\" (chat {number}) asks the human (ask {ask}): Please \
                     answer the following questions.\n    question 1, \"Passkey\": Did the \
                     sign-in work?"
            )),
            "{}",
            told[0]
        );
        says(&mut asks.daemon, thread, "What does it ask?");
        asks.pump().await;
        assert_eq!(thread_prompts(&asks.agents), ["What does it ask?"]);
    });
}

#[test]
fn the_standing_thread_passes_the_human_s_answer_on_to_the_card_of_a_chat_it_opened() {
    use cox_core::entry::QuestionAnswer;

    on_daemon(async {
        let mut asks = LookAsks::new().await;
        let (thread, number, ask) = (asks.thread, asks.number, asks.ask);
        let both = || Gives::Picked(worked_on_both());
        asks.ends(0, "\"Look\" asks you: did the sign-in work?")
            .await;
        let said = "Worked, on GitHub and Google both.";
        says(&mut asks.daemon, thread, said);
        asks.pump().await;

        // Words the human did not write pass nothing on, nor does an
        // answer to another ask, nor one the card does not take.
        let refused = asks.answers(thread, ask, "Crashed", both()).unwrap_err();
        assert!(
            refused.starts_with("The human wrote no such words here"),
            "{refused}"
        );
        let refused = asks.answers(thread, ask + 1, "Worked", both()).unwrap_err();
        assert!(refused.contains("asks something else now"), "{refused}");
        let refused = asks
            .answers(thread, ask, "Worked", Gives::Option(0))
            .unwrap_err();
        assert!(
            refused.starts_with("It asks 2 questions, and this answers 1"),
            "{refused}"
        );
        // Only the thread passes answers on.
        assert!(asks.answers(asks.child, ask, "Worked", both()).is_err());
        assert_eq!(answers_got(&asks.agents, 1), []);

        // The human's answer goes to the card, as their own on it.
        assert_eq!(
            asks.answers(thread, ask, said, both()),
            Ok(format!(
                "The chat \"Look\" (chat {number}), of the project \"shop\", took the \
                     human's answer: Worked; GitHub, Google. It goes on from there. Cox tells \
                     you its report once its turn ends and yours is not running. Tell the \
                     human their answer went, and to which chat, by its title."
            ))
        );
        let given = QuestionAnswer::Given(worked_on_both());
        assert_eq!(
            answers_got(&asks.agents, 1),
            [crate::agent::Command::AnswerQuestion(given.clone())]
        );
        let conversation = asks.daemon.chat(asks.child).unwrap().conversation();
        assert_eq!(conversation.asked_at(), None);
        let entries = conversation.entries();
        assert!(
            matches!(
                &entries[ask],
                Entry::Question { answer: Some(answer), .. } if *answer == given
            ),
            "{:?}",
            entries[ask]
        );
        // The chat shows where the answer came from.
        let from =
            format!("Answered through the standing thread \"Cox\", where the human said: {said}");
        assert!(entries.contains(&Entry::Aside(from)), "{entries:?}");
        // Answered, it takes no second answer.
        let refused = asks.answers(thread, ask, "Worked", both()).unwrap_err();
        assert!(refused.contains("asks the human nothing now"), "{refused}");

        // It goes on, and its report comes to the thread as before.
        asks.ends(0, "Passed your answer to \"Look\".").await;
        asks.ends(1, "The passkey works.").await;
        talk_rested(&mut asks.daemon);
        let told = thread_prompts(&asks.agents);
        assert!(
            told.iter().any(|told| told.contains("The passkey works.")),
            "{told:?}"
        );
    });
}

#[test]
fn the_standing_thread_passes_on_the_human_s_denial_of_a_tool_call_of_a_chat_it_did_not_open() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        // A chat the human opened asks to run a command.
        let shop = shop_chat.number();
        let shop_key = keyed(&daemon, shop);
        submit(&mut daemon, shop_key);
        pump(&mut daemon, &mut heard).await;
        tells(
            &agents.0.borrow()[1],
            [AgentEvent::PermissionRequest {
                id: "clean".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;
        let ask = daemon
            .chat(shop_key)
            .unwrap()
            .conversation()
            .asked_at()
            .expect("it asks");
        // It reports to no agent: the thread is told nothing by itself.
        assert_eq!(thread_prompts(&agents), Vec::<String>::new());

        // The human's next line in the thread tells it, with the
        // projects, and the thread passes their denial on.
        says(
            &mut daemon,
            thread,
            "What is going on? If shop asks to delete, reject it.",
        );
        pump(&mut daemon, &mut heard).await;
        let told = thread_prompts(&agents);
        assert!(
            told[0].contains(&format!(
                "  the chat \"work\" (chat {shop}) asks the human to allow a tool call \
                     (ask {ask}): rm -rf build\n    options: 1. Allow; 2. Reject\n"
            )),
            "{}",
            told[0]
        );
        let went = answers(
            &mut daemon,
            thread,
            shop,
            ask,
            "reject it",
            Gives::Option(1),
        )
        .unwrap();
        assert_eq!(
            went,
            format!(
                "The chat \"work\" (chat {shop}), of the project \"shop\", took the \
                     human's answer: Reject. It goes on from there. You did not open it, so \
                     Cox tells you no report of it: read what it does with read_chat. Tell \
                     the human their answer went, and to which chat, by its title."
            )
        );
        assert_eq!(
            answers_got(&agents, 1),
            [crate::agent::Command::Answer(
                cox_acp::PermissionAnswer::Select(1)
            )]
        );
        let conversation = daemon.chat(shop_key).unwrap().conversation();
        assert_eq!(conversation.asked_at(), None);
        assert!(
            matches!(
                &conversation.entries()[ask],
                Entry::Permission {
                    chosen: Some(1),
                    by_setup: false,
                    ..
                }
            ),
            "{:?}",
            conversation.entries()[ask]
        );
        // It stays the human's chat.
        let slot = daemon.slot(shop_key).unwrap();
        assert_eq!((slot.parent, &slot.whose), (None, &Whose::Human));
    });
}

#[test]
fn a_schedule_by_standing_wakes_the_standing_thread_on_its_text_and_opens_no_chat() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let chats = daemon.chats.len();

        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;

        // The thread is made for it, and its agent is sent the wake's
        // line as its turn: which schedule, what it asks, the projects.
        assert_eq!(daemon.chats.len(), chats, "no chat opens for the run");
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        let (when, line) = &woken[0];
        assert_eq!(when, "09:00");
        assert!(
            line.starts_with(
                "Woken by the schedule hourly, at 2026-12-01 09:00, for the first time.\n\n\
                     Look at what changed since never."
            ),
            "{line}"
        );
        assert!(line.contains("- shop, in "), "{line}");
        let sent: Vec<String> = {
            let mut agents = agents.0.borrow_mut();
            assert_eq!(agents.len(), 1);
            assert_eq!(agents[0].seat, Seat::Standing);
            std::iter::from_fn(|| agents[0].commands.try_recv().ok())
                .filter_map(|command| match command {
                    crate::agent::Command::Prompt(prompt) => Some(prompt.text),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(sent, std::slice::from_ref(line));
        assert_eq!(
            daemon
                .slot(daemon.standing.as_ref().unwrap().key())
                .unwrap()
                .state,
            State::Busy
        );

        // The same minute again, and the minutes before its next time,
        // wake it no more.
        thread_ends(&agents, "Nothing changed.");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("09:00"));
        daemon.run_schedules(&workflow, &at("09:59"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1);

        // Its next time wakes it again, in the same conversation, told
        // when it last ran, and not the projects, which stand as told.
        daemon.run_schedules(&workflow, &at("10:00"));
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2);
        assert_eq!(
            woken[1].1,
            "Woken by the schedule hourly, at 2026-12-01 10:00; it last woke you at \
                 2026-12-01 09:00.\n\nLook at what changed since 2026-12-01 09:00.\n\nWhen \
                 nothing of this needs the human, say in one line what you checked, then end \
                 your reply with a line of its own: NOTHING TO TELL. Otherwise tell them what \
                 you found, and end with no such line."
        );
        assert_eq!(agents.0.borrow().len(), 1, "the one agent goes on");
    });
}

#[test]
fn a_wake_tells_the_projects_again_once_they_changed() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Nothing changed.");
        pump(&mut daemon, &mut heard).await;

        // A chat of a project starts to work.
        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("10:00"));
        pump(&mut daemon, &mut heard).await;

        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2);
        assert!(
            woken[1].1.contains("there are none.")
                && woken[1].1.contains("\n\n- shop, in ")
                && woken[1]
                    .1
                    .contains("chats at work or asking: \"work\" (chat 1, at work)\n"),
            "{}",
            woken[1].1
        );
    });
}

/// Keeps `settings`, as `settings.json` holds them, in the data of
/// `home`.
fn settings_say(home: &Path, settings: &serde_json::Value) {
    std::fs::create_dir_all(home.join("data")).unwrap();
    std::fs::write(
        home.join("data").join(storage::Kept::Settings.place()),
        settings.to_string(),
    )
    .unwrap();
}

/// The key the daemon lists the chat kept as `kept` by.
fn kept_as(daemon: &Daemon, kept: ChatId) -> u64 {
    daemon
        .chats
        .iter()
        .find(|slot| slot.kept == Some(kept))
        .expect("the chat is listed")
        .key
}

/// Has the agent started last end its turn, saying `said`.
fn last_ends(agents: &PlayedAgents, said: &str) {
    thread_ends(agents, said);
}

/// Has the daemon look, once what happened in the chats was gathered
/// for long enough, whether to wake the standing thread on it, at
/// `time` of the first of December 2026.
fn gathered_enough(daemon: &mut Daemon, time: &str) {
    daemon.wake_on_chats(Instant::now() + standing::gathered::GATHERS, &at(time));
}

/// Has the daemon look, once the human's talk with the standing
/// thread has rested for long enough, whether to tell the thread the
/// reports of the chats it opened that were held meanwhile.
fn talk_rested(daemon: &mut Daemon) {
    daemon.tell_reports(Instant::now() + standing::SETTLES);
}

/// As [`gathered_enough`], once the human's talk with the standing
/// thread has rested for long enough too.
fn gathered_and_rested(daemon: &mut Daemon, time: &str) {
    daemon.wake_on_chats(Instant::now() + standing::SETTLES, &at(time));
}

/// What woke the standing thread, wake by wake.
fn woken_by(daemon: &mut Daemon) -> Vec<cox_core::entry::WokenBy> {
    let key = daemon.standing.as_ref().expect("the thread is made").key();
    let chat = daemon.chat(key).expect("its conversation is read");
    chat.conversation()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Wake(wake) => Some(wake.by.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_chat_whose_turn_ends_wakes_the_standing_thread_once_with_the_chat_named() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

        // A chat of a project, which the human does not look at, ends
        // its turn: nothing wakes the thread until it was gathered for
        // long enough.
        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Fixed the cart.\nIts total adds up now.");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_on_chats(Instant::now(), &at("09:01"));
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "it gathers for a while first");

        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        let (when, line) = &woken[0];
        assert_eq!(when, "09:03");
        assert!(
            line.starts_with(
                "Woken by what happened in the human's chats, at 2026-12-01 09:03.\n\nCox \
                     wakes you on this by itself, so that the human need not go and look \
                     into each chat. Look over the chats below, and tell the human what \
                     needs them: "
            ),
            "{line}"
        );
        let row = line
            .lines()
            .position(|row| row.starts_with("- \"work\" (chat 1), in shop: its turn ended at "))
            .unwrap_or_else(|| panic!("the chat is named: {line}"));
        let rows: Vec<&str> = line.lines().skip(row + 1).take(2).collect();
        assert_eq!(rows, ["  Fixed the cart.", "  Its total adds up now."]);
        // It has no quiet ending to choose: the human did not see the
        // chat end, and hears of it from the thread.
        assert!(!line.contains("NOTHING TO TELL"), "{line}");
        assert!(line.ends_with("This wake does not end quietly."), "{line}");
        assert_eq!(
            woken_by(&mut daemon),
            [cox_core::entry::WokenBy::Chats {
                chats: 1,
                ended: 1,
                named: vec!["work (shop)".to_owned()],
            }]
        );

        // Its own turn's end is nothing it is told of, and what it
        // was told of is not told again.
        last_ends(&agents, "The cart is fixed, in shop.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened(), []);
        gathered_enough(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1);
    });
}

#[test]
fn no_chat_wakes_the_standing_thread_once_the_settings_turn_it_off() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        settings_say(&home, &serde_json::json!({"standing": {"chats": false}}));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));

        // Turned off, a chat that ends is not noted, and nothing wakes
        // the thread.
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened(), []);
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "nothing wakes it");

        // Turned on again, as Cox runs, the next chat that ends is
        // noted; turned off before the wake goes, it is forgotten.
        settings_say(&home, &serde_json::json!({"standing": {"chats": true}}));
        submit(&mut daemon, notes);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened().len(), 1);
        settings_say(&home, &serde_json::json!({"standing": {"chats": false}}));
        gathered_enough(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "nothing wakes it");
        assert_eq!(daemon.gathered.happened(), []);
    });
}

#[test]
fn chats_that_end_close_together_wake_the_standing_thread_once() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);

        for chat in [shop_chat, notes_chat] {
            let key = kept_as(&daemon, chat);
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
        }
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;

        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1, "one wake for both");
        let line = &woken[0].1;
        assert!(
            line.contains(&format!(
                "\n- \"work\" (chat {}), in shop: its turn ended at ",
                shop_chat.number()
            )) && line.contains(&format!(
                "\n- \"work\" (chat {}), in notes: its turn ended at ",
                notes_chat.number()
            )),
            "{line}"
        );
        assert_eq!(
            woken_by(&mut daemon),
            [cox_core::entry::WokenBy::Chats {
                chats: 2,
                ended: 2,
                named: vec!["work (shop)".to_owned(), "work (notes)".to_owned()],
            }]
        );
    });
}

#[test]
fn a_chat_the_human_looks_at_is_not_told_to_the_standing_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let in_shop = store.project(&home.join("shop"), "shop").unwrap();
        let other = store.add_chat(Some(in_shop), "Other").unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let [shop, notes, other] =
            [shop_chat, notes_chat, other].map(|chat| kept_as(&daemon, chat));

        // The window shows one, a phone another: neither is told.
        daemon.act(ToDaemon::Shown {
            key: Some(shop),
            project: 1,
        });
        let _phone = phone_comes(&mut daemon);
        daemon.hear(Internal::ViewChat {
            id: 7,
            key: Some(notes),
        });
        for key in [shop, notes] {
            submit(&mut daemon, key);
            pump(&mut daemon, &mut heard).await;
            last_ends(&agents, "Done.");
            pump(&mut daemon, &mut heard).await;
        }
        assert_eq!(daemon.gathered.happened(), []);
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "nothing wakes it");

        // One that ended unseen, which the human looks at before the
        // thread is woken, is told no more either.
        submit(&mut daemon, other);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened().len(), 1);
        daemon.act(ToDaemon::Shown {
            key: Some(other),
            project: 1,
        });
        gathered_enough(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "the human saw it by then");
        assert_eq!(daemon.gathered.happened(), []);
    });
}

#[test]
fn the_standing_thread_is_not_woken_on_its_own_turns_nor_on_the_chats_it_opened() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, _) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = float_opens(&mut daemon);
        daemon.act(ToDaemon::Float { open: false });
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        // The thread opens a chat and ends its turn; the chat ends its
        // own, which the thread hears as its report, once, as the
        // human's talk with it has rested.
        runs_look(&mut daemon, thread, Some("shop")).unwrap();
        pump(&mut daemon, &mut heard).await;
        tells(
            &agents.0.borrow()[0],
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        pump(&mut daemon, &mut heard).await;
        tells(
            &agents.0.borrow()[1],
            [
                AgentEvent::ReplyText("Looked.".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        let reports = |daemon: &mut Daemon| {
            daemon
                .chat(thread)
                .unwrap()
                .conversation()
                .entries()
                .iter()
                .filter(|entry| matches!(entry, Entry::Reports(_)))
                .count()
        };
        assert_eq!(reports(&mut daemon), 1, "the chat reports to it");
        tells(
            &agents.0.borrow()[0],
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        pump(&mut daemon, &mut heard).await;

        assert_eq!(daemon.gathered.happened(), []);
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), [], "no wake tells it again");
        assert_eq!(reports(&mut daemon), 1);
    });
}

#[test]
fn what_the_chats_came_to_while_the_standing_thread_works_is_told_once_it_is_free() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));
        let thread = float_opens(&mut daemon);
        daemon.act(ToDaemon::Float { open: false });
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;

        // A chat ends while the thread is at work on the human's line.
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), [], "none goes while it is at work");

        // Another asks the human meanwhile, which is kept with it.
        submit(&mut daemon, notes);
        pump(&mut daemon, &mut heard).await;
        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;

        // Free, and the human's talk with it rested, it is woken once
        // on both.
        tells(
            &agents.0.borrow()[0],
            [AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)],
        );
        pump(&mut daemon, &mut heard).await;
        gathered_and_rested(&mut daemon, "09:05");
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        let line = &woken[0].1;
        assert!(
            line.contains("\n- \"work\" (chat 1), in shop: its turn ended at "),
            "{line}"
        );
        let ask = daemon
            .chat(notes)
            .unwrap()
            .conversation()
            .asks_now()
            .unwrap()
            .0;
        assert!(
            line.contains(&format!(
                "\n- \"work\" (chat {}), in notes, asks the human to allow a tool call \
                     (ask {ask}): rm -rf build\n    options: 1. Allow; 2. Reject\n",
                notes_chat.number()
            )),
            "{line}"
        );
        assert_eq!(daemon.gathered.happened(), []);
    });
}

#[test]
fn a_wake_on_a_chat_that_ended_is_never_quiet_and_one_on_an_ask_alone_may_be() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let [shop, notes] = [shop_chat, notes_chat].map(|chat| kept_as(&daemon, chat));
        let folded = |daemon: &mut Daemon| {
            let key = daemon.standing.as_ref().unwrap().key();
            let conversation = daemon.chat(key).unwrap().conversation();
            crate::chats::chat::conversation::quiet_wakes(conversation.entries(), false).len()
        };

        // A chat ends, and the thread's agent answers as if nothing
        // were to tell: the wake is found all the same, counted on its
        // pill, and not folded away.
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Hello!");
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Checked the chat.\n\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));
        assert_eq!(folded(&mut daemon), 0);

        // A chat that asks, alone, may still end quietly: what it asks
        // rings the human by itself.
        daemon.standing.as_mut().unwrap().seen();
        submit(&mut daemon, notes);
        pump(&mut daemon, &mut heard).await;
        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:10");
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2);
        assert!(
            woken[1].1.ends_with("and end with no such line."),
            "{}",
            woken[1].1
        );
        tells(
            agents
                .0
                .borrow()
                .iter()
                .find(|agent| agent.seat == Seat::Standing)
                .unwrap(),
            [
                AgentEvent::ReplyText("It asks to remove build.\n\nNOTHING TO TELL".to_owned()),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        pump(&mut daemon, &mut heard).await;
        let pill = pill(&daemon);
        assert!(matches!(pill, wire::Pill::Sleeps { .. }), "{pill:?}");
        assert_eq!(folded(&mut daemon), 1);
    });
}

#[test]
fn what_a_chat_asked_is_not_told_to_the_standing_thread_once_the_human_answered() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened().len(), 1);

        // The human answers it, from their phone's notification say,
        // and the chat goes on.
        daemon.act(ToDaemon::Choose {
            key: shop,
            index: 0,
        });
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "nothing of it holds");
    });
}

/// Has the agent started last ask the human to allow `rm -rf build`.
fn last_asks(agents: &PlayedAgents) {
    tells(
        agents.0.borrow().last().unwrap(),
        [AgentEvent::PermissionRequest {
            id: "rm".to_owned(),
            title: Some("rm -rf build".to_owned()),
            content: None,
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
        }],
    );
}

/// Has the standing thread's agent end its turn saying `reply`,
/// whichever agent started last.
fn standing_ends(agents: &PlayedAgents, reply: &str) {
    let agents = agents.0.borrow();
    tells(
        agents
            .iter()
            .find(|agent| agent.seat == Seat::Standing)
            .expect("its agent started"),
        [
            AgentEvent::ReplyText(reply.to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ],
    );
}

/// What the human did last in the chat `key` directly, if anything.
fn did(daemon: &Daemon, key: u64) -> Option<standing::direct::Did> {
    let direct = daemon.slot(key).unwrap().direct.as_ref();
    direct.map(|direct| direct.did.clone())
}

/// A daemon with the projects `shop` and `notes`, a chat of each, by
/// their keys, and the standing thread, by its key, which took a line
/// of the human's and ended its turn.
async fn thread_beside_shop_and_notes(
    home: &Path,
    agents: &Rc<PlayedAgents>,
) -> (Daemon, UnboundedReceiver<Internal>, u64, [u64; 2]) {
    let (store, chats) = shop_and_notes(home);
    let (mut daemon, mut heard) = played_daemon_of(home, agents, &store);
    let thread = float_opens(&mut daemon);
    says(&mut daemon, thread, "hello");
    pump(&mut daemon, &mut heard).await;
    thread_ends(agents, "Hello.");
    pump(&mut daemon, &mut heard).await;
    thread_prompts(agents);
    let chats = chats.map(|chat| kept_as(&daemon, chat));
    (daemon, heard, thread, chats)
}

#[test]
fn what_the_human_answers_in_a_chat_itself_is_told_to_the_standing_thread_with_its_next_line() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_asks(&agents);
        pump(&mut daemon, &mut heard).await;
        let ask = daemon
            .chat(shop)
            .unwrap()
            .conversation()
            .asked_at()
            .unwrap();

        daemon.act(ToDaemon::Choose {
            key: shop,
            index: 0,
        });
        pump(&mut daemon, &mut heard).await;

        says(&mut daemon, thread, "how is the shop?");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        let told = format!(
            "\n\n{}\n- \"work\" (chat 1), in shop, at ",
            standing::direct::DIRECT
        );
        let did = format!(
            ": the human answered what it asked, to allow a tool call (ask {ask}), \"rm -rf \
                 build\", with \"Allow\". It stands now: at work]"
        );
        assert!(
            line.starts_with("how is the shop?\n\n[Cox tells you with this line: ")
                && line.contains(&told)
                && line.ends_with(&did),
            "{line}"
        );
        assert_eq!(line.matches("\n- \"work\" (chat 1)").count(), 1, "{line}");
        // A further line has none of it.
        standing_ends(&agents, "It is at work.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "and again");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["and again"]);
    });
}

#[test]
fn what_the_human_does_in_a_chat_itself_neither_wakes_the_standing_thread_nor_counts_on_it() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        daemon.act(ToDaemon::Float { open: false });
        let mut phone = phone_comes(&mut daemon);
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_asks(&agents);
        pump(&mut daemon, &mut heard).await;
        news(&mut phone);
        let before = pill(&daemon);
        let entries = daemon.chat(thread).unwrap().conversation().entries().len();

        daemon.act(ToDaemon::Choose {
            key: shop,
            index: 0,
        });
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(
            did(&daemon, shop),
            Some(standing::direct::Did::Answered { ask: 1 })
        );
        assert_eq!(daemon.gathered.happened(), []);
        assert_eq!(wakes(&mut daemon), []);
        assert_eq!(news(&mut phone), [] as [String; 0]);
        assert_eq!(pill(&daemon), before);
        assert_eq!(
            daemon.chat(thread).unwrap().conversation().entries().len(),
            entries,
            "nothing went to the thread"
        );
        assert_eq!(thread_prompts(&agents), [] as [String; 0]);
    });
}

#[test]
fn an_answer_the_standing_thread_passes_on_is_not_told_back_to_it() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_asks(&agents);
        pump(&mut daemon, &mut heard).await;
        let ask = daemon
            .chat(shop)
            .unwrap()
            .conversation()
            .asked_at()
            .unwrap();
        says(&mut daemon, thread, "allow it");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        let went = answers(&mut daemon, thread, 1, ask, "allow it", Gives::Option(0));
        pump(&mut daemon, &mut heard).await;

        assert!(went.is_ok(), "{went:?}");
        assert_eq!(
            did(&daemon, shop),
            Some(standing::direct::Did::Wrote {
                said: "work".to_owned()
            }),
            "the answer is not held as done directly"
        );
        standing_ends(&agents, "Allowed.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "thanks");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.starts_with("thanks") && !line.contains(standing::direct::DIRECT),
            "{line}"
        );
    });
}

#[test]
fn a_line_the_human_writes_in_a_chat_the_standing_thread_opened_is_told_with_its_next_reports() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, _) = thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "look at both");
        pump(&mut daemon, &mut heard).await;
        let in_shop = runs_look(&mut daemon, thread, Some("shop")).unwrap().number;
        runs_look(&mut daemon, thread, Some("notes")).unwrap();
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "Two chats look.");
        pump(&mut daemon, &mut heard).await;
        let ends = |agent: usize| {
            tells(
                &agents.0.borrow()[agent],
                [
                    AgentEvent::ReplyText("Looked.".to_owned()),
                    AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
                ],
            );
        };
        ends(1);
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);
        standing_ends(&agents, "The shop is fine.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(cox_lines(&mut daemon, thread).len(), 1);

        let look = keyed(&daemon, in_shop);
        says(&mut daemon, look, "also look at\nthe cart");
        pump(&mut daemon, &mut heard).await;
        ends(2);
        pump(&mut daemon, &mut heard).await;
        talk_rested(&mut daemon);

        let lines = cox_lines(&mut daemon, thread);
        let [_, line] = &lines[..] else {
            panic!("the other chat reports: {lines:?}");
        };
        let told = format!(
            "\n\n{}\n- \"Look\" (chat {in_shop}), in shop, at ",
            standing::direct::DIRECT
        );
        assert!(
            line.contains(&told)
                && line.ends_with(
                    ": the human wrote it a line, which starts: \"also look at the cart\". \
                         It is theirs now, and reports to you no more. It stands now: at work"
                ),
            "{line}"
        );
        // The human reads the reports, not what Cox tells with them.
        let shown = daemon
            .chat(thread)
            .unwrap()
            .conversation()
            .entries()
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Reports(reports) => Some(reports.of.len()),
                _ => None,
            });
        assert_eq!(shown, Some(1));
        // A further line has none of it.
        standing_ends(&agents, "The notes are fine.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "thanks");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let last = sent.last().unwrap();
        assert!(!last.contains(standing::direct::DIRECT), "{last}");
    });
}

#[test]
fn a_chat_the_human_marks_done_or_archives_is_told_to_the_standing_thread_as_it_stands() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, notes]) =
            thread_beside_shop_and_notes(&home, &agents).await;

        daemon.act(ToDaemon::Resolve {
            key: shop,
            resolved: true,
        });
        daemon.act(ToDaemon::Archive {
            key: notes,
            archived: true,
        });
        pump(&mut daemon, &mut heard).await;

        says(&mut daemon, thread, "what is open?");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        let (_, rows) = line
            .split_once(standing::direct::DIRECT)
            .expect("it is told");
        let rows: Vec<&str> = rows.trim_start().lines().collect();
        let [archived, done] = &rows[..] else {
            panic!("the last first: {line}");
        };
        assert!(
            archived.starts_with("- \"Chat\" (chat 2), in notes, at ")
                && archived.ends_with(": the human archived it. It stands now: archived"),
            "{archived}"
        );
        assert!(
            done.starts_with("- \"Chat\" (chat 1), in shop, at ")
                && done.ends_with(": the human marked it done. It stands now: marked done]"),
            "{done}"
        );

        // Brought back and reopened, each is told again, as it stands.
        standing_ends(&agents, "Nothing is.");
        pump(&mut daemon, &mut heard).await;
        daemon.act(ToDaemon::Archive {
            key: notes,
            archived: false,
        });
        daemon.act(ToDaemon::Resolve {
            key: shop,
            resolved: false,
        });
        says(&mut daemon, thread, "and now?");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let line = sent.last().unwrap();
        assert!(
            line.contains(": the human reopened it. It stands now: not at work\n")
                && line.ends_with(
                    ": the human brought it back from the archive. It stands now: not at \
                         work]"
                ),
            "{line}"
        );
    });
}

#[test]
fn what_the_human_did_in_a_chat_is_kept_for_the_next_line_when_one_does_not_go() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, _]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        says(&mut daemon, thread, "look around");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);
        daemon.act(ToDaemon::Resolve {
            key: shop,
            resolved: true,
        });

        // Its agent takes no line while its turn runs.
        says(&mut daemon, thread, "and the shop?");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), [] as [String; 0]);

        standing_ends(&agents, "Looked.");
        pump(&mut daemon, &mut heard).await;
        says(&mut daemon, thread, "and the shop?");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        assert!(
            line.ends_with(": the human marked it done. It stands now: marked done]"),
            "{line}"
        );
    });
}

#[test]
fn what_changes_nothing_of_a_chat_is_not_told_to_the_standing_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, thread, [shop, notes]) =
            thread_beside_shop_and_notes(&home, &agents).await;
        daemon.act(ToDaemon::Resolve {
            key: notes,
            resolved: true,
        });
        says(&mut daemon, thread, "hello again");
        pump(&mut daemon, &mut heard).await;
        standing_ends(&agents, "Hello.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);
        let held = daemon.slot(notes).unwrap().direct.clone();

        // A choice where nothing is asked, an empty line, stopping a
        // chat that is not at work, and marking done one that is.
        daemon.act(ToDaemon::Choose {
            key: shop,
            index: 0,
        });
        says(&mut daemon, shop, "  ");
        daemon.act(ToDaemon::Stop { key: shop });
        daemon.act(ToDaemon::Resolve {
            key: notes,
            resolved: true,
        });
        pump(&mut daemon, &mut heard).await;

        assert_eq!(did(&daemon, shop), None);
        assert_eq!(daemon.slot(notes).unwrap().direct, held);
        says(&mut daemon, thread, "anything?");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(thread_prompts(&agents), ["anything?"]);
    });
}

#[test]
fn a_chat_that_ended_which_the_human_then_archived_does_not_wake_the_standing_thread() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Fixed the cart.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.gathered.happened().len(), 1);

        daemon.act(ToDaemon::Archive {
            key: shop,
            archived: true,
        });
        pump(&mut daemon, &mut heard).await;

        assert_eq!(daemon.gathered.happened(), []);
        gathered_enough(&mut daemon, "09:03");
        pump(&mut daemon, &mut heard).await;
        assert!(daemon.standing.is_none(), "nothing wakes it");
    });
}

#[test]
fn a_wake_that_comes_due_while_the_standing_thread_works_or_asks_goes_once_it_is_free() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.run_schedules(&workflow, &at("08:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Nothing changed.");
        pump(&mut daemon, &mut heard).await;
        let thread = daemon.standing.as_ref().unwrap().key();

        // The human's line has it at work as three of its times pass,
        // and then it asks them something.
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("09:00"));
        daemon.run_schedules(&workflow, &at("10:00"));
        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rm".to_owned(),
                title: Some("rm -rf build".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.slot(thread).unwrap().state, State::Asking);
        daemon.run_schedules(&workflow, &at("11:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            wakes(&mut daemon).len(),
            1,
            "none went while it was not free"
        );

        // Free again, it is woken once for the three, told when the
        // schedule last woke it, and not again until its next time.
        daemon.act(ToDaemon::Choose {
            key: thread,
            index: 0,
        });
        thread_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("11:01"));
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2);
        assert_eq!(woken[1].0, "11:01");
        assert!(
            woken[1].1.contains("it last woke you at 2026-12-01 08:00."),
            "{}",
            woken[1].1
        );
        thread_ends(&agents, "Nothing changed.");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("11:02"));
        daemon.run_schedules(&workflow, &at("11:59"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 2);
    });
}

#[test]
fn a_wake_that_waited_as_coxd_stopped_goes_once_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        {
            let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
            daemon.run_schedules(&workflow, &at("08:00"));
            pump(&mut daemon, &mut heard).await;
            tells(
                agents.0.borrow().last().unwrap(),
                [AgentEvent::Opened {
                    id: "standing-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                }],
            );
            thread_ends(&agents, "Nothing changed.");
            pump(&mut daemon, &mut heard).await;
            let thread = daemon.standing.as_ref().unwrap().key();
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            // Its time passes while it works, and coxd stops.
            daemon.run_schedules(&workflow, &at("09:00"));
            pump(&mut daemon, &mut heard).await;
            assert_eq!(wakes(&mut daemon).len(), 1);
        }

        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.run_schedules(&workflow, &at("09:20"));
        pump(&mut daemon, &mut heard).await;

        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2, "the wake that waited goes");
        assert_eq!(woken[1].0, "09:20");
        assert_eq!(
            agents.0.borrow().last().unwrap().resumes.as_deref(),
            Some("standing-1"),
            "in the session it had"
        );
    });
}

#[test]
fn a_schedule_waits_for_its_last_chat_that_goes_on_as_coxd_starts_again() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = workflow_with(
            &home,
            "sweep.md",
            "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: new\n---\nSweep.\n",
        );
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        // A turn that ended, for the store to tell one cut off by.
        rested(&mut daemon, &mut heard, &agents, "rested", None).await;
        let others = daemon.chats.len();
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.chats.len(), others + 1, "the schedule opens a chat");
        drop(daemon);

        // Its chat goes on, and is at work as the next times pass.
        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        daemon.run_schedules(&workflow, &at("10:00"));
        daemon.run_schedules(&workflow, &at("11:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.chats.len(), others + 1, "no chat opens beside it");

        // Once it ended, one chat opens for both.
        let last = agents.0.borrow().len() - 1;
        turn_ends(&agents, last, Some("Swept."));
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("11:01"));
        daemon.run_schedules(&workflow, &at("11:02"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.chats.len(), others + 2);
    });
}

#[test]
fn a_schedule_of_a_project_keeps_its_last_run_as_the_project_is_renamed() {
    on_daemon(async {
        use crate::chats::trigger::{Change, PROJECT_TRIGGERS, Scope, Trigger};

        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.act(ToDaemon::NewProject(wire::Draft {
            name: Some("shop".to_owned()),
            ..wire::Draft::default()
        }));
        daemon.settle();
        let project = &daemon.projects[1];
        let (id, folder) = (project.id.unwrap(), project.folder.clone());
        let file = folder.join(PROJECT_TRIGGERS).join("sweep.md");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: new\n---\nSweep.\n",
        )
        .unwrap();
        let sum = Trigger::read(&file, Scope::Project).unwrap().unwrap().sum;
        Change::Switch {
            folder,
            file,
            on: true,
            sum: Some(sum),
        }
        .make(storage::path(storage::Kept::Triggers).as_deref())
        .unwrap();
        let workflow = home.join("workflow");
        let others = daemon.chats.len();
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(daemon.chats.len(), others + 1);
        let last = agents.0.borrow().len() - 1;
        turn_ends(&agents, last, Some("Swept."));
        pump(&mut daemon, &mut heard).await;

        let name = "store".to_owned();
        daemon.act(ToDaemon::RenameProject { project: id, name });
        assert!(daemon.projects[1].folder.ends_with("store"));
        daemon.run_schedules(&workflow, &at("09:30"));
        assert_eq!(daemon.chats.len(), others + 1, "it ran at nine");
        daemon.run_schedules(&workflow, &at("10:30"));
        assert_eq!(daemon.chats.len(), others + 2, "ten was missed");
    });
}

#[test]
fn a_wake_coxd_went_under_goes_on_once_as_coxd_starts_again_then_shows_as_cut_off() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.run_schedules(&workflow, &at("08:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "NOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        drop(daemon);

        // The wake is kept as gone: its turn is gone on with, not sent anew.
        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        assert_eq!(prompts_of(&agents, 1), [resume::GO_ON]);
        daemon.run_schedules(&workflow, &at("09:30"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 2);
        // It ends quietly, as the wake would have.
        thread_ends(&agents, "NOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));

        daemon.run_schedules(&workflow, &at("10:00"));
        pump(&mut daemon, &mut heard).await;
        drop(daemon);
        let (daemon, _) = resumed_again(&home, &agents, &store).await;
        drop(daemon);
        let (daemon, _) = resumed_again(&home, &agents, &store).await;
        assert_eq!(agents.0.borrow().len(), 3, "it goes on once");
        let thread = daemon.standing.as_ref().unwrap().key();
        let cut = daemon.slot(thread).unwrap().cut_off().expect("cut off");
        assert!(resume::coxd_went(&cut), "{cut:?}");
    });
}

/// A phone comes that shows no chat, and what it is told.
fn phone_comes(daemon: &mut Daemon) -> UnboundedReceiver<FromDaemon> {
    let (phone, told) = unbounded_channel();
    daemon.view(7, phone);
    told
}

/// What a phone was told since last asked that is news, by its body.
fn news(told: &mut UnboundedReceiver<FromDaemon>) -> Vec<String> {
    std::iter::from_fn(|| told.try_recv().ok())
        .filter_map(|message| match message {
            FromDaemon::News { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

/// How the standing thread's pill shows it, as it was last listed.
fn pill(daemon: &Daemon) -> wire::Pill {
    daemon
        .listed
        .as_ref()
        .unwrap()
        .standing
        .as_ref()
        .unwrap()
        .pill
}

/// The pill of a thread of which `found` and `reported` turns ended
/// unseen.
fn unseen(found: u32, reported: u32) -> wire::Pill {
    wire::Pill::Unseen(Unseen { found, reported })
}

/// Has the standing thread's agent book a wake at `now`, as `wake_me`
/// does: `minutes` from then, to look at `why`.
fn books(
    daemon: &mut Daemon,
    minutes: u64,
    why: &str,
    now: &jiff::Zoned,
) -> Result<String, String> {
    let key = daemon.standing.as_ref().expect("the thread is made").key();
    daemon.book_wake(key, &crate::agent::mcp::When::In(minutes), why, now)
}

/// The wakes the standing thread booked, as they were last listed:
/// each by its number and when it is due, as `11:00`.
fn booked(daemon: &mut Daemon) -> Vec<(i64, String)> {
    daemon.settle();
    let row = daemon.listed.clone().unwrap().standing.unwrap();
    row.wakes
        .iter()
        .map(|wake| {
            let at = jiff::Timestamp::from_millisecond(wake.at).unwrap();
            (wake.id, at.strftime("%H:%M").to_string())
        })
        .collect()
}

#[test]
fn a_wake_the_standing_thread_booked_wakes_it_once_and_tells_nothing_when_it_finds_nothing() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut phone = phone_comes(&mut daemon);
        let (push, mut pushed) = unbounded_channel();
        daemon.push = Some(push);
        daemon.standing_made();

        let answered = books(
            &mut daemon,
            120,
            "Look at the review of #540.",
            &at("09:00"),
        );

        assert_eq!(
            answered.as_deref(),
            Ok(
                "Booked wake 1, due 2026-12-01 11:00; it is 2026-12-01 09:00 now.\n\nThe \
                     wakes you booked, as they stand now, each by the number cancel_wake \
                     takes:\n- wake 1, due 2026-12-01 11:00: Look at the review of #540."
            )
        );
        assert_eq!(booked(&mut daemon), [(1, "11:00".to_owned())]);
        assert_eq!(
            pill(&daemon),
            wire::Pill::Sleeps {
                next: Some(at("11:00").timestamp().as_millisecond())
            },
            "it sleeps until the wake it booked"
        );

        // Before its time it does not go.
        daemon.wake_booked(&at("10:59"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), []);

        daemon.wake_booked(&at("11:00"));
        pump(&mut daemon, &mut heard).await;

        // Its agent is sent what it booked the wake for, as its turn,
        // and how a wake that finds nothing ends.
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        assert!(
            woken[0].1.starts_with(
                "Woken by the wake you booked, at 2026-12-01 11:00: you booked it at \
                     2026-12-01 09:00, for 2026-12-01 11:00, to look at this.\n\nLook at the \
                     review of #540.\n\nThe human's projects, as they stand now: "
            ) && woken[0]
                .1
                .contains("\n\nThe human has no project yet.\n\nThe human's habits, as ")
                && woken[0].1.ends_with(
                    "\n\nWhen nothing of this needs the \
                     human, say in one line what you checked, then end your reply with a line \
                     of its own: NOTHING TO TELL. Otherwise tell them what you found, and end \
                     with no such line."
                ),
            "{}",
            woken[0].1
        );
        assert_eq!(thread_prompts(&agents), [woken[0].1.clone()]);
        let thread = daemon.standing.as_ref().unwrap().key();
        assert_eq!(
            daemon
                .chat(thread)
                .unwrap()
                .conversation()
                .turn_opener()
                .cloned(),
            Some(Entry::Wake(cox_core::entry::Wake {
                at: at("11:00").timestamp().as_millisecond(),
                by: cox_core::entry::WokenBy::Booked {
                    why: "Look at the review of #540.".to_owned(),
                },
                line: woken[0].1.clone(),
            })),
            "the conversation keeps what woke it"
        );
        // It is booked no more, and goes no second time.
        assert_eq!(booked(&mut daemon), []);
        assert_eq!(daemon.store.booked_wakes().unwrap(), []);
        assert_eq!(pill(&daemon), wire::Pill::Works);
        thread_ends(&agents, "No review yet.\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_booked(&at("11:01"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1);

        // It found nothing: no phone rings, and nothing is counted.
        assert_eq!(news(&mut phone), Vec::<String>::new());
        assert!(pushed.try_recv().is_err(), "no phone rings");
        assert_eq!(pill(&daemon), wire::Pill::Sleeps { next: None });
        assert_eq!(daemon.store.standing_unseen().unwrap(), Unseen::default());
    });
}

#[test]
fn a_booked_wake_that_finds_something_is_counted_and_the_next_of_a_schedule_or_a_booked_wake_shows()
{
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Nothing changed.\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;

        // A wake booked before the schedule's next time is the next.
        books(&mut daemon, 30, "Look at CI of #540.", &at("09:05")).unwrap();
        assert_eq!(booked(&mut daemon), [(1, "09:35".to_owned())]);
        assert_eq!(
            pill(&daemon),
            wire::Pill::Sleeps {
                next: Some(at("09:35").timestamp().as_millisecond())
            }
        );

        daemon.run_schedules(&workflow, &at("09:35"));
        daemon.wake_booked(&at("09:35"));
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(
            woken.len(),
            2,
            "the schedule is not due; the booked wake goes"
        );
        assert!(
            woken[1].1.starts_with("Woken by the wake you booked, at"),
            "{}",
            woken[1].1
        );
        thread_ends(&agents, "CI of #540 has a check that does not pass.");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(pill(&daemon), unseen(1, 0), "what it found is counted");
        daemon.act(ToDaemon::Float { open: true });
        daemon.settle();
        assert_eq!(
            pill(&daemon),
            wire::Pill::Sleeps {
                next: Some(at("10:00").timestamp().as_millisecond())
            },
            "the schedule wakes it next"
        );
    });
}

#[test]
fn the_wakes_the_standing_thread_booked_are_kept_as_coxd_starts_again_and_one_missed_goes_once() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _) = played_daemon_of(&home, &agents, &store);
        daemon.standing_made();
        books(&mut daemon, 120, "Look at the deploy.", &at("09:00")).unwrap();
        books(&mut daemon, 60, "Look at the review.", &at("09:00")).unwrap();
        drop(daemon);

        // coxd starts again long after both came due.
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        assert_eq!(
            booked(&mut daemon),
            [(2, "10:00".to_owned()), (1, "11:00".to_owned())],
            "read again, the one due first first"
        );
        daemon.wake_booked(&at("15:00"));
        pump(&mut daemon, &mut heard).await;

        // The one due first goes; the other while the thread is free.
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        assert!(
            woken[0].1.starts_with(
                "Woken by the wake you booked, at 2026-12-01 15:00: you booked it at \
                     2026-12-01 09:00, for 2026-12-01 10:00, to look at this.\n\nLook at the \
                     review.\n\nThe human's projects, as they stand now: "
            ) && woken[0].1.contains(
                "\n\nThe wakes you booked, as they stand now, each by the number \
                     cancel_wake takes:\n- wake 1, due 2026-12-01 11:00: Look at the \
                     deploy.\n\nThe human's habits, as "
            ),
            "{}",
            woken[0].1
        );
        daemon.wake_booked(&at("15:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1, "it works: the other waits");
        thread_ends(&agents, "Approved.");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_booked(&at("15:01"));
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 2);
        assert!(
            woken[1]
                .1
                .contains("\n\nLook at the deploy.\n\nThe wakes you booked: none stands now.\n\n"),
            "{}",
            woken[1].1
        );
        assert_eq!(store.booked_wakes().unwrap(), []);
        thread_ends(&agents, "Deployed.");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_booked(&at("15:02"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 2, "each went once");
    });
}

#[test]
fn a_wake_is_booked_only_by_the_standing_thread_and_within_its_limits() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, _) = played_daemon_of(&home, &agents, &store);
        daemon.standing_made();
        let now = at("09:00");

        // Too soon, too far off, and at no time.
        let soon = books(&mut daemon, 1, "Look.", &now).unwrap_err();
        assert_eq!(
            soon,
            "a wake is booked no sooner than 2 minutes from now: it is 2026-12-01 09:00 \
                 where the human is. Nothing was booked."
        );
        let far = books(&mut daemon, 30 * 24 * 60 + 1, "Look.", &now).unwrap_err();
        assert!(
            far.starts_with("a wake is booked no later than 30 days from now"),
            "{far}"
        );
        let thread = daemon.standing.as_ref().unwrap().key();
        let at_no_time = daemon
            .book_wake(
                thread,
                &crate::agent::mcp::When::At("tomorrow morning".to_owned()),
                "Look.",
                &now,
            )
            .unwrap_err();
        assert!(
            at_no_time.contains("not \"tomorrow morning\""),
            "{at_no_time}"
        );
        assert_eq!(booked(&mut daemon), []);

        // By the clock: the next time it is that time, or a day.
        for at_clock in ["08:30", "2026-12-01 21:15"] {
            daemon
                .book_wake(
                    thread,
                    &crate::agent::mcp::When::At(at_clock.to_owned()),
                    "Look.",
                    &now,
                )
                .unwrap();
        }
        assert_eq!(
            booked(&mut daemon),
            [(2, "21:15".to_owned()), (1, "08:30".to_owned())],
            "08:30 is past today: tomorrow's, after today's 21:15"
        );

        // The most at once.
        for _ in 2..standing::booked::BOOKED_MOST {
            books(&mut daemon, 60, "Look.", &now).unwrap();
        }
        let over = books(&mut daemon, 60, "Look again.", &now).unwrap_err();
        assert!(
            over.starts_with("5 wakes are booked, which is the most at once: nothing was booked.")
                && over.contains("- wake 1, due 2026-12-02 08:30: Look."),
            "{over}"
        );
        assert_eq!(booked(&mut daemon).len(), standing::booked::BOOKED_MOST);
        // Once it took one back, there is room for one.
        assert!(
            daemon
                .cancel_wake(thread, 1)
                .unwrap()
                .starts_with("Took back wake 1: it does not go.")
        );
        assert!(daemon.cancel_wake(thread, 1).is_err(), "it is gone");
        books(&mut daemon, 60, "Look again.", &now).unwrap();

        // No chat of a project books one, nor takes one back.
        let shop = keyed(&daemon, shop_chat.number());
        let refused = "only the human's standing thread books a wake";
        assert_eq!(
            daemon.book_wake(shop, &crate::agent::mcp::When::In(60), "Look.", &now),
            Err(refused.to_owned())
        );
        assert_eq!(daemon.cancel_wake(shop, 2), Err(refused.to_owned()));
        assert_eq!(booked(&mut daemon).len(), standing::booked::BOOKED_MOST);
    });
}

#[test]
fn a_booked_wake_the_human_took_back_does_not_go_and_the_thread_is_told_with_its_next_line() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let thread = float_opens(&mut daemon);
        says(&mut daemon, thread, "look at the review in an hour");
        pump(&mut daemon, &mut heard).await;
        books(&mut daemon, 60, "Look at the review.", &at("09:00")).unwrap();
        books(&mut daemon, 90, "Look at the deploy.", &at("09:00")).unwrap();
        thread_ends(&agents, "I look again at 10:00.");
        pump(&mut daemon, &mut heard).await;
        thread_prompts(&agents);

        daemon.act(ToDaemon::Unbook { wake: 1 });

        assert_eq!(booked(&mut daemon), [(2, "10:30".to_owned())]);
        assert_eq!(daemon.store.booked_wakes().unwrap().len(), 1);
        daemon.wake_booked(&at("10:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), [], "it does not go");
        // One that is not booked takes nothing back.
        daemon.act(ToDaemon::Unbook { wake: 7 });
        assert_eq!(booked(&mut daemon).len(), 1);

        // Its agent is told the wakes with its next line, as they
        // changed, and not again while they stand.
        says(&mut daemon, thread, "hello");
        pump(&mut daemon, &mut heard).await;
        let sent = thread_prompts(&agents);
        let [line] = &sent[..] else {
            panic!("one line went: {sent:?}");
        };
        // The time is told by the clock where the human is.
        assert!(
            line.starts_with(
                "hello\n\n[Cox tells you with this line: The wakes you booked, as they \
                     stand now, each by the number cancel_wake takes:\n- wake 2, due 2026-12-"
            ) && line.contains(
                ": Look at the deploy.\nThe human took back wake 1, which was due 2026-12-"
            ) && line.ends_with(
                ", for: Look at the review.\nNever book again what the human took back, \
                     unless they ask for it.]"
            ),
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
fn a_wake_that_finds_nothing_tells_the_human_nothing() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut phone = phone_comes(&mut daemon);
        let (push, mut pushed) = unbounded_channel();
        daemon.push = Some(push);

        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        assert!(
            wakes(&mut daemon)[0].1.ends_with(
                "end your reply with a line of its own: NOTHING TO TELL. Otherwise tell \
                     them what you found, and end with no such line."
            ),
            "its agent is asked for the line"
        );
        assert_eq!(pill(&daemon), wire::Pill::Works);
        thread_ends(&agents, "Checked 2 pull requests.\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(news(&mut phone), Vec::<String>::new());
        assert!(pushed.try_recv().is_err(), "no phone rings");
        assert_eq!(
            pill(&daemon),
            wire::Pill::Sleeps {
                next: Some(at("10:00").timestamp().as_millisecond())
            },
            "it sleeps until its next wake, with nothing counted"
        );
        assert_eq!(daemon.store.standing_unseen().unwrap(), Unseen::default());
        // With the schedule gone, nothing wakes it next.
        std::fs::remove_file(
            workflow
                .join(crate::chats::trigger::TRIGGERS)
                .join("hourly.md"),
        )
        .unwrap();
        daemon.run_schedules(&workflow, &at("09:01"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), wire::Pill::Sleeps { next: None });
        // What it checked stays in the conversation.
        let thread = daemon.standing.as_ref().unwrap().key();
        let chat = daemon.chat(thread).unwrap();
        assert_eq!(
            chat.conversation().turn_told(),
            Some("Checked 2 pull requests.\nNOTHING TO TELL")
        );
    });
}

#[test]
fn a_wake_that_finds_something_is_counted_and_rings_nothing() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut phone = phone_comes(&mut daemon);
        let (push, mut pushed) = unbounded_channel();
        daemon.push = Some(push);

        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "CI failed on #540.");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(pill(&daemon), unseen(1, 0));
        assert_eq!(news(&mut phone), Vec::<String>::new());
        assert!(pushed.try_recv().is_err(), "no phone rings");

        // A second wake that finds something, and a turn on a line of
        // the human's, are counted beside it, each as what it is.
        daemon.run_schedules(&workflow, &at("10:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "A review came on #540.");
        pump(&mut daemon, &mut heard).await;
        let thread = daemon.standing.as_ref().unwrap().key();
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "NOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;

        assert_eq!(pill(&daemon), unseen(2, 1));
        assert_eq!(news(&mut phone), Vec::<String>::new());
        assert!(pushed.try_recv().is_err(), "no phone rings");
        assert_eq!(
            daemon.store.standing_unseen().unwrap(),
            Unseen {
                found: 2,
                reported: 1
            }
        );
    });
}

#[test]
fn the_ruler_is_told_the_wakes_of_a_span_with_what_each_came_to_and_when_a_schedule_wakes_next() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let (store, [shop_chat, _]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let ms = |time: &str| at(time).timestamp().as_millisecond();
        let span = |daemon: &Daemon, from: &str, to: &str, now: &str| {
            daemon.pulse(ms(from), ms(to), &at(now))
        };
        // With no thread, nothing woke and nothing is due.
        assert_eq!(
            span(&daemon, "00:00", "12:00", "08:00"),
            wire::Pulse {
                from: ms("00:00"),
                to: ms("12:00"),
                ..wire::Pulse::default()
            }
        );

        // A chat ends, and the thread is woken on it and tells of it.
        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        last_ends(&agents, "Fixed the cart.");
        pump(&mut daemon, &mut heard).await;
        gathered_enough(&mut daemon, "08:03");
        pump(&mut daemon, &mut heard).await;
        // While its turn runs, the wake came to nothing yet.
        let chats = wire::Woke {
            at: ms("08:03"),
            by: cox_core::entry::WokenBy::Chats {
                chats: 1,
                ended: 1,
                named: vec!["work (shop)".to_owned()],
            },
            came: None,
            line: Some("work (shop)".to_owned()),
            entry: 0,
        };
        assert_eq!(
            span(&daemon, "00:00", "12:00", "08:03").woke,
            std::slice::from_ref(&chats)
        );
        thread_ends(&agents, "The cart is fixed, in shop.");
        pump(&mut daemon, &mut heard).await;
        let chats = wire::Woke {
            came: Some(wire::Came::Found),
            ..chats
        };

        // A schedule wakes it twice: once it finds nothing, once it
        // tells a table.
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "Checked 2 pull requests.\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("10:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(
            &agents,
            "| Item | State |\n|---|---|\n| #540 | **CI failed** |\n| #541 | Open |",
        );
        pump(&mut daemon, &mut heard).await;
        let hourly = |time: &str, came, line: Option<&str>, entry| wire::Woke {
            at: ms(time),
            by: cox_core::entry::WokenBy::Schedule {
                name: "hourly".to_owned(),
            },
            came: Some(came),
            line: line.map(str::to_owned),
            entry,
        };
        let quiet = hourly("09:00", wire::Came::Quiet, None, 2);
        let found = hourly("10:00", wire::Came::Found, Some("#540 · CI failed"), 4);

        let pulse = span(&daemon, "00:00", "13:00", "10:30");
        assert_eq!(pulse.woke, [chats, quiet.clone(), found.clone()]);
        // Its schedule's times after now, until before the span ends.
        let due = |time: &str| wire::Due {
            at: ms(time),
            name: "hourly".to_owned(),
        };
        assert_eq!(pulse.due, [due("11:00"), due("12:00")]);
        // A span is read by when the wakes woke: from its start, until
        // before its end.
        let pulse = span(&daemon, "09:00", "10:00", "10:30");
        assert_eq!(pulse.woke, [quiet]);
        assert_eq!(pulse.due, []);
        // No more than two days of it are told, the last.
        let long = daemon.pulse(0, ms("10:01"), &at("10:30"));
        assert_eq!(long.from, ms("10:01") - 48 * 60 * 60 * 1000);

        // A phone's page reads the same, as it is written.
        let (asked, answer) = oneshot::channel();
        daemon.hear(Internal::Pulse {
            from: ms("10:00"),
            to: ms("11:30"),
            answer: asked,
        });
        let told = answer.await.unwrap();
        assert_eq!(told.woke, [found]);
        assert_eq!(
            serde_json::to_value(&told.woke[0]).unwrap(),
            serde_json::json!({
                "at": ms("10:00"),
                "by": {"schedule": {"name": "hourly"}},
                "came": "found",
                "line": "#540 · CI failed",
                "entry": 4,
            })
        );
    });
}

#[test]
fn the_ruler_is_told_the_stretches_of_a_span_in_which_chats_worked() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let (store, [shop_chat, notes_chat]) = shop_and_notes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        // The chats' turns are kept by the clock, whatever time the
        // thread is woken at here.
        let clock = || jiff::Timestamp::now().as_millisecond();
        let tick = || std::thread::sleep(Duration::from_millis(2));
        let started = clock();

        let shop = keyed(&daemon, shop_chat.number());
        submit(&mut daemon, shop);
        pump(&mut daemon, &mut heard).await;
        tick();
        last_ends(&agents, "Fixed the cart.");
        pump(&mut daemon, &mut heard).await;
        let ended = clock();
        gathered_enough(&mut daemon, "08:03");
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "The cart is fixed, in shop.");
        pump(&mut daemon, &mut heard).await;

        let busy = daemon.pulse(started, ended + 1, &at("08:03")).busy;
        let [stretch] = &busy[..] else {
            panic!("one stretch: {busy:?}");
        };
        let until = stretch.until.expect("its turn ended");
        assert!(started <= stretch.from && stretch.from < until && until <= ended);
        assert_eq!(
            stretch.steps,
            [wire::Step {
                at: stretch.from,
                chats: 1
            }]
        );
        assert_eq!(
            stretch.chats,
            [wire::Worked {
                chat: shop_chat,
                title: "work".to_owned(),
                project: Some("shop".to_owned()),
                from: stretch.from,
                until: Some(until),
                asks: false,
            }]
        );
        assert_eq!(daemon.pulse(ended + 1, ended + 2, &at("08:03")).busy, []);

        tick();
        let again = clock();
        let notes = keyed(&daemon, notes_chat.number());
        submit(&mut daemon, notes);
        pump(&mut daemon, &mut heard).await;
        let (asked, answer) = oneshot::channel();
        daemon.hear(Internal::Pulse {
            from: again,
            to: clock() + 1,
            answer: asked,
        });
        let told = answer.await.unwrap();
        let [stretch] = &told.busy[..] else {
            panic!("one stretch: {:?}", told.busy);
        };
        assert_eq!(stretch.until, None);
        assert_eq!(
            serde_json::to_value(&told).unwrap()["busy"],
            serde_json::json!([{
                "from": stretch.from,
                "steps": [{"at": stretch.from, "chats": 1}],
                "chats": [{
                    "chat": notes_chat.number(),
                    "title": "work",
                    "project": "notes",
                    "from": stretch.from,
                }],
            }])
        );
    });
}

#[test]
fn the_standing_thread_rings_the_human_only_as_it_asks_them() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon(&home, &agents);
        let mut phone = phone_comes(&mut daemon);
        let (push, mut pushed) = unbounded_channel();
        daemon.push = Some(push);
        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;

        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::PermissionRequest {
                id: "rerun".to_owned(),
                title: Some("gh run rerun 7".to_owned()),
                content: None,
                options: vec!["Allow".to_owned(), "Reject".to_owned()],
            }],
        );
        pump(&mut daemon, &mut heard).await;

        assert_eq!(pill(&daemon), wire::Pill::Asks);
        assert_eq!(news(&mut phone), ["Asks you: gh run rerun 7"]);
        let notice = pushed.try_recv().expect("a phone rings");
        assert_eq!(
            (notice.title.as_str(), notice.body.as_str()),
            (standing::NAME, "Asks you: gh run rerun 7")
        );
        assert_eq!(
            notice.kept,
            daemon.store.standing().unwrap().map(|kept| kept.id)
        );

        // Answered, the turn ends as a wake that found something:
        // counted, and no ring.
        let thread = daemon.standing.as_ref().unwrap().key();
        daemon.act(ToDaemon::Choose {
            key: thread,
            index: 0,
        });
        thread_ends(&agents, "Ran the checks of #540 again.");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));
        assert_eq!(news(&mut phone), Vec::<String>::new());
        assert!(pushed.try_recv().is_err());
    });
}

#[test]
fn what_ended_in_the_standing_thread_is_unseen_until_the_human_looks() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let workflow = hourly_wakes(&home);
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let mut hour = 9;
        let mut finds = async |daemon: &mut Daemon, heard: &mut UnboundedReceiver<Internal>| {
            daemon.run_schedules(&workflow, &at(&format!("{hour:02}:00")));
            hour += 1;
            pump(daemon, heard).await;
            thread_ends(&agents, "CI failed on #540.");
            pump(daemon, heard).await;
        };
        finds(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));

        // A phone that shows the thread looks at it; what ends while
        // it does is seen as it ends.
        let thread = daemon.standing.as_ref().unwrap().key();
        let _phone = phone_comes(&mut daemon);
        daemon.hear(Internal::ViewChat {
            id: 7,
            key: Some(thread),
        });
        pump(&mut daemon, &mut heard).await;
        assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
        finds(&mut daemon, &mut heard).await;
        assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
        assert_eq!(store.standing_unseen().unwrap(), Unseen::default());

        // The phone gone, what ends is unseen again, and is kept as
        // coxd starts again.
        daemon.hear(Internal::Unview { id: 7 });
        finds(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));
        drop(daemon);
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));

        // The window's float of it, opened, looks at it, while a
        // window is there.
        let (window, _told) = unbounded_channel();
        daemon.window = Some(window);
        daemon.act(ToDaemon::Float { open: true });
        pump(&mut daemon, &mut heard).await;
        assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
        finds(&mut daemon, &mut heard).await;
        assert!(matches!(pill(&daemon), wire::Pill::Sleeps { .. }));
        // Put away, or its window gone, it is looked at no more.
        daemon.act(ToDaemon::Float { open: false });
        finds(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));
        daemon.act(ToDaemon::Float { open: true });
        daemon.detach();
        finds(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), unseen(1, 0));
    });
}

/// A daemon whose chats' agents `agents` plays, which sends its
/// telemetry to `collector`, set up as a `settings.json` would have
/// it that says `more`.
fn metered_daemon(
    home: &TempDir,
    agents: &Rc<PlayedAgents>,
    collector: &Collector,
    more: serde_json::Value,
) -> (Daemon, UnboundedReceiver<Internal>) {
    storage::keep_on_this_thread(Some(home.join("data")));
    crate::host::trash::keep_on_this_thread(Some(home.join("Trash")));
    let (mut daemon, heard) = played_daemon(home, agents);
    daemon.telemetry = collector.telemetry_with(more);
    (daemon, heard)
}

/// Opens a chat in the project of the folder `name` of `home`, made
/// if it is not there, and answers its key.
async fn chat_in(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    home: &TempDir,
    name: &str,
) -> u64 {
    let folder = home.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    daemon.act(ToDaemon::Open {
        folder: Some(folder),
    });
    pump(daemon, heard).await;
    daemon.chats.last().unwrap().key
}

/// Has the agent started `at`th tell `events`, and the daemon hear
/// them.
async fn told(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    at: usize,
    events: impl IntoIterator<Item = AgentEvent>,
) {
    tells(&agents.0.borrow()[at], events);
    pump(daemon, heard).await;
}

/// What the series of the instrument `name` whose labels are `with`
/// holds, of those `sent`.
fn held(sent: &[Series], name: &str, with: &[(&str, &str)]) -> Option<Held> {
    let with = labels(with);
    let mut of: Vec<_> = sent
        .iter()
        .filter(|series| series.name == name && series.labels == with)
        .collect();
    assert!(of.len() <= 1, "{of:?}");
    of.pop().map(|series| series.held)
}

fn opened_new() -> AgentEvent {
    AgentEvent::Opened {
        id: "session".to_owned(),
        how: crate::agent::Opened::New,
        steers: false,
    }
}

fn asks_permission() -> AgentEvent {
    AgentEvent::PermissionRequest {
        id: "rm".to_owned(),
        title: Some("rm -rf build".to_owned()),
        content: None,
        options: vec!["Allow".to_owned(), "Reject".to_owned()],
    }
}

fn usage(used: u64, micros: u64) -> AgentEvent {
    AgentEvent::Usage(cox_acp::Usage {
        used,
        size: 200_000,
        cost: Some(cox_acp::Microdollars(micros)),
    })
}

/// The series `sent` of the instruments whose names start with `of`,
/// each as its name with its labels, and what it holds.
fn series_of(sent: &[Series], of: &str) -> Vec<(String, Held)> {
    let mut series: Vec<_> = sent
        .iter()
        .filter(|series| series.name.starts_with(of))
        .map(|series| {
            let labels: Vec<_> = series
                .labels
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect();
            let name = format!("{}{{{}}}", series.name, labels.join(","));
            (name, series.held)
        })
        .collect();
    series.sort_by(|one, other| one.0.cmp(&other.0));
    series
}

/// Has the agent of the chat `key`, the first that started, take a
/// turn in which it does a thing of each kind the telemetry is told,
/// and the human answer what it asks.
async fn a_turn_of_every_kind(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    key: u64,
) {
    let tool = |id: &str, kind, result| AgentEvent::ToolCall {
        id: id.to_owned(),
        title: None,
        kind,
        content: None,
        result,
    };
    told(daemon, heard, agents, 0, [opened_new()]).await;
    submit(daemon, key);
    let works = [
        usage(50_000, 250_000),
        AgentEvent::ThoughtText("Hm.".to_owned()),
        tool("test", Some(cox_acp::ToolKind::Execute), None),
        tool("test", None, Some(ToolCallResult::Completed)),
        tool(
            "read",
            Some(cox_acp::ToolKind::Read),
            Some(ToolCallResult::Failed),
        ),
        tool("mcp", None, Some(ToolCallResult::Completed)),
        AgentEvent::PermissionDecided {
            id: "ls".to_owned(),
            title: None,
            content: None,
            options: vec!["Allow".to_owned()],
            chosen: 0,
        },
        asks_permission(),
    ];
    told(daemon, heard, agents, 0, works).await;
    daemon.act(ToDaemon::Choose { key, index: 0 });
    let asks = AgentEvent::Question {
        message: "Which?".to_owned(),
        questions: Vec::new(),
    };
    told(daemon, heard, agents, 0, [asks]).await;
    daemon.act(ToDaemon::AnswerQuestion {
        key,
        answer: cox_core::entry::QuestionAnswer::Declined,
    });
    let ends = [
        AgentEvent::Compacted(cox_acp::Compaction {
            trigger: Some(cox_acp::CompactionTrigger::Automatic),
            before: Some(190_000),
            after: Some(20_000),
            took: None,
            failed: None,
        }),
        AgentEvent::TurnTokens(cox_acp::Tokens {
            input: 1200,
            output: 300,
            cache_read: 40_000,
            cache_write: 0,
        }),
        usage(20_000, 400_000),
        AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
    ];
    told(daemon, heard, agents, 0, ends).await;
}

#[test]
fn the_telemetry_is_told_what_a_chat_s_agent_does_as_of_its_project() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        a_turn_of_every_kind(&mut daemon, &mut heard, &agents, key).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let measured = |times| Held::Measurements(times);
        let expected = [
            (
                "ask.wait{answered=yes,asked=permission,project=shop}",
                measured(1),
            ),
            (
                "ask.wait{answered=yes,asked=question,project=shop}",
                measured(1),
            ),
            (
                "asks{asked=permission,by=human,project=shop,role=human}",
                Held::Total(1.0),
            ),
            (
                "asks{asked=permission,by=policy,project=shop,role=human}",
                Held::Total(1.0),
            ),
            (
                "asks{asked=question,by=human,project=shop,role=human}",
                Held::Total(1.0),
            ),
            (
                "compactions{project=shop,result=completed,trigger=automatic}",
                Held::Total(1.0),
            ),
            ("context.used{project=shop}", measured(2)),
            ("cost{project=shop,role=human}", Held::Total(0.4)),
            ("start.duration{opened=new,project=shop}", measured(1)),
            (
                "tokens{project=shop,role=human,token=cache_read}",
                Held::Total(40_000.0),
            ),
            (
                "tokens{project=shop,role=human,token=cache_write}",
                Held::Total(0.0),
            ),
            (
                "tokens{project=shop,role=human,token=input}",
                Held::Total(1200.0),
            ),
            (
                "tokens{project=shop,role=human,token=output}",
                Held::Total(300.0),
            ),
            (
                "tool.calls{project=shop,result=completed,role=human,tool=execute}",
                Held::Total(1.0),
            ),
            (
                "tool.calls{project=shop,result=completed,role=human,tool=other}",
                Held::Total(1.0),
            ),
            (
                "tool.calls{project=shop,result=failed,role=human,tool=read}",
                Held::Total(1.0),
            ),
            ("tool.duration{tool=execute}", measured(1)),
            ("tool.duration{tool=other}", measured(1)),
            ("tool.duration{tool=read}", measured(1)),
            (
                "turn.duration{ended=done,project=shop,role=human}",
                measured(1),
            ),
            ("turn.first_output{project=shop}", measured(1)),
            ("turn.work{role=human}", measured(1)),
        ]
        .map(|(series, held)| (format!("cox.agent.{series}"), held));
        // How long the turn took is the clock's to say.
        let (time, rest): (Vec<_>, Vec<_>) = series_of(&sent, "cox.agent.")
            .into_iter()
            .partition(|(series, _)| series.starts_with("cox.agent.turn.time"));
        assert_eq!(rest, expected);
        let time: Vec<_> = time.iter().map(|(series, _)| series.as_str()).collect();
        assert_eq!(
            time,
            ["human", "subagent", "work"]
                .map(|spent| format!("cox.agent.turn.time{{role=human,spent={spent}}}"))
        );
        let chats = |stands| {
            held(
                &sent,
                "cox.daemon.chats",
                &[("project", "shop"), ("state", stands)],
            )
        };
        assert_eq!(chats("idle"), Some(Held::Now(1.0)));
        assert_eq!(chats("at_work"), Some(Held::Now(0.0)));
        assert_eq!(chats("asking"), Some(Held::Now(0.0)));
    });
}

#[test]
fn the_telemetry_is_told_a_turn_the_human_stopped_and_an_agent_that_did_not_start() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        let broken = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        told(&mut daemon, &mut heard, &agents, 0, [asks_permission()]).await;
        let asking = chats_told(&daemon, "asking");
        daemon.act(ToDaemon::Stop { key });
        let stopped = AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled);
        told(&mut daemon, &mut heard, &agents, 0, [stopped]).await;
        let failed = AgentEvent::Closed(Some("no such program".to_owned()));
        told(&mut daemon, &mut heard, &agents, 1, [failed]).await;
        assert_eq!(daemon.slot(broken).unwrap().state, State::Closed);

        let sent = collector.sent_by(&daemon.telemetry);
        let shop = ("project", "shop");
        assert_eq!(asking, 1, "while the agent asked");
        assert_eq!(
            held(
                &sent,
                "cox.agent.turn.duration",
                &[shop, ("ended", "stopped"), ("role", "human")]
            ),
            Some(Held::Measurements(1))
        );
        assert_eq!(
            held(
                &sent,
                "cox.agent.ask.wait",
                &[shop, ("asked", "permission"), ("answered", "no")]
            ),
            Some(Held::Measurements(1))
        );
        assert_eq!(
            held(&sent, "cox.agent.start.failures", &[shop]),
            Some(Held::Total(1.0))
        );
        assert_eq!(
            held(
                &sent,
                "cox.agent.start.duration",
                &[shop, ("opened", "new")]
            ),
            Some(Held::Measurements(1)),
            "the one that started"
        );
        assert_eq!(
            held(&sent, "cox.daemon.chats", &[shop, ("state", "idle")]),
            Some(Held::Now(1.0)),
            "the chat whose agent did not start is closed"
        );
    });
}

/// What the human typed, and what an agent titled or said, in the
/// turns the tests of the traces play: none of it may be in a span.
const SAID_IN_A_CHAT: [&str; 6] = ["work", "rm -rf", "build", "notes", "Which", "Hm"];

/// Has the agent of the chat `key`, the first that started, take a
/// turn in which a tool call waits for the human's permission,
/// another fails, and it asks a question and compacts its context.
async fn a_turn_to_trace(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    key: u64,
) {
    let tool = |id: &str, title: &str, kind, result| AgentEvent::ToolCall {
        id: id.to_owned(),
        title: Some(title.to_owned()),
        kind,
        content: None,
        result,
    };
    // allow-sleep: the spans are to have lengths, which are time that passed
    let pause = || std::thread::sleep(Duration::from_millis(2));
    told(daemon, heard, agents, 0, [AgentEvent::Connected]).await;
    pause();
    told(daemon, heard, agents, 0, [opened_new()]).await;
    submit(daemon, key);
    pause();
    let works = [
        AgentEvent::ThoughtText("Hm.".to_owned()),
        tool("rm", "rm -rf build", Some(cox_acp::ToolKind::Execute), None),
        asks_permission(),
    ];
    told(daemon, heard, agents, 0, works).await;
    pause();
    daemon.act(ToDaemon::Choose { key, index: 0 });
    pause();
    let goes_on = [
        tool("rm", "rm -rf build", None, Some(ToolCallResult::Completed)),
        tool(
            "read",
            "Read notes.txt",
            Some(cox_acp::ToolKind::Read),
            Some(ToolCallResult::Failed),
        ),
        AgentEvent::Question {
            message: "Which?".to_owned(),
            questions: Vec::new(),
        },
    ];
    told(daemon, heard, agents, 0, goes_on).await;
    pause();
    daemon.act(ToDaemon::AnswerQuestion {
        key,
        answer: cox_core::entry::QuestionAnswer::Declined,
    });
    pause();
    let ends = [
        AgentEvent::Compacted(cox_acp::Compaction {
            trigger: Some(cox_acp::CompactionTrigger::Automatic),
            before: None,
            after: None,
            took: Some(Duration::from_millis(1)),
            failed: None,
        }),
        AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
    ];
    told(daemon, heard, agents, 0, ends).await;
}

/// Each of `spans` as its name under the name of the span it is
/// under, sorted.
fn spans_under(spans: &[Spanned]) -> Vec<String> {
    let mut under: Vec<_> = spans
        .iter()
        .map(|span| {
            let over = spans
                .iter()
                .find(|over| over.id == span.under && over.trace == span.trace);
            let Some(over) = over else {
                assert!(span.under.is_empty(), "{span:?} is under a span not sent");
                return span.name.clone();
            };
            format!("{} < {}", span.name, over.name)
        })
        .collect();
    under.sort();
    under
}

/// The one of `spans` named `name` that carries `value` as `key`.
fn span_of<'sent>(spans: &'sent [Spanned], name: &str, with: (&str, &str)) -> &'sent Spanned {
    let mut of = spans
        .iter()
        .filter(|span| span.name == name && span.told(with.0) == Some(with.1));
    let span = of
        .next()
        .unwrap_or_else(|| panic!("no {name} with {with:?}"));
    assert!(of.next().is_none(), "two {name} with {with:?}");
    span
}

/// What `span` tells: its name, and the value of each thing it carries.
/// A key is a word of Cox's own, as `time.work`, whatever a chat said.
fn told_by(span: &Spanned) -> String {
    let values: Vec<_> = span.carries.values().map(String::as_str).collect();
    format!("{} {values:?}", span.name)
}

fn carries(span: &Spanned) -> Vec<(&str, &str)> {
    let carries = span.carries.iter();
    carries
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect()
}

#[test]
fn a_turn_is_traced_as_where_its_time_went_with_nothing_the_chat_said() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        a_turn_to_trace(&mut daemon, &mut heard, &agents, key).await;

        let spans = collector.spans_by(&daemon.telemetry);
        assert_eq!(
            spans_under(&spans),
            [
                "agent_start",
                "compaction < turn",
                "connect < agent_start",
                "first_output < turn",
                "open_session < agent_start",
                "tool_call < turn",
                "tool_call < turn",
                "turn",
                "wait < tool_call",
                "wait < turn",
            ]
        );
        let turn = span_of(&spans, "turn", ("ended", "done"));
        let start = span_of(&spans, "agent_start", ("opened", "new"));
        assert_ne!(turn.trace, start.trace);
        for span in &spans {
            assert!(span.from <= span.to, "{span:?}");
            assert_eq!(span.sender["service.name"], "coxd");
            assert_eq!(span.sender["service.instance.id"], "an-install");
            assert_eq!(span.told("project"), Some("shop"), "{span:?}");
            let over = spans.iter().find(|over| over.id == span.under);
            if let Some(over) = over {
                assert_eq!(span.trace, over.trace);
                assert!(
                    over.from <= span.from && span.to <= over.to,
                    "{span:?} in {over:?}"
                );
            }
            for said in SAID_IN_A_CHAT {
                let told = told_by(span);
                assert!(!told.contains(said), "{told} holds {said:?}");
            }
        }
        assert!(turn.to - turn.from >= 10_000_000, "the pauses of the turn");
        assert!(!turn.failed);
        let ran = span_of(&spans, "tool_call", ("tool", "execute"));
        let asked = span_of(&spans, "wait", ("asked", "permission"));
        assert_eq!(asked.under, ran.id);
        assert_eq!(asked.told("answered"), Some("true"));
        assert!(asked.to - asked.from >= 2_000_000);
        assert_eq!(ran.told("result"), Some("completed"));
        let waited: f64 = ran.told("waited").unwrap().parse().unwrap();
        #[expect(clippy::cast_precision_loss, reason = "a few milliseconds")]
        let wait = (asked.to - asked.from) as f64 / 1e9;
        assert!((waited - wait).abs() < 1e-6, "{waited} is not {wait}");
        let read = span_of(&spans, "tool_call", ("tool", "read"));
        assert!(read.failed);
        assert_eq!(
            carries(read),
            [
                ("chat", "1"),
                ("project", "shop"),
                ("result", "failed"),
                ("role", "human"),
                ("tool", "read"),
                ("waited", "0"),
            ]
        );
        let question = span_of(&spans, "wait", ("asked", "question"));
        assert_eq!(question.told("answered"), Some("true"));
        let compaction = span_of(&spans, "compaction", ("trigger", "automatic"));
        assert_eq!(compaction.to - compaction.from, 1_000_000);
        assert_eq!(compaction.told("result"), Some("completed"));
    });
}

#[test]
fn the_traces_tell_no_chat_and_no_project_s_name_the_settings_keep_out_and_none_when_off() {
    on_daemon(async {
        for (more, traced) in [
            (serde_json::json!({"chats": false, "projects": false}), true),
            (serde_json::json!({"traces": false}), false),
        ] {
            let collector = Collector::start();
            let home = TempDir::new();
            let agents = Rc::new(PlayedAgents::default());
            let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, more);
            let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

            a_turn_to_trace(&mut daemon, &mut heard, &agents, key).await;

            let spans = collector.spans_by(&daemon.telemetry);
            assert_eq!(spans.is_empty(), !traced);
            for span in &spans {
                assert_eq!(span.told("chat"), None);
                assert_eq!(span.told("project"), Some("other"));
            }
            let sent = collector.sent_by(&daemon.telemetry);
            assert!(
                held(
                    &sent,
                    "cox.agent.turn.duration",
                    &[
                        ("project", if traced { "other" } else { "shop" }),
                        ("ended", "done"),
                        ("role", "human"),
                    ]
                )
                .is_some(),
                "the metrics are sent all the same"
            );
        }
    });
}

#[test]
fn a_subagent_s_turn_names_the_turn_that_asked_for_it() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;

        asks_for_a_subagent(&mut daemon, key, Within::default()).unwrap();
        pump(&mut daemon, &mut heard).await;
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 1, [opened_new(), ends()]).await;
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;

        let spans = collector.spans_by(&daemon.telemetry);
        let turns: Vec<_> = spans.iter().filter(|span| span.name == "turn").collect();
        let [asked, subagent] = turns[..] else {
            panic!("{turns:?}");
        };
        let (asked, subagent) = if asked.after.is_empty() {
            (asked, subagent)
        } else {
            (subagent, asked)
        };
        assert_ne!(asked.trace, subagent.trace);
        assert!(subagent.under.is_empty(), "a trace of its own");
        assert_eq!(subagent.after, [(asked.trace.clone(), asked.id.clone())]);
    });
}

#[test]
fn the_telemetry_says_who_a_chat_is_among_the_chats_that_opened_each_other() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, _told, _thread, look) =
            thread_opened_look(&home, &agents).await;
        daemon.telemetry = collector.telemetry();
        let look = keyed(&daemon, look);
        asks_for_a_subagent(&mut daemon, look, Within::default()).unwrap();
        let chat = named(&daemon, "Chat");
        submit(&mut daemon, chat);
        pump(&mut daemon, &mut heard).await;

        // The thread's, its subagent's, that one's subagent's, and
        // the human's chat's, as they started.
        for agent in 0..4 {
            let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
            told(
                &mut daemon,
                &mut heard,
                &agents,
                agent,
                [opened_new(), ends],
            )
            .await;
        }

        let roles = ["below_standing", "child_of_standing", "human", "standing"];
        let sent = collector.sent_by(&daemon.telemetry);
        let mut of_turns: Vec<_> = sent
            .iter()
            .filter(|series| series.name == "cox.agent.turn.duration")
            .map(|series| series.labels["role"].as_str())
            .collect();
        of_turns.sort_unstable();
        assert_eq!(of_turns, roles);
        let spans = collector.spans_by(&daemon.telemetry);
        for role in roles {
            let turn = span_of(&spans, "turn", ("role", role));
            let start = span_of(&spans, "agent_start", ("role", role));
            assert_eq!(turn.told("chat"), start.told("chat"));
        }
    });
}

#[test]
fn a_subagent_is_told_as_one_once_coxd_starts_again_and_the_human_writes_to_it() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, _told, _thread, look) =
            thread_opened_look(&home, &agents).await;
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        for agent in 0..2 {
            told(
                &mut daemon,
                &mut heard,
                &agents,
                agent,
                [opened_new(), ends()],
            )
            .await;
        }

        let (mut again, mut heard) = started_again(&daemon, &agents);
        again.telemetry = collector.telemetry();
        pump(&mut again, &mut heard).await;
        let started = agents.0.borrow().len();
        let look = keyed(&again, look);
        submit(&mut again, look);
        pump(&mut again, &mut heard).await;
        let now = agents.0.borrow().len();
        for agent in started..now {
            told(
                &mut again,
                &mut heard,
                &agents,
                agent,
                [opened_new(), ends()],
            )
            .await;
        }

        let sent = collector.sent_by(&again.telemetry);
        let of_its_turn = [
            ("project", "shop"),
            ("ended", "done"),
            ("role", "child_of_standing"),
        ];
        assert_eq!(
            held(&sent, "cox.agent.turn.duration", &of_its_turn),
            Some(Held::Measurements(1)),
            "{:?}",
            series_of(&sent, "cox.agent.turn.duration")
        );
    });
}

#[test]
fn a_trigger_s_run_and_an_agent_that_did_not_start_are_traced() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        workflow_with(
            &home,
            "again.md",
            "---\non: turn.end\nby: this\n---\nLook at it once more.\n",
        );
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        chat_in(&mut daemon, &mut heard, &home, "shop").await;

        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
        let failed = AgentEvent::Closed(Some("no such program".to_owned()));
        told(&mut daemon, &mut heard, &agents, 1, [failed]).await;

        let spans = collector.spans_by(&daemon.telemetry);
        let ran = span_of(&spans, "trigger_run", ("on", "turn.end"));
        assert!(ran.under.is_empty() && !ran.failed);
        assert_eq!(
            carries(ran),
            [
                ("by", "this"),
                ("chat", "1"),
                ("on", "turn.end"),
                ("project", "shop"),
                ("result", "passed"),
                ("role", "human"),
                ("scope", "global"),
            ]
        );
        let starts: Vec<_> = spans
            .iter()
            .filter(|span| span.name == "agent_start")
            .collect();
        let not_started: Vec<_> = starts.iter().filter(|span| span.failed).collect();
        assert_eq!((starts.len(), not_started.len()), (2, 1));
        assert_eq!(not_started[0].told("opened"), None);
        for span in &spans {
            assert!(!format!("{:?}", span.carries).contains("Look"), "{span:?}");
        }
    });
}

/// How many chats the daemon last told its telemetry stand as
/// `stands`, in all the projects.
fn chats_told(daemon: &Daemon, stands: &str) -> u32 {
    daemon
        .chats_told
        .iter()
        .filter(|((_, told), _)| *told == stands)
        .map(|(_, count)| count)
        .sum()
}

#[test]
fn the_telemetry_is_told_no_chats_of_a_project_that_is_no_more() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        chat_in(&mut daemon, &mut heard, &home, "blog").await;
        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(chats_told(&daemon, "at_work"), 1);
        assert_eq!(chats_told(&daemon, "idle"), 1);
        let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 0, [ends]).await;
        assert_eq!(chats_told(&daemon, "idle"), 2);

        let shop = daemon.projects[daemon.slot(key).unwrap().project].id;
        daemon.act(ToDaemon::DeleteProject {
            project: shop.unwrap(),
        });
        pump(&mut daemon, &mut heard).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let chats = |project, stands| {
            held(
                &sent,
                "cox.daemon.chats",
                &[("project", project), ("state", stands)],
            )
        };
        assert_eq!(chats("shop", "at_work"), Some(Held::Now(0.0)));
        assert_eq!(chats("shop", "idle"), Some(Held::Now(0.0)));
        assert_eq!(chats("blog", "idle"), Some(Held::Now(1.0)));
        assert_eq!(chats("other", "at_work"), None);
    });
}

#[test]
fn the_telemetry_counts_the_chats_of_every_project_together_when_it_tells_no_names() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let names_off = serde_json::json!({"projects": false});
        let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, names_off);
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        chat_in(&mut daemon, &mut heard, &home, "blog").await;
        chat_in(&mut daemon, &mut heard, &home, "blog").await;
        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 0, [ends]).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let other = ("project", "other");
        assert_eq!(
            held(&sent, "cox.daemon.chats", &[other, ("state", "idle")]),
            Some(Held::Now(3.0))
        );
        assert_eq!(
            held(
                &sent,
                "cox.agent.turn.duration",
                &[other, ("ended", "done"), ("role", "human")]
            ),
            Some(Held::Measurements(1))
        );
        assert!(
            sent.iter().all(|series| series
                .labels
                .get("project")
                .is_none_or(|told| told == "other")),
            "{sent:?}"
        );
    });
}

/// Asks, as the agent of the chat `key` does, for a subagent that
/// works as `within` says.
fn asks_for_a_subagent(
    daemon: &mut Daemon,
    key: u64,
    within: Within,
) -> Result<OpenedChat, String> {
    hands_over(daemon, key, within, Brief::default())
}

/// As [`asks_for_a_subagent`], having said as much as `brief` says.
fn hands_over(
    daemon: &mut Daemon,
    key: u64,
    within: Within,
    brief: Brief,
) -> Result<OpenedChat, String> {
    let (answer, mut opened) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "look".to_owned(),
            title: Some("Look".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            within: Box::new(within),
            brief: Box::new(brief),
            answer,
        },
    );
    opened.try_recv().unwrap()
}

/// Has the agent of the chat `key`, the first that started, in a turn
/// of the human's line, read twice, search once, spend a quarter of a
/// dollar and ask the human a question, then ask for a subagent,
/// having said as much as `brief` says. The subagent's turn then
/// ends, and the turn that asked. Answers the subagent's number.
async fn a_turn_that_hands_over(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    key: u64,
    brief: Brief,
) -> i64 {
    let tool = |id: &str, kind, result| AgentEvent::ToolCall {
        id: id.to_owned(),
        title: Some("Read notes.txt".to_owned()),
        kind,
        content: None,
        result,
    };
    let (read, search) = (cox_acp::ToolKind::Read, cox_acp::ToolKind::Search);
    told(daemon, heard, agents, 0, [opened_new()]).await;
    submit(daemon, key);
    let leads_up = [
        tool("one", Some(read), Some(ToolCallResult::Completed)),
        tool("two", Some(read), Some(ToolCallResult::Failed)),
        tool("three", Some(search), Some(ToolCallResult::Completed)),
        usage(50_000, 250_000),
        tool("agent", None, None),
        AgentEvent::Question {
            message: "Which?".to_owned(),
            questions: Vec::new(),
        },
    ];
    told(daemon, heard, agents, 0, leads_up).await;
    daemon.act(ToDaemon::AnswerQuestion {
        key,
        answer: cox_core::entry::QuestionAnswer::Declined,
    });
    let look = hands_over(daemon, key, Within::default(), brief).unwrap();
    pump(daemon, heard).await;
    let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
    let works = [opened_new(), usage(1000, 50_000), ends()];
    told(daemon, heard, agents, 1, works).await;
    let asked = tool("agent", None, Some(ToolCallResult::Completed));
    told(daemon, heard, agents, 0, [asked, ends()]).await;
    look.number
}

const A_BRIEF: Brief = Brief {
    prompt: 1200,
    context: 300,
    places: 4,
};

#[test]
fn the_telemetry_is_told_how_much_an_agent_said_and_did_as_it_asked_for_a_subagent() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        let look = a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let mut told = series_of(&sent, "cox.subagent.handover");
        let lead = "cox.subagent.handover.lead";
        let ran = told
            .iter()
            .position(|(series, _)| series.contains("duration"));
        let (ran, _) = told.remove(ran.unwrap());
        assert_eq!(ran, format!("{lead}.duration{{role=human}}"));
        let expected = [
            (format!("{lead}.calls{{did=change,role=human}}"), 0.0),
            (format!("{lead}.calls{{did=execute,role=human}}"), 0.0),
            (format!("{lead}.calls{{did=fetch,role=human}}"), 0.0),
            (format!("{lead}.calls{{did=other,role=human}}"), 0.0),
            (format!("{lead}.calls{{did=read,role=human}}"), 2.0),
            (format!("{lead}.calls{{did=search,role=human}}"), 1.0),
            ("cox.subagent.handover.places{role=human}".to_owned(), 4.0),
            (
                "cox.subagent.handover.size{part=context,role=human}".to_owned(),
                300.0,
            ),
            (
                "cox.subagent.handover.size{part=prompt,role=human}".to_owned(),
                1200.0,
            ),
            ("cox.subagent.handovers{role=human}".to_owned(), 1.0),
        ]
        .map(|(series, total)| (series, Held::Total(total)));
        assert_eq!(told, expected);
        let cost = |role| {
            held(
                &sent,
                "cox.agent.cost",
                &[("project", "shop"), ("role", role)],
            )
        };
        assert_eq!(cost("human"), Some(Held::Total(0.25)));
        assert_eq!(cost("child_of_human"), Some(Held::Total(0.05)));

        let spans = collector.spans_by(&daemon.telemetry);
        let asked = span_of(&spans, "turn", ("role", "human"));
        let delegation = span_of(&spans, "delegation", ("role", "human"));
        let length = delegation.to - delegation.from;
        assert_eq!(
            (&delegation.trace, &delegation.under, length),
            (&asked.trace, &asked.id, 0)
        );
        let look = look.to_string();
        let mut carried = carries(delegation);
        carried.retain(|(key, _)| *key != "lead.seconds");
        assert_eq!(
            carried,
            [
                ("chat", "1"),
                ("child", look.as_str()),
                ("context.bytes", "300"),
                ("lead.change", "0"),
                ("lead.cost", "0.25"),
                ("lead.delegations", "0"),
                ("lead.execute", "0"),
                ("lead.fetch", "0"),
                ("lead.other", "0"),
                ("lead.questions", "1"),
                ("lead.read", "2"),
                ("lead.search", "1"),
                ("places", "4"),
                ("project", "shop"),
                ("prompt.bytes", "1200"),
                ("role", "human"),
            ]
        );
        let of_the_turn = |turn: &Spanned| {
            ["cost", "questions", "delegations"].map(|key| turn.told(key).map(str::to_owned))
        };
        let all = |told: [&str; 3]| told.map(|told| Some(told.to_owned()));
        assert_eq!(of_the_turn(asked), all(["0.25", "1", "1"]));
        assert_eq!(asked.told("prompt.bytes"), None);

        let first = span_of(&spans, "turn", ("role", "child_of_human"));
        assert_eq!(first.told("chat"), Some(look.as_str()));
        assert_eq!(of_the_turn(first), all(["0.05", "0", "0"]));
        assert_eq!(first.after, [(asked.trace.clone(), asked.id.clone())]);
        let mut handed: Vec<_> = carries(delegation);
        handed.retain(|(key, _)| !["chat", "child", "project", "role"].contains(key));
        for (key, told) in handed {
            assert_eq!(first.told(key), Some(told), "{key}");
        }
        for span in &spans {
            let told = told_by(span);
            for said in SAID_IN_A_CHAT.into_iter().chain(["look", "Look", "Read"]) {
                assert!(!told.contains(said), "{told} holds {said:?}");
            }
        }
    });
}

#[test]
fn a_turn_that_waits_for_a_subagent_is_told_as_waiting_and_not_as_work() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        // allow-sleep: the wait and the work are to have lengths, which are time that passed
        let pause = || std::thread::sleep(Duration::from_millis(5));
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);

        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        let look = hands_over(&mut daemon, key, Within::default(), A_BRIEF).unwrap();
        pump(&mut daemon, &mut heard).await;
        told(&mut daemon, &mut heard, &agents, 1, [opened_new()]).await;
        let (answer, waited) = oneshot::channel();
        let (wait, waited) = Wait::for_subagent(waited);
        let chat = look.number;
        daemon.asked(key, ChatRequest::WaitChat { chat, wait, answer });
        pause();
        told(&mut daemon, &mut heard, &agents, 1, [ends()]).await;
        waited.await.unwrap().unwrap();
        pause();
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let seconds = |role, spent| {
            let with = [("role", role), ("spent", spent)];
            match held(&sent, "cox.agent.turn.time", &with) {
                Some(Held::Total(seconds)) => seconds,
                other => panic!("the time of {role} on {spent} is {other:?}"),
            }
        };
        assert!(seconds("human", "subagent") >= 0.005, "the first pause");
        assert!(seconds("human", "work") >= 0.005, "the second pause");
        let none = |role, spent| seconds(role, spent).to_bits() == 0.0_f64.to_bits();
        assert!(none("human", "human"));
        assert!(
            none("child_of_human", "subagent"),
            "the subagent worked while the agent that opened it waited"
        );
        assert!(seconds("child_of_human", "work") >= 0.005);
        for role in ["human", "child_of_human"] {
            let work = held(&sent, "cox.agent.turn.work", &[("role", role)]);
            assert_eq!(work, Some(Held::Measurements(1)), "{role}");
        }

        let spans = collector.spans_by(&daemon.telemetry);
        let turn = span_of(&spans, "turn", ("role", "human"));
        let time = |key| -> f64 { turn.told(key).unwrap().parse().unwrap() };
        assert!(time("time.subagent") >= 0.005);
        let parts = time("time.work") + time("time.human") + time("time.subagent");
        #[expect(clippy::cast_precision_loss, reason = "a few milliseconds")]
        let length = (turn.to - turn.from) as f64 / 1e9;
        assert!(
            (parts - length).abs() < 1e-6,
            "{parts} is not the turn's {length}"
        );
    });
}

#[test]
fn the_telemetry_is_told_the_lines_a_subagent_is_sent_after_the_one_that_opened_it() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        let look = a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

        // The subagent's agent ended with its turn, and starts again
        // for the line.
        let child = keyed(&daemon, look);
        submit(&mut daemon, child);
        let ends = AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 2, [opened_new(), ends]).await;
        continue_look(&mut daemon, key, "And the tests.").unwrap();
        continue_look(&mut daemon, key, "And the documents.").unwrap();
        submit(&mut daemon, key);
        pump(&mut daemon, &mut heard).await;

        let sent = collector.sent_by(&daemon.telemetry);
        let role = "role=child_of_human";
        let expected = [
            (format!("cox.subagent.lines{{from=human,{role}}}"), 1.0),
            (format!("cox.subagent.lines{{from=parent,{role}}}"), 2.0),
        ]
        .map(|(series, total)| (series, Held::Total(total)));
        assert_eq!(
            series_of(&sent, "cox.subagent.lines"),
            expected,
            "not the line that opened it, nor a line to the chat that did"
        );
    });
}

#[test]
fn a_delegation_names_no_chat_when_the_settings_keep_the_chats_numbers_out() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let chats_off = serde_json::json!({"chats": false});
        let (mut daemon, mut heard) = metered_daemon(&home, &agents, &collector, chats_off);
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        a_turn_that_hands_over(&mut daemon, &mut heard, &agents, key, A_BRIEF).await;

        let spans = collector.spans_by(&daemon.telemetry);
        let delegation = span_of(&spans, "delegation", ("role", "human"));
        assert_eq!(delegation.told("prompt.bytes"), Some("1200"));
        assert_eq!(delegation.told("child"), None);
        assert_eq!(delegation.told("chat"), None);
    });
}

#[test]
fn the_telemetry_is_told_the_subagents_asked_for_those_at_work_and_how_long_one_lasted() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        let look = asks_for_a_subagent(&mut daemon, key, Within::default()).unwrap();
        let elsewhere = Within::Here {
            project: Some("elsewhere".to_owned()),
            worktree: None,
        };
        asks_for_a_subagent(&mut daemon, key, elsewhere).unwrap_err();
        pump(&mut daemon, &mut heard).await;
        daemon.take_stock(Instant::now());
        let at_work = daemon.stock.told(Gauge::SubagentsAtWork, &["shop"]);
        let ends = [
            AgentEvent::ReplyText("Found it.".to_owned()),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ];
        told(&mut daemon, &mut heard, &agents, 1, ends).await;
        daemon.take_stock(Instant::now());

        let look = keyed(&daemon, look.number);
        assert_eq!(resolved(&daemon, look), Some(ResolvedBy::Agent));
        assert_eq!(at_work, Some(1), "while it worked");
        let sent = collector.sent_by(&daemon.telemetry);
        let here = "where=here,worktree=no";
        let mut told = series_of(&sent, "cox.subagent");
        told.retain(|(series, _)| !series.starts_with("cox.subagent.handover"));
        assert_eq!(
            told,
            [
                (
                    "cox.subagent.duration{by=agent,project=shop}".to_owned(),
                    Held::Measurements(1)
                ),
                (
                    format!("cox.subagent.opens{{project=shop,result=failed,{here}}}"),
                    Held::Total(1.0)
                ),
                (
                    format!("cox.subagent.opens{{project=shop,result=opened,{here}}}"),
                    Held::Total(1.0)
                ),
                (
                    "cox.subagents.at_work{project=shop}".to_owned(),
                    Held::Now(0.0)
                ),
            ]
        );
    });
}

/// A workflow of `home` with the trigger `name`, whose file says
/// `said`, which the settings of `home` name as the human's.
fn workflow_with(home: &Path, name: &str, said: &str) -> PathBuf {
    let workflow = home.join("workflow");
    let triggers = workflow.join(crate::chats::trigger::TRIGGERS);
    std::fs::create_dir_all(&triggers).unwrap();
    std::fs::write(triggers.join(name), said).unwrap();
    std::fs::create_dir_all(home.join("data")).unwrap();
    std::fs::write(
        home.join("data").join(storage::Kept::Settings.place()),
        serde_json::json!({ "workflow": workflow }).to_string(),
    )
    .unwrap();
    workflow
}

#[test]
fn the_telemetry_is_told_the_triggers_that_ran_and_how_their_runs_ended() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        workflow_with(
            &home,
            "again.md",
            "---\non: turn.end\nby: this\n---\nLook at it once more.\n",
        );
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;

        told(&mut daemon, &mut heard, &agents, 0, [opened_new()]).await;
        submit(&mut daemon, key);
        let ends = || AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn);
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;
        told(&mut daemon, &mut heard, &agents, 0, [ends()]).await;

        let sent = collector.sent_by(&daemon.telemetry);
        assert_eq!(
            series_of(&sent, "cox.trigger."),
            [
                (
                    "cox.trigger.fires{by=this,on=turn.end,project=shop,scope=global}".to_owned(),
                    Held::Total(1.0)
                ),
                (
                    "cox.trigger.run.duration{by=this,result=passed}".to_owned(),
                    Held::Measurements(1)
                ),
            ]
        );
    });
}

#[test]
fn the_telemetry_is_told_a_schedule_that_ran_and_once_that_it_waits_for_its_last_run() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let workflow = workflow_with(
            &home,
            "sweep.md",
            "---\non: {schedule: {cron: \"0 * * * *\"}}\nby: new\n---\nSweep.\n",
        );
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        pump(&mut daemon, &mut heard).await;

        daemon.run_schedules(&workflow, &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("10:00"));
        daemon.run_schedules(&workflow, &at("11:00"));
        pump(&mut daemon, &mut heard).await;

        let own = daemon.projects[0].name.clone();
        let sent = collector.sent_by(&daemon.telemetry);
        assert_eq!(
            series_of(&sent, "cox.schedule."),
            [
                (
                    format!("cox.schedule.runs{{project={own},result=ran}}"),
                    Held::Total(1.0)
                ),
                (
                    format!("cox.schedule.runs{{project={own},result=waited}}"),
                    Held::Total(1.0)
                ),
            ]
        );
    });
}

#[test]
fn the_telemetry_is_told_the_wakes_of_the_standing_thread_and_what_its_turns_came_to() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let workflow = hourly_wakes(&home);
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));

        daemon.run_schedules(&workflow, &at("08:00"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, crate::chats::chat::conversation::QUIET);
        pump(&mut daemon, &mut heard).await;
        let thread = daemon.standing.as_ref().unwrap().key();
        submit(&mut daemon, thread);
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("09:00"));
        daemon.run_schedules(&workflow, &at("10:00"));
        thread_ends(&agents, "Done.");
        pump(&mut daemon, &mut heard).await;
        daemon.run_schedules(&workflow, &at("10:01"));
        pump(&mut daemon, &mut heard).await;
        thread_ends(&agents, "#540's CI failed.");
        pump(&mut daemon, &mut heard).await;
        daemon.take_stock(Instant::now());

        let sent = collector.sent_by(&daemon.telemetry);
        let total = |times| Held::Total(times);
        let expected = [
            ("turns{came=found}", total(1.0)),
            ("turns{came=quiet}", total(1.0)),
            ("turns{came=reported}", total(1.0)),
            ("wakes.booked{}", Held::Now(0.0)),
            ("wakes{by=schedule,result=waited}", total(1.0)),
            ("wakes{by=schedule,result=woke}", total(2.0)),
        ]
        .map(|(series, held)| (format!("cox.standing.{series}"), held));
        assert_eq!(series_of(&sent, "cox.standing."), expected);
    });
}

#[test]
fn the_telemetry_is_told_ci_that_ended_how_long_it_ran_and_how_the_calls_of_gh_went() {
    use crate::project::github::{CheckState, Problem};
    on_daemon(async {
        let collector = Collector::start();
        let mut chat = Opener::new(&[]).await;
        chat.daemon.telemetry = collector.telemetry();
        submit(&mut chat.daemon, chat.key);
        chat.pump().await;
        let opens = [
            opens_423(),
            AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
        ];
        tells(&chat.agent(None), opens);
        chat.pump().await;
        let own = chat.daemon.projects[0].name.clone();

        let (pull, status) = pull_423();
        let now = Instant::now();
        assert_eq!(chat.daemon.due_pulls(now), std::slice::from_ref(&pull));
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Pending)), now);
        chat.daemon.take_stock(now);
        let draft = |checks| {
            chat.daemon
                .stock
                .told(Gauge::Pulls, &[&own, "draft", checks])
        };
        assert_eq!((draft("pending"), draft("failed")), (Some(1), None));
        chat.daemon.pulled(&pull, Err(Problem::TimedOut), now);
        chat.daemon
            .pulled(&pull, Ok(status(CheckState::Failed)), now);
        chat.pump().await;
        chat.daemon.take_stock(now);

        let sent = collector.sent_by(&chat.daemon.telemetry);
        let total = |times| Held::Total(times);
        assert_eq!(
            series_of(&sent, "cox.ci."),
            [
                (
                    "cox.ci.duration{outcome=failed}".to_owned(),
                    Held::Measurements(1)
                ),
                (
                    format!("cox.ci.ends{{outcome=failed,project={own},told=yes}}"),
                    total(1.0)
                ),
            ]
        );
        assert_eq!(
            series_of(&sent, "cox.gh."),
            [
                (
                    "cox.gh.calls{operation=view,result=ok}".to_owned(),
                    total(2.0)
                ),
                (
                    "cox.gh.calls{operation=view,result=timeout}".to_owned(),
                    total(1.0)
                ),
            ]
        );
        assert_eq!(
            series_of(&sent, "cox.pulls"),
            [
                (
                    format!("cox.pulls{{checks=failed,project={own},state=draft}}"),
                    Held::Now(1.0)
                ),
                (
                    format!("cox.pulls{{checks=pending,project={own},state=draft}}"),
                    Held::Now(0.0)
                ),
            ]
        );
    });
}

#[test]
fn the_telemetry_is_told_news_not_pushed_to_a_phone_that_shows_its_chat() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) =
            metered_daemon(&home, &agents, &collector, serde_json::json!({}));
        let key = chat_in(&mut daemon, &mut heard, &home, "shop").await;
        let _phone = phone_comes(&mut daemon);
        let (push, mut pushed) = unbounded_channel();
        daemon.push = Some(push);
        let news = || FromDaemon::News {
            key,
            name: "Chat 1".to_owned(),
            body: "CI failed".to_owned(),
        };

        daemon.push(&news());
        daemon.view_chat(7, Some(key));
        daemon.push(&news());

        assert!(pushed.try_recv().is_ok(), "the first went");
        assert!(pushed.try_recv().is_err(), "the second did not");
        let sent = collector.sent_by(&daemon.telemetry);
        assert_eq!(
            series_of(&sent, "cox.push."),
            [("cox.push.held{why=looked_at}".to_owned(), Held::Total(1.0))]
        );
    });
}

#[test]
fn the_telemetry_is_told_how_cox_stands_with_the_other_machines_and_what_it_asked_of_them() {
    on_daemon(async {
        let collector = Collector::start();
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Chat 1").unwrap();
        store
            .add_chat_away(
                parent,
                None,
                "Copy",
                None,
                None,
                "sub",
                &[opening("1111111")],
            )
            .unwrap();
        let home = TempDir::new();
        let (mut daemon, _told) = daemon_of(&store, &home);
        daemon.telemetry = collector.telemetry();
        let me = cox_core::peer::Peer {
            install: "home-1".to_owned().try_into().unwrap(),
            speaks: cox_core::peer::SPEAKS,
            build: "a test".to_owned(),
        };
        let sub = crate::settings::Machine {
            name: "sub".to_owned(),
            ssh: "sub".to_owned(),
            cox: crate::settings::MACHINE_COX.to_owned(),
            data: crate::settings::MACHINE_DATA.to_owned(),
            permissions: None,
        };
        let machines = crate::daemon::peers::machines::Machines::new(
            Rc::clone(&store),
            me,
            vec![sub],
            crate::daemon::peers::machines::Dial::ssh(),
            unbounded_channel().0,
        )
        .measured_by(daemon.telemetry.clone());
        let asked = cox_core::peer::Ask::Tell {
            handle: cox_core::peer::Handle {
                home: "home-1".to_owned().try_into().unwrap(),
                chat: 1,
            },
            orders: Vec::new(),
        };
        machines.ask("not-listed", asked).await.unwrap_err();
        daemon.machines = Some(Rc::new(machines));

        daemon.take_stock(Instant::now());

        let sent = collector.sent_by(&daemon.telemetry);
        let now = |count| Held::Now(count);
        let expected = [
            ("machine.asks{result=not_sent}", Held::Total(1.0)),
            ("machine.orders.waiting{}", now(1.0)),
            ("machines{state=no_cox}", now(0.0)),
            ("machines{state=not_listening}", now(0.0)),
            ("machines{state=too_far_apart}", now(0.0)),
            ("machines{state=unreachable}", now(0.0)),
            ("machines{state=untried}", now(1.0)),
            ("machines{state=up}", now(0.0)),
        ]
        .map(|(series, held)| (format!("cox.{series}"), held));
        assert_eq!(series_of(&sent, "cox.machine"), expected);
    });
}

#[test]
fn the_telemetry_is_told_what_came_of_the_chats_cut_off_as_coxd_went() {
    on_daemon(async {
        let collector = Collector::start();
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        half_way(&mut daemon, &mut heard, &agents, "s-1").await;
        let (asks, agent) = half_way(&mut daemon, &mut heard, &agents, "s-2").await;
        tells(&agents.0.borrow()[agent], [asks_permission()]);
        pump(&mut daemon, &mut heard).await;
        assert_eq!(
            daemon.slot(keyed(&daemon, asks.number())).unwrap().state,
            State::Asking
        );
        let own = daemon.projects[0].name.clone();
        drop(daemon);

        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        daemon.telemetry = collector.telemetry();
        daemon.resume_cut_off();
        pump(&mut daemon, &mut heard).await;
        daemon.hear(Internal::Quit);

        let sent = collector.sent_by(&daemon.telemetry);
        assert_eq!(
            series_of(&sent, "cox.daemon.resumes"),
            [
                (
                    format!("cox.daemon.resumes{{outcome=asks,project={own}}}"),
                    Held::Total(1.0)
                ),
                (
                    format!("cox.daemon.resumes{{outcome=went_on,project={own}}}"),
                    Held::Total(1.0)
                ),
            ]
        );
        let stopped = held(&sent, "cox.daemon.stopped_at", &[("why", "quit")]);
        assert!(
            matches!(stopped, Some(Held::Now(at)) if at > 1.7e9),
            "{stopped:?}"
        );
    });
}

/// Has coxd start again on what `store` keeps, as the coxd that serves
/// the human's Cox does: the chats the last went under go on, then the
/// standing thread is woken on the start, at 09:00 of the first of
/// December 2026 (see [`Daemon::wake_on_start`]).
async fn woken_on_start(
    home: &Path,
    agents: &Rc<PlayedAgents>,
    store: &Rc<Store>,
) -> (Daemon, UnboundedReceiver<Internal>) {
    let (mut daemon, mut heard) = played_daemon_of(home, agents, store);
    daemon.tells_start();
    daemon.resume_cut_off();
    pump(&mut daemon, &mut heard).await;
    daemon.wake_on_start(Instant::now(), &at("09:00"));
    pump(&mut daemon, &mut heard).await;
    (daemon, heard)
}

/// Opens a chat whose agent opens the session `session` and ends its
/// first turn, having sent `plan`, if any; answers what the chat is
/// kept as.
async fn rested(
    daemon: &mut Daemon,
    heard: &mut UnboundedReceiver<Internal>,
    agents: &PlayedAgents,
    session: &str,
    plan: Option<Vec<cox_core::entry::Step>>,
) -> ChatId {
    daemon.act(ToDaemon::NewChat { folder: None });
    pump(daemon, heard).await;
    let key = daemon.chats.last().unwrap().key;
    submit(daemon, key);
    pump(daemon, heard).await;
    let opened = AgentEvent::Opened {
        id: session.to_owned(),
        how: crate::agent::Opened::New,
        steers: false,
    };
    tells(
        agents.0.borrow().last().unwrap(),
        [opened]
            .into_iter()
            .chain(plan.map(AgentEvent::Plan))
            .chain([AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)]),
    );
    pump(daemon, heard).await;
    daemon.slot(key).unwrap().kept.unwrap()
}

/// The row a wake on a start tells the chat kept as `kept` by: how it
/// names it, in no project.
fn start_row(daemon: &Daemon, kept: ChatId) -> String {
    let name = &daemon.slot(keyed(daemon, kept.number())).unwrap().name;
    format!("- \"{name}\" (chat {}), in no project", kept.number())
}

#[test]
fn the_standing_thread_is_woken_as_coxd_starts_on_the_chats_that_stopped_with_the_last() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        store.make_standing("Cox").unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let (went, _) = half_way(&mut daemon, &mut heard, &agents, "went").await;
        let (limited, agent) = half_way(&mut daemon, &mut heard, &agents, "limited").await;
        tells(
            &agents.0.borrow()[agent],
            [AgentEvent::TurnLimited("You've hit your limit".to_owned())],
        );
        let step = |text: &str, state| cox_core::entry::Step {
            text: text.to_owned(),
            state,
            since: None,
            started: None,
            id: None,
        };
        let half_done = vec![
            step("Build", cox_core::entry::StepState::Completed),
            step("Ship", cox_core::entry::StepState::Pending),
        ];
        let planned = rested(&mut daemon, &mut heard, &agents, "planned", Some(half_done)).await;
        let done = rested(&mut daemon, &mut heard, &agents, "done", None).await;
        let done_key = keyed(&daemon, done.number());
        daemon.act(ToDaemon::Resolve {
            key: done_key,
            resolved: true,
        });
        pump(&mut daemon, &mut heard).await;
        let started = agents.0.borrow().len();
        drop(daemon);

        let (mut daemon, mut heard) = woken_on_start(&home, &agents, &store).await;
        assert_eq!(
            agents.0.borrow().len(),
            started + 2,
            "the chat cut off goes on, and the thread's agent starts"
        );
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        let (when, line) = &woken[0];
        assert_eq!(when, "09:00");
        assert!(
            line.starts_with(
                "Woken as Cox started again, at 2026-12-01 09:00.\n\nCox wakes you on this \
                 by itself, each time it starts again: "
            ),
            "{line}"
        );
        let rows: Vec<&str> = line.lines().filter(|row| row.starts_with("- \"")).collect();
        let (went_on, cut, rests) = (
            format!("{}: at work.", start_row(&daemon, went)),
            format!(
                "{}: its turn was cut off before Cox stopped: its agent's account reached a \
                 usage limit",
                start_row(&daemon, limited)
            ),
            format!(
                "{}: its turn had ended; whatever it had left running behind its turn went \
                 with Cox. Of the 2 steps of its plan, 1 are done. It last moved at ",
                start_row(&daemon, planned)
            ),
        );
        assert_eq!(rows.len(), 3, "the chat marked done is not told: {line}");
        assert_eq!(rows[0], went_on, "what Cox had go on is told first");
        assert!(rows[1].starts_with(&cut), "{}", rows[1]);
        assert!(rows[2].starts_with(&rests), "{}", rows[2]);
        assert!(
            line.find("Leave these be:").unwrap() < line.find(&went_on).unwrap()
                && line.find(&went_on).unwrap() < line.find("Chats that stopped").unwrap(),
            "{line}"
        );
        assert!(
            line.contains("The human's projects, as they stand now"),
            "{line}"
        );
        let name = |kept: ChatId| {
            daemon
                .slot(keyed(&daemon, kept.number()))
                .unwrap()
                .name
                .clone()
        };
        let named = vec![name(limited), name(planned)];
        assert_eq!(
            woken_by(&mut daemon),
            [cox_core::entry::WokenBy::Start { chats: 2, named }]
        );

        // One that got nothing going, and has nothing for the human,
        // ends quietly: nothing is counted on the thread's pill.
        assert!(line.contains("NOTHING TO TELL"), "{line}");
        thread_ends(&agents, "Both are finished.\nNOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        assert_eq!(pill(&daemon), wire::Pill::Sleeps { next: None });
        assert_eq!(daemon.store.standing_unseen().unwrap(), Unseen::default());

        // It goes once for a start.
        daemon.wake_on_start(Instant::now(), &at("09:01"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon).len(), 1);
    });
}

#[test]
fn no_start_wakes_a_thread_that_is_not_there_nor_one_the_human_turned_it_off_for() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        rested(&mut daemon, &mut heard, &agents, "rested", None).await;
        drop(daemon);

        // No thread is made for it.
        let (daemon, _) = woken_on_start(&home, &agents, &store).await;
        assert!(daemon.standing.is_none());
        assert!(daemon.starting.is_none(), "nor is it tried again");
        assert_eq!(agents.0.borrow().len(), 1);
        drop(daemon);

        store.make_standing("Cox").unwrap();
        settings_say(&home, &serde_json::json!({"standing": {"start": false}}));
        let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
        assert_eq!(wakes(&mut daemon), []);
        assert!(daemon.starting.is_none());
        drop(daemon);

        // Nor in a daemon that does not say it tells its start, as one
        // a test of the window runs.
        settings_say(&home, &serde_json::json!({}));
        let (mut daemon, mut heard) = resumed_again(&home, &agents, &store).await;
        daemon.wake_on_start(Instant::now(), &at("09:00"));
        pump(&mut daemon, &mut heard).await;
        assert_eq!(wakes(&mut daemon), []);
        assert_eq!(agents.0.borrow().len(), 1, "no agent started");
    });
}

#[test]
fn a_start_with_nothing_stopped_wakes_the_thread_to_say_so() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        store.make_standing("Cox").unwrap();
        let agents = Rc::new(PlayedAgents::default());

        let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        assert!(
            woken[0]
                .1
                .contains("No other chat of the human's stopped with the last Cox"),
            "{}",
            woken[0].1
        );
        assert_eq!(
            woken_by(&mut daemon),
            [cox_core::entry::WokenBy::Start {
                chats: 0,
                named: Vec::new(),
            }]
        );
    });
}

#[test]
fn a_thread_that_goes_on_with_its_own_turn_is_woken_on_the_start_once_that_ended() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard) = played_daemon_of(&home, &agents, &store);
        let thread = daemon.standing_made().unwrap();
        for said in [
            Some(AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn)),
            None,
        ] {
            submit(&mut daemon, thread);
            pump(&mut daemon, &mut heard).await;
            let opened = AgentEvent::Opened {
                id: "thread-1".to_owned(),
                how: crate::agent::Opened::New,
                steers: false,
            };
            tells(&agents.0.borrow()[0], [opened].into_iter().chain(said));
            pump(&mut daemon, &mut heard).await;
        }
        drop(daemon);

        let (mut daemon, mut heard) = woken_on_start(&home, &agents, &store).await;
        assert_eq!(prompts_of(&agents, 1), [resume::GO_ON], "it goes on first");
        assert_eq!(
            wakes(&mut daemon),
            [],
            "the wake does not cut into its turn"
        );
        assert!(daemon.starting.is_some(), "and is due still");

        thread_ends(&agents, "All of it.");
        pump(&mut daemon, &mut heard).await;
        daemon.wake_on_start(Instant::now() + standing::SETTLES, &at("09:05"));
        pump(&mut daemon, &mut heard).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        assert_eq!(woken[0].0, "09:05");
    });
}

#[test]
fn a_wake_on_a_start_that_coxd_went_under_is_sent_anew_once() {
    on_daemon(async {
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let store = Rc::new(Store::in_memory().unwrap());
        store.make_standing("Cox").unwrap();
        let agents = Rc::new(PlayedAgents::default());
        let asides = |daemon: &mut Daemon| {
            let key = daemon.standing.as_ref().unwrap().key();
            let entries = daemon.chat(key).unwrap().conversation().entries().to_vec();
            entries
                .iter()
                .filter(|entry| **entry == Entry::Aside(standing::start::WOKEN_AGAIN.to_owned()))
                .count()
        };

        let (mut daemon, mut heard) = woken_on_start(&home, &agents, &store).await;
        thread_ends(&agents, "NOTHING TO TELL");
        pump(&mut daemon, &mut heard).await;
        drop(daemon);
        let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
        assert_eq!(wakes(&mut daemon).len(), 2);
        assert_eq!(asides(&mut daemon), 0);
        drop(daemon);

        // Cox went under the wake's turn: it is not gone on with, as a
        // chat's turn is, and goes anew, as things stand now.
        let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
        assert_eq!(wakes(&mut daemon).len(), 3);
        assert_eq!(asides(&mut daemon), 1);
        assert_eq!(agents.0.borrow().len(), 3);
        assert!(
            prompts_of(&agents, 2)
                .iter()
                .all(|prompt| prompt.starts_with("Woken as Cox started again")),
            "{:?}",
            prompts_of(&agents, 2)
        );
        drop(daemon);

        // Under that one too: a turn that takes Cox down with it is not
        // sent over and over.
        for _ in 0..2 {
            let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
            assert_eq!(wakes(&mut daemon).len(), 3);
            assert!(daemon.starting.is_none());
            assert_eq!(agents.0.borrow().len(), 3, "no agent started");
        }
    });
}

#[test]
fn a_subagent_that_ran_on_behind_its_report_is_told_on_a_start_as_one_that_did() {
    on_daemon(async {
        let mut opener = Opener::new(&["Look"]).await;
        opener.daemon.standing_made().unwrap();
        tells(
            &opener.agent(Some(0)),
            [
                AgentEvent::Opened {
                    id: "look-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::ReplyText("Watching CI.".to_owned()),
                AgentEvent::Task(cox_acp::Task {
                    id: "ci".to_owned(),
                    running: true,
                    started: true,
                    ..cox_acp::Task::default()
                }),
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        opener.pump().await;
        assert_eq!(opener.prompts().len(), 1, "its report is told");
        tells(
            &opener.agent(None),
            [
                AgentEvent::Opened {
                    id: "opener-1".to_owned(),
                    how: crate::agent::Opened::New,
                    steers: false,
                },
                AgentEvent::TurnEnded(cox_acp::StopReason::EndTurn),
            ],
        );
        opener.pump().await;
        let (look, top) = (
            opener.number(opener.subagents[0]),
            opener.number(opener.key),
        );
        assert_eq!(resolved(&opener.daemon, opener.subagents[0]), None);
        let Opener {
            daemon,
            agents,
            home,
            ..
        } = opener;
        let store = Rc::clone(&daemon.store);
        drop(daemon);

        let (mut daemon, _) = woken_on_start(&home, &agents, &store).await;
        let woken = wakes(&mut daemon);
        assert_eq!(woken.len(), 1);
        let opened_from = daemon.slot(keyed(&daemon, top)).unwrap().name.clone();
        let row = format!(
            "- \"Look\" (chat {look}), in no project, opened from \"{opened_from}\" (chat \
             {top}): its turn had ended and the chat that opened it had heard its report, yet \
             Cox had not marked it done: something of it ran still behind its turn, and went \
             with Cox, which marked the chat done as it started; a line reopens it. It last \
             moved at "
        );
        let rows: Vec<&str> = woken[0]
            .1
            .lines()
            .filter(|row| row.starts_with("- \""))
            .collect();
        assert_eq!(rows.len(), 2, "{}", woken[0].1);
        assert!(rows[0].starts_with(&row), "{}", rows[0]);
        assert!(
            rows[1].starts_with(&format!(
                "- \"{opened_from}\" (chat {top}), in no project: its turn had ended;"
            )),
            "{}",
            rows[1]
        );
    });
}
