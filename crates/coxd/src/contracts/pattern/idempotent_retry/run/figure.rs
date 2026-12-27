//! A run as a figure: what each side did in turn, why the server did it
//! by the contract's rules, what the rules would have had it do where the
//! code parts from them, and what each side is left with. The pages of a
//! contract and of a trace draw the same one and word nothing of it. It
//! is told in Japanese.
//!
//! Under a property, a count is wrong when that property does not let it
//! be. With none, as for a trace, it is when it is not what the intents
//! that were handled are to make.

use std::collections::BTreeSet;

use serde::Serialize;

use super::super::declared::{Identifies, Keeps, Property, Var, When};
use super::super::rule::Because;
use super::super::words::Words;
use super::{Counts, Cut, How, Is, Run, Second};
use crate::contracts::contract::millis;
use crate::contracts::japanese::{length, named};

/// Words, and the switches of the contract that they rest on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Part {
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Figure {
    pub client: String,
    pub server: String,
    pub rows: Vec<Row>,
    /// What each side is left with.
    pub ended: Vec<Ended>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Row {
    /// What follows is of this intent, in a run of several.
    Intent {
        n: u32,
        says: Vec<Part>,
    },
    /// Nothing happened for long.
    Gap {
        says: String,
    },
    Event(Box<Event>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    /// The event, as a run names it.
    pub kind: &'static str,
    /// The step of the trace it is, and the first of them where it tells
    /// of two.
    pub step: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<usize>,
    /// The send it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send: Option<u32>,
    /// When, from the start of the run.
    pub at: String,
    #[serde(flatten)]
    pub card: Card,
    /// What the contract's rules would have the server do, where the code
    /// did something else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<Card>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Card {
    pub says: Vec<Part>,
    /// What `why` is, where it is no reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<Part>,
    /// What there is of each effect afterwards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counts: Vec<Count>,
    /// Something in it is wrong.
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Count {
    pub text: String,
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ended {
    pub who: String,
    pub says: String,
    pub over: bool,
    /// What is wrong with it, in a word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Part {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            vars: Vec::new(),
        }
    }
}

impl Run<'_> {
    /// The run as a figure under `property`, or on its own. A step whose
    /// time is not known exactly goes by `times`, as the timeline writes
    /// it.
    pub(super) fn figure(&self, property: Option<&Property>, times: &[Option<String>]) -> Figure {
        let mut drawing = Drawing {
            run: self,
            words: Words::of(self.declared),
            property,
            told: BTreeSet::new(),
            counts: vec![0; self.declared.effects().len()],
        };
        Figure {
            client: drawing.words.client.to_owned(),
            server: drawing.words.server.to_owned(),
            rows: drawing.rows(times),
            ended: drawing.ended(),
        }
    }
}

struct Drawing<'r> {
    run: &'r Run<'r>,
    words: Words<'r>,
    property: Option<&'r Property>,
    /// The switches told already: each is once, and again where what it
    /// decides breaks the property.
    told: BTreeSet<&'static str>,
    /// What there is of each effect so far.
    counts: Counts,
}

impl Drawing<'_> {
    fn once(&mut self, vars: &[Var]) -> Vec<&'static str> {
        let keys = vars.iter().map(|var| var.key());
        keys.filter(|key| self.told.insert(key)).collect()
    }

    fn part(&mut self, text: impl Into<String>, vars: &[Var]) -> Part {
        Part {
            text: text.into(),
            vars: self.once(vars),
        }
    }

    fn rows(&mut self, times: &[Option<String>]) -> Vec<Row> {
        let events = &self.run.events;
        let several = self.run.intents().len() > 1;
        let mut rows = Vec::new();
        let mut intent = None;
        let mut index = 0;
        while index < events.len() {
            let first = index;
            if self.resends_at_once(index) {
                index += 1;
            }
            let event = &events[index];
            if let Some(waited) = self.waited(first) {
                rows.push(Row::Gap {
                    says: format!("{waited}経過"),
                });
            }
            if let Is::Sent { intent: of, .. } = event.is
                && several
                && intent != Some(of)
            {
                intent = Some(of);
                let says = vec![self.intent(of)];
                rows.push(Row::Intent { n: of, says });
            }
            let expected = self.expected(index);
            let card = self.card(index, first < index, expected.as_ref());
            if let Some(counts) = event.is.counts() {
                self.counts.clone_from(counts);
            }
            if let Some(card) = card {
                rows.push(Row::Event(Box::new(Event {
                    kind: event.is.word(),
                    step: index + 1,
                    since: (first < index).then_some(first + 1),
                    send: event.is.of(),
                    at: self.time(index, times),
                    card,
                    expected,
                })));
            }
            index += 1;
        }
        rows
    }

    /// Whether the client gives up at `index` and sends again at once,
    /// which is told as one thing.
    fn resends_at_once(&self, index: usize) -> bool {
        let events = &self.run.events;
        let next = events.get(index + 1).map(|event| &event.is);
        let (Is::GaveUp { n }, Some(Is::Sent { intent, .. })) = (&events[index].is, next) else {
            return false;
        };
        let apart = self.between(index, index + 1);
        self.run.send(*n).intent == *intent && apart.is_none_or(|apart| apart <= 0.0)
    }

    fn time(&self, index: usize, times: &[Option<String>]) -> String {
        self.between(0, index).map_or_else(
            || times.get(index).cloned().flatten().unwrap_or_default(),
            length,
        )
    }

    /// How long it is from one event to another, in milliseconds, when
    /// both are told exactly.
    fn between(&self, from: usize, to: usize) -> Option<f64> {
        let exact = |at: usize| {
            let (earliest, latest) = self.run.events[at].millis?;
            (earliest.total_cmp(&latest).is_eq()).then_some(earliest)
        };
        Some((exact(to)? - exact(from)?).max(0.0))
    }

    /// How long nothing happened before the event at `index`, to the
    /// second, when that is at least half of what the client waits for an
    /// answer.
    fn waited(&self, index: usize) -> Option<String> {
        let gap = self.between(index.checked_sub(1)?, index)?;
        let timeout = millis(self.run.declared.world.client.timeout.is.millis);
        let whole = if gap < 1000.0 {
            gap
        } else {
            (gap / 1000.0).round() * 1000.0
        };
        (gap * 2.0 >= timeout).then(|| length(whole))
    }

    /// Whose intent `of` is, beside the one before.
    fn intent(&mut self, of: u32) -> Part {
        if self.run.intents().first() == Some(&of) {
            return Part::plain(match self.run.met.second {
                Some(Second::Elsewhere) => "1 台目の端末",
                _ => "最初の送信",
            });
        }
        match self.run.met.second {
            Some(Second::Again) => self.part("意図したもう 1 回", &[Var::NewIntentSameBody]),
            Some(Second::Elsewhere) => {
                self.part("2 台目の端末から同じ内容", &[Var::SameBodyElsewhere])
            }
            Some(Second::Other) | None => Part::plain("別の送信"),
        }
    }

    /// The card of the event at `index`; none of one that tells nothing
    /// new. `timed_out` is whether the client gave up right before it.
    fn card(&mut self, index: usize, timed_out: bool, expected: Option<&Card>) -> Option<Card> {
        let run = self.run;
        let server = self.words.server;
        Some(match &run.events[index].is {
            Is::Sent { n, .. } => {
                let timeout = timed_out.then(|| self.part("タイムアウト。", &[Var::Timeout]));
                let sends = self.sending(*n);
                Card {
                    says: timeout.into_iter().chain([sends]).collect(),
                    ..Card::default()
                }
            }
            Is::RequestLost { n } => {
                let copied = !run.send(*n).doubled.is_empty();
                let (what, result) = if copied {
                    ("複製の片方を喪失", None)
                } else {
                    (
                        "リクエスト喪失",
                        Some(format!("{}には届かず、実行も記録もなし", named(server))),
                    )
                };
                Card {
                    says: vec![Part::plain(what)],
                    label: result.as_ref().map(|_| "結果".to_owned()),
                    why: result.into_iter().map(Part::plain).collect(),
                    ..Card::default()
                }
            }
            Is::RequestDoubled { .. } => Card {
                says: vec![Part::plain("ネットワークがリクエストを複製")],
                ..Card::default()
            },
            Is::Handled { how, counts, .. } => {
                let says = self.handling(index, *how);
                let counts = self.counted(counts, index);
                let over = counts.iter().any(|count| count.over);
                // Where the code parts from the rules, their reason is
                // theirs alone.
                let ruled = run.ruled.iter().find(|ruled| ruled.event == index);
                let rule = ruled.and_then(|ruled| ruled.rule);
                let because = rule.filter(|_| expected.is_none()).map(|rule| rule.because);
                Card {
                    says,
                    label: None,
                    why: because.map_or_else(Vec::new, |because| self.why(because, over)),
                    counts,
                    over,
                }
            }
            Is::Stopped { counts, .. } => {
                let counts = self.counted(counts, index);
                Card {
                    says: vec![Part::plain("書き込みの途中で停止")],
                    label: Some("結果".to_owned()),
                    why: vec![self.part("残りの書き込みも応答も保存されない", &[Var::SameTx])],
                    over: counts.iter().any(|count| count.over),
                    counts,
                }
            }
            Is::AnswerLost { how, .. } => Card {
                says: vec![Part::plain("応答喪失")],
                label: Some(server.to_owned()),
                why: vec![self.losing(*how)],
                ..Card::default()
            },
            Is::Answered { n } => {
                let of = run.send(*n).handled.iter().rfind(|at| **at < index);
                let another = of.and_then(|at| self.kept_for_another(*at));
                let wrong = !matches!(
                    self.property.map(|property| property.keeps),
                    Some(Keeps::AtMostOnce | Keeps::Matches { .. })
                );
                Card {
                    says: vec![Part::plain(match another {
                        Some(intent) => format!("intent #{intent} の応答を受け取る"),
                        None => "応答を受け取る".to_owned(),
                    })],
                    over: another.is_some() && wrong,
                    ..Card::default()
                }
            }
            Is::GaveUp { .. } => Card {
                says: vec![self.part("応答がないままタイムアウト", &[Var::Timeout])],
                ..Card::default()
            },
            Is::Counted { counts } if *counts == self.counts => return None,
            Is::Counted { counts } => {
                let counts = self.counted(counts, index);
                Card {
                    says: vec![Part::plain("最後に件数を計測")],
                    over: counts.iter().any(|count| count.over),
                    counts,
                    ..Card::default()
                }
            }
        })
    }

    /// What the server makes of an answer lost as `how`.
    fn losing(&mut self, how: Cut) -> Part {
        let marks = self.run.declared.world.server.when.is == When::UndeliveredOnly;
        match (how, marks) {
            (Cut::Closed, true) => self.part("切断を検知 → 応答を未配達として保持", &[Var::When]),
            (Cut::Closed, false) => Part::plain("切断を検知"),
            (Cut::Silent, true) => {
                self.part("切断を検知できず → 応答を配達済みと記録", &[Var::When])
            }
            (Cut::Silent, false) => Part::plain("切断を検知できず"),
        }
    }

    /// What sending `n` is.
    fn sending(&mut self, n: u32) -> Part {
        let run = self.run;
        let world = &run.declared.world;
        let send = run.send(n);
        let keyed = world.client.identifies_intent.is == Identifies::KeyPerIntent;
        let before = &run.sends[..n as usize - 1];
        let mut of_it = before.iter().filter(|sent| sent.intent == send.intent);
        let resends = of_it.clone().count();
        let Some(last) = of_it.next_back() else {
            let sends = match run.met.second {
                _ if before.is_empty() && keyed => "キーを付けてリクエストを送信",
                _ if before.is_empty() => return Part::plain("リクエストを送信"),
                Some(Second::Again) if keyed => "同じ本文のリクエストを、別のキーで新しく送信",
                Some(Second::Again) => "同じ本文のリクエストを新しく送信",
                Some(Second::Elsewhere) if keyed => "別の端末が、同じ本文を別のキーで送信",
                Some(Second::Elsewhere) => "別の端末が、同じ本文のリクエストを送信",
                Some(Second::Other) | None => return Part::plain("新しいリクエストを送信"),
            };
            return self.part(sends, &[Var::IdentifiesIntent]);
        };
        if last.answered.is_some_and(|read| read < send.at) {
            return Part::plain("応答を受け取った後に再送");
        }
        if last.gave_up.is_none_or(|gave_up| gave_up > send.at) {
            return Part::plain("タイムアウトを待たずに再送");
        }
        let same = if keyed { "キー" } else { "本文" };
        let by_itself = u32::try_from(resends).is_ok_and(|n| n <= world.client.auto_retry.is);
        let (by, var) = if by_itself {
            ("自動", Var::AutoRetry)
        } else {
            ("手動", Var::RetryOnError)
        };
        self.part(format!("同じ{same}で{by}再送"), &[var])
    }

    /// What the server does with the request it handles at `index`.
    fn handling(&mut self, index: usize, how: How) -> Vec<Part> {
        let run = self.run;
        let n = run.events[index].is.of().unwrap_or(1);
        let send = run.send(n);
        let mut says = Vec::new();
        if send.gave_up.is_some_and(|gave_up| gave_up < index) {
            let client = named(self.words.client);
            says.push(Part::plain(format!("{client}のタイムアウト後に到着。")));
        } else if send.handled.first() != Some(&index) {
            says.push(Part::plain("複製を受信。"));
        }
        says.push(Part::plain(self.does(index, how)));
        let together = matches!(
            self.property.map(|property| property.keeps),
            Some(Keeps::Matches { .. })
        ) && run.declared.world.server.same_tx.is;
        if how == How::Ran && together {
            says.push(self.part("。書き込みはすべて 1 つのトランザクション", &[Var::SameTx]));
        }
        says
    }

    /// What handling the request at `index` as `how` is.
    fn does(&self, index: usize, how: How) -> String {
        let run = self.run;
        let operation = &run.declared.operation;
        match how {
            How::Kept => match self.kept_for_another(index) {
                Some(intent) => {
                    format!("実行せず、intent #{intent} の応答を返す")
                }
                None => "実行せず、保持した応答を返す".to_owned(),
            },
            How::Ran if self.ran_for(self.intent_at(index), index).is_some() => {
                format!("`{operation}` をもう一度実行")
            }
            How::Ran => format!("`{operation}` を実行"),
        }
    }

    fn intent_at(&self, index: usize) -> Option<u32> {
        let n = self.run.events[index].is.of()?;
        Some(self.run.send(n).intent)
    }

    /// The event before `index` that did the work of `intent` last.
    fn ran_for(&self, intent: Option<u32>, index: usize) -> Option<usize> {
        let ran = self.run.ruled.iter().filter(|ruled| ruled.did == How::Ran);
        ran.map(|ruled| ruled.event)
            .rfind(|event| *event < index && self.intent_at(*event) == intent)
    }

    /// The intent whose kept answer the request handled at `index` gets,
    /// when that is another than its own: by the rules, where they have
    /// it given one, and else by whose work was done.
    fn kept_for_another(&self, index: usize) -> Option<u32> {
        let ruled = self.run.ruled.iter().find(|ruled| ruled.event == index)?;
        let its = self.intent_at(index);
        let of = match ruled.rule.map(|rule| rule.because) {
            Some(Because::Kept { event, .. }) => Some(event),
            _ if ruled.did == How::Ran => None,
            _ => self.ran_for(its, index).or_else(|| {
                let ran = self.run.ruled.iter().filter(|ruled| ruled.did == How::Ran);
                ran.map(|ruled| ruled.event).rfind(|event| *event < index)
            }),
        };
        self.intent_at(of?).filter(|intent| Some(*intent) != its)
    }

    /// Why the rules have the server do it; nothing of the first request,
    /// which needs no reason.
    fn why(&mut self, because: Because, over: bool) -> Vec<Part> {
        if matches!(
            because,
            Because::First {
                earlier_lost: false
            }
        ) {
            return Vec::new();
        }
        let says = because.tells(&self.words, &self.run.declared.world);
        let first = self.once(because.vars());
        let vars = if over {
            because.vars().iter().map(|var| var.key()).collect()
        } else {
            first
        };
        vec![Part { text: says, vars }]
    }

    /// What the contract's rules would have the server do at `index`,
    /// where the code did something else.
    fn expected(&mut self, index: usize) -> Option<Card> {
        let ruled = self.run.ruled.iter().find(|ruled| ruled.event == index)?;
        let rule = ruled.rule.filter(|_| ruled.parts())?;
        let mut counts = self.counts.clone();
        if rule.how == How::Ran {
            for (count, amount) in counts.iter_mut().zip(self.run.declared.amounts()) {
                *count += amount;
            }
        }
        let says = vec![Part::plain(self.does(index, rule.how))];
        let counts = self.counted(&counts, index);
        let over = counts.iter().any(|count| count.over);
        Some(Card {
            says,
            label: None,
            why: self.why(rule.because, over),
            counts,
            over,
        })
    }

    /// What the intents handled up to `index` are to make.
    fn due(&self, index: usize) -> (u32, Counts) {
        let events = self.run.events.iter().take(index + 1);
        let handled = events.filter_map(|event| match event.is {
            Is::Handled { n, .. } | Is::Stopped { n, .. } => Some(self.run.send(n).intent),
            _ => None,
        });
        let intents: BTreeSet<u32> = handled.collect();
        let intents = u32::try_from(intents.len()).unwrap_or(u32::MAX);
        let amounts = self.run.declared.amounts().into_iter();
        let due = amounts.map(|amount| amount.saturating_mul(intents));
        (intents, due.collect())
    }

    fn counted(&self, counts: &Counts, index: usize) -> Vec<Count> {
        let (_, due) = self.due(index);
        let effects = self.run.declared.effects().iter().enumerate();
        let told = effects.zip(counts.iter().zip(due));
        told.map(|((place, effect), (count, due))| {
            let wrong = self.wrong(place, counts, due);
            let of = effect.counted(*count).ja;
            Count {
                // More than one intent is to make speaks for itself.
                text: match wrong {
                    Some(due) if *count < due => format!("{of}（期待 {due} 件）"),
                    _ => of,
                },
                over: wrong.is_some(),
            }
        })
        .collect()
    }

    /// How many there were to be of the effect at `place`, when `counts`
    /// has a number of it that is not let be.
    fn wrong(&self, place: usize, counts: &Counts, due: u32) -> Option<u32> {
        let count = counts[place];
        let due = match self.property {
            Some(Property {
                keeps: Keeps::Matches { per, times },
                of,
                ..
            }) => (*of == place).then(|| counts[*per].saturating_mul(*times))?,
            _ => due,
        };
        let wrong = match self.property.map(|property| property.keeps) {
            None | Some(Keeps::Matches { .. }) => count != due,
            Some(Keeps::AtMostOnce) => count > due,
            Some(Keeps::OnceAcknowledged) => count < due,
        };
        wrong.then_some(due)
    }

    fn ended(&self) -> Vec<Ended> {
        let run = self.run;
        let Words { client, server, .. } = &self.words;
        let intents = run.intents();
        let answered = |intent: &&u32| {
            let mut sends = run.sends.iter().filter(|send| send.intent == **intent);
            sends.any(|send| send.answered.is_some())
        };
        let read = intents.iter().filter(answered).count();
        let gave_up = run.sends.last().is_some_and(|send| send.gave_up.is_some());
        let sees = match (intents.len(), read) {
            (1, 1) => "応答あり → 1 回だけ実行されたと認識".to_owned(),
            (1, _) if gave_up => "応答なし → 実行されたかどうか不明".to_owned(),
            (1, _) => "応答待ち".to_owned(),
            (all, read) => format!("intent {all} 件中 {read} 件に応答あり"),
        };
        let (_, due) = self.due(run.events.len());
        let made = run.made();
        let effects = run.declared.effects().iter();
        let holds: Vec<String> = (effects.zip(&made))
            .map(|(effect, count)| effect.counted(*count).ja)
            .collect();
        let wrong = (0..made.len()).find_map(|place| {
            let due = self.wrong(place, &made, due[place])?;
            Some((made[place], due))
        });
        let matches = matches!(
            self.property.map(|property| property.keeps),
            Some(Keeps::Matches { .. })
        );
        let note = wrong.map(|(count, due)| {
            if matches {
                "（不一致）".to_owned()
            } else if count > due {
                format!("（{} 件多い）", count - due)
            } else {
                format!("（{} 件不足）", due - count)
            }
        });
        vec![
            Ended {
                who: format!("{}の認識", named(client)),
                says: sees,
                over: false,
                note: None,
            },
            Ended {
                who: format!("{}に残った件数", named(server)),
                says: holds.join("・"),
                over: wrong.is_some(),
                note,
            },
        ]
    }
}
