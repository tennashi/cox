//! A human choosing what translates on the settings screen: a server, by
//! its address, its model and the command that starts it, kept in
//! `settings.json` beside what the screen does not show.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::path::PathBuf;

use cox::settings::view::SettingsView;
use cox::workspace::Workspace;
use fake_daemon::{FakeStages, Fakes, Kept, settled};
use gpui::{
    Entity, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
use serde_json::{Value, json};

fn file() -> PathBuf {
    scratch::data().join("settings.json")
}

/// Has `settings.json` hold `translation`, as the human writes it by hand.
fn write(translation: &Value) {
    let settings = json!({ "vim": false, "translation": translation });
    std::fs::write(file(), settings.to_string()).unwrap();
}

/// What `settings.json` holds as the translation, with the rest of the
/// file as it was.
fn kept() -> Value {
    let mut settings: Value = serde_json::from_slice(&std::fs::read(file()).unwrap()).unwrap();
    assert_eq!(settings["vim"], json!(false), "the rest of the file stays");
    settings["translation"].take()
}

/// Opens the window, then the settings.
fn open_settings(cx: &mut TestAppContext) -> (Entity<SettingsView>, &mut VisualTestContext) {
    let home = scratch::folder("translation-home");
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home,
        Kept::Memory,
        Fakes::default(),
        FakeStages::default(),
    );
    settled(cx, &workspace);
    click(cx, "open-settings");
    click(cx, "settings-nav-translation");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    (settings, cx)
}

/// What the settings say of the translation, as `cox --inspect state`
/// tells it.
fn described(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> String {
    let said = settings.read_with(cx, SettingsView::described);
    let translation = said.iter().find(|line| line.contains("Translation into"));
    translation
        .expect("the settings tell the translation")
        .clone()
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

/// Clicks the input `selector` names, types `text` in place of what it
/// holds, and presses Enter.
fn fill(cx: &mut VisualTestContext, selector: &str, text: &str) {
    click(cx, selector);
    cx.simulate_keystrokes("secondary-a");
    if text.is_empty() {
        cx.simulate_keystrokes("backspace");
    } else {
        cx.simulate_input(text);
    }
    cx.simulate_keystrokes("enter");
}

#[gpui::test]
fn a_server_that_translates_is_kept_with_what_the_screen_does_not_show(cx: &mut TestAppContext) {
    scratch::data();
    let by_agent = json!({"language": "Japanese", "agent": "Codex"});
    write(&by_agent);
    let (settings, cx) = open_settings(cx);
    let said = described(cx, &settings);
    assert!(said.contains("by the agent Codex"), "{said}");
    assert!(cx.debug_bounds("translation-server-url").is_none());

    // A server is kept only once there is a way to reach it.
    click(cx, "translate-by-server");
    let said = described(cx, &settings);
    assert!(said.contains("Write the server's address"), "{said}");
    assert_eq!(kept(), by_agent);

    fill(
        cx,
        "translation-server-start",
        "llama-server -m '~/my models/x.gguf' --port {port}",
    );
    let start = json!([
        "llama-server",
        "-m",
        "~/my models/x.gguf",
        "--port",
        "{port}"
    ]);
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "server": {"start": start}})
    );

    // What the human wrote by hand, and the screen does not show, stays.
    write(&json!({
        "language": "Japanese",
        "note": "mine",
        "command": ["plamo-translate"],
        "server": {"start": start, "idle": 60, "threads": 4},
    }));
    settings.update(cx, SettingsView::reread);
    click(cx, "translate-style-plamo");
    fill(cx, "translation-server-model", "plamo-3-translate");
    fill(cx, "translation-server-url", "http://127.0.0.1:{port}/v1");
    assert_eq!(
        kept(),
        json!({
            "language": "Japanese",
            "note": "mine",
            "server": {
                "start": start,
                "idle": 60,
                "threads": 4,
                "style": "plamo",
                "model": "plamo-3-translate",
                "url": "http://127.0.0.1:{port}/v1",
            },
        })
    );
    let said = described(cx, &settings);
    assert!(
        said.contains(
            "by a server at http://127.0.0.1:{port}/v1, model plamo-3-translate, started by \
             llama-server -m '~/my models/x.gguf' --port {port}, as PLaMo Translate"
        ),
        "{said}"
    );

    // What Cox could not translate with is said, and not kept.
    let good = kept();
    fill(cx, "translation-server-url", "127.0.0.1:1234");
    let said = described(cx, &settings);
    assert!(said.contains("Cox cannot translate so"), "{said}");
    assert_eq!(kept(), good);

    // Emptied or turned off, each goes from the file.
    fill(cx, "translation-server-url", "http://127.0.0.1:1234");
    fill(cx, "translation-server-start", "");
    fill(cx, "translation-server-model", "");
    click(cx, "translate-style-chat");
    assert_eq!(
        kept(),
        json!({
            "language": "Japanese",
            "note": "mine",
            "server": {"idle": 60, "threads": 4, "url": "http://127.0.0.1:1234"},
        })
    );

    click(cx, "translate-by-default");
    assert_eq!(kept(), json!({"language": "Japanese", "note": "mine"}));
}
