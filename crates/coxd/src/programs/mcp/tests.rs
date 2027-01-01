//! The servers of `mcp.json` as an agent on a relay's socket, the
//! settings screen's rows and the files of the data folder show them,
//! against a fake provider, from a data folder of each test's own.

use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use serde_json::{Value, json};

use super::listing::{Kind, Listing};
use super::*;
use crate::testing::mcp::{Answers, Like, Provider, Registers, Renews};
use crate::testing::{TempDir, waits};

/// A redirect that is not this Mac's, so the human pastes.
const ELSEWHERE: &str = "https://example.com/back";

/// A data folder of the test's own, which this thread keeps to, whose
/// `mcp.json` lists `servers`.
fn data(servers: &Value) -> TempDir {
    let data = TempDir::new();
    cox_core::storage::keep_on_this_thread(Some(data.to_path_buf()));
    list(&data, servers);
    data
}

/// Lists `servers` in the `mcp.json` of `data`.
fn list(data: &Path, servers: &Value) {
    let listed = json!({ "mcpServers": servers });
    cox_core::storage::write_whole(&data.join("mcp.json"), listed.to_string()).unwrap();
}

/// The entry of `provider` as a remote server whose client is the one
/// it knows, sent back to `redirect`.
fn remote(provider: &Provider, redirect: &str) -> Value {
    json!({
        "url": provider.url,
        "oauth": { "client_id": "id", "client_secret": "secret", "redirect": redirect },
    })
}

/// A provider like `like`, a data folder that lists it as `fake`, where
/// the human pastes, and the hub started on it.
fn started(like: Like) -> (Provider, TempDir, Mcp) {
    let provider = Provider::start(like, "id", "secret");
    let data = data(&json!({ "fake": remote(&provider, ELSEWHERE) }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    (provider, data, mcp)
}

/// As [`started`], with `fake` connected.
fn connected(like: Like) -> (Provider, TempDir, Mcp) {
    let (provider, data, mcp) = started(like);
    connect(&mcp, &provider);
    (provider, data, mcp)
}

/// The names of the servers a chat at `seat` is handed.
fn handed(mcp: &Mcp, seat: Seat) -> Vec<String> {
    let offers = mcp.offers(seat);
    offers
        .iter()
        .map(|offer| offer.name.as_str().to_owned())
        .collect()
}

/// How the server listed as `name` stands, as last told.
fn standing(mcp: &Mcp, name: &str) -> Option<Standing> {
    let rows = mcp.rows();
    let rows = rows.borrow();
    let row = rows.iter().find(|row| row.name == name)?;
    Some(row.standing.clone())
}

/// Waits until `fake` stands as `stands` says, and answers how.
fn stood(mcp: &Mcp, what: &str, stands: impl Fn(&Standing) -> bool) -> Standing {
    waits::until(what, || {
        standing(mcp, "fake").is_some_and(|now| stands(&now))
    });
    standing(mcp, "fake").unwrap()
}

/// Asks to connect `fake`, and answers the address the browser is to
/// open.
fn authorize(mcp: &Mcp) -> String {
    mcp.ask(Ask::Connect {
        server: "fake".to_owned(),
    });
    let awaiting = stood(mcp, "the browser is to open", |standing| {
        matches!(standing, Standing::Awaiting { .. })
    });
    let Standing::Awaiting { authorize, .. } = awaiting else {
        unreachable!("it awaits");
    };
    authorize
}

/// Connects `fake` as the human does: asks, consents at `provider`, and
/// pastes the address the browser ended at.
fn connect(mcp: &Mcp, provider: &Provider) {
    let redirected = provider.consent(&authorize(mcp));
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected,
    });
    stood(mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
}

/// Where the tokens of `fake` are kept in `data`.
fn grant(data: &Path) -> PathBuf {
    data.join("state/mcp/fake.json")
}

fn mode(file: &Path) -> u32 {
    fs::metadata(file).unwrap().permissions().mode() & 0o777
}

/// An agent on the socket of a relay: what the bridge would carry.
struct Agent {
    said: UnixStream,
    heard: BufReader<UnixStream>,
    /// What it heard while it waited for an answer to something else.
    aside: Vec<Value>,
    asked: u64,
}

impl Agent {
    /// An agent connected to the relay of `fake`.
    fn of(mcp: &Mcp) -> Self {
        let offers = mcp.offers(Seat::Project);
        let offer = offers.iter().find(|offer| offer.name.as_str() == "fake");
        let Some(Handed::Relayed { socket }) = offer.map(|offer| &offer.how) else {
            panic!("fake is not relayed: {offers:?}");
        };
        let said = UnixStream::connect(socket).unwrap();
        said.set_read_timeout(Some(waits::GIVEN_UP)).unwrap();
        Self {
            heard: BufReader::new(said.try_clone().unwrap()),
            said,
            aside: Vec::new(),
            asked: 0,
        }
    }

    /// An agent connected to the relay of `fake`, its session started.
    fn greeted(mcp: &Mcp) -> Self {
        let mut agent = Self::of(mcp);
        agent.hello();
        agent
    }

    fn say(&mut self, message: &Value) {
        writeln!(self.said, "{message}").unwrap();
    }

    /// The next message the relay says.
    fn hear(&mut self) -> Value {
        let mut line = String::new();
        let read = self.heard.read_line(&mut line).unwrap();
        assert_ne!(read, 0, "the relay hung up");
        serde_json::from_str(&line).unwrap()
    }

    /// Sends the request `method` with `params`, and answers its answer;
    /// what else comes meanwhile is put aside.
    fn ask(&mut self, method: &str, params: &Value) -> Value {
        self.asked += 1;
        let id = self.asked;
        self.say(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let message = self.hear();
            if message["id"] == id && message.get("method").is_none() {
                return message;
            }
            self.aside.push(message);
        }
    }

    /// Starts the session, as an agent does, and answers what
    /// `initialize` was answered.
    fn hello(&mut self) -> Value {
        let hello = self.ask(
            "initialize",
            &json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" },
            }),
        );
        self.say(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        hello
    }

    /// The names of the tools the server lists.
    fn tools(&mut self) -> Vec<String> {
        let listed = self.ask("tools/list", &json!({}));
        let tools = listed["result"]["tools"].as_array().unwrap();
        tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Calls `echo` with `text`, and answers the answer whole.
    fn echo(&mut self, text: &str) -> Value {
        self.ask(
            "tools/call",
            &json!({ "name": "echo", "arguments": { "text": text } }),
        )
    }

    /// Calls `echo` with `text`, and answers what it said back.
    fn echoed(&mut self, text: &str) -> Value {
        self.echo(text)["result"]["content"][0]["text"].clone()
    }

    /// Waits to be told that the tools changed, unless it was told while
    /// it waited for an answer.
    fn told_the_tools_changed(&mut self) {
        let told = if self.aside.is_empty() {
            self.hear()
        } else {
            self.aside.remove(0)
        };
        assert_eq!(told["method"], "notifications/tools/list_changed", "{told}");
    }
}

#[test]
fn a_chat_is_handed_the_servers_listed_for_where_it_sits() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let mut slack = remote(&provider, ELSEWHERE);
    slack["chats"] = json!(["standing"]);
    let _data = data(&json!({
        "files": { "command": "files-mcp" },
        "github": { "command": "npx", "chats": ["standing", "home"] },
        "slack": slack,
        "broken": { "args": ["-y"] },
    }));

    let mcp = Mcp::start(OsString::new()).unwrap();

    assert_eq!(handed(&mcp, Seat::Standing), ["files", "github", "slack"]);
    assert_eq!(handed(&mcp, Seat::Home), ["files", "github"]);
    assert_eq!(handed(&mcp, Seat::Project), ["files"]);
}

#[test]
fn no_mcp_json_hands_nothing() {
    let data = TempDir::new();
    cox_core::storage::keep_on_this_thread(Some(data.to_path_buf()));

    let mcp = Mcp::start(OsString::new()).unwrap();

    assert_eq!(handed(&mcp, Seat::Project), [] as [&str; 0]);
    assert_eq!(*mcp.rows().borrow(), []);
}

#[test]
fn a_chat_started_after_mcp_json_changed_is_handed_what_it_lists_now() {
    let data = data(&json!({ "files": { "command": "files-mcp" } }));
    let mcp = Mcp::start(OsString::new()).unwrap();

    list(
        &data,
        &json!({ "github": { "command": "npx" }, "notes": { "command": "notes" } }),
    );

    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project) == ["github", "notes"]
    });
}

/// Whether `allows` allows a call of `tool` of the server `server`.
fn allowed(allows: &Allows, server: &str, tool: &str) -> bool {
    allows.allows(crate::agent::setup::McpTool { server, tool })
}

#[test]
fn a_chat_that_runs_is_allowed_what_mcp_json_allows_now() {
    let data = data(&json!({
        "slack": { "command": "slack-mcp", "allow": ["slack_read_*"] },
    }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let (project, standing) = (mcp.allows(Seat::Project), mcp.allows(Seat::Standing));
    assert!(allowed(&project, "slack", "slack_read_channel"));
    assert!(!allowed(&project, "slack", "slack_send_message"));

    list(
        &data,
        &json!({
            "slack": { "command": "slack-mcp", "allow": ["slack_send_*"], "chats": ["standing"] },
        }),
    );

    waits::until("the chat is allowed what the file says now", || {
        allowed(&standing, "slack", "slack_send_message")
    });
    assert!(!allowed(&standing, "slack", "slack_read_channel"));
    assert!(
        !allowed(&project, "slack", "slack_send_message"),
        "a chat that would not be handed it now"
    );
}

#[test]
fn a_program_is_handed_as_the_file_found_on_the_path_with_what_it_runs_with() {
    let (bin, notes) = (TempDir::new(), TempDir::new());
    crate::testing::program(&bin.join("npx"));
    // Files of a program's name that cannot be run are not programs.
    fs::write(notes.join("npx"), "").unwrap();
    fs::write(notes.join("notes"), "").unwrap();
    let path = std::env::join_paths([notes.to_path_buf(), bin.to_path_buf()]).unwrap();
    let _data = data(&json!({
        "github": { "command": "npx", "args": ["-y", "server-github"], "env": { "TOKEN": "t" } },
        "absolute": { "command": bin.join("npx") },
        "missing": { "command": "no-such-program" },
        "notes": { "command": notes.join("notes") },
    }));
    let mcp = Mcp::start(path.clone()).unwrap();

    let servers: Vec<McpServer> = mcp
        .offers(Seat::Project)
        .iter()
        .filter_map(|offer| offer.for_agent(None, &path))
        .collect();

    assert_eq!(
        servers,
        [
            McpServer {
                name: "absolute".to_owned(),
                command: bin.join("npx"),
                args: Vec::new(),
                env: Vec::new(),
            },
            McpServer {
                name: "github".to_owned(),
                command: bin.join("npx"),
                args: vec!["-y".to_owned(), "server-github".to_owned()],
                env: vec![("TOKEN".to_owned(), "t".to_owned())],
            },
        ]
    );
}

/// The program an agent is handed for the server listed as `name`,
/// where `path` is searched.
fn handed_program(mcp: &Mcp, name: &str, path: &OsStr) -> Option<PathBuf> {
    let offers = mcp.offers(Seat::Project);
    let offer = offers.iter().find(|offer| offer.name.as_str() == name)?;
    Some(offer.for_agent(None, path)?.command)
}

#[test]
fn the_program_the_human_chose_runs_while_it_is_there_and_the_first_found_when_not() {
    let (first, second, elsewhere) = (TempDir::new(), TempDir::new(), TempDir::new());
    for folder in [&first, &second, &elsewhere] {
        crate::testing::program(&folder.join("npx"));
    }
    crate::testing::program(&elsewhere.join("uvx"));
    let path = std::env::join_paths([first.to_path_buf(), second.to_path_buf()]).unwrap();
    let _data = data(&json!({
        "first": { "command": "npx" },
        "second": { "command": "npx", "binary": second.join("npx") },
        "elsewhere": { "command": "npx", "binary": elsewhere.join("npx") },
        "gone": { "command": "npx", "binary": elsewhere.join("no-such-program") },
        "another": { "command": "npx", "binary": elsewhere.join("uvx") },
        "playwright": { "binary": second.join("npx") },
    }));
    let mcp = Mcp::start(path.clone()).unwrap();
    let handed = |name: &str| handed_program(&mcp, name, &path);

    assert_eq!(handed("first"), Some(first.join("npx")));
    assert_eq!(handed("second"), Some(second.join("npx")));
    assert_eq!(handed("elsewhere"), Some(elsewhere.join("npx")));
    assert_eq!(handed("gone"), Some(first.join("npx")));
    assert_eq!(
        handed("another"),
        Some(first.join("npx")),
        "of another name"
    );
    assert_eq!(handed("playwright"), Some(second.join("npx")));

    // What the settings screen lights is what the agent is handed.
    let around = around(&path);
    for (name, entry) in Listing::read().unwrap().entries() {
        let Ok(Kind::Stdio(stdio)) = entry.map(|entry| entry.kind) else {
            panic!("{name} is no program");
        };
        let lit = binary(&stdio, &around);
        assert_eq!(lit.running().map(|lit| lit.path.clone()), handed(&name));
    }
}

#[test]
fn a_remote_server_is_handed_as_the_bridge_to_its_relay() {
    let (_provider, _data, mcp) = started(Like::default());
    let offers = mcp.offers(Seat::Project);
    let Handed::Relayed { socket } = &offers[0].how else {
        panic!("fake is not relayed: {offers:?}");
    };

    let server = offers[0].for_agent(Some(Path::new("/bin/cox")), OsStr::new(""));

    assert_eq!(
        server,
        Some(McpServer {
            name: "fake".to_owned(),
            command: "/bin/cox".into(),
            args: vec!["--mcp".to_owned(), socket.display().to_string()],
            env: Vec::new(),
        })
    );
    assert_eq!(offers[0].for_agent(None, OsStr::new("")), None);
}

#[test]
fn the_rows_say_which_servers_the_agents_run_and_which_cannot_be_handed() {
    let bin = TempDir::new();
    crate::testing::program(&bin.join("npx"));
    fs::write(bin.join("notes"), "").unwrap();
    let _data = data(&json!({
        "github": { "command": "npx" },
        "missing": { "command": "no-such-program" },
        "bad name": { "command": "npx" },
        "broken": {},
        "notes": { "command": bin.join("notes") },
    }));

    let mcp = Mcp::start(bin.as_os_str().to_owned()).unwrap();

    let rows = mcp.rows().borrow().clone();
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["bad name", "broken", "github", "missing", "notes"]);
    assert!(matches!(rows[0].standing, Standing::Flawed(_)));
    assert!(matches!(rows[1].standing, Standing::Flawed(_)));
    assert_eq!(rows[2].standing, Standing::Runs);
    let Standing::Flawed(why) = &rows[3].standing else {
        panic!("a program that is not there runs: {rows:?}");
    };
    assert!(why.contains("no-such-program"), "{why}");
    let Standing::Flawed(why) = &rows[4].standing else {
        panic!("a file that cannot be run runs: {rows:?}");
    };
    assert!(why.contains("no program to run at"), "{why}");
}

#[test]
fn an_agent_started_before_the_human_connects_gets_the_tools_once_they_do() {
    let (provider, _data, mcp) = started(Like::default());
    let mut agent = Agent::of(&mcp);

    let hello = agent.hello();

    let instructions = hello["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("Ask the human to connect"), "{hello}");
    assert_eq!(hello["result"]["serverInfo"]["name"], "fake");
    assert_eq!(agent.tools(), [] as [&str; 0]);
    let refused = agent.echo("too early");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not connected"),
        "{refused}"
    );
    stood(&mcp, "the server asked for a token", |standing| {
        *standing == Standing::Unconnected { why: None }
    });

    let authorize = authorize(&mcp);
    let awaiting = standing(&mcp, "fake");
    assert_eq!(
        awaiting,
        Some(Standing::Awaiting {
            authorize: authorize.clone(),
            redirect: ELSEWHERE.to_owned(),
            listening: false,
        })
    );
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: provider.consent(&authorize),
    });

    agent.told_the_tools_changed();
    assert_eq!(agent.tools(), ["echo"]);
    assert_eq!(agent.echoed("hello"), "hello");
    assert_eq!(provider.sessions(), 1);
    let connected = stood(&mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
    assert_eq!(
        connected,
        Standing::Connected {
            expires: None,
            scopes: vec!["echo:read".to_owned(), "echo:write".to_owned()],
            failed: None,
        }
    );
    waits::until("the row counts the agent", || {
        mcp.rows().borrow()[0].sessions == 1
    });
}

/// A port of this Mac no one listened on as it was asked.
fn free_port() -> u16 {
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    free.local_addr().unwrap().port()
}

/// A hub whose data folder lists `fake`, of `provider`, sent back to a
/// port of this Mac, connecting it: the data folder, the hub, the port
/// and the address the browser is to open, once the hub listens there.
/// A port another program took meanwhile is given up for another, so
/// the race between choosing a port and listening on it fails no test.
fn listening(provider: &Provider) -> (TempDir, Mcp, u16, String) {
    for _ in 0..10 {
        let port = free_port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let data = data(&json!({ "fake": remote(provider, &redirect) }));
        let mcp = Mcp::start(OsString::new()).unwrap();
        let authorize = authorize(&mcp);
        if let Some(Standing::Awaiting {
            listening: true, ..
        }) = standing(&mcp, "fake")
        {
            return (data, mcp, port, authorize);
        }
    }
    panic!("no port of this Mac could be listened on");
}

/// What the browser is shown at `path` of the callback's listener on
/// `port`.
fn browse(port: u16, path: &str) -> String {
    let mut browser = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        browser,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut page = String::new();
    browser.read_to_string(&mut page).unwrap();
    page
}

/// The `state` an address the browser is to open was sent with.
fn state_of(authorize: &str) -> String {
    let authorize = url::Url::parse(authorize).unwrap();
    let state = authorize.query_pairs().find(|(key, _)| key == "state");
    state.unwrap().1.into_owned()
}

#[test]
fn the_callbacks_listener_finishes_the_authorization() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let (_data, mcp, port, authorize) = listening(&provider);

    let stale = browse(port, "/callback?code=c&state=of-no-flight");
    assert!(stale.contains("Nothing in Cox waits"), "{stale}");
    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Awaiting { .. })
    ));
    let redirected = url::Url::parse(&provider.consent(&authorize)).unwrap();
    let page = browse(port, &redirected[url::Position::BeforePath..]);

    assert!(page.contains("Cox heard from the provider"), "{page}");
    stood(&mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
    let mut agent = Agent::of(&mcp);
    let hello = agent.hello();
    assert_eq!(hello["result"]["serverInfo"]["name"], "fake");
    assert_eq!(
        hello["result"].get("instructions"),
        None,
        "the server's own answer"
    );
    assert_eq!(agent.echoed("through"), "through");
    waits::until("the listener is gone with the flight", || {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_err()
    });
}

#[test]
fn a_refusal_the_listener_hears_is_said_on_its_page() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let (_data, mcp, port, authorize) = listening(&provider);

    let state = state_of(&authorize);
    let page = browse(
        port,
        &format!("/callback?error=access_denied&state={state}"),
    );

    assert!(page.contains("The provider said no"), "{page}");
    assert!(!page.contains("Cox heard"), "{page}");
    stood(
        &mcp,
        "the refusal is told",
        |standing| matches!(standing, Standing::Unconnected { why: Some(why) } if why.contains("access_denied")),
    );
}

#[test]
fn a_redirect_whose_port_is_held_is_finished_by_pasting() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    // Where this Mac has no IPv6, the listener cannot have it either.
    let _held_too = std::net::TcpListener::bind(("::1", port)).ok();
    let redirect = format!("http://localhost:{port}/callback");
    let _data = data(&json!({ "fake": remote(&provider, &redirect) }));
    let mcp = Mcp::start(OsString::new()).unwrap();

    let authorize = authorize(&mcp);

    let Some(Standing::Awaiting { listening, .. }) = standing(&mcp, "fake") else {
        panic!("it does not await");
    };
    assert!(!listening, "the port is another's");
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: provider.consent(&authorize),
    });
    stood(&mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
}

#[test]
fn a_call_answered_as_a_stream_passes_event_by_event() {
    let (_provider, _data, mcp) = connected(Like {
        answers: Answers::AsStream,
        ..Like::default()
    });
    let mut agent = Agent::greeted(&mcp);

    assert_eq!(agent.echoed("streamed"), "streamed");

    assert_eq!(agent.aside.len(), 1, "{:?}", agent.aside);
    assert_eq!(agent.aside[0]["method"], "notifications/message");
}

#[test]
fn what_a_server_answers_a_notification_is_kept_from_the_agent() {
    let (_provider, _data, mcp) = connected(Like {
        answers_roots_changed: true,
        ..Like::default()
    });
    let mut agent = Agent::greeted(&mcp);

    agent.say(&json!({ "jsonrpc": "2.0", "method": "notifications/roots/list_changed" }));

    assert_eq!(agent.echoed("first"), "first");
    assert_eq!(agent.echoed("second"), "second");
    assert_eq!(
        agent.aside,
        [] as [Value; 0],
        "the agent heard an answer to nothing it asked"
    );
}

#[test]
fn a_second_answer_to_a_call_is_kept_from_the_agent() {
    let (_provider, _data, mcp) = connected(Like {
        answers: Answers::Twice,
        ..Like::default()
    });
    let mut agent = Agent::greeted(&mcp);

    assert_eq!(agent.echoed("first"), "first");
    assert_eq!(agent.tools(), ["echo"]);
    assert_eq!(agent.echoed("second"), "second");
    assert_eq!(agent.tools(), ["echo"]);

    assert_eq!(agent.aside, [] as [Value; 0], "a call was answered twice");
}

#[test]
fn a_server_disconnected_as_a_session_opens_is_sent_its_token_no_more() {
    let (provider, _data, mcp) = started(Like::default());
    let mut agent = Agent::greeted(&mcp);
    let asked = provider.sessions_asked();
    provider.slow_sessions(Duration::from_millis(500));
    connect(&mcp, &provider);
    waits::until("the session is asked for", || {
        provider.sessions_asked() > asked
    });

    mcp.ask(Ask::Disconnect {
        server: "fake".to_owned(),
    });
    stood(&mcp, "it is not connected", |standing| {
        *standing == Standing::Unconnected { why: None }
    });
    let refused = agent.echo("too late");

    assert_eq!(provider.sessions(), 1, "the session opened meanwhile");
    let said = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("is not connected"), "{refused}");
    assert_eq!(
        provider.told_open(),
        0,
        "it was sent a message with the token the human took back"
    );
}

#[test]
fn a_renewal_that_outlives_its_entry_brings_no_tokens_back() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    provider.expire_access();
    provider.slow_renewals(Duration::from_secs(1));
    agent.say(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "echo", "arguments": { "text": "renewed for" } },
    }));
    waits::until("the provider is asked to renew", || {
        provider.renewals_asked() == 1
    });

    list(&data, &json!({}));
    waits::until("the hub reads mcp.json again", || !grant(&data).exists());
    assert_eq!(provider.renewals(), 0, "the renewal is still under way");
    waits::until("the provider renewed", || provider.renewals() == 1);
    // The hub hears of it after the provider counted it.
    std::thread::sleep(Duration::from_millis(300));

    assert!(!grant(&data).exists(), "the tokens are back");
    list(&data, &json!({ "fake": remote(&provider, ELSEWHERE) }));
    stood(&mcp, "it is listed again, with no tokens", |standing| {
        *standing == Standing::Open
    });
}

#[test]
fn calls_at_once_with_an_ended_token_make_one_renewal() {
    let (provider, _data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);

    provider.expire_access();
    for id in 100..105 {
        agent.say(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": "echo", "arguments": { "text": id } },
        }));
    }
    let mut answered: Vec<(u64, Value)> = (0..5)
        .map(|_| {
            let answer = agent.hear();
            let said = answer["result"]["content"][0]["text"].clone();
            (answer["id"].as_u64().unwrap(), said)
        })
        .collect();
    answered.sort_by_key(|(id, _)| *id);

    let expected: Vec<(u64, Value)> = (100..105).map(|id| (id, json!(id))).collect();
    assert_eq!(answered, expected);
    assert_eq!(provider.renewals(), 1);
}

#[test]
fn a_renewal_the_agent_stops_waiting_for_keeps_the_rotated_token() {
    let like = Like {
        renews: Renews::Rotating,
        ..Like::default()
    };
    let (provider, data, mcp) = connected(like);
    let before = fs::read_to_string(grant(&data)).unwrap();
    let mut agent = Agent::greeted(&mcp);
    provider.expire_access();
    provider.slow_renewals(Duration::from_millis(500));

    agent.say(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "echo", "arguments": { "text": "hung up on" } },
    }));
    waits::until("the provider is asked to renew", || {
        provider.renewals_asked() == 1
    });
    drop(agent);

    waits::until("the renewed tokens are kept", || {
        fs::read_to_string(grant(&data)).unwrap() != before
    });
    provider.slow_renewals(Duration::ZERO);
    provider.expire_access();
    let mut agent = Agent::greeted(&mcp);
    // The refresh token before the first renewal would be refused now.
    assert_eq!(agent.echoed("renewed again"), "renewed again");
    assert_eq!(provider.renewals(), 2);
}

#[test]
fn calls_behind_a_renewal_that_failed_for_now_are_told_so_and_ask_no_more() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    provider.expire_access();
    provider.busy_renewals(true);
    provider.slow_renewals(Duration::from_millis(300));

    for id in 100..105 {
        agent.say(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": "echo", "arguments": { "text": id } },
        }));
    }
    let answered: Vec<Value> = (0..5).map(|_| agent.hear()).collect();

    for answer in &answered {
        let said = answer["error"]["message"].as_str().unwrap_or_default();
        assert!(
            said.contains("could not renew its token just now"),
            "{answer}"
        );
    }
    assert_eq!(provider.renewals_asked(), 1);
    assert!(grant(&data).exists());
    provider.busy_renewals(false);
    provider.slow_renewals(Duration::ZERO);
    assert_eq!(agent.echoed("later"), "later");
    assert_eq!(provider.renewals_asked(), 2, "a call after it asks again");
}

#[test]
fn a_rotated_refresh_token_is_kept_for_the_hub_that_starts_next() {
    let like = Like {
        renews: Renews::Rotating,
        ..Like::default()
    };
    let (provider, _data, mcp) = connected(like);
    let mut agent = Agent::greeted(&mcp);
    provider.expire_access();
    assert_eq!(agent.echoed("renewed"), "renewed");
    assert_eq!(provider.renewals(), 1);

    drop(mcp);
    let mcp = Mcp::start(OsString::new()).unwrap();

    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Connected { .. })
    ));
    provider.expire_access();
    let mut agent = Agent::greeted(&mcp);
    // The refresh token before the first renewal would be refused now.
    assert_eq!(agent.echoed("renewed again"), "renewed again");
    assert_eq!(provider.renewals(), 2);
}

#[test]
fn a_session_the_server_forgot_is_opened_again_unseen() {
    let (provider, _data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("before"), "before");

    provider.forget_sessions();

    assert_eq!(agent.echoed("after"), "after");
    assert_eq!(provider.sessions(), 2);
    assert_eq!(agent.aside, [] as [Value; 0], "the agent saw nothing of it");
}

#[test]
fn a_renewal_refused_for_good_has_the_human_connect_again() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);

    provider.revoke();
    let refused = agent.echo("revoked");

    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not connected"),
        "{refused}"
    );
    let forgotten = stood(&mcp, "it is not connected", |standing| {
        matches!(standing, Standing::Expired { .. })
    });
    let Standing::Expired { why } = forgotten else {
        panic!("it says nothing: {forgotten:?}");
    };
    assert!(why.contains("invalid_grant"), "{why}");
    assert!(!grant(&data).exists());
    agent.told_the_tools_changed();
    assert_eq!(agent.tools(), [] as [&str; 0]);

    connect(&mcp, &provider);
    agent.told_the_tools_changed();
    assert_eq!(agent.echoed("back"), "back");
}

#[test]
fn a_token_nothing_renews_has_the_human_connect_again_once_refused() {
    let like = Like {
        renews: Renews::Never,
        ..Like::default()
    };
    let (provider, data, mcp) = connected(like);
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("lasting"), "lasting");

    provider.expire_access();
    let refused = agent.echo("ended");

    assert!(refused["error"].is_object(), "{refused}");
    stood(&mcp, "it is not connected", |standing| {
        matches!(standing, Standing::Expired { .. })
    });
    assert!(!grant(&data).exists());
}

#[test]
fn tokens_and_mcp_json_are_kept_for_the_human_alone() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let data = data(&json!({ "fake": remote(&provider, ELSEWHERE) }));
    let listed = data.join("mcp.json");
    fs::set_permissions(&listed, fs::Permissions::from_mode(0o644)).unwrap();

    let mcp = Mcp::start(OsString::new()).unwrap();
    connect(&mcp, &provider);

    assert_eq!(mode(&listed), 0o600);
    assert_eq!(mode(&grant(&data)), 0o600);
    let kept = fs::read_to_string(grant(&data)).unwrap();
    assert!(kept.contains("\"access\": \"access-"), "{kept}");
    let told = format!("{:?}", mcp.rows().borrow());
    assert!(
        !told.contains("access-") && !told.contains("secret"),
        "{told}"
    );
}

#[test]
fn disconnecting_forgets_the_tokens() {
    let (_provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);

    mcp.ask(Ask::Disconnect {
        server: "fake".to_owned(),
    });

    agent.told_the_tools_changed();
    stood(&mcp, "it is not connected", |standing| {
        *standing == Standing::Unconnected { why: None }
    });
    assert!(!grant(&data).exists());
}

#[test]
fn a_consent_refused_says_why_and_one_given_up_says_nothing() {
    let (provider, _data, mcp) = started(Like::default());

    let redirected = provider.deny(&authorize(&mcp));
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected,
    });
    let refused = stood(&mcp, "the refusal is told", |standing| {
        matches!(standing, Standing::Unconnected { .. })
    });
    let Standing::Unconnected { why: Some(why) } = refused else {
        panic!("it says nothing: {refused:?}");
    };
    assert!(why.contains("access_denied"), "{why}");

    let stale = provider.consent(&authorize(&mcp));
    mcp.ask(Ask::Cancel {
        server: "fake".to_owned(),
    });
    let given_up = stood(&mcp, "the flight is given up", |standing| {
        matches!(standing, Standing::Unconnected { .. })
    });
    assert_eq!(given_up, Standing::Unconnected { why: None });

    // The address of the flight given up is for no flight now.
    let authorize = authorize(&mcp);
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: stale,
    });
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: provider.consent(&authorize),
    });
    stood(&mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
}

#[test]
fn connecting_again_serves_the_tokens_kept_until_new_ones_come() {
    let (provider, data, mcp) = connected(Like::default());
    let before = fs::read_to_string(grant(&data)).unwrap();
    let mut agent = Agent::greeted(&mcp);

    authorize(&mcp);
    assert_eq!(
        agent.echoed("while the human consents"),
        "while the human consents"
    );
    mcp.ask(Ask::Cancel {
        server: "fake".to_owned(),
    });
    let cancelled = stood(&mcp, "it is connected as before", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
    assert!(matches!(
        cancelled,
        Standing::Connected { failed: None, .. }
    ));

    let refused = provider.deny(&authorize(&mcp));
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: refused,
    });
    let failed = stood(&mcp, "the refusal is told beside the tokens", |standing| {
        matches!(
            standing,
            Standing::Connected {
                failed: Some(_),
                ..
            }
        )
    });
    let Standing::Connected {
        failed: Some(why), ..
    } = failed
    else {
        unreachable!("it failed");
    };
    assert!(why.contains("access_denied"), "{why}");
    assert_eq!(fs::read_to_string(grant(&data)).unwrap(), before);
    assert_eq!(agent.echoed("still"), "still");

    connect(&mcp, &provider);
    assert_ne!(fs::read_to_string(grant(&data)).unwrap(), before);
    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Connected { failed: None, .. })
    ));
    assert_eq!(agent.echoed("anew"), "anew");
}

#[test]
fn an_entry_that_did_not_change_keeps_its_connections() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("before"), "before");

    list(
        &data,
        &json!({
            "fake": remote(&provider, ELSEWHERE),
            "notes": { "command": "notes" },
        }),
    );
    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project) == ["fake", "notes"]
    });

    assert_eq!(agent.echoed("after"), "after");
    assert_eq!(provider.sessions(), 1);
    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Connected { .. })
    ));
}

#[test]
fn an_entry_whose_scopes_changed_keeps_its_connections() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("before"), "before");
    let mut fake = remote(&provider, ELSEWHERE);
    fake["oauth"]["scopes"] = json!(["echo:read"]);

    list(
        &data,
        &json!({ "fake": fake, "notes": { "command": "notes" } }),
    );
    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project) == ["fake", "notes"]
    });

    assert_eq!(agent.echoed("after"), "after");
    assert_eq!(provider.sessions(), 1);
    let authorize = url::Url::parse(&authorize(&mcp)).unwrap();
    let scope = authorize.query_pairs().find(|(key, _)| key == "scope");
    assert_eq!(scope.unwrap().1, "echo:read");
}

#[test]
fn an_entry_whose_allowed_tools_changed_keeps_its_connections() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("before"), "before");
    let allows = mcp.allows(Seat::Project);
    assert!(!allowed(&allows, "fake", "echo"));
    let mut fake = remote(&provider, ELSEWHERE);
    fake["allow"] = json!(["echo"]);

    list(&data, &json!({ "fake": fake }));
    waits::until("the hub reads mcp.json again", || {
        allowed(&allows, "fake", "echo")
    });

    assert_eq!(agent.echoed("after"), "after");
    assert_eq!(provider.sessions(), 1);
    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Connected { .. })
    ));
}

#[test]
fn connecting_right_after_mcp_json_changed_goes_by_what_it_says_now() {
    let (_provider, data, mcp) = started(Like::default());
    let other = Provider::start(Like::default(), "id", "secret");

    list(&data, &json!({ "fake": remote(&other, ELSEWHERE) }));
    let authorize = authorize(&mcp);

    assert!(
        authorize.starts_with(other.url.join("/authorize").unwrap().as_str()),
        "{authorize}"
    );
}

#[test]
fn tokens_are_not_sent_to_another_address_and_serve_again_once_it_is_back() {
    let (provider, data, mcp) = connected(Like::default());
    let other = Provider::start(Like::default(), "id", "secret");

    list(&data, &json!({ "fake": remote(&other, ELSEWHERE) }));

    stood(&mcp, "the hub reads mcp.json again", |standing| {
        *standing == Standing::Open
    });
    let mut agent = Agent::of(&mcp);
    let hello = agent.hello();
    assert!(hello["result"]["instructions"].is_string(), "{hello}");
    stood(&mcp, "it is not connected", |standing| {
        *standing == Standing::Unconnected { why: None }
    });
    assert!(
        grant(&data).exists(),
        "kept for the address it was given for"
    );

    list(&data, &json!({ "fake": remote(&provider, ELSEWHERE) }));

    stood(&mcp, "its tokens serve again", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("back"), "back");
}

#[test]
fn a_server_removed_from_mcp_json_hangs_up_and_its_tokens_go() {
    let (_provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);

    list(&data, &json!({}));

    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project).is_empty()
    });
    let mut rest = String::new();
    assert_eq!(agent.heard.read_line(&mut rest).unwrap(), 0, "{rest}");
    assert!(!grant(&data).exists());
}

#[test]
fn a_server_turned_off_is_handed_to_no_agent_and_keeps_its_tokens() {
    let (provider, data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("on"), "on");
    let kept = fs::read_to_string(grant(&data)).unwrap();
    let mut fake = remote(&provider, ELSEWHERE);
    fake["off"] = json!(true);
    fake["allow"] = json!(["echo"]);

    list(&data, &json!({ "fake": fake }));

    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project).is_empty()
    });
    let mut rest = String::new();
    assert_eq!(agent.heard.read_line(&mut rest).unwrap(), 0, "{rest}");
    assert!(!allowed(&mcp.allows(Seat::Project), "fake", "echo"));
    assert_eq!(fs::read_to_string(grant(&data)).unwrap(), kept);
    assert!(matches!(
        standing(&mcp, "fake"),
        Some(Standing::Connected { .. })
    ));

    list(&data, &json!({ "fake": remote(&provider, ELSEWHERE) }));

    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project) == ["fake"]
    });
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("on again"), "on again");
    assert_eq!(fs::read_to_string(grant(&data)).unwrap(), kept);
}

#[test]
fn a_server_turned_off_is_connected_and_disconnected_all_the_same() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let mut fake = remote(&provider, ELSEWHERE);
    fake["off"] = json!(true);
    let data = data(&json!({ "fake": fake }));
    let mcp = Mcp::start(OsString::new()).unwrap();

    connect(&mcp, &provider);

    assert!(grant(&data).exists());
    assert!(handed(&mcp, Seat::Project).is_empty(), "it stays off");
    mcp.ask(Ask::Disconnect {
        server: "fake".to_owned(),
    });
    stood(&mcp, "it is not connected", |standing| {
        *standing == Standing::Unconnected { why: None }
    });
    assert!(!grant(&data).exists());
}

#[test]
fn a_server_cox_knows_is_handed_as_the_catalog_says_from_an_entry_that_says_nothing() {
    let bin = TempDir::new();
    crate::testing::program(&bin.join("npx"));
    let _data = data(&json!({
        "notion": {},
        "playwright": { "chats": ["project"] },
        "linear": { "off": true },
    }));
    let mcp = Mcp::start(bin.as_os_str().to_owned()).unwrap();

    let offers = mcp.offers(Seat::Project);

    let names: Vec<&str> = offers.iter().map(|offer| offer.name.as_str()).collect();
    assert_eq!(names, ["notion", "playwright"]);
    assert!(matches!(offers[0].how, Handed::Relayed { .. }));
    assert_eq!(
        offers[1].for_agent(None, bin.as_os_str()),
        Some(McpServer {
            name: "playwright".to_owned(),
            command: bin.join("npx"),
            args: vec!["-y".to_owned(), "@playwright/mcp@latest".to_owned()],
            env: Vec::new(),
        })
    );
    assert_eq!(handed(&mcp, Seat::Home), ["notion"]);
    assert_eq!(standing(&mcp, "linear"), Some(Standing::Open));
}

#[test]
fn a_server_that_asks_for_no_token_passes_at_once() {
    let provider = Provider::start(
        Like {
            open: true,
            ..Like::default()
        },
        "id",
        "secret",
    );
    let _data = data(&json!({ "fake": { "url": provider.url } }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let mut agent = Agent::of(&mcp);

    let hello = agent.hello();

    assert_eq!(hello["result"].get("instructions"), None, "{hello}");
    assert_eq!(agent.echoed("open"), "open");
    stood(&mcp, "it stays open", |standing| {
        *standing == Standing::Open
    });
}

#[test]
fn a_session_that_could_not_be_opened_is_tried_again() {
    let provider = Provider::start(
        Like {
            open: true,
            ..Like::default()
        },
        "id",
        "secret",
    );
    provider.refuse_sessions(1);
    let _data = data(&json!({ "fake": { "url": provider.url } }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let mut agent = Agent::of(&mcp);

    let hello = agent.hello();

    let instructions = hello["result"]["instructions"].as_str().unwrap();
    assert!(
        instructions.contains("cannot be reached just now"),
        "{hello}"
    );
    agent.told_the_tools_changed();
    assert_eq!(agent.tools(), ["echo"]);
    assert_eq!(provider.sessions(), 1);
}

#[test]
fn why_no_session_was_opened_is_told_the_agent_and_the_row_until_one_is() {
    let provider = Provider::start(
        Like {
            open: true,
            ..Like::default()
        },
        "id",
        "secret",
    );
    provider.bar_sessions(Some("App is not enabled for MCP server access."));
    let _data = data(&json!({ "fake": { "url": provider.url } }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let mut agent = Agent::of(&mcp);
    let unopened = || mcp.rows().borrow()[0].unopened.clone();

    let hello = agent.hello();
    let refused = agent.echo("too early");

    let why = "the server answered 400: App is not enabled for MCP server access.";
    let told = format!("fake cannot be reached just now: {why}");
    assert_eq!(hello["result"]["instructions"], told);
    assert_eq!(refused["error"]["message"], told);
    waits::until("the row says why", || unopened().as_deref() == Some(why));
    assert_eq!(standing(&mcp, "fake"), Some(Standing::Open));

    provider.bar_sessions(None);

    assert_eq!(agent.tools(), ["echo"]);
    agent.told_the_tools_changed();
    assert_eq!(agent.echoed("open"), "open");
    waits::until("the row says it no more", || unopened().is_none());
}

#[test]
fn a_request_the_server_answers_nothing_is_answered_an_error() {
    let provider = Provider::start(
        Like {
            open: true,
            ..Like::default()
        },
        "id",
        "secret",
    );
    let _data = data(&json!({ "fake": { "url": provider.url } }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let mut agent = Agent::greeted(&mcp);

    let answered = agent.ask("taken", &json!({}));

    let said = answered["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("answered nothing"), "{answered}");
}

#[test]
fn a_batch_that_cannot_pass_is_answered_request_by_request() {
    let provider = Provider::start(
        Like {
            open: true,
            ..Like::default()
        },
        "id",
        "secret",
    );
    let _data = data(&json!({ "fake": { "url": provider.url } }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    let mut agent = Agent::greeted(&mcp);
    assert_eq!(agent.echoed("before"), "before");

    drop(provider);
    agent.say(&json!([
        { "jsonrpc": "2.0", "id": 7, "method": "tools/list" },
        { "jsonrpc": "2.0", "method": "notifications/cancelled", "params": {} },
        { "jsonrpc": "2.0", "id": 8, "method": "ping" },
    ]));
    let answered = agent.hear();

    let answers = answered.as_array().expect("a batch is answered a batch");
    let ids: Vec<&Value> = answers.iter().map(|answer| &answer["id"]).collect();
    assert_eq!(ids, [&json!(7), &json!(8)]);
    assert!(
        answers.iter().all(|answer| answer["error"].is_object()),
        "{answered}"
    );
}

#[test]
fn what_a_server_leaves_of_a_batch_is_answered_an_error() {
    let (_provider, _data, mcp) = connected(Like::default());
    let mut agent = Agent::greeted(&mcp);

    agent.say(&json!([
        { "jsonrpc": "2.0", "id": 7, "method": "ping" },
        { "jsonrpc": "2.0", "id": 8, "method": "ping" },
    ]));
    let (answered, left) = (agent.hear(), agent.hear());

    assert_eq!(answered["id"], 7);
    assert!(answered["result"].is_object(), "{answered}");
    assert_eq!(left[0]["id"], 8, "{left}");
    assert!(left[0]["error"].is_object(), "{left}");
}

/// A provider that registers clients as `registers` says, a data folder
/// that lists it as `fake` with no client, where the human pastes, and
/// the hub started on it.
fn registering(registers: Registers, like: Like) -> (Provider, TempDir, Mcp) {
    let provider = Provider::start(Like { registers, ..like }, "id", "secret");
    let entry = json!({ "url": provider.url, "oauth": { "redirect": ELSEWHERE } });
    let data = data(&json!({ "fake": entry }));
    let mcp = Mcp::start(OsString::new()).unwrap();
    (provider, data, mcp)
}

/// Where the client Cox registered itself as with `fake` is kept in
/// `data`.
fn client(data: &Path) -> PathBuf {
    data.join("state/mcp/fake.client.json")
}

/// Asks to connect `fake`, and answers what it stands as once it stands
/// `NeedsClient`.
fn needs_client(mcp: &Mcp) -> Option<String> {
    mcp.ask(Ask::Connect {
        server: "fake".to_owned(),
    });
    let needs = stood(mcp, "it says what it needs", |standing| {
        matches!(standing, Standing::NeedsClient { .. })
    });
    let Standing::NeedsClient { refused } = needs else {
        unreachable!("it needs a client");
    };
    refused
}

#[test]
fn a_server_with_no_client_is_connected_as_one_cox_registers_itself_as() {
    for registers in [Registers::Public, Registers::WithSecret] {
        let (provider, data, mcp) = registering(registers, Like::default());

        connect(&mcp, &provider);

        assert_eq!(provider.registrations(), 1, "{registers:?}");
        assert_eq!(mode(&client(&data)), 0o600);
        assert_eq!(Agent::greeted(&mcp).echoed("hello"), "hello");
        let listed = fs::read_to_string(data.join("mcp.json")).unwrap();
        assert!(!listed.contains("registered-1"), "{listed}");
    }
}

#[test]
fn a_registered_client_is_the_one_asked_as_from_then_on() {
    let (provider, data, mcp) = registering(Registers::WithSecret, Like::default());
    connect(&mcp, &provider);
    let kept = fs::read(client(&data)).unwrap();

    // A renewal proves itself as the client that was registered.
    let mut agent = Agent::greeted(&mcp);
    provider.expire_access();
    assert_eq!(agent.echoed("renewed"), "renewed");
    assert_eq!(provider.renewals(), 1);

    // Disconnecting forgets the tokens and keeps the client, which the
    // next connect asks as, from a coxd started anew too.
    mcp.ask(Ask::Disconnect {
        server: "fake".to_owned(),
    });
    waits::until("the tokens are forgotten", || !grant(&data).exists());
    assert_eq!(fs::read(client(&data)).unwrap(), kept);
    drop((agent, mcp));
    let mcp = Mcp::start(OsString::new()).unwrap();
    connect(&mcp, &provider);
    assert_eq!(provider.registrations(), 1);
    assert_eq!(fs::read(client(&data)).unwrap(), kept);

    // Its tokens are read back as that client's.
    drop(mcp);
    let mcp = Mcp::start(OsString::new()).unwrap();
    assert!(
        matches!(standing(&mcp, "fake"), Some(Standing::Connected { .. })),
        "{:?}",
        standing(&mcp, "fake")
    );
}

#[test]
fn a_client_is_registered_anew_once_its_redirect_changes_or_the_provider_forgot_it() {
    let (provider, data, mcp) = registering(Registers::Public, Like::default());
    connect(&mcp, &provider);

    // Sent back elsewhere, the client that was registered is not the
    // one a provider lets through.
    let moved =
        json!({ "url": provider.url, "oauth": { "redirect": "https://example.com/other" } });
    list(&data, &json!({ "fake": moved }));
    connect(&mcp, &provider);
    assert_eq!(provider.registrations(), 2);

    // A provider that lost its clients refuses the renewal: the client
    // is forgotten with its tokens, and the next connect registers.
    let mut agent = Agent::greeted(&mcp);
    provider.forget_clients();
    provider.expire_access();
    let refused = agent.echo("forgotten");
    assert!(refused["error"].is_object(), "{refused}");
    stood(&mcp, "it is to be connected again", |standing| {
        matches!(standing, Standing::Expired { .. })
    });
    assert!(!client(&data).exists());
    connect(&mcp, &provider);
    assert_eq!(provider.registrations(), 3);
}

#[test]
fn a_server_that_registers_no_client_says_it_needs_a_client_id() {
    let (provider, data, mcp) = registering(Registers::Nowhere, Like::default());
    assert_eq!(needs_client(&mcp), None);
    assert_eq!(provider.registrations(), 0);
    assert!(!client(&data).exists());
    drop(mcp);

    let (provider, data, mcp) = registering(Registers::Refusing, Like::default());
    let refused = needs_client(&mcp).expect("it says what the provider said");
    assert!(refused.contains("Only clients we know"), "{refused}");
    assert_eq!(provider.registrations(), 0);
    assert!(!client(&data).exists());
}

#[test]
fn a_provider_busy_for_now_is_not_said_to_need_a_client_id() {
    let (provider, data, mcp) = registering(Registers::Busy, Like::default());

    mcp.ask(Ask::Connect {
        server: "fake".to_owned(),
    });

    let failed = stood(&mcp, "it says the try failed", |standing| {
        matches!(standing, Standing::Unconnected { why: Some(_) })
    });
    let Standing::Unconnected { why: Some(why) } = failed else {
        unreachable!("it says why");
    };
    assert!(why.contains("slow_down"), "{why}");
    assert_eq!(provider.registrations(), 0);
    assert!(!client(&data).exists());
}

#[test]
fn a_secret_given_with_no_word_of_how_it_is_sent_proves_the_client() {
    let (provider, _data, mcp) = registering(Registers::SecretUnsaid, Like::default());

    connect(&mcp, &provider);

    assert_eq!(Agent::greeted(&mcp).echoed("hello"), "hello");
}

#[test]
fn the_client_kept_is_asked_as_where_the_provider_registers_no_more() {
    let (provider, data, mcp) = registering(Registers::Public, Like::default());
    connect(&mcp, &provider);
    let kept = fs::read(client(&data)).unwrap();
    let before = fs::read(grant(&data)).unwrap();
    provider.register_as(Registers::Nowhere);

    let authorize = authorize(&mcp);

    assert!(authorize.contains("client_id=registered-1"), "{authorize}");
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected: provider.consent(&authorize),
    });
    waits::until("new tokens are kept", || {
        fs::read(grant(&data)).is_ok_and(|tokens| tokens != before)
    });
    assert_eq!(provider.registrations(), 1);
    assert_eq!(fs::read(client(&data)).unwrap(), kept);
}

/// Waits until `fake` stands connected, saying that its last try gave
/// no tokens for a reason that holds `word`, and answers the reason.
fn connected_still(mcp: &Mcp, word: &str) -> String {
    let failed = |standing: &Standing| match standing {
        Standing::Connected { failed, .. } => failed.clone().filter(|why| why.contains(word)),
        _ => None,
    };
    stood(mcp, "it says why the try failed", |standing| {
        failed(standing).is_some()
    });
    failed(&standing(mcp, "fake").unwrap()).unwrap()
}

#[test]
fn a_try_that_registers_no_client_leaves_a_connected_server_connected() {
    let (provider, data, mcp) = registering(Registers::Public, Like::default());
    connect(&mcp, &provider);
    let mut agent = Agent::greeted(&mcp);
    // Sent back elsewhere, the client kept is not asked as, and the
    // provider is asked for another.
    let moved =
        json!({ "url": provider.url, "oauth": { "redirect": "https://example.com/other" } });
    list(&data, &json!({ "fake": moved }));
    let connect = || {
        mcp.ask(Ask::Connect {
            server: "fake".to_owned(),
        });
    };

    provider.register_as(Registers::Refusing);
    connect();
    connected_still(&mcp, "Only clients we know");

    provider.register_as(Registers::Busy);
    connect();
    connected_still(&mcp, "slow_down");

    provider.register_as(Registers::Nowhere);
    connect();
    connected_still(&mcp, "client ID");

    assert!(grant(&data).exists());
    assert_eq!(agent.echoed("served still"), "served still");
    assert_eq!(provider.registrations(), 1);
}

#[test]
fn a_registration_that_comes_late_leaves_the_client_a_newer_try_took() {
    let (provider, data, mcp) = registering(Registers::Public, Like::default());
    provider.register_next_in(Duration::from_millis(300));
    mcp.ask(Ask::Connect {
        server: "fake".to_owned(),
    });
    waits::until("the first try asks to be registered", || {
        provider.registrations_asked() == 1
    });

    // The human asks again, and that try is registered first.
    let authorize = authorize(&mcp);
    assert!(authorize.contains("client_id=registered-1"), "{authorize}");
    waits::until("the first try is registered too", || {
        provider.registrations() == 2
    });
    let redirected = provider.consent(&authorize);
    mcp.ask(Ask::Finish {
        server: "fake".to_owned(),
        redirected,
    });

    stood(&mcp, "it is connected", |standing| {
        matches!(standing, Standing::Connected { .. })
    });
    let id = |file: PathBuf, key: &str| {
        let kept: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        kept.pointer(key).cloned()
    };
    assert_eq!(id(client(&data), "/id"), Some(json!("registered-1")));
    assert_eq!(
        id(grant(&data), "/given_for/client_id"),
        Some(json!("registered-1"))
    );
    assert_eq!(Agent::greeted(&mcp).echoed("hello"), "hello");
}

#[test]
fn a_client_the_human_wrote_is_never_registered_over() {
    let provider = Provider::start(
        Like {
            registers: Registers::Public,
            ..Like::default()
        },
        "id",
        "secret",
    );
    let data = data(&json!({ "fake": remote(&provider, ELSEWHERE) }));
    let mcp = Mcp::start(OsString::new()).unwrap();

    connect(&mcp, &provider);

    assert_eq!(provider.registrations(), 0);
    assert!(!client(&data).exists());
    let kept: Value = serde_json::from_slice(&fs::read(grant(&data)).unwrap()).unwrap();
    assert_eq!(kept["given_for"]["client_id"], "id");
}

#[test]
fn tokens_kept_before_cox_registered_itself_anywhere_are_read_as_they_were() {
    let provider = Provider::start(Like::default(), "id", "secret");
    let data = data(&json!({ "fake": remote(&provider, ELSEWHERE) }));
    let kept = json!({
        "given_for": { "url": provider.url, "client_id": "id" },
        "access": "access-of-before",
        "refresh": "refresh-of-before",
        "expires": 4_102_444_800_u64,
        "scopes": ["echo:read"],
        "token": format!("{}token", provider.url.join("/").unwrap()),
        "proof": "post",
        "resource": provider.url,
    });
    fs::create_dir_all(data.join("state/mcp")).unwrap();
    fs::write(grant(&data), kept.to_string()).unwrap();

    let mcp = Mcp::start(OsString::new()).unwrap();

    assert_eq!(
        standing(&mcp, "fake"),
        Some(Standing::Connected {
            expires: Some(4_102_444_800),
            scopes: vec!["echo:read".to_owned()],
            failed: None,
        })
    );
    let after: Value = serde_json::from_slice(&fs::read(grant(&data)).unwrap()).unwrap();
    assert_eq!(after, kept);
}

#[test]
fn a_server_listed_no_more_leaves_neither_its_tokens_nor_its_client() {
    let (provider, data, mcp) = registering(Registers::Public, Like::default());
    connect(&mcp, &provider);
    assert!(grant(&data).exists() && client(&data).exists());

    list(&data, &json!({}));

    waits::until("both are swept", || {
        !grant(&data).exists() && !client(&data).exists()
    });
}

#[test]
fn an_address_pasted_is_checked_before_it_is_asked_with() {
    assert_eq!(
        reads_as_redirected("https://example.com/back?code=c&state=s"),
        Ok(())
    );
    assert!(reads_as_redirected("https://example.com/back").is_err());
    assert!(reads_as_redirected("not an address").is_err());
}
