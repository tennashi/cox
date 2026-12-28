//! The tools of Cox's MCP server: what the agent learns of them, and what
//! each does when called, through what it asks of the chat as a
//! [`ToolRequest`], or of the window as a [`ChatRequest`].

use std::path::Path;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::agent::mcp::{
    ASKS, Answered, ChatRequest, INVALID_PARAMS, ToolRequest, Whereabouts, answered,
    answered_with_picture,
};
use crate::agent::setup::Seat;

mod android;
mod chats;
mod check;
mod contract;
pub(super) mod guest;
mod habits;
mod mac;
mod map;
mod project;
mod raw;
mod show;
mod subagent;
mod trace;
mod wiki;

pub use self::map::draft::draft_map_in_shell;
pub(crate) use self::show::RUN_COMMAND;

/// The tools, as the agent learns of them: those named in `only`, or all
/// of them, `agent` in the place of the agent's own tools for subagents,
/// as `replaces_agent` says, and as a chat that sits where `seat` says
/// runs one: the standing thread, in a project it names.
pub(super) fn tools(only: Option<&[String]>, replaces_agent: bool, seat: Seat) -> Value {
    let mut tools = all_tools();
    if let Some(tools) = tools.as_array_mut() {
        for tool in tools.iter_mut() {
            if seat == Seat::Standing {
                of_the_standing_thread(tool);
            }
            if replaces_agent && tool["name"] == subagent::AGENT {
                subagent::in_place_of_agent(tool);
            }
        }
        tools.extend(android::tools());
        // Only a Mac has the windows of other apps to show.
        if cfg!(target_os = "macos") {
            tools.extend(mac::tools());
        }
    }
    if let Some(only) = only
        && let Some(tools) = tools.as_array_mut()
    {
        tools.retain(|tool| {
            tool.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| only.iter().any(|only| only == name))
        });
    }
    tools
}

/// Makes `tool` the standing thread's, where it says of a chat's project
/// what does not hold of the thread, which is in none: it opens chats in
/// the project it names, reads every chat of every project and sends
/// each a line, and marks done only those it opened.
fn of_the_standing_thread(tool: &mut Value) {
    match tool["name"].as_str() {
        Some(subagent::AGENT) => subagent::in_a_project(tool),
        Some(subagent::AGENT_CONTINUE) => subagent::to_any_chat(tool),
        Some(chats::READ_CHAT) => chats::of_any_project(tool),
        Some(chats::RESOLVE_CHAT) => chats::of_those_opened(tool),
        _ => {}
    }
}

/// The prompts, as the agent's client lists them, as slash commands.
pub(super) fn prompts() -> Value {
    json!([map::prompt(), map::draft::prompt(), contract::prompt()])
}

/// The prompt `params`, those of `prompts/get`, name, with its arguments
/// filled in, for a chat that works in `cwd`.
pub(super) fn prompt(params: &Value, cwd: &Path) -> Answered {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    match name {
        map::MAKE_MAP => map::make_map(arguments, cwd),
        map::draft::DRAFT_MAP => map::draft::asked(arguments, cwd),
        contract::MAKE_CONTRACT => contract::make_contract(arguments),
        _ => Err(format!("no prompt {name}")),
    }
    .map_err(|why| (INVALID_PARAMS, why))
}

/// What a prompt's `arguments` give as `name`, without the spaces around
/// it, or `otherwise` when they give none or an empty one.
///
/// # Errors
///
/// When what they give is not text.
fn argument<'a>(arguments: &'a Value, name: &str, otherwise: &'a str) -> Result<&'a str, String> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(otherwise),
        Some(Value::String(given)) if given.trim().is_empty() => Ok(otherwise),
        Some(Value::String(given)) => Ok(given.trim()),
        Some(_) => Err(format!("{name} is to be a string")),
    }
}

/// What the standing thread's agent gets of Cox's own tools: opening
/// chats and hearing them, reading and marking done the chats it sees,
/// passing the human's answers on to those that ask them, showing the
/// human a chat in their window, booking its own next wake, keeping the
/// human's habits, seeing what the human has open in their window, the
/// wikis, what research keeps, and serving a page to
/// the human's phone as they ask, which it stops itself, as it is never
/// marked done. A list of what it
/// gets, not of what it does not: it runs with no human there, and a tool
/// Cox adds later is not its until it is put here. So it gets nothing
/// that shows on a stage or runs in the window's terminal, and nothing
/// that proposes
/// of a project or makes one of the chat, which would move it into one.
const STANDING_TOOLS: &[&str] = &[
    subagent::AGENT,
    subagent::AGENT_REPORT,
    subagent::AGENT_CONTINUE,
    subagent::AGENT_STOP,
    chats::READ_CHAT,
    chats::ANSWER_CHAT,
    show::SHOW_CHAT,
    chats::RESOLVE_CHAT,
    chats::WAKE_ME,
    chats::CANCEL_WAKE,
    chats::HELD_REPORTS,
    show::SEE_SCREEN,
    habits::KEEP_HABIT,
    habits::DROP_HABIT,
    wiki::WIKI_SEARCH,
    wiki::WIKI_READ,
    wiki::WIKI_WRITE,
    raw::RAW_KEEP,
    raw::RAW_SEARCH,
    raw::RAW_READ,
];

/// The names of the tools a chat gets, where it sits, as `seat` says:
/// of those named in `only`, or of all of them, a chat of a project gets
/// all but the one that proposes a project to make of the chat and those
/// that pass the human's answers on, show them a chat, book a wake,
/// see the human's screen and keep the human's habits, which are the
/// standing thread's; a chat in
/// none, all but those and the ones that propose a
/// name for the chat's project, what it is and its icon, and the one that
/// reads the project's other chats; and the standing thread, only
/// [`STANDING_TOOLS`].
pub(super) fn for_chat(only: Option<&[String]>, seat: Seat) -> Vec<String> {
    let gets = |name: &str| match seat {
        Seat::Project => ![
            project::PROPOSE_PROJECT,
            chats::ANSWER_CHAT,
            show::SHOW_CHAT,
            chats::WAKE_ME,
            chats::CANCEL_WAKE,
            chats::HELD_REPORTS,
            show::SEE_SCREEN,
            habits::KEEP_HABIT,
            habits::DROP_HABIT,
        ]
        .contains(&name),
        Seat::Home => ![
            project::PROPOSE_NAME,
            project::PROPOSE_ABOUT,
            project::PROPOSE_ICON,
            chats::READ_CHAT,
            chats::ANSWER_CHAT,
            show::SHOW_CHAT,
            chats::WAKE_ME,
            chats::CANCEL_WAKE,
            chats::HELD_REPORTS,
            show::SEE_SCREEN,
            habits::KEEP_HABIT,
            habits::DROP_HABIT,
        ]
        .contains(&name),
        Seat::Standing => STANDING_TOOLS.contains(&name),
    };
    tools(only, false, seat)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool.get("name")?.as_str())
        .filter(|name| gets(name))
        .map(str::to_owned)
        .collect()
}

/// Every tool, as the agent learns of it.
fn all_tools() -> Value {
    let mut tools = json!([
        show::show_markdown_tool(),
        show::show_file_tool(),
        show::show_changes_tool(),
        map::tool(),
        map::draft::tool(),
        trace::tool(),
        contract::tool(),
        check::tool(),
        show::run_command_tool(),
        subagent::agent_tool(),
        subagent::agent_report_tool(),
        subagent::agent_continue_tool(),
        subagent::agent_stop_tool(),
        chats::read_chat_tool(),
        chats::answer_chat_tool(),
        show::show_chat_tool(),
        chats::wake_me_tool(),
        chats::cancel_wake_tool(),
        chats::held_reports_tool(),
        show::see_screen_tool(),
        chats::resolve_chat_tool(),
        chats::rename_chat_tool(),
        show::show_media_tool(),
        project::propose_name_tool(),
        project::propose_about_tool(),
        project::propose_icon_tool(),
        project::propose_project_tool(),
    ]);
    if let Some(all) = tools.as_array_mut() {
        all.extend([
            project::make_worktree_tool(),
            show::show_page_tool(&crate::settings::pages()),
        ]);
        all.extend(habits::tools());
        all.extend(wiki::wiki_tools());
        all.extend(raw::raw_tools());
    }
    tools
}

/// Calls the tool `params` names, for a chat that hands its work off, or
/// not, as `hands_off` says, and answers what it did, or the error the
/// agent made in calling it.
pub(super) async fn call(
    params: &Value,
    cwd: &Path,
    only: Option<&[String]>,
    hands_off: bool,
    requests: &UnboundedSender<ToolRequest>,
    chats: &UnboundedSender<ChatRequest>,
) -> Answered {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    // A tool the chat's agent does not get is no tool to it.
    if only.is_some_and(|only| !only.iter().any(|only| only == name)) {
        return Err((INVALID_PARAMS, format!("no tool {name}")));
    }
    let seen = if mac::NAMES.contains(&name) {
        Some(mac::call(name, arguments, requests).await)
    } else if android::NAMES.contains(&name) {
        Some(android::call(name, arguments, requests).await)
    } else {
        None
    };
    if let Some(seen) = seen {
        return Ok(match seen {
            Ok(seen) => answered_with_picture(&seen.text, seen.png.as_deref()),
            Err(text) => answered(&text, true),
        });
    }
    if name == show::SEE_SCREEN {
        return Ok(show::see_screen(arguments, chats).await);
    }
    let done = match name {
        show::SHOW_MARKDOWN => show::show_markdown(arguments, cwd, requests),
        show::SHOW_FILE => show::show_file(arguments, cwd, requests),
        show::SHOW_CHANGES => show::show_changes(arguments, cwd, requests),
        map::SHOW_MAP => map::show_map(arguments, cwd, requests, chats).await,
        map::draft::DRAFT_MAP => map::draft::draft_map(arguments, cwd).await,
        trace::SHOW_TRACE => trace::show_trace(arguments, cwd, requests).await,
        contract::SHOW_CONTRACT => contract::show_contract(arguments, cwd, requests).await,
        check::CHECK_CONTRACT => check::check_contract(arguments, cwd, requests).await,
        RUN_COMMAND => show::run_command(arguments, cwd, requests).await,
        subagent::AGENT => {
            let kinds = subagent::Kinds::of_claude(cwd);
            subagent::agent(arguments, &kinds, hands_off, chats).await
        }
        subagent::AGENT_REPORT => {
            let most = hands_off.then_some(subagent::HANDS_OFF_WAIT);
            subagent::agent_report(arguments, most, chats).await
        }
        subagent::AGENT_CONTINUE => subagent::agent_continue(arguments, hands_off, chats).await,
        subagent::AGENT_STOP => subagent::agent_stop(arguments, chats).await,
        chats::READ_CHAT => chats::read_chat(arguments, chats).await,
        chats::ANSWER_CHAT => chats::answer_chat(arguments, chats).await,
        show::SHOW_CHAT => show::show_chat(arguments, chats).await,
        chats::WAKE_ME => chats::wake_me(arguments, chats).await,
        chats::CANCEL_WAKE => chats::cancel_wake(arguments, chats).await,
        chats::HELD_REPORTS => chats::held_reports(arguments, chats).await,
        habits::KEEP_HABIT => habits::keep_habit(arguments, chats).await,
        habits::DROP_HABIT => habits::drop_habit(arguments, chats).await,
        chats::RESOLVE_CHAT => chats::resolve_chat(arguments, chats).await,
        chats::RENAME_CHAT => chats::rename_chat(arguments, chats).await,
        project::PROPOSE_NAME => project::propose_name(arguments, chats).await,
        project::PROPOSE_ABOUT => project::propose_about(arguments, chats).await,
        project::PROPOSE_ICON => project::propose_icon(arguments, cwd, chats).await,
        project::PROPOSE_PROJECT => project::propose_project(arguments, chats).await,
        show::SHOW_MEDIA => show::show_media(arguments, cwd, chats).await,
        project::MAKE_WORKTREE => project::make_worktree(arguments, chats).await,
        show::SHOW_PAGE => show::show_page(arguments, cwd, chats).await,
        wiki::WIKI_SEARCH => wiki::wiki_search(arguments, chats).await,
        wiki::WIKI_READ => wiki::wiki_read(arguments, chats).await,
        wiki::WIKI_WRITE => wiki::wiki_write(arguments, cwd, chats).await,
        raw::RAW_KEEP => raw::raw_keep(arguments, chats).await,
        raw::RAW_SEARCH => raw::raw_search(arguments, chats).await,
        raw::RAW_READ => raw::raw_read(arguments, chats).await,
        _ => return Err((INVALID_PARAMS, format!("no tool {name}"))),
    };
    Ok(match done {
        Ok(text) => answered(&text, false),
        Err(text) => answered(&text, true),
    })
}

/// Asks `request` of the chat's stage through `requests`, saying so in the
/// log (see [`ASKS`]), for the flow of the call to be read later.
///
/// # Errors
///
/// When the chat has closed.
fn ask(requests: &UnboundedSender<ToolRequest>, request: ToolRequest) -> Result<(), String> {
    tracing::debug!(target: ASKS, "asks the stage to {}", request.said());
    requests
        .send(request)
        .map_err(|_| "the chat has closed".to_owned())
}

/// Where the chat is, as its workspace tells it.
async fn whereabouts(chats: &UnboundedSender<ChatRequest>) -> Result<Whereabouts, String> {
    let (answer, heard) = oneshot::channel();
    chats
        .send(ChatRequest::Whereabouts { answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    heard.await.map_err(|_| "the chat has closed".to_owned())
}

#[cfg(test)]
mod tests;
