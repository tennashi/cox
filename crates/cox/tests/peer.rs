//! A home reaching the coxd of another machine through `cox --mcp`, as
//! it does over ssh: the relay carries what the two coxds say, line for
//! line.

use coxd::testing::scratch;
use coxd::testing::waits;

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Command, Stdio};
use std::rc::Rc;

use cox_core::peer::{self, Answered, Ask, Frame, Greeting, Peer};
use cox_core::store::Store;

#[test]
fn a_home_reaches_coxd_through_the_relay_it_runs_over_ssh() {
    let folder = scratch::made("peer-relay");
    let data = folder.join("data");
    let socket = data.join("run").join("coxd.sock");
    let homes = socket.with_file_name(coxd::daemon::peers::guests::SOCKET);
    let coxd = {
        let (socket, home) = (socket.clone(), folder.join("home"));
        std::thread::spawn(move || {
            coxd::host::storage::keep_on_this_thread(Some(data));
            let launcher = coxd::daemon::Launcher {
                agents: coxd::programs::agents::Agents::new(Vec::new(), Vec::new(), Vec::new()),
                path: std::env::var_os("PATH").unwrap_or_default(),
                exe: None,
                dial: None,
                mcp: None,
            };
            coxd::daemon::process::run(
                &socket,
                home,
                || {
                    Ok(coxd::daemon::process::Chats::kept(
                        Store::in_memory().unwrap(),
                    ))
                },
                move || Rc::new(launcher),
                &coxd::host::telemetry::Telemetry::off(),
                || {},
            )
        })
    };
    waits::until("coxd serves homes", || homes.exists());

    let mut relay = Command::new(env!("CARGO_BIN_EXE_cox"))
        .args([coxd::agent::mcp::OPTION, homes.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to_runner = relay.stdin.take().unwrap();
    let mut from_runner = BufReader::new(relay.stdout.take().unwrap()).lines();
    let mut heard = || from_runner.next().expect("the runner says more").unwrap();

    let Ok(Greeting::Up(runner)) = serde_json::from_str(&heard()) else {
        panic!("the runner greets first, as a coxd that is up");
    };
    assert_eq!(runner.speaks, peer::SPEAKS);
    let home = Greeting::Up(Peer {
        install: "home-1".to_owned().try_into().unwrap(),
        speaks: peer::SPEAKS,
        build: "a test".to_owned(),
    });
    let ping = Frame::Ask {
        id: 1,
        ask: Ask::Ping,
    };
    for said in [serde_json::to_string(&home), serde_json::to_string(&ping)] {
        writeln!(to_runner, "{}", said.unwrap()).unwrap();
    }
    assert_eq!(
        serde_json::from_str::<Frame>(&heard()).unwrap(),
        Frame::Answer {
            id: 1,
            answer: Ok(Answered::Pong),
        }
    );

    drop(to_runner);
    assert!(relay.wait().unwrap().success(), "the relay ends with home");
    std::fs::remove_file(&socket).unwrap();
    coxd.join().unwrap().unwrap();
}
