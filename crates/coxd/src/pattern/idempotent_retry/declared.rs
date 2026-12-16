//! A contract of the pattern as it is declared: who sends what to whom,
//! what one request makes, how long each side holds on, and which faults
//! the code must survive. [`Declared::contract`] writes out the table of
//! cells that follows from it, as the JSON text of a whole contract.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::drawn::Words;
use super::words::listed;
use crate::contract::{Deadline, MutationSaid, id_wrong, millis, span};
use crate::refs::Ref;
use crate::trace::Effect as Kind;

/// The invariant the verdict of every run is of. Beside it there is one
/// for each fault the contract lists ([`Fault::survived`]).
pub(super) const EFFECTS_ONCE: &str = "effects-once";

/// The events of the table, by their ids.
pub(super) const SEND: &str = "send";
pub(super) const RESEND: &str = "resend";
pub(super) const LATE_RESEND: &str = "late-resend";
pub(super) const LOST_REQUEST: &str = "lost-request";
pub(super) const LOST_ANSWER: &str = "lost-answer";

/// The states of the table, by how many of the first effect there are.
pub(super) const ABSENT: &str = "absent";
pub(super) const ONCE: &str = "once";
pub(super) const MORE: &str = "more";

/// The views of the table.
pub(super) const NONE: &str = "none";
pub(super) const UNKNOWN: &str = "unknown";
pub(super) const DONE: &str = "done";

/// A contract of the pattern, read: nothing of it is a word any more.
#[derive(Debug)]
pub(crate) struct Declared {
    /// What a contract says of itself whatever its pattern, as the
    /// whole contract is to say it.
    whole: Whole,
    /// What the client asks, as `POST /orders`.
    pub operation: String,
    pub client: Client,
    pub server: Server,
    pub effects: Effects,
    /// What the code must survive, in the order it is listed.
    pub faults: Vec<Fault>,
}

impl Declared {
    pub fn title(&self) -> Option<&str> {
        self.whole.title.as_deref()
    }
}

#[derive(Debug)]
struct Whole {
    title: Option<String>,
    about: Option<String>,
    map: Option<String>,
    repository: Option<String>,
    see: Vec<Ref>,
    paths: Vec<String>,
    mutations: Value,
}

/// A side of the request.
#[derive(Debug)]
pub(crate) struct Party {
    pub id: String,
    pub name: String,
    /// Where it runs, by the Map's id.
    pub place: Option<String>,
    pub see: Vec<Ref>,
}

#[derive(Debug)]
pub(crate) struct Client {
    pub party: Party,
    /// How long it waits for an answer before it sends again.
    pub gives_up: Deadline,
}

#[derive(Debug)]
pub(crate) struct Server {
    pub party: Party,
    /// How long it keeps the answer of a request it ran.
    pub keeps: Deadline,
    pub replays: Replays,
}

/// Which kept answer the server gives a resend: what its code does, for
/// the model to play. What is expected never follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Replays {
    /// Any it still keeps.
    Any,
    /// Only one it saw was not delivered.
    Undelivered,
    Never,
}

impl Replays {
    const ALL: [(&'static str, Self); 3] = [
        ("any", Self::Any),
        ("undelivered", Self::Undelivered),
        ("never", Self::Never),
    ];

    pub fn word(self) -> &'static str {
        word_of(&Self::ALL, self)
    }
}

/// What one request makes, however many times it is sent.
#[derive(Debug)]
pub(crate) struct Effects {
    /// The one the state of the contract is told from: one request makes
    /// one.
    pub first: Effect,
    pub others: Vec<Effect>,
}

impl Effects {
    pub fn all(&self) -> impl Iterator<Item = &Effect> {
        std::iter::once(&self.first).chain(&self.others)
    }

    /// What one request makes, as `1 order and 1 kitchen slip`.
    pub fn expected(&self) -> String {
        listed(self.all().map(|effect| effect.counted(effect.times)))
    }
}

#[derive(Debug)]
pub(crate) struct Effect {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The Map's state it is a change of, by its id.
    pub state: Option<String>,
    /// How many one request makes.
    pub times: u32,
    pub see: Vec<Ref>,
}

/// What can go wrong between the two sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Fault {
    /// The request never reaches the server.
    RequestLost,
    /// The answer is lost, and the server sees the client gone.
    AnswerLostClosed,
    /// The answer is lost on a connection that looked open.
    AnswerLostSilent,
    /// The request is handled only after the client gave it up.
    RequestLate,
    /// The network delivers one request twice.
    RequestTwice,
    /// The request is handled again when the answer is no longer kept.
    ResendLate,
}

impl Fault {
    pub const ALL: [(&'static str, Self); 6] = [
        ("request_lost", Self::RequestLost),
        ("answer_lost_closed", Self::AnswerLostClosed),
        ("answer_lost_silent", Self::AnswerLostSilent),
        ("request_late", Self::RequestLate),
        ("request_twice", Self::RequestTwice),
        ("resend_late", Self::ResendLate),
    ];

    /// As a contract lists it.
    pub fn word(self) -> &'static str {
        word_of(&Self::ALL, self)
    }

    /// The invariant that the code survives it, which only a run it
    /// happened in is evidence of: without one, the fault a run was never
    /// made of would look verified by the runs of the others.
    pub fn survived(self) -> String {
        format!("survives-{}", self.word().replace('_', "-"))
    }
}

fn word_of<T: Copy + PartialEq>(all: &[(&'static str, T)], of: T) -> &'static str {
    all.iter()
        .find(|(_, one)| *one == of)
        .map_or("", |(word, _)| word)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    #[serde(rename = "pattern")]
    _pattern: IgnoredAny,
    title: Option<String>,
    about: Option<String>,
    map: Option<String>,
    repository: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    mutations: Vec<MutationSaid>,
    operation: String,
    client: ClientSaid,
    server: ServerSaid,
    effects: Vec<EffectSaid>,
    faults: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientSaid {
    id: String,
    name: Option<String>,
    place: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    gives_up: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerSaid {
    id: String,
    name: Option<String>,
    place: Option<String>,
    #[serde(default)]
    see: Vec<Ref>,
    keeps: String,
    replays: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectSaid {
    id: String,
    name: Option<String>,
    effect: Kind,
    state: Option<String>,
    times: Option<u32>,
    #[serde(default)]
    see: Vec<Ref>,
}

/// Reads a contract of the pattern.
///
/// # Errors
///
/// Every problem of it, each with where it is.
pub(crate) fn read(text: &str) -> Result<Declared, Vec<String>> {
    let said: Said = serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
    let mut problems = Vec::new();
    if said.operation.trim().is_empty() {
        problems.push("operation is empty: say what the client asks, as `POST /orders`".to_owned());
    }
    let client = party(
        "client",
        said.client.id,
        said.client.name,
        said.client.place,
        said.client.see,
        &mut problems,
    );
    let server = party(
        "server",
        said.server.id,
        said.server.name,
        said.server.place,
        said.server.see,
        &mut problems,
    );
    if client.id == server.id {
        problems.push(format!(
            "server.id is `{}`, which is the client's too",
            server.id
        ));
    }
    let gives_up = lasts("client.gives_up", &said.client.gives_up, &mut problems);
    let keeps = lasts("server.keeps", &said.server.keeps, &mut problems);
    if let (Some(gives_up), Some(keeps)) = (&gives_up, &keeps)
        && gives_up.millis >= keeps.millis
    {
        problems.push(format!(
            "client.gives_up is {} and server.keeps is {}: the answer is forgotten before the \
             client sends again",
            gives_up.text, keeps.text
        ));
    }
    let replays = one_of(
        "server.replays",
        &said.server.replays,
        &Replays::ALL,
        &mut problems,
    );
    let effects = effects(said.effects, &mut problems);
    let mut faults = Vec::new();
    for (index, word) in said.faults.iter().enumerate() {
        let place = format!("faults[{index}]");
        if let Some(fault) = one_of(&place, word, &Fault::ALL, &mut problems) {
            if faults.contains(&fault) {
                problems.push(format!("{place}: `{word}` is in faults twice"));
            }
            faults.push(fault);
        }
    }
    let answer_lost = [Fault::AnswerLostClosed, Fault::AnswerLostSilent];
    if faults.contains(&Fault::ResendLate) && !answer_lost.iter().any(|lost| faults.contains(lost))
    {
        problems.push(
            "faults has `resend_late` and no lost answer, which is what has an answer asked for \
             again: list `answer_lost_closed` or `answer_lost_silent` too"
                .to_owned(),
        );
    }
    let (Some(gives_up), Some(keeps), Some(replays), Some(effects), true) =
        (gives_up, keeps, replays, effects, problems.is_empty())
    else {
        return Err(problems);
    };
    Ok(Declared {
        whole: Whole {
            title: said.title,
            about: said.about,
            map: said.map,
            repository: said.repository,
            see: said.see,
            paths: said.paths,
            mutations: json!(said.mutations),
        },
        operation: said.operation,
        client: Client {
            party: client,
            gives_up,
        },
        server: Server {
            party: server,
            keeps,
            replays,
        },
        effects,
        faults,
    })
}

fn party(
    place: &str,
    id: String,
    name: Option<String>,
    at: Option<String>,
    see: Vec<Ref>,
    problems: &mut Vec<String>,
) -> Party {
    problems.extend(id_wrong(&id).map(|why| format!("{place}: {why}")));
    Party {
        name: name.unwrap_or_else(|| id.clone()),
        id,
        place: at,
        see,
    }
}

/// How long `said`, which `key` says, lasts.
fn lasts(key: &str, said: &str, problems: &mut Vec<String>) -> Option<Deadline> {
    match Deadline::parse(said) {
        Ok(lasts) if lasts.millis == 0 => {
            problems.push(format!("{key} is `{said}`: it lasts no time"));
            None
        }
        Ok(lasts) => Some(lasts),
        Err(why) => {
            problems.push(format!("{key} is {why}"));
            None
        }
    }
}

/// The one of `all` that `key` says with `word`.
fn one_of<T: Copy>(
    key: &str,
    word: &str,
    all: &[(&str, T)],
    problems: &mut Vec<String>,
) -> Option<T> {
    let found = all.iter().find(|(one, _)| *one == word).map(|(_, of)| *of);
    if found.is_none() {
        let words: Vec<String> = all.iter().map(|(one, _)| format!("`{one}`")).collect();
        problems.push(format!("{key} is `{word}`: one of {}", words.join(", ")));
    }
    found
}

fn effects(said: Vec<EffectSaid>, problems: &mut Vec<String>) -> Option<Effects> {
    let mut seen = BTreeSet::new();
    let mut effects = Vec::new();
    for (index, effect) in said.into_iter().enumerate() {
        let place = format!("effects[{index}] ({})", effect.id);
        problems.extend(id_wrong(&effect.id).map(|why| format!("{place}: {why}")));
        if !seen.insert(effect.id.clone()) {
            problems.push(format!("{place}: `{}` is in effects twice", effect.id));
        }
        let times = effect.times.unwrap_or(1);
        if index == 0 && times != 1 {
            problems.push(format!(
                "{place}: times is {times}: the first effect is the one the state is told from, \
                 and one request makes one"
            ));
        } else if times == 0 {
            problems.push(format!(
                "{place}: times is 0: leave out an effect a request does not make"
            ));
        }
        effects.push(Effect {
            name: effect.name.unwrap_or_else(|| effect.id.clone()),
            id: effect.id,
            kind: effect.effect,
            state: effect.state,
            times,
            see: effect.see,
        });
    }
    let mut effects = effects.into_iter();
    let first = effects.next();
    if first.is_none() {
        problems.push("effects is empty: say what one request makes".to_owned());
    }
    Some(Effects {
        first: first?,
        others: effects.collect(),
    })
}

impl Declared {
    /// The Map its parts are on, if it names one.
    pub fn map(&self) -> Option<&str> {
        self.whole.map.as_deref()
    }

    pub fn lists(&self, fault: Fault) -> bool {
        self.faults.contains(&fault)
    }

    /// How many sends fit while the answer is kept, when each is given up
    /// before the next.
    pub fn sends_kept(&self) -> u64 {
        (self.server.keeps.millis).div_ceil(self.client.gives_up.millis)
    }

    /// What the contract says of itself, and what the pattern takes for
    /// granted of it, which no evidence here is of.
    fn about(&self, words: &Words<'_>) -> String {
        let granted = words.granted(self).into_iter().map(|(_, says)| says);
        let granted = granted.collect::<Vec<_>>().join(" ");
        (self.own_about().into_iter())
            .chain([format!("Taken for granted, and not checked: {granted}")])
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// What its author says of it.
    pub(super) fn own_about(&self) -> Option<String> {
        self.whole
            .about
            .as_deref()
            .map(|about| about.trim().to_owned())
    }

    /// What the invariant [`EFFECTS_ONCE`] says.
    pub(super) fn once(&self) -> String {
        format!(
            "One request makes {}, however many times {} sends it.",
            self.effects.expected(),
            self.client.party.name
        )
    }

    /// The whole contract it stands for, as JSON.
    pub fn contract(&self) -> Value {
        let (client, server) = (&self.client.party.name, &self.server.party.name);
        let (operation, once) = (&self.operation, self.effects.expected());
        let gives_up = span(millis(self.client.gives_up.millis));
        let keeps = span(millis(self.server.keeps.millis));
        let runs = format!("{server} does the work: {once}.");
        let words = Words::of(self);
        let mut invariants = vec![json!({
            "id": EFFECTS_ONCE,
            "says": self.once(),
            "see": self.effects.all().flat_map(Effect::refs).collect::<Vec<_>>(),
        })];
        invariants.extend(self.faults.iter().map(|fault| {
            json!({
                "id": fault.survived(),
                "says": format!("{} One request still makes {once}.", words.happens(*fault)),
            })
        }));
        json!({
            "title": self.whole.title,
            "about": self.about(&words),
            "map": self.whole.map,
            "repository": self.whole.repository,
            "see": self.whole.see,
            "paths": self.whole.paths,
            "mutations": self.whole.mutations,
            "states": [
                { "id": ABSENT, "name": "not done" },
                { "id": ONCE, "name": "done once" },
                { "id": MORE, "name": "done more than once" },
            ],
            "views": [
                { "id": NONE, "name": "has sent nothing" },
                { "id": UNKNOWN, "name": "cannot tell", "unknown": true },
                { "id": DONE, "name": "has the answer" },
            ],
            "start": { "state": ABSENT, "view": NONE },
            "events": [
                { "id": SEND, "kind": "operation", "name": operation },
                { "id": RESEND, "kind": "retry", "retries": SEND, "name": format!("{operation} again") },
                { "id": LATE_RESEND, "kind": "retry", "retries": SEND,
                  "name": format!("{operation} again, more than {keeps} after it was done") },
                { "id": LOST_REQUEST, "kind": "fault",
                  "name": format!("the request is lost before {server} reads it") },
                { "id": LOST_ANSWER, "kind": "fault",
                  "name": format!("the answer is lost after {server} did the work") },
            ],
            "rules": [
                { "id": "send-new", "when": { "state": ABSENT, "view": NONE }, "on": SEND,
                  "expect": { "answer": runs, "next": { "state": ONCE, "view": DONE } },
                  "see": self.server.party.see },
                { "id": "lost-before-run", "when": { "state": ABSENT, "view": NONE }, "on": LOST_REQUEST,
                  "expect": { "answer": format!("None: the request never reaches {server}, and {client} gives up."),
                              "next": { "view": UNKNOWN } } },
                { "id": "lost-after-run", "when": { "state": ABSENT, "view": NONE }, "on": LOST_ANSWER,
                  "expect": { "answer": format!("None: {server} does the work, its answer is lost, and {client} gives up."),
                              "next": { "state": ONCE, "view": UNKNOWN } } },
                { "id": "resend-before-run", "when": { "state": ABSENT, "view": UNKNOWN }, "on": [RESEND, LATE_RESEND],
                  "expect": { "answer": runs, "next": { "state": ONCE, "view": DONE } },
                  "see": self.server.party.see },
                { "id": "resend-after-run", "when": { "state": ONCE, "view": UNKNOWN },
                  "on": if self.lists(Fault::ResendLate) { vec![RESEND, LATE_RESEND] } else { vec![RESEND] },
                  "expect": { "answer": format!("The answer {server} has already: it does nothing again."),
                              "next": { "state": ONCE, "view": DONE } },
                  "see": self.server.party.see },
                { "id": "resend-lost", "when": { "state": [ABSENT, ONCE], "view": UNKNOWN }, "on": LOST_REQUEST,
                  "expect": { "answer": format!("None: the resend never reaches {server}, and {client} gives up again.") } },
                { "id": "resend-answer-lost", "when": { "state": [ABSENT, ONCE], "view": UNKNOWN }, "on": LOST_ANSWER,
                  "expect": { "answer": format!("None: {server} handles the resend, its answer is lost, and {client} gives up again."),
                              "next": { "state": ONCE } } },
                { "id": "resend-needs-a-first", "when": { "view": NONE }, "on": [RESEND, LATE_RESEND],
                  "impossible": format!("A resend comes after a send {client} gave up.") },
                { "id": "another-send-is-a-resend", "when": { "view": UNKNOWN }, "on": SEND,
                  "impossible": format!("{client} has sent the request already: another send is a resend.") },
                { "id": "answered-is-over", "when": { "view": DONE },
                  "impossible": format!("{client} has the answer, and sends the request no more.") },
                { "id": "nothing-done-unseen", "when": { "state": ABSENT, "view": DONE },
                  "impossible": format!("{server} answers only once it did the work.") },
                { "id": "none-means-unsent", "when": { "state": ONCE, "view": NONE },
                  "impossible": format!("{server} does nothing before {client} sends.") },
                { "id": "never-more", "when": { "state": MORE },
                  "impossible": format!("One request is done once: a run in which {server} did it again has broken the contract already.") },
            ],
            "invariants": invariants,
            "recovery": [
                { "id": "resend-in-time", "from": { "view": UNKNOWN }, "by": "retry", "on": RESEND,
                  "says": format!("{client} sends the request again once it gave up, {gives_up} after it sent it. {server} keeps the answer for {keeps} after it did the work."),
                  "see": self.client.party.see },
            ],
        })
    }
}

impl Effect {
    fn refs(&self) -> impl Iterator<Item = Ref> {
        let state = self.state.clone().map(Ref::State);
        state.into_iter().chain(self.see.iter().cloned())
    }
}
