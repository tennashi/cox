//! What the Contracts page is told of a contract of a pattern, read as
//! the page reads it: the JSON, and the figures by their lines. The words
//! follow from the contract's switches and from what its runs show.

use super::pattern::{PLACE_ORDER, built, check, keyed, turned, with_when};
use super::*;
use crate::contracts::pattern::{lines, of_code, of_model};

fn page(project: &Project) -> Value {
    serde_json::to_value(project.drawn("place-order").pattern.unwrap()).unwrap()
}

/// The scenario `target` of the page, as `no-dropped-order.same-again`.
fn case(page: &Value, target: &str) -> Value {
    let properties = page["properties"].as_array().unwrap().iter();
    let mut cases = properties.flat_map(|one| one["scenarios"].as_array().unwrap());
    let found = cases.find(|one| one["target"] == target);
    found.unwrap_or_else(|| panic!("no {target}")).clone()
}

/// The text of `parts`, with the switches told after it.
fn said(parts: &Value) -> String {
    let parts = parts.as_array().unwrap().iter();
    let part = |part: &Value| {
        let vars = part.get("vars").map(|vars| format!(" {}", words(vars)));
        format!(
            "{}{}",
            part["text"].as_str().unwrap(),
            vars.unwrap_or_default()
        )
    };
    parts.map(part).collect()
}

fn words(all: &Value) -> String {
    let all = all.as_array().unwrap().iter();
    let all: Vec<&str> = all.map(|one| one.as_str().unwrap()).collect();
    format!("[{}]", all.join(", "))
}

/// Why a scenario came out so, and what to change.
fn because(case: &Value) -> [String; 2] {
    let why = &case["because"];
    let fix = &case["fix"];
    [
        format!(
            "{}: {} {}: {}",
            why["tone"].as_str().unwrap(),
            why["title"].as_str().unwrap(),
            words(&why["vars"]),
            said(&why["says"])
        ),
        fix["target"].as_str().map_or_else(String::new, |target| {
            format!("{target}: {}", said(&fix["says"]))
        }),
    ]
}

/// What there is to look at: each row's kind or property, what it says,
/// and where each of its scenarios leads.
fn rows(page: &Value) -> Vec<String> {
    let rows = page["rows"].as_array().unwrap().iter();
    rows.map(|row| {
        let of = row.get("property").unwrap_or(&row["kind"]);
        let says = row.get("says").map(|says| format!(" {}", said(says)));
        let jumps = row["scenarios"].as_array().unwrap().iter().map(|jump| {
            format!(
                " {}.{} ({})",
                jump["property"].as_str().unwrap(),
                jump["scenario"].as_str().unwrap(),
                jump.get("todo").map_or("", |todo| todo.as_str().unwrap())
            )
        });
        format!(
            "{} {}:{}{}",
            row["tone"].as_str().unwrap(),
            of.as_str().unwrap(),
            says.unwrap_or_default(),
            jumps.collect::<String>()
        )
    })
    .collect()
}

/// The figure of the first run of the scenario `target`, by its lines.
fn figure(project: &Project, target: &str) -> Vec<String> {
    let sheet = project.drawn("place-order").pattern.unwrap().sheet.unwrap();
    let mut cases = sheet.page.properties.iter().flat_map(|one| &one.scenarios);
    let case = cases.find(|one| one.target == target).unwrap();
    lines(&case.runs[0].figure)
}

/// The resend after a loss that the server did not see: nothing tells it
/// from a new order, so that the order is made twice.
#[test]
fn a_design_that_breaks_is_told_by_the_switches_it_breaks_by_and_by_those_that_would_keep_it() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    let page = page(&project);
    assert_eq!(
        page["headline"],
        json!({ "tone": "bad", "says": "2 of 3 properties are broken" })
    );
    assert_eq!(
        rows(&page),
        [
            "bad no-duplicate-order: no-duplicate-order.answer-lost-silent (Change the contract) \
             no-duplicate-order.resend-late (Change the contract)",
            "bad no-dropped-order: no-dropped-order.other-terminal (Change the contract)",
            "look gap: no-duplicate-order.answer-lost-closed (Mutation not run)",
        ]
    );

    let silent = case(&page, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent["status"], "broken");
    assert_eq!(silent["made"], "2 orders (expected 1)");
    assert_eq!(silent["over"], true);
    assert_eq!(
        because(&silent),
        [
            "bad: Breaks with these together [server.dedup.when, server.dedup.match_by, \
             client.identifies_intent]: orders-api gives an answer again only when it saw the \
             disconnect. This answer counts as delivered, so it does the work again. It is a \
             resend, so the work is done twice.",
            "Contract's switches: Add a key for each intent to the request, and match by key \
             (`match_by: key`). Give the kept answer even when it was delivered (`when: any`). \
             Changing only `when: any` newly breaks `no-dropped-order` (Same again on purpose). \
             For every property to hold, this is needed too: Do not resend once answers are no \
             longer looked for (`within: 30s` of `retry_on_error`).",
        ]
    );
    assert_eq!(
        figure(&project, "no-duplicate-order.answer-lost-silent"),
        [
            "1 0 ms: Sends the request",
            "2 3 ms: Runs `POST /orders` = 1 order, 1 receipt email",
            "3 5 ms: Answer lost (orders-api: Does not see the disconnect → records the answer \
             as delivered [server.dedup.when])",
            "... 10 s later",
            "4-5 10 s: Times out. [client.timeout]Resends by hand with the same body \
             [person.retry_on_error]",
            "6 10.003 s: !Runs `POST /orders` again (why: The answer of step 2 counts as \
             delivered → no answer to give [server.dedup.when]) = !2 orders, !2 receipt emails",
            "7 10.006 s: Reads the answer",
            "What Shop takes it for: Answered → takes the work as done once",
            "What orders-api is left with: !2 orders and 2 receipt emails (1 too many)",
        ]
    );

    // The answer kept for a resend goes to the order of another terminal.
    let other = case(&page, "no-dropped-order.other-terminal");
    assert_eq!(other["made"], "1 order (expected 2)");
    assert_eq!(
        other["fix"]["says"][0]["text"].as_str().unwrap(),
        "Add a key for each intent to the request, and match by key (`match_by: key`). For every \
         property to hold, this is needed too: Give the kept answer even when it was delivered \
         (`when: any`). Do not resend once answers are no longer looked for (`within: 30s` of \
         `retry_on_error`)."
    );
    let told = figure(&project, "no-dropped-order.other-terminal");
    assert_eq!(told[0], "intent 1: First terminal");
    assert_eq!(
        told[4],
        "intent 2: The same from a second terminal [person.same_body_elsewhere]"
    );
    assert!(
        told[6].contains("!Does no work, and gives the answer of intent #1")
            && told[6].ends_with("= !1 order (expected 2), !1 receipt email (expected 2)"),
        "{told:#?}"
    );
}

/// Any kept answer is given again, so that the silent loss is mended, and
/// an order made on purpose is dropped.
#[test]
fn an_order_that_is_dropped_is_told_as_the_intent_that_got_another_s_answer() {
    let contract = with_when("any");
    let page = page(&built(&contract, &contract, &[]));
    let silent = case(&page, "no-duplicate-order.answer-lost-silent");
    assert_eq!(
        (&silent["status"], &silent["made"], &silent["over"]),
        (&json!("verified"), &json!("1 order"), &json!(false))
    );
    assert_eq!(
        because(&silent)[0],
        "ok: Holds with these [server.dedup.match_by, server.dedup.when]: When a request with the \
         same body comes within 30 s, orders-api gives the answer it kept, delivered or not, and \
         does no work."
    );
    let again = case(&page, "no-dropped-order.same-again");
    assert_eq!(again["name"], "Same again on purpose");
    assert_eq!(again["vars"], json!(["person.new_intent_same_body"]));
    let [why, fix] = because(&again);
    assert!(
        why.ends_with(
            "A request of another intent gets the same answer, so it is told done while nothing \
             was done for it."
        ),
        "{why}"
    );
    assert!(
        fix.starts_with("Contract's switches: Add a key for each intent to the request"),
        "{fix}"
    );
    let ended = again["runs"][0]["figure"]["ended"].as_array().unwrap();
    assert_eq!(ended[1]["note"], "(1 missing)");
}

#[test]
fn a_design_that_holds_is_told_by_what_keeps_it_and_by_the_holes_alone() {
    let project = built(&keyed(), &keyed(), &[]);
    let told = page(&project);
    assert_eq!(told["headline"]["tone"], "look");
    assert_eq!(
        rows(&told),
        ["look gap: no-duplicate-order.answer-lost-closed (Mutation not run)"]
    );
    let late = case(&told, "no-duplicate-order.resend-late");
    assert_eq!(late["status"], "verified");
    assert!(late.get("fix").is_none());
    // One request that is simply done rests on no switch.
    let normal = case(&told, "no-duplicate-order.normal");
    assert!(normal.get("because").is_none());
    let properties = told["properties"].as_array().unwrap().iter();
    let told: Vec<&str> = properties
        .map(|one| one["tally"].as_str().unwrap())
        .collect();
    assert_eq!(told, ["5 scenarios", "3 scenarios", "1 scenario"]);
}

/// The contract says that any kept answer is given again, and the code
/// gives only one it saw was not delivered.
#[test]
fn code_that_parts_from_the_rules_is_drawn_beside_what_they_expect() {
    let project = built(&with_when("any"), PLACE_ORDER, &[]);
    let page = page(&project);
    assert_eq!(
        rows(&page)[..3],
        [
            "bad no-duplicate-order: no-duplicate-order.answer-lost-silent (Change the code) \
             no-duplicate-order.resend-late (Change the contract)",
            "bad no-dropped-order: no-dropped-order.other-terminal (Change the contract)",
            "look mismatch: no-dropped-order.same-again (Decide which is right)",
        ]
    );
    assert_eq!(
        because(&case(&page, "no-duplicate-order.answer-lost-silent")),
        [
            "parts: The code does not do as these say [server.dedup.match_by, server.dedup.when]: \
             The contract: When a request with the same body comes within 30 s, orders-api gives \
             the answer it kept, delivered or not, and does no work. The code: did the work, and \
             gave no answer it kept.",
            "Code: orders-api does as `when: undelivered_only` says. Change it to do as the \
             contract's `when: any`.",
        ]
    );
    let again = case(&page, "no-dropped-order.same-again");
    assert_eq!(again["status"], "mismatch");
    assert_eq!(again["over"], false);
    assert_eq!(
        because(&again)[1],
        "Contract or code: Decide which is right, the contract or the code: the contract says \
         `when: any`, and orders-api does as `when: undelivered_only` says. Changing the contract \
         to `when: undelivered_only` breaks `no-duplicate-order` (Silent disconnect)."
    );
    let told = figure(&project, "no-dropped-order.same-again");
    let parted = told.iter().find(|line| line.contains("by the contract"));
    assert_eq!(
        parted.unwrap(),
        "5 15.003 s: Runs `POST /orders` = 2 orders, 2 receipt emails; by the contract: !Does no \
         work, and gives the answer of intent #1 (why: The answer of step 2 (same body) is given \
         again, delivered or not [server.dedup.match_by, server.dedup.when]) = !1 order \
         (expected 2), !1 receipt email (expected 2)"
    );
}

#[test]
fn what_was_not_run_is_told_as_a_hole_and_what_the_rules_break_is_broken() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let told = page(&project);
    assert!(told.get("checked").is_none());
    let silent = case(&told, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent["made"], "By the contract, 2 orders (expected 1)");
    assert_eq!(silent["runs"], json!([]));
    assert_eq!(silent["test"], json!({ "state": "not_run" }));
    assert_eq!(silent["model"], json!({ "state": "not_run" }));
    let lost = case(&told, "no-duplicate-order.request-lost");
    assert_eq!(
        (&lost["status"], &lost["made"], &lost["missing"]),
        (&json!("not_verified"), &json!("Not run"), &json!([]))
    );
    assert!(lost.get("why_not").is_none(), "{lost}");
    assert_eq!(
        because(&case(&told, "no-duplicate-order.answer-lost-closed"))[0],
        "ok: By the contract, holds with these [server.dedup.match_by, server.dedup.when]: \
         orders-api keeps an answer whose disconnect it saw as not delivered. A request with the \
         same body gets that answer, and no work is done."
    );
    let rows = rows(&told);
    assert!(
        rows.contains(&"none model: All 9 scenarios".to_owned()),
        "{rows:#?}"
    );

    // One of two ways to run it is.
    let project = built(&keyed(), &keyed(), &["request-lost-twice"]);
    let told = page(&project);
    let lost = case(&told, "no-duplicate-order.request-lost");
    assert_eq!(
        (&lost["status"], &lost["missing"]),
        (&json!("partial"), &json!(["lost twice"]))
    );
    let partial = "look partial: no-duplicate-order.request-lost (Not run: lost twice)";
    let rows = self::rows(&told);
    assert!(rows.contains(&partial.to_owned()), "{rows:#?}");
}

/// A run that the model made of the contract as it was does not count.
#[test]
fn a_model_run_of_an_earlier_contract_is_told_as_not_run() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    for (name, run) in of_model(&with_when("any")) {
        project.write(&format!("contracts/place-order/model/{name}.json"), &run);
    }
    let told = page(&project);
    let silent = case(&told, "no-duplicate-order.answer-lost-silent");
    assert_eq!(
        silent["model"],
        json!({ "state": "not_run", "says": "Not run since the contract changed" })
    );
    let rows = rows(&told);
    let all = "none model: All 9 scenarios: Run before the contract changed";
    assert!(rows.contains(&all.to_owned()), "{rows:#?}");
}

#[test]
fn the_model_is_told_with_what_it_was_asked_and_what_it_can_do() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    let told = page(&project);
    let model = |target: &str| case(&told, target)["model"].clone();
    let silent = model("no-duplicate-order.answer-lost-silent");
    assert_eq!(
        (&silent["result"], &silent["tone"], &silent["says"]),
        (
            &json!("Breaks"),
            &json!("bad"),
            &json!("Up to 10,000 random runs")
        )
    );
    let invariant = &silent["invariant"];
    assert_eq!(invariant["file"], "idempotent_retry.qnt");
    let first = invariant["lines"][0]["text"].as_str().unwrap();
    assert!(first.starts_with("val atMostOnce ="), "{first}");
    let does = |model: &Value| -> String {
        let actions = model["actions"].as_array().unwrap().iter();
        let names = actions.map(|one| {
            let this = if one["this"] == true { "*" } else { "" };
            format!("{}{this}", one["id"].as_str().unwrap())
        });
        names.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(
        does(&silent),
        "send resend giveUp handle readAnswer answerLost*"
    );
    assert_eq!(
        does(&model("no-duplicate-order.normal")),
        "send resend giveUp handle readAnswer"
    );
    let instance = silent["instance"].as_str().unwrap();
    assert!(instance.contains("WHEN=\"undelivered_only\""), "{instance}");
}

/// What a test stood in for, where it put the fault in, and the part of
/// the real code that met it.
#[test]
fn a_test_is_told_by_what_it_put_in_and_how_the_code_reacted() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    let told = page(&project);
    assert_eq!(
        told["boundary"],
        json!({
            "inputs": [{ "id": "disconnect", "name": "Disconnect", "by": "`AbortController`" }],
            "real": [{
                "id": "service", "name": "`service.ts`",
                "says": [{ "text": "Looks for a kept answer, then does the work" }],
            }],
        })
    );
    let test = case(&told, "no-duplicate-order.answer-lost-closed")["test"].clone();
    let keys = ["injected", "result", "tone", "put", "at", "did", "saw"];
    assert_eq!(
        keys.map(|key| test[key].as_str().unwrap()),
        [
            "Disconnects before the answer",
            "1 order and 1 receipt email",
            "ok",
            "disconnect",
            "service",
            "Of send 1, its signal aborts once the server handled it, before the answer is written.",
            "Finds the answer it kept",
        ]
    );
    assert_eq!(
        test["excerpts"]["saw"][0]["lines"],
        json!([{ "n": 2, "text": "replays: undelivered" }])
    );
    // No fault is put in with nothing, and met by nothing.
    let normal = case(&told, "no-duplicate-order.normal")["test"].clone();
    assert!(normal.get("put").is_none() && normal.get("at").is_none());
}

#[test]
fn the_code_a_switch_was_read_from_is_shown_as_it_is_now() {
    let contract = turned(
        PLACE_ORDER,
        &[
            (
                "/world/server/dedup/window",
                json!({ "is": "30s", "at": { "code": "src/orders/rules.ts:1-2", "has": "30 s" } }),
            ),
            (
                "/world/client/timeout",
                json!({ "is": "10s", "at": { "code": "shop/send.ts:1-200", "has": "10_000" } }),
            ),
        ],
    );
    let project = built(&contract, &contract, &[]);
    let long = format!("{}timeout: 10_000\n{}", "\n".repeat(99), "x\n".repeat(100));
    project.write("shop/send.ts", &long);
    let excerpt = |key: &str| {
        let page = page(&project);
        let groups = page["world"].as_array().unwrap().iter();
        let mut switches = groups.flat_map(|one| one["switches"].as_array().unwrap());
        let switch = switches.find(|one| one["key"] == key).unwrap();
        switch["excerpts"][0].clone()
    };

    let window = excerpt("server.dedup.window");
    assert_eq!(window["file"], "src/orders/rules.ts");
    let href = window["href"].as_str().unwrap();
    assert!(
        href.starts_with("cox://open/") && href.ends_with("/src/orders/rules.ts#L1"),
        "{href}"
    );
    assert_eq!(
        window["lines"],
        json!([
            { "n": 1, "text": "keeps: 30 s", "mark": true },
            { "n": 2, "text": "replays: undelivered" },
        ])
    );
    assert!(window.get("problem").is_none());

    // So much of a long part as has what is looked for.
    let timeout = excerpt("client.timeout");
    let lines = timeout["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 62);
    assert_eq!(lines[0], json!({ "text": "… 94 lines before" }));
    assert_eq!(
        lines[6],
        json!({ "n": 100, "text": "timeout: 10_000", "mark": true })
    );
    assert_eq!(lines[61], json!({ "text": "… 46 more lines" }));

    // Lines that no longer say it are shown all the same.
    project.write("src/orders/rules.ts", "keeps: 60 s\nreplays: undelivered\n");
    let window = excerpt("server.dedup.window");
    assert_eq!(
        window["problem"],
        "`30 s` is not in src/orders/rules.ts:1-2: the lines it rests on changed"
    );
    assert_eq!(window["lines"][0], json!({ "n": 1, "text": "keeps: 60 s" }));
    let rows = rows(&page(&project));
    let moved =
        "stale stale: The code on the lines the contract names changed. [server.dedup.window]";
    assert!(rows.contains(&moved.to_owned()), "{rows:#?}");

    std::fs::remove_file(project.0.join("src/orders/rules.ts")).unwrap();
    let window = excerpt("server.dedup.window");
    assert_eq!(window["problem"], "src/orders/rules.ts is not there");
    assert_eq!(window["lines"], json!([]));
    assert!(window.get("href").is_none());
}

/// What is told of a file that is not read is why, and no line of it.
#[cfg(unix)]
#[test]
fn no_line_of_a_file_outside_the_project_is_shown() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let elsewhere = TempDir::new();
    std::fs::write(elsewhere.join("rules.ts"), "secret\nsecret\n").unwrap();
    std::fs::create_dir_all(project.0.join("src")).unwrap();
    std::os::unix::fs::symlink(&*elsewhere, project.0.join("src/orders")).unwrap();
    let told = page(&project).to_string();
    assert!(
        told.contains("src/orders/rules.ts leads out of the project, so it is not read"),
        "{told}"
    );
    assert!(!told.contains("secret"), "{told}");
}

#[test]
fn a_mutation_is_told_under_the_scenario_it_protects_with_its_change_if_it_is_kept() {
    let project = built(PLACE_ORDER, PLACE_ORDER, &[]);
    let file = "contracts/place-order/evidence.json";
    let record = |record: &Value| {
        let evidence = edited(r#"{ "records": [] }"#, |evidence| {
            evidence["records"]
                .as_array_mut()
                .unwrap()
                .push(record.clone());
        });
        project.write(file, &evidence);
        let page = page(&project);
        let mutations = |target: &str| case(&page, target)["mutations"].clone();
        assert_eq!(mutations("no-duplicate-order.normal"), json!([]));
        (
            mutations("no-duplicate-order.answer-lost-closed")[0].clone(),
            rows(&page),
        )
    };
    let (mutation, _) = record(&json!({
        "for": "skip-lookup", "result": "killed", "by": "mutants",
        "failed": ["orders::answer_lost"], "already_failing": ["orders::late"],
        "diff": "--- a/src/orders/service.ts\n+++ b/src/orders/service.ts\n@@ -43,3 +43,2 @@ fn place\n a line\n-look\n-insert\n+insert\n@@ -90 +89,2 @@\n+--- b\n last\n",
    }));
    assert_eq!(
        mutation,
        json!({
            "id": "skip-lookup",
            "breaks": "Insert the order without looking for a kept answer.",
            "result": "killed",
            "stale": false,
            "failed": ["orders::answer_lost"],
            "already_failing": ["orders::late"],
            "diff": { "file": "src/orders/service.ts", "lines": [
                { "n": 43, "text": "a line" },
                { "text": "look", "kind": "-" },
                { "text": "insert", "kind": "-" },
                { "n": 44, "text": "insert", "kind": "+" },
                { "text": "…" },
                { "n": 89, "text": "--- b", "kind": "+" },
                { "n": 90, "text": "last" },
            ] },
        })
    );

    let (mutation, rows) =
        record(&json!({ "for": "skip-lookup", "result": "survived", "by": "mutants" }));
    assert_eq!(mutation["result"], "survived");
    assert!(mutation.get("diff").is_none());
    assert_eq!(mutation["failed"], json!([]));
    let gap = "look gap: no-duplicate-order.answer-lost-closed (Mutation not caught)";
    assert!(rows.contains(&gap.to_owned()), "{rows:#?}");
}

/// The check is dated while it stands, and says what changed once it does
/// not.
#[test]
fn the_check_is_told_with_its_time_until_the_code_changes() {
    let project = built(&keyed(), &keyed(), &[]);
    let checked = page(&project)["checked"].clone();
    assert_eq!(checked["stale"], false);
    let says = checked["says"].as_str().unwrap();
    assert!(
        says.starts_with("Checked 20") && says.ends_with(" (current)"),
        "{says}"
    );
    let file = "contracts/place-order/evidence.json";
    let caught = edited(r#"{ "records": [] }"#, |evidence| {
        let records = evidence["records"].as_array_mut().unwrap();
        let run = "contracts/place-order/runs/normal.check.json";
        let run = std::fs::read_to_string(project.0.join(run)).unwrap();
        let run: Value = serde_json::from_str(&run).unwrap();
        let commit = run["evidence"][0]["commit"].clone();
        records.push(json!({
            "for": "skip-lookup", "result": "killed", "by": "mutants", "commit": commit,
        }));
    });
    project.write(file, &caught);
    let mutation = |page: &Value| {
        let case = case(page, "no-duplicate-order.answer-lost-closed");
        case["mutations"][0].clone()
    };
    assert_eq!(mutation(&page(&project))["stale"], false);
    project.write("src/orders/service.ts", "another line\n");
    let told = page(&project);
    assert_eq!(
        told["checked"],
        json!({ "says": "1 file changed since it was checked", "stale": true })
    );
    assert_eq!(
        (&mutation(&told)["result"], &mutation(&told)["stale"]),
        (&json!("killed"), &json!(true))
    );
    let lost = case(&told, "no-duplicate-order.request-lost");
    assert_eq!(
        (&lost["status"], &lost["stale"]),
        (&json!("stale"), &json!(["src/orders/service.ts"]))
    );
}

/// A break that is of no scenario of its property has a place of its own
/// on the page.
#[test]
fn a_break_outside_the_scenarios_is_told_where_it_can_be_gone_to() {
    let project = built(&keyed(), &keyed(), &[]);
    let runs = of_code(&keyed(), &keyed());
    let closed = runs.iter().find(|(name, _)| name == "answer-lost-closed");
    let rolled_back = edited(&closed.unwrap().1, |run| {
        for event in run["events"].as_array_mut().unwrap() {
            if event["event"] == "handled" {
                event["counts"] = json!({ "order": 0, "receipt": 0 });
            }
        }
    });
    project.write("contracts/place-order/runs/rolled-back.json", &rolled_back);
    check(&project, "rolled-back");
    let told = page(&project);
    assert_eq!(
        rows(&told)[0],
        "bad no-dropped-order: no-dropped-order.outside (Change the code)"
    );
    let outside = case(&told, "no-dropped-order.outside");
    assert_eq!(
        said(&outside["says"]),
        "The answer is lost, and orders-api sees the disconnect."
    );
    assert_eq!(outside["runs"][0]["trace"], "place-order/rolled-back");
}

/// What a tool says of a record stays as the tool wrote it.
#[test]
fn records_that_are_of_no_scenario_are_told_in_rows_of_their_own() {
    let project = built(&keyed(), &keyed(), &[]);
    let commit = "0123456789012345678901234567890123456789";
    let records = json!({ "records": [
        { "for": "no-duplicate-order", "by": "other", "verdict": "inconclusive", "test": "a",
          "reason": "the tool could not tell", "commit": commit },
        { "for": "no-dropped-order", "by": "other", "verdict": "non_conformant", "test": "b",
          "reason": "the tool saw one dropped" },
        { "for": "nothing-of-it", "by": "other", "verdict": "conformant", "test": "c" },
    ] });
    project.write("contracts/place-order/evidence.json", &records.to_string());
    let told = rows(&page(&project));
    for row in [
        "bad broken: This does not always hold: An intent whose answer was read made 1 order or \
         more. The tool saw one dropped.",
        "look inconclusive: A check could not tell whether 1 of 12 items holds. The tool could \
         not tell.",
        "look not_told: 1 record is of nothing this contract has, and counts for nothing. No \
         item is named nothing-of-it.",
    ] {
        assert!(told.contains(&row.to_owned()), "{row}: {told:#?}");
    }
    let unknown = told
        .iter()
        .find(|row| row.contains("of the code as it is now"));
    assert!(
        unknown
            .unwrap()
            .contains(&format!("the project's folder has no commit `{commit}`")),
        "{told:#?}"
    );
}

/// The names the page reads, which nothing else holds it to.
#[test]
fn the_page_is_told_by_the_names_it_reads() {
    let project = built(&with_when("any"), PLACE_ORDER, &[]);
    let told = page(&project);
    let keys = |value: &Value| -> String {
        let keys: std::collections::BTreeSet<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.into_iter().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(
        keys(&told),
        "boundary checked headline library properties ran_with rows server subject world written"
    );
    assert_eq!(keys(&told["subject"]), "id note says");
    assert_eq!(keys(&told["library"]), "file text");
    assert_eq!(told["written"], with_when("any"));
    assert_eq!(
        keys(&told["properties"][0]),
        "id model says scenarios status tally test vars"
    );
    assert_eq!(
        keys(&told["rows"][0]["scenarios"][0]),
        "name property scenario todo vars"
    );
    let again = case(&told, "no-dropped-order.same-again");
    assert_eq!(
        keys(&again),
        "because fix id made missing model mutations name over runs says stale status target \
         test vars"
    );
    let run = &again["runs"][0];
    assert_eq!(keys(run), "figure href made name on over trace");
    assert_eq!(
        (&run["href"], &run["on"], &run["name"]),
        (
            &json!("cox://contract/#trace/place-order%2Fsame-again"),
            &json!("code"),
            &json!("Test of the code")
        )
    );
    let figure = &run["figure"];
    assert_eq!(keys(figure), "client ended rows server");
    let rows = figure["rows"].as_array().unwrap();
    let row = |is: &str| rows.iter().find(|row| row["is"] == is).unwrap();
    assert_eq!(keys(row("intent")), "is n says");
    assert_eq!(keys(row("gap")), "is says");
    let parted = rows.iter().find(|row| row.get("expected").is_some());
    let parted = parted.unwrap();
    assert_eq!(
        keys(parted),
        "at counts expected is kind over says send step"
    );
    assert_eq!(keys(&parted["expected"]), "counts over says why");
    assert_eq!(keys(&parted["counts"][0]), "over text");
    assert_eq!(keys(&figure["ended"][0]), "over says who");
    assert_eq!(
        keys(&again["model"]),
        "actions facts instance invariant result says state states tone"
    );
    let when = &told["world"][3]["switches"][2];
    assert_eq!(keys(when), "excerpts key label options value watch");
    assert_eq!(
        (&when["label"], &when["value"], &when["watch"]),
        (&json!("when"), &json!("any"), &json!("not_said"))
    );
    assert_eq!(keys(&told["ran_with"][0]), "is name");
    let faults = &told["world"][2]["switches"][0];
    assert_eq!(keys(faults), "excerpts key label options says value why");
    assert_eq!(
        faults["options"],
        json!(["request_lost", "answer_lost_closed", "answer_lost_silent"])
    );
}
