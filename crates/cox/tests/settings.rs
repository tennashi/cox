//! A human finding their way on the settings screen: the list down its
//! left shows a pane at a time, and what the General pane sets of Cox
//! itself is kept in `settings.json`, read back as the screen opens
//! again, and taken out of the file as it is emptied. The agents and the
//! language servers are each a list beside it and the detail of the one
//! chosen there: whether Cox uses it, and which of its programs on this
//! machine runs it. The tools are such a list too, of which only what
//! runs is chosen, and the other machines one the human adds to, changes
//! and takes from.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use cox::settings::view::SettingsView;
use cox::settings::window::AppAgents;
use cox::workspace::Workspace;
use coxd::host::paths::shortened;
use coxd::programs::agents::{Agents as Choices, Known, Program};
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
        ("settings-nav-agents", "Agents", "agents-filter"),
        ("settings-nav-mcp", "MCP servers", "mcp-filter"),
        (
            "settings-nav-translation",
            "Translation",
            "translation-language",
        ),
        ("settings-nav-servers", "Language servers", "servers-filter"),
        ("settings-nav-tools", "Tools", "tools-rescan"),
        ("settings-nav-keys", "Keys & search", "vim-switch"),
        ("settings-nav-phone", "Phone", "phone-switch"),
        ("settings-nav-android", "Android", "android-sdk-rescan"),
        ("settings-nav-machines", "Machines", "machines-add"),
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
            "raw": coxd::host::paths::shortened(&raw),
            "standing": {"chats": false},
        })
    );
    assert_eq!(coxd::settings::raw(), raw);
    assert!(!coxd::settings::standing().chats);

    // The screen opened again reads them back.
    close_settings(cx, &workspace);
    let settings = open_settings(cx, &workspace);
    let said = described(cx, &settings);
    let shown = format!("Raw input holding {:?}", coxd::host::paths::shortened(&raw));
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

/// Writes a program at `file` that says `says`, making the folders it is
/// in.
fn program(file: &Path, says: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The agents `listed`, an `agents.json`, lists, with `settings` as what
/// `settings.json` holds, their programs looked for on `path`, a `PATH`.
fn agents_of(settings: &Value, listed: &str, path: OsString) -> Choices {
    let data = scratch::data();
    std::fs::write(data.join("settings.json"), settings.to_string()).unwrap();
    std::fs::write(data.join("agents.json"), listed).unwrap();
    Choices::read(Vec::new(), coxd::settings::agent().as_deref()).on_path(path)
}

/// Parrot and Echo, two agents of the human's, a new chat talking to
/// Parrot.
fn parrot_and_echo() -> (Value, Choices) {
    let settings = json!({"agent": "Parrot"});
    let listed = r#"[{"name": "Parrot", "command": ["parrot", "--acp"]},
        {"name": "Echo", "command": ["echo", "--acp"]}]"#;
    let agents = agents_of(&settings, listed, OsString::new());
    (settings, agents)
}

/// Opens the window like [`open_window`], with `agents` as those the
/// chats choose from and the settings screen lists.
fn open_window_with<'a>(
    cx: &'a mut TestAppContext,
    settings: &Value,
    agents: &Choices,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    std::fs::write(scratch::data().join("settings.json"), settings.to_string()).unwrap();
    let fakes = Fakes {
        choices: agents.clone(),
        ..Fakes::default()
    };
    let home = scratch::folder("settings-agents-home");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, fakes, FakeStages::default());
    cx.update(|_, cx| cx.set_global(AppAgents(agents.clone())));
    settled(cx, &workspace);
    (workspace, cx)
}

/// What the Agents pane says of itself.
fn agents_said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    settings.read_with(cx, |settings, cx| settings.agents().read(cx).described(cx))
}

/// The line of `said` that starts with `start`.
fn line<'a>(said: &'a [String], start: &str) -> &'a str {
    said.iter()
        .find(|line| line.starts_with(start))
        .unwrap_or_else(|| panic!("a line starts with {start:?}: {said:#?}"))
}

/// What `agents.json` holds.
fn agents_kept() -> Value {
    let bytes = std::fs::read(scratch::data().join("agents.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[gpui::test]
fn the_agents_pane_lists_every_program_of_an_agent_and_runs_the_one_chosen(
    cx: &mut TestAppContext,
) {
    let bin = scratch::made("settings-agent-bin");
    let [first, second, third] = ["first", "second", "third"].map(|at| bin.join(at).join("tool"));
    program(&first, "tool 1.0.0 (abc)");
    program(&second, "tool 2.0.0");
    let folders = [&first, &second, &third].map(|file| file.parent().unwrap());
    let path = std::env::join_paths(folders).unwrap();
    let listed = r#"[{"name": "Tool", "command": ["tool", "--acp"]}]"#;
    let agents = agents_of(&json!({}), listed, path);
    let (workspace, cx) = open_window_with(cx, &json!({}), &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");

    let [at_first, at_second, at_third] = [&first, &second, &third].map(|file| shortened(file));
    let said = agents_said(cx, &settings);
    assert_eq!(
        line(&said, "Agent \"Tool\""),
        format!("Agent \"Tool\" ENABLED: PATH, runs {at_first}")
    );
    assert_eq!(line(&said, "Agent shown"), "Agent shown: \"Tool\", 2 found");
    let ends = |said: &[String], at: usize, end: String| {
        let candidate = line(said, &format!("Agent candidate {at}:")).to_owned();
        assert!(candidate.ends_with(&end), "{candidate} ends with {end}");
    };
    ends(&said, 0, format!(" 1.0.0 {at_first} (in use)"));
    ends(&said, 1, format!(" 2.0.0 {at_second}"));

    // A click on the second has it run from then on.
    click(cx, &workspace, "agents-candidate-1");
    let said = agents_said(cx, &settings);
    ends(&said, 0, format!(" 1.0.0 {at_first}"));
    ends(&said, 1, format!(" 2.0.0 {at_second} (in use)"));
    assert_eq!(
        kept(),
        json!({"binaries": {"agents": {"Tool": second.to_str().unwrap()}}})
    );
    let runs = |agents: &Choices| agents.of(Some("Tool")).command;
    assert_eq!(runs(&agents), [second.to_str().unwrap(), "--acp"]);

    // One installed since is found as the human asks.
    program(&third, "tool 3.0.0");
    click(cx, &workspace, "agents-rescan");
    let said = agents_said(cx, &settings);
    assert_eq!(
        line(&said, "Agent shown"),
        "Agent shown: \"Tool\", 3 found · just now"
    );
    ends(&said, 1, format!(" 2.0.0 {at_second} (in use)"));
    ends(&said, 2, format!(" 3.0.0 {at_third}"));

    // The one chosen is taken away: the first runs again, as with none
    // chosen.
    std::fs::remove_file(&second).unwrap();
    click(cx, &workspace, "agents-rescan");
    let said = agents_said(cx, &settings);
    assert_eq!(
        line(&said, "Agent shown"),
        "Agent shown: \"Tool\", 2 found · just now"
    );
    ends(&said, 0, format!(" 1.0.0 {at_first} (in use)"));
    ends(&said, 1, format!(" 3.0.0 {at_third}"));
    assert_eq!(runs(&agents), ["tool", "--acp"]);
}

#[gpui::test]
fn an_agent_turned_off_is_offered_to_no_chat_until_it_is_turned_on(cx: &mut TestAppContext) {
    let (kept_first, agents) = parrot_and_echo();
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let offered = |agents: &Choices| -> Vec<String> {
        let offered = agents.offered_to("Parrot");
        offered.into_iter().map(|known| known.id).collect()
    };
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" ENABLED"));
    assert_eq!(offered(&agents), ["Parrot", "Echo"]);

    click(cx, &workspace, "agents-switch-Echo");
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" AVAILABLE"));
    assert_eq!(kept()["agents_off"], json!(["Echo"]));
    assert_eq!(offered(&agents), ["Parrot"]);

    // The switch of the detail turns it on again.
    click(cx, &workspace, "agents-item-Echo");
    click(cx, &workspace, "agents-enabled-Echo");
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" ENABLED"));
    assert_eq!(kept(), kept_first);
    assert_eq!(offered(&agents), ["Parrot", "Echo"]);
}

#[gpui::test]
fn the_agent_set_as_the_default_is_turned_on_and_stays_on(cx: &mut TestAppContext) {
    let (kept_first, agents) = parrot_and_echo();
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent \"Parrot\"").contains("[default] (held on)"));
    assert!(!line(&said, "Agent \"Echo\"").contains("default"));

    click(cx, &workspace, "agents-switch-Echo");
    click(cx, &workspace, "agents-item-Echo");
    click(cx, &workspace, "agent-default");
    let said = agents_said(cx, &settings);
    assert!(
        line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" ENABLED"),
        "{said:#?}"
    );
    assert!(line(&said, "Agent \"Echo\"").contains("[default] (held on)"));
    assert!(!line(&said, "Agent \"Parrot\"").contains("default"));
    assert_eq!(kept(), json!({"agent": "Echo"}));
    assert_eq!(agents.of(None).id, "Echo");

    // The agent a new chat talks to cannot be turned off, in the list or
    // in the detail.
    click(cx, &workspace, "agents-switch-Echo");
    click(cx, &workspace, "agents-enabled-Echo");
    assert_eq!(kept(), json!({"agent": "Echo"}));
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" ENABLED"));
}

#[gpui::test]
fn an_agent_pinned_for_the_subagents_is_turned_on_and_unpinned_by_a_second_click(
    cx: &mut TestAppContext,
) {
    let (kept_first, agents) = parrot_and_echo();
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let said = agents_said(cx, &settings);
    assert!(
        said.contains(&"Subagents: Same as chat".to_owned()),
        "{said:#?}"
    );

    click(cx, &workspace, "agents-switch-Echo");
    click(cx, &workspace, "agents-item-Echo");
    click(cx, &workspace, "agent-pin");
    assert_eq!(coxd::settings::subagent_agent().as_deref(), Some("Echo"));
    assert_eq!(kept(), json!({"agent": "Parrot", "subagent_agent": "Echo"}));
    let said = agents_said(cx, &settings);
    assert!(
        line(&said, "Agent \"Echo\"").starts_with("Agent \"Echo\" ENABLED"),
        "{said:#?}"
    );
    assert!(line(&said, "Agent \"Echo\"").contains("[subagents]"));
    assert!(said.contains(&"Subagents: pinned to \"Echo\"".to_owned()));

    click(cx, &workspace, "agent-pin");
    assert_eq!(coxd::settings::subagent_agent(), None);
    assert_eq!(kept(), kept_first);
    let said = agents_said(cx, &settings);
    assert!(!line(&said, "Agent \"Echo\"").contains("subagents"));
    assert!(
        said.contains(&"Subagents: Same as chat".to_owned()),
        "{said:#?}"
    );
}

#[gpui::test]
fn the_agents_pane_filters_its_list_and_adds_changes_and_removes_an_agent_of_the_humans(
    cx: &mut TestAppContext,
) {
    let (kept_first, agents) = parrot_and_echo();
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let listed = |cx: &mut VisualTestContext| -> Vec<String> {
        let said = agents_said(cx, &settings);
        let listed = said.iter().filter(|line| line.contains(" ENABLED"));
        listed.cloned().collect()
    };
    assert_eq!(listed(cx).len(), 2);

    click(cx, &workspace, "agents-filter");
    cx.simulate_input("ech");
    settled(cx, &workspace);
    assert_eq!(listed(cx).len(), 1, "{:?}", listed(cx));
    assert!(listed(cx)[0].starts_with("Agent \"Echo\""));
    fill(cx, &workspace, "agents-filter", "");
    assert_eq!(listed(cx).len(), 2);

    // One of the human's own is added by its name and its command.
    click(cx, &workspace, "agents-custom");
    let said = agents_said(cx, &settings);
    assert!(
        said.contains(&"Agent shown: Custom".to_owned()),
        "{said:#?}"
    );
    click(cx, &workspace, "agents-custom-name");
    cx.simulate_input("Mine");
    click(cx, &workspace, "agents-custom-add");
    let said = agents_said(cx, &settings);
    let asked = "Agent told: Give the program the agent runs.";
    assert!(said.contains(&asked.to_owned()), "{said:#?}");
    click(cx, &workspace, "agents-custom-command");
    cx.simulate_input("KEY=1 mine --acp");
    click(cx, &workspace, "agents-custom-add");
    assert_eq!(
        agents_kept()[2],
        json!({"name": "Mine", "command": ["KEY=1", "mine", "--acp"]})
    );
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent shown").starts_with("Agent shown: \"Mine\""));
    assert_eq!(listed(cx).len(), 3);

    // Under Override its command is changed, and it is renamed, with
    // what the settings say of it.
    click(cx, &workspace, "agent-pin");
    click(cx, &workspace, "agents-override");
    fill(cx, &workspace, "agent-command", "mine --fast");
    assert_eq!(agents_kept()[2]["command"], json!(["mine", "--fast"]));
    fill(cx, &workspace, "agent-name", "Ours");
    assert_eq!(
        agents_kept()[2],
        json!({"name": "Ours", "command": ["mine", "--fast"]})
    );
    assert_eq!(coxd::settings::subagent_agent().as_deref(), Some("Ours"));
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent shown").starts_with("Agent shown: \"Ours\""));
    assert!(line(&said, "Agent \"Ours\"").contains("[subagents]"));

    click(cx, &workspace, "agent-remove");
    assert_eq!(agents_kept().as_array().unwrap().len(), 2);
    assert_eq!(listed(cx).len(), 2);
}

#[gpui::test]
fn a_command_written_for_an_agent_of_the_registry_runs_in_its_place_until_it_is_removed(
    cx: &mut TestAppContext,
) {
    let (kept_first, agents) = parrot_and_echo();
    agents.list(vec![Known {
        id: "registry:gemini".to_owned(),
        name: "Gemini CLI".to_owned(),
        command: ["npx", "-y", "@google/gemini-cli@0.66.0", "--acp"]
            .map(str::to_owned)
            .to_vec(),
        listed: true,
        program: Program::Named,
    }]);
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let said = agents_said(cx, &settings);
    assert_eq!(
        line(&said, "Agent \"Gemini CLI\""),
        "Agent \"Gemini CLI\" ENABLED: npx, runs Fetched as it runs"
    );

    // An agent of the registry is set as the default by its name there.
    click(cx, &workspace, "agents-item-registry:gemini");
    click(cx, &workspace, "agent-default");
    assert_eq!(kept(), json!({"agent": "Gemini CLI"}));
    assert_eq!(agents.of(None).id, "registry:gemini");
    click(cx, &workspace, "agents-item-Parrot");
    click(cx, &workspace, "agent-default");

    click(cx, &workspace, "agents-item-registry:gemini");
    click(cx, &workspace, "agents-override");
    fill(cx, &workspace, "agent-command", "gemini --acp");
    assert_eq!(
        agents_kept()[2],
        json!({"name": "Gemini CLI", "command": ["gemini", "--acp"]})
    );
    assert_eq!(agents.of(Some("Gemini CLI")).command, ["gemini", "--acp"]);
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent shown").starts_with("Agent shown: \"Gemini CLI\""));
    assert!(said.contains(&"Agent override: \"Gemini CLI\" \"gemini --acp\"".to_owned()));

    click(cx, &workspace, "agent-remove");
    assert_eq!(agents_kept().as_array().unwrap().len(), 2);
    let said = agents_said(cx, &settings);
    assert_eq!(
        line(&said, "Agent \"Gemini CLI\""),
        "Agent \"Gemini CLI\" ENABLED: npx, runs Fetched as it runs"
    );
}

#[gpui::test]
fn the_agents_pane_is_a_list_between_the_panes_and_the_detail_of_the_one_chosen(
    cx: &mut TestAppContext,
) {
    let (kept_first, agents) = parrot_and_echo();
    let (workspace, cx) = open_window_with(cx, &kept_first, &agents);
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-agents");
    let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
    };
    let (nav, list) = (bounds(cx, "settings-nav"), bounds(cx, "agents-list"));
    assert_eq!((nav.size.width, list.size.width), (px(200.), px(310.)));
    assert_eq!(nav.right(), list.left());
    let row = bounds(cx, "agents-item-Echo");
    assert!(list.left() <= row.left() && row.right() <= list.right());
    assert!(list.right() <= bounds(cx, "agents-enabled-Parrot").left());

    click(cx, &workspace, "agents-item-Echo");
    let said = agents_said(cx, &settings);
    assert!(line(&said, "Agent shown").starts_with("Agent shown: \"Echo\""));
    assert!(list.right() <= bounds(cx, "agents-enabled-Echo").left());
    assert!(list.right() <= bounds(cx, "agents-rescan").left());
}

/// What the Language servers pane says of itself.
fn servers_said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = described(cx, settings);
    let of_servers = said.into_iter().filter(|line| line.starts_with("Server"));
    of_servers.collect()
}

/// What the human's `servers.json` holds of its servers.
fn servers_kept() -> Value {
    let bytes = std::fs::read(scratch::data().join("servers.json")).unwrap();
    serde_json::from_slice::<Value>(&bytes).unwrap()["servers"].take()
}

#[gpui::test]
fn the_servers_pane_lists_what_cox_got_beside_the_paths_and_runs_the_one_chosen(
    cx: &mut TestAppContext,
) {
    use cox::stage::files::servers;
    use cox_editor::lsp::servers::Got;

    // A server of the human's that Cox gets, got already, whose command
    // names `sh`, which every PATH has.
    let file = scratch::data().join("servers.json");
    let named = json!({"servers": {"shls": {
        "command": ["sh", "--stdio"],
        "languages": ["zig"],
        "source": {"go": "example.com/tools/shls"},
        "version": "v1.0.0",
    }}});
    std::fs::write(&file, named.to_string()).unwrap();
    let server = || {
        let (all, left_out) = cox_editor::lsp::Servers::of_files([file.as_path()]);
        assert_eq!(left_out, Vec::<String>::new());
        let server = all.all().iter().find(|server| server.name == "shls");
        server.unwrap().clone()
    };
    let got = coxd::host::storage::path(coxd::host::storage::Kept::ServerDownloads)
        .unwrap()
        .join("shls/v1.0.0");
    let shls = server();
    let Some(Got::Go { program, .. }) = shls.got_on(&coxd::programs::agents::download::platform())
    else {
        panic!("Cox gets shls with Go");
    };
    self::program(&got.join(&program), "1.0.0");
    std::fs::write(got.join(".cox-unpacked"), "").unwrap();
    let managed = got.join(&program);

    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-servers");
    click(cx, &workspace, "servers-item-shls");
    let said = servers_said(cx, &settings);
    assert_eq!(
        line(&said, "Server \"shls\""),
        format!(
            "Server \"shls\" ENABLED: Installed, runs {}",
            shortened(&managed)
        )
    );
    assert_eq!(
        line(&said, "Server candidate 0:"),
        format!(
            "Server candidate 0: Managed v1.0.0 {} (in use)",
            shortened(&managed)
        )
    );
    let on_path = servers::binary(&shls).candidates[0].path.clone();
    let second = line(&said, "Server candidate 1:").to_owned();
    assert!(second.ends_with(&shortened(&on_path)), "{second}");
    assert!(line(&said, "Server shown").starts_with("Server shown: \"shls\", "));

    // The program of the PATH, chosen, runs as the command names it.
    click(cx, &workspace, "servers-candidate-1");
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server candidate 1:").ends_with("(in use)"));
    assert!(line(&said, "Server \"shls\"").starts_with("Server \"shls\" ENABLED: PATH, runs "));
    assert_eq!(
        kept(),
        json!({"binaries": {"servers": {"shls": on_path.to_str().unwrap()}}})
    );
    assert_eq!(
        servers::to_start(server()).unwrap().command,
        ["sh", "--stdio"]
    );

    // What Cox got, chosen again, runs from where Cox keeps it.
    click(cx, &workspace, "servers-candidate-0");
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server candidate 0:").ends_with("(in use)"));
    assert_eq!(
        kept(),
        json!({"binaries": {"servers": {"shls": "managed"}}})
    );
    assert_eq!(
        servers::to_start(server()).unwrap().command,
        [managed.to_str().unwrap(), "--stdio"]
    );
}

#[gpui::test]
fn the_servers_pane_turns_a_server_off_and_keeps_adds_and_removes_one_of_the_humans(
    cx: &mut TestAppContext,
) {
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-servers");
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server \"gopls\"").starts_with("Server \"gopls\" ENABLED"));
    let (nav, list) = (
        cx.debug_bounds("settings-nav").unwrap(),
        cx.debug_bounds("servers-list").unwrap(),
    );
    assert_eq!((nav.right(), list.size.width), (list.left(), px(310.)));
    assert!(list.right() <= cx.debug_bounds("servers-rescan").unwrap().left());

    // One of Cox's turned off is named so, and on again not at all.
    click(cx, &workspace, "servers-switch-gopls");
    assert_eq!(servers_kept(), json!({"gopls": null}));
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server \"gopls\"").starts_with("Server \"gopls\" AVAILABLE"));
    click(cx, &workspace, "servers-item-gopls");
    click(cx, &workspace, "servers-enabled-gopls");
    assert_eq!(servers_kept(), json!({}));

    // A command under Override runs in place of Cox's, until it is
    // emptied.
    click(cx, &workspace, "servers-override");
    fill(cx, &workspace, "server-command", "gopls serve -v");
    assert_eq!(
        servers_kept(),
        json!({"gopls": {"command": ["gopls", "serve", "-v"]}})
    );
    let said = servers_said(cx, &settings);
    assert!(
        said.contains(&"Server override: \"gopls serve -v\"".to_owned()),
        "{said:#?}"
    );
    fill(cx, &workspace, "server-command", "");
    assert_eq!(servers_kept(), json!({}));

    // One of the human's is added by its name, languages and command.
    click(cx, &workspace, "servers-filter");
    cx.simulate_input("zig");
    settled(cx, &workspace);
    let said = servers_said(cx, &settings);
    assert!(
        !said.iter().any(|line| line.contains(" ENABLED")),
        "{said:#?}"
    );
    fill(cx, &workspace, "servers-filter", "");
    click(cx, &workspace, "servers-custom");
    click(cx, &workspace, "servers-custom-name");
    cx.simulate_input("zls");
    click(cx, &workspace, "servers-custom-languages");
    cx.simulate_input("zig, zon");
    click(cx, &workspace, "servers-custom-add");
    let said = servers_said(cx, &settings);
    let asked = "Server told: Give the program the server runs.";
    assert!(said.contains(&asked.to_owned()), "{said:#?}");
    click(cx, &workspace, "servers-custom-command");
    cx.simulate_input("zls --stdio");
    click(cx, &workspace, "servers-custom-add");
    let zls = json!({"command": ["zls", "--stdio"], "languages": ["zig", "zon"]});
    assert_eq!(servers_kept(), json!({"zls": zls}));
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server shown").starts_with("Server shown: \"zls\""));
    assert!(
        said.contains(&"Server override: \"zls --stdio\"".to_owned()),
        "{said:#?}"
    );

    // Turned off, it keeps its command, for when it is turned on.
    click(cx, &workspace, "servers-switch-zls");
    assert_eq!(
        servers_kept(),
        json!({"zls": {"command": ["zls", "--stdio"], "languages": ["zig", "zon"], "off": true}})
    );
    let said = servers_said(cx, &settings);
    assert!(line(&said, "Server \"zls\"").starts_with("Server \"zls\" AVAILABLE"));
    click(cx, &workspace, "servers-switch-zls");
    assert_eq!(servers_kept(), json!({"zls": zls}));

    click(cx, &workspace, "server-remove");
    assert_eq!(servers_kept(), json!({}));
    let said = servers_said(cx, &settings);
    assert!(!said.iter().any(|line| line.contains("zls")), "{said:#?}");
}

/// What the Tools pane says of itself.
fn tools_said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = described(cx, settings);
    let of_tools = said.into_iter().filter(|line| line.starts_with("Tool"));
    of_tools.collect()
}

/// Has the tools looked for, from now on, on a machine of the test's own
/// that has nothing but the folders of `bin` named `on_path`, on its
/// `PATH`, and what `variables` its environment sets.
fn machine(bin: &Path, on_path: &[&str], variables: &[(&str, &Path)]) {
    let own = scratch::made("settings-tools-machine");
    let path = std::env::join_paths(on_path.iter().map(|folder| bin.join(folder))).unwrap();
    let variables: HashMap<String, OsString> = variables
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.into()))
        .collect();
    coxd::programs::tools::look_on_this_thread(Some(coxd::programs::tools::Around {
        path: Some(path),
        home: Some(own.join("home")),
        root: own.join("root"),
        variables,
    }));
}

/// The `quint` that runs, as what tries a model would start it.
fn quint_that_runs() -> Option<PathBuf> {
    let binary = coxd::programs::tools::Tool::Quint.here();
    binary.running().map(|runs| runs.path.clone())
}

/// Three `quint`s in a folder of the test's own, the first two on the
/// `PATH` of the machine the tools are looked for on from now on.
fn quints() -> [PathBuf; 3] {
    let bin = scratch::made("settings-tools-bin");
    let quints = ["first", "second", "third"].map(|at| bin.join(at).join("quint"));
    for (quint, says) in quints.iter().zip(["0.26.0", "quint 0.30.0", "0.31.0"]) {
        program(quint, says);
    }
    machine(&bin, &["first", "second"], &[]);
    quints
}

#[gpui::test]
fn the_tools_pane_lists_every_one_found_of_a_tool_and_runs_the_one_chosen(cx: &mut TestAppContext) {
    let [first, second, _] = quints();
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-tools");

    // The five tools, each with how it stands on this machine, in a list
    // that turns nothing on or off and takes none of the human's own.
    let [at_first, at_second] = [&first, &second].map(|file| shortened(file));
    let said = tools_said(cx, &settings);
    let listed: Vec<&String> = said
        .iter()
        .filter(|line| line.contains(" TOOLS: "))
        .collect();
    assert_eq!(
        listed,
        [
            "Tool \"ael\" TOOLS: Not installed",
            "Tool \"kcl\" TOOLS: Not installed",
            &format!("Tool \"quint\" TOOLS: PATH, runs {at_first}"),
            "Tool \"apalache.jar\" TOOLS: quint, runs Fetched as it runs",
            "Tool \"java\" TOOLS: Not installed",
        ]
    );
    assert_eq!(line(&said, "Tool shown"), "Tool shown: \"ael\", 0 found");
    for (control, there) in [
        ("tools-rescan", true),
        ("tools-install", true),
        ("tools-filter", false),
        ("tools-custom", false),
        ("tools-switch-quint", false),
    ] {
        assert_eq!(drawn(cx, control), there, "{control}");
    }
    let (nav, list) = (
        cx.debug_bounds("settings-nav").unwrap(),
        cx.debug_bounds("tools-list").unwrap(),
    );
    assert_eq!((nav.right(), list.size.width), (list.left(), px(310.)));

    // Quint: what npm has, then every one on the PATH, the first in use.
    click(cx, &workspace, "tools-item-quint");
    let said = tools_said(cx, &settings);
    assert_eq!(line(&said, "Tool shown"), "Tool shown: \"quint\", 2 found");
    let candidates = |said: &[String]| -> Vec<String> {
        let candidates = said
            .iter()
            .filter(|line| line.starts_with("Tool candidate"));
        candidates.cloned().collect()
    };
    assert_eq!(
        candidates(&said),
        [
            "Tool candidate 0: npx Fetched as it runs".to_owned(),
            format!("Tool candidate 1: PATH 0.26.0 {at_first} (in use)"),
            format!("Tool candidate 2: PATH 0.30.0 {at_second}"),
        ]
    );
    assert_eq!(quint_that_runs(), Some(first.clone()));

    // A click on another has it run from then on.
    click(cx, &workspace, "tools-candidate-2");
    assert_eq!(
        kept(),
        json!({"binaries": {"tools": {"quint": second.to_str().unwrap()}}})
    );
    let said = tools_said(cx, &settings);
    assert_eq!(
        line(&said, "Tool candidate 2:"),
        format!("Tool candidate 2: PATH 0.30.0 {at_second} (in use)")
    );
    assert_eq!(
        line(&said, "Tool \"quint\""),
        format!("Tool \"quint\" TOOLS: PATH, runs {at_second}")
    );
    assert_eq!(quint_that_runs(), Some(second.clone()));

    click(cx, &workspace, "tools-candidate-0");
    assert_eq!(kept(), json!({"binaries": {"tools": {"quint": "managed"}}}));
    let said = tools_said(cx, &settings);
    assert_eq!(
        line(&said, "Tool \"quint\""),
        "Tool \"quint\" TOOLS: npx, runs Fetched as it runs"
    );
    assert_eq!(quint_that_runs(), None);
}

#[gpui::test]
fn a_path_under_override_runs_a_tool_until_it_is_emptied(cx: &mut TestAppContext) {
    let [first, _, third] = quints();
    let [at_first, at_third] = [&first, &third].map(|file| shortened(file));
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-tools");
    click(cx, &workspace, "tools-item-quint");

    // The path of one found nowhere is kept, and it is listed with the
    // others, in use.
    click(cx, &workspace, "tools-override");
    fill(cx, &workspace, "tool-path", third.to_str().unwrap());
    assert_eq!(
        kept(),
        json!({"binaries": {"tools": {"quint": third.to_str().unwrap()}}})
    );
    let said = tools_said(cx, &settings);
    assert_eq!(line(&said, "Tool shown"), "Tool shown: \"quint\", 3 found");
    assert_eq!(
        line(&said, "Tool candidate 3:"),
        format!("Tool candidate 3: Chosen 0.31.0 {at_third} (in use)")
    );
    assert_eq!(
        line(&said, "Tool override"),
        format!("Tool override: {at_third:?}")
    );
    assert_eq!(
        line(&said, "Tool \"quint\""),
        format!("Tool \"quint\" TOOLS: Found, runs {at_third}")
    );
    assert_eq!(quint_that_runs(), Some(third.clone()));

    // What is no program is not kept, and the row says so.
    let gone = third.with_file_name("gone");
    fill(cx, &workspace, "tool-path", gone.to_str().unwrap());
    let said = tools_said(cx, &settings);
    assert_eq!(line(&said, "Tool told"), "Tool told: No program is there.");
    assert_eq!(quint_that_runs(), Some(third));

    // Emptied, the choice goes from the file, and the first runs again.
    fill(cx, &workspace, "tool-path", "");
    assert_eq!(kept(), json!({}));
    let said = tools_said(cx, &settings);
    assert_eq!(line(&said, "Tool shown"), "Tool shown: \"quint\", 2 found");
    assert_eq!(
        line(&said, "Tool candidate 1:"),
        format!("Tool candidate 1: PATH 0.26.0 {at_first} (in use)")
    );
    assert_eq!(quint_that_runs(), Some(first));
}

#[gpui::test]
fn the_one_an_environment_variable_names_runs_whatever_is_clicked(cx: &mut TestAppContext) {
    let bin = scratch::made("settings-tools-named");
    let [named, found] = ["named", "found"].map(|at| bin.join(at).join("ael"));
    program(&named, "ael 0.3.1");
    program(&found, "ael 0.3.0");
    machine(&bin, &["found"], &[("COX_AEL_BIN", &named)]);
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-tools");

    let shown = |cx: &mut VisualTestContext| {
        let said = tools_said(cx, &settings);
        assert_eq!(
            line(&said, "Tool \"ael\""),
            format!(
                "Tool \"ael\" TOOLS: COX_AEL_BIN, runs {}",
                shortened(&named)
            )
        );
        assert_eq!(
            line(&said, "Tool candidate 0:"),
            format!(
                "Tool candidate 0: COX_AEL_BIN 0.3.1 {} (in use)",
                shortened(&named)
            )
        );
        assert_eq!(
            line(&said, "Tool candidate 1:"),
            format!("Tool candidate 1: PATH 0.3.0 {}", shortened(&found))
        );
    };
    shown(cx);
    click(cx, &workspace, "tools-candidate-1");
    shown(cx);
    assert_eq!(kept(), json!({}));
}

/// What the Android pane says of itself.
fn android_said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = described(cx, settings);
    let of_android = said.into_iter().filter(|line| line.starts_with("Android"));
    of_android.collect()
}

/// A machine of the test's own, for Android's folders to be looked for
/// on from now on: its folder, with nothing of Android in it yet, the
/// human's home in `home` of it, what `variables` its environment sets
/// beside, and `brewed` of it as where Homebrew puts an SDK.
fn android_machine(variables: &[(&str, &Path)]) -> PathBuf {
    let machine = scratch::made("settings-android-machine");
    let home = machine.join("home");
    let mut variables: HashMap<String, OsString> = variables
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.into()))
        .collect();
    variables.insert("HOME".to_owned(), home.clone().into());
    variables.insert("XDG_RUNTIME_DIR".to_owned(), home.into());
    cox::stage::mirror::sdk::look_on_this_thread(Some(cox::stage::mirror::sdk::Around {
        variables,
        homebrew: vec![machine.join("brewed")],
    }));
    machine
}

/// Where Android Studio puts the SDK on the machine `machine`.
fn studio_sdk(machine: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        machine.join("home/Library/Android/sdk")
    } else {
        machine.join("home/Android/Sdk")
    }
}

/// Writes the program `name` of `version` in the SDK in `root`, as
/// `emulator/emulator`, and gives where it is.
fn sdk_program(root: &Path, name: &str, version: &str) -> PathBuf {
    let file = root.join(name);
    program(&file, version);
    std::fs::write(
        file.with_file_name("source.properties"),
        format!("Pkg.Revision={version}\n"),
    )
    .unwrap();
    file
}

#[gpui::test]
fn the_android_pane_lists_the_sdks_and_the_devices_and_uses_the_one_clicked(
    cx: &mut TestAppContext,
) {
    let machine = android_machine(&[]);
    let (studio, brewed) = (studio_sdk(&machine), machine.join("brewed"));
    let emulator = sdk_program(&studio, "emulator/emulator", "36.2.12");
    let adb = sdk_program(&studio, "platform-tools/adb", "36.0.0");
    std::fs::create_dir_all(brewed.join("cmdline-tools")).unwrap();
    let (devices, work) = (machine.join("home/.android/avd"), machine.join("work"));
    let pixel = "avd.ini.displayname=Pixel 9\nhw.device.name=pixel_9\n\
                 image.sysdir.1=system-images/android-35/google_apis/arm64-v8a/\n";
    cox_android::avd::write(&devices, "Pixel_9", pixel).unwrap();
    cox_android::avd::write(&devices, "Tablet", "").unwrap();
    cox_android::avd::write(&work, "Work", "hw.device.name=pixel_8\n").unwrap();
    let running = cox_android::running::Running {
        pid: i32::try_from(std::process::id()).unwrap(),
        device: "Pixel_9".to_owned(),
        port: 8554,
        token: None,
        serial: Some(5554),
    };
    let home = machine.join("home");
    let folders = cox_android::running::folders_from(|_| Some(home.clone().into()));
    let _written = cox_android::running::write(&folders[0], &running).unwrap();
    let [at_studio, at_brewed, at_devices, at_work] =
        [&studio, &brewed, &devices, &work].map(|folder| shortened(folder));

    let chosen = |folder: &Path| folder.to_str().unwrap().to_owned();
    let (workspace, cx) = open_window(cx, &json!({"android": {"avd": chosen(&work)}}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-android");

    // Every SDK and devices' folder there is, the one in use marked, the
    // programs Cox runs, and the devices of the folder in use.
    assert_eq!(
        android_said(cx, &settings),
        [
            "Android SDKs: 2 found".to_owned(),
            format!(
                "Android SDK candidate 0: Default emulator 36.2.12 · adb 36.0.0 {at_studio} \
                 (in use)"
            ),
            format!("Android SDK candidate 1: Homebrew [no emulator] {at_brewed}"),
            format!("Android emulator: {}", shortened(&emulator)),
            format!("Android adb: {}", shortened(&adb)),
            "Android AVD folders: 2 found".to_owned(),
            format!("Android AVD folder candidate 0: Chosen 1 AVD {at_work} (in use)"),
            format!("Android AVD folder candidate 1: Default 2 AVDs {at_devices}"),
            "Android AVD \"Work\": pixel_8, Stopped".to_owned(),
        ]
    );
    assert!(!drawn(cx, "settings-nav-android-dot"));
    for control in ["android-sdk-choose", "android-avd-rescan", "android-avd-0"] {
        assert!(drawn(cx, control), "{control}");
    }
    let started = cox::stage::mirror::sdk::emulator();
    assert_eq!(started.program, Some(emulator.clone()));
    assert_eq!(started.avds, Some(work.clone()), "the emulator is told");

    // A click on an SDK keeps it and marks it, though it has no program:
    // those Cox runs are still the default's.
    click(cx, &workspace, "android-sdk-candidate-1");
    assert_eq!(kept()["android"]["sdk"], json!(chosen(&brewed)));
    let said = android_said(cx, &settings);
    assert_eq!(
        said[1..5],
        [
            format!("Android SDK candidate 0: Chosen [no emulator] {at_brewed} (in use)"),
            format!("Android SDK candidate 1: Default emulator 36.2.12 · adb 36.0.0 {at_studio}"),
            format!("Android emulator: {}", shortened(&emulator)),
            format!("Android adb: {}", shortened(&adb)),
        ]
    );

    // A click on the default's takes the choice away.
    click(cx, &workspace, "android-sdk-candidate-1");
    assert_eq!(kept(), json!({"android": {"avd": chosen(&work)}}));
    let said = android_said(cx, &settings);
    assert!(said[1].ends_with("(in use)") && said[1].contains("Default"));
    assert_eq!(cox::stage::mirror::sdk::adb(), Some(adb));
    click(cx, &workspace, "android-avd-candidate-1");
    assert_eq!(kept(), json!({}));
    let said = android_said(cx, &settings);
    assert_eq!(
        said[5..],
        [
            "Android AVD folders: 2 found".to_owned(),
            format!("Android AVD folder candidate 0: Default 2 AVDs {at_devices} (in use)"),
            format!("Android AVD folder candidate 1: Chosen 1 AVD {at_work}"),
            "Android AVD \"Pixel 9\": Android API 35 · pixel_9, Running · emulator-5554".to_owned(),
            "Android AVD \"Tablet\": Stopped".to_owned(),
        ]
    );
    assert_eq!(cox::stage::mirror::sdk::emulator().avds, None);

    // The folder chosen before stays listed, to go back to.
    click(cx, &workspace, "android-avd-candidate-1");
    assert_eq!(kept(), json!({"android": {"avd": chosen(&work)}}));
    assert_eq!(cox::stage::mirror::sdk::avd_home(), Some(work));

    click(cx, &workspace, "android-sdk-rescan");
    let said = android_said(cx, &settings);
    assert_eq!(said[0], "Android SDKs: 2 found · just now");
    assert_eq!(
        line(&said, "Android AVD folders"),
        "Android AVD folders: 2 found"
    );
}

#[gpui::test]
fn the_sdk_an_environment_variable_names_is_used_whatever_is_clicked(cx: &mut TestAppContext) {
    let named = scratch::made("settings-android-named");
    let machine = android_machine(&[("ANDROID_HOME", &named)]);
    let emulator = sdk_program(&named, "emulator/emulator", "35.1.4");
    sdk_program(&studio_sdk(&machine), "emulator/emulator", "36.2.12");
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-android");

    let shown = |cx: &mut VisualTestContext| {
        let said = android_said(cx, &settings);
        assert_eq!(
            said[..4],
            [
                "Android SDKs: 2 found".to_owned(),
                format!(
                    "Android SDK candidate 0: ANDROID_HOME emulator 35.1.4 {} (in use)",
                    shortened(&named)
                ),
                format!(
                    "Android SDK candidate 1: Default emulator 36.2.12 {}",
                    shortened(&studio_sdk(&machine))
                ),
                format!("Android emulator: {}", shortened(&emulator)),
            ]
        );
    };
    shown(cx);
    click(cx, &workspace, "android-sdk-candidate-1");
    shown(cx);
    assert_eq!(kept(), json!({}));
}

#[gpui::test]
fn a_machine_with_no_sdk_says_so_and_marks_the_pane(cx: &mut TestAppContext) {
    let machine = android_machine(&[]);
    let (workspace, cx) = open_window(cx, &json!({}));
    let settings = open_settings(cx, &workspace);
    assert!(drawn(cx, "settings-nav-android-dot"));
    click(cx, &workspace, "settings-nav-android");
    assert_eq!(
        android_said(cx, &settings),
        [
            "Android SDKs: 0 found".to_owned(),
            "Android emulator: Not found".to_owned(),
            "Android adb: Not found".to_owned(),
            "Android AVD folders: 1 found".to_owned(),
            format!(
                "Android AVD folder candidate 0: Default 0 AVDs {} (in use)",
                shortened(&machine.join("home/.android/avd"))
            ),
        ]
    );
    assert!(drawn(cx, "android-no-avds"));
}

/// What the Machines pane says of itself.
fn machines_said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = described(cx, settings);
    let of_machines = said.into_iter().filter(|line| line.starts_with("Machine"));
    of_machines.collect()
}

#[gpui::test]
fn the_machines_pane_lists_the_machines_and_keeps_what_is_typed_of_one(cx: &mut TestAppContext) {
    // An entry that is no machine, and a key Cox does not know, are the
    // human's, and stay whatever the pane changes.
    let wrong = json!({"name": "-wrong"});
    let sub = json!({"name": "sub", "ssh": "mac-mini", "note": "in the hall"});
    let builder = json!({"name": "builder", "permissions": "acceptEdits", "data": "/srv/cox"});
    let (workspace, cx) = open_window(cx, &json!({"vim": true, "machines": [sub, wrong, builder]}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-machines");
    assert_eq!(
        machines_said(cx, &settings),
        [
            "Machine \"sub\": ssh mac-mini",
            "Machine \"builder\": ssh builder, permissions acceptEdits, data /srv/cox",
            "Machine shown: \"sub\"",
            "Machines: 1 entry of \"machines\" is not a machine.",
        ]
    );
    assert!(drawn(cx, "machines-left-out"));
    let (nav, list) = (
        cx.debug_bounds("settings-nav").unwrap(),
        cx.debug_bounds("machines-list").unwrap(),
    );
    assert_eq!(nav.right(), list.left());
    assert!(list.contains(&cx.debug_bounds("machines-add").unwrap().center()));
    assert!(list.right() <= cx.debug_bounds("machine-remove").unwrap().left());
    assert!(!drawn(cx, "settings-nav-machines-dot"));

    // What is typed is kept on Enter, each as its key of the entry.
    let entry = |at: usize| kept()["machines"][at].clone();
    fill(cx, &workspace, "machine-ssh", "mini.tail1.ts.net");
    fill(cx, &workspace, "machine-permissions", "acceptEdits");
    assert!(!drawn(cx, "machine-cox"));
    click(cx, &workspace, "machines-override");
    fill(cx, &workspace, "machine-cox", "~/.local/bin/cox");
    fill(cx, &workspace, "machine-data", "~/.local/share/cox");
    assert_eq!(
        entry(0),
        json!({"name": "sub", "ssh": "mini.tail1.ts.net", "note": "in the hall",
            "permissions": "acceptEdits", "cox": "~/.local/bin/cox",
            "data": "~/.local/share/cox"})
    );
    let said = machines_said(cx, &settings);
    assert_eq!(
        said[0],
        "Machine \"sub\": ssh mini.tail1.ts.net, permissions acceptEdits, \
         cox ~/.local/bin/cox, data ~/.local/share/cox"
    );
    assert_eq!(
        coxd::settings::Saved::read().machines[0].ssh,
        "mini.tail1.ts.net"
    );

    // What would have Cox leave the machine out is said, and not written.
    let before = kept();
    fill(cx, &workspace, "machine-ssh", "-oProxyCommand=sh");
    let said = machines_said(cx, &settings);
    assert_eq!(
        said.last().unwrap(),
        "Machine told: Give a host, as ssh takes it, with no space in it."
    );
    fill(cx, &workspace, "machine-data", "data");
    let said = machines_said(cx, &settings);
    assert_eq!(
        said.last().unwrap(),
        "Machine told: Give the whole path there, from / or from ~/."
    );
    assert_eq!(kept(), before);

    // Emptied, or given as what holds without it, a key goes.
    fill(cx, &workspace, "machine-ssh", "sub");
    fill(cx, &workspace, "machine-permissions", "");
    fill(cx, &workspace, "machine-cox", "");
    fill(cx, &workspace, "machine-data", "");
    assert_eq!(entry(0), json!({"name": "sub", "note": "in the hall"}));
    let said = machines_said(cx, &settings);
    assert_eq!(said[0], "Machine \"sub\": ssh sub");
    assert!(!said.iter().any(|line| line.starts_with("Machine told")));

    // What is typed and not kept yet is kept as the screen closes, of
    // the machine it was typed of.
    click(cx, &workspace, "machines-item-builder");
    click(cx, &workspace, "machine-ssh");
    cx.simulate_input("builder.tail1.ts.net");
    close_settings(cx, &workspace);
    assert_eq!(
        kept(),
        json!({"vim": true, "machines": [
            {"name": "sub", "note": "in the hall"},
            wrong,
            {"name": "builder", "permissions": "acceptEdits", "data": "/srv/cox",
                "ssh": "builder.tail1.ts.net"},
        ]})
    );
}

#[gpui::test]
fn the_machines_pane_adds_a_machine_and_removes_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open_window(cx, &json!({"vim": true}));
    let settings = open_settings(cx, &workspace);
    click(cx, &workspace, "settings-nav-machines");
    assert!(drawn(cx, "machines-none"));
    assert_eq!(machines_said(cx, &settings), Vec::<String>::new());

    // A name Cox would leave out is said, and nothing is written.
    click(cx, &workspace, "machines-add");
    assert_eq!(machines_said(cx, &settings), ["Machine shown: Add"]);
    click(cx, &workspace, "machines-add-name");
    cx.simulate_input("my mac");
    click(cx, &workspace, "machines-custom-add");
    assert_eq!(
        machines_said(cx, &settings),
        [
            "Machine shown: Add",
            "Machine told: Name it in letters, digits, - and _, from a letter or a digit.",
        ]
    );
    assert_eq!(kept(), json!({"vim": true}));

    // Added by its name alone, ssh reaches it as that, and it is shown.
    fill(cx, &workspace, "machines-add-name", "sub");
    assert_eq!(kept()["machines"], json!([{"name": "sub"}]));
    assert_eq!(
        machines_said(cx, &settings),
        ["Machine \"sub\": ssh sub", "Machine shown: \"sub\""]
    );
    assert!(drawn(cx, "machines-item-sub"));

    // One of a name that is listed is not added again.
    click(cx, &workspace, "machines-add");
    click(cx, &workspace, "machines-add-name");
    cx.simulate_input("sub");
    click(cx, &workspace, "machines-add-ssh");
    cx.simulate_input("mac-mini");
    click(cx, &workspace, "machines-custom-add");
    let said = machines_said(cx, &settings);
    assert_eq!(
        said.last().unwrap(),
        "Machine told: A machine has that name already."
    );
    assert_eq!(kept()["machines"], json!([{"name": "sub"}]));

    // What `Cancel` leaves is not added as the screen closes.
    click(cx, &workspace, "machines-custom-cancel");
    click(cx, &workspace, "machines-add");
    click(cx, &workspace, "machines-add-name");
    cx.simulate_input("builder");
    click(cx, &workspace, "machines-add-ssh");
    cx.simulate_input("ci@10.0.4.12");
    click(cx, &workspace, "machines-custom-add");
    assert_eq!(
        kept()["machines"],
        json!([{"name": "sub"}, {"name": "builder", "ssh": "ci@10.0.4.12"}])
    );
    assert_eq!(
        machines_said(cx, &settings),
        [
            "Machine \"sub\": ssh sub",
            "Machine \"builder\": ssh ci@10.0.4.12",
            "Machine shown: \"builder\"",
        ]
    );

    // Removed, the machine goes from the file, and the last takes the
    // list with it.
    click(cx, &workspace, "machine-remove");
    assert_eq!(kept()["machines"], json!([{"name": "sub"}]));
    assert_eq!(
        machines_said(cx, &settings),
        ["Machine \"sub\": ssh sub", "Machine shown: \"sub\""]
    );
    click(cx, &workspace, "machine-remove");
    assert_eq!(kept(), json!({"vim": true}));
    assert_eq!(machines_said(cx, &settings), Vec::<String>::new());
    close_settings(cx, &workspace);
    assert_eq!(kept(), json!({"vim": true}));
}
