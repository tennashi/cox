//! A coxd that runs a chat for its home on another machine, as that
//! home sees it on the socket it reaches coxd on: what it is answered,
//! what it is sent, and what its own store keeps of it. The chat's agent
//! is `cox-fake-agent`, started as coxd starts any agent.

#[expect(dead_code, reason = "these tests use only part of the runner")]
mod runner;

use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use cox_core::entry::Entry;
use cox_core::peer::{
    self, Answered, Ask, Batch, Frame, Greeting, Handle, Order, Peer, Phase, Seq, Speaker, Spec,
    Stands, Work,
};
use cox_core::store::{self, Away, Rev, Store, Synced};
use coxd::testing::{run_git, scratch, waits};
use runner::Runner;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// A connection to the coxd that listens on `socket`. The socket is there
/// once coxd binds it, a moment before coxd listens on it, and is refused
/// meanwhile.
fn connected(socket: &Path) -> UnixStream {
    let mut connected = None;
    waits::until("coxd listens on its socket", || {
        connected = UnixStream::connect(socket).ok();
        connected.is_some()
    });
    connected.unwrap()
}

/// A home, on its connection to a runner.
struct Home {
    read: BufReader<UnixStream>,
    write: UnixStream,
    asked: u64,
    /// The batches that came while it waited for an answer.
    batches: VecDeque<Batch>,
}

impl Home {
    /// Reaches the runner on `socket`, which greets it first, and greets
    /// it back.
    fn reach(socket: &Path) -> Self {
        let stream = connected(socket);
        stream.set_read_timeout(Some(waits::GIVEN_UP)).unwrap();
        let mut home = Self {
            read: BufReader::new(stream.try_clone().unwrap()),
            write: stream,
            asked: 0,
            batches: VecDeque::new(),
        };
        let Greeting::Up(runner) = home.heard::<Greeting>() else {
            panic!("the runner greets as a coxd that is up");
        };
        assert_eq!(runner.speaks, peer::SPEAKS);
        home.say(&Greeting::Up(Peer {
            install: "home-1".to_owned().try_into().unwrap(),
            speaks: peer::SPEAKS,
            build: "a test".to_owned(),
        }));
        home
    }

    fn say(&mut self, said: &impl Serialize) {
        let mut line = serde_json::to_string(said).unwrap();
        line.push('\n');
        self.write.write_all(line.as_bytes()).unwrap();
    }

    fn heard<T: DeserializeOwned>(&mut self) -> T {
        let mut line = String::new();
        let read = self
            .read
            .read_line(&mut line)
            .expect("the runner says something in time");
        assert!(read > 0, "the runner hung up");
        serde_json::from_str(&line).unwrap()
    }

    /// Asks the runner `ask`, and answers what it answered.
    fn ask(&mut self, ask: Ask) -> Result<Answered, String> {
        self.asked += 1;
        let id = self.asked;
        self.say(&Frame::Ask { id, ask });
        loop {
            match self.heard::<Frame>() {
                Frame::Answer {
                    id: answered,
                    answer,
                } if answered == id => return answer,
                Frame::Batch(batch) => self.batches.push_back(batch),
                frame => panic!("the runner answers what it was asked, not with {frame:?}"),
            }
        }
    }

    fn tell(&mut self, orders: Vec<(Seq, Order)>) -> Result<Answered, String> {
        self.tell_as(&handle(), orders)
    }

    fn tell_as(&mut self, handle: &Handle, orders: Vec<(Seq, Order)>) -> Result<Answered, String> {
        self.ask(Ask::Tell {
            handle: handle.clone(),
            orders,
        })
    }

    /// The next batch the runner sends of what this home follows.
    fn batch(&mut self) -> Batch {
        if let Some(batch) = self.batches.pop_front() {
            return batch;
        }
        match self.heard::<Frame>() {
            Frame::Batch(batch) => batch,
            frame => panic!("the runner sends batches of what is followed, not {frame:?}"),
        }
    }
}

/// What a home keeps of the chat that runs on the runner: its copy.
struct Mirror {
    store: Store,
    away: Away,
}

impl Mirror {
    fn new() -> Self {
        let store = Store::in_memory().unwrap();
        let parent = store.add_chat(None, "Parent").unwrap();
        let away = store
            .add_chat_away(parent, None, "Fix", None, None, "sub", &[])
            .unwrap();
        Self { store, away }
    }

    fn cursor(&self) -> Rev {
        self.store.away().unwrap()[0].cursor
    }

    fn keep(&self, batch: &Batch) -> Synced {
        self.store
            .keep_synced(self.away, &store::Batch::from(batch.clone()))
            .unwrap()
    }

    fn entries(&self) -> Vec<Entry> {
        self.store.entries(self.away.chat()).unwrap()
    }

    /// Keeps each batch `home` is sent, each applied once, in order,
    /// until the chat stands as `done` waits for; answers the batches.
    fn follow_until(&self, home: &mut Home, done: impl Fn(&Stands) -> bool) -> Vec<Batch> {
        let mut batches = Vec::new();
        loop {
            let batch = home.batch();
            assert!(
                matches!(self.keep(&batch), Synced::Applied { .. }),
                "each batch starts where the mirror is"
            );
            let stands = done(&batch.head);
            batches.push(batch);
            if stands {
                return batches;
            }
        }
    }
}

fn handle() -> Handle {
    "home-1/42".parse().unwrap()
}

/// What the agent says in each of its turns.
const SAID: [&str; 3] = [
    "Hello from the other machine.",
    "Went on with it.",
    "That is all of it.",
];

fn scenario() -> Value {
    json!({ "turns": SAID.map(|said| json!({ "steps": [{ "say": said }] })) })
}

/// Whether the chat stands idle with `turns` turns ended.
fn ended(turns: u64) -> impl Fn(&Stands) -> bool {
    move |stands| stands.state == Phase::Idle && stands.turns_ended == turns
}

/// The replies among `entries`.
fn replies(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Reply(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The lines its opener sent the agent among `entries`, in Cox's place.
fn sent(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Cox(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Places the project `shop`'s directory `app` on the runner, as home,
/// and pushes a commit of home's to it, as home does before it opens a
/// chat there: answers the commit, and the runner's repository.
fn placed(home: &mut Home) -> (String, PathBuf) {
    let Ok(Answered::Placed { repository }) = home.ask(Ask::Place {
        project: "shop".to_owned(),
        directory: "app".to_owned(),
        origin: None,
    }) else {
        panic!("the runner places the repository");
    };
    let ours = scratch::made("peer-home-app");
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
    let start = format!("HEAD:{}", peer::start_ref("fix-cart"));
    run_git(&ours, &["push", "--quiet", &to, &start]).unwrap();
    (from, repository)
}

fn open(from: &str) -> Order {
    open_on(from, "fix-cart", None)
}

/// The order that opens the chat on `from`, its agent in the permission
/// mode `permissions` if given.
fn open_in(from: &str, permissions: Option<&str>) -> Order {
    open_on(from, "fix-cart", permissions)
}

/// The order that opens the chat on `branch`, made from `from`, its agent
/// in the permission mode `permissions` if given.
fn open_on(from: &str, branch: &str, permissions: Option<&str>) -> Order {
    Order::Open(Box::new(Spec {
        project: "shop".to_owned(),
        title: "Fix the cart".to_owned(),
        first_line: "Fix the cart.".to_owned(),
        opened_by: "Chat 3".to_owned(),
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
        permissions: permissions.map(str::to_owned),
    }))
}

fn line(text: &str) -> Order {
    Order::Line {
        text: text.to_owned(),
        attached: Vec::new(),
        from: Speaker::Parent,
    }
}

#[test]
fn a_home_follows_its_chat_on_the_runner_and_catches_up_once_after_it_was_away() {
    let runner = Runner::start(&scenario());
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    assert_eq!(home.ask(Ask::Ping), Ok(Answered::Pong));
    let (from, repository) = placed(&mut home);
    assert_eq!(
        repository,
        runner.projects.join("shop").join("directories").join("app")
    );

    assert_eq!(
        home.tell(vec![(Seq::OPEN, open(&from))]),
        Ok(Answered::Told { taken: Seq(1) })
    );
    assert_eq!(
        home.ask(Ask::Follow {
            handle: handle(),
            since: Rev::default(),
        }),
        Ok(Answered::Following)
    );
    let first = mirror.follow_until(&mut home, ended(1));
    assert_eq!(first[0].from, Rev::default(), "from the start");
    let last = &first.last().unwrap().head;
    assert_eq!(
        (last.taken, last.commit.as_deref()),
        (Seq(1), Some(from.as_str()))
    );
    assert_eq!(sent(&mirror.entries()), ["Fix the cart."]);
    assert_eq!(replies(&mirror.entries()), SAID[..1]);

    let before = mirror.entries().len();
    assert_eq!(
        home.tell(vec![(Seq(2), line("Go on."))]),
        Ok(Answered::Told { taken: Seq(2) })
    );
    drop(home);
    waits::until("the turn ends while home is away", || {
        runner.turns_ended(&handle()) == 2
    });

    let mut home = Home::reach(&runner.homes());
    let cursor = mirror.cursor();
    assert_eq!(
        home.ask(Ask::Follow {
            handle: handle(),
            since: cursor,
        }),
        Ok(Answered::Following)
    );
    let caught_up = home.batch();
    assert_eq!(caught_up.from, cursor, "from where home was");
    let numbers: Vec<usize> = caught_up
        .entries
        .iter()
        .map(|written| written.number)
        .collect();
    assert_eq!(
        numbers,
        (before..before + numbers.len()).collect::<Vec<_>>(),
        "only what was written while home was away, each once"
    );
    assert!(matches!(mirror.keep(&caught_up), Synced::Applied { .. }));
    assert!(
        matches!(mirror.keep(&caught_up), Synced::Stale { .. }),
        "kept once"
    );
    if !ended(2)(&caught_up.head) {
        mirror.follow_until(&mut home, ended(2));
    }
    assert_eq!(sent(&mirror.entries()), ["Fix the cart.", "Go on."]);
    assert_eq!(replies(&mirror.entries()), SAID[..2]);

    assert_eq!(
        home.tell(vec![(Seq::OPEN, open(&from)), (Seq(2), line("Go on."))]),
        Ok(Answered::Told { taken: Seq(2) }),
        "what home sent before, sent again, is taken no more"
    );
    assert_eq!(
        home.tell(vec![(Seq(2), line("Go on.")), (Seq(3), line("Finish."))]),
        Ok(Answered::Told { taken: Seq(3) })
    );
    mirror.follow_until(&mut home, ended(3));
    assert_eq!(
        sent(&mirror.entries()),
        ["Fix the cart.", "Go on.", "Finish."],
        "each line once"
    );
    assert_eq!(replies(&mirror.entries()), SAID);
}

#[test]
fn a_runner_that_starts_again_does_no_order_again_and_is_followed_from_where_home_was() {
    let mut runner = Runner::start(&scenario());
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, _) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open(&from))]).unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    // A line sent while the first turn runs would go into it.
    mirror.follow_until(&mut home, ended(1));
    home.tell(vec![(Seq(2), line("Go on."))]).unwrap();
    mirror.follow_until(&mut home, ended(2));
    let before = mirror.entries().len();
    drop(home);

    runner.again();
    let mut home = Home::reach(&runner.homes());
    let cursor = mirror.cursor();
    home.ask(Ask::Follow {
        handle: handle(),
        since: cursor,
    })
    .unwrap();
    let caught_up = home.batch();
    assert_eq!(
        (caught_up.from, caught_up.to),
        (cursor, cursor),
        "nothing was written since"
    );
    assert_eq!(caught_up.entries, []);
    assert_eq!(caught_up.head.turns_ended, 2);
    assert!(matches!(mirror.keep(&caught_up), Synced::Applied { .. }));

    assert_eq!(
        home.tell(vec![
            (Seq::OPEN, open(&from)),
            (Seq(2), line("Go on.")),
            (Seq(3), line("Finish.")),
        ]),
        Ok(Answered::Told { taken: Seq(3) })
    );
    mirror.follow_until(&mut home, ended(3));
    assert_eq!(
        sent(&mirror.entries()),
        ["Fix the cart.", "Go on.", "Finish."]
    );
    assert!(mirror.entries().len() > before);
}

#[test]
fn a_line_sent_while_the_chat_works_goes_once_after_the_runner_starts_again() {
    let mut runner = Runner::start(&json!({ "turns": [
        { "when": "cart", "steps": [{ "sleep": 60_000 }, { "say": "Too late." }] },
        { "when": "Go on", "steps": [{ "say": SAID[1] }] },
    ] }));
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, _) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open(&from))]).unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    mirror.follow_until(&mut home, |stands| stands.state == Phase::Busy);
    assert_eq!(
        home.tell(vec![(Seq(2), line("Go on."))]),
        Ok(Answered::Told { taken: Seq(2) }),
        "taken while the chat works"
    );
    drop(home);

    runner.again();
    let mut home = Home::reach(&runner.homes());
    home.ask(Ask::Follow {
        handle: handle(),
        since: mirror.cursor(),
    })
    .unwrap();
    while !sent(&mirror.entries()).contains(&"Go on.") {
        mirror.follow_until(&mut home, |_| true);
    }
    drop(home);

    runner.again();
    let mut home = Home::reach(&runner.homes());
    assert_eq!(home.tell(Vec::new()), Ok(Answered::Told { taken: Seq(2) }));
    home.ask(Ask::Follow {
        handle: handle(),
        since: mirror.cursor(),
    })
    .unwrap();
    mirror.follow_until(&mut home, |_| true);
    assert_eq!(
        sent(&mirror.entries()),
        ["Fix the cart.", "Go on."],
        "the line went once, and not again as the runner started again"
    );
}

/// What Cox said in the chat of orders that may not have been done.
fn undone(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Aside(text) if text.contains("Cox stopped as it was") => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_order_the_runner_stopped_at_is_told_in_the_chat_once_and_not_done_again() {
    let mut runner = Runner::start(&scenario());
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, _) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open(&from))]).unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    mirror.follow_until(&mut home, ended(1));
    drop(home);
    waits::until("the opening is kept as done", || {
        runner.doing(&handle()) == "[]"
    });

    // Taken, and not done: a line it was sending, a stop, and a closing,
    // which its home sends again.
    runner.again_as(|kept| {
        let doing = [line("Go on."), Order::Stop, Order::Close { have: None }];
        let doing = serde_json::to_string(&doing).unwrap();
        assert!(kept.take(&handle(), Seq(2), "[]", "[]").unwrap());
        assert!(kept.take(&handle(), Seq(3), "[]", "[]").unwrap());
        assert!(kept.take(&handle(), Seq(4), "[]", &doing).unwrap());
    });
    waits::until("what was told is kept", || runner.doing(&handle()) == "[]");
    for _ in 0..2 {
        let mut home = Home::reach(&runner.homes());
        assert_eq!(
            home.tell(vec![(Seq(2), line("Go on."))]),
            Ok(Answered::Told { taken: Seq(4) })
        );
        home.ask(Ask::Follow {
            handle: handle(),
            since: mirror.cursor(),
        })
        .unwrap();
        mirror.follow_until(&mut home, |_| true);
        let entries = mirror.entries();
        assert_eq!(
            undone(&entries),
            [
                "A line its home sent may not have reached the agent: Cox stopped as it was \
                 sending it, and does not send it again. The line: Go on.",
                "The stop its home sent may not have been done: Cox stopped as it was doing it, \
                 and does not do it again.",
            ]
        );
        assert_eq!(sent(&entries), ["Fix the cart."], "the line is not sent");
        drop(home);
        runner.again();
    }
}

/// Leaves the worktree that opening the chat on `fix-cart` makes, of the
/// runner's `repository`, as a runner that stopped before it kept the
/// chat leaves it.
fn leave_worktree(runner: &Runner, repository: &Path, from: &str) -> PathBuf {
    let left = runner.worktree("fix-cart");
    let path = left.display().to_string();
    run_git(
        repository,
        &["worktree", "add", "--quiet", "-b", "fix-cart", &path, from],
    )
    .unwrap();
    left
}

#[test]
fn an_open_sent_again_takes_over_the_worktree_a_crash_left_and_opens_once() {
    let runner = Runner::start(&scenario());
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, repository) = placed(&mut home);
    leave_worktree(&runner, &repository, &from);

    for _ in 0..2 {
        assert_eq!(
            home.tell(vec![(Seq::OPEN, open(&from))]),
            Ok(Answered::Told { taken: Seq::OPEN })
        );
    }
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    let batches = mirror.follow_until(&mut home, ended(1));
    assert_eq!(
        batches.last().unwrap().head.commit.as_deref(),
        Some(from.as_str()),
        "in the worktree left"
    );
    assert_eq!(sent(&mirror.entries()), ["Fix the cart."], "opened once");
}

#[test]
fn an_open_does_not_take_over_a_worktree_with_work_past_its_commit_or_another_chat_s() {
    let runner = Runner::start(&scenario());
    let mut home = Home::reach(&runner.homes());
    let (from, repository) = placed(&mut home);
    let left = leave_worktree(&runner, &repository, &from);
    std::fs::write(left.join("cart.rs"), "fn total() {}\n").unwrap();

    let refused = home.tell(vec![(Seq::OPEN, open(&from))]).unwrap_err();
    assert!(
        refused.ends_with("has 1 file changed not committed"),
        "{refused}"
    );
    run_git(&left, &["add", "cart.rs"]).unwrap();
    run_git(&left, &["commit", "--quiet", "-m", "only here"]).unwrap();
    let refused = home.tell(vec![(Seq::OPEN, open(&from))]).unwrap_err();
    assert!(
        refused.ends_with(&format!("has commits past {from}")),
        "{refused}"
    );
    assert_eq!(
        home.ask(Ask::Follow {
            handle: handle(),
            since: Rev::default(),
        }),
        Ok(Answered::Gone),
        "nothing opened"
    );

    let other: Handle = "home-1/43".parse().unwrap();
    assert_eq!(
        home.tell_as(&other, vec![(Seq::OPEN, open_on(&from, "fix-total", None))]),
        Ok(Answered::Told { taken: Seq::OPEN })
    );
    let refused = home
        .tell(vec![(Seq::OPEN, open_on(&from, "fix-total", None))])
        .unwrap_err();
    assert!(
        refused.starts_with("the worktree at ") && refused.contains(" is chat "),
        "{refused}"
    );
}

#[test]
fn a_chat_runs_in_the_permission_mode_its_home_asks_for() {
    let mode = json!({
        "id": "mode", "name": "Mode", "category": "mode", "type": "select",
        "currentValue": "default",
        "options": [
            { "value": "default", "name": "Default" },
            { "value": "acceptEdits", "name": "Accept edits" },
        ],
    });
    let mut scenario = scenario();
    scenario["configOptions"] = json!([mode]);
    let runner = Runner::start(&scenario);
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, _) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open_in(&from, Some("acceptEdits")))])
        .unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    mirror.follow_until(&mut home, ended(1));

    let settings = runner.settings(&handle());
    let mode = settings
        .iter()
        .find(|setting| setting.id == "mode")
        .unwrap();
    assert_eq!(mode.value, "acceptEdits");
}

#[test]
fn an_order_that_comes_before_the_one_ahead_of_it_is_not_taken() {
    let runner = Runner::start(&scenario());
    let mut home = Home::reach(&runner.homes());
    let (from, _) = placed(&mut home);

    assert!(
        home.tell(vec![(Seq(1), line("Hi."))]).is_err(),
        "the first order opens the chat"
    );
    assert_eq!(
        home.ask(Ask::Follow {
            handle: handle(),
            since: Rev::default(),
        }),
        Ok(Answered::Gone),
        "nothing opened"
    );
    assert_eq!(
        home.tell(vec![(Seq::OPEN, open(&from))]),
        Ok(Answered::Told { taken: Seq(1) })
    );
    assert!(
        home.tell(vec![(Seq(3), line("Hi."))]).is_err(),
        "2 is not taken"
    );
    assert_eq!(home.tell(Vec::new()), Ok(Answered::Told { taken: Seq(1) }));
}

#[test]
fn a_chat_closed_twice_takes_its_worktree_away_once_home_holds_its_commits() {
    let runner = Runner::start(&scenario());
    let mirror = Mirror::new();
    let mut home = Home::reach(&runner.homes());
    let (from, repository) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open(&from))]).unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    mirror.follow_until(&mut home, ended(1));
    let worktree = runner.worktree("fix-cart");
    assert!(worktree.is_dir(), "the chat works in a worktree of its own");
    let start = peer::start_ref("fix-cart");
    let pushed = |start: &str| run_git(&repository, &["rev-parse", "--verify", "--quiet", start]);
    assert!(
        pushed(&start).is_ok(),
        "home pushed the commit it starts from"
    );

    let close = || Order::Close {
        have: Some(from.clone()),
    };
    assert_eq!(
        home.tell(vec![(Seq(2), close())]),
        Ok(Answered::Told { taken: Seq(2) })
    );
    assert_eq!(
        home.tell(vec![(Seq(3), close())]),
        Ok(Answered::Told { taken: Seq(3) })
    );
    mirror.follow_until(&mut home, |stands| {
        stands.state == Phase::Closed && stands.taken == Seq(3)
    });
    assert!(!worktree.exists());
    assert!(
        pushed(&start).is_err(),
        "nor is the commit it started from held for it"
    );
    let taken_away = mirror
        .entries()
        .iter()
        .filter(|entry| matches!(entry, Entry::Aside(note) if note.starts_with("Took away the worktree")))
        .count();
    assert_eq!(taken_away, 1, "once");
}

#[test]
fn a_chat_closed_with_commits_home_does_not_hold_keeps_its_worktree() {
    let runner = Runner::start(&scenario());
    let mut home = Home::reach(&runner.homes());
    let mirror = Mirror::new();
    let (from, _) = placed(&mut home);
    home.tell(vec![(Seq::OPEN, open(&from))]).unwrap();
    home.ask(Ask::Follow {
        handle: handle(),
        since: Rev::default(),
    })
    .unwrap();
    mirror.follow_until(&mut home, ended(1));
    let worktree = runner.worktree("fix-cart");
    run_git(
        &worktree,
        &["commit", "--quiet", "--allow-empty", "-m", "only here"],
    )
    .unwrap();

    home.tell(vec![(
        Seq(2),
        Order::Close {
            have: Some(from.clone()),
        },
    )])
    .unwrap();
    mirror.follow_until(&mut home, |stands| stands.state == Phase::Closed);
    assert!(worktree.is_dir());
    let why = format!("stays: it has commits past {from}.");
    assert!(
        mirror
            .entries()
            .iter()
            .any(|entry| matches!(entry, Entry::Aside(note) if note.ends_with(&why))),
        "the chat says why"
    );
}

#[test]
fn nothing_is_placed_outside_the_runner_s_projects() {
    let runner = Runner::start(&scenario());
    let mut home = Home::reach(&runner.homes());
    for (project, directory) in [
        ("../shop", "app"),
        ("shop", "../app"),
        (".shop", "app"),
        ("", "app"),
    ] {
        assert!(
            home.ask(Ask::Place {
                project: project.to_owned(),
                directory: directory.to_owned(),
                origin: None,
            })
            .is_err(),
            "{project}/{directory}"
        );
    }
    assert!(!runner.projects.join("shop").exists());
}

#[test]
fn a_window_s_hello_on_the_socket_of_the_homes_stops_nothing() {
    let runner = Runner::start(&scenario());
    let mut window = connected(&runner.homes());
    window.set_read_timeout(Some(waits::GIVEN_UP)).unwrap();
    window
        .write_all(b"{\"version\":null,\"asks\":\"stop\"}\n")
        .unwrap();
    let mut heard = String::new();
    let mut lines = BufReader::new(window);
    lines.read_line(&mut heard).unwrap();
    assert!(
        matches!(serde_json::from_str(&heard), Ok(Greeting::Up(_))),
        "greeted as a home: {heard}"
    );
    heard.clear();
    assert_eq!(lines.read_line(&mut heard).unwrap(), 0, "and let go");

    let mut home = Home::reach(&runner.homes());
    assert_eq!(home.ask(Ask::Ping), Ok(Answered::Pong), "coxd runs on");
}
