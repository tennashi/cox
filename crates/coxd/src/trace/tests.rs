use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::testing::TempDir;

mod check;
mod history;
mod pattern;

const ORDER: &str = include_str!("fixtures/order-commit-lost.json");
const LEASE: &str = include_str!("fixtures/lease-takeover.json");
const ITF: &str = include_str!("fixtures/order.itf.json");
const LENS: &str = include_str!("fixtures/order.lens.json");

/// A map the order traces point at: two places, a level of two boxes, a
/// system beside it and a state.
const MAP: &str = r#"{
  "places": { "browser": { "name": "Browser" }, "server": { "name": "Server" } },
  "nodes": {
    "shop": { "name": "Shop" },
    "web": { "name": "Web page", "place": "browser" },
    "orders": { "name": "Orders service", "place": "server" },
    "db": { "name": "Database", "kind": "outside" }
  },
  "top": { "center": "shop", "right": ["db"] },
  "levels": { "shop": { "box": [0, 0, 600, 300], "parts": { "web": [40, 40], "orders": [300, 40] } } },
  "states": { "orders": { "name": "Orders table", "in": "orders" } }
}"#;

/// A project in a folder of the test's own.
struct Project(TempDir);

impl Project {
    fn new() -> Self {
        Self(TempDir::new())
    }

    fn with(files: &[(&str, &str)]) -> Self {
        let project = Self::new();
        for (file, text) in files {
            project.write(file, text);
        }
        project
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// The project, as its files are found.
    fn of(&self) -> crate::named::Project {
        crate::named::Project::of(&self.0)
    }

    /// The trace `name` as a check sees it through its first binding.
    fn observed(&self, name: &str) -> Result<Observed, Unobserved> {
        observed(&self.of(), name).map(|seen| seen.first().clone())
    }

    fn listing(&self) -> Listing {
        listing_of(&self.0)
    }

    fn drawn(&self, name: &str) -> Trace {
        match told(&self.0, name, None) {
            Told::Drawn { trace, .. } => *trace,
            other => panic!("{name} is not drawn: {other:?}"),
        }
    }

    fn problems(&self, name: &str) -> Vec<String> {
        match told(&self.0, name, None) {
            Told::Invalid { problems, .. } => problems,
            other => panic!("{name} reads: {other:?}"),
        }
    }
}

/// The traces of the project in `folder`, as a page that has none is
/// told them.
fn listing_of(folder: &Path) -> Listing {
    match listed(folder, None) {
        Traces::Listed(listing) => listing,
        Traces::Same { tag } => panic!("a page that has no list has the list {tag}"),
    }
}

/// `fixture` with `edit` made to it.
fn edited(fixture: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(fixture).unwrap();
    edit(&mut value);
    value.to_string()
}

/// The problems of the order trace once `edit` is made to it.
fn problems_with(edit: impl FnOnce(&mut Value)) -> Vec<String> {
    Project::with(&[("traces/order.json", &edited(ORDER, edit))]).problems("order")
}

/// The problems of the order model's trace seen through its lens once
/// `edit` is made to the lens.
fn lens_problems_with(edit: impl FnOnce(&mut Value)) -> Vec<String> {
    Project::with(&[
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", &edited(LENS, edit)),
    ])
    .problems("order")
}

/// A word as its JSON has it.
fn word(of: impl serde::Serialize) -> String {
    serde_json::to_value(of)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn cell(cell: &Cell) -> String {
    let waits = |kind: &str, until: &Option<String>, overdue: bool| {
        format!(
            "{kind}<{}{}",
            until.as_deref().unwrap_or_default(),
            if overdue { "!" } else { "" }
        )
    };
    let is = match &cell.is {
        Is::None => "·".to_owned(),
        Is::Value { text } => text.clone(),
        Is::Agrees { text } => format!("={text}"),
        Is::Differs { text, .. } => format!("≠{text}"),
        Is::Pending { until, overdue, .. } => waits("pend", until, *overdue),
        Is::Unknown { until, overdue, .. } => waits("unkn", until, *overdue),
    };
    format!("{}{is}", if cell.changed { "*" } else { "" })
}

/// `trace` as a grid of text: who takes each step, its marks, whether its
/// order is uncertain, then each row's cells, `*` for changed, `=` for
/// agrees, `≠` for differs, `·` for none; the messages; the verdict.
fn grid(trace: &Trace) -> String {
    let line = |name: &str, cells: Vec<String>| {
        let cells: Vec<String> = cells
            .into_iter()
            .map(|cell| {
                if cell.is_empty() {
                    "-".to_owned()
                } else {
                    cell
                }
            })
            .collect();
        format!("{name}: {}", cells.join(" | "))
    };
    let steps = &trace.steps;
    let mut lines = vec![
        line(
            "by",
            steps
                .iter()
                .map(|step| step.by.clone().unwrap_or_default())
                .collect(),
        ),
        line(
            "marks",
            steps
                .iter()
                .map(|step| step.marks.iter().map(word).collect::<Vec<_>>().join(","))
                .collect(),
        ),
        line(
            "uncertain",
            steps
                .iter()
                .map(|step| if step.uncertain { "≈" } else { "" }.to_owned())
                .collect(),
        ),
    ];
    for band in &trace.bands {
        for row in &band.rows {
            lines.push(line(
                &format!("{}.{}", band.id, row.id),
                row.cells.iter().map(cell).collect(),
            ));
        }
    }
    for message in &trace.messages {
        let end = match message.lost {
            Some(lost) => format!("lost {lost}"),
            None => format!("delivered {:?}", message.delivered),
        };
        lines.push(format!(
            "{}: {} -> {} '{}' sent {}, {end}{}{}",
            message.id,
            message.from,
            message.to,
            message.says,
            message.sent,
            if message.crosses { ", crosses" } else { "" },
            message
                .retries
                .as_ref()
                .map_or_else(String::new, |retried| format!(", retries {retried}")),
        ));
    }
    lines.push(match &trace.verdict {
        Some(verdict) => format!("verdict: {} at {:?}", word(verdict.is), verdict.at),
        None => "verdict: none".to_owned(),
    });
    lines.join("\n")
}

#[test]
fn a_cox_trace_draws_the_truth_and_what_each_actor_believes_of_it() {
    let project = Project::with(&[("traces/order-commit-lost.json", ORDER)]);
    let trace = project.drawn("order-commit-lost");
    // The answer sent at step 4 and lost at step 5 have overlapping
    // times, and are in order all the same: the loss is of that answer.
    assert_eq!(
        grid(&trace),
        "\
by: - | client | api | api | api | - | client | client | api | client
marks: - | - | - | commit | - | lost | unknown | retry | - | verdict
uncertain: - | - | - | - | - | - | - | - | - | -
truth.order: absent | absent | absent | *placed | placed | placed | placed | placed | placed | placed
truth.key: absent | absent | *processing | *done | done | done | done | done | done | done
client.order: · | *pend<6000 ms | pend<6000 ms | pend<6000 ms | pend<6000 ms | pend<6000 ms | *unkn<36000 ms | unkn<36000 ms | unkn<36000 ms | *=placed
api.order: · | · | · | *=placed | =placed | =placed | =placed | =placed | =placed | =placed
req1: client -> api 'POST /orders  Idempotency-Key: k1' sent 1, delivered [2], crosses
res1: api -> client '201 Created  order o1' sent 4, lost 5, crosses
req2: client -> api 'POST /orders  Idempotency-Key: k1' sent 7, delivered [8], crosses, retries req1
res2: api -> client '201 Created  order o1 (replayed)' sent 8, delivered [9], crosses
verdict: conformant at Some(9)"
    );
    assert_eq!(trace.form, Form::Cox);
    assert_eq!(trace.unit.as_deref(), Some("ms"));
    assert_eq!(trace.about.source, Some(Source::FaultInjection));
    let lost = &trace.steps[5];
    assert_eq!(lost.id.as_deref(), Some("lost"));
    assert_eq!(lost.label, "the proxy drops the answer (injected)");
    assert_eq!(lost.time.as_ref().unwrap().text, "1013–1016 ms");
    assert_eq!(
        trace.bands[1].rows[0].cells[6].is,
        Is::Unknown {
            until: Some("36000 ms".to_owned()),
            why: Some("no answer to req1".to_owned()),
            overdue: false,
        }
    );
}

#[test]
fn a_belief_differs_once_the_truth_moves_on_without_its_actor() {
    let project = Project::with(&[("traces/lease-takeover.json", LEASE)]);
    let trace = project.drawn("lease-takeover");
    assert_eq!(
        grid(&trace),
        "\
by: - | w1 | w1 | - | w2 | w1 | w2
marks: - | - | - | differs | - | irreversible,verdict | irreversible
uncertain: - | - | - | - | - | ≈ | ≈
truth.lease: nobody | *w1 | w1 | *nobody | *w2 | w2 | w2
truth.shipment: none | none | none | none | none | *sent by w1 | *sent twice
w1.lease: · | *=w1 | =w1 | ≠w1 | ≠w1 | ≠w1 | ≠w1
w2.lease: · | · | · | · | *=w2 | =w2 | =w2
verdict: non_conformant at Some(5)"
    );
    // Worker 1 believes what it did: the truth is what changed.
    assert_eq!(
        trace.bands[1].rows[0].cells[3],
        Cell {
            changed: false,
            is: Is::Differs {
                text: "w1".to_owned(),
                truth: Some("nobody".to_owned()),
            },
        }
    );
    assert_eq!(trace.steps[5].uncertain_with, [6]);
    assert_eq!(trace.steps[6].uncertain_with, [5]);
}

#[test]
fn an_itf_trace_alone_draws_as_its_variables() {
    let project = Project::with(&[("traces/order.itf.json", ITF)]);
    let trace = project.drawn("order");
    assert_eq!(trace.form, Form::Itf);
    assert_eq!(trace.title, "order");
    assert_eq!(trace.verdict, None);
    let labels: Vec<&str> = trace.steps.iter().map(|step| step.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "start",
            "clientSend",
            "apiHandle",
            "dropMessage",
            "clientTimeout",
            "clientRetry",
            "apiHandle",
            "clientReceive"
        ]
    );
    let post = r#"Set({ dst: "api", key: "k1", kind: "POST", src: "client" })"#;
    let created = r#"Set({ dst: "client", key: "k1", kind: "201", src: "api" })"#;
    assert_eq!(
        grid(&trace),
        format!(
            "\
by: - | - | - | - | - | - | - | -
marks: - | - | - | - | - | - | - | -
uncertain: - | - | - | - | - | - | - | -
state.placed: 0 | 0 | *1 | 1 | 1 | 1 | 1 | 1
state.keyState: absent | absent | *done | done | done | done | done | done
state.client: {{ view: Idle, deadline: 0 }} | *{{ view: Waiting, deadline: 6 }} | {{ view: Waiting, deadline: 6 }} | {{ view: Waiting, deadline: 6 }} | *{{ view: Unknown, deadline: 36 }} | {{ view: Unknown, deadline: 36 }} | {{ view: Unknown, deadline: 36 }} | *{{ view: Placed, deadline: 0 }}
state.network: Set() | *{post} | *{created} | *Set() | Set() | *{post} | *{created} | *Set()
state.clock: 0 | *1 | *2 | *3 | *6 | *7 | *8 | *9
verdict: none"
        )
    );
    assert_eq!(trace.bands[0].kind, BandKind::State);
    // What an action picked, when it picked something.
    assert_eq!(trace.steps[1].args, []);
    assert_eq!(
        trace.steps[3].args,
        [Said {
            name: "m".to_owned(),
            value: r#"{ dst: "client", key: "k1", kind: "201", src: "api" }"#.to_owned(),
        }]
    );
}

#[test]
fn what_an_itf_traces_meta_says_is_named_as_its_own_beside_the_lenss_source() {
    let project = Project::with(&[
        ("traces/alone.itf.json", ITF),
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", LENS),
    ]);
    let said = |name: &str| -> Vec<(String, String)> {
        let about = project.drawn(name).about;
        about
            .said
            .into_iter()
            .map(|said| (said.name, said.value))
            .collect()
    };
    let meta = [
        ("#meta.source".to_owned(), "specs/order.qnt".to_owned()),
        (
            "#meta.description".to_owned(),
            "Created by Quint on Mon Dec 14 2026 09:30:12 GMT+0900".to_owned(),
        ),
        ("#meta.timestamp".to_owned(), "1765672212".to_owned()),
    ];
    assert_eq!(said("alone"), meta);
    assert_eq!(said("order"), meta);
    assert_eq!(project.drawn("alone").about.source, None);
    assert_eq!(
        project.drawn("order").about.source,
        Some(Source::ModelCheck)
    );
}

#[test]
fn an_itf_trace_is_titled_as_it_describes_itself_unless_a_tool_stamped_that() {
    let described = edited(ITF, |itf| {
        itf["#meta"]["description"] = json!("Two clients race for one key");
    });
    let untitled = edited(LENS, |lens| lens["title"] = Value::Null);
    let project = Project::with(&[
        ("traces/described.itf.json", &described),
        ("traces/seen.itf.json", &described),
        ("traces/seen.lens.json", &untitled),
        ("traces/titled.itf.json", &described),
        ("traces/titled.lens.json", LENS),
        ("traces/stamped.itf.json", ITF),
        ("traces/unseen.itf.json", ITF),
        ("traces/unseen.lens.json", &untitled),
    ]);
    let titles: Vec<(String, String)> = project
        .listing()
        .traces
        .into_iter()
        .map(|listed| match listed.glance {
            Glance::Reads { title, .. } => (listed.name, title),
            Glance::Invalid { first, .. } => panic!("{} does not read: {first}", listed.name),
        })
        .collect();
    let title = |name: &str, title: &str| (name.to_owned(), title.to_owned());
    assert_eq!(
        titles,
        [
            title("described", "Two clients race for one key"),
            title("seen", "Two clients race for one key"),
            // Quint's "Created by Quint on …" says nothing of the trace.
            title("stamped", "stamped"),
            title("titled", "Order with an idempotency key (Quint model)"),
            title("unseen", "unseen"),
        ]
    );
    for (name, title) in titles {
        assert_eq!(project.drawn(&name).title, title);
    }
}

#[test]
fn step_0_is_labelled_the_start_in_every_form() {
    let project = Project::with(&[
        ("traces/cox.json", ORDER),
        ("traces/alone.itf.json", ITF),
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", LENS),
    ]);
    for name in ["cox", "alone", "order"] {
        let trace = project.drawn(name);
        assert_eq!(trace.steps[0].label, "start", "{name}");
        assert_ne!(trace.steps[1].label, "start", "{name}");
    }
}

#[test]
fn an_itf_trace_through_a_lens_draws_as_the_cox_trace_of_its_run_does() {
    let project = Project::with(&[
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", LENS),
    ]);
    let trace = project.drawn("order");
    assert_eq!(trace.form, Form::ItfWithLens);
    assert_eq!(trace.title, "Order with an idempotency key (Quint model)");
    assert_eq!(trace.unit.as_deref(), Some("s"));
    let labels: Vec<&str> = trace.steps.iter().map(|step| step.label.as_str()).collect();
    assert_eq!(
        labels[..4],
        ["start", "clientSend", "apiHandle", "dropMessage"]
    );
    // The model gives the api no belief, so its lane has no rows; and it
    // claims the key and commits in one action.
    assert_eq!(
        grid(&trace),
        "\
by: - | client | api | - | client | client | api | client
marks: - | - | commit | lost | unknown | - | - | -
uncertain: - | - | - | - | - | - | - | -
truth.order: absent | absent | *placed | placed | placed | placed | placed | placed
truth.key: absent | absent | *done | done | done | done | done | done
client.order: · | *pend<6 s | pend<6 s | pend<6 s | *unkn<36 s | unkn<36 s | unkn<36 s | *=placed
m1: client -> api 'POST' sent 1, delivered [2], crosses
m2: api -> client '201' sent 2, lost 3, crosses
m3: client -> api 'POST' sent 5, delivered [6], crosses
m4: api -> client '201' sent 6, delivered [7], crosses
verdict: conformant at None"
    );
    assert_eq!(trace.bands[2].id, "api");
    assert_eq!(trace.bands[2].rows, []);
    assert_eq!(trace.steps[4].time.as_ref().unwrap().text, "6 s");
}

#[test]
fn a_lens_names_the_traces_of_its_folder_it_is_for() {
    let project = Project::with(&[
        ("traces/order-7.itf.json", ITF),
        ("traces/other.itf.json", ITF),
        ("traces/order.lens.json", LENS),
    ]);
    let Told::Drawn { lens, trace, .. } = told(&project.0, "order-7", None) else {
        panic!("order-7 is not drawn");
    };
    assert_eq!(lens.as_deref(), Some("traces/order.lens.json"));
    assert_eq!(trace.form, Form::ItfWithLens);
    assert_eq!(project.drawn("other").form, Form::Itf);

    project.write("traces/second.lens.json", LENS);
    assert_eq!(
        project.problems("order-7"),
        ["two lenses name the trace with `for`: order.lens.json and second.lens.json"]
    );
}

#[test]
fn a_step_that_names_what_the_trace_has_none_of_is_a_problem() {
    assert_eq!(
        problems_with(|trace| trace["steps"][1]["receives"] = json!("req9")),
        ["steps[1] (claim key k1).receives: req9, which no step before it sends"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][5]["by"] = json!("cliemt")),
        ["steps[5] (time out after 5 s).by: no actor `cliemt`"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][0]["sends"][0]["to"] = json!("apii")),
        [
            "steps[0] (POST /orders).sends[0].to: no actor `apii`",
            "steps[1] (claim key k1).receives: req1 was sent to `apii`, and this is a step of `api`"
        ]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][2]["truth"]["ordr"] = json!("placed")),
        ["steps[2] (COMMIT order o1).truth.ordr: no fact `ordr`"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][2]["believes"] = json!({ "ordr": "placed" })),
        ["steps[2] (COMMIT order o1).believes.ordr: no fact `ordr`"]
    );
    assert_eq!(
        problems_with(|trace| {
            trace["start"]["truth"]["ordr"] = json!("absent");
            trace["start"]["believes"] = json!({ "cliemt": { "order": "absent" } });
        }),
        [
            "start.truth.ordr: no fact `ordr`",
            "start.believes.cliemt: no actor `cliemt`"
        ]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][6]["sends"][0]["retries"] = json!("req0")),
        ["steps[6] (retry with the same key).sends[0].retries: no earlier message `req0`"]
    );
}

#[test]
fn ids_of_one_kind_are_each_ones_own() {
    let problems = problems_with(|trace| trace["actors"][1]["id"] = json!("client"));
    assert_eq!(problems[0], "actors[1].id: two actors are `client`");
    let problems = problems_with(|trace| trace["facts"][1]["id"] = json!("order"));
    assert_eq!(problems[0], "facts[1].id: two facts are `order`");
    assert_eq!(
        problems_with(|trace| trace["steps"][2]["id"] = json!("sent")),
        ["steps[2] (COMMIT order o1).id: two steps are `sent`"]
    );
    let problems = problems_with(|trace| trace["steps"][6]["sends"][0]["id"] = json!("req1"));
    assert_eq!(
        problems[0],
        "steps[6] (retry with the same key).sends[0].id: two messages are `req1`"
    );
}

#[test]
fn only_the_actor_of_a_step_believes_and_sends_at_it() {
    assert_eq!(
        problems_with(|trace| trace["steps"][4]["believes"] = json!({ "order": "placed" })),
        [
            "steps[4] (the proxy drops the answer (injected)).believes: a belief changes at a \
             step of the actor that holds it: say whose step this is, with `by`"
        ]
    );
    assert_eq!(
        problems_with(|trace| {
            trace["steps"][4]["sends"] = json!([{ "id": "x", "to": "api", "says": "x" }]);
        }),
        [
            "steps[4] (the proxy drops the answer (injected)).sends: an actor sends a message: \
             say whose step this is, with `by`"
        ]
    );
    // A step cannot say what another's actor believes at all.
    let problems = problems_with(|trace| {
        trace["steps"][2]["believes"] = json!({ "client": { "order": "placed" } });
    });
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("a belief is a text"), "{problems:?}");
}

#[test]
fn a_message_is_received_by_whom_it_is_to_or_lost_once_and_never_both() {
    assert_eq!(
        problems_with(|trace| trace["steps"][1]["by"] = json!("client")),
        [
            "steps[1] (claim key k1).receives: req1 was sent to `api`, and this is a step of `client`"
        ]
    );
    assert_eq!(
        problems_with(|trace| {
            trace["steps"][1]["by"] = Value::Null;
            trace["steps"][1]["truth"] = json!({});
        }),
        [
            "steps[1] (claim key k1).receives: req1 was sent to `api`, and this is a step of no actor"
        ]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][8]["receives"] = json!("res1")),
        ["steps[8] (show order o1).receives: res1 was lost at step 5"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][5]["loses"] = json!("res1")),
        ["steps[5] (time out after 5 s).loses: res1 was lost already, at step 5"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][4]["loses"] = json!("req1")),
        [
            "steps[4] (the proxy drops the answer (injected)).loses: req1 was received at step \
             2: a message sent again is a message of its own, which `retries` it"
        ]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][3]["loses"] = json!("res9")),
        ["steps[3] (answer 201).loses: res9, which no step before it sends"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][6]["sends"][0]["retries"] = json!("res1")),
        [
            "steps[6] (retry with the same key).sends[0].retries: res1 was sent by `api`, not \
             by `client`"
        ]
    );
}

#[test]
fn a_traces_times_are_of_one_kind_and_run_forward() {
    assert_eq!(
        problems_with(|trace| trace["steps"][0]["at"] = json!([1003, 997])),
        ["steps[0] (POST /orders).at: its earliest, 1003 ms, is after its latest, 997 ms"]
    );
    assert_eq!(
        problems_with(|trace| trace["steps"][0]["at"] = json!("2026-12-14T09:12:40Z")),
        ["steps[0] (POST /orders).at: the trace's other times are numbers, and this is a date"]
    );
    assert_eq!(
        problems_with(|trace| {
            trace["steps"][0]["believes"]["order"]["pending"]["until"] =
                json!("2026-12-14T09:12:46Z");
        }),
        [
            "steps[0] (POST /orders).believes.order.pending.until: the trace's other times are \
             numbers, and this is a date"
        ]
    );
    let problems = problems_with(|trace| trace["steps"][0]["at"] = json!([1, 2, 3]));
    assert!(
        problems[0].contains("a step's time is a moment, or a pair of them"),
        "{problems:?}"
    );

    // Dates throughout read, and are compared as numbers are.
    let dated = edited(LEASE, |trace| {
        trace["steps"] = json!([
            { "by": "w1", "does": "take the lease", "believes": { "lease": { "pending": { "until": "2026-12-12T10:00:10Z" } } },
              "at": ["2026-12-12T10:00:00Z", "2026-12-12T10:00:01+00:00"] },
            { "by": "w1", "does": "wake", "at": "2026-12-12T10:00:12Z" }
        ]);
        trace["verdict"] = Value::Null;
    });
    let project = Project::with(&[("traces/dated.json", &dated)]);
    let trace = project.drawn("dated");
    assert_eq!(trace.unit, None);
    assert_eq!(
        trace.steps[1].time.as_ref().unwrap().text,
        "2026-12-12T10:00:00Z – 2026-12-12T10:00:01+00:00"
    );
    assert_eq!(trace.steps[2].marks, [Mark::Overdue]);
    let wrong = edited(&dated, |trace| trace["steps"][1]["at"] = json!("noon"));
    project.write("traces/dated.json", &wrong);
    assert_eq!(
        project.problems("dated"),
        ["steps[1] (wake).at: `noon` is no RFC 3339 time"]
    );
}

#[test]
fn a_belief_is_overdue_only_once_its_deadline_is_certainly_past() {
    let late = edited(ORDER, |trace| {
        // The client never times out: a step that may be past its
        // deadline, then one that is.
        trace["steps"][5]["believes"] = json!({});
        trace["steps"][5]["at"] = json!([5999, 6001]);
        trace["steps"][6]["at"] = json!([6001, 6002]);
    });
    let trace = Project::with(&[("traces/late.json", &late)]).drawn("late");
    let client = &trace.bands[1].rows[0].cells;
    assert_eq!(cell(&client[6]), "pend<6000 ms");
    assert_eq!(cell(&client[7]), "pend<6000 ms!");
    assert_eq!(cell(&client[8]), "pend<6000 ms!");
    assert_eq!(trace.steps[6].marks, []);
    assert_eq!(trace.steps[7].marks, [Mark::Retry, Mark::Overdue]);
    assert_eq!(trace.steps[8].marks, []);
}

#[test]
fn a_verdict_says_why_and_names_a_step_the_trace_has() {
    assert_eq!(
        problems_with(|trace| trace["verdict"]["at"] = json!("nowhere")),
        ["verdict.at: no step `nowhere`"]
    );
    assert_eq!(
        problems_with(|trace| trace["verdict"]["at"] = json!(12)),
        ["verdict.at: no step 12: the steps are 0 to 9"]
    );
    assert_eq!(
        problems_with(|trace| trace["verdict"]["reason"] = json!(" ")),
        ["verdict.reason: a verdict says why"]
    );
    let problems = problems_with(|trace| trace["verdict"]["is"] = json!("fine"));
    assert_eq!(problems.len(), 1);
    for word in [
        "`fine`",
        "`conformant`",
        "`non_conformant`",
        "`inconclusive`",
    ] {
        assert!(problems[0].contains(word), "{problems:?}");
    }
    let numbered = edited(ORDER, |trace| trace["verdict"]["at"] = json!(3));
    let trace = Project::with(&[("traces/order.json", &numbered)]).drawn("order");
    assert_eq!(trace.verdict.unwrap().at, Some(3));
}

#[test]
fn every_problem_of_a_trace_is_told_at_once() {
    assert_eq!(
        problems_with(|trace| {
            trace["title"] = json!("");
            trace["steps"][2]["does"] = json!("");
            trace["steps"][8]["by"] = json!("cliemt");
        }),
        [
            "title: a trace has a title",
            "steps[2].does: a step says what was done",
            "steps[8] (show order o1).by: no actor `cliemt`",
            "steps[8] (show order o1).receives: res2 was sent to `client`, and this is a step of \
             `cliemt`",
        ]
    );
    let problems = problems_with(|trace| trace["steps"][0]["kind"] = json!("send"));
    assert!(problems[0].contains("unknown field `kind`"), "{problems:?}");
    let project = Project::with(&[("traces/order.json", "{")]);
    assert_eq!(project.problems("order").len(), 1);
}

#[test]
fn a_lens_that_does_not_fit_its_trace_says_where() {
    assert_eq!(
        lens_problems_with(|lens| {
            lens["actors"][0]["believes"]["order"]["path"] = json!(["client", "veiw"]);
        }),
        [
            "order.lens.json: actors[0].believes.order.path: `client.veiw` leads to nothing in any state"
        ]
    );
    assert_eq!(
        lens_problems_with(|lens| lens["facts"][0]["path"] = json!("plced")),
        [
            "order.lens.json: facts[0].path: the trace has no variable `plced`; it has: placed, \
             keyState, client, network, clock, mbt::actionTaken, mbt::nondetPicks"
        ]
    );
    assert_eq!(
        lens_problems_with(|lens| lens["steps"]["by"]["clientSend"] = json!("cliemt")),
        ["order.lens.json: steps.by.clientSend: no actor `cliemt`"]
    );
    assert_eq!(
        lens_problems_with(
            |lens| lens["actors"][0]["believes"]["ordr"] = json!({ "path": "client" })
        ),
        ["order.lens.json: actors[0].believes.ordr: no fact `ordr`"]
    );
    assert_eq!(
        lens_problems_with(|lens| lens["messages"]["to"] = json!(["kind"])),
        [
            "order.lens.json: messages.to: at state 1, in the message `{ dst: \"api\", key: \
             \"k1\", kind: \"POST\", src: \"client\" }`, `POST` is no actor"
        ]
    );
    assert_eq!(
        lens_problems_with(|lens| lens["messages"]["path"] = json!("clock")),
        ["order.lens.json: messages.path: at state 0, `clock` is `0`, no set or list"]
    );
    assert_eq!(
        lens_problems_with(|lens| lens["time"]["path"] = json!("keyState")),
        ["order.lens.json: time.path: at state 0, `keyState` is `absent`, no number"]
    );
    assert_eq!(
        lens_problems_with(|lens| {
            lens["actors"][0]["believes"]["order"]["until"] = json!(["client", "view"]);
        }),
        [
            "order.lens.json: actors[0].believes.order.until: at state 1, `client.view` is \
             `Waiting`, no number"
        ]
    );
    let problems = lens_problems_with(|lens| lens["facts"][0]["path"] = json!(7));
    assert!(
        problems[0].starts_with("order.lens.json: a path is a variable's name"),
        "{problems:?}"
    );
    // The trace itself: an ITF trace is told what it lacks.
    let project = Project::with(&[(
        "traces/run.itf.json",
        r#"{ "vars": ["x"], "states": [{}] }"#,
    )]);
    assert_eq!(
        project.problems("run"),
        ["states[0]: no value of the variable `x`"]
    );
}

#[test]
fn no_trace_is_conformant_unless_its_file_says_so() {
    let unjudged = edited(ORDER, |trace| trace["verdict"] = Value::Null);
    let unread = edited(LENS, |lens| {
        lens["verdict"] = json!({ "path": "placed", "values": {} });
    });
    let unsaid = edited(LENS, |lens| lens["verdict"] = Value::Null);
    let broken = edited(LENS, |lens| {
        lens["verdict"]["values"]["1"] =
            json!({ "is": "non_conformant", "reason": "An order was placed." });
    });
    let project = Project::with(&[
        ("traces/unjudged.json", &unjudged),
        ("traces/alone.itf.json", ITF),
        ("traces/unread.itf.json", ITF),
        ("traces/unread.lens.json", &unread),
        ("traces/unsaid.itf.json", ITF),
        ("traces/unsaid.lens.json", &unsaid),
        ("traces/broken.itf.json", ITF),
        ("traces/broken.lens.json", &broken),
    ]);
    assert_eq!(project.drawn("unjudged").verdict, None);
    assert_eq!(project.drawn("alone").verdict, None);
    assert_eq!(project.drawn("unsaid").verdict, None);
    assert_eq!(
        project.drawn("unread").verdict,
        Some(Verdict {
            is: Judged::Inconclusive,
            reason: "the lens says nothing of `1`".to_owned(),
            at: None,
            by: None,
        })
    );
    // A verdict against the run is at the first state that breaks.
    let broken = project.drawn("broken");
    assert_eq!(broken.verdict.as_ref().unwrap().is, Judged::NonConformant);
    assert_eq!(broken.verdict.as_ref().unwrap().at, Some(2));
    assert_eq!(broken.steps[2].marks, [Mark::Commit, Mark::Verdict]);
    let verdicts: Vec<(String, Option<Judged>)> = project
        .listing()
        .traces
        .into_iter()
        .map(|listed| match listed.glance {
            Glance::Reads { verdict, .. } => (listed.name, verdict),
            Glance::Invalid { first, .. } => panic!("{} does not read: {first}", listed.name),
        })
        .collect();
    assert_eq!(
        verdicts,
        [
            ("alone".to_owned(), None),
            ("broken".to_owned(), Some(Judged::NonConformant)),
            ("unjudged".to_owned(), None),
            ("unread".to_owned(), Some(Judged::Inconclusive)),
            ("unsaid".to_owned(), None),
        ]
    );
}

#[test]
fn a_project_lists_its_traces_and_its_repositories() {
    let project = Project::new();
    assert!(!any(&project.0));
    assert_eq!(project.listing().traces, []);
    project.write("traces/order.lens.json", LENS);
    project.write("traces/notes.md", "Not a trace.");
    assert!(!any(&project.0), "a lens alone is no trace");
    project.write("traces/order.itf.json", ITF);
    project.write("traces/lease-takeover.json", LEASE);
    project.write("traces/wrong.json", "{}");
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write("directories/shop/traces/order-commit-lost.json", ORDER);
    assert!(any(&project.0));

    let listing = project.listing();
    assert_eq!(
        listing.project,
        project.0.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(
        listing.traces,
        [
            Listed {
                name: "lease-takeover".to_owned(),
                file: "traces/lease-takeover.json".to_owned(),
                lens: None,
                glance: Glance::Reads {
                    title: "A paused worker keeps believing it holds the lease".to_owned(),
                    form: Form::Cox,
                    source: Some(Source::History),
                    verdict: Some(Judged::NonConformant),
                    steps: 6,
                    made: None,
                    check: None,
                },
            },
            Listed {
                name: "order".to_owned(),
                file: "traces/order.itf.json".to_owned(),
                lens: Some("traces/order.lens.json".to_owned()),
                glance: Glance::Reads {
                    title: "Order with an idempotency key (Quint model)".to_owned(),
                    form: Form::ItfWithLens,
                    source: Some(Source::ModelCheck),
                    verdict: Some(Judged::Conformant),
                    steps: 7,
                    made: None,
                    check: None,
                },
            },
            Listed {
                name: "wrong".to_owned(),
                file: "traces/wrong.json".to_owned(),
                lens: None,
                glance: Glance::Invalid {
                    problems: 1,
                    first: "missing field `title` at line 1 column 2".to_owned(),
                },
            },
            Listed {
                name: "shop/order-commit-lost".to_owned(),
                file: "directories/shop/traces/order-commit-lost.json".to_owned(),
                lens: None,
                glance: Glance::Reads {
                    title: "Order placed, its answer lost, the client retries with the same key"
                        .to_owned(),
                    form: Form::Cox,
                    source: Some(Source::FaultInjection),
                    verdict: Some(Judged::Conformant),
                    steps: 9,
                    made: Some("2026-12-14T09:12:40Z".to_owned()),
                    check: None,
                },
            },
        ]
    );
    assert_eq!(project.drawn("shop/order-commit-lost").steps.len(), 10);
}

#[test]
fn a_page_that_has_the_list_is_told_it_again_only_once_a_file_changed() {
    let project = Project::with(&[("traces/order.itf.json", ITF), ("traces/wrong.json", "{}")]);
    let listing = project.listing();
    assert_eq!(
        listed(&project.0, Some(&listing.tag)),
        Traces::Same {
            tag: listing.tag.clone()
        }
    );
    assert_eq!(
        listed(&project.0, Some("another")),
        Traces::Listed(project.listing())
    );
    let listed_again = |seen: &str| match listed(&project.0, Some(seen)) {
        Traces::Listed(listing) => listing,
        Traces::Same { tag } => panic!("the list is the same still: {tag}"),
    };
    // A trace changed, then a lens came.
    project.write("traces/wrong.json", "{ }");
    let rewritten = listed_again(&listing.tag);
    assert_ne!(rewritten.tag, listing.tag);
    assert_eq!(
        rewritten.traces[1].glance,
        Glance::Invalid {
            problems: 1,
            first: "missing field `title` at line 1 column 3".to_owned(),
        }
    );
    project.write("traces/order.lens.json", LENS);
    let lensed = listed_again(&rewritten.tag);
    assert_ne!(lensed.tag, rewritten.tag);
    assert_eq!(
        lensed.traces[0].lens.as_deref(),
        Some("traces/order.lens.json")
    );
}

#[test]
fn two_files_that_are_traces_of_one_name_are_one_that_does_not_read() {
    let project = Project::with(&[("traces/order.json", ORDER), ("traces/order.itf.json", ITF)]);
    let listing = project.listing();
    assert_eq!(listing.traces.len(), 1);
    assert_eq!(listing.traces[0].name, "order");
    assert_eq!(
        project.problems("order"),
        ["two traces are named order: order.json and order.itf.json"]
    );
}

#[test]
fn a_trace_the_project_has_none_of_is_told_with_those_it_has() {
    let project = Project::with(&[
        ("traces/order.itf.json", ITF),
        ("traces/lease-takeover.json", LEASE),
    ]);
    assert_eq!(
        told(&project.0, "leese", None),
        Told::Missing {
            name: "leese".to_owned(),
            names: vec!["lease-takeover".to_owned(), "order".to_owned()],
        }
    );
    assert_eq!(
        told(&Project::new().0, "order", None),
        Told::Missing {
            name: "order".to_owned(),
            names: Vec::new(),
        }
    );
}

#[test]
fn a_page_that_has_a_trace_is_told_it_again_only_once_it_changed() {
    let project = Project::with(&[
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", LENS),
        ("maps/use.json", MAP),
    ]);
    let Told::Drawn { tag, .. } = told(&project.0, "order", None) else {
        panic!("order is not drawn");
    };
    assert_eq!(
        told(&project.0, "order", Some(&tag)),
        Told::Same { tag: tag.clone() }
    );
    let drawn_again = |seen: &str| match told(&project.0, "order", Some(seen)) {
        Told::Drawn { tag, .. } => tag,
        other => panic!("order is not drawn again: {other:?}"),
    };
    // Its lens changed, then the map it points at.
    project.write(
        "traces/order.lens.json",
        &edited(LENS, |lens| lens["title"] = json!("Another title")),
    );
    let relensed = drawn_again(&tag);
    assert_ne!(relensed, tag);
    project.write("maps/use.json", &MAP.replace("Web page", "Page"));
    assert_ne!(drawn_again(&relensed), relensed);
    // A trace that does not read has a tag too, for the page to wait on.
    project.write("traces/order.itf.json", "{");
    let Told::Invalid { tag: broken, .. } = told(&project.0, "order", None) else {
        panic!("order reads");
    };
    assert_eq!(
        told(&project.0, "order", Some(&broken)),
        Told::Same { tag: broken }
    );
}

#[test]
fn what_a_trace_points_at_on_the_map_is_named_as_the_map_names_it() {
    let project = Project::with(&[
        ("traces/order-commit-lost.json", ORDER),
        ("maps/use.json", MAP),
    ]);
    let trace = project.drawn("order-commit-lost");
    let link = |text: &str, href: &str| Link {
        text: text.to_owned(),
        href: Some(href.to_owned()),
        missing: false,
    };
    let client = &trace.bands[1];
    assert_eq!(client.see, [link("Web page", "cox://map/#use:shop/web")]);
    assert_eq!(
        client.place,
        Some(Place {
            id: "browser".to_owned(),
            name: "Browser".to_owned(),
            colour: 0,
            on_map: true,
        })
    );
    assert_eq!(trace.bands[2].place.as_ref().unwrap().colour, 1);
    let code = format!(
        "cox://open{}/src/orders/service.ts#L88",
        project.0.display()
    );
    assert_eq!(
        trace.steps[3].see,
        [
            link("Orders service → Database", "cox://map/#use:shop/orders"),
            link("src/orders/service.ts:88", &code),
        ]
    );
}

#[test]
fn a_state_or_a_place_of_the_map_is_named_with_no_link_since_the_map_opens_at_nodes() {
    let pointing = edited(ORDER, |trace| {
        trace["steps"][0]["see"] = json!([{ "place": "server" }, { "place": "moon" }]);
    });
    let project = Project::with(&[("traces/order.json", &pointing), ("maps/use.json", MAP)]);
    let trace = project.drawn("order");
    let named = |text: &str, missing: bool| Link {
        text: text.to_owned(),
        href: None,
        missing,
    };
    // The fact's `state`.
    assert_eq!(trace.bands[0].rows[0].see, [named("Orders table", false)]);
    assert_eq!(
        trace.steps[1].see,
        [named("Server", false), named("moon", true)]
    );
    // Every link to the Map the page is told names a node to open.
    let told = serde_json::to_string(&told(&project.0, "order", None)).unwrap();
    let mut to_the_map: Vec<&str> = told
        .split("\"href\":\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|href| href.starts_with("cox://map/"))
        .collect();
    to_the_map.sort_unstable();
    assert_eq!(
        to_the_map,
        [
            "cox://map/#use:shop/orders",
            "cox://map/#use:shop/orders",
            "cox://map/#use:shop/web",
        ]
    );
}

#[test]
fn what_a_trace_points_at_that_the_map_lacks_is_drawn_as_its_text() {
    let lacking = MAP
        .replace(r#""web": { "name": "Web page", "place": "browser" },"#, "")
        .replace(r#""web": [40, 40], "#, "")
        .replace(r#""browser": { "name": "Browser" }, "#, "");
    let with_map = Project::with(&[
        ("traces/order-commit-lost.json", ORDER),
        ("maps/use.json", &lacking),
    ]);
    let without = Project::with(&[("traces/order-commit-lost.json", ORDER)]);
    let text = |text: &str| Link {
        text: text.to_owned(),
        href: None,
        missing: true,
    };
    for (project, mapped) in [(&with_map, true), (&without, false)] {
        let trace = project.drawn("order-commit-lost");
        assert_eq!(trace.bands[1].see, [text("web")]);
        let browser = trace.bands[1].place.as_ref().unwrap();
        assert_eq!((browser.name.as_str(), browser.on_map), ("browser", false));
        let server = trace.bands[2].place.as_ref().unwrap();
        assert_eq!(server.on_map, mapped);
        // A place the map has none of has a colour after the map's.
        assert_eq!(
            (browser.colour, server.colour),
            if mapped { (1, 0) } else { (0, 1) }
        );
        assert_eq!(trace.bands[0].rows[0].see[0].missing, !mapped);
        // The code is no part of the map.
        assert_eq!(trace.steps[2].see[0].text, "src/orders/service.ts:61");
        assert!(!trace.steps[2].see[0].missing);
        // The messages cross between the places all the same.
        assert!(trace.messages.iter().all(|message| message.crosses));
    }
}

#[test]
fn a_chat_in_a_worktree_has_its_repositorys_traces_as_the_worktree_has_them() {
    let project = Project::new();
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    project.write("directories/shop/traces/lease-takeover.json", LEASE);
    project.write("traces/order.itf.json", ITF);
    project.write(
        "worktrees/shop/fix-retry/traces/order-commit-lost.json",
        ORDER,
    );
    project.write("worktrees/shop/fix-retry/src/orders/service.ts", "");
    let worktree = project.0.join("worktrees/shop/fix-retry");

    let names = |folder: &Path| -> Vec<String> {
        let traces = listing_of(folder).traces.into_iter();
        traces.map(|listed| listed.name).collect()
    };
    assert_eq!(names(&project.0), ["order", "shop/lease-takeover"]);
    assert_eq!(names(&worktree), ["order", "shop/order-commit-lost"]);
    // The chat there names its repository's trace without the repository.
    let Told::Drawn {
        name, file, trace, ..
    } = told(&worktree, "order-commit-lost", None)
    else {
        panic!("the worktree's trace is not drawn");
    };
    assert_eq!(name, "shop/order-commit-lost");
    assert_eq!(
        file,
        "worktrees/shop/fix-retry/traces/order-commit-lost.json"
    );
    assert_eq!(
        trace.steps[2].see[0].href,
        Some(format!(
            "cox://open{}/src/orders/service.ts#L61",
            worktree.display()
        ))
    );
    // Once Cox took the worktree away, the repository's own checkout.
    assert_eq!(
        names(&project.0.join("worktrees/shop/gone")),
        ["order", "shop/lease-takeover"]
    );
}

#[test]
fn the_format_an_agent_is_told_reads_as_it_says() {
    let examples: Vec<&str> = FORMAT
        .split("\n\n")
        .filter(|part| part.starts_with('{'))
        .collect();
    let [trace, run, lens] = examples.as_slice() else {
        panic!("the format has a trace, a run of a pattern and a lens: {examples:?}");
    };
    let project = Project::with(&[
        ("traces/example.json", trace),
        ("contracts/place-order/runs/run.json", run),
        (
            "contracts/place-order/contract.json",
            include_str!("../pattern/fixtures/place-order.json"),
        ),
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", lens),
    ]);
    let example = project.drawn("example");
    let marks: Vec<&[Mark]> = example
        .steps
        .iter()
        .map(|step| step.marks.as_slice())
        .collect();
    assert_eq!(
        marks,
        [
            &[][..],
            &[],
            &[Mark::Commit],
            &[Mark::Lost],
            &[Mark::Unknown, Mark::Verdict]
        ]
    );
    let run = project.drawn("place-order/run");
    assert_eq!(run.verdict.unwrap().is, Judged::Conformant);
    assert_eq!(run.pattern.unwrap().contract, "place-order");
    let through = project.drawn("order");
    assert_eq!(through.form, Form::ItfWithLens);
    assert_eq!(through.verdict.unwrap().is, Judged::Conformant);
    assert_eq!(through.messages.len(), 4);
    for form in ["source", "unit", "effect", "is"] {
        assert!(FORMAT.contains(&format!("`{form}`")) || FORMAT.contains(&format!("\"{form}\"")));
    }
}

#[test]
fn the_traces_the_configuration_documents_read_as_it_says() {
    let document = include_str!("../../../../docs/configuration.md");
    let (_, traces) = document.split_once("\n### Traces\n").unwrap();
    let (traces, _) = traces.split_once("\n### ").unwrap();
    let examples: Vec<&str> = traces
        .split("```json\n")
        .skip(1)
        .filter_map(|block| block.split("```").next())
        .collect();
    let [trace, lens] = examples.as_slice() else {
        panic!("the document has a trace and a lens: {examples:?}");
    };
    let project = Project::with(&[
        ("traces/example.json", trace),
        ("traces/order-1.itf.json", ITF),
        ("traces/order.lens.json", lens),
    ]);

    let example = project.drawn("example");
    assert_eq!(example.verdict.unwrap().is, Judged::Inconclusive);
    assert_eq!(example.steps[4].marks, [Mark::Unknown, Mark::Verdict]);
    // Named by the lens's `for`, as the document says.
    let through = project.drawn("order-1");
    assert_eq!(through.form, Form::ItfWithLens);
    assert_eq!(through.verdict.unwrap().is, Judged::Conformant);
}

#[test]
fn the_page_is_the_files_of_its_folder() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cox/plugins/trace");
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        // The figure of a run is a file of the Contracts page's folder.
        .chain(["run.js".into(), "run.css".into()])
        .collect();
    files.sort();
    let mut page: Vec<&str> = PAGE.iter().map(|(file, _)| *file).collect();
    page.sort_unstable();
    assert_eq!(files, page);
}

/// Writes what the Trace page is told of the fixtures, as JSON, into the
/// folder `COX_TRACE_DUMP` names, for drawing the page with no Cox
/// running:
///
/// ```sh
/// COX_TRACE_DUMP=<folder> cargo test -p coxd trace::tests::dump -- --ignored
/// ```
#[test]
#[ignore = "writes files for the page's author, where COX_TRACE_DUMP says"]
fn dump_what_the_page_is_told_of_the_fixtures() {
    fn write(into: &Path, file: &str, told: &impl serde::Serialize) {
        let json = serde_json::to_string_pretty(told).unwrap();
        std::fs::write(into.join(file), json).unwrap();
    }
    let into = std::path::PathBuf::from(std::env::var("COX_TRACE_DUMP").unwrap());
    std::fs::create_dir_all(&into).unwrap();
    let broken = edited(ORDER, |trace| {
        trace["steps"][1]["receives"] = json!("req9");
        trace["steps"][8]["by"] = json!("cliemt");
        trace["verdict"]["at"] = json!("nowhere");
    });
    let project = Project::with(&[
        ("traces/order-commit-lost.json", ORDER),
        ("traces/lease-takeover.json", LEASE),
        ("traces/order.itf.json", ITF),
        ("traces/order.lens.json", LENS),
        ("traces/broken.json", &broken),
        ("maps/use.json", MAP),
    ]);
    let alone = Project::with(&[("traces/order-alone.itf.json", ITF)]);
    write(&into, "listing.json", &listed(&project.0, None));
    for name in ["order-commit-lost", "lease-takeover", "order", "broken"] {
        write(
            &into,
            &format!("{name}.json"),
            &told(&project.0, name, None),
        );
    }
    write(
        &into,
        "order-alone.json",
        &told(&alone.0, "order-alone", None),
    );
}

#[test]
fn the_start_is_before_a_first_step_of_the_same_time() {
    let trace = r#"{
      "title": "t",
      "time": { "unit": "ms" },
      "actors": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }],
      "facts": [{ "id": "f", "name": "F" }],
      "start": { "at": 0, "truth": { "f": "x" } },
      "steps": [
        { "by": "a", "does": "first", "at": 0 },
        { "by": "b", "does": "second", "at": 0 }
      ]
    }"#;
    let project = Project::with(&[("traces/same.json", trace)]);
    let drawn = project.drawn("same");
    let uncertain: Vec<&[usize]> = drawn
        .steps
        .iter()
        .map(|step| step.uncertain_with.as_slice())
        .collect();
    assert_eq!(uncertain, [&[][..], &[2], &[1]]);
    assert!(!drawn.steps[0].uncertain);
}
