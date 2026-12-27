//! What the Contracts page is told of a contract of a pattern, read as
//! the page reads it: the JSON, and the figures by their lines. The words
//! follow from the contract's switches and from what its runs show, and
//! are Japanese, though this contract is written in English.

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
        json!({ "tone": "bad", "says": "性質 3 件中 2 件で違反" })
    );
    assert_eq!(
        rows(&page),
        [
            "bad no-duplicate-order: no-duplicate-order.answer-lost-silent (契約を修正) \
             no-duplicate-order.resend-late (契約を修正)",
            "bad no-dropped-order: no-dropped-order.other-terminal (契約を修正)",
            "look gap: no-duplicate-order.answer-lost-closed (ミューテーション未実行)",
        ]
    );

    let silent = case(&page, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent["status"], "broken");
    assert_eq!(silent["made"], "Order 2 件（期待 1 件）");
    assert_eq!(silent["over"], true);
    assert_eq!(
        because(&silent),
        [
            "bad: この組み合わせで違反 [server.dedup.when, server.dedup.match_by, \
             client.identifies_intent]: orders-api が応答を返し直すのは、切断を検知したときだけ。\
             この応答は配達済みの扱いなので、もう一度実行する。再送なので、二重の実行になる。",
            "契約の設定: リクエストに intent ごとのキーを追加し、キーで照合（`match_by: key`）。\
             配達済みでも、保持した応答を返却（`when: any`）。`when: any` だけを変えると、\
             `no-dropped-order`（意図したもう 1 回）が新たに違反になる。すべての性質を成立させるに\
             は、次も必要: 応答を探す期間を過ぎたら再送しない（`retry_on_error` の `within: 30s`）。",
        ]
    );
    assert_eq!(
        figure(&project, "no-duplicate-order.answer-lost-silent"),
        [
            "1 0 ms: リクエストを送信",
            "2 3 ms: `POST /orders` を実行 = Order 1 件, Receipt email 1 件",
            "3 5 ms: 応答喪失 (orders-api: 切断を検知できず → 応答を配達済みと記録 \
             [server.dedup.when])",
            "... 10 秒経過",
            "4-5 10 秒: タイムアウト。 [client.timeout]同じ本文で手動再送 [person.retry_on_error]",
            "6 10.003 秒: !`POST /orders` をもう一度実行 (why: 手順 2 の応答は配達済み → \
             返す応答なし [server.dedup.when]) = !Order 2 件, !Receipt email 2 件",
            "7 10.006 秒: 応答を受け取る",
            "Shop の認識: 応答あり → 1 回だけ実行されたと認識",
            "orders-api に残った件数: !Order 2 件・Receipt email 2 件 （1 件多い）",
        ]
    );

    // The answer kept for a resend goes to the order of another terminal.
    let other = case(&page, "no-dropped-order.other-terminal");
    assert_eq!(other["made"], "Order 1 件（期待 2 件）");
    assert_eq!(
        other["fix"]["says"][0]["text"].as_str().unwrap(),
        "リクエストに intent ごとのキーを追加し、キーで照合（`match_by: key`）。すべての性質を成立\
         させるには、次も必要: 配達済みでも、保持した応答を返却（`when: any`）。応答を探す期間を\
         過ぎたら再送しない（`retry_on_error` の `within: 30s`）。"
    );
    let told = figure(&project, "no-dropped-order.other-terminal");
    assert_eq!(told[0], "intent 1: 1 台目の端末");
    assert_eq!(
        told[4],
        "intent 2: 2 台目の端末から同じ内容 [person.same_body_elsewhere]"
    );
    assert!(
        told[6].contains("!実行せず、intent #1 の応答を返す")
            && told[6].ends_with("= !Order 1 件（期待 2 件）, !Receipt email 1 件（期待 2 件）"),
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
        (&json!("verified"), &json!("Order 1 件"), &json!(false))
    );
    assert_eq!(
        because(&silent)[0],
        "ok: この設定で成立 [server.dedup.match_by, server.dedup.when]: orders-api は、30 秒以内に\
         同じ本文のリクエストが届くと、配達済みかどうかに関係なく保持した応答を返し、実行しない。"
    );
    let again = case(&page, "no-dropped-order.same-again");
    assert_eq!(again["name"], "意図したもう 1 回");
    assert_eq!(again["vars"], json!(["person.new_intent_same_body"]));
    let [why, fix] = because(&again);
    assert!(
        why.ends_with(
            "別の intent のリクエストにも同じ応答を返すので、完了と伝えたのに何も実行されない。"
        ),
        "{why}"
    );
    assert!(
        fix.starts_with("契約の設定: リクエストに intent ごとのキーを追加し、キーで照合"),
        "{fix}"
    );
    let ended = again["runs"][0]["figure"]["ended"].as_array().unwrap();
    assert_eq!(ended[1]["note"], "（1 件不足）");
}

#[test]
fn a_design_that_holds_is_told_by_what_keeps_it_and_by_the_holes_alone() {
    let project = built(&keyed(), &keyed(), &[]);
    let told = page(&project);
    assert_eq!(told["headline"]["tone"], "look");
    assert_eq!(
        rows(&told),
        ["look gap: no-duplicate-order.answer-lost-closed (ミューテーション未実行)"]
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
    assert_eq!(told, ["シナリオ 5 件", "シナリオ 3 件", "シナリオ 1 件"]);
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
            "bad no-duplicate-order: no-duplicate-order.answer-lost-silent (コードを修正) \
             no-duplicate-order.resend-late (契約を修正)",
            "bad no-dropped-order: no-dropped-order.other-terminal (契約を修正)",
            "look mismatch: no-dropped-order.same-again (どちらに合わせるか決める)",
        ]
    );
    assert_eq!(
        because(&case(&page, "no-duplicate-order.answer-lost-silent")),
        [
            "parts: 実コードの動作がこの設定と違う [server.dedup.match_by, server.dedup.when]: \
             契約: orders-api は、30 秒以内に同じ本文のリクエストが届くと、配達済みかどうかに関係なく\
             保持した応答を返し、実行しない。実コード: 保持した応答を返さず、実行した。",
            "実コード: orders-api は `when: undelivered_only` の動作をしている。契約の `when: any` に\
             合わせる。",
        ]
    );
    let again = case(&page, "no-dropped-order.same-again");
    assert_eq!(again["status"], "mismatch");
    assert_eq!(again["over"], false);
    assert_eq!(
        because(&again)[1],
        "契約または実コード: 契約と実コードのどちらに合わせるか決める。契約は `when: any`、orders-api \
         の動作は `when: undelivered_only`。契約を `when: undelivered_only` に変えると、\
         `no-duplicate-order`（サイレント切断）が違反になる。"
    );
    let told = figure(&project, "no-dropped-order.same-again");
    let parted = told.iter().find(|line| line.contains("by the contract"));
    assert_eq!(
        parted.unwrap(),
        "5 15.003 秒: `POST /orders` を実行 = Order 2 件, Receipt email 2 件; by the contract: \
         !実行せず、intent #1 の応答を返す (why: 手順 2 の応答（同じ本文）を、配達済みでも返す設定 \
         [server.dedup.match_by, server.dedup.when]) = !Order 1 件（期待 2 件）, !Receipt email 1 \
         件（期待 2 件）"
    );
}

#[test]
fn what_was_not_run_is_told_as_a_hole_and_what_the_rules_break_is_broken() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let told = page(&project);
    assert!(told.get("checked").is_none());
    let silent = case(&told, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent["made"], "契約どおりなら Order 2 件（期待 1 件）");
    assert_eq!(silent["runs"], json!([]));
    assert_eq!(silent["test"], json!({ "state": "not_run" }));
    assert_eq!(silent["model"], json!({ "state": "not_run" }));
    let lost = case(&told, "no-duplicate-order.request-lost");
    assert_eq!(
        (&lost["status"], &lost["made"], &lost["missing"]),
        (&json!("not_verified"), &json!("未実行"), &json!([]))
    );
    assert!(lost.get("why_not").is_none(), "{lost}");
    assert_eq!(
        because(&case(&told, "no-duplicate-order.answer-lost-closed"))[0],
        "ok: 契約どおりなら、この設定で成立 [server.dedup.match_by, server.dedup.when]: orders-api \
         は、切断を検知した応答を未配達として保持する。同じ本文のリクエストにはその応答を返し、\
         実行しない。"
    );
    let rows = rows(&told);
    assert!(
        rows.contains(&"none model: 全 9 シナリオ".to_owned()),
        "{rows:#?}"
    );

    // One of two ways to run it is.
    let project = built(&keyed(), &keyed(), &["request-lost-twice"]);
    let told = page(&project);
    let lost = case(&told, "no-duplicate-order.request-lost");
    assert_eq!(
        (&lost["status"], &lost["missing"]),
        (&json!("partial"), &json!(["2 回喪失"]))
    );
    let partial = "look partial: no-duplicate-order.request-lost (2 回喪失が未実行)";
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
        json!({ "state": "not_run", "says": "契約の変更後は未実行" })
    );
    let rows = rows(&told);
    let all = "none model: 全 9 シナリオ: 契約の変更前に実行";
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
            &json!("違反あり"),
            &json!("bad"),
            &json!("ランダムに最大 10,000 回試行")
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
            "inputs": [{ "id": "disconnect", "name": "切断", "by": "`AbortController`" }],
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
            "応答の前に切断",
            "Order 1 件・Receipt email 1 件",
            "ok",
            "disconnect",
            "service",
            "1 回目の送信は、処理の完了後、応答を書き込む前に切断する。",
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
    assert_eq!(lines[0], json!({ "text": "… 前に 94 行" }));
    assert_eq!(
        lines[6],
        json!({ "n": 100, "text": "timeout: 10_000", "mark": true })
    );
    assert_eq!(lines[61], json!({ "text": "… 残り 46 行" }));

    // Lines that no longer say it are shown all the same.
    project.write("src/orders/rules.ts", "keeps: 60 s\nreplays: undelivered\n");
    let window = excerpt("server.dedup.window");
    assert_eq!(
        window["problem"],
        "src/orders/rules.ts:1-2 に `30 s` がない。契約が指す行が変更されている"
    );
    assert_eq!(window["lines"][0], json!({ "n": 1, "text": "keeps: 60 s" }));
    let rows = rows(&page(&project));
    let moved = "stale stale: 契約が指す行のコードが変更されている。 [server.dedup.window]";
    assert!(rows.contains(&moved.to_owned()), "{rows:#?}");

    std::fs::remove_file(project.0.join("src/orders/rules.ts")).unwrap();
    let window = excerpt("server.dedup.window");
    assert_eq!(window["problem"], "src/orders/rules.ts がない");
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
        told.contains("src/orders/rules.ts はプロジェクトの外を指すため読み込まない"),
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
    let gap = "look gap: no-duplicate-order.answer-lost-closed (ミューテーション未検知)";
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
        says.starts_with("20") && says.ends_with(" に確認（最新）"),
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
        json!({ "says": "確認後に 1 ファイルが変更された", "stale": true })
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
        "bad no-dropped-order: no-dropped-order.outside (コードを修正)"
    );
    let outside = case(&told, "no-dropped-order.outside");
    assert_eq!(
        said(&outside["says"]),
        "応答が消え、orders-api が切断を検知する。"
    );
    assert_eq!(outside["runs"][0]["trace"], "place-order/rolled-back");
}

/// A name in Latin letters stands apart from the words around it, and one
/// in Japanese does not.
#[test]
fn the_names_of_a_contract_written_in_japanese_are_put_in_as_given() {
    let contract = turned(
        PLACE_ORDER,
        &[
            ("/world/client/name", json!("注文画面")),
            ("/world/server/name", json!("注文サーバー")),
            ("/grounding/counts/0/name", json!("確定注文")),
            ("/grounding/counts/1/name", json!("印刷キュー")),
        ],
    );
    let project = built(&contract, &contract, &[]);
    let page = page(&project);
    let silent = case(&page, "no-duplicate-order.answer-lost-silent");
    assert_eq!(silent["made"], "確定注文 2 件（期待 1 件）");
    assert_eq!(
        said(&silent["says"]),
        "応答が消えるが、注文サーバーからは接続が続いているように見える。"
    );
    assert!(
        because(&silent)[0].contains("注文サーバーが応答を返し直すのは、切断を検知したときだけ。")
    );
    assert_eq!(
        page["properties"][2]["test"]["note"],
        "確定注文と印刷キューの件数を比較"
    );
    let told = figure(&project, "no-duplicate-order.answer-lost-silent");
    assert_eq!(
        told[told.len() - 2..],
        [
            "注文画面の認識: 応答あり → 1 回だけ実行されたと認識",
            "注文サーバーに残った件数: !確定注文 2 件・印刷キュー 2 件 （1 件多い）",
        ]
    );
}

/// What Cox says of records is Japanese, and what their tool says stays as
/// the tool wrote it.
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
        "bad broken: no-dropped-order に違反した記録がある。the tool saw one dropped.",
        "look inconclusive: 確認項目 12 件中 1 件が判定不能。the tool could not tell.",
        "look not_told: この契約にない項目の記録が 1 件ある（集計の対象外）。契約にない項目: \
         nothing-of-it。",
    ] {
        assert!(told.contains(&row.to_owned()), "{row}: {told:#?}");
    }
    let unknown = told.iter().find(|row| row.contains("いまのコードのものか"));
    assert!(
        unknown.unwrap().contains(&format!(
            "プロジェクトのフォルダーにコミット `{commit}` がない。"
        )),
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
            &json!("実コードのテスト")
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
