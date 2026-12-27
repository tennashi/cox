//! A history as JSON Lines: a header, which is a Cox trace's head with
//! no `steps`, and a step a line, appended by each process as it takes
//! it, to one file or to a file of its own. Taken in, it is the text of
//! a Cox trace: the header's keys as they were written, the steps as
//! their lines were, in an order that each actor's own lines and the
//! messages allow, by time between.
//!
//! A run of a pattern is written the same way, an event a line: its
//! header says `run_of`, and its events say which actor takes them and
//! which messages they are about (see [`pattern::acts`]).
//!
//! Nothing here reads a file or knows a project: the same lines give the
//! same text.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use super::cox::Moment;
use super::drawn::Instant;
use crate::contracts::pattern::{self, RUN_OF};

/// A JSON object's keys in the order they were written, each with its
/// value's text as it was written: what is copied into the trace is
/// copied whole.
struct Keys(Vec<(String, String)>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Keyed;
        impl<'de> Visitor<'de> for Keyed {
            type Value = Keys;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
                let mut keys = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Box<RawValue>>()? {
                    keys.push((key, value.get().to_owned()));
                }
                Ok(Keys(keys))
            }
        }
        deserializer.deserialize_map(Keyed)
    }
}

/// A history read and ordered, before anything is written.
#[derive(Debug)]
pub(super) struct History {
    /// Its files, as `about.history` is to name them.
    from: Vec<String>,
    /// The header's keys, as written, each with its value's text; of
    /// `about`, a key of them or not, the text is not used.
    head: Vec<(String, String)>,
    /// The header's `about`, likewise, but for `history`.
    about: Vec<(String, String)>,
    /// Each step's line, in the order taken in.
    steps: Vec<String>,
    /// What was left out, for the caller to be told.
    pub notes: Vec<String>,
}

/// A line that is a step: where it is, its text, and what orders it.
struct Line {
    file: usize,
    /// From 1.
    number: usize,
    text: String,
    by: Option<String>,
    /// Earliest and latest, if it says when.
    at: Option<(f64, f64)>,
    sends: Vec<String>,
    /// The messages it receives or loses.
    takes: Vec<String>,
}

/// Reads the history in `files`, each its name, as it is told and kept,
/// and its text.
///
/// # Errors
///
/// Every problem, each with its file and line: no header or two, a line
/// that does not read and is not a torn last one, some lines with `at`
/// and some without, lines that no order allows.
pub(super) fn read(files: &[(String, String)]) -> Result<History, Vec<String>> {
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    let mut headers = Vec::new();
    let mut lines = Vec::new();
    for (file, (name, text)) in files.iter().enumerate() {
        let torn = !text.ends_with('\n');
        let all: Vec<&str> = text.lines().collect();
        for (index, line) in all.iter().enumerate() {
            let number = index + 1;
            if line.trim().is_empty() {
                continue;
            }
            let said: Map<String, Value> = match serde_json::from_str(line) {
                Ok(said) => said,
                // Its writer was stopped, or is still writing it.
                Err(_) if torn && number == all.len() => {
                    notes.push(format!(
                        "{name}:{number}: the last line is cut short, and was left out"
                    ));
                    continue;
                }
                Err(error) => {
                    problems.push(format!(
                        "{name}:{number}: a line is a JSON object, a step: {error}"
                    ));
                    continue;
                }
            };
            if said.contains_key("actors") || said.contains_key(RUN_OF) {
                headers.push((format!("{name}:{number}"), (*line).to_owned()));
                continue;
            }
            match step(file, number, line, &said) {
                Ok(line) => lines.push(line),
                Err(why) => problems.push(format!("{name}:{number}: {why}")),
            }
        }
    }
    let place = |line: &Line| format!("{}:{}", files[line.file].0, line.number);
    let header = match headers.as_slice() {
        [(at, header)] => head(header)
            .map_err(|why| problems.push(format!("{at}: {why}")))
            .ok(),
        [] => {
            problems.push(
                "no line is the header: a Cox trace's head, with `actors` and no `steps`, or a \
                 run's, with `run_of` and no `events`, as the history's first line"
                    .to_owned(),
            );
            None
        }
        several => {
            let at: Vec<&str> = several.iter().map(|(at, _)| at.as_str()).collect();
            problems.push(format!(
                "a history has one header, the line with `actors` or `run_of`: {} have",
                at.join(" and ")
            ));
            None
        }
    };
    let timed = lines.iter().filter(|line| line.at.is_some()).count();
    if timed != 0 && timed != lines.len() {
        let without: Vec<String> = lines
            .iter()
            .filter(|line| line.at.is_none())
            .map(&place)
            .collect();
        problems.push(format!(
            "every step says `at`, or none does, for the lines to be ordered: {} say none",
            without.join(", ")
        ));
    }
    let ordered = match order(&lines) {
        Ok(ordered) => ordered,
        Err(stuck) => {
            let stuck: Vec<String> = stuck.into_iter().map(|line| place(&lines[line])).collect();
            problems.push(format!(
                "no order has an actor's lines as it wrote them and each message sent before \
                 it is received or lost: {}",
                stuck.join(", ")
            ));
            Vec::new()
        }
    };
    let (Some((head, about)), true) = (header, problems.is_empty()) else {
        return Err(problems);
    };
    Ok(History {
        from: files.iter().map(|(name, _)| name.clone()).collect(),
        head,
        about,
        steps: ordered
            .into_iter()
            .map(|line| lines[line].text.clone())
            .collect(),
        notes,
    })
}

/// The header's keys, and those of its `about`.
#[expect(
    clippy::type_complexity,
    reason = "two lists of a key and its value's text"
)]
fn head(line: &str) -> Result<(Vec<(String, String)>, Vec<(String, String)>), String> {
    let Keys(mut head) = serde_json::from_str(line).map_err(|error| error.to_string())?;
    for (list, one) in [("steps", "step"), ("events", "event")] {
        if head.iter().any(|(key, _)| key == list) {
            return Err(format!(
                "the header has no `{list}`: each {one} is a line of its own"
            ));
        }
    }
    let about = match head.iter().find(|(key, _)| key == "about") {
        None => {
            // After the title, as a trace by hand has it.
            let at = usize::from(head.first().is_some_and(|(key, _)| key == "title"));
            head.insert(at, ("about".to_owned(), String::new()));
            Vec::new()
        }
        Some((_, about)) => {
            let Keys(mut about) =
                serde_json::from_str(about).map_err(|error| format!("about: {error}"))?;
            // Where it is taken in from now, not where it once was.
            about.retain(|(key, _)| key != "history");
            about
        }
    };
    Ok((head, about))
}

/// The line `text`, which says `said`, as a step to be ordered.
fn step(file: usize, number: usize, text: &str, said: &Map<String, Value>) -> Result<Line, String> {
    let moment = |value: &Value| match Moment::try_from(value.clone())? {
        Moment::Number(at) => Ok(at),
        Moment::Date(date) => Instant::date(&date)
            .map(|instant| instant.at)
            .ok_or_else(|| format!("at: `{date}` is no RFC 3339 time")),
    };
    let at = match said.get("at") {
        None | Some(Value::Null) => None,
        Some(Value::Array(pair)) => match pair.as_slice() {
            [earliest, latest] => Some((moment(earliest)?, moment(latest)?)),
            _ => {
                return Err(
                    "at: a step's time is a moment, or a pair of them, `[earliest, latest]`"
                        .to_owned(),
                );
            }
        },
        Some(one) => {
            let at = moment(one)?;
            Some((at, at))
        }
    };
    if let Some(acts) = pattern::acts(said) {
        return Ok(Line {
            file,
            number,
            text: text.trim().to_owned(),
            by: acts.by.map(str::to_owned),
            at,
            sends: acts.sends,
            takes: acts.takes,
        });
    }
    let text_of = |key: &str| said.get(key).and_then(Value::as_str).map(str::to_owned);
    let sends = said.get("sends").and_then(Value::as_array);
    Ok(Line {
        file,
        number,
        text: text.trim().to_owned(),
        by: text_of("by"),
        at,
        sends: sends
            .into_iter()
            .flatten()
            .filter_map(|send| send.get("id")?.as_str().map(str::to_owned))
            .collect(),
        takes: [text_of("receives"), text_of("loses")]
            .into_iter()
            .flatten()
            .collect(),
    })
}

/// The lines in the order they are taken in, each by its place in
/// `lines`: by time, the earliest moment first, then the latest, then
/// the file and the line, except that the lines one actor wrote to one
/// file keep their order, and that the line that sends a message comes
/// before the one that receives or loses it. A clock that says otherwise
/// loses: the times stay as written.
///
/// One file's lines do not keep their order across actors: processes
/// that append to one file do not land in the order they acted in.
///
/// # Errors
///
/// The lines no order allows, as an actor that receives, earlier in its
/// own lines, what it sends later.
fn order(lines: &[Line]) -> Result<Vec<usize>, Vec<usize>> {
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
    let mut waits = vec![0_usize; lines.len()];
    let mut edge = |from: usize, to: usize| {
        after[from].push(to);
        waits[to] += 1;
    };
    let mut last: BTreeMap<(usize, Option<&str>), usize> = BTreeMap::new();
    let mut sender: BTreeMap<&str, Option<usize>> = BTreeMap::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(before) = last.insert((line.file, line.by.as_deref()), index) {
            edge(before, index);
        }
        for message in &line.sends {
            // Two lines that send one id are the reader's to refuse.
            sender
                .entry(message)
                .and_modify(|sender| *sender = None)
                .or_insert(Some(index));
        }
    }
    for (index, line) in lines.iter().enumerate() {
        for message in &line.takes {
            if let Some(Some(sender)) = sender.get(message.as_str())
                && *sender != index
            {
                edge(*sender, index);
            }
        }
    }
    let key = |index: usize| {
        let line = &lines[index];
        let (earliest, latest) = line.at.unwrap_or((0.0, 0.0));
        (earliest, latest, line.file, line.number)
    };
    let first = |a: &usize, b: &usize| {
        let (a, b) = (key(*a), key(*b));
        a.0.total_cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then((a.2, a.3).cmp(&(b.2, b.3)))
    };
    let mut ready: Vec<usize> = (0..lines.len()).filter(|line| waits[*line] == 0).collect();
    let mut ordered = Vec::with_capacity(lines.len());
    while let Some(at) = (0..ready.len()).min_by(|a, b| first(&ready[*a], &ready[*b])) {
        let line = ready.swap_remove(at);
        ordered.push(line);
        for next in &after[line] {
            waits[*next] -= 1;
            if waits[*next] == 0 {
                ready.push(*next);
            }
        }
    }
    if ordered.len() == lines.len() {
        Ok(ordered)
    } else {
        Err((0..lines.len()).filter(|line| waits[*line] > 0).collect())
    }
}

impl History {
    /// How many steps it has.
    pub fn steps(&self) -> usize {
        self.steps.len()
    }

    /// The files it is from, as `about.history` names them.
    pub fn from(&self) -> &[String] {
        &self.from
    }

    /// Whether the header says the commit it was made at.
    fn says_commit(&self) -> bool {
        self.about
            .iter()
            .any(|(key, value)| key == "commit" && value.starts_with('"'))
    }

    /// What the trace calls the list of its lines.
    fn list(&self) -> &'static str {
        if self.head.iter().any(|(key, _)| key == RUN_OF) {
            "events"
        } else {
            "steps"
        }
    }

    /// The trace's text: the header as it was written, with where it was
    /// taken in from as `about.history`, and `commit` as `about.commit`
    /// unless the header says one, then the steps, one a line.
    pub fn text(&self, commit: Option<&str>) -> String {
        let mut about: Vec<(&str, String)> = self
            .about
            .iter()
            .map(|(key, value)| (key.as_str(), value.clone()))
            .collect();
        if let Some(commit) = commit.filter(|_| !self.says_commit()) {
            about.retain(|(key, _)| *key != "commit");
            about.push(("commit", Value::from(commit).to_string()));
        }
        let history = match self.from.as_slice() {
            [one] => Value::from(one.as_str()),
            several => Value::from(several),
        };
        about.push(("history", history.to_string()));
        let about: Vec<String> = about
            .iter()
            .map(|(key, value)| format!("{}:{value}", Value::from(*key)))
            .collect();
        let about = format!("{{{}}}", about.join(","));
        let mut lines = vec!["{".to_owned()];
        for (key, value) in &self.head {
            let value = if key == "about" { &about } else { value };
            lines.push(format!("  {}: {value},", Value::from(key.as_str())));
        }
        let key = self.list();
        match self.steps.split_last() {
            None => lines.push(format!("  \"{key}\": []")),
            Some((last, steps)) => {
                lines.push(format!("  \"{key}\": ["));
                lines.extend(steps.iter().map(|step| format!("    {step},")));
                lines.push(format!("    {last}"));
                lines.push("  ]".to_owned());
            }
        }
        lines.push("}\n".to_owned());
        lines.join("\n")
    }
}
