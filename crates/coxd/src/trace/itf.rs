//! ITF, the trace format Apalache defines and Quint writes too: the
//! variables of a specification, and the value of each in each state of
//! a run. It is read as it is written. Alone, it draws as one band of
//! its variables ([`alone`]); a lens (see [`super::lens`]) reads lanes
//! out of it, by paths into its values ([`at`]).

use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::drawn::{
    About, BandKind, Form, Held, START, Said, Sheet, SheetBand, SheetRow, SheetStep,
};

/// The variable Quint writes the action taken into, with `--mbt`.
pub(super) const ACTION: &str = "mbt::actionTaken";
/// The variable Quint writes what an action picked into, with `--mbt`.
const PICKS: &str = "mbt::nondetPicks";
/// What Quint's own variables start with.
const QUINT: &str = "mbt::";
/// What of `#meta` is shown as where the trace is from, each under its
/// key there after `#meta.`: its `source` is the specification's file,
/// not what a trace's own `about.source` is, and its `status` is what
/// the tool that ran the specification found, of an invariant the file
/// does not name.
const META: &[&str] = &["source", "status", "description", "timestamp"];
/// What the description Quint and Apalache stamp a trace with starts
/// with, as "Created by Quint on Mon Dec 14 2026": it says nothing of
/// the trace.
const STAMP: &str = "Created by ";

/// An ITF trace: its variables, and each state's value of each.
pub(super) struct Itf {
    pub meta: Vec<Said>,
    /// What its `#meta.description` says it is, unless a tool's stamp.
    pub description: Option<String>,
    pub vars: Vec<String>,
    pub states: Vec<Map<String, Value>>,
    /// The state the last one goes back to, of a run that loops.
    pub loops_to: Option<usize>,
}

/// Reads an ITF trace.
///
/// # Errors
///
/// Every problem of it, each with where it is.
pub(super) fn read(text: &str) -> Result<Itf, Vec<String>> {
    let value: Value = serde_json::from_str(text).map_err(|error| vec![error.to_string()])?;
    let mut problems = Vec::new();
    let vars: Option<Vec<String>> = value
        .get("vars")
        .and_then(Value::as_array)
        .and_then(|vars| {
            let names = vars.iter().map(|name| name.as_str().map(str::to_owned));
            names.collect()
        });
    if vars.is_none() {
        problems.push("vars: an ITF trace names its variables".to_owned());
    }
    let vars = vars.unwrap_or_default();
    let states: Option<Vec<Map<String, Value>>> = value
        .get("states")
        .and_then(Value::as_array)
        .filter(|states| !states.is_empty())
        .and_then(|states| {
            states
                .iter()
                .map(|state| state.as_object().cloned())
                .collect()
        });
    if states.is_none() {
        problems.push("states: an ITF trace has its states, at least one".to_owned());
    }
    let states = states.unwrap_or_default();
    for (index, state) in states.iter().enumerate() {
        for name in vars.iter().filter(|name| !state.contains_key(*name)) {
            problems.push(format!(
                "states[{index}]: no value of the variable `{name}`"
            ));
        }
    }
    let loops_to = value.get("loop").and_then(|to| {
        let state = to.as_u64().and_then(|to| usize::try_from(to).ok());
        let state = state.filter(|to| *to < states.len());
        if state.is_none() {
            problems.push(format!("loop: no state {}", render(to)));
        }
        state
    });
    if !problems.is_empty() {
        return Err(problems);
    }
    let said = |name: &str| value.get("#meta")?.get(name).map(render);
    let meta = META
        .iter()
        .filter_map(|name| {
            Some(Said {
                name: format!("#meta.{name}"),
                value: said(name)?,
            })
        })
        .collect();
    let description = said("description").filter(|text| !text.starts_with(STAMP));
    Ok(Itf {
        meta,
        description,
        vars,
        states,
        loops_to,
    })
}

/// `value` as Quint writes it: `0`, `placed`, `Waiting`, `Some(3)`,
/// `{ view: Idle, deadline: 0 }`, `Set(1, 2)`, `Map("a" -> 1)`,
/// `(1, "b")`. A text is bare when it is the whole value, and quoted
/// inside another.
pub(super) fn render(value: &Value) -> String {
    rendered(value, true)
}

fn rendered(value: &Value, whole: bool) -> String {
    let inside = |values: &[Value]| -> Vec<String> {
        values.iter().map(|value| rendered(value, false)).collect()
    };
    let list = |of: &str| value.get(of).and_then(Value::as_array);
    match value {
        Value::String(text) if whole => text.clone(),
        Value::Array(values) => format!("[{}]", inside(values).join(", ")),
        Value::Object(record) => {
            if let Some(number) = value.get("#bigint").and_then(Value::as_str) {
                number.to_owned()
            } else if let Some(values) = list("#tup") {
                format!("({})", inside(values).join(", "))
            } else if let Some(values) = list("#set") {
                let mut values = inside(values);
                values.sort();
                format!("Set({})", values.join(", "))
            } else if let Some(pairs) = list("#map") {
                let mut pairs: Vec<String> = pairs
                    .iter()
                    .filter_map(|pair| match pair.as_array()?.as_slice() {
                        [key, value] => Some(format!(
                            "{} -> {}",
                            rendered(key, false),
                            rendered(value, false)
                        )),
                        _ => None,
                    })
                    .collect();
                pairs.sort();
                format!("Map({})", pairs.join(", "))
            } else if let Some(text) = value.get("#unserializable").and_then(Value::as_str) {
                text.to_owned()
            } else if let (2, Some(Value::String(tag)), Some(inner)) =
                (record.len(), record.get("tag"), record.get("value"))
            {
                // A variant with nothing in it is written by its name.
                if list_of(inner, "#tup").is_some_and(<[Value]>::is_empty) {
                    tag.clone()
                } else {
                    format!("{tag}({})", rendered(inner, false))
                }
            } else {
                let fields: Vec<String> = record
                    .iter()
                    .map(|(name, value)| format!("{name}: {}", rendered(value, false)))
                    .collect();
                if fields.is_empty() {
                    "{}".to_owned()
                } else {
                    format!("{{ {} }}", fields.join(", "))
                }
            }
        }
        other => other.to_string(),
    }
}

fn list_of<'v>(value: &'v Value, of: &str) -> Option<&'v [Value]> {
    value.get(of).and_then(Value::as_array).map(Vec::as_slice)
}

/// `value` as a number, if it is one: JSON's, or ITF's big one.
pub(super) fn number(value: &Value) -> Option<f64> {
    match value.get("#bigint") {
        Some(big) => big.as_str()?.parse().ok(),
        None => value.as_f64(),
    }
}

/// A path into a state, as a lens writes it: a variable's name, alone,
/// or first in a list, then keys: a text is a record's field or a map's
/// key, a number an index of a list or a tuple or a map's key, and
/// anything else a map's key, as ITF writes the value. Of a sum type,
/// `"value"` is what the variant holds.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "Value")]
pub(super) struct Path {
    pub var: String,
    pub keys: Vec<Value>,
}

impl TryFrom<Value> for Path {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        match value {
            Value::String(var) => Ok(Self {
                var,
                keys: Vec::new(),
            }),
            Value::Array(mut keys) if keys.first().is_some_and(Value::is_string) => {
                let var = keys.remove(0);
                Ok(Self {
                    var: var.as_str().unwrap_or_default().to_owned(),
                    keys,
                })
            }
            _ => Err(
                "a path is a variable's name, or a list of a variable's name and the keys \
                      into its value"
                    .to_owned(),
            ),
        }
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.var)?;
        for key in &self.keys {
            match key {
                Value::String(field) => write!(f, ".{field}")?,
                other => write!(f, "[{}]", render(other))?,
            }
        }
        Ok(())
    }
}

/// What `path` leads to in `state`, if anything.
pub(super) fn at<'v>(state: &'v Map<String, Value>, path: &Path) -> Option<&'v Value> {
    inside(state.get(&path.var)?, &path.keys)
}

/// What `keys` lead to inside `value`, if anything.
pub(super) fn inside<'v>(mut value: &'v Value, keys: &[Value]) -> Option<&'v Value> {
    for key in keys {
        let index = || key.as_u64().and_then(|index| usize::try_from(index).ok());
        value = if let Some(pairs) = list_of(value, "#map") {
            pairs
                .iter()
                .filter_map(|pair| match pair.as_array()?.as_slice() {
                    [of, value] => Some((of, value)),
                    _ => None,
                })
                .find(|(of, _)| render(of) == render(key))
                .map(|(_, value)| value)?
        } else if let Some(values) = list_of(value, "#tup") {
            values.get(index()?)?
        } else if let Some(values) = value.as_array() {
            values.get(index()?)?
        } else {
            value.as_object()?.get(key.as_str()?)?
        };
    }
    Some(value)
}

impl Itf {
    /// What the state `index` is called: the action Quint says was taken
    /// into it, if it says.
    pub fn action(&self, index: usize) -> Option<String> {
        self.states.get(index)?.get(ACTION).map(render)
    }

    /// What the step into the state `index` is labelled, which is called
    /// `called`, if anything: the first state is the start whatever it is
    /// called, as Quint calls it `init`, and one called nothing is its
    /// number.
    pub fn label(index: usize, called: Option<String>) -> String {
        match (called, index) {
            (_, 0) => START.to_owned(),
            (Some(called), _) => called,
            (None, _) => index.to_string(),
        }
    }

    /// What the action into the state `index` picked, as Quint says it:
    /// each pick by its name, those of nothing left out.
    pub fn picks(&self, index: usize) -> Vec<Said> {
        let picks = self.states.get(index).and_then(|state| state.get(PICKS));
        picks
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(name, pick)| {
                let picked = match pick.get("tag").and_then(Value::as_str) {
                    Some("None") => return None,
                    Some("Some") => pick.get("value")?,
                    _ => pick,
                };
                Some(Said {
                    name: name.clone(),
                    value: render(picked),
                })
            })
            .collect()
    }

    /// Where the trace is from, as its `#meta` says.
    pub fn about(&self) -> About {
        About {
            said: self.meta.clone(),
            ..About::default()
        }
    }
}

/// The ITF trace drawn alone: one band of its variables, Quint's own left
/// out, each state after the first named after the action taken into it,
/// or its number; titled as it describes itself, if it does.
pub(super) fn alone(itf: &Itf) -> Sheet {
    let steps = (0..itf.states.len()).map(|index| SheetStep {
        id: None,
        label: Itf::label(index, itf.action(index)),
        by: None,
        time: None,
        args: itf.picks(index),
        note: None,
        see: Vec::new(),
    });
    let rows = itf
        .vars
        .iter()
        .filter(|name| !name.starts_with(QUINT))
        .map(|name| SheetRow {
            id: name.clone(),
            name: name.clone(),
            effect: None,
            see: Vec::new(),
            held: Held::Values(
                itf.states
                    .iter()
                    .map(|state| state.get(name).map(render))
                    .collect(),
            ),
        });
    Sheet {
        title: itf.description.clone().unwrap_or_default(),
        form: Form::Itf,
        about: itf.about(),
        verdict: None,
        unit: None,
        map: None,
        steps: steps.collect(),
        bands: vec![SheetBand {
            id: "state".to_owned(),
            name: "State".to_owned(),
            kind: BandKind::State,
            place: None,
            see: Vec::new(),
            rows: rows.collect(),
        }],
        messages: Vec::new(),
        loops_to: itf.loops_to,
        binding: None,
        pattern: None,
    }
}
