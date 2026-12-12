//! A human listing MCP servers on the settings screen, and connecting a
//! remote one, with coxd's hub for real and the provider faked in-process.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use cox::settings::view::SettingsView;
use cox::workspace::Workspace;
use coxd::agents::Agents as Choices;
use coxd::mcp::Mcp;
use coxd::testing::mcp::{Like, Provider};
use fake_daemon::{FakeStages, Fakes, Kept, settle_until, settled};
use gpui::{
    Entity, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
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

/// What `mcp.json` holds.
fn listed() -> Value {
    serde_json::from_slice(&std::fs::read(file()).unwrap()).unwrap()
}

/// Opens the window over a daemon whose hub reads the `mcp.json` of the
/// test's data folder, then the settings.
fn open_settings(
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<SettingsView>,
    &mut VisualTestContext,
) {
    scratch::data();
    let fakes = Fakes {
        mcp: Some(Mcp::start(OsString::new()).unwrap()),
        ..Fakes::default()
    };
    let home = scratch::folder("mcp-home");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, fakes, FakeStages::default());
    settled(cx, &workspace);
    click(cx, "open-settings");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    (workspace, settings, cx)
}

/// What the settings say of themselves, as `cox --inspect state` tells it.
fn described(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> String {
    settings.read_with(cx, |settings, cx| settings.described(cx).join("\n"))
}

/// Waits until the settings say `what` of themselves.
async fn says(cx: &mut VisualTestContext, settings: &Entity<SettingsView>, what: &str) {
    settle_until(cx, |cx| described(cx, settings).contains(what)).await;
}

/// Clicks what `selector` names, scrolling the settings to it first.
fn click(cx: &mut VisualTestContext, selector: &str) {
    let selector: &'static str = selector.to_owned().leak();
    let workspace = cx
        .update(|window, _| window.root::<Workspace>())
        .flatten()
        .expect("the window shows a workspace");
    settled(cx, &workspace);
    if let Some(card) = cx.debug_bounds("settings") {
        let at = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"));
        cx.simulate_event(ScrollWheelEvent {
            position: card.center(),
            delta: ScrollDelta::Pixels(point(px(0.), card.center().y - at.center().y)),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
        });
        settled(cx, &workspace);
    }
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(at.center(), Modifiers::none());
}

/// Clicks the input `selector` names, and types `text` in place of what
/// it holds.
fn fill(cx: &mut VisualTestContext, selector: &str, text: &str) {
    click(cx, selector);
    cx.simulate_keystrokes("secondary-a");
    if text.is_empty() {
        cx.simulate_keystrokes("backspace");
    } else {
        cx.simulate_input(text);
    }
}

#[gpui::test]
fn a_remote_server_is_added_changed_and_removed_in_mcp_json(cx: &mut TestAppContext) {
    let (_workspace, settings, cx) = open_settings(cx);

    click(cx, "add-mcp-server");
    click(cx, "add-mcp-remote");
    cx.simulate_input("slack");
    fill(cx, "mcp-url-0", "https://mcp.slack.com/mcp");
    fill(cx, "mcp-client-id-0", "123.456");
    fill(cx, "mcp-secret-0", "hunter2");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        listed(),
        json!({ "mcpServers": { "slack": {
            "url": "https://mcp.slack.com/mcp",
            "oauth": { "client_id": "123.456", "client_secret": "hunter2" },
        } } })
    );
    let mode = std::fs::metadata(file()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "the file holds a secret");
    let said = described(cx, &settings);
    assert!(said.contains("Client secret kept, not shown"), "{said}");
    assert!(!said.contains("hunter2"), "{said}");

    // What the human wrote that Cox does not know stays as the row is
    // changed.
    let mut by_hand = listed();
    by_hand["version"] = json!(1);
    by_hand["mcpServers"]["slack"]["note"] = json!("mine");
    by_hand["mcpServers"]["slack"]["allow"] = json!(["slack_read_*"]);
    by_hand["mcpServers"]["slack"]["oauth"]["audience"] = json!("x");
    std::fs::write(file(), by_hand.to_string()).unwrap();
    settings.update(cx, SettingsView::reread);
    let said = described(cx, &settings);
    assert!(said.contains("Allowed tools \"slack_read_*\""), "{said}");
    fill(cx, "mcp-scopes-0", "search:read.public, chat:write");
    fill(cx, "mcp-redirect-0", "http://localhost:8080/callback");
    cx.simulate_keystrokes("enter");
    click(cx, "mcp-chats-standing-0");
    click(cx, "mcp-chats-home-0");

    assert_eq!(
        listed(),
        json!({ "version": 1, "mcpServers": { "slack": {
            "url": "https://mcp.slack.com/mcp",
            "oauth": {
                "client_id": "123.456",
                "client_secret": "hunter2",
                "redirect": "http://localhost:8080/callback",
                "scopes": ["search:read.public", "chat:write"],
                "audience": "x",
            },
            "chats": ["home", "standing"],
            "allow": ["slack_read_*"],
            "note": "mine",
        } } })
    );

    // Renamed, it is the same server; its secret goes when forgotten.
    fill(cx, "mcp-name-0", "slack-work");
    cx.simulate_keystrokes("enter");
    click(cx, "mcp-secret-forget-0");

    let kept = listed();
    assert_eq!(kept["mcpServers"].as_object().unwrap().len(), 1);
    let server = &kept["mcpServers"]["slack-work"];
    assert_eq!(server["note"], "mine");
    assert_eq!(server["oauth"]["client_id"], "123.456");
    assert_eq!(server["oauth"].get("client_secret"), None);
    let said = described(cx, &settings);
    assert!(said.contains("Client secret none"), "{said}");

    click(cx, "mcp-remove-0");

    assert_eq!(listed(), json!({ "version": 1, "mcpServers": {} }));
    let said = described(cx, &settings);
    assert!(!said.contains("MCP server"), "{said}");
}

#[gpui::test]
async fn a_program_is_added_with_its_command_environment_and_allowed_tools(
    cx: &mut TestAppContext,
) {
    let (_workspace, settings, cx) = open_settings(cx);

    click(cx, "add-mcp-server");
    click(cx, "add-mcp-program");
    cx.simulate_input("echo");
    fill(cx, "mcp-command-0", "/bin/echo -n 'two words'");
    fill(cx, "mcp-env-0", "oops");
    cx.simulate_keystrokes("enter");

    let said = described(cx, &settings);
    assert!(
        said.contains("oops in the environment is not written NAME=value."),
        "{said}"
    );
    assert!(!file().exists(), "what is no server is not kept");

    fill(cx, "mcp-env-0", "ECHO_TOKEN=t0ken MODE='a b'");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        listed(),
        json!({ "mcpServers": { "echo": {
            "command": "/bin/echo",
            "args": ["-n", "two words"],
            "env": { "ECHO_TOKEN": "t0ken", "MODE": "a b" },
        } } })
    );
    let said = described(cx, &settings);
    assert!(
        said.contains("Environment \"ECHO_TOKEN=… MODE=…\""),
        "{said}"
    );
    assert!(!said.contains("t0ken"), "{said}");
    settle_until(cx, |cx| {
        described(cx, &settings).contains("The agents run it themselves.")
    })
    .await;

    fill(cx, "mcp-allow-0", "echo_read_*, echo_search_*");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        listed()["mcpServers"]["echo"]["allow"],
        json!(["echo_read_*", "echo_search_*"])
    );
    let said = described(cx, &settings);
    assert!(
        said.contains("Allowed tools \"echo_read_* echo_search_*\""),
        "{said}"
    );
    assert!(!said.contains("(not kept)"), "{said}");

    fill(cx, "mcp-command-0", "/bin/echo");
    fill(cx, "mcp-env-0", "");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        listed()["mcpServers"]["echo"]["allow"],
        json!(["echo_read_*", "echo_search_*"]),
        "another field changed"
    );
    fill(cx, "mcp-allow-0", "");
    cx.simulate_keystrokes("enter");
    click(cx, "mcp-chats-project-0");

    assert_eq!(
        listed(),
        json!({ "mcpServers": { "echo": { "command": "/bin/echo", "chats": ["project"] } } })
    );

    click(cx, "mcp-remove-0");

    assert_eq!(listed(), json!({ "mcpServers": {} }));
}

#[gpui::test]
async fn connecting_opens_the_browser_and_the_address_pasted_finishes_it(cx: &mut TestAppContext) {
    let provider = Provider::start(Like::default(), "id", "secret");
    scratch::data();
    list(&json!({ "fake": {
        "url": provider.url,
        "oauth": { "client_id": "id", "client_secret": "secret", "redirect": ELSEWHERE },
    } }));
    let (_workspace, settings, cx) = open_settings(cx);
    says(cx, &settings, "Offers Connect.").await;
    assert_eq!(cx.opened_url(), None);

    // Connect asks coxd, which says where the browser is to go.
    click(cx, "mcp-connect-0");
    says(cx, &settings, "Offers Cancel.").await;
    let said = described(cx, &settings);
    assert!(said.contains(ELSEWHERE), "the redirect to register: {said}");
    assert!(said.contains("the only way"), "{said}");
    assert!(said.contains("A field takes the address pasted"), "{said}");
    let first = cx.opened_url().expect("the browser opened");
    assert!(first.starts_with(&format!("{}authorize?", provider.url.join("/").unwrap())));

    // Cancelled, it is as it was; asked again, the browser opens anew.
    click(cx, "mcp-cancel-0");
    says(cx, &settings, "Offers Connect.").await;
    click(cx, "mcp-connect-0");
    says(cx, &settings, "Offers Cancel.").await;
    let authorize = cx.opened_url().expect("the browser opened");
    assert_ne!(authorize, first);

    // What is no address a provider redirects to is said, and not sent.
    let wrong = "https://example.com/back?nothing=here";
    let why = coxd::mcp::reads_as_redirected(wrong).unwrap_err();
    fill(cx, "mcp-pasted-0", wrong);
    cx.simulate_keystrokes("enter");
    let said = described(cx, &settings);
    assert!(said.contains(&why), "{said}");
    assert!(said.contains("Offers Cancel."), "{said}");

    fill(cx, "mcp-pasted-0", &provider.consent(&authorize));
    cx.simulate_keystrokes("enter");
    says(cx, &settings, "Offers Connect again, Disconnect.").await;
    let said = described(cx, &settings);
    assert!(said.contains("Connected: "), "{said}");
    assert!(said.contains("Scopes: echo:read, echo:write."), "{said}");
    assert!(!said.contains("secret\""), "{said}");
    assert!(!said.contains(&why), "{said}");

    // Connected, it is connected again as it was connected: the browser
    // opens anew, and cancelled, the tokens it has stay.
    click(cx, "mcp-reconnect-0");
    says(cx, &settings, "Offers Cancel.").await;
    let again = cx.opened_url().expect("the browser opened");
    assert_ne!(again, authorize);
    click(cx, "mcp-cancel-0");
    says(cx, &settings, "Offers Connect again, Disconnect.").await;
    click(cx, "mcp-reconnect-0");
    says(cx, &settings, "Offers Cancel.").await;
    let again = cx.opened_url().expect("the browser opened");
    fill(cx, "mcp-pasted-0", &provider.consent(&again));
    cx.simulate_keystrokes("enter");
    says(cx, &settings, "Offers Connect again, Disconnect.").await;

    click(cx, "mcp-disconnect-0");
    says(cx, &settings, "Offers Connect.").await;
    let said = described(cx, &settings);
    assert!(said.contains("Not connected"), "{said}");
}

#[gpui::test]
async fn a_server_the_provider_refuses_says_why_under_its_row(cx: &mut TestAppContext) {
    let provider = Provider::start(Like::default(), "id", "secret");
    scratch::data();
    list(&json!({ "fake": {
        "url": provider.url,
        "oauth": { "client_id": "id", "client_secret": "wrong", "redirect": ELSEWHERE },
    } }));
    let (_workspace, settings, cx) = open_settings(cx);
    settle_until(cx, |cx| {
        described(cx, &settings).contains("Offers Connect.")
    })
    .await;

    click(cx, "mcp-connect-0");
    says(cx, &settings, "Offers Cancel.").await;
    let authorize = cx.opened_url().expect("the browser opened");
    fill(cx, "mcp-pasted-0", &provider.consent(&authorize));
    cx.simulate_keystrokes("enter");

    settle_until(cx, |cx| {
        described(cx, &settings).contains("Not connected: ")
    })
    .await;
    let said = described(cx, &settings);
    assert!(said.contains("Offers Connect."), "{said}");
    assert!(!said.contains("wrong"), "{said}");
}

#[gpui::test]
fn an_entry_cox_cannot_tell_says_why_and_is_taken_out(cx: &mut TestAppContext) {
    scratch::data();
    list(&json!({ "broken": { "note": "neither kind" }, "cox": { "command": "x" } }));
    let (_workspace, settings, cx) = open_settings(cx);

    let said = described(cx, &settings);
    assert!(
        said.contains("MCP server \"broken\": It has neither `url`"),
        "{said}"
    );
    assert!(
        said.contains("MCP server \"cox\": `cox` is the name of Cox's own tools."),
        "{said}"
    );

    click(cx, "mcp-remove-0");

    assert_eq!(
        listed(),
        json!({ "mcpServers": { "cox": { "command": "x" } } })
    );
}

#[gpui::test]
fn editing_mcp_json_shows_in_the_open_settings_and_leaves_a_row_being_written(
    cx: &mut TestAppContext,
) {
    let (_workspace, settings, cx) = open_settings(cx);
    let window = cx
        .update(|window, _| window.window_handle().downcast::<Workspace>())
        .expect("the window shows a workspace");
    let agents = Choices::new(Vec::new(), Vec::new(), Vec::new());
    cx.update(|_, cx| cox::settings::window::follow(window, agents, cx));
    cx.run_until_parked();
    click(cx, "add-mcp-server");
    click(cx, "add-mcp-program");
    cx.simulate_input("half");

    list(&json!({ "github": { "command": "npx", "args": ["-y", "server-github"] } }));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();

    let said = described(cx, &settings);
    assert!(
        said.contains("MCP server \"github\" (program); Command \"npx -y server-github\""),
        "{said}"
    );
    assert!(said.contains("MCP server \"half\" (program)"), "{said}");
    assert!(said.contains("(not kept)"), "{said}");
}
