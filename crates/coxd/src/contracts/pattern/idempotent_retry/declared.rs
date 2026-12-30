//! A contract of the pattern as it is declared, in three layers: what an
//! intent must keep (`subject` and `invariants`), what the mechanism is
//! made of (`world`), and how a test reads it on the real thing
//! (`grounding`). [`Declared::contract`] writes out the whole contract it
//! stands for: an invariant for each property, and one for each scenario
//! the property is tried with.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::fields::{Fields, Problems, lasts, one_of, read as read_value, word_of};
use super::scenario::Scenario;
use crate::contracts::contract::{Deadline, MutationSaid, id_wrong, path_wrong};
use crate::contracts::refs::Ref;
use crate::contracts::trace::Effect as Kind;

/// How long after the window a resend that comes too late is sent.
const LATE_BY: u64 = 1_000;

/// A contract of the pattern, read: nothing of it is a word any more.
#[derive(Clone, Debug)]
pub(crate) struct Declared {
    /// What a contract says of itself whatever its pattern, as the
    /// whole contract is to say it.
    whole: Whole,
    /// What the client asks, as `POST /orders`.
    pub operation: String,
    pub subject: Subject,
    pub properties: Vec<Property>,
    pub world: World,
    pub grounding: Grounding,
}

#[derive(Clone, Debug)]
struct Whole {
    title: Option<String>,
    about: Option<String>,
    map: Option<String>,
    repository: Option<String>,
    see: Vec<Ref>,
    paths: Vec<String>,
    mutations: Value,
    /// The contract's own specification, which it has beside the
    /// pattern's.
    model: Option<Value>,
}

/// What the properties are said of: one wish of a person, however many
/// times it is sent.
#[derive(Clone, Debug)]
pub(crate) struct Subject {
    pub id: String,
    pub says: String,
    pub note: Option<String>,
}

/// What must hold of every run.
#[derive(Clone, Debug)]
pub(crate) struct Property {
    pub id: String,
    /// As the contract says it.
    pub says: String,
    pub keeps: Keeps,
    /// The effect it counts, by its place in the contract's counts.
    pub of: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keeps {
    /// No intent makes more than one.
    AtMostOnce,
    /// An intent whose answer the client read made one.
    OnceAcknowledged,
    /// There are `times` for each `per`, by its place in the counts.
    Matches { per: usize, times: u32 },
}

/// The switches the mechanism is made of, by who turns them.
#[derive(Clone, Debug)]
pub(crate) struct World {
    pub person: Person,
    pub client: Client,
    /// What the network may do, in the order it is listed.
    pub faults: Switch<Vec<Fault>>,
    pub server: Server,
}

/// A value of the mechanism, with the code it was read from.
#[derive(Clone, Debug)]
pub(crate) struct Switch<T> {
    pub is: T,
    /// What it comes to, as the contract says it.
    pub says: Option<String>,
    pub why: Option<String>,
    pub at: Vec<Ground>,
}

/// Lines of a file that show what the contract says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ground {
    pub file: String,
    /// The first line and the last, from 1.
    pub lines: (usize, usize),
    /// What is in those lines for as long as they say it.
    pub has: Option<String>,
    /// They are a comment, which no run follows.
    pub comment: bool,
}

/// Who or what takes part.
#[derive(Clone, Debug)]
pub(crate) struct Party {
    pub id: String,
    pub name: String,
    /// Where it runs, by the Map's id.
    pub place: Option<String>,
    pub see: Vec<Ref>,
}

#[derive(Clone, Debug)]
pub(crate) struct Person {
    pub party: Party,
    /// The same thing is asked for again on purpose.
    pub new_intent_same_body: Switch<bool>,
    /// Another terminal asks for the same thing.
    pub same_body_elsewhere: Switch<bool>,
    pub retry_on_error: Switch<Retry>,
}

/// Whether the person sends again when the client shows an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Retry {
    /// Until this long after the first send, or whenever they like.
    Manual {
        within: Option<Deadline>,
    },
    Never,
}

/// What a contract says of it, and whether that is to send again.
const RETRIES: [(&str, bool); 2] = [("manual", true), ("never", false)];

#[derive(Clone, Debug)]
pub(crate) struct Client {
    pub party: Party,
    pub identifies_intent: Switch<Identifies>,
    /// A second tap while a send is under way sends nothing.
    pub double_tap_guard: Switch<bool>,
    /// How long it waits for an answer before it gives up.
    pub timeout: Switch<Deadline>,
    /// How many times it sends again by itself.
    pub auto_retry: Switch<u32>,
}

/// What a request says of the intent it is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Identifies {
    None,
    KeyPerIntent,
}

impl Identifies {
    pub const ALL: [(&'static str, Self); 2] =
        [("none", Self::None), ("key_per_intent", Self::KeyPerIntent)];
}

#[derive(Clone, Debug)]
pub(crate) struct Server {
    pub party: Party,
    pub match_by: Switch<MatchBy>,
    /// How long it looks back for the answer it kept.
    pub window: Switch<Deadline>,
    pub when: Switch<When>,
    /// All that one request makes, and the kept answer, are written at
    /// once or not at all.
    pub same_tx: Switch<bool>,
}

/// What the server takes for the same request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchBy {
    Body,
    Key,
}

impl MatchBy {
    pub const ALL: [(&'static str, Self); 2] = [("body", Self::Body), ("key", Self::Key)];
}

/// Which kept answer the server gives again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    /// Only one it saw was not delivered.
    UndeliveredOnly,
    Any,
    Never,
}

impl When {
    pub const ALL: [(&'static str, Self); 3] = [
        ("undelivered_only", Self::UndeliveredOnly),
        ("any", Self::Any),
        ("never", Self::Never),
    ];
}

/// A switch, for what is told to rest on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Var {
    NewIntentSameBody,
    SameBodyElsewhere,
    RetryOnError,
    IdentifiesIntent,
    DoubleTapGuard,
    Timeout,
    AutoRetry,
    Faults,
    MatchBy,
    Window,
    When,
    SameTx,
}

impl Var {
    /// Where the contract says it, within `world`.
    pub fn key(self) -> &'static str {
        match self {
            Self::NewIntentSameBody => "person.new_intent_same_body",
            Self::SameBodyElsewhere => "person.same_body_elsewhere",
            Self::RetryOnError => "person.retry_on_error",
            Self::IdentifiesIntent => "client.identifies_intent",
            Self::DoubleTapGuard => "client.double_tap_guard",
            Self::Timeout => "client.timeout",
            Self::AutoRetry => "client.auto_retry",
            Self::Faults => "network.faults",
            Self::MatchBy => "server.dedup.match_by",
            Self::Window => "server.dedup.window",
            Self::When => "server.dedup.when",
            Self::SameTx => "server.same_tx",
        }
    }

    /// Every value the switch can have, where it is one of a few.
    pub fn options(self) -> Vec<&'static str> {
        fn words<T>(all: &[(&'static str, T)]) -> Vec<&'static str> {
            all.iter().map(|(word, _)| *word).collect()
        }
        match self {
            Self::NewIntentSameBody
            | Self::SameBodyElsewhere
            | Self::DoubleTapGuard
            | Self::SameTx => vec!["true", "false"],
            Self::RetryOnError => words(&RETRIES),
            Self::IdentifiesIntent => words(&Identifies::ALL),
            Self::MatchBy => words(&MatchBy::ALL),
            Self::When => words(&When::ALL),
            Self::Timeout | Self::AutoRetry | Self::Faults | Self::Window => Vec::new(),
        }
    }
}

/// What the network may do to a request or its answer.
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
}

impl Fault {
    pub const ALL: [(&'static str, Self); 5] = [
        ("request_lost", Self::RequestLost),
        ("answer_lost_closed", Self::AnswerLostClosed),
        ("answer_lost_silent", Self::AnswerLostSilent),
        ("request_late", Self::RequestLate),
        ("request_twice", Self::RequestTwice),
    ];

    /// As a contract lists it.
    pub fn word(self) -> &'static str {
        word_of(&Self::ALL, self)
    }

    /// What happens, in a few words, as the page tells it.
    pub fn says(self) -> &'static str {
        match self {
            Self::RequestLost => "The request is lost before it arrives",
            Self::AnswerLostClosed => "The answer is lost, and the server sees the disconnect",
            Self::AnswerLostSilent => {
                "The answer is lost, but the connection still looks open to the server"
            }
            Self::RequestLate => "The request is handled after the client timed out",
            Self::RequestTwice => "The network delivers the request twice",
        }
    }
}

/// A switch of any value, as it is told.
pub(crate) struct Turned<'d> {
    pub var: Var,
    pub is: String,
    pub says: Option<&'d String>,
    pub why: Option<&'d String>,
    pub at: &'d [Ground],
}

impl<T> Switch<T> {
    fn turned(&self, var: Var, is: impl FnOnce(&T) -> String) -> Turned<'_> {
        Turned {
            var,
            is: is(&self.is),
            says: self.says.as_ref(),
            why: self.why.as_ref(),
            at: &self.at,
        }
    }
}

/// How a test reads what the contract says on the real thing.
#[derive(Clone, Debug)]
pub(crate) struct Grounding {
    /// What is counted: one at least.
    pub counts: Vec<Effect>,
    pub ran_with: Vec<RanWith>,
    pub inputs: Vec<Input>,
    pub real: Vec<Real>,
}

#[derive(Clone, Debug)]
pub(crate) struct Effect {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The Map's state it is a change of, by its id.
    pub state: Option<String>,
    pub see: Vec<Ref>,
    /// Where a test reads it back.
    pub reads: Option<String>,
}

/// A part of the real thing a run was made with.
#[derive(Clone, Debug)]
pub(crate) struct RanWith {
    pub name: String,
    pub is: String,
}

/// What a test puts in the place of a part that is not there.
#[derive(Clone, Debug)]
pub(crate) struct Input {
    pub stands_for: StandsFor,
    pub by: String,
    pub at: Vec<Ground>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandsFor {
    Client,
    Network,
    Disconnect,
    Clock,
}

impl StandsFor {
    pub const ALL: [(&'static str, Self); 4] = [
        ("client", Self::Client),
        ("network", Self::Network),
        ("disconnect", Self::Disconnect),
        ("clock", Self::Clock),
    ];

    pub fn word(self) -> &'static str {
        word_of(&Self::ALL, self)
    }
}

/// A part of the real code a run goes through.
#[derive(Clone, Debug)]
pub(crate) struct Real {
    pub id: String,
    pub name: String,
    pub says: String,
    pub at: Vec<Ground>,
    /// What it does in a scenario, where that is worth saying.
    pub reacts: Vec<(Scenario, Reacts)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Reacts {
    pub says: String,
    pub at: Vec<Ground>,
}

impl World {
    /// Whether an intent may be sent `times` times again.
    pub fn sends_again(&self, times: u32) -> bool {
        self.retries() || self.client.auto_retry.is >= times
    }

    /// Whether the person sends again on an error.
    pub fn retries(&self) -> bool {
        self.person.retry_on_error.is != Retry::Never
    }

    /// How late the person still sends again, if the contract says.
    pub fn within(&self) -> Option<&Deadline> {
        match &self.person.retry_on_error.is {
            Retry::Manual { within } => within.as_ref(),
            Retry::Never => None,
        }
    }

    /// Every switch, by who turns it: by the party, or the network, which
    /// is none.
    pub fn switches(&self) -> [(Option<&Party>, Vec<Turned<'_>>); 4] {
        let flag = |is: &bool| is.to_string();
        let (person, client, server) = (&self.person, &self.client, &self.server);
        let retry = |retry: &Retry| match retry {
            Retry::Manual { within: None } => "manual".to_owned(),
            Retry::Manual {
                within: Some(within),
            } => format!("manual, within {}", within.text),
            Retry::Never => "never".to_owned(),
        };
        let faults = |faults: &Vec<Fault>| {
            let words: Vec<&str> = faults.iter().map(|fault| fault.word()).collect();
            words.join(", ")
        };
        [
            (
                Some(&person.party),
                vec![
                    (person.new_intent_same_body).turned(Var::NewIntentSameBody, flag),
                    (person.same_body_elsewhere).turned(Var::SameBodyElsewhere, flag),
                    person.retry_on_error.turned(Var::RetryOnError, retry),
                ],
            ),
            (
                Some(&client.party),
                vec![
                    (client.identifies_intent).turned(Var::IdentifiesIntent, |is| {
                        word_of(&Identifies::ALL, *is).to_owned()
                    }),
                    (client.double_tap_guard).turned(Var::DoubleTapGuard, flag),
                    client.timeout.turned(Var::Timeout, |is| is.text.clone()),
                    client.auto_retry.turned(Var::AutoRetry, u32::to_string),
                ],
            ),
            (None, vec![self.faults.turned(Var::Faults, faults)]),
            (
                Some(&server.party),
                vec![
                    (server.match_by)
                        .turned(Var::MatchBy, |is| word_of(&MatchBy::ALL, *is).to_owned()),
                    server.window.turned(Var::Window, |is| is.text.clone()),
                    (server.when).turned(Var::When, |is| word_of(&When::ALL, *is).to_owned()),
                    server.same_tx.turned(Var::SameTx, flag),
                ],
            ),
        ]
    }

    pub fn lists(&self, fault: Fault) -> bool {
        self.faults.is.contains(&fault)
    }

    /// How long after the first send the latest resend worth trying is
    /// sent: as late as the person still sends again, or just after the
    /// server stopped looking for the answer it kept, if that is sooner.
    pub fn latest_resend(&self) -> u64 {
        let past = self.server.window.is.millis + LATE_BY;
        self.within().map_or(past, |within| within.millis.min(past))
    }

    /// Whether that one comes when the server looks no more.
    pub fn resends_past_window(&self) -> bool {
        self.latest_resend() > self.server.window.is.millis
    }
}

impl Property {
    /// How many effects of the contract are written when a server that
    /// may stop between its writes stops where the property shows it:
    /// right after the first that the property counts.
    pub fn stops_after(&self) -> usize {
        match self.keeps {
            Keeps::Matches { per, .. } => self.of.min(per) + 1,
            Keeps::AtMostOnce | Keeps::OnceAcknowledged => self.of + 1,
        }
    }

    /// The invariant that the property holds in `scenario`, which only a
    /// run of it is evidence of: without one, a scenario nobody ran would
    /// look verified by the runs of the others.
    pub fn target(&self, scenario: Scenario) -> String {
        format!("{}.{}", self.id, scenario.id())
    }
}

impl Declared {
    /// The Map its parts are on, if it names one.
    pub fn map(&self) -> Option<&str> {
        self.whole.map.as_deref()
    }

    pub fn effects(&self) -> &[Effect] {
        &self.grounding.counts
    }

    /// Every place of the code it rests on.
    pub fn grounds(&self) -> Vec<&Ground> {
        let switches = self.world.switches().into_iter();
        let switches = switches.flat_map(|(_, switches)| switches);
        let inputs = self.grounding.inputs.iter();
        let real = self.grounding.real.iter().flat_map(|real| {
            let reacts = real.reacts.iter().flat_map(|(_, reacts)| &reacts.at);
            real.at.iter().chain(reacts)
        });
        (switches.flat_map(|switch| switch.at))
            .chain(inputs.flat_map(|input| &input.at))
            .chain(real)
            .collect()
    }

    /// The contract with its switches turned by `turn`.
    pub fn turned(&self, turn: impl FnOnce(&mut World)) -> Self {
        let mut turned = self.clone();
        turn(&mut turned.world);
        turned
    }

    /// The scenarios of `property`, in the order of the table.
    pub fn scenarios(&self, property: &Property) -> Vec<Scenario> {
        Scenario::of(&self.world)
            .filter(|scenario| scenario.tries(property.keeps))
            .collect()
    }

    /// How many of each effect the work of one request makes, in the
    /// contract's order: one, unless a property says they come in other
    /// numbers.
    pub fn amounts(&self) -> Vec<u32> {
        amounts(&self.properties, self.effects().len())
    }

    /// The whole contract it stands for, as JSON.
    ///
    /// The text of an invariant is what its evidence is fresh by, so it
    /// is told from what a run is judged by alone: neither rewording a
    /// property nor turning a switch makes what the code did untrue.
    pub fn contract(&self) -> Value {
        let mut invariants = Vec::new();
        for property in &self.properties {
            let holds = self.holds(property);
            invariants.push(json!({ "id": property.id, "says": format!("{holds}.") }));
            for scenario in self.scenarios(property) {
                let when = scenario.when(self);
                invariants.push(json!({
                    "id": property.target(scenario), "says": format!("{holds}, when {when}."),
                }));
            }
        }
        let Whole {
            title,
            about,
            map,
            repository,
            see,
            paths,
            mutations,
            model,
        } = &self.whole;
        json!({
            "title": title, "about": about, "map": map, "repository": repository, "see": see,
            "paths": paths, "mutations": mutations, "invariants": invariants,
            "model": model,
        })
    }

    /// What `property` asks, in plain English and without the last stop.
    pub fn holds(&self, property: &Property) -> String {
        let of = &self.effects()[property.of];
        match property.keeps {
            Keeps::AtMostOnce => format!("One intent makes no more than {}", of.counted(1)),
            Keeps::OnceAcknowledged => {
                format!(
                    "An intent whose answer was read made {} or more",
                    of.counted(1)
                )
            }
            Keeps::Matches { per, times } => format!(
                "For each {} there {} {}",
                self.effects()[per].named(),
                if times == 1 { "is" } else { "are" },
                of.counted(times)
            ),
        }
    }
}

/// How many of `count` effects one run of the work makes, as
/// `properties` tell: each `matches` says one by another.
fn amounts(properties: &[Property], count: usize) -> Vec<u32> {
    let mut amounts = vec![1_u32; count];
    // What is told by one that is told by another settles in as many
    // rounds as there are effects.
    for _ in 0..count {
        for property in properties {
            if let Keeps::Matches { per, times } = property.keeps {
                amounts[property.of] = amounts[per].saturating_mul(times);
            }
        }
    }
    amounts
}

/// Where each key of the form before this one went.
const MOVED: [(&str, &str); 4] = [
    (
        "client",
        "the client is `world.client` now, and its `gives_up` is `world.client.timeout`",
    ),
    (
        "server",
        "the server is `world.server` now, its `keeps` is `world.server.dedup.window`, and its \
         `replays` is `world.server.dedup.when`, where `undelivered` is `undelivered_only`",
    ),
    (
        "effects",
        "what is counted is `grounding.counts` now, and what must hold of it, with the `times` of \
         an effect, is in `invariants`",
    ),
    (
        "faults",
        "the faults are `world.network.faults` now, without `resend_late`, which follows from \
         `world.person.retry_on_error`",
    ),
];

/// Reads a contract of the pattern.
///
/// # Errors
///
/// Every problem of it, each with where it is.
pub(crate) fn read(text: &str) -> Result<Declared, Vec<String>> {
    let said: Map<String, Value> =
        serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
    let moved: Vec<String> = MOVED
        .iter()
        .filter(|(key, _)| said.contains_key(*key))
        .map(|(key, now)| format!("{key}: {now}"))
        .collect();
    if !moved.is_empty() {
        return Err(moved);
    }
    let problems = Problems::default();
    let mut fields = Fields::whole(said, &problems);
    let declared = declared(&mut fields);
    fields.done();
    match declared {
        Some(declared) if problems.none() => Ok(declared),
        _ => Err(problems.into_all()),
    }
}

fn declared(said: &mut Fields<'_>) -> Option<Declared> {
    said.take("pattern");
    let whole = Whole {
        title: said.may("title"),
        about: said.may("about"),
        map: said.may("map"),
        repository: said.may("repository"),
        see: said.may("see").unwrap_or_default(),
        paths: said.may("paths").unwrap_or_default(),
        mutations: json!(
            said.may::<Vec<MutationSaid>>("mutations")
                .unwrap_or_default()
        ),
        model: said.take("model"),
    };
    let operation = said.text("operation", "say what the client asks, as `POST /orders`");
    let subject = said
        .object("subject", "say what one intent is, with `id` and `says`")
        .and_then(subject);
    let world = said
        .object(
            "world",
            "say the switches of `person`, `client`, `network` and `server`",
        )
        .and_then(world);
    let grounding = said.object(
        "grounding",
        "say what a test counts, in `counts`, and what it ran with",
    );
    let grounding = grounding.and_then(|said| grounding_of(said, world.as_ref()));
    let effects = grounding.as_ref().map(|grounding| &grounding.counts);
    let properties = properties(said, effects);
    Some(Declared {
        whole,
        operation: operation?,
        subject: subject?,
        properties: properties?,
        world: world?,
        grounding: grounding?,
    })
}

fn subject(mut said: Fields<'_>) -> Option<Subject> {
    let id = id(&mut said);
    let says = said.text("says", "say what one intent is");
    let note = said.may("note");
    said.done();
    Some(Subject {
        id: id?,
        says: says?,
        note,
    })
}

/// The id `said` has to have.
fn id(said: &mut Fields<'_>) -> Option<String> {
    let id: String = said.need("id", "say the id a run and a page name it by")?;
    if let Some(why) = id_wrong(&id) {
        said.wrong("id", &format!(": {why}"));
        return None;
    }
    Some(id)
}

/// The properties, of which `effects` is what they may count, if that
/// reads.
fn properties(said: &mut Fields<'_>, effects: Option<&Vec<Effect>>) -> Option<Vec<Property>> {
    const WORDS: [(&str, Option<Keeps>); 3] = [
        ("at_most_once", Some(Keeps::AtMostOnce)),
        ("once_acknowledged", Some(Keeps::OnceAcknowledged)),
        ("matches", None),
    ];
    let place_of = |fields: &Fields<'_>, key: &str, id: &str| {
        let at = effects?.iter().position(|effect| effect.id == id);
        if at.is_none() {
            fields.wrong(
                key,
                &format!(" is `{id}`, which `grounding.counts` does not count"),
            );
        }
        at
    };
    if !said.has("invariants") {
        said.wrong("invariants", " is missing: say what each intent must keep");
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut all = Vec::new();
    let mut whole = true;
    let listed = said.objects("invariants");
    if listed.is_empty() {
        said.wrong("invariants", " is empty: say what each intent must keep");
    }
    for mut said in listed {
        let id = id(&mut said);
        if let Some(id) = &id {
            // A scenario's own invariant is told from it after a `.`.
            if id.contains('.') {
                said.wrong(
                    "id",
                    &format!(" is `{id}`: a `.` parts a property from its scenario"),
                );
            }
            if !seen.insert(id.clone()) {
                said.wrong("id", &format!(" is `{id}`, which another invariant has"));
            }
        }
        let says = said.text("says", "say what must hold");
        let keeps = said.word("keeps", &WORDS, "say what kind of property it is");
        let of: Option<String> = said.need("of", "say which of `grounding.counts` it counts");
        let of = of.and_then(|of| place_of(&said, "of", &of));
        let keeps = match keeps {
            Some(None) => {
                let per: Option<String> = said.need("per", "say what `of` is counted against");
                let per = per.and_then(|per| place_of(&said, "per", &per));
                if per.is_some() && per == of {
                    said.wrong("per", " is what `of` is: nothing is counted against itself");
                }
                let times = said.may::<u32>("times").unwrap_or(1);
                if times == 0 {
                    said.wrong(
                        "times",
                        " is 0: say how many of `of` there are for one `per`",
                    );
                }
                per.map(|per| Keeps::Matches { per, times })
            }
            keeps => keeps.flatten(),
        };
        said.done();
        match (id, says, keeps, of) {
            (Some(id), Some(says), Some(keeps), Some(of)) => all.push(Property {
                id,
                says,
                keeps,
                of,
            }),
            _ => whole = false,
        }
    }
    if let (true, Some(effects)) = (whole, effects) {
        let amounts = amounts(&all, effects.len());
        for (index, property) in all.iter().enumerate() {
            let makes = amounts[property.of];
            if property.keeps == Keeps::AtMostOnce && makes != 1 {
                said.problems().push(format!(
                    "invariants[{index}] ({}): `{}` is to be made at most once, and another \
                     invariant has one request make {makes}",
                    property.id, effects[property.of].id
                ));
            }
        }
    }
    whole.then_some(all)
}

fn world(mut said: Fields<'_>) -> Option<World> {
    let person = said
        .object(
            "person",
            "say what who asks does, with `new_intent_same_body`, `same_body_elsewhere` and \
             `retry_on_error`",
        )
        .and_then(person);
    let client = said
        .object(
            "client",
            "say how the client sends, with `identifies_intent`, `double_tap_guard`, `timeout` \
             and `auto_retry`",
        )
        .and_then(client);
    let faults = said
        .object("network", "say what it may do, in `faults`")
        .and_then(network);
    let server = said
        .object(
            "server",
            "say how the server tells a resend, with `dedup` and `same_tx`",
        )
        .and_then(server);
    let problems = said.problems();
    said.done();
    let world = World {
        person: person?,
        client: client?,
        faults: faults?,
        server: server?,
    };
    world.together(problems);
    Some(world)
}

/// Another value of a switch by which the server tells a resend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Other {
    When(When),
    MatchBy(MatchBy),
}

impl Other {
    pub(super) fn all(world: &World) -> Vec<Self> {
        let when = When::ALL.iter().map(|(_, when)| *when);
        let when = when.filter(|when| *when != world.server.when.is);
        let match_by = MatchBy::ALL.iter().map(|(_, match_by)| *match_by);
        let match_by = match_by.filter(|match_by| *match_by != world.server.match_by.is);
        when.map(Self::When)
            .chain(match_by.map(Self::MatchBy))
            .collect()
    }

    pub(super) fn turn(self, world: &mut World) {
        match self {
            Self::When(when) => world.server.when.is = when,
            Self::MatchBy(match_by) => world.server.match_by.is = match_by,
        }
    }

    pub(super) fn var(self) -> Var {
        match self {
            Self::When(_) => Var::When,
            Self::MatchBy(_) => Var::MatchBy,
        }
    }

    /// As the contract would say it.
    pub(super) fn code(self) -> String {
        match self {
            Self::When(when) => format!("`when: {}`", word_of(&When::ALL, when)),
            Self::MatchBy(match_by) => {
                format!("`match_by: {}`", word_of(&MatchBy::ALL, match_by))
            }
        }
    }
}

impl World {
    /// What its switches cannot be together.
    fn together(&self, problems: &Problems) {
        let parties = [
            ("person", &self.person.party.id),
            ("client", &self.client.party.id),
            ("server", &self.server.party.id),
        ];
        for (index, (place, id)) in parties.iter().enumerate() {
            if let Some((other, _)) = parties[..index].iter().find(|(_, other)| other == id) {
                problems.push(format!(
                    "world.{place}.id is `{id}`, which world.{other} has too"
                ));
            }
        }
        if self.server.match_by.is == MatchBy::Key
            && self.client.identifies_intent.is != Identifies::KeyPerIntent
        {
            problems.push(
                "world.server.dedup.match_by is `key`, and world.client.identifies_intent is \
                 `none`: the request has no key to match by. Say `key_per_intent` there, or \
                 `body` here"
                    .to_owned(),
            );
        }
        let (timeout, window) = (&self.client.timeout.is, &self.server.window.is);
        if self.sends_again(1) && timeout.millis >= window.millis {
            problems.push(format!(
                "world.client.timeout is {} and world.server.dedup.window is {}: the answer is \
                 forgotten before anything is sent again",
                timeout.text, window.text
            ));
        }
        if let Some(within) = self.within()
            && within.millis <= timeout.millis
        {
            problems.push(format!(
                "world.person.retry_on_error.within is {} and world.client.timeout is {}: no \
                 error is shown by then to send again on",
                within.text, timeout.text
            ));
        }
    }
}

fn party(said: &mut Fields<'_>) -> Option<Party> {
    let id = id(said);
    let name = said.may("name");
    let place = said.may("place");
    let see = said.may("see").unwrap_or_default();
    let id = id?;
    Some(Party {
        name: name.unwrap_or_else(|| id.clone()),
        id,
        place,
        see,
    })
}

fn person(mut said: Fields<'_>) -> Option<Person> {
    let party = party(&mut said);
    let new_intent_same_body = flag(
        &mut said,
        "new_intent_same_body",
        "say whether the same thing is asked for again on purpose, `true` or `false`",
    );
    let same_body_elsewhere = flag(
        &mut said,
        "same_body_elsewhere",
        "say whether another terminal asks for the same thing, `true` or `false`",
    );
    let retry = switched(
        &mut said,
        "retry_on_error",
        "say whether an error is answered by sending again, `manual` or `never`",
        |place, value, rest| {
            let manual = one_of(place, &value, &RETRIES, rest.problems())?;
            let within: Option<String> = rest.may("within");
            let within = match within {
                Some(_) if !manual => {
                    rest.wrong("within", " is said of `never`: nothing is sent again");
                    return None;
                }
                Some(within) => Some(lasts(&rest.at("within"), &within, rest.problems())?),
                None => None,
            };
            Some(if manual {
                Retry::Manual { within }
            } else {
                Retry::Never
            })
        },
    );
    said.done();
    Some(Person {
        party: party?,
        new_intent_same_body: new_intent_same_body?,
        same_body_elsewhere: same_body_elsewhere?,
        retry_on_error: retry?,
    })
}

fn client(mut said: Fields<'_>) -> Option<Client> {
    let party = party(&mut said);
    let identifies_intent = word(
        &mut said,
        "identifies_intent",
        "say what a request tells of its intent, `none` or `key_per_intent`",
        &Identifies::ALL,
    );
    let double_tap_guard = flag(
        &mut said,
        "double_tap_guard",
        "say whether a second tap sends nothing while a send is under way, `true` or `false`",
    );
    let timeout = duration(
        &mut said,
        "timeout",
        "say how long the client waits for an answer, as `10s`",
    );
    let auto_retry = switched(
        &mut said,
        "auto_retry",
        "say how many times the client sends again by itself, `0` for never",
        |place, value, rest| read_value(place, value, rest.problems()),
    );
    said.done();
    Some(Client {
        party: party?,
        identifies_intent: identifies_intent?,
        double_tap_guard: double_tap_guard?,
        timeout: timeout?,
        auto_retry: auto_retry?,
    })
}

fn network(mut said: Fields<'_>) -> Option<Switch<Vec<Fault>>> {
    let faults = switched(
        &mut said,
        "faults",
        "say what may go wrong, `[]` for nothing",
        |place, value, rest| {
            let words: Vec<Value> = read_value(place, value, rest.problems())?;
            let mut faults = Vec::new();
            let mut whole = true;
            for (index, word) in words.iter().enumerate() {
                let place = format!("{place}[{index}]");
                if word.as_str() == Some("resend_late") {
                    rest.problems().push(format!(
                        "{place} is `resend_late`: a late resend follows from \
                         world.person.retry_on_error, and how late from its `within`"
                    ));
                    whole = false;
                    continue;
                }
                match one_of(&place, word, &Fault::ALL, rest.problems()) {
                    Some(fault) if faults.contains(&fault) => {
                        rest.problems()
                            .push(format!("{place} is {word}, which is listed before"));
                    }
                    Some(fault) => faults.push(fault),
                    None => whole = false,
                }
            }
            whole.then_some(faults)
        },
    );
    said.done();
    faults
}

fn server(mut said: Fields<'_>) -> Option<Server> {
    let party = party(&mut said);
    let dedup = said.object(
        "dedup",
        "say how a resend is told, with `match_by`, `window` and `when`",
    );
    let dedup = dedup.and_then(|mut said| {
        let match_by = word(
            &mut said,
            "match_by",
            "say what makes two requests the same, `body` or `key`",
            &MatchBy::ALL,
        );
        let window = duration(
            &mut said,
            "window",
            "say how long the server looks back for the answer it kept, as `30s`",
        );
        let when = word(
            &mut said,
            "when",
            "say which kept answer is given again, `undelivered_only`, `any` or `never`",
            &When::ALL,
        );
        said.done();
        Some((match_by?, window?, when?))
    });
    let same_tx = flag(
        &mut said,
        "same_tx",
        "say whether all that a request makes is written at once, `true` or `false`",
    );
    said.done();
    let (match_by, window, when) = dedup?;
    Some(Server {
        party: party?,
        match_by,
        window,
        when,
        same_tx: same_tx?,
    })
}

/// The switch `key`, its value bare or in an object with what grounds
/// it. `read` is given where the value is, the value, and the object's
/// other keys.
fn switched<T>(
    said: &mut Fields<'_>,
    key: &str,
    say: &str,
    read: impl FnOnce(&str, Value, &mut Fields<'_>) -> Option<T>,
) -> Option<Switch<T>> {
    let place = said.at(key);
    let mut rest = match said.taken(key, say)? {
        Value::Object(object) => Fields::of(place.clone(), Value::Object(object), said.problems())?,
        bare => {
            let alone = Map::from_iter([("is".to_owned(), bare)]);
            Fields::of(place.clone(), Value::Object(alone), said.problems())?
        }
    };
    let is = rest
        .taken("is", say)
        .and_then(|is| read(&place, is, &mut rest));
    let (says, why) = (rest.may("says"), rest.may("why"));
    let at = grounds(&mut rest, "at");
    rest.done();
    Some(Switch {
        is: is?,
        says,
        why,
        at,
    })
}

fn flag(said: &mut Fields<'_>, key: &str, say: &str) -> Option<Switch<bool>> {
    switched(said, key, say, |place, value, rest| {
        read_value(place, value, rest.problems())
    })
}

fn word<T: Copy>(
    said: &mut Fields<'_>,
    key: &str,
    say: &str,
    all: &[(&str, T)],
) -> Option<Switch<T>> {
    switched(said, key, say, |place, value, rest| {
        one_of(place, &value, all, rest.problems())
    })
}

fn duration(said: &mut Fields<'_>, key: &str, say: &str) -> Option<Switch<Deadline>> {
    switched(said, key, say, |place, value, rest| {
        let text: String = read_value(place, value, rest.problems())?;
        lasts(place, &text, rest.problems())
    })
}

/// The lines `key` names, one place or a list of them.
fn grounds(said: &mut Fields<'_>, key: &str) -> Vec<Ground> {
    let place = said.at(key);
    let all = match said.take(key) {
        None => return Vec::new(),
        Some(Value::Array(all)) => {
            let each = all.into_iter().enumerate();
            each.map(|(index, one)| (format!("{place}[{index}]"), one))
                .collect()
        }
        Some(one) => vec![(place, one)],
    };
    let read = all.into_iter().filter_map(|(place, value)| {
        let mut said = Fields::of(place, value, said.problems())?;
        let code: Option<String> =
            said.need("code", "say a file and its lines, as `src/rules.ts:22-26`");
        let has: Option<String> = said.may("has");
        let comment = said.may("comment").unwrap_or(false);
        let lines = code.and_then(|code| {
            let lines = lines_of(&code);
            if lines.is_none() {
                said.wrong(
                    "code",
                    &format!(" is `{code}`: write a file and its lines, as `src/rules.ts:22-26`"),
                );
            }
            lines
        });
        if let Some((file, _)) = &lines
            && let Some(why) = path_wrong(file)
        {
            said.wrong("code", &format!(": `{file}` {why}"));
        }
        said.done();
        let (file, lines) = lines?;
        Some(Ground {
            file,
            lines,
            has,
            comment,
        })
    });
    read.collect()
}

/// The file and the lines of `code`, as `src/rules.ts:22-26` or
/// `src/rules.ts:22`.
fn lines_of(code: &str) -> Option<(String, (usize, usize))> {
    let (file, lines) = code.rsplit_once(':')?;
    let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
    let (from, to) = (from.parse().ok()?, to.parse().ok()?);
    (!file.is_empty() && from > 0 && from <= to).then(|| (file.to_owned(), (from, to)))
}

fn grounding_of(mut said: Fields<'_>, world: Option<&World>) -> Option<Grounding> {
    let counts = counts(&mut said);
    let ran_with = said.objects("ran_with").into_iter().filter_map(|mut said| {
        let name = said.text("name", "say which part it is");
        let is = said.text("is", "say what the run was made with");
        said.done();
        Some(RanWith {
            name: name?,
            is: is?,
        })
    });
    let ran_with = ran_with.collect();
    let inputs = said.objects("inputs").into_iter().filter_map(|mut said| {
        let stands_for = said.word(
            "stands_for",
            &StandsFor::ALL,
            "say what the test plays, `client`, `network`, `disconnect` or `clock`",
        );
        let by = said.text("by", "say what plays it");
        let at = grounds(&mut said, "at");
        said.done();
        Some(Input {
            stands_for: stands_for?,
            by: by?,
            at,
        })
    });
    let inputs = inputs.collect();
    let real = said.objects("real").into_iter();
    let real = real.filter_map(|said| real_of(said, world)).collect();
    said.done();
    Some(Grounding {
        counts: counts?,
        ran_with,
        inputs,
        real,
    })
}

fn counts(said: &mut Fields<'_>) -> Option<Vec<Effect>> {
    let mut seen = BTreeSet::new();
    let mut whole = true;
    let mut counts = Vec::new();
    let listed = said.objects("counts");
    if listed.is_empty() {
        said.wrong(
            "counts",
            " names nothing: say what a test counts, as orders",
        );
        return None;
    }
    for mut said in listed {
        let id = id(&mut said);
        if let Some(id) = id.as_ref().filter(|id| !seen.insert((*id).clone())) {
            said.wrong("id", &format!(" is `{id}`, which is counted before"));
        }
        let name: Option<String> = said.may("name");
        let kind = said.need("effect", "say what kind of change it is, as `commit`");
        let state = said.may("state");
        let see = said.may("see").unwrap_or_default();
        let reads = said.may("reads");
        said.done();
        match (id, kind) {
            (Some(id), Some(kind)) => counts.push(Effect {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                kind,
                state,
                see,
                reads,
            }),
            _ => whole = false,
        }
    }
    whole.then_some(counts)
}

fn real_of(mut said: Fields<'_>, world: Option<&World>) -> Option<Real> {
    let id = id(&mut said);
    let name: Option<String> = said.may("name");
    let says = said.text("says", "say what it does");
    let at = grounds(&mut said, "at");
    let reacts: Map<String, Value> = said.may("reacts").unwrap_or_default();
    let reacts = reacts.into_iter().filter_map(|(word, value)| {
        let place = format!("{}.{word}", said.at("reacts"));
        let scenario = Scenario::named(&word);
        if let Some(world) = world
            && !scenario.is_some_and(|scenario| scenario.is_of(world))
        {
            let all: Vec<String> = Scenario::of(world)
                .map(|one| format!("`{}`", one.id()))
                .collect();
            said.problems().push(format!(
                "{place}: the contract has no such scenario, it has {}",
                all.join(", ")
            ));
        }
        let mut said = Fields::of(place, value, said.problems())?;
        let says = said.text("says", "say what it does then");
        let at = grounds(&mut said, "at");
        said.done();
        Some((scenario?, Reacts { says: says?, at }))
    });
    let reacts = reacts.collect();
    said.done();
    let id = id?;
    Some(Real {
        name: name.unwrap_or_else(|| id.clone()),
        id,
        says: says?,
        at,
        reacts,
    })
}
