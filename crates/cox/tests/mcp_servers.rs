//! A human turning on, changing and connecting MCP servers on the
//! settings screen: those `mcp.json` lists, as it was written before Cox
//! knew any server, and those Cox knows, with coxd's hub for real and the
//! provider faked in-process where a server is connected.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use cox::settings::view::SettingsView;
use cox::workspace::Workspace;
use coxd::host::paths::shortened;
use coxd::programs::mcp::Mcp;
use coxd::testing::mcp::{Like, Provider, Registers};
use fake_daemon::{FakeStages, Fakes, Kept, settle_until, settled};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

/// A redirect coxd does not listen on, so the human pastes.
const ELSEWHERE: &str = "https://example.com/back";

fn file() -> PathBuf {
    scratch::data().join("mcp.json")
}

/// Has `mcp.json` list `servers`, as the human writes it by hand.
fn list(servers: &Value) {
    std::fs::write(file(), json!({ "mcpServers": servers }).to_string()).unwrap();
}

/// The servers `mcp.json` lists.
fn listed() -> Value {
    let mut whole: Value = serde_json::from_slice(&std::fs::read(file()).unwrap()).unwrap();
    whole["mcpServers"].take()
}

/// The `mcp.json` of someone who wrote it before Cox knew any server:
/// Slack with a client of their own, a program, and an entry Cox cannot
/// read.
fn of_today() -> Value {
    json!({
        "slack": {
            "url": "https://mcp.slack.com/mcp",
            "oauth": { "client_id": "123.456", "client_secret": "hunter2-of-today" },
            "chats": ["standing", "home"],
            "allow": ["slack_read_*", "slack_search_*"],
        },
        "files": {
            "command": "npx",
            "args": ["-y", "files-mcp"],
            "env": { "FILES_TOKEN": "t0ken-of-today" },
        },
        "broken": { "note": "neither kind" },
    })
}

/// Has programs looked for, from now on, on a machine of the test's
/// own: its home, with nothing on its `PATH` but the folder `bin` there.
fn machine() -> PathBuf {
    let own = scratch::made("mcp-machine");
    let home = own.join("home");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    coxd::programs::tools::look_on_this_thread(Some(coxd::programs::tools::Around {
        path: Some(home.join("bin").into_os_string()),
        home: Some(home.clone()),
        root: own.join("root"),
        variables: HashMap::new(),
    }));
    home
}

/// Opens the window, then the MCP servers of the settings: over a
/// daemon whose hub reads the `mcp.json` of the test's data folder when
/// `hub`, or over one that tells nothing of the servers.
fn open_settings(
    cx: &mut TestAppContext,
    hub: bool,
) -> (
    Entity<Workspace>,
    Entity<SettingsView>,
    &mut VisualTestContext,
) {
    scratch::data();
    let fakes = Fakes {
        mcp: hub.then(|| Mcp::start(OsString::new()).unwrap()),
        ..Fakes::default()
    };
    let home = scratch::folder("mcp-home");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, fakes, FakeStages::default());
    settled(cx, &workspace);
    click(cx, &workspace, "open-settings");
    click(cx, &workspace, "settings-nav-mcp");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    (workspace, settings, cx)
}

/// What the pane says of itself, as `cox --inspect state` tells it.
fn said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = settings.read_with(cx, SettingsView::described);
    let ours = |line: &String| line.starts_with("MCP server");
    said.into_iter().filter(ours).collect()
}

/// The line the pane says of the server it calls `title`.
fn server(cx: &mut VisualTestContext, settings: &Entity<SettingsView>, title: &str) -> String {
    let starts = format!("MCP server {title:?} ");
    let line = said(cx, settings)
        .into_iter()
        .find(|line| line.starts_with(&starts));
    line.unwrap_or_else(|| panic!("{title} is listed"))
}

/// The line the pane says of the authorization of the server shown.
fn auth(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> String {
    let line = said(cx, settings)
        .into_iter()
        .find(|line| line.starts_with("MCP server auth: "));
    line.expect("the server shown is remote")
}

/// Waits until the pane says `what` of the authorization of the server
/// shown.
async fn stands(cx: &mut VisualTestContext, settings: &Entity<SettingsView>, what: &str) {
    settle_until(cx, |cx| auth(cx, settings).contains(what)).await;
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, selector: &'static str) {
    settled(cx, workspace);
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(at.center(), Modifiers::none());
    settled(cx, workspace);
}

/// Clicks the input `selector` names, and types `text` in place of what
/// it holds.
fn typed(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    selector: &'static str,
    text: &str,
) {
    click(cx, workspace, selector);
    cx.simulate_keystrokes("secondary-a");
    if text.is_empty() {
        cx.simulate_keystrokes("backspace");
    } else {
        cx.simulate_input(text);
    }
    settled(cx, workspace);
}

/// Types `text` in the input `selector` names, and presses Enter.
fn fill(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    selector: &'static str,
    text: &str,
) {
    typed(cx, workspace, selector, text);
    cx.simulate_keystrokes("enter");
    settled(cx, workspace);
}

/// Shows the server listed as `name` alone in the list, and its detail.
fn show(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, name: &str) {
    typed(cx, workspace, "mcp-filter", name);
    let item: &'static str = format!("mcp-item-{name}").leak();
    click(cx, workspace, item);
}

#[gpui::test]
fn a_file_of_today_is_listed_as_it_is_and_looking_at_it_writes_nothing(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    list(&of_today());
    let before = std::fs::read(file()).unwrap();
    let (workspace, settings, cx) = open_settings(cx, false);

    let slack = server(cx, &settings, "Slack");
    assert!(slack.contains("ENABLED: Not connected"), "{slack}");
    let files = server(cx, &settings, "files");
    assert!(files.contains("ENABLED: Not installed [custom]"), "{files}");
    let broken = server(cx, &settings, "broken");
    assert!(broken.contains("ENABLED: Not read"), "{broken}");
    // What Cox knows and the file does not list is there to turn on.
    let notion = server(cx, &settings, "Notion");
    assert!(notion.contains("AVAILABLE: Not connected"), "{notion}");
    assert!(drawn(cx, "settings-nav-mcp-dot"), "broken needs the human");

    for name in ["slack", "files", "broken"] {
        show(cx, &workspace, name);
        click(cx, &workspace, "mcp-override");
        click(cx, &workspace, "mcp-override");
    }
    show(cx, &workspace, "slack");
    click(cx, &workspace, "mcp-override");
    let whole = said(cx, &settings).join("\n");
    assert!(
        whole.contains("MCP server chats: Cox chat, Home"),
        "{whole}"
    );
    assert!(
        whole.contains("MCP server allow: \"slack_read_* slack_search_*\""),
        "{whole}"
    );
    assert!(
        whole.contains("MCP server override client-id: \"123.456\""),
        "{whole}"
    );
    assert!(
        whole.contains("MCP server override client-secret: kept, not shown"),
        "{whole}"
    );
    show(cx, &workspace, "files");
    let whole = said(cx, &settings).join("\n");
    assert!(
        whole.contains("MCP server override env: sets FILES_TOKEN"),
        "{whole}"
    );
    show(cx, &workspace, "broken");
    let whole = said(cx, &settings).join("\n");
    assert!(
        whole.contains("MCP server not read: It has neither `url`"),
        "{whole}"
    );

    let everything = settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"));
    assert!(!everything.contains("hunter2-of-today"), "{everything}");
    assert!(!everything.contains("t0ken-of-today"), "{everything}");
    assert!(!everything.contains("mcp.notion.com"), "{everything}");
    assert_eq!(std::fs::read(file()).unwrap(), before);
}

#[gpui::test]
fn a_value_written_with_spaces_around_it_is_not_rewritten_by_being_looked_at(
    cx: &mut TestAppContext,
) {
    scratch::data();
    machine();
    list(&json!({
        "slack": {
            "url": "https://mcp.slack.com/mcp ",
            "oauth": { "client_id": " 123.456 ", "redirect": " http://localhost:8271/callback" },
            "allow": ["slack_read_*"],
        },
    }));
    let before = std::fs::read(file()).unwrap();
    let (workspace, settings, cx) = open_settings(cx, false);

    show(cx, &workspace, "slack");
    click(cx, &workspace, "mcp-override");
    // The keyboard comes to each input and leaves it, which keeps what
    // the human typed there: here, nothing.
    for input in [
        "mcp-override-url",
        "mcp-override-client-id",
        "mcp-override-redirect",
        "mcp-allow",
        "mcp-override-url",
    ] {
        click(cx, &workspace, input);
    }
    settings.update(cx, SettingsView::save_all);

    assert_eq!(std::fs::read(file()).unwrap(), before);
}

#[gpui::test]
fn what_a_variable_is_set_to_is_in_nothing_the_section_says(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    list(&json!({
        "files": { "command": "npx", "env": { "AUTH": "Bearer s3cret", "PLAIN": "pl4in" } },
    }));
    let (workspace, settings, cx) = open_settings(cx, false);

    show(cx, &workspace, "files");
    let whole = said(cx, &settings).join("\n");
    assert!(
        whole.contains("MCP server override env: sets AUTH PLAIN"),
        "{whole}"
    );
    for part in ["Bearer", "s3cret", "pl4in"] {
        assert!(!whole.contains(part), "{part} is said: {whole}");
    }

    // Nor is what the human types and Cox cannot read as variables.
    click(cx, &workspace, "mcp-override");
    typed(cx, &workspace, "mcp-override-env", "AUTH='Bearer s3cret");
    let whole = said(cx, &settings).join("\n");
    assert!(
        whole.contains("MCP server override env: not read"),
        "{whole}"
    );
    assert!(!whole.contains("s3cret"), "{whole}");
}

#[gpui::test]
fn a_server_cox_knows_is_turned_on_with_only_what_the_human_chose(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(cx, false);
    assert!(!file().exists());

    click(cx, &workspace, "mcp-switch-notion");
    assert_eq!(listed(), json!({ "notion": {} }));
    let mode = std::fs::metadata(file()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let notion = server(cx, &settings, "Notion");
    assert!(notion.contains("ENABLED"), "{notion}");

    click(cx, &workspace, "mcp-item-notion");
    click(cx, &workspace, "mcp-chats-home");
    click(cx, &workspace, "mcp-chats-project");
    fill(cx, &workspace, "mcp-allow", "search_* fetch");
    assert_eq!(
        listed(),
        json!({ "notion": { "chats": ["project", "home"], "allow": ["search_*", "fetch"] } })
    );

    // Off keeps what was chosen; all chats and no pattern say nothing.
    click(cx, &workspace, "mcp-enabled-notion");
    assert_eq!(listed()["notion"]["off"], json!(true));
    assert!(server(cx, &settings, "Notion").contains("AVAILABLE"));
    click(cx, &workspace, "mcp-chats-all");
    fill(cx, &workspace, "mcp-allow", "");
    click(cx, &workspace, "mcp-enabled-notion");
    assert_eq!(listed(), json!({ "notion": {} }));

    // A server Cox knows has nothing to remove: off is all there is.
    assert!(!drawn(cx, "mcp-remove"));
    let everything = settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"));
    assert!(!everything.contains("mcp.notion.com"), "{everything}");
}

#[gpui::test]
fn connecting_a_server_cox_knows_lists_it_turned_off(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(cx, false);

    show(cx, &workspace, "slack");
    let slack = auth(cx, &settings);
    assert!(slack.contains("Needs client ID"), "{slack}");
    show(cx, &workspace, "linear");
    assert_eq!(
        auth(cx, &settings),
        "MCP server auth: Not connected [Connect]"
    );
    click(cx, &workspace, "mcp-connect");

    assert_eq!(listed(), json!({ "linear": { "off": true } }));
    assert!(server(cx, &settings, "Linear").contains("AVAILABLE"));
}

#[gpui::test]
fn the_servers_of_today_are_switched_and_changed_a_key_at_a_time(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    list(&of_today());
    let (workspace, settings, cx) = open_settings(cx, false);
    let today = of_today();

    show(cx, &workspace, "slack");
    click(cx, &workspace, "mcp-enabled-slack");
    let mut expected = today.clone();
    expected["slack"]["off"] = json!(true);
    assert_eq!(listed(), expected);
    click(cx, &workspace, "mcp-switch-slack");
    assert_eq!(listed(), today);

    click(cx, &workspace, "mcp-chats-all");
    click(cx, &workspace, "mcp-override");
    fill(cx, &workspace, "mcp-override-scopes", "search:read");
    fill(cx, &workspace, "mcp-override-client-secret", "n3w-s3cret");
    let mut expected = today.clone();
    expected["slack"].as_object_mut().unwrap().remove("chats");
    expected["slack"]["oauth"]["scopes"] = json!(["search:read"]);
    expected["slack"]["oauth"]["client_secret"] = json!("n3w-s3cret");
    assert_eq!(listed(), expected);
    let everything = settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"));
    assert!(!everything.contains("n3w-s3cret"), "{everything}");

    // What would leave an entry Cox cannot read is said, and not kept.
    fill(cx, &workspace, "mcp-override-url", "not an address");
    assert!(drawn(cx, "mcp-told"));
    assert_eq!(listed(), expected);
    fill(
        cx,
        &workspace,
        "mcp-override-url",
        "https://mcp.slack.com/mcp",
    );

    show(cx, &workspace, "files");
    fill(cx, &workspace, "mcp-override-args", "-y 'files mcp'");
    expected["files"]["args"] = json!(["-y", "files mcp"]);
    assert_eq!(listed(), expected);

    // An entry Cox cannot read is mended here, or taken out.
    show(cx, &workspace, "broken");
    fill(cx, &workspace, "mcp-override-command", "broken-mcp");
    expected["broken"]["command"] = json!("broken-mcp");
    assert_eq!(listed(), expected);
    let broken = server(cx, &settings, "broken");
    assert!(!broken.contains("Not read"), "{broken}");
    click(cx, &workspace, "mcp-remove");
    expected.as_object_mut().unwrap().remove("broken");
    assert_eq!(listed(), expected);
}

#[gpui::test]
fn a_server_of_the_humans_own_is_added_by_its_address_or_its_command(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(cx, false);

    click(cx, &workspace, "mcp-custom");
    cx.simulate_input("in-house");
    typed(
        cx,
        &workspace,
        "mcp-custom-what",
        "https://mcp.example.com/mcp",
    );
    click(cx, &workspace, "mcp-custom-add");
    assert_eq!(
        listed(),
        json!({ "in-house": { "url": "https://mcp.example.com/mcp" } })
    );
    let added = server(cx, &settings, "in-house");
    assert!(added.contains("ENABLED: Not connected [custom]"), "{added}");
    assert!(drawn(cx, "mcp-remove"));

    // A name Cox knows, or one that names nothing, is said and not kept.
    click(cx, &workspace, "mcp-custom");
    cx.simulate_input("notion");
    fill(cx, &workspace, "mcp-custom-what", "npx -y notion");
    let told = said(cx, &settings).pop().unwrap();
    assert!(told.contains("notion is in the list already"), "{told}");
    fill(cx, &workspace, "mcp-custom-name", "files");
    assert_eq!(
        listed()["files"],
        json!({ "command": "npx", "args": ["-y", "notion"] })
    );
}

#[gpui::test]
fn the_program_that_runs_a_server_is_chosen_among_those_found(cx: &mut TestAppContext) {
    scratch::data();
    let home = machine();
    let (first, second) = (home.join("bin/npx"), home.join(".local/bin/npx"));
    std::fs::create_dir_all(second.parent().unwrap()).unwrap();
    coxd::testing::program(&first);
    coxd::testing::program(&second);
    let (workspace, settings, cx) = open_settings(cx, false);

    show(cx, &workspace, "playwright");
    waits::until("the programs are found", || {
        settled(cx, &workspace);
        said(cx, &settings).join("\n").contains("2 found")
    });
    let whole = said(cx, &settings).join("\n");
    let lit = format!("{} (in use)", shortened(&first));
    assert!(whole.contains(&lit), "{whole}");
    assert!(!file().exists(), "nothing is written by looking");

    click(cx, &workspace, "mcp-candidate-1");
    assert_eq!(
        listed(),
        json!({ "playwright": { "off": true, "binary": second } })
    );
    waits::until("the one chosen is lit", || {
        settled(cx, &workspace);
        let lit = format!("{} (in use)", shortened(&second));
        said(cx, &settings).join("\n").contains(&lit)
    });

    // The choice is dropped as it was made: the first found runs again.
    click(cx, &workspace, "mcp-first-found");
    assert_eq!(listed(), json!({ "playwright": { "off": true } }));
    waits::until("the first found is lit", || {
        settled(cx, &workspace);
        let lit = format!("{} (in use)", shortened(&first));
        said(cx, &settings).join("\n").contains(&lit)
    });
    let whole = said(cx, &settings).join("\n");
    assert!(!whole.contains("MCP server binary: chosen"), "{whole}");

    // A choice of one program is none of another.
    click(cx, &workspace, "mcp-candidate-1");
    click(cx, &workspace, "mcp-override");
    fill(cx, &workspace, "mcp-override-command", "uvx");
    assert_eq!(
        listed(),
        json!({ "playwright": { "off": true, "command": "uvx" } })
    );
}

#[gpui::test]
async fn a_server_is_connected_as_a_client_cox_registers_itself_as(cx: &mut TestAppContext) {
    let like = Like {
        registers: Registers::Public,
        ..Like::default()
    };
    let provider = Provider::start(like, "id", "secret");
    scratch::data();
    let fake = json!({ "url": provider.url, "oauth": { "redirect": ELSEWHERE } });
    list(&json!({ "fake": fake }));
    let (workspace, settings, cx) = open_settings(cx, true);
    stands(cx, &settings, "No token [Connect]").await;
    assert_eq!(cx.opened_url(), None);

    // Connect asks coxd, which says where the browser is to go.
    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Waiting").await;
    let authorize = cx.opened_url().expect("the browser opened");
    let at = provider.url.join("/authorize").unwrap();
    assert!(authorize.starts_with(&format!("{at}?")), "{authorize}");
    let waiting = auth(cx, &settings);
    assert!(
        waiting.contains(&format!("at {at}, back to {ELSEWHERE}, pasted")),
        "{waiting}"
    );
    assert!(waiting.ends_with("[Cancel]"), "{waiting}");
    assert!(!waiting.contains("state="), "{waiting}");

    // Cancelled, it is as it was; asked again, the browser opens anew.
    click(cx, &workspace, "mcp-cancel");
    stands(cx, &settings, "[Connect]").await;
    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Waiting").await;
    let again = cx.opened_url().expect("the browser opened");
    assert_ne!(again, authorize);
    click(cx, &workspace, "mcp-open");
    assert_eq!(cx.opened_url(), Some(again.clone()), "it opens again");

    // What is no address a provider redirects to is said, and not sent.
    let wrong = "https://example.com/back?nothing=here";
    let why = coxd::programs::mcp::reads_as_redirected(wrong).unwrap_err();
    fill(cx, &workspace, "mcp-pasted", wrong);
    let told = said(cx, &settings).pop().unwrap();
    assert_eq!(told, format!("MCP server told: {why}"));

    fill(cx, &workspace, "mcp-pasted", &provider.consent(&again));
    stands(cx, &settings, "Connected [Reconnect, Disconnect]").await;
    assert!(server(cx, &settings, "fake").contains("ENABLED: Connected"));

    // The client is Cox's to keep: the file says nothing of it, and
    // connecting again registers none anew.
    assert_eq!(listed(), json!({ "fake": fake }));
    click(cx, &workspace, "mcp-disconnect");
    stands(cx, &settings, "Not connected [Connect]").await;
    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Waiting").await;
    assert_eq!(provider.registrations(), 1);
}

#[gpui::test]
async fn a_server_that_registers_no_client_takes_one_written_under_override(
    cx: &mut TestAppContext,
) {
    let provider = Provider::start(Like::default(), "id", "secret");
    scratch::data();
    list(&json!({ "fake": { "url": provider.url, "oauth": { "redirect": ELSEWHERE } } }));
    let (workspace, settings, cx) = open_settings(cx, true);
    stands(cx, &settings, "[Connect]").await;

    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Needs client ID").await;
    assert!(server(cx, &settings, "fake").contains("Needs client ID"));
    assert!(drawn(cx, "settings-nav-mcp-dot"));
    assert_eq!(cx.opened_url(), None);

    click(cx, &workspace, "mcp-override");
    fill(cx, &workspace, "mcp-override-client-id", "id");
    fill(cx, &workspace, "mcp-override-client-secret", "wrong");
    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Waiting").await;
    let authorize = cx.opened_url().expect("the browser opened");
    fill(cx, &workspace, "mcp-pasted", &provider.consent(&authorize));

    // What the provider refuses is said in a line, without the secret.
    stands(cx, &settings, "Not connected — ").await;
    let refused = auth(cx, &settings);
    assert!(refused.contains("invalid_client"), "{refused}");
    assert!(!refused.contains("wrong"), "{refused}");

    fill(cx, &workspace, "mcp-override-client-secret", "secret");
    click(cx, &workspace, "mcp-connect");
    stands(cx, &settings, "Waiting").await;
    let authorize = cx.opened_url().expect("the browser opened");
    fill(cx, &workspace, "mcp-pasted", &provider.consent(&authorize));
    stands(cx, &settings, "Connected").await;
}

#[gpui::test]
fn editing_mcp_json_shows_in_the_open_settings(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(cx, false);
    let window = cx
        .update(|window, _| window.window_handle().downcast::<Workspace>())
        .expect("the window shows a workspace");
    let agents = coxd::programs::agents::Agents::new(Vec::new(), Vec::new(), Vec::new());
    cx.update(|_, cx| cox::settings::window::follow(window, agents, cx));
    cx.run_until_parked();

    list(&json!({ "files": { "command": "npx", "args": ["-y", "files-mcp"] } }));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    settled(cx, &workspace);

    let files = server(cx, &settings, "files");
    assert!(files.contains("ENABLED"), "{files}");
}
