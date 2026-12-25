//! A human finding their way on the settings screen: the list down its
//! left shows a pane at a time, and what the General pane sets of Cox
//! itself is kept in `settings.json`, read back as the screen opens
//! again, and taken out of the file as it is emptied.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use cox::settings::view::SettingsView;
use cox::workspace::Workspace;
use fake_daemon::{FakeStages, Fakes, Kept, settled};
use gpui::{
    Entity, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
use serde_json::{Value, json};

/// What `settings.json` holds.
fn kept() -> Value {
    std::fs::read(scratch::data().join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({}))
}

/// Opens the window, with nothing set but what `settings` holds.
fn open_window<'a>(
    cx: &'a mut TestAppContext,
    settings: &Value,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    std::fs::write(scratch::data().join("settings.json"), settings.to_string()).unwrap();
    let home = scratch::folder("settings-panes-home");
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home,
        Kept::Memory,
        Fakes::default(),
        FakeStages::default(),
    );
    settled(cx, &workspace);
    (workspace, cx)
}

/// Opens the settings with the gear.
fn open_settings(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
) -> Entity<SettingsView> {
    click(cx, workspace, "open-settings");
    workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    })
}

/// Closes the settings with Escape, which keeps what they hold.
fn close_settings(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) {
    cx.simulate_keystrokes("escape");
    settled(cx, workspace);
    assert!(workspace.read_with(cx, |workspace, _| workspace.settings().is_none()));
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// Clicks what `selector` names, scrolling the pane to it first when it
/// is on the pane.
fn click(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, selector: &'static str) {
    settled(cx, workspace);
    let bounds = |cx: &mut VisualTestContext| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
    };
    let pane = cx
        .debug_bounds("settings-pane")
        .filter(|pane| pane.contains(&bounds(cx).center()));
    if let Some(pane) = pane {
        let down = pane.center().y - bounds(cx).center().y;
        cx.simulate_event(ScrollWheelEvent {
            position: pane.center(),
            delta: ScrollDelta::Pixels(point(px(0.), down)),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
        });
        settled(cx, workspace);
    }
    let at = bounds(cx).center();
    cx.simulate_click(at, Modifiers::none());
    settled(cx, workspace);
}

/// Clicks the input `selector` names, types `text` in place of what it
/// holds, and presses Enter.
fn fill(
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
    cx.simulate_keystrokes("enter");
    settled(cx, workspace);
}

/// What the settings say of themselves, as `cox --inspect state` tells it.
fn described(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    settings.read_with(cx, SettingsView::described)
}

#[gpui::test]
fn each_item_of_the_list_shows_its_pane_and_hides_the_others(cx: &mut TestAppContext) {
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    // Each pane, by its item of the list, what it is called, and a
    // control only it has.
    let panes = [
        ("settings-nav-general", "General", "home-input"),
        ("settings-nav-agents", "Agents", "add-agent"),
        ("settings-nav-mcp", "MCP servers", "add-mcp-server"),
        (
            "settings-nav-translation",
            "Translation",
            "translation-language",
        ),
        ("settings-nav-servers", "Language servers", "add-server"),
        ("settings-nav-keys", "Keys & search", "vim-switch"),
        ("settings-nav-phone", "Phone", "phone-switch"),
    ];
    // What a frame drew stays among the bounds a test reads, so a pane
    // is told hidden while it was never shown yet: the list is gone down
    // once, each pane showing none of those after it.
    for (at, (item, title, control)) in panes.into_iter().enumerate() {
        click(cx, &workspace, item);
        assert_eq!(described(cx, &settings)[0], format!("Pane: {title}"));
        assert!(drawn(cx, control), "{control} of {title}");
        for (_, hidden, control) in &panes[at + 1..] {
            assert!(
                !drawn(cx, control),
                "{control} of {hidden}, with {title} shown"
            );
        }
        for (item, _, _) in panes {
            assert!(drawn(cx, item), "the list stays whole: {item}");
        }
    }

    // A pane that does not show keeps what was typed on it, as the
    // screen closes.
    click(cx, &workspace, "settings-nav-keys");
    click(cx, &workspace, "search-input");
    cx.simulate_input("https://duckduckgo.com/?q=%s");
    click(cx, &workspace, "settings-nav-agents");
    close_settings(cx, &workspace);
    assert_eq!(kept()["search"], json!("https://duckduckgo.com/?q=%s"));
}

#[gpui::test]
fn the_general_pane_keeps_the_raw_folder_and_the_waking_of_the_cox_chat(cx: &mut TestAppContext) {
    let (workspace, cx) = open_window(cx, &json!({"vim": false}));
    let raw = scratch::folder("settings-raw");
    let settings = open_settings(cx, &workspace);
    let said = described(cx, &settings);
    assert!(
        said.contains(&"Raw input holding \"\"".to_owned()),
        "{said:?}"
    );
    assert!(said.contains(&"Wake Cox chat on".to_owned()), "{said:?}");

    fill(cx, &workspace, "raw-input", &raw.display().to_string());
    click(cx, &workspace, "wake-switch");
    assert_eq!(
        kept(),
        json!({
            "vim": false,
            "raw": coxd::paths::shortened(&raw),
            "standing": {"chats": false},
        })
    );
    assert_eq!(coxd::settings::raw(), raw);
    assert!(!coxd::settings::standing().chats);

    // The screen opened again reads them back.
    close_settings(cx, &workspace);
    let settings = open_settings(cx, &workspace);
    let said = described(cx, &settings);
    let shown = format!("Raw input holding {:?}", coxd::paths::shortened(&raw));
    assert!(said.contains(&shown), "{said:?}");
    assert!(said.contains(&"Wake Cox chat off".to_owned()), "{said:?}");

    // Emptied, and turned on again, each goes from the file.
    fill(cx, &workspace, "raw-input", "");
    click(cx, &workspace, "wake-switch");
    assert_eq!(kept(), json!({"vim": false}));
    assert!(coxd::settings::standing().chats);

    // What is no folder is not kept, and the row says why.
    fill(cx, &workspace, "raw-input", "raw");
    assert!(drawn(cx, "raw-told"));
    assert_eq!(kept(), json!({"vim": false}));
}

#[gpui::test]
fn the_general_pane_keeps_where_the_telemetry_goes_and_what_is_under_advanced(
    cx: &mut TestAppContext,
) {
    // What the human wrote by hand, and the screen does not show, stays.
    let (workspace, cx) = open_window(cx, &json!({"telemetry": {"logs": false}}));
    let settings = open_settings(cx, &workspace);
    assert!(!drawn(cx, "otlp-endpoint"), "off, it asks for no endpoint");
    assert!(!drawn(cx, "log-input"), "folded until asked for");

    click(cx, &workspace, "otlp-switch");
    fill(cx, &workspace, "otlp-endpoint", "127.0.0.1:4318");
    assert!(drawn(cx, "otlp-endpoint-told"));
    assert_eq!(
        kept(),
        json!({"telemetry": {"logs": false}}),
        "what is no endpoint is not kept"
    );
    fill(cx, &workspace, "otlp-endpoint", "http://127.0.0.1:4318");
    let said = described(cx, &settings);
    let restart = "OTLP input holding \"http://127.0.0.1:4318\", saying \"Restart Cox to apply.\"";
    assert!(said.contains(&restart.to_owned()), "{said:?}");

    click(cx, &workspace, "general-advanced");
    fill(cx, &workspace, "telemetry-interval", "30s");
    fill(cx, &workspace, "log-input", "info,cox=trace");
    fill(
        cx,
        &workspace,
        "registry-input",
        "https://mirror.example.com/registry.json",
    );
    let whole = json!({
        "telemetry": {"logs": false, "endpoint": "http://127.0.0.1:4318", "interval": 30},
        "log": "info,cox=trace",
        "registry": "https://mirror.example.com/registry.json",
    });
    assert_eq!(kept(), whole);

    // What Cox could not go by is said, and not kept.
    for (input, wrong) in [
        ("telemetry-interval", "often"),
        ("log-input", "cox=loud"),
        ("registry-input", "mirror.example.com"),
    ] {
        fill(cx, &workspace, input, wrong);
        let said = described(cx, &settings);
        assert!(
            said.iter()
                .any(|line| line.contains(&format!("{wrong:?}, saying"))),
            "{said:?}"
        );
        assert_eq!(kept(), whole, "{wrong}");
    }

    // The screen opened again reads what is kept back, the wrong gone.
    close_settings(cx, &workspace);
    let settings = open_settings(cx, &workspace);
    let said = described(cx, &settings);
    for line in [
        "OTLP on",
        "OTLP input holding \"http://127.0.0.1:4318\"",
        "Interval input holding \"30s\"",
        "Log input holding \"info,cox=trace\"",
        "ACP registry input holding \"https://mirror.example.com/registry.json\"",
    ] {
        assert!(said.contains(&line.to_owned()), "{line}: {said:?}");
    }

    // Emptied, each goes from the file, and off, the endpoint does.
    click(cx, &workspace, "general-advanced");
    for input in ["telemetry-interval", "log-input", "registry-input"] {
        fill(cx, &workspace, input, "");
    }
    assert_eq!(
        kept(),
        json!({"telemetry": {"logs": false, "endpoint": "http://127.0.0.1:4318"}})
    );
    click(cx, &workspace, "otlp-switch");
    assert_eq!(kept(), json!({"telemetry": {"logs": false}}));
    let said = described(cx, &settings);
    assert!(said.contains(&"OTLP off".to_owned()), "{said:?}");
}
