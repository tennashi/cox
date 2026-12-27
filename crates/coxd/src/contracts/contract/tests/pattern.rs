//! A contract that names a pattern: read in its three layers, each
//! problem told with its place, and drawn by how its properties stand.
//! The code of these tests is a server that does what some contract's
//! rules say, this one's or another's.

use super::*;
use crate::contracts::pattern::{OfScenario, Standing, Status, of_code, of_model};
use crate::contracts::trace::Stands;

pub(super) const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

/// The contract with `value` at each `path` of it.
pub(super) fn turned(contract: &str, turns: &[(&str, Value)]) -> String {
    edited(contract, |contract| {
        for (path, value) in turns {
            let (within, key) = path.rsplit_once('/').unwrap();
            contract.pointer_mut(within).unwrap()[key] = value.clone();
        }
    })
}

pub(super) fn with_when(when: &str) -> String {
    turned(PLACE_ORDER, &[("/world/server/dedup/when", json!(when))])
}

/// The contract with a key for each intent, whose answers are kept for
/// longer than the person tries.
pub(super) fn keyed() -> String {
    turned(
        PLACE_ORDER,
        &[
            ("/world/client/identifies_intent", json!("key_per_intent")),
            (
                "/world/person/retry_on_error",
                json!({ "is": "manual", "within": "1d" }),
            ),
            (
                "/world/server/dedup",
                json!({ "match_by": "key", "window": "2d", "when": "any" }),
            ),
        ],
    )
}

/// A repository with `contract`, its model run, and a run of the code for
/// each way to run it, made by a server that does what `behaves` says,
/// but for those `left` out; each run is checked.
pub(super) fn built(contract: &str, behaves: &str, left: &[&str]) -> Project {
    let project = Project::with(&[
        ("contracts/place-order/contract.json", contract),
        ("src/orders/service.ts", &"a line\n".repeat(50)),
        ("src/orders/rules.ts", "keeps: 30 s\nreplays: undelivered\n"),
    ]);
    project.init("");
    project.commit("");
    for (name, run) in of_model(contract) {
        project.write(&format!("contracts/place-order/model/{name}.json"), &run);
    }
    for (name, run) in of_code(contract, behaves) {
        if !left.contains(&name.as_str()) {
            project.write(&format!("contracts/place-order/runs/{name}.json"), &run);
            check(&project, &name);
        }
    }
    project
}

pub(super) fn check(project: &Project, run: &str) {
    let asked = crate::contracts::check::TraceAsked {
        trace: format!("place-order/{run}"),
        history: Vec::new(),
        given: Vec::new(),
    };
    crate::contracts::check::trace(&project.0, &asked).unwrap();
}

fn properties(project: &Project) -> Vec<Standing> {
    project.drawn("place-order").pattern.unwrap().properties
}

/// Each property and each scenario of it that is not verified, with how
/// it stands.
fn standing(project: &Project) -> Vec<String> {
    let mut all = Vec::new();
    for property in properties(project) {
        all.push(format!("{} {:?}", property.id, property.status));
        let left = property.scenarios.iter();
        let left = left.filter(|one| one.status != Status::Verified);
        all.extend(left.map(|one| {
            let fix = one
                .fix
                .as_ref()
                .map(|fix| format!(", fix {:?}", fix.target));
            format!(
                "  {} {:?}{}",
                one.target,
                one.status,
                fix.unwrap_or_default()
            )
        }));
    }
    all
}

fn scenario(project: &Project, target: &str) -> OfScenario {
    let mut scenarios = properties(project)
        .into_iter()
        .flat_map(|property| property.scenarios);
    scenarios.find(|one| one.target == target).unwrap()
}

#[test]
fn a_design_that_breaks_and_code_that_follows_it_are_broken_by_the_rules() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    assert_eq!(
        standing(&project),
        [
            "no-duplicate-order Broken",
            "  no-duplicate-order.answer-lost-silent Broken, fix Rules",
            "  no-duplicate-order.resend-late Broken, fix Rules",
            "no-dropped-order Broken",
            "  no-dropped-order.other-terminal Broken, fix Rules",
            "order-and-receipt-match Verified",
        ]
    );
    let contract = project.drawn("place-order");
    assert_eq!(contract.headline.says, "2 of 3 properties are broken");

    let silent = scenario(&project, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent.made.as_deref(), Some("2 orders"));
    let because = silent.because.unwrap();
    assert_eq!(because.vars, ["server.dedup.when"]);
    assert!(!because.parts);
    assert_eq!(silent.runs[0].trace, "place-order/answer-lost-silent");
    assert_eq!(silent.rules, Judged::NonConformant);
    assert_eq!(
        silent.model,
        crate::contracts::pattern::Model::Breaks {
            trace: "place-order/model/no-duplicate-order.answer-lost-silent".to_owned()
        }
    );
}

#[test]
fn a_design_that_holds_and_code_that_follows_it_are_verified() {
    let project = built(&keyed(), &keyed(), &[]);
    assert_eq!(
        standing(&project),
        [
            "no-duplicate-order Verified",
            "no-dropped-order Verified",
            "order-and-receipt-match Verified",
        ]
    );
    assert_eq!(
        project.drawn("place-order").headline.says,
        "Nothing is broken"
    );
}

/// The contract says that any kept answer is given again, and the code
/// gives only one it saw was not delivered.
#[test]
fn code_that_parts_from_the_rules_is_to_be_changed_where_it_breaks_and_decided_where_it_holds() {
    let project = built(&with_when("any"), PLACE_ORDER, &[]);
    assert_eq!(
        standing(&project),
        [
            "no-duplicate-order Broken",
            "  no-duplicate-order.answer-lost-silent Broken, fix Code",
            "  no-duplicate-order.resend-late Broken, fix Rules",
            "no-dropped-order Broken",
            "  no-dropped-order.other-terminal Broken, fix Rules",
            "  no-dropped-order.same-again Mismatch, fix Either",
        ]
        .into_iter()
        .chain(["order-and-receipt-match Verified"])
        .collect::<Vec<_>>()
    );
    let because = scenario(&project, "no-dropped-order.same-again")
        .because
        .unwrap();
    assert!(because.parts);
    assert!(
        because
            .says
            .starts_with("By the contract, orders-api gives the answer it kept here."),
        "{}",
        because.says
    );
}

#[test]
fn rules_that_break_a_property_break_it_with_nothing_run() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let silent = scenario(&project, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent.status, Status::Broken);
    assert_eq!(silent.runs, []);
    // What the rules keep is not verified by that.
    let closed = scenario(&project, "no-duplicate-order.answer-lost-closed");
    assert_eq!(
        (
            closed.status,
            closed.rules,
            closed.why_not.as_ref().map(|why| why.en.as_str())
        ),
        (
            Status::NotVerified,
            Judged::Conformant,
            Some("No run of the code is of it.")
        )
    );
}

#[test]
fn a_way_to_run_it_that_was_not_run_is_told_as_missing() {
    let target = "no-duplicate-order.answer-lost-closed";
    let missing = |left: &[&str]| {
        let found = scenario(&built(&keyed(), &keyed(), left), target);
        let missing = found.missing.into_iter().map(|one| one.says);
        (found.status, missing.collect::<Vec<_>>())
    };
    let twice = "The answer is lost, and orders-api sees that Shop is gone, and so it goes with \
                 the resend";
    assert_eq!(
        missing(&["answer-lost-closed-twice"]),
        (Status::Partial, vec![twice.to_owned()])
    );
    let (status, all) = missing(&["answer-lost-closed", "answer-lost-closed-twice"]);
    assert_eq!((status, all.len()), (Status::NotVerified, 2));
}

#[test]
fn a_run_verifies_once_it_is_checked_and_no_longer_once_the_code_changed() {
    let project = built(&keyed(), &keyed(), &["request-lost"]);
    let target = "no-duplicate-order.request-lost";
    let runs = of_code(&keyed(), &keyed());
    let (_, run) = runs
        .iter()
        .find(|(name, _)| name == "request-lost")
        .unwrap();
    project.write(
        "contracts/place-order/runs/by-hand.json",
        &edited(run, |run| {
            run["about"]["source"] = json!("hand");
        }),
    );
    let found = scenario(&project, target);
    assert_eq!(found.status, Status::Partial, "a run by hand shows nothing");

    project.write("contracts/place-order/runs/request-lost.json", run);
    let found = scenario(&project, target);
    assert_eq!(found.status, Status::Partial);
    check(&project, "request-lost");
    assert_eq!(scenario(&project, target).status, Status::Verified);

    project.write("src/orders/service.ts", &"another line\n".repeat(50));
    assert_eq!(scenario(&project, target).status, Status::Stale);
    let contract = project.drawn("place-order");
    assert_eq!(contract.headline.says, "Nothing is broken");
}

/// The check's file has the hash of the whole contract, and a run says
/// the same of the code whatever else the contract says.
#[test]
fn a_run_stays_verified_while_the_contract_as_it_is_now_finds_the_same_of_it() {
    let project = built(&keyed(), &keyed(), &[]);
    let before = project.drawn("place-order");
    let edit = |change: &dyn Fn(&mut Value)| {
        project.write(
            "contracts/place-order/contract.json",
            &edited(&keyed(), change),
        );
    };
    edit(&|contract| {
        contract["about"] = json!("Said in other words.");
        contract["paths"] = json!(["src/orders/", "src/web/"]);
    });
    let now = project.drawn("place-order");
    assert_eq!(
        standing(&project),
        [
            "no-duplicate-order Verified",
            "no-dropped-order Verified",
            "order-and-receipt-match Verified",
        ]
    );
    assert_eq!(now.headline.says, before.headline.says);
    let of_its_check =
        || match crate::contracts::trace::told(&project.0, "place-order/normal", None) {
            crate::contracts::trace::Told::Drawn { trace, .. } => trace.check.unwrap().stands,
            other => panic!("{other:?}"),
        };
    assert_eq!(of_its_check(), Stands::Current);

    // Two receipts are asked for now, and the runs made one: what they
    // show of the other properties stays.
    edit(&|contract| contract["invariants"][2]["times"] = json!(2));
    let target = "order-and-receipt-match.normal";
    let of_each: Vec<Status> = (properties(&project).iter())
        .map(|property| property.status)
        .collect();
    assert_eq!(
        of_each,
        [Status::Verified, Status::Verified, Status::Broken]
    );
    let out_of_date = |target: &str| {
        let contract = project.drawn("place-order");
        let mut all = contract.invariants.iter();
        all.find(|one| one.id == target).unwrap().proof.tally.stale
    };
    assert_eq!(out_of_date(target), 1);
    assert_eq!(out_of_date("no-duplicate-order.request-lost"), 0);
    assert!(matches!(of_its_check(), Stands::Stale { .. }));
    for (name, _) in of_code(&keyed(), &keyed()) {
        check(&project, &name);
    }

    // A check that found it broken, by a contract by which it holds now,
    // which is written as it was at the record's commit.
    edit(&|_| {});
    let found = scenario(&project, target);
    assert_eq!(
        (found.status, found.made.as_deref()),
        (Status::Stale, Some("1 order and 1 receipt email"))
    );
}

/// What breaks a property in a scenario it is not tried with, or in
/// several at once, is one more broken scenario of it.
#[test]
fn a_break_outside_the_scenarios_of_a_property_is_not_lost() {
    let project = built(&keyed(), &keyed(), &[]);
    let runs = of_code(&keyed(), &keyed());
    let (_, run) = runs
        .iter()
        .find(|(name, _)| name == "answer-lost-closed")
        .unwrap();
    // The first commit was rolled back, and its answer was kept.
    let rolled_back = edited(run, |run| {
        for event in run["events"].as_array_mut().unwrap() {
            if event["event"] == "handled" {
                event["counts"] = json!({ "order": 0, "receipt": 0 });
            }
        }
    });
    project.write("contracts/place-order/runs/rolled-back.json", &rolled_back);
    check(&project, "rolled-back");
    assert_eq!(
        standing(&project),
        [
            "no-duplicate-order Verified",
            "no-dropped-order Broken",
            "  no-dropped-order Broken, fix Code",
            "order-and-receipt-match Verified",
        ]
    );
    let properties = properties(&project);
    let one = &properties[1].scenarios[0];
    assert_eq!(
        (one.id, one.name.as_str()),
        (
            None,
            "The answer is lost, and orders-api sees that Shop is gone"
        )
    );
}

/// A server that may stop between its writes keeps no two numbers alike,
/// whatever its runs show.
#[test]
fn writes_that_are_not_one_transaction_break_what_is_to_match() {
    let contract = turned(&keyed(), &[("/world/server/same_tx", json!(false))]);
    let project = built(&contract, &contract, &[]);
    let found = scenario(&project, "order-and-receipt-match.normal");
    assert_eq!(
        (found.status, found.made.as_deref()),
        (Status::Broken, Some("1 order and 0 receipt emails"))
    );

    // No scenario alone makes a second order. The model, with all of it
    // at once, stops the server once the order is written and no answer
    // kept, so that the resend makes another.
    assert_eq!(properties(&project)[0].status, Status::Verified);
    let of = crate::contracts::contract::of_pattern(
        &crate::contracts::named::Project::of(&project.0),
        "place-order",
        None,
    );
    let Ok(of) = of else { panic!("it reads") };
    let tool = of.pattern.together(|_| false)[0].tool();
    let stopped = |at: u64, n: u32, order: u32| json!({ "at": at, "event": "stopped", "n": n, "counts": { "order": order, "receipt": 0 } });
    let run = json!({
        "title": "Both", "run_of": "place-order",
        "about": { "source": "model_check", "tool": tool },
        "events": [
            { "at": 0, "event": "sent", "n": 1 },
            stopped(3, 1, 1),
            { "at": 10_000, "event": "gave_up", "n": 1 },
            { "at": 10_000, "event": "sent", "n": 2 },
            stopped(10_003, 2, 2),
        ],
    });
    project.write(
        "contracts/place-order/model/no-duplicate-order.json",
        &run.to_string(),
    );
    let found = &properties(&project)[0];
    assert_eq!(
        (found.status, found.scenarios[0].made.as_deref()),
        (Status::Broken, Some("2 orders"))
    );
    assert_eq!(
        found.scenarios[0].name,
        "orders-api stops between its writes"
    );
}

#[test]
fn a_pattern_s_contract_is_its_properties_and_their_scenarios_and_has_no_table() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let contract = project.drawn("place-order");
    assert_eq!(contract.title.as_str(), "Place an order, and send it again");
    assert_eq!(contract.summary.cells.all, 0);
    assert_eq!(
        (contract.rules.len(), contract.recovery.paths.len()),
        (0, 0)
    );
    let invariants = contract.invariants.iter();
    let invariants: Vec<(&str, &str)> = invariants
        .map(|one| (one.id.as_str(), one.says.as_str()))
        .collect();
    assert_eq!(
        invariants,
        [
            (
                "no-duplicate-order",
                "One intent makes no more than 1 order."
            ),
            (
                "no-duplicate-order.normal",
                "One intent makes no more than 1 order, when nothing goes wrong."
            ),
            (
                "no-duplicate-order.request-lost",
                "One intent makes no more than 1 order, when the request is lost and sent again."
            ),
            (
                "no-duplicate-order.answer-lost-closed",
                "One intent makes no more than 1 order, when the answer is lost, the server sees \
                 the client gone, and the request is sent again."
            ),
            (
                "no-duplicate-order.answer-lost-silent",
                "One intent makes no more than 1 order, when the answer is lost, the server sees \
                 nothing of it, and the request is sent again."
            ),
            (
                "no-duplicate-order.resend-late",
                "One intent makes no more than 1 order, when the answer is lost and the request \
                 is sent again 31 s after the first."
            ),
            (
                "no-dropped-order",
                "An intent whose answer was read made 1 order or more."
            ),
            (
                "no-dropped-order.normal",
                "An intent whose answer was read made 1 order or more, when nothing goes wrong."
            ),
            (
                "no-dropped-order.same-again",
                "An intent whose answer was read made 1 order or more, when the same is asked \
                 for again after the first is answered."
            ),
            (
                "no-dropped-order.other-terminal",
                "An intent whose answer was read made 1 order or more, when another terminal \
                 asks for the same."
            ),
            (
                "order-and-receipt-match",
                "For each order there is 1 receipt email."
            ),
            (
                "order-and-receipt-match.normal",
                "For each order there is 1 receipt email, when nothing goes wrong."
            ),
        ]
    );
}

/// Each switch is told as the contract turned it, with how the code it
/// rests on stands: in what is watched or not, and as it was or not.
#[test]
fn the_code_a_contract_rests_on_is_held_to_what_it_says() {
    let contract = turned(
        PLACE_ORDER,
        &[
            (
                "/world/server/dedup/window",
                json!({ "is": "30s", "at": { "code": "src/orders/rules.ts:1", "comment": true } }),
            ),
            (
                "/world/client/timeout",
                json!({ "is": "10s", "at": [{ "code": "shop/send.ts:1-2" }] }),
            ),
        ],
    );
    let project = built(&contract, &contract, &[]);
    project.write("shop/send.ts", "timeout: 10_000\nretry: 0\n");
    let switch = |project: &Project, key: &str| {
        let sheet = project.drawn("place-order").pattern.unwrap().sheet.unwrap();
        let mut switches = sheet.page.world.into_iter().flat_map(|one| one.switches);
        switches.find(|switch| switch.key == key).unwrap()
    };
    for (key, value, watch) in [
        ("server.dedup.when", "undelivered_only", Watched::Watched),
        ("server.dedup.window", "30s", Watched::Comment),
        ("client.timeout", "10s", Watched::NotWatched),
        ("server.same_tx", "true", Watched::NotSaid),
    ] {
        let switch = switch(&project, key);
        assert_eq!(
            (switch.value.as_str(), switch.watch),
            (value, Some(watch)),
            "{key}"
        );
        assert!(
            switch.excerpts.iter().all(|at| at.problem.is_none()),
            "{switch:?}"
        );
    }
    let says = |project: &Project, kind: Needs| -> Vec<String> {
        let all = project.drawn("place-order").attention.into_iter();
        all.filter(|one| one.kind == kind)
            .map(|one| format!("{} {}", one.says, one.detail.unwrap_or_default()))
            .collect()
    };
    assert_eq!(
        says(&project, Needs::NotTold),
        [
            "The contract rests on 1 file it does not watch, so its changes are not seen. Add \
             shop/send.ts to `paths`."
        ]
    );

    project.write("src/orders/rules.ts", "keeps: 30 s\nreplays: any\n");
    let when = switch(&project, "server.dedup.when");
    assert_eq!(
        when.excerpts[0].problem.as_ref().unwrap().en,
        "`replays: undelivered` is not in src/orders/rules.ts:2: the lines it rests on changed"
    );
    let stale = says(&project, Needs::Stale);
    assert!(
        stale.iter().any(|one| one.starts_with(
            "The code that the contract rests on is not as it says, for server.dedup.when."
        )),
        "{stale:?}"
    );
}

/// A contract is measured in one repository: what it rests on in another
/// is held to the text it names there, and no path of `paths` helps.
#[test]
fn the_code_a_contract_rests_on_in_another_repository_is_held_to_its_text_alone() {
    let send = "directories/web/send.ts";
    let of_shop = PLACE_ORDER.replace("src/orders/", "directories/shop/src/orders/");
    let of_shop = edited(&of_shop, |contract| {
        contract["repository"] = json!("shop");
        contract["paths"].as_array_mut().unwrap().push(json!(send));
    });
    let rests = |timeout: Value| {
        let retry = json!({ "code": format!("{send}:2"), "has": "retry: 0" });
        turned(
            &of_shop,
            &[
                ("/world/client/auto_retry", json!({ "is": 0, "at": retry })),
                (
                    "/world/client/timeout",
                    json!({ "is": "10s", "at": timeout }),
                ),
            ],
        )
    };
    let with_text = rests(json!({ "code": format!("{send}:1"), "has": "10_000" }));
    let without = rests(json!({ "code": format!("{send}:1") }));
    let project = Project::with(&[
        ("contracts/place-order/contract.json", &without),
        (
            "directories/shop/src/orders/service.ts",
            &"a line\n".repeat(50),
        ),
        (
            "directories/shop/src/orders/rules.ts",
            "keeps: 30 s\nreplays: undelivered\n",
        ),
        (send, "timeout: 10_000\nretry: 0\n"),
    ]);
    for repository in ["directories/shop", "directories/web"] {
        project.init(repository);
        project.commit(repository);
    }
    let watch = |key: &str| {
        let pattern = project.drawn("place-order").pattern.unwrap();
        let mut switches =
            (pattern.sheet.unwrap().page.world.into_iter()).flat_map(|one| one.switches);
        switches.find(|switch| switch.key == key).unwrap().watch
    };
    let says = || -> Vec<String> {
        let all = project.drawn("place-order").attention.into_iter();
        all.filter(|one| !one.of.is_empty())
            .map(|one| format!("{} {}", one.says, one.detail.unwrap_or_default()))
            .collect()
    };
    assert_eq!(watch("client.auto_retry"), Some(Watched::ByText));
    assert_eq!(watch("client.timeout"), Some(Watched::Outside));
    assert_eq!(
        says(),
        [
            "The contract rests on 1 file outside the repository it is measured in, so its changes \
             are not seen. Beside each `at` in directories/web/send.ts, name a text of its lines \
             in `has`, to be told once the text is gone."
        ]
    );

    project.write("contracts/place-order/contract.json", &with_text);
    assert_eq!(watch("client.timeout"), Some(Watched::ByText));
    assert_eq!(says(), Vec::<String>::new());

    project.write(send, "timeout: 20_000\nretry: 0\n");
    let [one] = &says()[..] else {
        panic!("{:?}", says())
    };
    assert!(
        one.starts_with(
            "The code that the contract rests on is not as it says, for client.timeout."
        ),
        "{one}"
    );
}

/// Only what is in the project is read, whatever a contract names.
#[cfg(unix)]
#[test]
fn the_code_a_contract_rests_on_is_read_in_the_project_alone() {
    let contract = turned(
        PLACE_ORDER,
        &[(
            "/world/server/dedup/when",
            json!({ "is": "undelivered_only", "at": { "code": "src/rules.ts:1-2", "has": "replays" } }),
        )],
    );
    let project = Project::with(&[("contracts/place-order/contract.json", &contract)]);
    let elsewhere = TempDir::new();
    std::fs::write(elsewhere.join("rules.ts"), "replays: undelivered\nsecret\n").unwrap();
    let rules = project.0.join("src/rules.ts");
    std::fs::create_dir_all(project.0.join("src")).unwrap();
    let problem = || {
        let pattern = project.drawn("place-order").pattern.unwrap();
        let mut rests = pattern.grounded.rests();
        let (_, when) = rests.find(|(of, _)| *of == "server.dedup.when").unwrap();
        when.excerpt.problem.clone().map(|problem| problem.en)
    };
    assert_eq!(problem().as_deref(), Some("src/rules.ts is not there"));

    let link = |to: &Path| {
        let _ = std::fs::remove_file(&rules);
        std::os::unix::fs::symlink(to, &rules).unwrap();
    };
    link(&elsewhere.join("rules.ts"));
    assert_eq!(
        problem().as_deref(),
        Some("src/rules.ts leads out of the project, so it is not read")
    );
    link(&elsewhere);
    assert_eq!(
        problem().as_deref(),
        Some("src/rules.ts leads out of the project, so it is not read")
    );
    project.write("shared/rules.ts", "replays: undelivered\nkeeps: 30 s\n");
    link(&project.0.join("shared/rules.ts"));
    assert_eq!(problem(), None);
    project.write("shared/rules.ts", "replays: undelivered\n");
    assert_eq!(
        problem().as_deref(),
        Some("src/rules.ts has 1 line, and the contract rests on 1-2")
    );
    link(&project.0.join("shared"));
    assert_eq!(problem().as_deref(), Some("src/rules.ts is no file"));
}

/// A page is told again once the code that a contract rests on changed,
/// though the contract does not watch it.
#[test]
fn a_change_of_code_that_is_not_watched_is_told() {
    let at = json!({ "is": "10s", "at": { "code": "shop/send.ts:1", "has": "10_000" } });
    let contract = turned(PLACE_ORDER, &[("/world/client/timeout", at)]);
    let project = Project::with(&[
        ("contracts/place-order/contract.json", &contract),
        ("shop/send.ts", "timeout: 10_000\n"),
    ]);
    let before = project.tag("place-order");
    assert_eq!(project.tag("place-order"), before);
    project.write("shop/send.ts", "timeout: 20_000, and more\n");
    assert_ne!(project.tag("place-order"), before);
}

#[test]
fn every_problem_of_a_pattern_s_contract_is_told_at_once_with_its_place() {
    let wrong = edited(PLACE_ORDER, |contract| {
        contract["subject"].as_object_mut().unwrap().remove("says");
        contract["invariants"][0]["keeps"] = json!("exactly_once");
        contract["invariants"][1]["of"] = json!("parcel");
        contract["invariants"][2]["per"] = json!("receipt");
        let world = &mut contract["world"];
        world["person"]["retry_on_error"] = json!({ "is": "never", "within": "1m" });
        world["client"]["timeout"] = json!("soon");
        world["client"]["auto_retry"] = json!("twice");
        world["client"]["gives_up"] = json!("10s");
        world["network"]["faults"] = json!(["request_lost", "request_lost", "fire", "resend_late"]);
        world["server"]["id"] = json!("the api");
        world["server"]["dedup"]["when"]["at"] = json!({ "code": "../rules.ts:2" });
        world["server"]["dedup"]["window"] = json!({ "is": "30s", "at": { "code": "rules.ts" } });
        world["server"].as_object_mut().unwrap().remove("same_tx");
        contract["grounding"]["inputs"][0]["stands_for"] = json!("weather");
    });
    let project = Project::with(&[("contracts/place-order/contract.json", &wrong)]);
    assert_eq!(
        project.problems("place-order"),
        [
            "subject.says is missing: say what one intent is",
            "world.person.retry_on_error.within is said of `never`: nothing is sent again",
            "world.client.timeout is `soon`: write a number and a unit, as `500ms`, `30s`, \
             `5m`, `24h` or `2d`",
            "world.client.auto_retry: invalid type: string \"twice\", expected u32",
            "world.client: it has no `gives_up`",
            "world.network.faults[1] is \"request_lost\", which is listed before",
            "world.network.faults[2] is `fire`: one of `request_lost`, `answer_lost_closed`, \
             `answer_lost_silent`, `request_late`, `request_twice`",
            "world.network.faults[3] is `resend_late`: a late resend follows from \
             world.person.retry_on_error, and how late from its `within`",
            "world.server.id: the id `the api` is not letters, digits, `-`, `_` and `.` alone",
            "world.server.dedup.window.at.code is `rules.ts`: write a file and its lines, as \
             `src/rules.ts:22-26`",
            "world.server.dedup.when.at.code: `../rules.ts` leaves the folder that holds \
             `contracts`",
            "world.server.same_tx is missing: say whether all that a request makes is written \
             at once, `true` or `false`",
            "grounding.inputs[0].stands_for is `weather`: one of `client`, `network`, \
             `disconnect`, `clock`",
            "invariants[0].keeps is `exactly_once`: one of `at_most_once`, \
             `once_acknowledged`, `matches`",
            "invariants[1].of is `parcel`, which `grounding.counts` does not count",
            "invariants[2].per is what `of` is: nothing is counted against itself",
        ]
    );
}

/// What the switches say together cannot be so.
#[test]
fn switches_that_cannot_be_together_are_a_problem() {
    for (turns, problem) in [
        (
            vec![("/world/server/dedup/match_by", json!("key"))],
            "world.server.dedup.match_by is `key`, and world.client.identifies_intent is `none`: \
             the request has no key to match by. Say `key_per_intent` there, or `body` here",
        ),
        (
            vec![("/world/server/dedup/window", json!("10s"))],
            "world.client.timeout is 10s and world.server.dedup.window is 10s: the answer is \
             forgotten before anything is sent again",
        ),
        (
            vec![(
                "/world/person/retry_on_error",
                json!({ "is": "manual", "within": "8s" }),
            )],
            "world.person.retry_on_error.within is 8s and world.client.timeout is 10s: no error \
             is shown by then to send again on",
        ),
        (
            vec![("/world/server/id", json!("client"))],
            "world.server.id is `client`, which world.client has too",
        ),
        (
            vec![(
                "/grounding/real/0/reacts",
                json!({ "request-late": { "says": "Does it" } }),
            )],
            "grounding.real[0].reacts.request-late: the contract has no such scenario, \
             it has `normal`, `request-lost`, `answer-lost-closed`, `answer-lost-silent`, \
             `resend-late`, `same-again`, `other-terminal`",
        ),
    ] {
        let project = Project::with(&[(
            "contracts/place-order/contract.json",
            &turned(PLACE_ORDER, &turns),
        )]);
        assert_eq!(project.problems("place-order"), [problem]);
    }
    // With nothing sent again, how soon the answer is forgotten is no
    // matter.
    let never = turned(
        PLACE_ORDER,
        &[
            ("/world/server/dedup/window", json!("10s")),
            ("/world/person/retry_on_error", json!("never")),
            ("/grounding/real", json!([])),
            ("/mutations", json!([])),
        ],
    );
    Project::with(&[("contracts/place-order/contract.json", &never)]).drawn("place-order");
}

#[test]
fn the_form_before_this_one_is_refused_with_where_each_key_goes() {
    let old = json!({
        "pattern": "idempotent-retry",
        "title": "Place an order",
        "operation": "POST /orders",
        "client": { "id": "client", "gives_up": "10s" },
        "server": { "id": "api", "keeps": "30s", "replays": "undelivered" },
        "effects": [{ "id": "order", "effect": "commit" }],
        "faults": ["request_lost", "resend_late"],
    });
    let project = Project::with(&[("contracts/place-order/contract.json", &old.to_string())]);
    assert_eq!(
        project.problems("place-order"),
        [
            "client: the client is `world.client` now, and its `gives_up` is \
             `world.client.timeout`",
            "server: the server is `world.server` now, its `keeps` is \
             `world.server.dedup.window`, and its `replays` is `world.server.dedup.when`, where \
             `undelivered` is `undelivered_only`",
            "effects: what is counted is `grounding.counts` now, and what must hold of it, with \
             the `times` of an effect, is in `invariants`",
            "faults: the faults are `world.network.faults` now, without `resend_late`, which \
             follows from `world.person.retry_on_error`",
        ]
    );
}

#[test]
fn what_a_contract_of_a_pattern_does_not_have_is_a_problem() {
    for (edit, problem) in [
        (
            json!({ "pattern": "two-phase-commit" }),
            "pattern is \"two-phase-commit\": Cox has `idempotent-retry`",
        ),
        (json!({ "rules": [] }), "rules"),
        (
            json!({ "mutations": [{ "id": "m", "breaks": "b", "protects": ["no-order"], "fail": ["t"] }] }),
            "mutations[0] (m): protects names `no-order`, which is no",
        ),
    ] {
        let text = edited(PLACE_ORDER, |contract| {
            for (key, value) in edit.as_object().unwrap() {
                contract[key] = value.clone();
            }
        });
        let project = Project::with(&[("contracts/place-order/contract.json", &text)]);
        let problems = project.problems("place-order");
        assert!(
            problems.len() == 1 && problems[0].starts_with(problem),
            "{problems:?}"
        );
    }
}

/// A record of a property is fresh while the property asks the same of a
/// run, whatever else of the contract changes: turning a switch makes
/// nothing untrue of what the code did.
#[test]
fn a_record_of_a_property_is_stale_once_what_it_asks_changed() {
    let project = Project::with(&[
        ("contracts/place-order/contract.json", PLACE_ORDER),
        ("src/orders/service.ts", "export const place = 1;\n"),
    ]);
    project.init("");
    let commit = project.commit("");
    let of =
        |id: &str| json!({ "for": id, "verdict": "conformant", "commit": commit, "test": "a" });
    project.write(
        "contracts/place-order/evidence.json",
        &json!({ "records": [
            of("no-duplicate-order"), of("no-duplicate-order.resend-late"), of("order-and-receipt-match"),
        ] })
        .to_string(),
    );
    let stale = |text: &str| -> Vec<String> {
        project.write("contracts/place-order/contract.json", text);
        let contract = project.drawn("place-order");
        let invariants = contract.invariants.iter();
        let stale = invariants.filter(|one| {
            let mut records = one.proof.records.iter();
            records.any(|record| record.fresh != Fresh::Fresh)
        });
        stale.map(|one| one.id.clone()).collect()
    };
    assert_eq!(stale(PLACE_ORDER), Vec::<String>::new());
    let reworded = turned(
        &with_when("any"),
        &[("/invariants/0/says", json!("Never two orders for one wish"))],
    );
    assert_eq!(stale(&reworded), Vec::<String>::new());
    let twice = edited(PLACE_ORDER, |contract| {
        contract["invariants"][2]["times"] = json!(2);
    });
    assert_eq!(stale(&twice), ["order-and-receipt-match"]);
    let later = turned(PLACE_ORDER, &[("/world/server/dedup/window", json!("40s"))]);
    assert_eq!(stale(&later), ["no-duplicate-order.resend-late"]);
}
