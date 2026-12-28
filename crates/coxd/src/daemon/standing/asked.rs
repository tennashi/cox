//! What a chat asks the human, as another chat's agent is told it, and
//! how the human's answer reaches it through the standing thread.
//!
//! A chat asks one thing at a time: the entry its conversation waits on
//! (see [`Conversation::ask`]), a request for permission, questions, or
//! the ways to log in. Its index in the conversation is the ask's number:
//! it tells this ask from the one the chat asks next.
//!
//! - [`told`] says all of an ask: what a short line of it leaves out, as
//!   each question and its options. The agent of the chat that opened the
//!   asking one is told it with the report, and the standing thread's
//!   with the projects too, of every chat that asks.
//! - [`Daemon::answer_chat`] passes on an answer the human gave in the
//!   standing thread, as the window and a phone answer when the human
//!   does on the card ([`Daemon::answer`]): there is one way an ask is
//!   answered.
//!
//! The answer is the human's, never the thread's: the thread passes one
//! on only in a turn a line of the human's started, and gives the words
//! of theirs that say it, which have to be among what they wrote there
//! ([`wrote`]). [`Daemon::human_wrote`] is that rule, which the thread's
//! keeping of the human's habits holds to as well (see
//! [`super::habits`]).
//!
//! [`Conversation::ask`]: crate::chats::chat::conversation::Conversation::ask

use std::fmt::Write as _;

use cox_core::entry::{Entry, Picked, Question, QuestionAnswer};

use super::super::Daemon;
use crate::agent::mcp::{Gives, Relayed};

/// How much of what a request for permission is for is told, at most, in
/// characters.
const TITLE_TOLD: usize = 300;

/// How many of the human's last lines in the standing thread the words
/// of an answer are looked for in.
const LINES_READ: usize = 50;

/// All of what a chat asks the human with `entry`, its ask `at`, after
/// the chat's name, as in `The chat "Cart" asks the human …`: what it
/// asks permission for and the options, or each question, how it is
/// answered and its options, each by the number `answer_chat` takes.
#[must_use]
pub fn told(at: usize, entry: &Entry) -> String {
    match entry {
        Entry::Permission { title, options, .. } => {
            let title = match title.char_indices().nth(TITLE_TOLD) {
                Some((cut, _)) => format!("{}…", title[..cut].trim_end()),
                None => title.clone(),
            };
            format!(
                "asks the human to allow a tool call (ask {at}): {title}\n  options: {}",
                numbered(options.iter().map(String::as_str))
            )
        }
        Entry::Question {
            message, questions, ..
        } => {
            let mut told = format!("asks the human (ask {at}): {}", message.trim());
            for (index, question) in questions.iter().enumerate() {
                let _ = write!(told, "\n  question {}", index + 1);
                if let Some(header) = &question.header {
                    let _ = write!(told, ", \"{header}\"");
                }
                told.push(':');
                if let Some(text) = &question.text {
                    let _ = write!(told, " {}", text.trim());
                }
                let _ = write!(told, " ({})", takes(question));
                for (index, option) in question.options.iter().enumerate() {
                    let _ = write!(told, "\n    {}. {}", index + 1, option.label);
                    if let Some(description) = &option.description {
                        let _ = write!(told, ": {}", description.trim());
                    }
                }
            }
            told
        }
        _ => format!(
            "asks the human to log in (ask {at}), which they do in that chat itself: no \
             answer passed on logs them in"
        ),
    }
}

/// `options`, each after its number, counted from 1, on one line.
fn numbered<'a>(options: impl Iterator<Item = &'a str>) -> String {
    options
        .enumerate()
        .map(|(index, option)| format!("{}. {option}", index + 1))
        .collect::<Vec<_>>()
        .join("; ")
}

/// How `question` is answered, as an agent is told it.
fn takes(question: &Question) -> &'static str {
    match (
        question.options.is_empty(),
        question.multiple,
        question.other,
    ) {
        (true, _, _) => "answered in the human's own words",
        (false, false, false) => "takes one option",
        (false, false, true) => "takes one option, or the human's own words",
        (false, true, false) => "takes any of the options",
        (false, true, true) => "takes any of the options, and the human's own words",
    }
}

/// Whether `said` is among `lines`, what the human wrote: all of a line,
/// or a part of one, however it is spaced, and whatever quotes it.
fn wrote<'a>(lines: impl Iterator<Item = &'a str>, said: &str) -> bool {
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = plain(said.trim_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '“' | '”' | '\u{300c}' | '\u{300d}' | '\u{300e}' | '\u{300f}'
            )
    }));
    !said.is_empty() && lines.into_iter().any(|line| plain(line).contains(&said))
}

/// An answer to what a chat asks the human, as they give it on the card,
/// or in the standing thread, which passes it on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Answer {
    /// The option at this index, of a request for permission, of the ways
    /// to log in, or of the one question asked.
    Chosen(usize),
    /// What they answer the questions asked.
    Question(QuestionAnswer),
}

/// The answer to what `entry` asks as `gives` says, and what it answers,
/// in words; or why `gives` does not answer what is asked.
fn answers(entry: &Entry, gives: Gives) -> Result<(Answer, String), String> {
    match (entry, gives) {
        (Entry::Permission { options, .. }, Gives::Option(index)) => {
            let option = options.get(index).ok_or_else(|| {
                format!(
                    "It has no option {}: its options are {}.",
                    index + 1,
                    numbered(options.iter().map(String::as_str))
                )
            })?;
            Ok((Answer::Chosen(index), option.clone()))
        }
        (Entry::Permission { options, .. }, _) => Err(format!(
            "It asks to allow a tool call, which takes one option, as `option`: {}. To deny \
             it, give the option that does.",
            numbered(options.iter().map(String::as_str))
        )),
        (Entry::Question { questions, .. }, Gives::Declined) => Ok((
            Answer::Question(QuestionAnswer::Declined),
            QuestionAnswer::Declined.said(questions),
        )),
        (Entry::Question { questions, .. }, gives) => {
            let picked = match gives {
                Gives::Option(index) => vec![Picked {
                    chosen: vec![index],
                    other: None,
                }],
                Gives::Picked(picked) => picked,
                Gives::Declined => unreachable!("taken above"),
            };
            if picked.len() != questions.len() {
                return Err(format!(
                    "It asks {} questions, and this answers {}: give `answers` one for each \
                     question, in their order, an empty one for a question the human \
                     skipped.",
                    questions.len(),
                    picked.len()
                ));
            }
            if let Some(index) = questions
                .iter()
                .zip(&picked)
                .position(|(question, picked)| !question.takes(picked))
            {
                let question = &questions[index];
                return Err(format!(
                    "Question {} {}, with {} options: this does not answer it so.",
                    index + 1,
                    takes(question),
                    question.options.len()
                ));
            }
            let answer = QuestionAnswer::Given(picked);
            let said = answer.said(questions);
            Ok((Answer::Question(answer), said))
        }
        _ => Err(
            "It asks the human to log in, which they do in that chat itself: tell them so."
                .to_owned(),
        ),
    }
}

/// Why words the standing thread's agent gives are not the human's to act
/// on.
pub(super) enum Unsaid {
    /// The thread's conversation is not open.
    Closed,
    /// Its turn started on what Cox told it, as a wake or a report.
    NotTheirTurn,
    /// The human wrote no such words among their last [`LINES_READ`]
    /// lines there.
    NotTheirWords,
}

impl Daemon {
    /// Answers what the chat `key` asks the human with `answer`, which is
    /// theirs: given on the card, or passed on by the standing thread.
    pub(in crate::daemon) fn answer(&mut self, key: u64, answer: Answer) {
        let Some(chat) = self.chat(key) else {
            return;
        };
        match answer {
            Answer::Chosen(index) => chat.choose(index),
            Answer::Question(answer) => chat.answer_question(answer),
        }
    }

    /// Whether `said` is the human's, written in the standing thread,
    /// whose chat goes by `thread`: its turn started on a line of theirs,
    /// and they wrote those words there. What the thread does in the
    /// human's name goes by this, each wording why not for itself.
    pub(super) fn human_wrote(&mut self, thread: u64, said: &str) -> Result<(), Unsaid> {
        let conversation = self.chat(thread).ok_or(Unsaid::Closed)?.conversation();
        if !matches!(conversation.turn_opener(), Some(Entry::Human(_))) {
            return Err(Unsaid::NotTheirTurn);
        }
        let lines = conversation
            .entries()
            .iter()
            .rev()
            .filter_map(|entry| match entry {
                Entry::Human(text) => Some(text.as_str()),
                _ => None,
            })
            .take(LINES_READ);
        if wrote(lines, said) {
            Ok(())
        } else {
            Err(Unsaid::NotTheirWords)
        }
    }

    /// Whether `said` is the human's answer, given in the standing thread,
    /// whose chat goes by `thread` (see [`Self::human_wrote`]); or why it
    /// is not, as the thread's agent is told.
    fn human_said(&mut self, thread: u64, said: &str) -> Result<(), String> {
        const NEVER: &str = "Never answer for the human: relay what the chat asks to them, by \
                             the chat's title, and end your turn.";
        self.human_wrote(thread, said)
            .map_err(|unsaid| match unsaid {
                Unsaid::Closed => "the chat has closed".to_owned(),
                Unsaid::NotTheirTurn => format!(
                    "This turn started on what Cox told you, not on a line of the human's, so \
                 nothing they said here answers it yet. {NEVER} Pass their answer on once \
                 they gave it."
                ),
                Unsaid::NotTheirWords => format!(
                    "The human wrote no such words here: give, as `said`, the words of theirs \
                 that answer it, as they wrote them. {NEVER}"
                ),
            })
    }

    /// Passes `relayed`, an answer the human gave in the standing thread,
    /// whose chat goes by `thread`, to what the chat it names asks them,
    /// as the human's own answer on the card (see [`Self::answer`]), and
    /// answers what went; or why nothing did: only the thread passes
    /// answers on, only in a turn a line of the human's started, only
    /// with words they wrote there, and only to the ask it was told of,
    /// while the chat still waits on it.
    pub(in crate::daemon) fn answer_chat(
        &mut self,
        thread: u64,
        relayed: Relayed,
    ) -> Result<String, String> {
        if !self.standing_is(thread) {
            return Err(
                "Only the human's standing thread passes their answers on: the human \
                 answers a chat in the chat itself."
                    .to_owned(),
            );
        }
        let Relayed {
            chat: number,
            ask,
            said,
            gives,
        } = relayed;
        self.human_said(thread, &said)?;
        let slot = self
            .read_by(thread)
            .and_then(|mut read| {
                read.find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            })
            .ok_or_else(|| format!("No chat {number} is kept, in any project."))?;
        let (key, name, parent) = (slot.key, slot.name.clone(), slot.parent);
        let project = self.projects[slot.project].name.clone();
        let chat = format!("The chat \"{name}\" (chat {number}), of the project \"{project}\",");
        if self.mirrors.contains_key(&key) {
            return Err(format!(
                "{chat} works on another machine, and what it asks is answered in the chat \
                 itself: tell the human so."
            ));
        }
        let asked = self
            .chat(key)
            .and_then(|chat| chat.conversation().asks_now())
            .map(|(at, entry)| (at, entry.clone()));
        let Some((at, entry)) = asked else {
            return Err(format!(
                "{chat} asks the human nothing now: what it asked was answered, or its turn \
                 ended. Nothing went to it. Read how it stands with read_chat."
            ));
        };
        if at != ask {
            return Err(format!(
                "{chat} asks something else now, so nothing went to it. The chat \"{name}\" \
                 {} Relay that to the human, and pass on what they answer to it.",
                told(at, &entry)
            ));
        }
        let (answer, answered) = answers(&entry, gives).map_err(|why| {
            format!(
                "{why} Nothing went to it. The chat \"{name}\" {}",
                told(at, &entry)
            )
        })?;
        self.answer(key, answer);
        let waits_still = self
            .chat(key)
            .is_some_and(|chat| chat.conversation().asked_at() == Some(at));
        if waits_still {
            return Err(format!(
                "{chat} did not take the answer, and asks still: tell the human so, and \
                 that they answer it in the chat itself."
            ));
        }
        let thread_name = self.slot(thread).map_or_default(|slot| slot.name.clone());
        if let Some(chat) = self.chat(key) {
            chat.note(format!(
                "Answered through the standing thread \"{thread_name}\", where the human \
                 said: {}",
                said.trim()
            ));
        }
        let then = if parent == Some(thread) {
            "Cox tells you its report once its turn ends and yours is not running."
        } else {
            "You did not open it, so Cox tells you no report of it: read what it does with \
             read_chat."
        };
        Ok(format!(
            "{chat} took the human's answer: {answered}. It goes on from there. {then} Tell \
             the human their answer went, and to which chat, by its title."
        ))
    }
}

#[cfg(test)]
mod tests {
    use cox_core::entry::QuestionOption;

    use super::*;

    fn question(header: &str, text: &str, options: &[(&str, Option<&str>)]) -> Question {
        Question {
            header: Some(header.to_owned()),
            text: Some(text.to_owned()),
            options: options
                .iter()
                .map(|(label, description)| QuestionOption {
                    label: (*label).to_owned(),
                    description: description.map(str::to_owned),
                })
                .collect(),
            multiple: false,
            other: true,
        }
    }

    fn questions() -> Entry {
        Entry::Question {
            message: "Please answer the following questions.".to_owned(),
            questions: vec![
                question(
                    "Passkey",
                    "Did the sign-in work?",
                    &[("Worked", Some("Cox stayed up")), ("Crashed", None)],
                ),
                Question {
                    multiple: true,
                    other: false,
                    ..question(
                        "Sites",
                        "Which sites did you try?",
                        &[("GitHub", None), ("Google", None)],
                    )
                },
            ],
            answer: None,
            answered_at: None,
        }
    }

    fn permission() -> Entry {
        Entry::Permission {
            id: "run".to_owned(),
            title: "rm -rf build".to_owned(),
            content: Vec::new(),
            options: vec!["Allow".to_owned(), "Reject".to_owned()],
            chosen: None,
            by_setup: false,
            gathered: Vec::new(),
        }
    }

    #[test]
    fn an_ask_is_told_with_each_question_and_its_options_by_number() {
        assert_eq!(
            told(7, &questions()),
            "asks the human (ask 7): Please answer the following questions.\n  \
             question 1, \"Passkey\": Did the sign-in work? (takes one option, or the human's \
             own words)\n    1. Worked: Cox stayed up\n    2. Crashed\n  \
             question 2, \"Sites\": Which sites did you try? (takes any of the options)\n    \
             1. GitHub\n    2. Google"
        );
        assert_eq!(
            told(3, &permission()),
            "asks the human to allow a tool call (ask 3): rm -rf build\n  options: 1. Allow; \
             2. Reject"
        );
    }

    #[test]
    fn what_the_thread_gives_becomes_an_answer_to_what_is_asked_or_is_refused() {
        let pick = |chosen: &[usize], other: Option<&str>| Picked {
            chosen: chosen.to_vec(),
            other: other.map(str::to_owned),
        };
        // A request for permission takes one of its options.
        assert_eq!(
            answers(&permission(), Gives::Option(1)),
            Ok((Answer::Chosen(1), "Reject".to_owned()))
        );
        assert!(answers(&permission(), Gives::Option(2)).is_err());
        assert!(answers(&permission(), Gives::Declined).is_err());
        // Questions take what was picked of each, in their order.
        let picked = vec![pick(&[0], None), pick(&[0, 1], None)];
        assert_eq!(
            answers(&questions(), Gives::Picked(picked.clone())),
            Ok((
                Answer::Question(QuestionAnswer::Given(picked)),
                "Worked; GitHub, Google".to_owned()
            ))
        );
        // Not fewer answers than questions, nor words where none are taken.
        assert!(answers(&questions(), Gives::Option(0)).is_err());
        let words = vec![pick(&[0], None), pick(&[], Some("Both"))];
        let refused = answers(&questions(), Gives::Picked(words)).unwrap_err();
        assert!(refused.starts_with("Question 2 takes any of the options"));
        // Declining answers them all.
        assert_eq!(
            answers(&questions(), Gives::Declined),
            Ok((
                Answer::Question(QuestionAnswer::Declined),
                "declined".to_owned()
            ))
        );
    }

    #[test]
    fn the_words_of_an_answer_are_the_human_s_only_when_they_wrote_them() {
        let lines = [
            "\u{30d1}\u{30b9}\u{30ad}\u{30fc}\u{306f}  \u{3067}\u{304d}\u{305f}\u{3001}Cox \u{3082}\u{843d}\u{3061}\u{306a}\u{304b}\u{3063}\u{305f}",
            "Allow it.",
        ];
        assert!(wrote(lines.into_iter(), "\u{3067}\u{304d}\u{305f}"));
        assert!(wrote(
            lines.into_iter(),
            "\u{300c}\u{30d1}\u{30b9}\u{30ad}\u{30fc}\u{306f} \u{3067}\u{304d}\u{305f}\u{300d}"
        ));
        assert!(wrote(lines.into_iter(), "\"Allow it.\""));
        assert!(!wrote(lines.into_iter(), "Reject it."));
        assert!(!wrote(lines.into_iter(), "  "));
    }
}
