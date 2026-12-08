//! The tools that keep the human's habits, which the standing thread's
//! agent alone gets: what each says of itself, and what it asks of coxd,
//! which holds every rule of them (see `daemon::habits`).

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::agent::mcp::ChatRequest;
use crate::daemon::wire::HabitEdit;

pub(super) const KEEP_HABIT: &str = "keep_habit";
pub(super) const DROP_HABIT: &str = "drop_habit";

/// The tools that keep the human's habits, as the standing thread's
/// agent learns of them.
pub(super) fn tools() -> [Value; 2] {
    [keep_habit_tool(), drop_habit_tool()]
}

/// The tool that keeps a habit of the human's, or changes one, as the
/// standing thread's agent learns of it.
fn keep_habit_tool() -> Value {
    json!({
        "name": KEEP_HABIT,
        "description": "Keeps a habit of the human's: how they would have you work from now \
            on, said once so that they need not say it again, as \"write reports in Japanese\" \
            or \"when you hand work to a project's chat, start its prompt with \
            /pstack:poteto-mode\". Cox keeps it, shows it in the human's list of habits, \
            where they change or remove it, and tells it to you with your lines from then \
            on, as your agent starts anew too. Keep one when the human says so, or when they \
            correct how you work in a way that holds beyond this once: they have you do \
            something again another way, or say always or never. Not for what holds of one \
            project alone, which is that project's to keep. Write `text` as one rule you can \
            follow with nothing else at hand, in the human's language. Give as `said` the \
            words of theirs it comes from, as they wrote them here: Cox keeps only what \
            comes from a line of theirs, in a turn their line started. To change a habit, \
            give its number as `habit`. Then tell the human in one line what you kept. At \
            most 30 habits hold at once, each of 300 characters at most; a text that holds \
            already is not kept twice. The answer lists the habits as they stand.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "text": {
                    "type": "string",
                    "description": "The habit, as one rule, in the human's language.",
                },
                "said": {
                    "type": "string",
                    "description": "The human's words it comes from, as they wrote them in \
                        this conversation.",
                },
                "habit": {
                    "type": "integer",
                    "description": "The number of the habit to change, as Cox told you the \
                        habits; none to keep a new one.",
                },
            },
            "required": ["text", "said"],
        },
    })
}

/// The tool that drops a habit of the human's, as the standing thread's
/// agent learns of it.
fn drop_habit_tool() -> Value {
    json!({
        "name": DROP_HABIT,
        "description": "Drops a habit of the human's, by its number as Cox told you the \
            habits, once the human says it no longer holds: the human's list no longer shows \
            it, and you keep to it no more. Give as `said` the words of theirs that say so, \
            as they wrote them here. The answer lists the habits that hold still.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "habit": {
                    "type": "integer",
                    "description": "The habit's number, as Cox told you the habits.",
                },
                "said": {
                    "type": "string",
                    "description": "The human's words that say it no longer holds, as they \
                        wrote them in this conversation.",
                },
            },
            "required": ["habit", "said"],
        },
    })
}

/// What `arguments` have coxd keep or change, and the human's words it
/// comes from; or what is missing of them, as the agent is told.
fn keeping(arguments: &Value) -> Result<(HabitEdit, String), String> {
    let text = arguments
        .get("text")
        .and_then(Value::as_str)
        .ok_or("no text: say the habit as one rule, as `text`")?
        .to_owned();
    let said = said(arguments)?;
    let edit = match arguments.get("habit") {
        None | Some(Value::Null) => HabitEdit::Keep { text },
        Some(habit) => HabitEdit::Change {
            habit: habit.as_i64().ok_or(
                "`habit` is the number of the habit to change, as Cox told you the habits",
            )?,
            text,
        },
    };
    Ok((edit, said))
}

/// What `arguments` have coxd drop, and the human's words that say so.
fn dropping(arguments: &Value) -> Result<(HabitEdit, String), String> {
    let habit = arguments
        .get("habit")
        .and_then(Value::as_i64)
        .ok_or("no habit: give the habit's number, as Cox told you the habits, as `habit`")?;
    Ok((HabitEdit::Remove { habit }, said(arguments)?))
}

/// The human's words `arguments` give.
fn said(arguments: &Value) -> Result<String, String> {
    Ok(arguments
        .get("said")
        .and_then(Value::as_str)
        .ok_or("no said: give the human's words it comes from, as they wrote them, as `said`")?
        .to_owned())
}

/// Asks coxd to keep or change the habit `arguments` give, and tells the
/// agent what was kept.
pub(super) async fn keep_habit(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let (edit, said) = keeping(arguments)?;
    edited(edit, said, chats).await
}

/// Asks coxd to drop the habit `arguments` name, and tells the agent what
/// was dropped.
pub(super) async fn drop_habit(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let (edit, said) = dropping(arguments)?;
    edited(edit, said, chats).await
}

async fn edited(
    edit: HabitEdit,
    said: String,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let (answer, done) = oneshot::channel();
    chats
        .send(ChatRequest::Habit { edit, said, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    done.await
        .map_err(|_| "the chat closed before the habit was kept".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_habit_is_kept_changed_or_dropped_only_with_the_human_s_words() {
        assert_eq!(
            keeping(&json!({"text": "Report in Japanese.", "said": "always in Japanese"})),
            Ok((
                HabitEdit::Keep {
                    text: "Report in Japanese.".to_owned()
                },
                "always in Japanese".to_owned()
            ))
        );
        assert_eq!(
            keeping(&json!({"text": "Report in English.", "said": "in English", "habit": 3})),
            Ok((
                HabitEdit::Change {
                    habit: 3,
                    text: "Report in English.".to_owned()
                },
                "in English".to_owned()
            ))
        );
        assert_eq!(
            dropping(&json!({"habit": 3, "said": "forget that"})),
            Ok((HabitEdit::Remove { habit: 3 }, "forget that".to_owned()))
        );
        for refused in [
            json!({"text": "Report in Japanese."}),
            json!({"said": "always in Japanese"}),
            json!({"text": "Report in Japanese.", "said": "always", "habit": "the first"}),
        ] {
            assert!(keeping(&refused).is_err(), "{refused}");
        }
        for refused in [json!({"habit": 3}), json!({"said": "forget that"})] {
            assert!(dropping(&refused).is_err(), "{refused}");
        }
    }
}
