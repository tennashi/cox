//! Tests of the tools' list and of what each does when called.

use std::fs;
use std::path::PathBuf;

use cox_core::entry::Picked;
use cox_core::tabs::Lines;
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::agent::mcp::{Ended, Gives, PageSaid, Ran, Relayed, Sees, When};
use crate::project::worktrees;
use crate::testing::{TempDir, run_git};

/// What the agent gets from calling the tool `name` with `arguments`
/// in `cwd`, for a call answered right away.
fn call_now(
    name: &str,
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Value {
    let params = json!({ "name": name, "arguments": arguments });
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(call(
            &params,
            cwd,
            None,
            false,
            requests,
            &unbounded_channel().0,
        ))
        .unwrap()
}

#[test]
fn lists_the_tools() {
    let names = |listed: Value| -> Vec<String> {
        listed
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut expected = vec![
        "show_markdown",
        "show_file",
        "show_changes",
        "show_map",
        "draft_map",
        "show_trace",
        "show_contract",
        "check_contract",
        "run_command",
        "agent",
        "agent_report",
        "agent_continue",
        "agent_stop",
        "read_chat",
        "answer_chat",
        "show_chat",
        "wake_me",
        "cancel_wake",
        "held_reports",
        "see_screen",
        "resolve_chat",
        "rename_chat",
        "show_media",
        "propose_name",
        "propose_about",
        "propose_icon",
        "propose_project",
        "make_worktree",
        "show_page",
        "keep_habit",
        "drop_habit",
        "wiki_search",
        "wiki_read",
        "wiki_write",
        "raw_keep",
        "raw_search",
        "raw_read",
        "android_devices",
        "android_look",
        "android_ui",
        "android_tap",
        "android_swipe",
        "android_type",
        "android_key",
    ];
    if cfg!(target_os = "macos") {
        expected.extend([
            "mac_windows",
            "mac_window_look",
            "mac_window_click",
            "mac_window_type",
            "mac_window_key",
            "mac_window_scroll",
        ]);
    }
    assert_eq!(names(tools(None, false, Seat::Project)), expected);
}

#[tokio::test]
async fn makes_a_worktree_of_a_directory_of_the_chats_project_for_it() {
    let project = TempDir::new();
    let app = project.join(crate::settings::DIRECTORIES).join("app");
    fs::create_dir_all(&app).unwrap();
    crate::testing::run_git(&app, &["init", "--quiet", "-b", "main"]).unwrap();
    crate::testing::run_git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]).unwrap();
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let folder = project.to_path_buf();
    let window = tokio::spawn(async move {
        while let Some(request) = asked.recv().await {
            if let ChatRequest::Whereabouts { answer } = request {
                let _ = answer.send(Whereabouts {
                    project: "shop".to_owned(),
                    folder: Some(folder.clone()),
                    chat: "Chat 1".to_owned(),
                    kept: Some("12".to_owned()),
                });
            }
        }
    });
    let params = json!({ "name": project::MAKE_WORKTREE, "arguments": {
        "directory": "app",
        "branch": "fix",
    } });

    let answered = call(&params, Path::new("/work"), None, false, &sent, &chats)
        .await
        .unwrap();

    assert_eq!(answered["isError"], false, "{answered}");
    let made = project.join(worktrees::WORKTREES).join("app").join("fix");
    let told = answered["content"][0]["text"].as_str().unwrap();
    assert!(told.contains(&made.display().to_string()), "{told}");
    assert_eq!(worktrees::of(&app, &project)[0].made_for, Some(12));

    let params = json!({ "name": project::MAKE_WORKTREE, "arguments": { "branch": "fix" } });
    let answered = call(&params, Path::new("/work"), None, false, &sent, &chats)
        .await
        .unwrap();
    assert_eq!(answered["isError"], true, "a directory is named");
    drop(chats);
    window.await.unwrap();
}

#[test]
fn shows_a_file_from_the_working_directory() {
    let cwd = TempDir::new();
    fs::write(cwd.join("plan.md"), "# Plan\n").unwrap();
    let (sent, mut requests) = unbounded_channel();

    let shown = call_now(
        show::SHOW_MARKDOWN,
        &json!({ "path": "plan.md" }),
        &cwd,
        &sent,
    );

    assert_eq!(shown["isError"], false);
    match requests.try_recv().unwrap() {
        ToolRequest::ShowMarkdown { path, text } => {
            assert_eq!(path, cwd.join("plan.md"));
            assert_eq!(text, "# Plan\n");
        }
        request => panic!("asked {request:?}"),
    }
}
/// Calls `show_file` in `cwd` with `arguments`, and answers what it
/// answers, with what the chat is asked.
fn show_file(cwd: &Path, arguments: &Value) -> (Value, Option<ToolRequest>) {
    let (sent, mut requests) = unbounded_channel();
    let shown = call_now(show::SHOW_FILE, arguments, cwd, &sent);
    (shown, requests.try_recv().ok())
}

#[test]
fn shows_a_file_at_the_lines_named() {
    let cwd = TempDir::new();
    fs::write(cwd.join("main.rs"), "fn main() {\n}\n").unwrap();

    let (shown, asked) = show_file(
        &cwd,
        &json!({ "path": "main.rs", "first_line": 2, "last_line": 9 }),
    );

    assert_eq!(shown["isError"], false);
    assert_eq!(
        shown["content"][0]["text"],
        format!(
            "{} is on the stage at lines 2-3, for the human to read.",
            cwd.join("main.rs").display()
        )
    );
    match asked {
        Some(ToolRequest::ShowFile { path, text, lines }) => {
            assert_eq!(path, cwd.join("main.rs"));
            assert_eq!(text, "fn main() {\n}\n");
            assert_eq!(lines, Some(Lines { first: 2, last: 3 }));
        }
        request => panic!("asked {request:?}"),
    }

    let (_, asked) = show_file(&cwd, &json!({ "path": "main.rs", "first_line": 1 }));
    assert!(
        matches!(
            asked,
            Some(ToolRequest::ShowFile {
                lines: Some(Lines { first: 1, last: 1 }),
                ..
            })
        ),
        "{asked:?}"
    );
}

#[test]
fn tells_the_agent_of_lines_that_are_not_there() {
    let cwd = TempDir::new();
    fs::write(cwd.join("main.rs"), "fn main() {}\n").unwrap();
    let fails = |arguments: Value| {
        let (shown, asked) = show_file(&cwd, &arguments);
        assert_eq!(shown["isError"], true);
        assert!(asked.is_none());
        shown["content"][0]["text"].as_str().unwrap().to_owned()
    };

    assert!(fails(json!({ "path": "main.rs", "first_line": 5 })).ends_with("has 2 lines"));
    assert_eq!(
        fails(json!({ "path": "main.rs", "first_line": 2, "last_line": 1 })),
        "last_line comes before first_line"
    );
    assert_eq!(
        fails(json!({ "path": "main.rs", "first_line": 0 })),
        "first_line is to be a line number, from 1"
    );
    assert!(fails(json!({ "path": "gone.rs" })).starts_with("cannot read"));
}

#[test]
fn shows_what_changed_in_a_folder_and_tells_the_agent() {
    let cwd = TempDir::new();
    let folder = cwd.join("made");
    fs::create_dir_all(&folder).unwrap();
    run_git(&folder, &["init", "--quiet"]).unwrap();
    fs::write(folder.join("hello.txt"), "Hello\nthere\n").unwrap();
    let (sent, mut requests) = unbounded_channel();

    let shown = call_now(
        show::SHOW_CHANGES,
        &json!({ "folder": "made" }),
        &cwd,
        &sent,
    );

    assert_eq!(shown["isError"], false);
    let told = shown["content"][0]["text"].as_str().unwrap();
    assert!(told.contains("since nothing"), "{told}");
    assert!(
        told.ends_with("1 file, +2 -0.\nA hello.txt +2 -0"),
        "{told}"
    );
    match requests.try_recv() {
        Ok(ToolRequest::ShowChanges { folder: shown }) => assert_eq!(shown, folder),
        _ => panic!("the stage was not asked to show what changed"),
    }
}

#[test]
fn a_folder_out_of_any_repository_has_no_changes_to_show() {
    let (sent, mut requests) = unbounded_channel();

    let shown = call_now(show::SHOW_CHANGES, &json!({}), Path::new("/"), &sent);

    assert_eq!(shown["isError"], true);
    assert!(
        requests.try_recv().is_err(),
        "the stage is asked to show nothing"
    );
}

#[test]
fn a_projects_folder_shows_what_changed_in_its_directories_that_are_repositories() {
    let project = TempDir::new();
    let app = project.join("directories").join("app");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(project.join("directories").join("notes")).unwrap();
    run_git(&app, &["init", "--quiet"]).unwrap();
    fs::write(app.join("main.rs"), "fn main() {}\n").unwrap();
    let (sent, mut requests) = unbounded_channel();

    let shown = call_now(show::SHOW_CHANGES, &json!({}), &project, &sent);

    assert_eq!(shown["isError"], false);
    let told = shown["content"][0]["text"].as_str().unwrap();
    assert!(
        told.contains(&format!("What changed in {}", app.display()))
            && told.ends_with("1 file, +1 -0.\nA main.rs +1 -0"),
        "{told}"
    );
    match requests.try_recv() {
        Ok(ToolRequest::ShowChanges { folder }) => assert_eq!(folder, project.path()),
        _ => panic!("the stage was not asked to show what changed"),
    }
}

#[test]
fn tells_the_agent_of_a_file_it_cannot_read() {
    let cwd = TempDir::new();
    let (sent, mut requests) = unbounded_channel();

    let shown = call_now(
        show::SHOW_MARKDOWN,
        &json!({ "path": "missing.md" }),
        &cwd,
        &sent,
    );

    assert_eq!(shown["isError"], true);
    let text = shown["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("cannot read"), "{text}");
    assert!(requests.try_recv().is_err());
}

/// Calls `run_command` with `arguments`, and answers the request the
/// chat gets with `ran`.
async fn run(arguments: Value, ran: Result<Ran, String>) -> Value {
    let (sent, mut requests) = unbounded_channel();
    let chat = tokio::spawn(async move {
        match requests.recv().await {
            Some(ToolRequest::RunCommand {
                command,
                cwd,
                answer,
                ..
            }) => {
                assert_eq!(cwd, Path::new("/work"));
                answer.send(ran).unwrap();
                Some(command)
            }
            _ => None,
        }
    });
    let params = json!({ "name": RUN_COMMAND, "arguments": arguments });
    let answered = call(
        &params,
        Path::new("/work"),
        None,
        false,
        &sent,
        &unbounded_channel().0,
    )
    .await
    .unwrap();
    drop(sent);
    let asked = chat.await.unwrap();
    assert_eq!(asked.as_deref(), params["arguments"]["command"].as_str());
    answered
}

#[tokio::test]
async fn answers_what_a_command_printed_and_how_it_ended() {
    let ran = Ran {
        output: "ok\n\n".to_owned(),
        ended: Ended::Exited(0),
    };
    let result = run(json!({ "command": "true" }), Ok(ran)).await;
    assert_eq!(result["isError"], false);
    assert_eq!(result["content"][0]["text"], "ok\n\n[exit code 0]");

    let ran = Ran {
        output: "error: no\n".to_owned(),
        ended: Ended::Exited(2),
    };
    let result = run(json!({ "command": "false" }), Ok(ran)).await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["content"][0]["text"], "error: no\n\n[exit code 2]");
}

#[tokio::test]
async fn tells_the_agent_a_command_did_not_start() {
    let result = run(json!({ "command": "true" }), Err("no pty".to_owned())).await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["content"][0]["text"], "no pty");
}

#[tokio::test]
async fn asks_for_a_command() {
    let (sent, mut requests) = unbounded_channel();
    let params = json!({ "name": RUN_COMMAND, "arguments": { "command": " " } });
    let answered = call(
        &params,
        Path::new("/"),
        None,
        false,
        &sent,
        &unbounded_channel().0,
    )
    .await
    .unwrap();
    assert_eq!(answered["isError"], true);
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn shows_only_pictures_and_videos() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let params = json!({ "name": show::SHOW_MEDIA, "arguments": { "path": "notes.txt" } });

    let answered = call(&params, Path::new("/work"), None, false, &sent, &chats)
        .await
        .unwrap();

    assert_eq!(answered["isError"], true);
    let told = answered["content"][0]["text"].as_str().unwrap();
    assert!(told.contains("is no picture or video Cox shows"), "{told}");
    drop(chats);
    assert!(asked.recv().await.is_none());
}

#[tokio::test]
async fn proposes_a_name_to_the_human_and_tells_the_name_now() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let mut proposed = Vec::new();
        for now in [
            Ok("untitled-1".to_owned()),
            Err("This chat is in no project.".to_owned()),
        ] {
            let Some(ChatRequest::ProposeName { name, why, answer }) = asked.recv().await else {
                panic!("the window was not asked");
            };
            proposed.push((name, why));
            let _ = answer.send(now);
        }
        proposed
    });
    let propose = |arguments: Value| {
        let params = json!({ "name": project::PROPOSE_NAME, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let first = propose(json!({ "name": " shop ", "why": "It sells things." })).await;
    assert_eq!(first["isError"], false);
    let told = first["content"][0]["text"].as_str().unwrap();
    assert!(
        told.ends_with("The project's name now: untitled-1"),
        "{told}"
    );
    let second = propose(json!({ "name": "shop" })).await;
    assert_eq!(second["isError"], true);
    let told = second["content"][0]["text"].as_str().unwrap();
    assert!(told.contains("in no project"), "{told}");
    // A name that is blank is no name to propose, and asks nothing.
    let blank = propose(json!({ "name": " " })).await;
    assert_eq!(blank["isError"], true);
    assert_eq!(
        window.await.unwrap(),
        [
            ("shop".to_owned(), Some("It sells things.".to_owned())),
            ("shop".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn reads_another_chat_of_the_project() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let Some(ChatRequest::ReadChat { chat, answer }) = asked.recv().await else {
            panic!("the window was not asked");
        };
        let _ = answer.send(Ok("The chat \"Cart\" (chat 3)".to_owned()));
        chat
    });
    let read = |arguments: Value| {
        let params = json!({ "name": chats::READ_CHAT, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let answered = read(json!({ "chat": 3 })).await;
    assert_eq!(answered["isError"], false);
    assert_eq!(answered["content"][0]["text"], "The chat \"Cart\" (chat 3)");
    assert_eq!(window.await.unwrap(), 3);
    // No number asks nothing.
    let none = read(json!({ "chat": "Cart" })).await;
    assert_eq!(none["isError"], true);
}

#[tokio::test]
async fn asks_to_show_the_human_a_file_or_an_address_as_the_agent_said_it() {
    let work = Path::new("/work");
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let show = |arguments: Value| {
        let params = json!({ "name": show::SHOW_PAGE, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, work, None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };

    // What names no page is refused before the daemon is asked.
    for refused in [json!({}), json!({ "page": "cox://map" })] {
        assert_eq!(show(refused.clone()).await["isError"], true, "{refused}");
    }
    assert!(asked.try_recv().is_err(), "the daemon is not asked");

    let daemon = tokio::spawn(async move {
        let mut pages = Vec::new();
        for _ in 0..4 {
            let Some(ChatRequest::ShowPage { page, answer }) = asked.recv().await else {
                panic!("asked to show no page");
            };
            answer
                .send(Ok("http://127.0.0.1:7420/mock/index.html".to_owned()))
                .unwrap();
            pages.push(page);
        }
        let Some(ChatRequest::ShowPage { answer, .. }) = asked.recv().await else {
            panic!("asked to show no page");
        };
        answer.send(Err("no stage".to_owned())).unwrap();
        pages
    });
    let shown = show(json!({ "page": "mock" })).await;
    assert_eq!(shown["isError"], false);
    let told = shown["content"][0]["text"].as_str().unwrap();
    assert!(
        told.starts_with("http://127.0.0.1:7420/mock/index.html is on a tab of the stage"),
        "{told}"
    );
    assert!(
        told.contains("does not mark this chat done by itself"),
        "{told}"
    );
    show(json!({ "page": "/pages/mock/index.html" })).await;
    show(json!({ "page": "file:///pages/a%20b/index.html?item=2#top" })).await;
    show(json!({ "page": "http://localhost:5173/shop" })).await;
    let unseen = show(json!({ "page": "mock" })).await;
    assert_eq!(unseen["isError"], true);
    assert_eq!(unseen["content"][0]["text"], "no stage");
    let file = |path: &str, after: &str| PageSaid::File {
        path: PathBuf::from(path),
        after: after.to_owned(),
    };
    assert_eq!(
        daemon.await.unwrap(),
        [
            file("/work/mock", ""),
            file("/pages/mock/index.html", ""),
            file("/pages/a b/index.html", "?item=2#top"),
            PageSaid::Address("http://localhost:5173/shop".to_owned()),
        ]
    );
}

#[tokio::test]
async fn marks_another_chat_of_the_project_done() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let Some(ChatRequest::ResolveChat { chat, answer }) = asked.recv().await else {
            panic!("the window was not asked");
        };
        let _ = answer.send(Ok("Marked the chat \"Cart\" (chat 3) done.".to_owned()));
        chat
    });
    let resolve = |arguments: Value| {
        let params = json!({ "name": chats::RESOLVE_CHAT, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let answered = resolve(json!({ "chat": 3 })).await;
    assert_eq!(answered["isError"], false);
    assert_eq!(
        answered["content"][0]["text"],
        "Marked the chat \"Cart\" (chat 3) done."
    );
    assert_eq!(window.await.unwrap(), 3);
    // No number asks nothing.
    let none = resolve(json!({ "chat": "Cart" })).await;
    assert_eq!(none["isError"], true);
}

#[tokio::test]
async fn renames_its_own_chat() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let Some(ChatRequest::RenameChat { name, answer }) = asked.recv().await else {
            panic!("the window was not asked");
        };
        let _ = answer.send(Ok(format!("This chat is named \"{name}\" now.")));
        name
    });
    let rename = |arguments: Value| {
        let params = json!({ "name": chats::RENAME_CHAT, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let answered = rename(json!({ "name": " Cart totals " })).await;
    assert_eq!(answered["isError"], false);
    assert_eq!(
        answered["content"][0]["text"],
        "This chat is named \"Cart totals\" now."
    );
    assert_eq!(window.await.unwrap(), "Cart totals");
    // A blank name asks nothing.
    let blank = rename(json!({ "name": " " })).await;
    assert_eq!(blank["isError"], true);
}

#[tokio::test]
async fn proposes_what_the_project_is_and_tells_what_it_is_now() {
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let mut proposed = Vec::new();
        for now in [None, Some("A shop.".to_owned())] {
            let Some(ChatRequest::ProposeAbout { about, why, answer }) = asked.recv().await else {
                panic!("the window was not asked");
            };
            proposed.push((about, why));
            let _ = answer.send(Ok(now));
        }
        proposed
    });
    let propose = |arguments: Value| {
        let params = json!({ "name": project::PROPOSE_ABOUT, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let tea = "A shop that sells tea, online.";
    let first = propose(json!({ "about": format!(" {tea} "), "why": "We agreed." })).await;
    assert_eq!(first["isError"], false);
    let told = first["content"][0]["text"].as_str().unwrap();
    assert!(told.ends_with("says nothing of what it is now."), "{told}");
    let second = propose(json!({ "about": tea })).await;
    let told = second["content"][0]["text"].as_str().unwrap();
    assert!(told.ends_with("What the project is now: A shop."), "{told}");
    // Nothing to propose asks nothing.
    let blank = propose(json!({ "about": " " })).await;
    assert_eq!(blank["isError"], true);
    assert_eq!(
        window.await.unwrap(),
        [
            (tea.to_owned(), Some("We agreed.".to_owned())),
            (tea.to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn proposes_an_icon_made_of_a_picture_and_tells_whether_there_is_one() {
    let cwd = TempDir::new();
    fs::write(
        cwd.join("logo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
                <rect width="64" height="64" fill="#0f766e"/></svg>"##,
    )
    .unwrap();
    fs::write(cwd.join("notes.txt"), "no picture").unwrap();
    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let Some(ChatRequest::ProposeIcon {
            file,
            from,
            why,
            answer,
        }) = asked.recv().await
        else {
            panic!("the window was not asked");
        };
        let _ = answer.send(Ok(false));
        (file, from, why)
    });
    let propose = |arguments: Value| {
        let params = json!({ "name": project::PROPOSE_ICON, "arguments": arguments });
        let (sent, chats, cwd) = (sent.clone(), chats.clone(), cwd.to_path_buf());
        async move {
            call(&params, &cwd, None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };

    // What is no picture, or no path, asks the window nothing.
    let none = propose(json!({ "path": "notes.txt" })).await;
    assert_eq!(none["isError"], true);
    let blank = propose(json!({ "path": " " })).await;
    assert_eq!(blank["isError"], true);
    let answered = propose(json!({ "path": "logo.svg", "why": "The teal of the shop." })).await;
    assert_eq!(answered["isError"], false);
    let told = answered["content"][0]["text"].as_str().unwrap();
    assert!(
        told.ends_with("so the rail draws it as a folder."),
        "{told}"
    );

    let (file, from, why) = window.await.unwrap();
    assert_eq!(from, "logo.svg");
    assert_eq!(why.as_deref(), Some("The teal of the shop."));
    // The card shows the icon as the rail would draw it: square, in
    // the logo's teal.
    let (kept, _) = crate::kept::media::kept(&file).expect("the icon is kept");
    let icon = image::open(kept).unwrap().to_rgba8();
    assert_eq!(
        icon.dimensions(),
        (
            crate::project::project_icon::SIZE,
            crate::project::project_icon::SIZE
        )
    );
    assert_eq!(icon.get_pixel(10, 10).0, [0x0f, 0x76, 0x6e, 255]);
}

#[test]
fn a_chat_in_no_project_gets_no_tool_to_say_what_its_project_is() {
    let none = for_chat(None, Seat::Home);
    assert!(!none.iter().any(|name| {
        [
            project::PROPOSE_ABOUT,
            project::PROPOSE_NAME,
            project::PROPOSE_ICON,
            chats::READ_CHAT,
        ]
        .contains(&name.as_str())
    }));
    assert!(none.iter().any(|name| name == project::PROPOSE_PROJECT));
    let some = for_chat(None, Seat::Project);
    assert!(some.iter().any(|name| name == project::PROPOSE_ABOUT));
    assert!(some.iter().any(|name| name == project::PROPOSE_ICON));
    assert!(some.iter().any(|name| name == chats::READ_CHAT));
    assert!(!some.iter().any(|name| name == project::PROPOSE_PROJECT));
}

#[test]
fn the_standing_thread_gets_only_the_tools_listed_for_it() {
    let standing = for_chat(None, Seat::Standing);

    assert_eq!(standing.len(), STANDING_TOOLS.len(), "{standing:?}");
    assert!(standing.iter().any(|name| name == subagent::AGENT));
    assert!(standing.iter().any(|name| name == wiki::WIKI_READ));
    for withheld in [
        project::PROPOSE_PROJECT,
        project::PROPOSE_NAME,
        project::PROPOSE_ABOUT,
        project::PROPOSE_ICON,
        show::SHOW_MEDIA,
        map::SHOW_MAP,
        map::draft::DRAFT_MAP,
        trace::SHOW_TRACE,
        contract::SHOW_CONTRACT,
        check::CHECK_CONTRACT,
        RUN_COMMAND,
        project::MAKE_WORKTREE,
        chats::RENAME_CHAT,
    ] {
        assert!(!standing.iter().any(|name| name == withheld), "{withheld}");
    }
    // What its setup names narrows it further, and widens nothing.
    let only = [
        wiki::WIKI_READ.to_owned(),
        project::PROPOSE_PROJECT.to_owned(),
    ];
    assert_eq!(for_chat(Some(&only), Seat::Standing), [wiki::WIKI_READ]);
}

#[tokio::test]
async fn only_the_standing_thread_shows_the_human_a_chat_by_its_number() {
    assert!(
        for_chat(None, Seat::Standing)
            .iter()
            .any(|name| name == show::SHOW_CHAT)
    );
    for seat in [Seat::Project, Seat::Home] {
        assert!(
            !for_chat(None, seat)
                .iter()
                .any(|name| name == show::SHOW_CHAT)
        );
    }

    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let Some(ChatRequest::ShowChat { chat, answer }) = asked.recv().await else {
            panic!("the window was not asked");
        };
        let _ = answer.send(Err("Nothing was shown".to_owned()));
        chat
    });
    let show = |arguments: Value| {
        let params = json!({ "name": show::SHOW_CHAT, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    // What was not shown is told as an error, not as shown.
    let answered = show(json!({ "chat": 3 })).await;
    assert_eq!(answered["isError"], true);
    assert_eq!(answered["content"][0]["text"], "Nothing was shown");
    assert_eq!(window.await.unwrap(), 3);
    // No number asks nothing.
    let none = show(json!({ "chat": "Cart" })).await;
    assert_eq!(none["isError"], true);
}

#[tokio::test]
async fn only_the_standing_thread_sees_the_human_s_screen_as_text_and_a_picture() {
    use crate::agent::mcp::Sight;

    assert!(
        for_chat(None, Seat::Standing)
            .iter()
            .any(|name| name == show::SEE_SCREEN)
    );
    for seat in [Seat::Project, Seat::Home] {
        assert!(
            !for_chat(None, seat)
                .iter()
                .any(|name| name == show::SEE_SCREEN)
        );
    }

    let (sent, _requests) = unbounded_channel();
    let (chats, mut asked) = unbounded_channel();
    let window = tokio::spawn(async move {
        let mut whats = Vec::new();
        while let Some(ChatRequest::SeeScreen { what, answer }) = asked.recv().await {
            whats.push(what);
            let _ = answer.send(match what {
                Sees::Tab => Ok(Sight {
                    text: "$ make".to_owned(),
                    jpeg: None,
                }),
                Sees::Window => Ok(Sight {
                    text: "The window.".to_owned(),
                    jpeg: Some("anBlZw==".to_owned()),
                }),
            });
        }
        whats
    });
    let see = move |arguments: Value| {
        let params = json!({ "name": show::SEE_SCREEN, "arguments": arguments });
        let (sent, chats) = (sent.clone(), chats.clone());
        async move {
            call(&params, Path::new("/work"), None, false, &sent, &chats)
                .await
                .unwrap()
        }
    };
    let tab = see(json!({})).await;
    assert_eq!(
        tab,
        json!({ "content": [{ "type": "text", "text": "$ make" }], "isError": false })
    );
    assert_eq!(see(json!({ "whole": false })).await, tab);
    let whole = see(json!({ "whole": true })).await;
    assert_eq!(
        whole["content"],
        json!([
            { "type": "text", "text": "The window." },
            { "type": "image", "data": "anBlZw==", "mimeType": "image/jpeg" },
        ])
    );
    // What is neither asks nothing.
    let neither = see(json!({ "whole": "yes" })).await;
    assert_eq!(neither["isError"], true);
    drop(see);
    assert_eq!(window.await.unwrap(), [Sees::Tab, Sees::Tab, Sees::Window]);
}

#[test]
fn only_the_standing_thread_reads_what_is_held_of_the_chats_it_names_or_of_all() {
    assert!(
        for_chat(None, Seat::Standing)
            .iter()
            .any(|name| name == chats::HELD_REPORTS)
    );
    for seat in [Seat::Project, Seat::Home] {
        assert!(
            !for_chat(None, seat)
                .iter()
                .any(|name| name == chats::HELD_REPORTS)
        );
    }

    assert_eq!(chats::held_chats(&json!({})), Ok(None));
    assert_eq!(
        chats::held_chats(&json!({ "chats": [12, 9] })),
        Ok(Some(vec![12, 9]))
    );
    assert!(chats::held_chats(&json!({ "chats": 12 })).is_err());
    assert!(chats::held_chats(&json!({ "chats": ["Look"] })).is_err());
}

#[test]
fn only_the_standing_thread_books_a_wake_at_one_time_for_something() {
    for tool in [chats::WAKE_ME, chats::CANCEL_WAKE] {
        assert!(
            for_chat(None, Seat::Standing)
                .iter()
                .any(|name| name == tool)
        );
        for seat in [Seat::Project, Seat::Home] {
            assert!(!for_chat(None, seat).iter().any(|name| name == tool));
        }
    }

    assert_eq!(
        chats::booking(&json!({"in_minutes": 120, "why": " look at the review "})),
        Ok((When::In(120), "look at the review".to_owned()))
    );
    assert_eq!(
        chats::booking(&json!({"at": "2026-12-03 09:00", "why": "look"})),
        Ok((When::At("2026-12-03 09:00".to_owned()), "look".to_owned()))
    );
    for refused in [
        json!({"in_minutes": 5}),
        json!({"in_minutes": 5, "why": " "}),
        json!({"why": "look"}),
        json!({"in_minutes": 5, "at": "09:00", "why": "look"}),
        json!({"in_minutes": -5, "why": "look"}),
        json!({"in_minutes": "soon", "why": "look"}),
    ] {
        assert!(chats::booking(&refused).is_err(), "{refused}");
    }
}

#[test]
fn only_the_standing_thread_keeps_the_human_s_habits() {
    for tool in [habits::KEEP_HABIT, habits::DROP_HABIT] {
        assert!(
            for_chat(None, Seat::Standing)
                .iter()
                .any(|name| name == tool)
        );
        for seat in [Seat::Project, Seat::Home] {
            assert!(!for_chat(None, seat).iter().any(|name| name == tool));
        }
    }
    // Where it writes what a chat it opens is to do, it is told to
    // keep to them; a project's chat, which is told none, is not.
    let prompt_of = |seat| {
        let tools = tools(None, false, seat);
        let agent = tools
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == subagent::AGENT)
            .unwrap();
        agent["inputSchema"]["properties"]["prompt"]["description"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(prompt_of(Seat::Standing).ends_with(
        "Keep to the human's habits, as Cox tells them with your lines, in what you give \
         here."
    ));
    assert!(!prompt_of(Seat::Project).contains("habits"));
}

#[test]
fn only_the_standing_thread_passes_the_human_s_answers_on_and_only_in_their_words() {
    assert!(
        for_chat(None, Seat::Standing)
            .iter()
            .any(|name| name == chats::ANSWER_CHAT)
    );
    for seat in [Seat::Project, Seat::Home] {
        assert!(
            !for_chat(None, seat)
                .iter()
                .any(|name| name == chats::ANSWER_CHAT)
        );
    }
    let told = chats::answer_chat_tool()["description"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        told.contains("Every answer you pass on must come from the human's own words"),
        "{told}"
    );
    assert!(
        told.contains("never choose an option the human did not state"),
        "{told}"
    );

    // Options go by their numbers, from 1, as they are told.
    let pick = |chosen: &[usize], other: Option<&str>| Picked {
        chosen: chosen.to_vec(),
        other: other.map(str::to_owned),
    };
    let relayed = |arguments: Value| chats::relayed(&arguments).map(|relayed| relayed.gives);
    let of = |answer: Value| {
        let mut arguments = json!({ "chat": 3, "ask": 14, "said": "the second" });
        for (name, value) in answer.as_object().unwrap() {
            arguments[name] = value.clone();
        }
        arguments
    };
    assert_eq!(
        chats::relayed(&of(json!({ "option": 2 }))),
        Ok(Relayed {
            chat: 3,
            ask: 14,
            said: "the second".to_owned(),
            gives: Gives::Option(1),
        })
    );
    assert_eq!(
        relayed(of(json!({ "answers": [
            { "options": [1] },
            { "options": [1, 2], "words": " and Bing " },
            {},
        ] }))),
        Ok(Gives::Picked(vec![
            pick(&[0], None),
            pick(&[0, 1], Some("and Bing")),
            pick(&[], None),
        ]))
    );
    assert_eq!(relayed(of(json!({ "decline": true }))), Ok(Gives::Declined));
    // Not without the human's words, nor with no answer, nor two.
    assert!(relayed(json!({ "chat": 3, "ask": 14, "option": 1 })).is_err());
    assert!(relayed(json!({ "chat": 3, "ask": 14, "said": " ", "option": 1 })).is_err());
    assert!(relayed(of(json!({}))).is_err());
    assert!(relayed(of(json!({ "option": 1, "decline": true }))).is_err());
    assert!(relayed(of(json!({ "option": 0 }))).is_err());
}

#[test]
fn the_standing_thread_is_told_it_reads_every_project_s_chats_and_marks_its_own() {
    let described = |seat, name: &str| {
        tools(None, false, seat)
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap()["description"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    let reads = described(Seat::Standing, chats::READ_CHAT);
    assert!(
        reads.starts_with("Reads what a chat of any of the human's projects talked through"),
        "{reads}"
    );
    let marks = described(Seat::Standing, chats::RESOLVE_CHAT);
    assert!(
        marks.starts_with("Marks a chat you opened with agent done"),
        "{marks}"
    );
    for told in [&reads, &marks] {
        assert!(!told.contains("this project"), "{told}");
    }
    let sends = described(Seat::Standing, subagent::AGENT_CONTINUE);
    assert!(
        sends.contains("It also passes word to a chat you did not open"),
        "{sends}"
    );
    assert!(
        !described(Seat::Project, subagent::AGENT_CONTINUE).contains("passes word"),
        "only the thread sends a chat it did not open a line"
    );
    // A project's chat is told of its own project, as before.
    assert!(
        described(Seat::Project, chats::READ_CHAT)
            .starts_with("Reads what another chat of this project talked through")
    );
    assert!(
        described(Seat::Project, chats::RESOLVE_CHAT)
            .starts_with("Marks another chat of this project done")
    );
}

#[test]
fn only_the_standing_thread_is_offered_a_project_to_run_a_subagent_in() {
    let agent = |seat| {
        tools(None, false, seat)
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == subagent::AGENT)
            .unwrap()
            .clone()
    };
    let required = |tool: &Value| -> Vec<String> {
        serde_json::from_value(tool["inputSchema"]["required"].clone()).unwrap()
    };

    let standing = agent(Seat::Standing);
    let told = standing["description"].as_str().unwrap();
    assert!(
        standing["inputSchema"]["properties"]["project"].is_object(),
        "{standing}"
    );
    assert_eq!(required(&standing), ["description", "prompt", "project"]);
    assert!(
        told.contains("in a chat Cox opens in the project you name as `project`"),
        "{told}"
    );
    assert!(!told.contains("under this one"), "{told}");
    assert!(!told.contains("same folder as this one"), "{told}");

    for seat in [Seat::Project, Seat::Home] {
        let agent = agent(seat);
        assert!(
            agent["inputSchema"]["properties"].get("project").is_none(),
            "{seat:?}"
        );
        assert_eq!(required(&agent), ["description", "prompt"]);
    }
}

#[test]
fn keeps_the_end_of_a_long_output() {
    let output = (0..10_000).fold(String::new(), |output, line| {
        output + &format!("line {line}\n")
    });
    let told = show::told(&Ran {
        output,
        ended: Ended::Signal(2),
    });
    assert!(told.len() < show::OUTPUT_LENGTH + 100, "{}", told.len());
    let (cut, rest) = told.split_once('\n').unwrap();
    let first: usize = rest.lines().next().unwrap()["line ".len()..]
        .parse()
        .unwrap();
    assert_eq!(cut, format!("[the first {first} lines are cut]"));
    assert!(told.ends_with("line 9999\n\n[ended by signal 2]"), "{told}");
}
