//! A home reaching the coxd of another machine, as `coxd::daemon::peers::machines` does:
//! through a command that runs Cox's relay, here on this machine in place
//! of `ssh`, to a real coxd whose chats' agents are `cox-fake-agent`, or
//! to a coxd the test plays.

#[expect(dead_code, reason = "these tests use only part of the runner")]
mod runner;

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cox_core::peer::{
    self, Answered, Ask, Frame, Greeting, Handle, Hosted, Order, Peer, Seq, Spec, Work,
};
use cox_core::store::{Resolved, ResolvedBy, Store};
use coxd::daemon::peers::machines::{Dial, Down, Machines, NotDone, Reached, Up};
use coxd::settings::{MACHINE_COX, MACHINE_DATA, Machine};
use coxd::testing::{run_git, scratch, waits};
use runner::Runner;
use serde_json::json;
use tokio::process::Command;

const HOME: &str = "home-1";

fn home() -> Peer {
    Peer {
        install: HOME.to_owned().try_into().unwrap(),
        speaks: peer::SPEAKS,
        build: "a test".to_owned(),
    }
}

fn sub() -> Machine {
    Machine {
        name: "sub".to_owned(),
        ssh: "sub".to_owned(),
        cox: MACHINE_COX.to_owned(),
        data: MACHINE_DATA.to_owned(),
        permissions: None,
    }
}

/// Reaches the socket `socket` through the relay, as `ssh` would run
/// Cox's there.
fn relay_to(socket: PathBuf) -> Dial {
    Dial {
        relay: Arc::new(move |_| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_cox-fake-agent"));
            command.arg("--mcp").arg(&socket);
            command
        }),
        git: Arc::new(|_, repository| repository.display().to_string()),
    }
}

/// Runs `script` with `sh` in place of `ssh`.
fn shell(script: &'static str) -> Dial {
    Dial {
        relay: Arc::new(move |_| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        }),
        git: Arc::new(|_, repository| repository.display().to_string()),
    }
}

/// The machines `listed` with `sub`, reached as `dial` says, their chats
/// kept in `store`, what they tell the daemon dropped.
fn machines(store: Rc<Store>, dial: Dial) -> Machines {
    machines_telling(store, dial).0
}

/// The machines as [`machines`] makes them, and what they tell the daemon.
fn machines_telling(
    store: Rc<Store>,
    dial: Dial,
) -> (
    Machines,
    tokio::sync::mpsc::UnboundedReceiver<coxd::daemon::peers::machines::MachineSaid>,
) {
    let (said, heard) = tokio::sync::mpsc::unbounded_channel();
    (Machines::new(store, home(), vec![sub()], dial, said), heard)
}

/// Runs `test` on a thread's own runtime, as coxd runs its connections.
fn on_coxd_s_thread(test: impl AsyncFnOnce()) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, async {
        tokio::time::timeout(waits::GIVEN_UP * 2, test())
            .await
            .expect("the test ends in time");
    });
}

/// Waits until how home stands with `sub` is what `done` waits for.
async fn until(machines: &Machines, what: &str, done: impl Fn(&Reached) -> bool) -> Reached {
    let waited = tokio::time::timeout(waits::GIVEN_UP, async {
        loop {
            let reached = machines.reached("sub");
            if done(&reached) {
                return reached;
            }
            machines.changed("sub").await;
        }
    });
    waited
        .await
        .unwrap_or_else(|_| panic!("waited in vain for: {what}"))
}

fn up(reached: &Reached) -> Option<&Up> {
    match reached {
        Reached::Up(up) => Some(up),
        _ => None,
    }
}

fn scenario() -> serde_json::Value {
    json!({ "turns": [{ "steps": [{ "say": "Hello from the other machine." }] }] })
}

#[test]
fn a_machine_whose_coxd_runs_is_reached_and_answers() {
    let runner = Runner::start(&scenario());
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let machines = machines(store, relay_to(runner.homes()));
        assert_eq!(machines.reached("sub"), Reached::Untried);

        let up = machines.reach("sub").await.unwrap();
        assert_eq!(up.version, 1);
        assert_eq!(machines.reached("sub"), Reached::Up(up));
        assert_eq!(machines.ask("sub", Ask::Ping).await, Ok(Answered::Pong));
        assert_eq!(
            machines.ask("sub", Ask::Guests).await,
            Ok(Answered::Guests { guests: Vec::new() })
        );
    });
}

#[test]
fn a_machine_that_is_down_says_why() {
    let gone = scratch::made("machines-gone").join("peer.sock");
    let apart = playing(Speaks::Apart);
    on_coxd_s_thread(async || {
        let reach = async |dial| {
            let store = Rc::new(Store::in_memory().unwrap());
            let machines = machines(store, dial);
            let down = machines.reach("sub").await.unwrap_err();
            assert!(
                matches!(machines.reached("sub"), Reached::Down { why, .. } if why == down),
                "home stands with it as the dial said"
            );
            down
        };
        let Down::Unreachable(why) = reach(shell(
            "echo 'ssh: connect to host sub port 22: Operation timed out' >&2; exit 255",
        ))
        .await
        else {
            panic!("ssh that does not connect reaches nothing");
        };
        assert!(why.ends_with("Operation timed out"), "{why}");

        let Down::NoCox(why) = reach(shell(
            "echo 'zsh: no such file or directory: Cox' >&2; exit 127",
        ))
        .await
        else {
            panic!("a machine with no Cox where the settings say has none");
        };
        assert!(why.contains("no such file"), "{why}");

        let Down::NotListening(why) = reach(relay_to(gone.clone())).await else {
            panic!("a relay that reaches no coxd finds none listening");
        };
        assert!(why.contains("cannot reach Cox"), "{why}");

        let Down::TooFarApart(apart) = reach(relay_to(apart.clone())).await else {
            panic!("a coxd that speaks no version this one does is not talked to");
        };
        assert_eq!(apart.theirs, (9, 9));

        let store = Rc::new(Store::in_memory().unwrap());
        let machines = machines(store, shell("exit 0"));
        assert_eq!(
            machines.reach("other").await,
            Err(Down::NotListed("other".to_owned()))
        );
    });
}

#[test]
fn a_machine_a_chat_runs_on_is_dialed_again_once_its_coxd_starts_again() {
    let mut runner = Runner::start(&scenario());
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        store
            .add_chat_away(parent, None, "Fix", None, None, "sub", &[])
            .unwrap();
        let machines = machines(store, relay_to(runner.homes()));
        machines.start();
        let first = until(&machines, "the machine is dialed unasked", |reached| {
            up(reached).is_some()
        })
        .await;
        let first = up(&first).unwrap().clone();

        runner.again();
        let again = until(&machines, "the machine is dialed again", |reached| {
            up(reached).is_some_and(|up| up.since > first.since)
        })
        .await;
        assert_eq!(up(&again).unwrap().runner, first.runner, "the same coxd");
        assert_eq!(machines.ask("sub", Ask::Ping).await, Ok(Answered::Pong));
    });
}

#[test]
fn as_it_comes_up_home_closes_the_chats_there_it_is_done_with_or_does_not_keep() {
    let mut runner = Runner::start(&scenario());
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        let machines = machines(Rc::clone(&store), relay_to(runner.homes()));
        let from = placed(&machines).await;
        // Kept here with their openings owed, which go as any order does.
        let away = |name: &str, machine: &str| {
            store
                .add_chat_away(
                    parent,
                    None,
                    name,
                    None,
                    None,
                    machine,
                    &[open(&from, name)],
                )
                .unwrap()
        };
        let (kept, done, elsewhere) = (
            away("kept", "sub"),
            away("done", "sub"),
            away("elsewhere", "other"),
        );
        let handle = |chat: i64| -> Handle { format!("{HOME}/{chat}").parse().unwrap() };
        let numbers = [
            kept.chat().number(),
            done.chat().number(),
            elsewhere.chat().number(),
            99,
        ];
        assert!(machines.deliver("sub"), "the machine is up");
        // One moved to another machine since, and one home does not keep.
        for (number, branch) in [(numbers[2], "moved"), (99, "gone")] {
            let open = Ask::Tell {
                handle: handle(number),
                orders: vec![(Seq::OPEN, open(&from, branch))],
            };
            assert_eq!(
                machines.ask("sub", open).await,
                Ok(Answered::Told { taken: Seq::OPEN })
            );
        }
        let opened = tokio::time::timeout(waits::GIVEN_UP, async {
            while store
                .away()
                .unwrap()
                .iter()
                .any(|copy| copy.machine == "sub" && copy.owes)
            {
                tokio::task::yield_now().await;
            }
        });
        opened.await.expect("the openings owed are taken");
        store
            .resolve_chat(done.chat(), Some(Resolved::now(ResolvedBy::Agent)))
            .unwrap();
        let listed = |guests: &[i64]| Answered::Guests {
            guests: guests
                .iter()
                .map(|&chat| Hosted {
                    handle: handle(chat),
                    taken: Seq::OPEN,
                })
                .collect(),
        };
        assert_eq!(
            machines.ask("sub", Ask::Guests).await,
            Ok(listed(&numbers)),
            "it comes up only once they were opened"
        );

        runner.again();
        until(&machines, "the machine is dialed again", |reached| {
            !matches!(reached, Reached::Up(_))
        })
        .await;
        let left = tokio::time::timeout(waits::GIVEN_UP, async {
            loop {
                let guests = machines.ask("sub", Ask::Guests).await;
                if guests == Ok(listed(&[kept.chat().number()])) {
                    return;
                }
                tokio::task::yield_now().await;
            }
        });
        left.await
            .expect("only the chat home keeps, and is not done with, is left open there");
    });
}

#[test]
fn a_closing_the_machine_took_and_stopped_before_is_sent_again_as_it_is_back() {
    // The answer that it took it came, or went with the connection.
    for answered in [true, false] {
        let mut runner = Runner::start(&scenario());
        on_coxd_s_thread(async || {
            let store = Rc::new(Store::in_memory().unwrap());
            let parent = store.add_chat(None, "Parent").unwrap();
            let at_first = machines(Rc::clone(&store), relay_to(runner.homes()));
            let from = placed(&at_first).await;
            let away = store
                .add_chat_away(parent, None, "done", None, None, "sub", &[])
                .unwrap();
            store.owe(away, &open(&from, "done")).unwrap();
            let handle: Handle = format!("{HOME}/{}", away.chat().number()).parse().unwrap();
            assert!(at_first.deliver("sub"), "the machine is up");
            until_kept("the opening is taken", || !store.away().unwrap()[0].owes).await;
            drop(at_first);

            store
                .resolve_chat(away.chat(), Some(Resolved::now(ResolvedBy::Agent)))
                .unwrap();
            assert!(store.owe_close(away, None).unwrap());
            runner.again_as(|kept| {
                let doing = serde_json::to_string(&[Order::Close { have: None }]).unwrap();
                assert!(kept.take(&handle, Seq(2), "[]", &doing).unwrap());
            });
            if answered {
                store.took(away, Seq(2)).unwrap();
            }
            assert!(!runner.closed(&handle));

            let machines = machines(Rc::clone(&store), relay_to(runner.homes()));
            machines.reach("sub").await.unwrap();
            until_kept("the chat is closed there", || runner.closed(&handle)).await;
            until_kept("nothing is owed", || !store.away().unwrap()[0].owes).await;
        });
    }
}

/// Waits until what is kept is as `done` waits for, as the connections go
/// on.
async fn until_kept(what: &str, done: impl Fn() -> bool) {
    let waited = tokio::time::timeout(waits::GIVEN_UP, async {
        while !done() {
            tokio::task::yield_now().await;
        }
    });
    waited
        .await
        .unwrap_or_else(|_| panic!("waited in vain for: {what}"));
}

#[test]
fn a_coxd_of_an_older_build_that_lists_no_chats_is_reached_all_the_same() {
    let older = playing(Speaks::Older);
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        store
            .add_chat_away(parent, None, "Fix", None, None, "sub", &[])
            .unwrap();
        let machines = machines(store, relay_to(older));
        machines.reach("sub").await.unwrap();
        assert!(
            matches!(
                machines.ask("sub", Ask::Guests).await,
                Err(NotDone::Refused(_))
            ),
            "it does not know the question"
        );
        assert_eq!(machines.ask("sub", Ask::Ping).await, Ok(Answered::Pong));
        assert!(matches!(machines.reached("sub"), Reached::Up(_)));
    });
}

/// How a coxd the test plays greets.
#[derive(Clone, Copy)]
enum Speaks {
    /// As a build from before `Ask::Guests`: it knows only `Ping`.
    Older,
    /// Versions no build speaks yet.
    Apart,
    /// As the older one, but it hangs up once asked where a repository
    /// is, without answering.
    HangsUpOnPlace,
    /// As the older one, but it hangs up once it greeted.
    Goes,
}

/// A coxd the test plays on a socket of its own, for each home that
/// comes: answers the socket.
fn playing(speaks: Speaks) -> PathBuf {
    let socket = scratch::made("machines-played").join("peer.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            std::thread::spawn(move || play(speaks, stream));
        }
    });
    socket
}

fn play(speaks: Speaks, stream: std::os::unix::net::UnixStream) {
    let mut write = stream.try_clone().unwrap();
    let mut say = |said: &dyn erased::Said| {
        let mut line = said.json();
        line.push('\n');
        let _ = write.write_all(line.as_bytes());
    };
    let runner = Peer {
        install: "runner-1".to_owned().try_into().unwrap(),
        speaks: match speaks {
            Speaks::Apart => (9, 9),
            Speaks::Older | Speaks::HangsUpOnPlace | Speaks::Goes => peer::SPEAKS,
        },
        build: "0.1.2".to_owned(),
    };
    say(&Greeting::Up(runner));
    if matches!(speaks, Speaks::Goes) {
        return;
    }
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        if let Ok(Frame::Ask { id, ask }) = serde_json::from_str::<Frame>(&line) {
            let answer = match ask {
                Ask::Ping => Ok(Answered::Pong),
                Ask::Place { .. } if matches!(speaks, Speaks::HangsUpOnPlace) => return,
                _ => Err("this Cox, of an older build, does not know what was asked".to_owned()),
            };
            say(&Frame::Answer { id, answer });
        }
    }
}

mod erased {
    pub trait Said {
        fn json(&self) -> String;
    }

    impl<T: serde::Serialize> Said for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap()
        }
    }
}

/// Places the project `shop`'s directory `app` on the machine, and pushes
/// a commit of home's to it, as home does before it opens a chat there:
/// answers the commit.
async fn placed(machines: &Machines) -> String {
    let Ok(Answered::Placed { repository }) = machines
        .ask(
            "sub",
            Ask::Place {
                project: "shop".to_owned(),
                directory: "app".to_owned(),
                origin: None,
            },
        )
        .await
    else {
        panic!("the machine places the repository");
    };
    let ours = scratch::made("machines-home-app");
    run_git(&ours, &["init", "--quiet", "-b", "main"]).unwrap();
    run_git(
        &ours,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    )
    .unwrap();
    let from = run_git(&ours, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();
    let to = repository.display().to_string();
    run_git(&ours, &["push", "--quiet", &to, "HEAD:refs/cox/from"]).unwrap();
    from
}

fn open(from: &str, branch: &str) -> Order {
    Order::Open(Box::new(Spec {
        project: "shop".to_owned(),
        title: format!("Work on {branch}"),
        first_line: "Go.".to_owned(),
        opened_by: "Chat 1".to_owned(),
        context: None,
        tools: None,
        allow: Vec::new(),
        reject: Vec::new(),
        model: None,
        agent: None,
        work: Work {
            directory: "app".to_owned(),
            branch: branch.to_owned(),
            from: from.to_owned(),
        },
        permissions: None,
    }))
}

#[test]
fn what_home_asks_is_refused_not_sent_or_unanswered_as_it_went() {
    let hangs_up = playing(Speaks::HangsUpOnPlace);
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let down = machines(Rc::clone(&store), shell("exit 255"));
        let machines = machines(store, relay_to(hangs_up));
        let place = Ask::Place {
            project: "shop".to_owned(),
            directory: "app".to_owned(),
            origin: None,
        };
        assert!(matches!(
            machines.ask("sub", Ask::Guests).await,
            Err(NotDone::Refused(_))
        ));
        assert!(
            matches!(
                machines.ask("sub", place).await,
                Err(NotDone::Unanswered(_))
            ),
            "the coxd there may have done it before the connection ended"
        );

        assert!(matches!(
            down.ask("sub", Ask::Ping).await,
            Err(NotDone::NotSent(_))
        ));
    });
}

#[test]
fn a_machine_whose_shell_says_something_before_cox_runs_is_reached_all_the_same() {
    let runner = Runner::start(&scenario());
    let socket = runner.homes();
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let dial = Dial {
            relay: Arc::new(move |_| {
                let mut command = Command::new("sh");
                command.args([
                    "-c",
                    "echo 'Last login: Sun Nov 30 09:12:01 on ttys001'; echo; \
                     echo 'Welcome to sub.'; exec \"$0\" --mcp \"$1\"",
                    env!("CARGO_BIN_EXE_cox-fake-agent"),
                ]);
                command.arg(&socket);
                command
            }),
            git: Arc::new(|_, repository| repository.display().to_string()),
        };
        let machines = machines(store, dial);
        machines.reach("sub").await.unwrap();
        assert_eq!(machines.ask("sub", Ask::Ping).await, Ok(Answered::Pong));
    });
}

#[test]
fn a_machine_whose_coxd_greets_and_goes_is_dialed_again_each_time_later() {
    let goes = playing(Speaks::Goes);
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        store
            .add_chat_away(parent, None, "Fix", None, None, "sub", &[])
            .unwrap();
        let dialed: Arc<Mutex<Vec<Instant>>> = Arc::default();
        let relay = relay_to(goes);
        let dial = Dial {
            relay: {
                let (dialed, relay) = (Arc::clone(&dialed), relay.relay);
                Arc::new(move |machine| {
                    dialed.lock().unwrap().push(Instant::now());
                    relay(machine)
                })
            },
            git: relay.git,
        };
        let machines = machines(store, dial);
        machines.start();
        tokio::time::timeout(waits::GIVEN_UP, async {
            while dialed.lock().unwrap().len() < 4 {
                // allow-sleep: polls the dials, under the deadline above
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("it is dialed four times");
        let dialed = dialed.lock().unwrap();
        let last = dialed[3] - dialed[2];
        assert!(
            last >= Duration::from_millis(3500),
            "the third wait is the longest, though each connection came up: {last:?}"
        );
    });
}

#[test]
fn a_machine_left_out_of_the_settings_and_listed_again_is_reached() {
    let runner = Runner::start(&scenario());
    let socket = runner.homes();
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        store
            .add_chat_away(parent, None, "Fix", None, None, "sub", &[])
            .unwrap();
        let reachable = Arc::new(AtomicBool::new(false));
        let relay = relay_to(socket);
        let dial = Dial {
            relay: {
                let (reachable, relay, down) = (
                    Arc::clone(&reachable),
                    relay.relay,
                    shell("echo 'ssh: connect to host sub port 22: Host is down' >&2; exit 255")
                        .relay,
                );
                Arc::new(move |machine| {
                    if reachable.load(Ordering::Relaxed) {
                        relay(machine)
                    } else {
                        down(machine)
                    }
                })
            },
            git: relay.git,
        };
        let machines = machines(store, dial);
        assert!(matches!(
            machines.reach("sub").await,
            Err(Down::Unreachable(_))
        ));
        machines.relist(Vec::new());
        // allow-sleep: past its first wait, of 1 s, the connection looks
        // again and finds the machine left out, which nothing tells of
        tokio::time::sleep(Duration::from_secs(3)).await;

        reachable.store(true, Ordering::Relaxed);
        machines.relist(vec![sub()]);
        machines.reach("sub").await.unwrap();
        assert_eq!(machines.ask("sub", Ask::Ping).await, Ok(Answered::Pong));
    });
}

#[test]
fn a_chat_its_coxd_keeps_no_more_is_told_to_the_daemon_as_gone() {
    let runner = Runner::start(&scenario());
    on_coxd_s_thread(async || {
        let store = Rc::new(Store::in_memory().unwrap());
        let parent = store.add_chat(None, "Parent").unwrap();
        // Opened there once, and deleted there since, with its project.
        let away = store
            .add_chat_away(
                parent,
                None,
                "Fix",
                None,
                None,
                "sub",
                &[open("1111111", "fix")],
            )
            .unwrap();
        store.took(away, Seq::OPEN).unwrap();
        store
            .owe(
                away,
                &Order::Line {
                    text: "Go on.".to_owned(),
                    attached: Vec::new(),
                    from: peer::Speaker::Parent,
                },
            )
            .unwrap();
        let (machines, mut heard) = machines_telling(store, relay_to(runner.homes()));
        machines.start();
        let said = tokio::time::timeout(waits::GIVEN_UP, heard.recv())
            .await
            .expect("the daemon is told")
            .unwrap();
        assert!(
            matches!(said, coxd::daemon::peers::machines::MachineSaid::Gone { away: of } if of == away),
            "{said:?}"
        );
    });
}
