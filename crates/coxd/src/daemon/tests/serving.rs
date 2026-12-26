//! The pages an agent has served to the phone, through the daemon.

use super::phone::mocks::{Mocks, Served};
use super::*;
use crate::agent::mcp::ServedAt;

/// A daemon of a project with two chats, by their keys, that serves the
/// phone on port 7423, with what it serves there, and how often the
/// phones were told a stage changed since last asked.
fn serving(home: &Path) -> (Daemon, [u64; 2], Rc<Served>, impl FnMut() -> usize) {
    storage::keep_on_this_thread(Some(home.join("data")));
    let store = Rc::new(Store::in_memory().unwrap());
    let project = store.project(&home.join("project"), "Project").unwrap();
    let chats = ["One", "Two"].map(|name| store.add_chat(Some(project), name).unwrap());
    let (mut daemon, _told) = daemon_of(&store, home);
    let served = Rc::new(Served::default());
    daemon.phone = Phone::Still(Some(phone::Serving::of_mocks(Mocks {
        port: 7423,
        served: Rc::clone(&served),
    })));
    let (phone, mut heard) = unbounded_channel();
    daemon.hear(Internal::View { id: 1, phone });
    let staged = move || {
        std::iter::from_fn(|| heard.try_recv().ok())
            .filter(|told| matches!(told, FromDaemon::Staged {}))
            .count()
    };
    let keys = chats.map(|chat| kept_as(&daemon, chat));
    (daemon, keys, served, staged)
}

/// A page in a folder `report` of `home`, with a file that is no page
/// and a hidden one beside it.
fn a_page(home: &Path) -> PathBuf {
    let folder = home.join("report");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), "<p>report</p>").unwrap();
    std::fs::write(folder.join("notes.txt"), "notes").unwrap();
    std::fs::write(folder.join(".secret.html"), "secret").unwrap();
    folder.canonicalize().unwrap()
}

#[test]
fn serves_a_page_with_its_folder_once_and_tells_the_phones() {
    let home = TempDir::new();
    let (mut daemon, [one, two], served, mut staged) = serving(&home);
    let folder = a_page(&home);
    let page = folder.join("index.html");

    let at = daemon.serve_page(one, &page, None).unwrap();
    assert_eq!(
        at,
        ServedAt {
            port: 7423,
            path: "/served/report/index.html".to_owned(),
            folder: folder.clone(),
        }
    );
    assert_eq!(staged(), 1);
    assert_eq!(daemon.serve_page(one, &page, None).unwrap(), at, "again");
    assert_eq!(served.of(one).len(), 1);
    // The folder itself, for its `index.html`, and with the folder above.
    let whole = daemon.serve_page(one, &folder, None).unwrap();
    assert_eq!(whole.path, "/served/report/");
    let above = daemon.serve_page(two, &page, Some(&home)).unwrap();
    assert!(above.path.ends_with("/report/index.html"), "{above:?}");
    assert_eq!(above.folder, home.canonicalize().unwrap());

    // What is no page, or hidden, or not there, is not served, and
    // leaves nothing served for it.
    served.stop(one, None, None);
    for refused in ["notes.txt", ".secret.html", "none.html"] {
        let told = daemon.serve_page(one, &folder.join(refused), None);
        assert!(told.is_err(), "{refused}: {told:?}");
    }
    assert!(
        daemon
            .serve_page(one, &page, Some(&home.join("data")))
            .is_err()
    );
    assert_eq!(served.of(one), []);
}

#[test]
fn a_page_in_a_folder_of_an_older_cox_s_sketches_is_served_as_any_other() {
    let home = TempDir::new();
    let (mut daemon, [one, _], served, mut staged) = serving(&home);
    let sketch = storage::path(storage::Kept::Sketches)
        .unwrap()
        .join("scratch-1");
    std::fs::create_dir_all(&sketch).unwrap();
    std::fs::write(sketch.join("index.html"), "<p>mock</p>").unwrap();
    let sketch = sketch.canonicalize().unwrap();

    let at = daemon.serve_page(one, &sketch.join("index.html"), None);

    assert_eq!(
        at,
        Ok(ServedAt {
            port: 7423,
            path: "/served/scratch-1/index.html".to_owned(),
            folder: sketch.clone(),
        })
    );
    assert_eq!(served.of(one).len(), 1);
    assert_eq!(staged(), 1);
}

#[test]
fn a_chat_stops_what_it_serves_and_no_other_chats() {
    let home = TempDir::new();
    let (mut daemon, [one, two], served, mut staged) = serving(&home);
    let folder = a_page(&home);
    let page = folder.join("index.html");
    daemon.serve_page(one, &page, None).unwrap();
    daemon.serve_page(two, &page, None).unwrap();
    staged();

    let not_its = daemon.stop_serving(two, Some("report"), None);
    assert!(
        not_its.starts_with("This chat does not serve it: chat 1 serves"),
        "{not_its}"
    );
    assert!(not_its.contains("This chat still serves"), "{not_its}");
    assert_eq!(staged(), 0);
    let stopped = daemon.stop_serving(one, None, Some(&page));
    assert!(stopped.starts_with("Stopped serving"), "{stopped}");
    assert_eq!(staged(), 1);
    assert_eq!(
        daemon.stop_serving(one, Some("report"), Some(&folder)),
        "This chat does not serve it: chat 2 serves ".to_owned()
            + &format!("{} (`/served/report-2/`)", folder.display())
            + ", until it stops it or is marked done."
    );
    assert_eq!(
        daemon.stop_serving(one, None, None),
        "This chat serves nothing to the phone."
    );
    assert_eq!(served.of(two).len(), 1);
    let all = daemon.stop_serving(two, None, None);
    assert!(all.starts_with("Stopped serving"), "{all}");
    assert_eq!(
        daemon.stop_serving(two, Some("report-2"), None),
        "Nothing is served there, so nothing stopped."
    );
}

#[test]
fn a_chat_marked_done_serves_no_more() {
    let home = TempDir::new();
    let (mut daemon, [one, two], served, mut staged) = serving(&home);
    let page = a_page(&home).join("index.html");
    daemon.serve_page(one, &page, None).unwrap();
    daemon.serve_page(two, &page, None).unwrap();
    staged();

    daemon.act(ToDaemon::Resolve {
        key: one,
        resolved: true,
    });

    assert_eq!(served.of(one), []);
    assert_eq!(served.of(two).len(), 1, "another chat's stays");
    assert!(staged() >= 1);
}

#[test]
fn nothing_is_served_where_the_phone_is_served_nothing() {
    let home = TempDir::new();
    let (mut daemon, [one, _], _, _) = serving(&home);
    daemon.phone = Phone::Still(None);
    let page = a_page(&home).join("index.html");

    let told = daemon.serve_page(one, &page, None).unwrap_err();

    assert!(told.contains("Cox's page for the phone is off"), "{told}");
    assert_eq!(
        daemon.stop_serving(one, None, None),
        "Nothing is served to the phone."
    );
}
