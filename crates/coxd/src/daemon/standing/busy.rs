//! The stretches of time chats worked in, as the standing thread's ruler
//! draws them on its lane of the chats ([`Busy`]): made of the turns the
//! store reads ([`cox_core::store::Store::worked`]), every rule of it
//! here.
//!
//! - A chat is counted with the chats opened from it, however deep, as
//!   the one chat the human knows it by: turns of them that overlap, or
//!   that one starts as another ends, are one piece of its work.
//! - A stretch lasts while any chat works: pieces of work that overlap,
//!   or that one starts as another ends, are one stretch, and its steps
//!   say how many chats worked at once through it.
//! - A chat that stopped and worked again in a stretch is told each
//!   time, so that the ruler can say which chats worked in a part of a
//!   long stretch.
//! - What runs still has no end, and neither has its stretch.

use std::collections::BTreeMap;

use cox_core::store::{ChatId, WorkedTurn};

use super::super::wire::{Busy, Step, Worked};

/// The stretches `turns` make, the first first, in whatever order the
/// turns come. A chat of `asking` whose turn runs still waits on the
/// human.
pub(in crate::daemon) fn stretches(mut turns: Vec<WorkedTurn>, asking: &[ChatId]) -> Vec<Busy> {
    turns.retain(|turn| turn.until.is_none_or(|until| until > turn.from));
    turns.sort_by_key(|turn| (turn.root.number(), turn.from));
    let mut pieces: Vec<Worked> = Vec::new();
    for turn in turns {
        let asks = turn.until.is_none() && asking.contains(&turn.chat);
        match pieces.last_mut() {
            Some(piece) if piece.chat == turn.root && reaches(piece.until, turn.from) => {
                piece.until = later(piece.until, turn.until);
                piece.asks |= asks;
            }
            _ => pieces.push(Worked {
                chat: turn.root,
                title: turn.title,
                project: turn.project,
                from: turn.from,
                until: turn.until,
                asks,
            }),
        }
    }
    pieces.sort_by_key(|piece| (piece.from, piece.chat.number()));
    let mut busy: Vec<Busy> = Vec::new();
    for piece in pieces {
        match busy.last_mut() {
            Some(stretch) if reaches(stretch.until, piece.from) => {
                stretch.until = later(stretch.until, piece.until);
                stretch.chats.push(piece);
            }
            _ => busy.push(Busy {
                from: piece.from,
                until: piece.until,
                steps: Vec::new(),
                chats: vec![piece],
            }),
        }
    }
    for stretch in &mut busy {
        stretch.steps = steps(&stretch.chats);
    }
    busy
}

/// Whether what lasts `until` lasts until `at`, or runs still.
fn reaches(until: Option<i64>, at: i64) -> bool {
    until.is_none_or(|until| until >= at)
}

/// The later of two ends: none, when either runs still.
fn later(one: Option<i64>, other: Option<i64>) -> Option<i64> {
    Some(one?.max(other?))
}

/// How many of `pieces`, those of one stretch, last at once, from each
/// time that changes on.
fn steps(pieces: &[Worked]) -> Vec<Step> {
    let mut changes: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    for piece in pieces {
        changes.entry(piece.from).or_default().0 += 1;
        if let Some(until) = piece.until {
            changes.entry(until).or_default().1 += 1;
        }
    }
    let mut steps = Vec::new();
    let mut chats = 0;
    for (at, (started, ended)) in changes {
        let was = chats;
        chats = (chats + started).saturating_sub(ended);
        if chats != was && chats != 0 {
            steps.push(Step { at, chats });
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chat kept as `number`.
    fn chat(number: i64) -> ChatId {
        serde_json::from_value(number.into()).unwrap()
    }

    /// A turn of the chat `of`, opened from the chat `root`.
    fn turn(root: i64, of: i64, from: i64, until: Option<i64>) -> WorkedTurn {
        WorkedTurn {
            root: chat(root),
            title: format!("Chat {root}"),
            project: (root != 9).then(|| "shop".to_owned()),
            chat: chat(of),
            from,
            until,
        }
    }

    /// The chat `root` as it worked from `from` until `until`.
    fn worked(root: i64, from: i64, until: Option<i64>) -> Worked {
        Worked {
            chat: chat(root),
            title: format!("Chat {root}"),
            project: (root != 9).then(|| "shop".to_owned()),
            from,
            until,
            asks: false,
        }
    }

    fn step(at: i64, chats: usize) -> Step {
        Step { at, chats }
    }

    #[test]
    fn a_turn_is_a_stretch_of_one_chat() {
        assert_eq!(stretches(Vec::new(), &[]), []);
        assert_eq!(
            stretches(vec![turn(1, 1, 10, Some(20))], &[]),
            [Busy {
                from: 10,
                until: Some(20),
                steps: vec![step(10, 1)],
                chats: vec![worked(1, 10, Some(20))],
            }]
        );
        assert_eq!(
            stretches(vec![turn(1, 1, 10, Some(10))], &[]),
            [],
            "a turn of no time"
        );
    }

    #[test]
    fn chats_that_work_at_once_are_one_stretch_that_steps_up_and_down() {
        let turns = vec![turn(2, 2, 15, Some(18)), turn(1, 1, 10, Some(20))];

        assert_eq!(
            stretches(turns, &[]),
            [Busy {
                from: 10,
                until: Some(20),
                steps: vec![step(10, 1), step(15, 2), step(18, 1)],
                chats: vec![worked(1, 10, Some(20)), worked(2, 15, Some(18))],
            }]
        );
    }

    #[test]
    fn a_chat_is_counted_once_with_the_chats_opened_from_it() {
        let turns = vec![
            turn(1, 1, 10, Some(20)),
            turn(1, 5, 15, Some(30)),
            turn(1, 1, 30, Some(35)),
        ];

        assert_eq!(
            stretches(turns, &[]),
            [Busy {
                from: 10,
                until: Some(35),
                steps: vec![step(10, 1)],
                chats: vec![worked(1, 10, Some(35))],
            }]
        );
    }

    #[test]
    fn work_with_time_between_is_two_stretches() {
        let turns = vec![
            turn(1, 1, 10, Some(20)),
            turn(1, 1, 40, Some(50)),
            turn(2, 2, 45, Some(60)),
        ];

        assert_eq!(
            stretches(turns, &[]),
            [
                Busy {
                    from: 10,
                    until: Some(20),
                    steps: vec![step(10, 1)],
                    chats: vec![worked(1, 10, Some(20))],
                },
                Busy {
                    from: 40,
                    until: Some(60),
                    steps: vec![step(40, 1), step(45, 2), step(50, 1)],
                    chats: vec![worked(1, 40, Some(50)), worked(2, 45, Some(60))],
                },
            ]
        );
    }

    #[test]
    fn a_chat_that_stops_and_works_again_in_a_stretch_is_told_each_time() {
        let turns = vec![
            turn(1, 1, 10, Some(20)),
            turn(1, 1, 30, Some(40)),
            turn(2, 2, 15, Some(35)),
            turn(9, 9, 40, Some(45)),
        ];

        assert_eq!(
            stretches(turns, &[]),
            [Busy {
                from: 10,
                until: Some(45),
                steps: vec![
                    step(10, 1),
                    step(15, 2),
                    step(20, 1),
                    step(30, 2),
                    step(35, 1)
                ],
                chats: vec![
                    worked(1, 10, Some(20)),
                    worked(2, 15, Some(35)),
                    worked(1, 30, Some(40)),
                    worked(9, 40, Some(45)),
                ],
            }]
        );
    }

    #[test]
    fn what_runs_still_has_no_end_and_says_whether_it_waits_on_the_human() {
        let turns = vec![
            turn(1, 1, 10, Some(20)),
            turn(1, 5, 15, None),
            turn(2, 2, 30, None),
            turn(3, 3, 40, Some(50)),
        ];

        let busy = stretches(turns, &[chat(5), chat(3)]);

        assert_eq!(
            busy,
            [Busy {
                from: 10,
                until: None,
                steps: vec![step(10, 1), step(30, 2), step(40, 3), step(50, 2)],
                chats: vec![
                    Worked {
                        asks: true,
                        ..worked(1, 10, None)
                    },
                    worked(2, 30, None),
                    worked(3, 40, Some(50)),
                ],
            }]
        );
        assert_eq!(
            serde_json::to_value(&busy[0].chats[0]).unwrap(),
            serde_json::json!({
                "chat": 1, "title": "Chat 1", "project": "shop", "from": 10, "asks": true,
            })
        );
    }
}
