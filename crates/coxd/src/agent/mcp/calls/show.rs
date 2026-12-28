//! The tools that show the human something and read what they see: a file,
//! what changed, a page or a command on the chat's stage, a picture in the
//! conversation, a chat in the window, and what the window shows now.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use cox_core::tabs::Lines;
use cox_git::changes::Diff;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::ask;
use crate::agent::mcp::{
    ChatRequest, Ended, PageSaid, Ran, Sees, ToolRequest, answered, answered_with_image,
};

pub(super) const SHOW_MARKDOWN: &str = "show_markdown";
pub(super) const SHOW_FILE: &str = "show_file";
pub(super) const SHOW_CHANGES: &str = "show_changes";
pub(super) const SHOW_MEDIA: &str = "show_media";
pub(crate) const RUN_COMMAND: &str = "run_command";
pub(super) const SHOW_CHAT: &str = "show_chat";
pub(super) const SEE_SCREEN: &str = "see_screen";
pub(super) const SHOW_PAGE: &str = "show_page";

/// The most files the agent is told of, of those that changed.
const FILES_TOLD: usize = 50;

/// The most of a command's output the agent gets: the end of it, where a
/// build or a test run says how it went.
pub(super) const OUTPUT_LENGTH: usize = 30_000;

/// The tool that shows the human a Markdown file, as the agent learns of
/// it.
pub(super) fn show_markdown_tool() -> Value {
    json!({
        "name": SHOW_MARKDOWN,
        "description": "Shows the human a Markdown file, drawn as Markdown, on a tab of the \
            stage beside the conversation, where they read it while you talk. Use it for \
            what the human should read, such as a plan or notes you wrote. The tab follows \
            the file as it changes, so there is no need to show a file again after you \
            change it. A file shown already comes back to the front.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The file, absolute or from the working directory.",
                },
            },
            "required": ["path"],
        },
    })
}

/// The tool that shows the human a file as it is written, as the agent
/// learns of it.
pub(super) fn show_file_tool() -> Value {
    json!(
    {
        "name": SHOW_FILE,
        "description": "Shows the human a file as it is written, such as code, on a tab of \
            the stage beside the conversation, at the lines you name, which the tab marks \
            and scrolls to. Use it to point the human at the code you talk about, rather \
            than quoting it. The tab follows the file as it changes. A file shown already \
            comes back to the front, at the lines named now. For a plan or notes the human \
            should read as Markdown, use show_markdown instead.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The file, absolute or from the working directory.",
                },
                "first_line": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The first line to show, counted from 1.",
                },
                "last_line": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The last line to show, counted from 1: the first line \
                        unless given.",
                },
            },
            "required": ["path"],
        },
    })
}

/// The tool that runs a command where the human watches it, as the agent
/// learns of it.
pub(super) fn run_command_tool() -> Value {
    json!(
    {
        "name": RUN_COMMAND,
        "description": "Runs a shell command in a terminal on the stage beside the \
            conversation, where the human watches it run, and can type into it. Use it for \
            the commands the human should see, such as builds and tests. It runs in the \
            working directory with the human's shell (`$SHELL -c`), afresh each time, so a \
            `cd` does not carry over to the next. It waits until the command ends, and \
            answers what the terminal shows, cut to the end when long, and the exit code. \
            A command that waits for input waits for the human; one that never ends, such \
            as a server, holds you until the human stops it. While Cox's window is not \
            open, as for a chat on a schedule, it runs where no one sees it, so nothing \
            answers what it asks.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The command, as the shell reads it.",
                },
            },
            "required": ["command"],
        },
    })
}

/// The tool that shows what changed, as the agent learns of it.
pub(super) fn show_changes_tool() -> Value {
    json!(
    {
        "name": SHOW_CHANGES,
        "description": "Shows the human what changed in the files of a Git repository, \
            or of each repository among a project's directories, \
            file by file and line by line, on a tab of the stage beside the conversation, \
            where a click on a line opens the file there: what changed since the last \
            commit, with the files Git does not track yet. Use it to show the human what you made, before you talk \
            it through. The tab follows the files as they change. \
            Answers the files that changed, and how many lines each gained and lost.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "folder": {
                    "type": "string",
                    "description": "A folder of the repository, or a project's folder, \
                        absolute or from the working directory, such as a worktree's: the \
                        working directory unless given.",
                },
            },
        },
    })
}

/// The tool that shows the human a page on the stage, to stay for them,
/// as the agent learns of it: with `pages`, the folder Cox hosts, where
/// the agent makes a page of files.
pub(super) fn show_page_tool(pages: &Path) -> Value {
    let page = format!(
        "The page: an HTML file, or a folder with an `index.html`, in {pages}, which Cox \
         hosts at http://127.0.0.1: make each page there with all it loads, in a folder of \
         its own, as {pages}/<project>/<what it is>/, and give its path, or its `file://` \
         address. A file anywhere else is not shown. Or an `http://` or `https://` address, \
         as that of a server you run.",
        pages = pages.display()
    );
    json!(
    {
        "name": SHOW_PAGE,
        "description": "Shows the human a page on a tab of the stage beside the conversation, \
            for them to look at and try: a mock, a preview, or what you built, once it is \
            ready for them. The tab is this chat's, and stays for the human after your turn \
            ends: Cox does not mark this chat done by itself from then on, as it does a \
            subagent's whose report was heard, so the human, or the agent that opened this \
            chat, with resolve_chat, marks it done once they have seen the page, which \
            closes the tab. Say in your reply that the page waits for them, by the title of \
            its tab. A page shown already is loaded again, on its tab. The pages you open \
            with your browser tools to check your own work are not shown this way: they \
            close once this chat is marked done, which Cox does by itself. For a picture \
            or a recording of what you made, use show_media instead. You put no page on \
            the human's phone: the human turns the tab on in the phone's Stage list, to \
            touch there a page Cox hosts or one served on this Mac's own address.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "page": { "type": "string", "description": page },
            },
            "required": ["page"],
        },
    })
}

/// The page `said` names for the stage to show: an `http://` or
/// `https://` address as it is, or the file a `file://` address or a
/// path from `cwd` names, which the daemon finds the address of.
fn page_said(said: &str, cwd: &Path) -> Result<PageSaid, String> {
    let Some(address) = url::Url::parse(said).ok().filter(|_| said.contains("://")) else {
        return Ok(PageSaid::File {
            path: cwd.join(said),
            after: String::new(),
        });
    };
    match address.scheme() {
        "http" | "https" => Ok(PageSaid::Address(address.into())),
        "file" => Ok(PageSaid::File {
            path: address
                .to_file_path()
                .map_err(|()| format!("{said} names no file on this Mac"))?,
            after: address[url::Position::AfterPath..].to_owned(),
        }),
        scheme => Err(format!(
            "{said} is no page the stage shows the human this way: give a file, or an \
             address of `file://`, `http://` or `https://`, not of `{scheme}://`"
        )),
    }
}

/// Asks the daemon to show the human the page `arguments` name on the
/// stage, and tells the agent that it stays for them.
pub(super) async fn show_page(
    arguments: &Value,
    cwd: &Path,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let page = arguments
        .get("page")
        .and_then(Value::as_str)
        .ok_or("no page: give the page to show as `page`")?;
    let page = page_said(page, cwd)?;
    let (answer, shown) = oneshot::channel();
    chats
        .send(ChatRequest::ShowPage { page, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    let url = shown
        .await
        .map_err(|_| "the chat closed before the page was shown".to_owned())??;
    Ok(format!(
        "{url} is on a tab of the stage, for the human to look at. The tab stays for them: Cox \
         does not mark this chat done by itself from now on. The human marks it done once \
         they have seen the page, or the agent that opened this chat does, with resolve_chat, \
         which closes the tab. Tell the human the title of the tab. The human can put it on \
         their phone themselves, from the phone's Stage list."
    ))
}

/// The tool that shows the human a picture or a video in the
/// conversation, as the agent learns of it.
pub(super) fn show_media_tool() -> Value {
    json!(
    {
        "name": SHOW_MEDIA,
        "description": "Shows the human a picture or a video in the conversation, as a \
            screenshot or a screen recording of what you made, for them to see what it \
            does without reading the code, on the Mac or on their phone. Take it first, \
            with the tools you have, and give its file: PNG, JPEG, GIF or WebP, or MP4, \
            MOV or WebM, of 100 MB at most. Cox keeps a copy, so the conversation shows it \
            as it was.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The file, absolute or from the working directory.",
                },
                "caption": {
                    "type": "string",
                    "description": "What it shows, in a line, for the human to read under it.",
                },
            },
            "required": ["path"],
        },
    })
}

/// The tool that shows the human a chat in their window, as the standing
/// thread's agent, which alone gets it, learns of it.
pub(super) fn show_chat_tool() -> Value {
    json!(
    {
        "name": SHOW_CHAT,
        "description": "Shows the human a chat of any project in their window: the window \
            goes to the chat's project and opens the chat there, as if they had chosen it \
            in the list, so that they need not look for it, and your conversation with \
            them stays open beside it. Call it in a turn a line of the human's started, \
            once you opened a chat for that line with agent, or passed word of it to a \
            chat with agent_continue, and when you tell them of a chat that asks them \
            something they would rather answer in the chat itself. Cox moves the human's \
            window only while they talk to you in it: nothing is shown in a turn Cox \
            started, as a wake or a report, nor when their last line came from their \
            phone, nor when they put your conversation away in the window, and the answer \
            says so. Name the chat to them by its title and its project then, as you do \
            anyway.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "chat": {
                    "type": "integer",
                    "description": "The chat's number, as the projects' chats were told you, \
                        or as agent answered it.",
                },
            },
            "required": ["chat"],
        },
    })
}

/// The tool that tells what the human has open in Cox's window, as the
/// standing thread's agent, which alone gets it, learns of it.
pub(super) fn see_screen_tool() -> Value {
    json!(
    {
        "name": SEE_SCREEN,
        "description": "Shows you what the human has open in Cox's window on the Mac now: \
            the project chosen, the chat shown, what is open over the window, and what the \
            tab shown on the stage shows. Use it when the human speaks of what is on their \
            screen, as \"this page\", \"the map I have open\" or \"this looks broken\", \
            before you ask them what they mean. A page, a map, and a window or a device \
            mirrored come as a picture; a terminal as its last lines; a file, a Markdown \
            file and what changed as text. With `whole` true, it answers a picture of the \
            whole window instead, as the human sees it, for what is on no tab: a \
            conversation, the lists, the settings. It only reads: nothing is opened, \
            clicked or typed in the window, and the human sees nothing of the call. With \
            no window open, as when the human writes from their phone, it says so.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "whole": {
                    "type": "boolean",
                    "description": "True for a picture of the whole window; left out or \
                        false for what the tab shown on the stage shows.",
                },
            },
        },
    })
}

/// Reads the file `arguments` names, and asks the chat to show it.
pub(super) fn show_markdown(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .ok_or("no path: give the file to show as `path`")?;
    let path = cwd.join(path);
    let read = fs::canonicalize(&path).and_then(|path| Ok((fs::read_to_string(&path)?, path)));
    let (text, path) = read.map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let shown = format!("{} is on the stage, for the human to read.", path.display());
    ask(requests, ToolRequest::ShowMarkdown { path, text })?;
    Ok(shown)
}

/// Reads the file `arguments` names, and asks the chat to show it at the
/// lines they name.
pub(super) fn show_file(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .ok_or("no path: give the file to show as `path`")?;
    let line = |name: &str| match arguments.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(line) => line
            .as_u64()
            .and_then(|line| usize::try_from(line).ok())
            .filter(|&line| line > 0)
            .map(Some)
            .ok_or(format!("{name} is to be a line number, from 1")),
    };
    let lines = match (line("first_line")?, line("last_line")?) {
        (Some(first), last) => Some(Lines {
            first,
            last: last.unwrap_or(first),
        }),
        (None, Some(_)) => return Err("last_line needs a first_line".to_owned()),
        (None, None) => None,
    };
    let path = cwd.join(path);
    let read = fs::canonicalize(&path).and_then(|path| Ok((fs::read_to_string(&path)?, path)));
    let (text, path) = read.map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let count = text.split('\n').count();
    let lines = match lines {
        Some(lines) if lines.last < lines.first => {
            return Err("last_line comes before first_line".to_owned());
        }
        Some(lines) if lines.first > count => {
            return Err(format!("{} has {count} lines", path.display()));
        }
        Some(lines) => Some(Lines {
            last: lines.last.min(count),
            ..lines
        }),
        None => None,
    };
    let shown = match lines {
        Some(lines) => format!(
            "{} is on the stage at lines {}-{}, for the human to read.",
            path.display(),
            lines.first,
            lines.last,
        ),
        None => format!("{} is on the stage, for the human to read.", path.display()),
    };
    ask(requests, ToolRequest::ShowFile { path, text, lines })?;
    Ok(shown)
}

/// Asks the chat to show what changed in the repositories of the folder
/// `arguments` name (see [`crate::project::repositories::of`]), and
/// answers what changed in each.
pub(super) fn show_changes(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let folder = match arguments.get("folder") {
        None | Some(Value::Null) => cwd.to_owned(),
        Some(folder) => cwd.join(
            folder
                .as_str()
                .ok_or("folder is to be a path, as a string")?,
        ),
    };
    let folder = fs::canonicalize(&folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
    let read = crate::project::repositories::read(&folder, &[], &[], cwd, &|_| None);
    if !read.iter().any(|repository| repository.read.is_ok()) {
        let error = read
            .into_iter()
            .find_map(|repository| repository.read.err())
            .unwrap_or_default();
        return Err(format!(
            "cannot tell what changed in {}: {error}",
            folder.display()
        ));
    }
    ask(requests, ToolRequest::ShowChanges { folder })?;
    Ok(read
        .iter()
        .map(|repository| match &repository.read {
            Ok(diff) => told_changes(diff),
            Err(error) => format!(
                "Cannot tell what changed in {}: {error}",
                repository.name.as_deref().unwrap_or("the folder")
            ),
        })
        .collect::<Vec<_>>()
        .join("\n\n"))
}

/// What changed in `diff`, as the agent is told it.
fn told_changes(diff: &Diff) -> String {
    let top = diff.top.display();
    if diff.files.is_empty() {
        return format!(
            "Nothing changed in {top} {}; the stage shows so.",
            diff.since.said()
        );
    }
    let (added, removed) = diff.counts();
    let files = match diff.files.len() {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    let mut told = format!(
        "What changed in {top} {} is on the stage, for the human to read: {files}, +{added} \
         -{removed}.",
        diff.since.said(),
    );
    for file in diff.files.iter().take(FILES_TOLD) {
        let _ = write!(told, "\n{} {}", file.how.letter(), file.path.display());
        if let Some(was) = &file.was {
            let _ = write!(told, " (was {})", was.display());
        }
        if file.binary {
            told.push_str(" binary");
        } else {
            let _ = write!(told, " +{} -{}", file.added, file.removed);
        }
    }
    if diff.files.len() > FILES_TOLD {
        let _ = write!(told, "\n... and {} more", diff.files.len() - FILES_TOLD);
    }
    told
}

/// Asks the chat to run the command `arguments` holds, and waits for it to
/// end: answers what it printed and how it ended, an error unless it
/// exited with 0.
pub(super) async fn run_command(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let command = arguments
        .get("command")
        .and_then(Value::as_str)
        .filter(|command| !command.trim().is_empty())
        .ok_or("no command: give the command to run as `command`")?;
    let (answer, ran) = oneshot::channel();
    ask(
        requests,
        ToolRequest::RunCommand {
            command: command.to_owned(),
            cwd: cwd.to_owned(),
            answer,
            asks_human: false,
        },
    )?;
    let ran = ran
        .await
        .map_err(|_| "the chat closed while the command ran".to_owned())??;
    let told = told(&ran);
    if ran.ended == Ended::Exited(0) {
        Ok(told)
    } else {
        Err(told)
    }
}

/// Keeps the picture or the video `arguments` name, and asks the chat to
/// show it in the conversation.
pub(super) async fn show_media(
    arguments: &Value,
    cwd: &Path,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .ok_or("no path: give the picture or video to show as `path`")?;
    let caption = match arguments.get("caption") {
        None | Some(Value::Null) => None,
        Some(Value::String(caption)) => Some(caption.clone()),
        Some(_) => return Err("`caption` is not a string".to_owned()),
    };
    let from = cwd.join(path);
    let shown = crate::kept::media::keep(&from, None)?;
    let (answer, done) = oneshot::channel();
    chats
        .send(ChatRequest::ShowMedia {
            shown,
            from: path.to_owned(),
            caption,
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    done.await
        .map_err(|_| "the chat closed before it showed it".to_owned())?;
    Ok(format!(
        "{} is in the conversation, for the human to see.",
        from.display()
    ))
}

/// Asks the window to show the human the chat `arguments` name, and
/// tells the agent what was shown.
pub(super) async fn show_chat(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let chat = arguments
        .get("chat")
        .and_then(Value::as_i64)
        .ok_or("no chat: give the chat's number as `chat`")?;
    let (answer, shown) = oneshot::channel();
    chats
        .send(ChatRequest::ShowChat { chat, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    shown
        .await
        .map_err(|_| "the chat closed before it showed the other".to_owned())?
}

/// Asks the window what the human has open in it, of the tab shown or,
/// as `arguments` say, of the whole window, and answers the agent what
/// it shows, with a picture of it if there is one.
pub(super) async fn see_screen(arguments: &Value, chats: &UnboundedSender<ChatRequest>) -> Value {
    let what = match arguments.get("whole") {
        None | Some(Value::Null | Value::Bool(false)) => Sees::Tab,
        Some(Value::Bool(true)) => Sees::Window,
        Some(_) => return answered("`whole` is true or false", true),
    };
    let (answer, seen) = oneshot::channel();
    if chats.send(ChatRequest::SeeScreen { what, answer }).is_err() {
        return answered("the chat has closed", true);
    }
    match seen.await {
        Ok(Ok(sight)) => answered_with_image(
            &sight.text,
            sight.jpeg.as_deref().map(|jpeg| (jpeg, "image/jpeg")),
        ),
        Ok(Err(why)) => answered(&why, true),
        Err(_) => answered("the chat closed before it saw the screen", true),
    }
}

/// What the agent is told of a command that ran: its output, or the end
/// of it, and how it ended.
pub(super) fn told(ran: &Ran) -> String {
    let output = ran.output.trim_end();
    let output = match output.char_indices().rev().nth(OUTPUT_LENGTH - 1) {
        // Cut at a line, past the cut.
        Some((cut, _)) => {
            let kept = &output[cut..];
            let kept = kept.split_once('\n').map_or(kept, |(_, rest)| rest);
            let cut = output[..output.len() - kept.len()].lines().count();
            format!("[the first {cut} lines are cut]\n{kept}")
        }
        None => output.to_owned(),
    };
    if output.is_empty() {
        format!("[no output, {}]", ran.ended)
    } else {
        format!("{output}\n\n[{}]", ran.ended)
    }
}
