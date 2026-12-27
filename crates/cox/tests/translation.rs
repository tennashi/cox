//! A human choosing what translates on the settings screen: whether Cox
//! translates at all, into which language, and by an agent or by an
//! inference engine of theirs, with the model Cox found of it, kept in
//! `settings.json` beside what the screen does not show.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cox::settings::view::SettingsView;
use cox::workspace::Workspace;
use coxd::host::paths::shortened;
use fake_daemon::{FakeStages, Fakes, Kept, settled};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

/// An address nothing answers at.
const NOWHERE: &str = "http://127.0.0.1:9";

fn file() -> PathBuf {
    scratch::data().join("settings.json")
}

/// What `settings.json` holds as the translation, with the rest of the
/// file as it was.
fn kept() -> Value {
    let mut settings: Value = serde_json::from_slice(&std::fs::read(file()).unwrap()).unwrap();
    assert_eq!(settings["vim"], json!(false), "the rest of the file stays");
    settings["translation"].take()
}

/// Has the engines looked for, from now on, on a machine of the test's
/// own: its home, with nothing on its `PATH` but the folder `bin` there.
fn machine() -> PathBuf {
    let own = scratch::made("translation-machine");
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

/// Writes a model, or any file, of `bytes` bytes at `path`.
fn written(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![0; bytes]).unwrap();
}

/// Opens the window with `translation` in `settings.json`, as the human
/// writes it by hand, then the Translation pane of the settings.
fn open_settings<'a>(
    cx: &'a mut TestAppContext,
    translation: &Value,
) -> (
    Entity<Workspace>,
    Entity<SettingsView>,
    &'a mut VisualTestContext,
) {
    let settings = json!({ "vim": false, "translation": translation });
    std::fs::write(file(), settings.to_string()).unwrap();
    let home = scratch::folder("translation-home");
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home,
        Kept::Memory,
        Fakes::default(),
        FakeStages::default(),
    );
    settled(cx, &workspace);
    click(cx, &workspace, "open-settings");
    click(cx, &workspace, "settings-nav-translation");
    let settings = workspace.read_with(cx, |workspace, _| {
        workspace.settings().expect("the settings are open").clone()
    });
    (workspace, settings, cx)
}

/// What the Translation pane says of itself, as `cox --inspect state`
/// tells it.
fn said(cx: &mut VisualTestContext, settings: &Entity<SettingsView>) -> Vec<String> {
    let said = settings.read_with(cx, SettingsView::described);
    let ours = |line: &String| line.starts_with("Translation") || line.starts_with("Translator");
    said.into_iter().filter(ours).collect()
}

/// The line the pane says of what translates called `name`.
fn translator(cx: &mut VisualTestContext, settings: &Entity<SettingsView>, name: &str) -> String {
    let starts = format!("Translator {name:?} ");
    let line = said(cx, settings)
        .into_iter()
        .find(|line| line.starts_with(&starts));
    line.unwrap_or_else(|| panic!("{name} is listed"))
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

#[gpui::test]
fn translating_is_switched_off_and_on_and_its_language_named(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(
        cx,
        &json!({"language": "Japanese", "agent": "Codex", "note": "mine"}),
    );
    let said_now = |cx: &mut VisualTestContext| said(cx, &settings)[0].clone();
    assert_eq!(
        said_now(cx),
        "Translation: on, into \"Japanese\", by agent \"Codex\""
    );
    let codex = translator(cx, &settings, "Codex");
    assert!(
        codex.contains("AGENTS") && codex.ends_with("[in use]"),
        "{codex}"
    );

    // Off keeps what translates, and the language, for when it is on
    // again; nothing is then in use.
    click(cx, &workspace, "translation-switch");
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "agent": "Codex", "note": "mine", "off": true})
    );
    assert!(
        said_now(cx).starts_with("Translation: off"),
        "{}",
        said_now(cx)
    );
    assert!(!translator(cx, &settings, "Codex").contains("[in use]"));
    click(cx, &workspace, "translation-switch");
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "agent": "Codex", "note": "mine"})
    );

    fill(cx, &workspace, "translation-language", "French");
    assert_eq!(kept()["language"], json!("French"));

    // With no language nothing is translated, and nothing is chosen.
    fill(cx, &workspace, "translation-language", "");
    assert_eq!(kept(), json!({"agent": "Codex", "note": "mine"}));
    click(cx, &workspace, "translation-item-engine:Ollama");
    click(cx, &workspace, "translation-use");
    assert!(drawn(cx, "translation-told"));
    let told = said(cx, &settings).pop().unwrap();
    assert_eq!(told, "Translation told: Name the language first.");
    assert_eq!(kept(), json!({"agent": "Codex", "note": "mine"}));

    // Empty, the address of an engine Cox knows is the engine's own.
    click(cx, &workspace, "translation-override");
    let like = |cx: &mut VisualTestContext| {
        let lines = said(cx, &settings);
        let url = |line: &&String| line.starts_with("Translation override url: ");
        lines
            .iter()
            .find(url)
            .expect("the address is shown")
            .clone()
    };
    assert_eq!(
        like(cx),
        "Translation override url: empty, as \"http://127.0.0.1:11434\""
    );
    click(cx, &workspace, "translation-item-engine:LM Studio");
    assert_eq!(
        like(cx),
        "Translation override url: empty, as \"http://127.0.0.1:1234\""
    );

    // The switch reads off with no language, and stays off, saying why,
    // with the keyboard where the language is named.
    assert_eq!(
        said_now(cx),
        "Translation: off, into \"\", by agent \"Codex\""
    );
    assert!(!translator(cx, &settings, "Codex").contains("[in use]"));
    assert!(!drawn(cx, "settings-nav-translation-dot"));
    click(cx, &workspace, "translation-switch");
    let told = said(cx, &settings).pop().unwrap();
    assert_eq!(told, "Translation told: Name the language first.");
    assert_eq!(kept(), json!({"agent": "Codex", "note": "mine"}));
    assert!(said_now(cx).starts_with("Translation: off"));
    cx.simulate_input("German");
    cx.simulate_keystrokes("enter");
    settled(cx, &workspace);
    assert_eq!(
        kept(),
        json!({"language": "German", "agent": "Codex", "note": "mine"})
    );
    assert_eq!(
        said_now(cx),
        "Translation: on, into \"German\", by agent \"Codex\""
    );

    // The agent a new chat talks to translates once no other is named.
    fill(cx, &workspace, "translation-language", "Japanese");
    click(cx, &workspace, "translation-item-agent:");
    click(cx, &workspace, "translation-use");
    assert_eq!(kept(), json!({"language": "Japanese", "note": "mine"}));
    assert!(drawn(cx, "translation-in-use"));
    assert_eq!(
        said_now(cx),
        "Translation: on, into \"Japanese\", by the default agent"
    );
}

#[gpui::test]
fn an_engine_translates_with_the_model_and_the_program_found_of_it(cx: &mut TestAppContext) {
    scratch::data();
    let home = machine();
    let first = home.join("bin/llama-server");
    coxd::testing::program(&first);
    let chat = home.join("models/a-chat.gguf");
    let plamo = home.join("models/plamo-2-translate.gguf");
    written(&chat, 2_000_000);
    written(&plamo, 3_000_000);
    let (workspace, settings, cx) = open_settings(cx, &json!({"language": "Japanese"}));

    // Nothing is said of an engine in the file, and it is listed, with
    // what was found of it.
    let listed = translator(cx, &settings, "llama.cpp");
    assert!(listed.contains("ENGINES: On demand"), "{listed}");
    assert!(translator(cx, &settings, "MLX").contains("Not found"));
    assert!(translator(cx, &settings, "Ollama").contains("Not running"));
    assert!(!drawn(cx, "settings-nav-translation-dot"));

    click(cx, &workspace, "translation-item-engine:llama.cpp");
    let lines = said(cx, &settings);
    let has = |lines: &[String], line: &str| {
        assert!(lines.iter().any(|said| said == line), "{line}: {lines:#?}");
    };
    // The model whose name tells that it translates is the one in use.
    has(
        &lines,
        &format!(
            "Translation model candidate 0: a-chat.gguf — {}",
            shortened(&chat)
        ),
    );
    has(
        &lines,
        &format!(
            "Translation model candidate 1: plamo-2-translate.gguf — {} [in use]",
            shortened(&plamo)
        ),
    );
    has(&lines, "Translation dialect: PLaMo (auto)");
    has(
        &lines,
        &format!(
            "Translator candidate 0: PATH {} (in use)",
            shortened(&first)
        ),
    );

    click(cx, &workspace, "translation-use");
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "engine": "llama.cpp"})
    );
    assert!(translator(cx, &settings, "llama.cpp").contains("[in use]"));
    assert_eq!(
        said(cx, &settings)[0],
        "Translation: on, into \"Japanese\", by engine \"llama.cpp\""
    );

    // Another model is a click away, and the dialect follows its name.
    click(cx, &workspace, "translation-model-0");
    let chosen = json!({"model": chat});
    assert_eq!(kept()["engines"], json!({"llama.cpp": chosen}));
    let lines = said(cx, &settings);
    has(&lines, "Translation dialect: Chat (auto)");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("a-chat.gguf") && line.ends_with("[in use]"))
    );

    // What the human writes by hand of it is under Override.
    assert!(!drawn(cx, "translation-override-args"));
    click(cx, &workspace, "translation-override");
    click(cx, &workspace, "translation-dialect-plamo");
    assert_eq!(kept()["engines"]["llama.cpp"]["dialect"], json!("plamo"));
    has(&said(cx, &settings), "Translation dialect: PLaMo (set)");
    fill(
        cx,
        &workspace,
        "translation-override-args",
        "-c 4096 --name 'my model'",
    );
    assert_eq!(
        kept()["engines"]["llama.cpp"]["args"],
        json!(["-c", "4096", "--name", "my model"])
    );
    click(cx, &workspace, "translation-dialect-auto");
    fill(cx, &workspace, "translation-override-args", "");
    fill(cx, &workspace, "translation-override-model", "");
    // An engine Cox knows with nothing said of it leaves the file.
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "engine": "llama.cpp"})
    );

    // A model that goes is no longer listed once looked for again.
    std::fs::remove_file(&plamo).unwrap();
    click(cx, &workspace, "translation-models-rescan");
    let lines = said(cx, &settings);
    assert!(
        !lines.iter().any(|line| line.contains("plamo-2")),
        "{lines:#?}"
    );
    std::fs::remove_file(&chat).unwrap();
    click(cx, &workspace, "translation-models-rescan");
    assert!(translator(cx, &settings, "llama.cpp").contains("No models"));
    // What is in use cannot translate, which the list of the panes marks.
    assert!(drawn(cx, "settings-nav-translation-dot"));
}

#[gpui::test]
fn the_list_of_the_panes_marks_translating_that_is_on_with_nothing_ready(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let off = json!({
        "language": "Japanese",
        "off": true,
        "engine": "gone",
        "engines": {"gone": {"url": NOWHERE}},
    });
    let (workspace, settings, cx) = open_settings(cx, &off);
    assert!(translator(cx, &settings, "gone").ends_with("Not running"));
    // Off, nothing is asked of the human.
    assert!(!drawn(cx, "settings-nav-translation-dot"));
    click(cx, &workspace, "translation-switch");
    assert!(translator(cx, &settings, "gone").ends_with("Not running [in use]"));
    assert!(drawn(cx, "settings-nav-translation-dot"));
}

/// A server that lists `models` to whoever asks it anything, as one that
/// speaks `OpenAI`'s API lists them, until the test ends: its address.
fn serving(models: &[&str]) -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let models: Vec<Value> = models.iter().map(|id| json!({"id": id})).collect();
    let body = json!({"data": models}).to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut asked = [0; 4096];
            let _ = stream.read(&mut asked);
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close";
            let answer = format!("{head}\r\ncontent-length: {}\r\n\r\n{body}", body.len());
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    url
}

#[gpui::test]
fn an_engine_that_runs_already_lists_the_models_it_serves(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let url = serving(&["qwen3", "plamo-2-translate"]);
    let (workspace, settings, cx) = open_settings(
        cx,
        &json!({"language": "Japanese", "engines": {"mine": {"url": url}}}),
    );
    assert!(translator(cx, &settings, "mine").ends_with("ENGINES: Running"));
    click(cx, &workspace, "translation-item-engine:mine");
    let lines = said(cx, &settings);
    let has = |lines: &[String], line: &str| {
        assert!(lines.iter().any(|said| said == line), "{line}: {lines:#?}");
    };
    has(&lines, "Translation model candidate 0: qwen3 — qwen3");
    has(
        &lines,
        "Translation model candidate 1: plamo-2-translate — plamo-2-translate [in use]",
    );
    has(&lines, &format!("Translation endpoint: Running at {url}"));
    has(&lines, "Translation dialect: PLaMo (auto)");
    assert!(drawn(cx, "translation-remove"));

    click(cx, &workspace, "translation-model-0");
    click(cx, &workspace, "translation-use");
    assert_eq!(
        kept(),
        json!({
            "language": "Japanese",
            "engine": "mine",
            "engines": {"mine": {"url": url, "model": "qwen3"}},
        })
    );
    assert!(!drawn(cx, "settings-nav-translation-dot"));

    // Where it answers is the human's to write, and one that does not
    // answer says so.
    click(cx, &workspace, "translation-override");
    fill(cx, &workspace, "translation-override-url", NOWHERE);
    assert_eq!(kept()["engines"]["mine"]["url"], json!(NOWHERE));
    assert!(translator(cx, &settings, "mine").contains("Not running"));
    let lines = said(cx, &settings);
    let endpoint = format!("Translation endpoint: Not running at {NOWHERE} — ");
    assert!(
        lines.iter().any(|line| line.starts_with(&endpoint)),
        "{lines:#?}"
    );
    assert!(drawn(cx, "translation-check"));
}

#[gpui::test]
fn an_engine_of_the_humans_is_added_and_removed(cx: &mut TestAppContext) {
    scratch::data();
    machine();
    let (workspace, settings, cx) = open_settings(cx, &json!({"language": "Japanese"}));

    click(cx, &workspace, "translation-add");
    assert!(drawn(cx, "translation-add-address"));
    assert!(!drawn(cx, "translation-add-start"));
    // One with no name, or the name of one listed, is not added.
    click(cx, &workspace, "translation-custom-add");
    assert_eq!(kept(), json!({"language": "Japanese"}));
    typed(cx, &workspace, "translation-add-name", "Ollama");
    typed(cx, &workspace, "translation-add-address", NOWHERE);
    click(cx, &workspace, "translation-custom-add");
    assert_eq!(kept(), json!({"language": "Japanese"}));

    typed(cx, &workspace, "translation-add-name", "vLLM");
    click(cx, &workspace, "translation-custom-add");
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "engines": {"vLLM": {"url": NOWHERE}}})
    );
    // The detail then shows it, as it stands.
    let listed = translator(cx, &settings, "vLLM");
    assert!(listed.contains("ENGINES: Not running"), "{listed}");
    let lines = said(cx, &settings);
    assert!(
        lines.contains(&"Translator shown: \"vLLM\"".to_owned()),
        "{lines:#?}"
    );
    click(cx, &workspace, "translation-use");
    assert_eq!(kept()["engine"], json!("vLLM"));
    assert!(drawn(cx, "settings-nav-translation-dot"));

    // One that Cox starts takes a command, and the folder of its models.
    click(cx, &workspace, "translation-add");
    click(cx, &workspace, "translation-adds-command");
    typed(cx, &workspace, "translation-add-name", "kobold");
    typed(
        cx,
        &workspace,
        "translation-add-start",
        "koboldcpp --port {port} --model {model}",
    );
    typed(cx, &workspace, "translation-add-models", "~/gguf");
    click(cx, &workspace, "translation-custom-add");
    let kobold = json!({
        "start": ["koboldcpp", "--port", "{port}", "--model", "{model}"],
        "models": "~/gguf",
    });
    assert_eq!(kept()["engines"]["kobold"], kobold);
    assert!(translator(cx, &settings, "kobold").contains("No models"));
    click(cx, &workspace, "translation-override");
    fill(cx, &workspace, "translation-override-idle", "30");
    assert_eq!(kept()["engines"]["kobold"]["idle"], json!(30));

    // Removing the one in use leaves the agent a new chat talks to.
    click(cx, &workspace, "translation-item-engine:vLLM");
    click(cx, &workspace, "translation-remove");
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "engines": {"kobold": kept()["engines"]["kobold"]}})
    );
    assert_eq!(
        said(cx, &settings)[0],
        "Translation: on, into \"Japanese\", by the default agent"
    );
}

#[gpui::test]
fn a_server_named_before_the_engines_is_listed_in_use_and_stays_as_written(
    cx: &mut TestAppContext,
) {
    scratch::data();
    machine();
    let server = json!({"url": NOWHERE, "style": "plamo", "model": "plamo", "note": 1});
    let before = json!({"language": "Japanese", "server": server, "theirs": true});
    let (workspace, settings, cx) = open_settings(cx, &before);
    assert_eq!(
        said(cx, &settings)[0],
        "Translation: on, into \"Japanese\", by engine \"Server\""
    );
    let listed = translator(cx, &settings, "Server");
    assert!(
        listed.contains("ENGINES: Not running") && listed.ends_with("[in use]"),
        "{listed}"
    );

    // Looking at it, or using another engine, leaves it as it is.
    click(cx, &workspace, "translation-item-engine:Server");
    let lines = said(cx, &settings);
    assert!(
        lines.contains(&"Translation dialect: PLaMo (set)".to_owned()),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"Translation model written: plamo [in use]".to_owned()),
        "{lines:#?}"
    );
    assert_eq!(kept(), before);
    click(cx, &workspace, "translation-item-engine:LM Studio");
    click(cx, &workspace, "translation-use");
    let mut by_another = before.clone();
    by_another["engine"] = json!("LM Studio");
    assert_eq!(kept(), by_another);
    assert!(!translator(cx, &settings, "Server").contains("[in use]"));

    // It is in use again as it was.
    click(cx, &workspace, "translation-item-engine:Server");
    click(cx, &workspace, "translation-use");
    assert_eq!(kept(), before);

    // An agent and a server are not named together: it becomes an
    // engine of the human's, with all it held.
    click(cx, &workspace, "translation-item-agent:");
    click(cx, &workspace, "translation-use");
    let moved = json!({"url": NOWHERE, "dialect": "plamo", "model": "plamo", "note": 1});
    assert_eq!(
        kept(),
        json!({"language": "Japanese", "engines": {"Server": moved}, "theirs": true})
    );
    assert!(translator(cx, &settings, "Server").contains("ENGINES"));
}
