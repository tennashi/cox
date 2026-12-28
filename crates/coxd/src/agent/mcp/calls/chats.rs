//! The tools for the chats: reading another chat, answering what it asks,
//! marking it done and renaming the agent's own, and what the standing
//! thread alone does of its own turns, as booking a wake and reading the
//! reports held for it.

use cox_core::entry::Picked;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::agent::mcp::{ChatRequest, Gives, Relayed, When};

pub(super) const READ_CHAT: &str = "read_chat";
pub(super) const RESOLVE_CHAT: &str = "resolve_chat";
pub(super) const ANSWER_CHAT: &str = "answer_chat";
pub(super) const WAKE_ME: &str = "wake_me";
pub(super) const CANCEL_WAKE: &str = "cancel_wake";
pub(super) const HELD_REPORTS: &str = "held_reports";
pub(super) const RENAME_CHAT: &str = "rename_chat";

/// The tool that reads another chat of the project, as the agent learns
/// of it.
pub(super) fn read_chat_tool() -> Value {
    json!(
    {
        "name": READ_CHAT,
        "description": "Reads what another chat of this project talked through: what the \
            human said in it, what its agent replied, and the tool calls it made, by their \
            titles, from its end. Use it to learn what a chat of the project settled or \
            did before you ask the human again or take up its work. The chats of the \
            project, with their numbers, are told you as your session starts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "chat": {
                    "type": "integer",
                    "description": "The chat's number, as the project's chats were told you.",
                },
            },
            "required": ["chat"],
        },
    })
}

/// Makes `tool`, `read_chat`, the standing thread's, which reads every chat
/// of every project.
pub(super) fn of_any_project(tool: &mut Value) {
    tool["description"] = json!(
        "Reads what a chat of any of the human's projects talked through, whether \
         you opened it or not, marked done or not: what the human said in it, what \
         its agent replied, and the tool calls it made, by their titles, from its \
         end. Use it to answer the human of work that goes on or went on in a \
         project, as what they were doing, before you ask them or open a chat. A \
         chat's number is its own across the projects: those at work or asking are \
         told you with the projects, and the human may name one."
    );
    tool["inputSchema"]["properties"]["chat"]["description"] =
        json!("The chat's number, as the projects' chats were told you.");
}

/// The tool that books a wake of the standing thread, once, as its
/// agent, which alone gets it, learns of it.
pub(super) fn wake_me_tool() -> Value {
    json!(
    {
        "name": WAKE_ME,
        "description": "Books a wake of your own, once: at the time you give, Cox starts a             turn of yours with what you gave as `why`, with no line of the human's, as a             schedule of theirs does. Use it to follow up on what you started or promised             for later, hours or days on: to look again at a review, at CI, at a chat you             opened that works long, or at what the human asked you to check tomorrow. Do             not use it to poll: Cox tells you the report of a chat you opened once its turn             ends, by itself, and a wake that finds nothing spends a turn for nothing. Give             `in_minutes`, or `at`, a time where the human is, never both. Write `why` so             that you can act on it then with nothing else at hand: what to look at, where,             and what the human is to be told. A wake goes once; to look again after it,             book another in that turn. At most 5 wakes stand booked at once, none sooner             than 2 minutes or later than 30 days from now: the answer says when one is             refused, and lists the wakes booked, each by a number, which cancel_wake takes.             The human sees the wakes you booked and can take one back.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "in_minutes": {
                    "type": "integer",
                    "minimum": 2,
                    "description": "How many minutes from now the wake is due, as 120 for                         two hours on.",
                },
                "at": {
                    "type": "string",
                    "description": "When the wake is due, by the clock where the human is:                         `2026-12-03 09:00`, or `09:00` for the next time it is that time.",
                },
                "why": {
                    "type": "string",
                    "description": "What you are to look at then, and what for: the line                         the wake starts your turn with.",
                },
            },
            "required": ["why"],
        },
    })
}

/// The tool that takes back a wake the standing thread booked, as its
/// agent, which alone gets it, learns of it.
pub(super) fn cancel_wake_tool() -> Value {
    json!(
    {
        "name": CANCEL_WAKE,
        "description": "Takes back a wake you booked with wake_me, by its number, as when             what it was to look at is settled, or the human says not to: it does not go.             The answer lists the wakes booked still.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "wake": {
                    "type": "integer",
                    "description": "The wake's number, as wake_me answered it.",
                },
            },
            "required": ["wake"],
        },
    })
}

/// The tool that reads what Cox holds of the chats behind the human's
/// talk with the standing thread, as its agent, which alone gets it,
/// learns of it.
pub(super) fn held_reports_tool() -> Value {
    json!(
    {
        "name": HELD_REPORTS,
        "description": "Reads what Cox holds for you of the chats behind the human's talk \
            with you, those Cox named as held with the human's line: of each chat you opened \
            its report, and of each you did not what happened in it, whole, as Cox tells you \
            by itself once the talk has rested. Use it when the human asks what a chat that \
            is held came to. What it answers is taken from the queue as told, and Cox does \
            not tell it again: tell the human what you read. Give the chats' numbers as \
            `chats`, or leave it out for all that is held. The answer ends with the chats \
            held still. A chat that asks the human stays in the queue until it is answered.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "chats": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "description": "The numbers of the chats to read, as Cox named them \
                        held; all that is held when left out.",
                },
            },
        },
    })
}

/// The tool that passes the human's answer on to what a chat asks them,
/// as the standing thread's agent, which alone gets it, learns of it.
pub(super) fn answer_chat_tool() -> Value {
    json!(
    {
        "name": ANSWER_CHAT,
        "description": "Passes the human's answer on to what a chat of any project asks \
            them, a card of one or more questions or a request to allow a tool call, as if \
            they answered on the card in that chat, so that they need not open it: the chat \
            goes on with it. Cox tells you what a chat asks, in full, with the projects and \
            with the report of a chat you opened, each ask by a number, as `ask 14`: relay \
            it to the human first, naming the chat by its title, with each question and its \
            options. Call this only once the human answered it here, in a turn their line \
            started. Every answer you pass on must come from the human's own words: give \
            those words as `said`, as they wrote them, and never choose an option the human \
            did not state, nor answer for them, however sure the answer seems. A denial of \
            theirs is passed on the same way. When their words do not settle which chat, \
            which ask or which option they mean, put that to them instead. Give `option` \
            for a request to allow a tool call, or for a card of one question that takes one \
            option; `answers` for a card of questions, one for each in their order; or \
            `decline`, when the human chose not to answer the card. It answers nothing a \
            chat asked since the ask you name, and no request to log in, which the human \
            does in that chat: the answer says what went, or why nothing did.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "chat": {
                    "type": "integer",
                    "description": "The chat's number, as the projects' chats were told you.",
                },
                "ask": {
                    "type": "integer",
                    "description": "The number of the ask, as Cox told it with what the \
                        chat asks.",
                },
                "said": {
                    "type": "string",
                    "description": "The human's own words that give this answer, as they \
                        wrote them here: Cox passes nothing on that they did not write.",
                },
                "option": {
                    "type": "integer",
                    "description": "The number of the option the human chose, as the ask \
                        was told, from 1.",
                },
                "answers": {
                    "type": "array",
                    "description": "What the human answered to each question of the card, in \
                        their order; an empty one for a question they skipped.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "options": {
                                "type": "array",
                                "items": { "type": "integer" },
                                "description": "The numbers of the options they chose, \
                                    from 1: one at most, unless the question takes more.",
                            },
                            "words": {
                                "type": "string",
                                "description": "Their own words, where the question takes \
                                    them, in place of an option or beside it.",
                            },
                        },
                    },
                },
                "decline": {
                    "type": "boolean",
                    "description": "true when the human chose not to answer the card.",
                },
            },
            "required": ["chat", "ask", "said"],
        },
    })
}

/// The tool that marks another chat of the project done, as the agent
/// learns of it.
pub(super) fn resolve_chat_tool() -> Value {
    json!(
    {
        "name": RESOLVE_CHAT,
        "description": "Marks another chat of this project done, as the human's Resolve \
            does: it folds away at the end of the human's list, is no longer counted among \
            what waits for them, and its agent closes; the chats it opened that are neither \
            at work nor asking the human are marked done with it, and the worktrees made \
            for them may go. A line sent to it later reopens it; its report asked again with \
            agent_report does not, nor does CI that ends on a pull request it opened, as its \
            project holds those. Use it for a chat whose work is over, once you read \
            with read_chat that it is, and for a subagent of yours that Cox left open, as its \
            report says, once you have what you need of it, or, for one left open with a \
            page for the human to look at, once the human has seen it, as its tabs on the \
            stage close and what it serves to the phone stops; the chats told you as your \
            session starts leave out those marked done already. It marks neither this chat, nor one at work, nor one \
            that waits for the human to answer it.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "chat": {
                    "type": "integer",
                    "description": "The chat's number, as the project's chats were told you.",
                },
            },
            "required": ["chat"],
        },
    })
}

/// Makes `tool`, `resolve_chat`, the standing thread's, which marks done
/// only the chats it opened.
pub(super) fn of_those_opened(tool: &mut Value) {
    tool["description"] = json!(
        "Marks a chat you opened with agent done, as the human's Resolve does: it \
         folds away at the end of the human's list, is no longer counted among what \
         waits for them, and its agent closes; the chats it opened that are neither \
         at work nor asking the human are marked done with it, and the worktrees \
         made for them may go. A line sent to it later reopens it. Use it for a chat \
         of yours that Cox left open, as its report says, once you have what you \
         need of it. It marks no chat you did not open, which is the human's or its \
         project's to mark, nor one at work, nor one that waits for the human to \
         answer it."
    );
    tool["inputSchema"]["properties"]["chat"]["description"] =
        json!("The chat's number, as agent answered it.");
}

/// The tool that renames the agent's own chat, as the agent learns of it.
pub(super) fn rename_chat_tool() -> Value {
    json!(
    {
        "name": RENAME_CHAT,
        "description": "Renames this chat, as the human's list of chats and their phone \
            show it. The chat is named after the title your session was given, or its first \
            line, which stays as the work moves on: rename it once what the chat works on \
            has moved on from what its name says, as when its focus changed, or after a long \
            conversation, with a short name of what it is about now. It names this chat \
            alone, and not one the human named: that name stays.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The chat's new name, short, as a title.",
                },
            },
            "required": ["name"],
        },
    })
}

/// Asks the window what the chat of the project `arguments` name talked
/// through, and tells the agent.
pub(super) async fn read_chat(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let chat = arguments
        .get("chat")
        .and_then(Value::as_i64)
        .ok_or("no chat: give the chat's number as `chat`")?;
    let (answer, read) = oneshot::channel();
    chats
        .send(ChatRequest::ReadChat { chat, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    read.await
        .map_err(|_| "the chat closed before it read the other".to_owned())?
}

/// The human's answer `arguments` pass on, or what is missing of it.
/// Options are numbered from 1, as they are told.
pub(super) fn relayed(arguments: &Value) -> Result<Relayed, String> {
    let from_one = |number: &Value| {
        number
            .as_u64()
            .and_then(|number| usize::try_from(number).ok()?.checked_sub(1))
            .ok_or("an option goes by its number, from 1, as the ask was told")
    };
    let chat = arguments
        .get("chat")
        .and_then(Value::as_i64)
        .ok_or("no chat: give the chat's number as `chat`")?;
    let ask = arguments
        .get("ask")
        .and_then(Value::as_u64)
        .and_then(|ask| usize::try_from(ask).ok())
        .ok_or("no ask: give the number of the ask, as Cox told it, as `ask`")?;
    let said = arguments
        .get("said")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|said| !said.is_empty())
        .ok_or(
            "no words of the human's: give, as `said`, what they wrote that answers it. \
             Never answer for them.",
        )?
        .to_owned();
    let declines = arguments.get("decline").and_then(Value::as_bool) == Some(true);
    let gives = match (
        arguments.get("option").filter(|option| !option.is_null()),
        arguments.get("answers").and_then(Value::as_array),
        declines,
    ) {
        (Some(option), None, false) => Gives::Option(from_one(option)?),
        (None, Some(answers), false) => Gives::Picked(
            answers
                .iter()
                .map(|answer| {
                    Ok(Picked {
                        chosen: answer
                            .get("options")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .map(from_one)
                            .collect::<Result<_, _>>()?,
                        other: answer
                            .get("words")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|words| !words.is_empty())
                            .map(str::to_owned),
                    })
                })
                .collect::<Result<_, &str>>()?,
        ),
        (None, None, true) => Gives::Declined,
        _ => {
            return Err(
                "give one of `option`, `answers` and `decline`, as the human answered".to_owned(),
            );
        }
    };
    Ok(Relayed {
        chat,
        ask,
        said,
        gives,
    })
}

/// Asks the window to pass the human's answer on to what the chat
/// `arguments` name asks them, and tells the agent what went.
pub(super) async fn answer_chat(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let answer = relayed(arguments)?;
    let (reply, went) = oneshot::channel();
    chats
        .send(ChatRequest::AnswerChat { answer, reply })
        .map_err(|_| "the chat has closed".to_owned())?;
    went.await
        .map_err(|_| "the chat closed before the answer went".to_owned())?
}

/// When the wake `arguments` book is due, and what for.
pub(super) fn booking(arguments: &Value) -> Result<(When, String), String> {
    let why = arguments
        .get("why")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|why| !why.is_empty())
        .ok_or("no why: say, as `why`, what you are to look at then")?
        .to_owned();
    let minutes = arguments.get("in_minutes").filter(|given| !given.is_null());
    let at = arguments
        .get("at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|at| !at.is_empty());
    let when = match (minutes, at) {
        (Some(minutes), None) => When::In(
            minutes
                .as_u64()
                .ok_or("`in_minutes` is a whole number of minutes from now, as 120")?,
        ),
        (None, Some(at)) => When::At(at.to_owned()),
        (Some(_), Some(_)) => return Err("give `in_minutes` or `at`, not both".to_owned()),
        (None, None) => {
            return Err("no time: give `in_minutes`, or `at` as `2026-12-03 09:00`".to_owned());
        }
    };
    Ok((when, why))
}

/// Asks the window to book the wake `arguments` name, and tells the
/// agent what was booked.
pub(super) async fn wake_me(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let (when, why) = booking(arguments)?;
    let (answer, booked) = oneshot::channel();
    chats
        .send(ChatRequest::WakeMe { when, why, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    booked
        .await
        .map_err(|_| "the chat closed before the wake was booked".to_owned())?
}

/// Asks the window to take back the wake `arguments` name, and tells
/// the agent what is booked still.
pub(super) async fn cancel_wake(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let wake = arguments
        .get("wake")
        .and_then(Value::as_i64)
        .ok_or("no wake: give the wake's number, as wake_me answered it, as `wake`")?;
    let (answer, taken) = oneshot::channel();
    chats
        .send(ChatRequest::CancelWake { wake, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    taken
        .await
        .map_err(|_| "the chat closed before the wake was taken back".to_owned())?
}

/// The chats `arguments` name to read what is held of, by their numbers:
/// none named is all that is held.
pub(super) fn held_chats(arguments: &Value) -> Result<Option<Vec<i64>>, String> {
    match arguments.get("chats") {
        None | Some(Value::Null) => Ok(None),
        Some(chats) => chats
            .as_array()
            .and_then(|chats| chats.iter().map(Value::as_i64).collect())
            .map(Some)
            .ok_or_else(|| {
                "`chats` is a list of the chats' numbers, as Cox named them held".to_owned()
            }),
    }
}

/// Asks the window what Cox holds of the chats `arguments` name behind
/// the human's talk with the standing thread, and tells the agent, which
/// takes it as told.
pub(super) async fn held_reports(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let held = held_chats(arguments)?;
    let (answer, told) = oneshot::channel();
    chats
        .send(ChatRequest::HeldReports {
            chats: held,
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    told.await
        .map_err(|_| "the chat closed before it read what is held".to_owned())?
}

/// Asks the window to mark the chat of the project `arguments` name
/// done, and tells the agent what it marked.
pub(super) async fn resolve_chat(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let chat = arguments
        .get("chat")
        .and_then(Value::as_i64)
        .ok_or("no chat: give the chat's number as `chat`")?;
    let (answer, resolved) = oneshot::channel();
    chats
        .send(ChatRequest::ResolveChat { chat, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    resolved
        .await
        .map_err(|_| "the chat closed before it marked the other done".to_owned())?
}

/// Asks the window to name the chat as `arguments` say, and tells the
/// agent what it is named now.
pub(super) async fn rename_chat(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let name = arguments
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("no name: give the chat's new name as `name`")?
        .to_owned();
    let (answer, renamed) = oneshot::channel();
    chats
        .send(ChatRequest::RenameChat { name, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    renamed
        .await
        .map_err(|_| "the chat closed before it was renamed".to_owned())?
}
