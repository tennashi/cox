//! The list of the chats, which the daemon tells after everything it
//! hears: the agent each chat kept talks to, and how little of the
//! daemon's one thread telling it takes with as many chats kept as a
//! human has after months of work.

use super::*;
use crate::programs::agents::{Known, Program};

/// Two agents of the human's, the first the one a chat starts with, and
/// as many of the registry as it lists.
struct ManyAgents;

impl Spawns for ManyAgents {
    fn agents(&self) -> Agents {
        let known = |name: String, listed| Known {
            command: vec!["npx".to_owned(), "-y".to_owned(), name.replace(' ', "-")],
            id: name.clone(),
            name,
            listed,
            program: Program::Named,
        };
        Agents::named(
            "own 0",
            (0..2).map(|n| known(format!("own {n}"), false)).collect(),
            (0..46)
                .map(|n| known(format!("listed {n}"), true))
                .collect(),
        )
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

/// A daemon with [`ManyAgents`] that keeps `store`, none of whose chats
/// it has read yet.
fn daemon_of(home: &TempDir, store: &Rc<Store>) -> Daemon {
    Daemon::new(
        home.to_path_buf(),
        false,
        Rc::clone(store),
        Rc::new(ManyAgents),
        unbounded_channel().0,
    )
}

#[test]
fn a_chat_not_read_yet_is_listed_with_the_agent_the_human_chose_for_it() {
    let home = TempDir::new();
    let store = Rc::new(Store::in_memory().unwrap());
    let here = store.project(&home.join("here"), "Here").unwrap();
    let chose = store.add_chat(Some(here), "Chose").unwrap();
    let chose_none = store.add_chat(Some(here), "Chose none").unwrap();
    let chose_one_gone = store.add_chat(Some(here), "Chose one gone").unwrap();
    store.keep_agent(chose, "listed 7").unwrap();
    store
        .keep_agent(chose_one_gone, "an agent taken away")
        .unwrap();
    let mut daemon = daemon_of(&home, &store);

    daemon.settle();

    let listed = daemon.listed.as_ref().unwrap();
    let agent_of = |kept| {
        let row = listed.chats.iter().find(|row| row.kept == Some(kept));
        row.unwrap().agent.as_str()
    };
    assert_eq!(agent_of(chose), "listed 7");
    assert_eq!(agent_of(chose_none), "own 0");
    assert_eq!(agent_of(chose_one_gone), "own 0");
}

#[test]
fn the_list_of_a_thousand_chats_kept_takes_little_of_the_daemons_thread() {
    const CHATS: usize = 1237;
    const SETTLES: u32 = 30;
    // Of the thread's own time, which the other tests running beside this
    // one take nothing of: in a build for debugging, a settle takes 1.5
    // milliseconds.
    const MOST: Duration = Duration::from_millis(50).saturating_mul(SETTLES);
    let home = TempDir::new();
    let store = Rc::new(Store::open(&home.join("chats.sqlite")).unwrap());
    let here = store.project(&home.join("here"), "Here").unwrap();
    for n in 0..CHATS {
        store.add_chat(Some(here), &format!("Chat {n}")).unwrap();
    }
    let mut daemon = daemon_of(&home, &store);
    daemon.settle();
    assert_eq!(daemon.listed.as_ref().unwrap().chats.len(), CHATS);

    let before = time_of_this_thread();
    for _ in 0..SETTLES {
        daemon.settle();
    }

    let took = time_of_this_thread().saturating_sub(before);
    assert!(
        took < MOST,
        "{SETTLES} settles with {CHATS} chats kept took {took:?}: an agent that talks has the \
         daemon settle some tens of times a second, and what the window and the phones ask \
         waits behind them"
    );
}

/// How long this thread has run, apart from what it waited.
fn time_of_this_thread() -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a `timespec` of this frame, which the call fills.
    let failed = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
    assert_eq!(failed, 0, "{}", std::io::Error::last_os_error());
    Duration::new(
        time.tv_sec.cast_unsigned(),
        u32::try_from(time.tv_nsec).unwrap(),
    )
}
