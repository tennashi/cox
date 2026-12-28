//! The tools for the chat's project: what the agent proposes of it to the
//! human, as its name, what it is and its icon, or a project to make of a
//! chat in none, and a worktree of one of its directories.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::whereabouts;
use crate::agent::mcp::ChatRequest;
use crate::project::worktrees;

pub(super) const PROPOSE_NAME: &str = "propose_name";
pub(super) const PROPOSE_ABOUT: &str = "propose_about";
pub(super) const PROPOSE_ICON: &str = "propose_icon";
pub(super) const PROPOSE_PROJECT: &str = "propose_project";
pub(super) const MAKE_WORKTREE: &str = "make_worktree";

/// The tool that makes a worktree for the chat, as the agent learns of it.
pub(super) fn make_worktree_tool() -> Value {
    json!(
    {
        "name": MAKE_WORKTREE,
        "description": "Makes a Git worktree of one of the project's directories, to work \
            on a branch apart from the directory's own checkout, and answers where it is: \
            in `worktrees/<directory>/<branch>` in the project's folder, where Cox lists it \
            under its repository for the human. Make worktrees with this, never with `git \
            worktree add` yourself. Cox marks it as this chat's, and takes it away once this \
            chat is done and the worktree holds nothing that is not elsewhere: no change left \
            uncommitted, and its commits merged or pushed. A worktree for a subagent, make \
            with agent's `worktree` instead, so that it works there from the start.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "directory": {
                    "type": "string",
                    "description": "The project's directory whose repository it is of, by \
                        its name in `directories`.",
                },
                "branch": {
                    "type": "string",
                    "description": "The branch it checks out: made from `from`, unless the \
                        repository has one of that name already. With none, its head is \
                        detached at `from`, to look at a commit.",
                },
                "from": {
                    "type": "string",
                    "description": "The commit it starts from, as Git names one, such as \
                        `origin/main`; the remote's default branch unless given.",
                },
            },
            "required": ["directory"],
        },
    })
}

/// What `arguments` ask a worktree to be made of, as `make_worktree` and
/// agent's `worktree` take it.
pub(super) fn asked_worktree(arguments: &Value) -> Result<worktrees::Asked, String> {
    let text = |key: &str| -> Result<Option<String>, String> {
        match arguments.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(format!("`{key}` is not a string")),
        }
    };
    Ok(worktrees::Asked {
        directory: text("directory")?
            .ok_or("no `directory`: name the project's directory the worktree is of")?,
        branch: text("branch")?,
        from: text("from")?,
    })
}

/// Makes a worktree, as `asked` says, of a directory of the project the
/// chat is in, for the chat, and answers where it is.
async fn make_worktree_for(
    asked: worktrees::Asked,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<PathBuf, String> {
    let whereabouts = whereabouts(chats).await?;
    let project = whereabouts
        .folder
        .ok_or("this chat is in no project, so it has no directories to make a worktree of")?;
    let chat = whereabouts.kept.and_then(|kept| kept.parse::<i64>().ok());
    tokio::task::spawn_blocking(move || worktrees::make(&project, &asked, chat))
        .await
        .map_err(|error| format!("the worktree is not made: {error}"))?
}

/// Makes the worktree `arguments` ask for, and tells the agent where.
pub(super) async fn make_worktree(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let asked = asked_worktree(arguments)?;
    let label = asked
        .branch
        .clone()
        .unwrap_or_else(|| "a detached head".to_owned());
    let folder = make_worktree_for(asked, chats).await?;
    Ok(format!(
        "Made a worktree on {label} at {}. Work there, giving its path, as `git -C` or a \
         `cd` in each command. Cox takes it away once this chat is done and it holds \
         nothing that is not elsewhere.",
        folder.display()
    ))
}

/// The tool that proposes a name for the chat's project, as the agent
/// learns of it.
pub(super) fn propose_name_tool() -> Value {
    json!(
    {
        "name": PROPOSE_NAME,
        "description": "Proposes a name for this chat's project to the human, which is the \
            name of the project's folder too. A project made with no name starts as \
            `untitled-1`, for you and the human to work out what it is to be: once that \
            is clear, propose a short name for it, as a folder is named, with no / in it nor \
            a . first. The human sees it on a card in the conversation, and renames the \
            project to it or lets it be; it is not the project's name until they do. \
            Renaming the project moves its folder, so this chat stops, and goes on there \
            from the human's next line. It answers at once, with the project's name now.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The name, as the project's folder is to be named.",
                },
                "why": {
                    "type": "string",
                    "description": "Why this name, in a sentence, for the human to weigh it.",
                },
            },
            "required": ["name"],
        },
    })
}

/// The tool that proposes an icon for the chat's project, as the agent
/// learns of it.
pub(super) fn propose_icon_tool() -> Value {
    json!(
    {
        "name": PROPOSE_ICON,
        "description": "Proposes an icon for this chat's project to the human: the picture \
            the rail of Cox's window draws for the project, in place of a folder, small and \
            square. Give a picture in a file, as PNG, JPEG, GIF or WebP, or an SVG: when the \
            project is an app with an icon of its own, as one you made for it, give that \
            same file, its SVG or its largest PNG, so that the project looks as the app \
            does; else the project's logo, or one you draw for it as an SVG and write to a \
            file of your scratch. A picture that is not square is cropped to a square at its \
            middle, and an SVG is drawn as large as fits, so draw one square, with no text \
            too small to read at the rail's size. The human sees the icon on a card in the \
            conversation, and sets it, in place of the one the project has, or lets it be; \
            it is not the project's icon until they do. It answers at once, with whether \
            the project has an icon now.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The picture to make the icon of: a path from the chat's \
                        folder, or an absolute one.",
                },
                "why": {
                    "type": "string",
                    "description": "Why this icon, in a sentence, for the human to weigh it.",
                },
            },
            "required": ["path"],
        },
    })
}

/// The tool that proposes what the chat's project is, as the agent learns
/// of it.
pub(super) fn propose_about_tool() -> Value {
    json!(
    {
        "name": PROPOSE_ABOUT,
        "description": "Proposes to the human what this chat's project is, in a sentence \
            or two: what it makes, and for whom or to what end, as a newcomer to it would \
            need to hear first. Each chat's agent in the project is told it as its session \
            starts, ahead of the project's instructions, so say what lasts, not the work \
            of this chat. Use it once you and the human have worked out what the project \
            is to be, or when what it is has changed from what you were told. The human \
            sees it on a card in the conversation, and sets it as it is or lets it be; it \
            is not what the project is until they do. It answers at once, with what the \
            project is now, if it says.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "about": {
                    "type": "string",
                    "description": "What the project is, in a sentence or two.",
                },
                "why": {
                    "type": "string",
                    "description": "Why this, in a sentence, for the human to weigh it.",
                },
            },
            "required": ["about"],
        },
    })
}

/// The tool that proposes a project to make of a chat in none, as the
/// agent learns of it.
pub(super) fn propose_project_tool() -> Value {
    json!(
    {
        "name": PROPOSE_PROJECT,
        "description": "Proposes to the human a project to make of this chat, which is \
            in no project: once you and the human have agreed what the work is to be, \
            propose a short name for it, as a folder is named, with no / in it nor a . \
            first. The human sees it on a card in the conversation, and makes the project \
            or lets it be: made, the project is a folder of that name in Cox's home, and \
            this chat moves into it with the chat it was opened under, if any, and the \
            chats opened under those, each stopping, to go on there, with the conversation \
            so far, from the human's next line. It answers at once, with where the project \
            is to be.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The project's name, as its folder is to be named.",
                },
                "why": {
                    "type": "string",
                    "description": "Why this project, in a sentence, for the human to weigh it.",
                },
            },
            "required": ["name"],
        },
    })
}

/// Why the agent proposes what `arguments` propose, if it said.
fn why(arguments: &Value) -> Result<Option<String>, String> {
    match arguments.get("why") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(why)) => Ok(Some(why.clone())),
        Some(_) => Err("`why` is not a string".to_owned()),
    }
}

/// Asks the window to show the human the name `arguments` propose for the
/// chat's project, and tells the agent the project's name now.
pub(super) async fn propose_name(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let name = arguments
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("no name: give the name to propose as `name`")?
        .to_owned();
    let why = why(arguments)?;
    let (answer, now) = oneshot::channel();
    chats
        .send(ChatRequest::ProposeName { name, why, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    let now = now
        .await
        .map_err(|_| "the chat closed before it showed the name".to_owned())??;
    Ok(format!(
        "The name is on a card in the conversation, for the human to rename the project to \
         or let be; it is not the project's name until they do. The project's name now: {now}"
    ))
}

/// Makes the icon of the picture `arguments` name, in `cwd`, asks the
/// window to show it to the human, proposed for the chat's project, and
/// tells the agent whether the project has an icon now.
pub(super) async fn propose_icon(
    arguments: &Value,
    cwd: &Path,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .ok_or("no path: give the picture to make the icon of as `path`")?
        .to_owned();
    let why = why(arguments)?;
    let from = cwd.join(&path);
    // Drawing an SVG loads the system's fonts, which takes a while.
    let file = tokio::task::spawn_blocking(move || crate::project::project_icon::propose(&from))
        .await
        .map_err(|_| "the icon was not made".to_owned())??;
    let (answer, now) = oneshot::channel();
    chats
        .send(ChatRequest::ProposeIcon {
            file,
            from: path,
            why,
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    let has = now
        .await
        .map_err(|_| "the chat closed before it showed the icon".to_owned())??;
    let now = if has {
        "The project has an icon now, which this one would replace."
    } else {
        "The project has no icon now, so the rail draws it as a folder."
    };
    Ok(format!(
        "The icon is on a card in the conversation, for the human to set or let be; it is not \
         the project's icon until they do. {now}"
    ))
}

/// Asks the window to show the human what `arguments` propose the chat's
/// project is, and tells the agent what it is now.
pub(super) async fn propose_about(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let about = arguments
        .get("about")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|about| !about.is_empty())
        .ok_or("nothing to propose: give what the project is as `about`")?
        .to_owned();
    let why = why(arguments)?;
    let (answer, now) = oneshot::channel();
    chats
        .send(ChatRequest::ProposeAbout { about, why, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    let now = now
        .await
        .map_err(|_| "the chat closed before it showed what the project is".to_owned())??;
    let mut told = "It is on a card in the conversation, for the human to set or let be; it is \
                    not what the project is until they do."
        .to_owned();
    match now {
        Some(now) => {
            told.push_str(" What the project is now: ");
            told.push_str(&now);
        }
        None => told.push_str(" The project says nothing of what it is now."),
    }
    Ok(told)
}

/// Asks the window to show the human the project `arguments` propose to
/// make of the chat, and tells the agent where it is to be.
pub(super) async fn propose_project(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let name = arguments
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("no name: give the project's name as `name`")?
        .to_owned();
    let why = why(arguments)?;
    let (answer, made) = oneshot::channel();
    chats
        .send(ChatRequest::ProposeProject { name, why, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    let folder = made
        .await
        .map_err(|_| "the chat closed before it showed the project".to_owned())??;
    Ok(format!(
        "The project is on a card in the conversation, for the human to make or let be; this \
         chat is in no project until they make it. Made, it is in {}.",
        folder.display()
    ))
}
