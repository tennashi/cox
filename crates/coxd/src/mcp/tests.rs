//! The servers of `mcp.json` as the launcher is handed them, from a data
//! folder of each test's own.

use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::testing::{TempDir, waits};

/// A data folder of the test's own, which this thread keeps to, whose
/// `mcp.json` lists `servers`.
fn data(servers: &Value) -> TempDir {
    let data = TempDir::new();
    crate::storage::keep_on_this_thread(Some(data.to_path_buf()));
    list(&data, servers);
    data
}

/// Lists `servers` in the `mcp.json` of `data`.
fn list(data: &Path, servers: &Value) {
    let listed = json!({ "mcpServers": servers });
    crate::storage::write_whole(&data.join("mcp.json"), listed.to_string()).unwrap();
}

/// The names of the servers a chat at `seat` is handed.
fn handed(mcp: &Mcp, seat: Seat) -> Vec<String> {
    let offers = mcp.offers(seat);
    offers
        .iter()
        .map(|offer| offer.name.as_str().to_owned())
        .collect()
}

#[test]
fn a_chat_is_handed_the_programs_listed_for_where_it_sits() {
    let _data = data(&json!({
        "files": { "command": "files-mcp" },
        "github": { "command": "npx", "chats": ["standing", "home"] },
        "broken": { "args": ["-y"] },
    }));

    let mcp = Mcp::start().unwrap();

    assert_eq!(handed(&mcp, Seat::Standing), ["files", "github"]);
    assert_eq!(handed(&mcp, Seat::Home), ["files", "github"]);
    assert_eq!(handed(&mcp, Seat::Project), ["files"]);
}

#[test]
fn no_mcp_json_hands_nothing() {
    let data = TempDir::new();
    crate::storage::keep_on_this_thread(Some(data.to_path_buf()));

    let mcp = Mcp::start().unwrap();

    assert_eq!(handed(&mcp, Seat::Project), [] as [&str; 0]);
}

#[test]
fn a_chat_started_after_mcp_json_changed_is_handed_what_it_lists_now() {
    let data = data(&json!({ "files": { "command": "files-mcp" } }));
    let mcp = Mcp::start().unwrap();

    list(
        &data,
        &json!({ "github": { "command": "npx" }, "notes": { "command": "notes" } }),
    );

    waits::until("the hub reads mcp.json again", || {
        handed(&mcp, Seat::Project) == ["github", "notes"]
    });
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
    let mcp = Mcp::start().unwrap();

    let servers: Vec<McpServer> = mcp
        .offers(Seat::Project)
        .iter()
        .filter_map(|offer| offer.for_agent(&path))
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
