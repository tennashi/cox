//! The Map page asking the language server of a file what the code of a
//! function means, as it asks `cox://api/code` from a thread of the
//! stage's.

mod fake_lsp;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cox::stage::files::servers::{Servers, Starter};
use cox::stage::plugins::{Plugins, code};
use cox_browser::scheme::Asker;
use cox_editor::lsp::Error;
use coxd::testing::{scratch, waits};
use gpui::TestAppContext;
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// The window of a test, which the pages of its project ask.
struct Window<'c> {
    cx: &'c mut TestAppContext,
    project: PathBuf,
    /// The pages ask the one window there is, so one test goes at a time.
    _alone: MutexGuard<'static, ()>,
}

/// A window that has `start` start its servers, on the fake server's
/// project.
fn window<'c>(cx: &'c mut TestAppContext, name: &str, start: Starter) -> Window<'c> {
    static ALONE: Mutex<()> = Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let project = scratch::made(&format!("map-code-{name}"));
    fake_lsp::write_project(&project);
    cx.update(|cx| {
        cx.set_global(Servers::new(start));
        code::start(cx);
    });
    Window {
        cx,
        project,
        _alone: alone,
    }
}

/// A page's question, on its way.
type Asking = std::thread::JoinHandle<Option<Value>>;

impl Window<'_> {
    /// Asks `what` of the file `name`, at a line, from 1, a column, and what
    /// the page shows of the line, when it is of a name.
    fn asking(&self, what: &str, name: &str, at: Option<(u32, u32, &str)>) -> Asking {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("path", &self.project.join(name).to_string_lossy());
        if let Some((line, column, text)) = at {
            query.append_pair("line", &line.to_string());
            query.append_pair("column", &column.to_string());
            query.append_pair("text", text);
        }
        let url = format!("cox://api/code/{what}?{}", query.finish());
        let serve = Plugins::new(self.project.clone()).serve();
        std::thread::spawn(move || {
            let told = serve(&url, Asker::Plugin)?;
            Some(serde_json::from_slice(&told.body).unwrap())
        })
    }

    /// What the page that is `asking` is told, as the window goes on.
    fn told(&mut self, asking: Asking) -> Option<Value> {
        waits::until("the answer to the page", || {
            self.cx.run_until_parked();
            asking.is_finished()
        });
        asking.join().unwrap()
    }

    fn ask(&mut self, what: &str, name: &str, at: Option<(u32, u32, &str)>) -> Value {
        let asking = self.asking(what, name, at);
        self.told(asking).expect("the page is answered")
    }

    /// Waits until the server of `main.rs` is ready.
    fn ready(&mut self) {
        waits::until("the server", || {
            self.ask("server", "main.rs", None)["state"] == "ready"
        });
    }
}

/// On `helper`, which `main` of the fake server's project calls.
const HELPER: Option<(u32, u32, &str)> = Some((2, 6, "    helper();"));

#[gpui::test]
fn a_page_is_told_that_the_server_starts_and_then_what_it_says(cx: &mut TestAppContext) {
    let (open, gate) = oneshot::channel::<()>();
    let gate = Mutex::new(Some(gate));
    let start = fake_lsp::start(Arc::default());
    let start: Starter = Rc::new(move |server, root| {
        let gate = gate.lock().unwrap().take().expect("it starts once");
        let started = start(server, root);
        Box::pin(async move {
            let _ = gate.await;
            started.await
        })
    });
    let mut window = window(cx, "ready", start);

    // No page waits for it to start, whatever it asks.
    let server = window.ask("server", "main.rs", None);
    assert_eq!(server["state"], "starting");
    assert!(server["says"].is_string(), "{server}");
    assert_eq!(window.ask("hover", "main.rs", HELPER), server);
    assert_eq!(window.ask("definition", "main.rs", HELPER), server);

    open.send(()).unwrap();
    window.ready();
    let hover = window.ask("hover", "main.rs", HELPER);
    assert_eq!(hover["state"], "ready");
    let html = hover["html"].as_str().unwrap();
    assert!(
        html.contains("<span class=\"h-keyword\">fn</span>"),
        "{html}"
    );
    assert!(html.contains("<p>Helps.</p>"), "{html}");
    assert_eq!(hover.get("from"), None, "the server does not say of what");
    assert_eq!(
        window.ask("definition", "main.rs", HELPER),
        json!({
            "state": "ready",
            "says": null,
            "places": [{ "path": window.project.join("lib.rs"), "file": "lib.rs", "line": 1 }],
        })
    );
}

#[gpui::test]
fn a_name_is_asked_of_where_the_page_counts_it(cx: &mut TestAppContext) {
    let mut window = window(cx, "wide", fake_lsp::start(Arc::default()));
    let text = "/* \u{3042}\u{1f600} */ helper();";
    std::fs::write(window.project.join("wide.rs"), format!("\n{text}\n")).unwrap();
    window.ready();

    // The server counts bytes, of which more are before the name.
    let hover = window.ask("hover", "wide.rs", Some((2, 10, text)));
    assert_eq!((&hover["from"], &hover["to"]), (&json!(10), &json!(16)));
}

#[gpui::test]
fn a_page_whose_lines_are_not_the_file_s_is_told_so(cx: &mut TestAppContext) {
    let mut window = window(cx, "changed", fake_lsp::start(Arc::default()));
    window.ready();
    let changed = json!({ "state": "changed", "says": null });

    std::fs::write(window.project.join("main.rs"), "fn main() {}\n").unwrap();
    assert_eq!(window.ask("hover", "main.rs", HELPER), changed);
    assert_eq!(window.ask("definition", "main.rs", HELPER), changed);
    let past = Some((40, 0, ""));
    assert_eq!(window.ask("hover", "main.rs", past), changed);
    let now = Some((1, 3, "fn main() {}"));
    assert_eq!(window.ask("hover", "main.rs", now)["state"], "ready");
}

#[gpui::test]
fn a_page_is_told_of_a_server_that_does_not_start_or_that_there_is_none(cx: &mut TestAppContext) {
    let failing: Starter = Rc::new(|_, _| {
        let error = Error::Io(std::io::Error::other("no such program"));
        Box::pin(async move { Err(error) })
    });
    let mut window = window(cx, "failed", failing);
    waits::until("the server fails", || {
        window.ask("server", "main.rs", None)["state"] == "failed"
    });
    let hover = window.ask("hover", "main.rs", HELPER);
    assert_eq!(hover["state"], "failed");
    assert!(hover["says"].is_string(), "{hover}");
    assert_eq!(hover.get("html"), None);

    std::fs::write(window.project.join("Cargo.toml"), "[package]\n").unwrap();
    assert_eq!(
        window.ask("server", "Cargo.toml", None),
        json!({ "state": "none", "says": null })
    );
}

#[gpui::test]
fn a_name_pointed_at_next_does_not_wait_for_the_one_before(cx: &mut TestAppContext) {
    let mut window = window(cx, "slow", fake_lsp::start(Arc::default()));
    std::fs::write(window.project.join("slow.rs"), fake_lsp::MAIN).unwrap();
    window.ready();

    let slow = window.asking("hover", "slow.rs", HELPER);
    waits::until("the server is asked", || {
        window.cx.run_until_parked();
        window.project.join("asked").exists()
    });
    assert!(!slow.is_finished(), "the server does not answer");
    assert!(window.ask("definition", "slow.rs", HELPER)["places"].is_array());
    assert!(!slow.is_finished(), "another kind of question");
    assert!(window.ask("hover", "main.rs", HELPER)["html"].is_string());
    assert_eq!(
        window.told(slow),
        Some(json!({ "state": "ready", "says": null })),
        "the one before is let go of"
    );
}

#[gpui::test]
fn nothing_is_asked_of_a_file_outside_the_project(cx: &mut TestAppContext) {
    let window = &mut window(cx, "outside", fake_lsp::start(Arc::default()));
    let outside = scratch::made("map-code-elsewhere");
    fake_lsp::write_project(&outside);
    let told = |window: &mut Window, path: &Path| {
        let asking = window.asking("server", path.to_str().unwrap(), None);
        window.told(asking)
    };
    assert!(told(window, Path::new("main.rs")).is_some());
    assert_eq!(told(window, &outside.join("main.rs")), None);
    assert_eq!(told(window, Path::new("gone.rs")), None);
}
