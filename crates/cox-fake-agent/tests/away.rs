//! A subagent that a chat at home runs on another machine, from end to
//! end: the home coxd, its parent chat's agent `cox-fake-agent` calling
//! Cox's `agent` with `machine`, and the coxd of the other machine, whose
//! chat's agent is `cox-fake-agent` too, reached through the relay as
//! `ssh` would run it. Home goes away while the subagent works there, and
//! comes back.

#[expect(dead_code, reason = "these tests use only part of the runner")]
mod runner;

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cox_core::entry::Entry;
use cox_core::peer::{self, Answered, Ask, Frame, Greeting, Handle, Peer, Seq};
use cox_core::store::{ChatId, KeptChat, Store};
use coxd::daemon::peers::machines::Dial;
use coxd::daemon::wire::{FromDaemon, ToDaemon};
use coxd::testing::{run_git, scratch, waits};
use runner::Runner;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

/// The home coxd, run in this process as a window runs it, its data in a
/// folder of the test's own.
struct Home {
    folder: PathBuf,
    runner: PathBuf,
    running: Option<coxd::daemon::Running>,
    /// The chats it shows the human as they open.
    revealed: std::sync::mpsc::Receiver<u64>,
}

impl Home {
    fn start(folder: PathBuf, runner: PathBuf) -> Self {
        let socket = runner.clone();
        let agent = env!("CARGO_BIN_EXE_cox-fake-agent");
        let dial = Dial {
            relay: Arc::new(move |_| {
                let mut command = tokio::process::Command::new(agent);
                command.arg("--mcp").arg(&socket);
                command
            }),
            git: Arc::new(|_, repository| repository.display().to_string()),
        };
        Self::start_with(folder, runner, dial)
    }

    /// Starts it with the other machines reached as `dial` says.
    fn start_with(folder: PathBuf, runner: PathBuf, dial: Dial) -> Self {
        let data = folder.join("data");
        coxd::host::storage::keep_on_this_thread(Some(data.clone()));
        let agent = env!("CARGO_BIN_EXE_cox-fake-agent");
        let played = folder.join("parent.json").display().to_string();
        let launcher = coxd::daemon::Launcher {
            agents: coxd::programs::agents::Agents::new(
                vec![agent.to_owned(), played],
                Vec::new(),
                Vec::new(),
            ),
            path: std::env::var_os("PATH").unwrap_or_default(),
            exe: Some(PathBuf::from(agent)),
            dial: Some(dial),
            mcp: None,
        };
        let chats = data.join("chats.sqlite");
        let (window, heard) = unbounded_channel();
        let running = coxd::daemon::start(
            folder.join("home"),
            true,
            move || coxd::daemon::process::Chats::kept(Store::open(&chats).unwrap()),
            move || Rc::new(launcher),
            window,
        );
        let (reveal, revealed) = std::sync::mpsc::channel();
        let to = running.link.to.clone();
        std::thread::spawn(move || be_the_window(heard, &to, &reveal));
        Self {
            folder,
            runner,
            running: Some(running),
            revealed,
        }
    }

    /// Stops it, does `meanwhile`, and starts it again on what it kept.
    fn away(mut self, meanwhile: impl FnOnce()) -> Self {
        drop(self.running.take());
        meanwhile();
        Self::start(self.folder.clone(), self.runner.clone())
    }

    fn send(&self, message: ToDaemon) {
        self.running.as_ref().unwrap().link.send(message);
    }

    /// Opens a chat in the project at `folder`, as the human does, and
    /// answers its key.
    fn open(&mut self, folder: &Path) -> u64 {
        self.send(ToDaemon::Open {
            folder: Some(folder.to_owned()),
        });
        self.revealed
            .recv_timeout(waits::GIVEN_UP)
            .expect("home shows the chat it opened")
    }

    /// What it keeps, as a window reads it beside it.
    fn kept(&self) -> Store {
        Store::open(&self.folder.join("data").join("chats.sqlite")).unwrap()
    }

    fn chat(&self, name: &str) -> Option<KeptChat> {
        self.kept()
            .chats()
            .unwrap()
            .into_iter()
            .find(|chat| chat.name == name)
    }

    fn entries(&self, chat: ChatId) -> Vec<Entry> {
        self.kept().entries(chat).unwrap()
    }

    /// What this home is named by, to the other machine.
    fn install(&self) -> String {
        std::fs::read_to_string(self.folder.join("data").join("state").join("install"))
            .unwrap()
            .trim()
            .to_owned()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        drop(self.running.take());
    }
}

#[test]
fn a_subagent_for_a_machine_that_cannot_be_reached_fails_at_once_and_opens_nothing() {
    let (folder, project, _, _) = made_home();
    let unreachable = Dial {
        relay: Arc::new(|_| {
            let mut command = tokio::process::Command::new("sh");
            command.args([
                "-c",
                "echo 'ssh: connect to host sub port 22: Host is down' >&2; exit 255",
            ]);
            command
        }),
        git: Arc::new(|_, repository| repository.display().to_string()),
    };
    let mut home = Home::start_with(folder, PathBuf::new(), unreachable);
    let parent = home.open(&project);
    home.send(ToDaemon::Submit {
        key: parent,
        text: "Run it on sub.".to_owned(),
        attached: Vec::new(),
        step: None,
    });
    waits::until("the parent's agent hears why", || {
        home.chat("Run it on sub.").is_some_and(|parent| {
            replies(&home.entries(parent.id)).iter().any(|reply| {
                reply.contains(
                    "`sub` cannot take the subagent: it cannot be reached: ssh: connect \
                     to host sub port 22: Host is down. Nothing was opened",
                )
            })
        })
    });
    assert_eq!(home.chat("Fix the cart"), None, "nothing is kept");
    assert_eq!(home.kept().away().unwrap(), [], "nothing is owed");
}

/// Answers, as a window with no stage, what home tells it, `heard`, on
/// `to`, and passes on the chats it shows the human on `reveal`, until
/// home goes.
fn be_the_window(
    mut heard: UnboundedReceiver<FromDaemon>,
    to: &tokio::sync::mpsc::UnboundedSender<ToDaemon>,
    reveal: &std::sync::mpsc::Sender<u64>,
) {
    while let Some(told) = heard.blocking_recv() {
        match told {
            FromDaemon::Prepare { id, .. } => {
                let _ = to.send(ToDaemon::Prepared { id, port: None });
            }
            FromDaemon::Reveal { key } => {
                let _ = reveal.send(key);
            }
            _ => {}
        }
    }
}

/// The lines Cox sent the agent among `entries`, in the human's place or
/// its opener's.
fn cox_lines(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Cox(text) => Some(text.as_str()),
            Entry::Reports(reports) => Some(reports.line.as_str()),
            _ => None,
        })
        .collect()
}

fn replies(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Reply(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The reports among the lines Cox sent the parent's agent.
fn reports(entries: &[Entry]) -> Vec<String> {
    cox_lines(entries)
        .into_iter()
        .filter(|line| line.contains("The subagent \"Fix the cart\""))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_subagent_on_another_machine_works_on_while_home_is_away_and_reports_once_it_is_back() {
    let home_gone = scratch::made("away-signal").join("home-gone");
    let runner = Runner::start(&subagent_s_turns(&home_gone));
    let (folder, project, app, from) = made_home();
    let mut home = Home::start(folder.clone(), runner.homes());
    let parent = home.open(&project);
    home.send(ToDaemon::Submit {
        key: parent,
        text: "Run it on sub.".to_owned(),
        attached: Vec::new(),
        step: None,
    });
    waits::until("the subagent's chat is kept at home", || {
        home.chat("Fix the cart").is_some()
    });
    let child = home.chat("Fix the cart").unwrap();
    let parent_chat = home.chat("Run it on sub.").unwrap();
    assert_eq!(
        child.parent,
        Some(parent_chat.id),
        "under the chat that ran it"
    );
    waits::until("the subagent's reply shows in home's copy", || {
        replies(&home.entries(child.id)).contains(&"Hello from the other machine.")
    });
    waits::until("the parent's agent says where the subagent runs", || {
        let handed = replies(&home.entries(parent_chat.id)).join("\n");
        handed.contains("It runs on `sub`, so it has no stage")
            && handed.contains("`cox-sub/fix-cart` in the directory `app`")
    });

    let handle: Handle = format!("{}/{}", home.install(), child.id.number())
        .parse()
        .unwrap();
    let worktree = runner.projects.join("shop/worktrees/app/fix-cart");
    let home = home.away(|| {
        assert_eq!(runner.turns_ended(&handle), 0, "it works as home goes");
        run_git(
            &worktree,
            &["commit", "--quiet", "--allow-empty", "-m", "Fix the cart"],
        )
        .unwrap();
        std::fs::write(worktree.join("notes.txt"), "not yet").unwrap();
        std::fs::write(&home_gone, "").unwrap();
        waits::until("the subagent ends its turn while home is away", || {
            runner.turns_ended(&handle) == 1
        });
    });
    let fixed = run_git(&worktree, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();

    waits::until("the parent hears the subagent's report", || {
        !reports(&home.entries(parent_chat.id)).is_empty()
    });
    let report = &reports(&home.entries(parent_chat.id))[0];
    assert!(report.contains("Done with the cart."), "{report}");
    let short = |commit: &str| commit.chars().take(7).collect::<String>();
    assert!(
        report.contains(&format!(
            "Fetched `cox-sub/fix-cart` at `{}`, 1 commit past `{}`; 1 file is left \
             uncommitted on `sub`.",
            short(&fixed),
            short(&from)
        )),
        "{report}"
    );
    assert_eq!(
        run_git(&app, &["rev-parse", "refs/remotes/cox-sub/fix-cart"])
            .unwrap()
            .trim(),
        fixed,
        "the branch came home"
    );

    waits::until("the line the parent sent is done there", || {
        replies(&home.entries(child.id)).contains(&"Went on with it.")
    });
    waits::until("the parent hears the second report", || {
        reports(&home.entries(parent_chat.id)).len() == 2
    });
    waits::until("the chat there is closed once home is done with it", || {
        runner.closed(&handle)
    });
    let child_entries = home.entries(child.id);
    assert_eq!(
        cox_lines(&child_entries)
            .iter()
            .filter(|line| **line == "Go on.")
            .count(),
        1,
        "the line went once"
    );
    let reported = reports(&home.entries(parent_chat.id));
    assert_eq!(reported.len(), 2, "each report once: {reported:?}");
    assert!(reported[1].contains("Went on with it."), "{}", reported[1]);
    assert!(
        home.chat("Fix the cart").unwrap().resolved.is_some(),
        "the human sees it done"
    );
}

#[test]
fn a_line_for_a_subagent_at_work_here_goes_into_its_turn_and_one_report_comes() {
    let folder = scratch::made("steer-home");
    std::fs::create_dir_all(folder.join("data")).unwrap();
    std::fs::write(
        folder.join("data").join("settings.json"),
        json!({ "subagents": "chats" }).to_string(),
    )
    .unwrap();
    let at_work = folder.join("at-work");
    std::fs::write(
        folder.join("parent.json"),
        json!({ "turns": [
            { "when": "handed this work", "steps": [{ "say": "Heard it." }] },
            { "when": "Mend the basket", "steps": [
                { "say": "Started." },
                { "wait_for": "steer" },
                { "say": "Mended and tested." },
            ] },
            { "when": "Hand it off", "steps": [
                { "call": { "tool": "agent", "arguments": {
                    "description": "Fix the cart",
                    "prompt": "Mend the basket.",
                    "run_in_background": true,
                } } },
                { "wait_for": { "file": at_work } },
                { "call": { "tool": "agent_continue", "arguments": {
                    "title": "Fix the cart",
                    "prompt": "And the tests.",
                    "run_in_background": true,
                } } },
                said_at_once("Sent: {result}"),
            ] },
        ] })
        .to_string(),
    )
    .unwrap();
    let project = folder.join("home").join("projects").join("shop");
    std::fs::create_dir_all(&project).unwrap();
    let mut home = Home::start(folder.clone(), folder.join("no-runner"));
    let parent = home.open(&project);
    home.send(ToDaemon::Submit {
        key: parent,
        text: "Hand it off.".to_owned(),
        attached: Vec::new(),
        step: None,
    });
    waits::until("the subagent is at work", || {
        home.chat("Fix the cart")
            .is_some_and(|child| replies(&home.entries(child.id)).contains(&"Started."))
    });
    let child = home.chat("Fix the cart").unwrap();
    let parent_chat = home.chat("Hand it off.").unwrap();

    std::fs::write(&at_work, "").unwrap();

    waits::until(
        "the subagent took the line into its turn and ended it",
        || {
            replies(&home.entries(child.id))
                .iter()
                .any(|reply| reply.contains("Mended and tested."))
        },
    );
    waits::until("the parent hears the report", || {
        !reports(&home.entries(parent_chat.id)).is_empty()
    });
    let sent = replies(&home.entries(parent_chat.id)).join("\n");
    assert!(
        sent.contains("Your line went into the turn the subagent \"Fix the cart\" takes"),
        "{sent}"
    );
    let child_entries = home.entries(child.id);
    assert_eq!(
        cox_lines(&child_entries),
        ["Mend the basket.", "And the tests."],
        "each line once, as Cox's"
    );
    assert!(
        !child_entries
            .iter()
            .any(|entry| matches!(entry, Entry::Human(_))),
        "none as the human's"
    );
    waits::until("the parent took its turn on the report", || {
        replies(&home.entries(parent_chat.id)).contains(&"Heard it.")
    });
    let reported = reports(&home.entries(parent_chat.id));
    assert_eq!(reported.len(), 1, "one report: {reported:?}");
    assert!(
        reported[0].contains("Mended and tested."),
        "{}",
        reported[0]
    );
}

/// The folder of the home coxd, with its settings listing the machine
/// `sub`, the scenario of its parent chat's agent, and its project `shop`
/// with the repository `app`: answers the folder, the project's, the
/// repository's, and the commit the repository is at.
fn made_home() -> (PathBuf, PathBuf, PathBuf, String) {
    let folder = scratch::made("away-home");
    std::fs::create_dir_all(folder.join("data")).unwrap();
    std::fs::write(
        folder.join("data").join("settings.json"),
        json!({ "machines": [{ "name": "sub" }], "subagents": "chats" }).to_string(),
    )
    .unwrap();
    std::fs::write(
        folder.join("parent.json"),
        json!({ "turns": [
            // Ahead of the first, which the conversation told a session
            // started anew still holds the words of.
            { "when": "handed this work", "steps": [
                { "call": { "tool": "agent_continue", "arguments": {
                    "title": "Fix the cart",
                    "prompt": "Go on.",
                    "run_in_background": true,
                } } },
                said_at_once("Went on: {result}"),
            ] },
            { "when": "handed this work", "steps": [{ "say": "Heard it all." }] },
            { "when": "Run it", "steps": [
                { "call": { "tool": "agent", "arguments": {
                    "description": "Fix the cart",
                    "prompt": "Fix the cart.",
                    "machine": "sub",
                    "worktree": { "directory": "app", "branch": "fix-cart" },
                    "run_in_background": true,
                } } },
                said_at_once("Handed off: {result}"),
            ] },
        ] })
        .to_string(),
    )
    .unwrap();
    let project = folder.join("home").join("projects").join("shop");
    let app = project.join("directories").join("app");
    std::fs::create_dir_all(&app).unwrap();
    run_git(&app, &["init", "--quiet", "-b", "main"]).unwrap();
    run_git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]).unwrap();
    let from = run_git(&app, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();

    (folder, project, app, from)
}

/// The step of a scenario that replies with `text` whole, rather than a
/// word at a time as `say` does. What a tool answered is some 150 words,
/// which `say` spreads over as many timers of 30 ms: over 4 s on a
/// machine whose timers are on time, and three times that on CI's Macs,
/// more as they are busy, until a wait for the reply gives up.
fn said_at_once(text: &str) -> serde_json::Value {
    json!({ "update": {
        "sessionUpdate": "agent_message_chunk",
        "content": { "type": "text", "text": text },
    } })
}

/// What the subagent does on the other machine: a first turn that ends
/// only once the file `home_gone` is there, as the test makes it once home
/// went away, and a second once told to go on.
fn subagent_s_turns(home_gone: &Path) -> serde_json::Value {
    json!({ "turns": [
        // Ahead of the first, as for the parent's.
        { "when": "Go on", "steps": [{ "say": "Went on with it." }] },
        { "when": "cart", "steps": [
            { "say": "Hello from the other machine." },
            { "wait_for": { "file": home_gone } },
            { "say": "Done with the cart." },
        ] },
    ] })
}

#[test]
fn a_subagent_whose_opening_went_unanswered_opens_once_the_machine_is_back() {
    let repository = scratch::made("away-played-app");
    run_git(&repository, &["init", "--quiet", "--bare"]).unwrap();
    let (socket, opened) = hangs_up_on_the_first_opening(repository);
    let (folder, project, _, _) = made_home();
    let mut home = Home::start(folder, socket);
    let parent = home.open(&project);
    home.send(ToDaemon::Submit {
        key: parent,
        text: "Run it on sub.".to_owned(),
        attached: Vec::new(),
        step: None,
    });
    waits::until("the parent's agent hears how the subagent opened", || {
        home.chat("Run it on sub.").is_some_and(|parent| {
            replies(&home.entries(parent.id)).iter().any(|reply| {
                // Said whole, as the answer ends either way.
                reply.starts_with("Handed off: ")
                    && (reply.contains("each time it ends a turn")
                        || reply.ends_with("Its chat is marked done.")
                        || reply.ends_with("or tell the human."))
            })
        })
    });
    let parent = home.chat("Run it on sub.").unwrap();
    let handed = replies(&home.entries(parent.id)).join("\n");
    assert!(
        handed.contains("It runs on `sub`, so it has no stage"),
        "the machine may have opened it, so it is kept: {handed}"
    );
    waits::until("the opening goes again once the machine is back", || {
        opened.load(Ordering::SeqCst) == 2 && !home.kept().away().unwrap()[0].owes
    });
    assert_eq!(
        home.chat("Fix the cart").unwrap().resolved,
        None,
        "it is not marked done"
    );
}

/// A coxd the test plays on a socket of its own, its repositories all at
/// `repository`, which hangs up as it is told to open a chat the first
/// time, before it answers, as a connection lost then, and takes it the
/// next: answers the socket, and how many openings it was told.
fn hangs_up_on_the_first_opening(repository: PathBuf) -> (PathBuf, Arc<AtomicUsize>) {
    let socket = scratch::made("away-played").join("peer.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let told = Arc::clone(&opened);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let (told, repository) = (Arc::clone(&told), repository.clone());
            std::thread::spawn(move || play(stream, &told, &repository));
        }
    });
    (socket, opened)
}

fn play(stream: UnixStream, opened: &AtomicUsize, repository: &Path) {
    let mut write = stream.try_clone().unwrap();
    let mut say = |said: serde_json::Value| {
        let _ = writeln!(write, "{said}");
    };
    say(json!(Greeting::Up(Peer {
        install: "runner-1".to_owned().try_into().unwrap(),
        speaks: peer::SPEAKS,
        build: "a test".to_owned(),
    })));
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let Ok(Frame::Ask { id, ask }) = serde_json::from_str::<Frame>(&line) else {
            continue;
        };
        let answer = match ask {
            Ask::Place { .. } => Answered::Placed {
                repository: repository.to_owned(),
            },
            Ask::Guests => Answered::Guests { guests: Vec::new() },
            Ask::Tell { orders, .. } => {
                let opens = orders.first().is_some_and(|(seq, _)| *seq == Seq::OPEN);
                if opens && opened.fetch_add(1, Ordering::SeqCst) == 0 {
                    return;
                }
                Answered::Told {
                    taken: orders.last().map_or(Seq::OPEN, |(seq, _)| *seq),
                }
            }
            Ask::Follow { .. } => Answered::Following,
            _ => Answered::Pong,
        };
        say(json!(Frame::Answer {
            id,
            answer: Ok(answer),
        }));
    }
}
