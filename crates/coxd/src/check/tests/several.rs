//! A trace bound more than once, for several asking parties: what its
//! check writes and answers.

use super::*;

const TWO: &str = include_str!("../../trace/fixtures/two-clients.json");
const HISTORY: &str = include_str!("../../trace/fixtures/two-clients.jsonl");

/// The order contract and the two traces of two clients.
fn two() -> Project {
    Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("traces/two-clients.json", TWO),
        ("traces/two-clients-unkept.json", UNKEPT),
        ("target/histories/two-clients.jsonl", HISTORY),
    ])
}

fn args(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

fn several(project: &Project, trace: &str) -> CheckOfSeveral {
    let file = project.0.join(format!("traces/{trace}.check.json"));
    match crate::trace::check_before(&file) {
        Some(Written::Several(check)) => check,
        other => panic!("{trace} has no check of several bindings: {other:?}"),
    }
}

#[test]
fn a_trace_of_two_clients_is_checked_for_each_and_says_what_it_found_for_each() {
    let project = two();
    let ran = cli::Program::COX.ran(&project.0, &args("two-clients"));
    assert_eq!(
        (ran.status, ran.out.as_str(), ran.err.as_str()),
        (
            0,
            "\
two-clients through 2 bindings: conformant
  2 bindings were checked, each conformant.
client-a against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 1–3  place-new  conformant  absent/none on place → placed/placed
client-b against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 4–6  place-new  conformant  absent/none on place → placed/placed
wrote contracts/order.evidence.json: 1 record of cox check for two-clients (1 new)
wrote traces/two-clients.check.json
",
            ""
        )
    );

    // The file says the trace's verdict, then what was found through
    // each binding, with the contract each was judged by.
    let check = several(&project, "two-clients");
    assert_eq!(check.verdict.is, Judged::Conformant);
    assert_eq!(check.trace.len(), 1);
    let through: Vec<_> = check
        .bindings
        .iter()
        .map(|through| {
            (
                through.contract.clone(),
                through.fact.as_str(),
                through.party.as_str(),
                through.verdict.is,
                through.exercises[0].steps,
            )
        })
        .collect();
    let order = Against {
        name: "order".to_owned(),
        file: "contracts/order.json".to_owned(),
        sha256: crate::trace::sha256(CONTRACT.as_bytes()),
    };
    assert_eq!(
        through,
        [
            (
                order.clone(),
                "order-k1",
                "client-a",
                Judged::Conformant,
                [1, 3]
            ),
            (order, "order-k2", "client-b", Judged::Conformant, [4, 6]),
        ]
    );
    let text = project.text("traces/two-clients.check.json");
    assert!(
        text.starts_with("{\n  \"trace\": [\n") && text.contains("\n  \"bindings\": [\n"),
        "{text}"
    );

    // One record a rule, which says whose each request was. The same
    // check again, from the door, keeps when the first ran.
    project.check(&of("two-clients"), NOW).unwrap();
    let records = project.records();
    let [record] = records.as_slice() else {
        panic!("one record, of the one rule: {records:?}");
    };
    assert!(
        record.starts_with(
            r#"{ "for": "place-new", "verdict": "conformant", "trace": "two-clients", "at": ""#
        ),
        "{record}"
    );
    assert!(
        record.ends_with(
            r#""by": "cox check", "reason": "client-a: POST /orders at step 1 in absent/none; client-a learns at step 3: placed/placed, as the rule expects. client-b: POST /orders at step 4 in absent/none; client-b learns at step 6: placed/placed, as the rule expects." }"#
        ),
        "{record}"
    );
}

#[test]
fn the_same_check_of_two_clients_again_changes_no_file() {
    let project = two();
    for trace in ["two-clients", "two-clients-unkept"] {
        project.checked(&of(trace));
    }
    let asked = history("two-taken", &["target/histories/two-clients.jsonl"]);
    project.checked(&asked);
    let before = project.files();
    for asked in [of("two-clients"), of("two-clients-unkept"), asked] {
        let again = project.check(&asked, LATER).unwrap();
        assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
    }
    assert_eq!(project.files(), before);
}

#[test]
fn a_rule_kept_for_one_client_and_broken_for_the_other_is_broken_and_says_for_whom() {
    let project = two();
    let ran = cli::Program::COX.ran(&project.0, &args("two-clients-unkept"));
    assert_eq!(ran.status, 1, "{}{}", ran.out, ran.err);
    let checked = project.checked(&of("two-clients-unkept"));
    assert_eq!(
        (checked.verdict, checked.at, checked.contracts.as_slice()),
        (Judged::NonConformant, Some(6), &["order".to_owned()][..])
    );
    assert_eq!(
        checked.to_string(),
        "\
two-clients-unkept through 2 bindings: non_conformant at step 6
  client-b: POST /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where the rule expects placed/placed.
client-a against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 1–3  place-new  conformant  absent/none on place → placed/placed
client-b against the contract order: non_conformant at step 6
  POST /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where the rule expects placed/placed.
  steps 4–6  place-new  non_conformant  absent/none on place → absent/placed: the rule leads to placed/placed
contracts/order.evidence.json is as it was: 1 record of cox check for two-clients-unkept
traces/two-clients-unkept.check.json is as it was
"
    );
    let records = project.records();
    let [record] = records.as_slice() else {
        panic!("one record, of the one rule: {records:?}");
    };
    assert!(
        record.starts_with(
            r#"{ "for": "place-new", "verdict": "non_conformant", "trace": "two-clients-unkept", "#
        ),
        "{record}"
    );
    assert!(
        record.ends_with(
            r#""reason": "client-b: POST /orders at step 4 in absent/none; client-b learns at step 6: absent/placed, where the rule expects placed/placed. client-a: conformant." }"#
        ),
        "{record}"
    );
}

/// The page is told the trace's verdict, a line for each binding, and at
/// each step whose binding found what.
#[test]
fn the_page_is_told_each_binding_of_a_check_of_two_clients_and_whose_each_finding_is() {
    let project = two();
    project.checked(&of("two-clients-unkept"));
    let trace = project.drawn("two-clients-unkept");
    let told = trace.check.clone().unwrap();
    assert_eq!(
        (told.stands.clone(), told.contract.clone(), told.is, told.at),
        (
            crate::trace::Stands::Current,
            None,
            Some(Judged::NonConformant),
            Some(6)
        )
    );
    let lines: Vec<_> = told
        .bindings
        .iter()
        .map(|of| {
            (
                of.who.as_str(),
                of.party.as_str(),
                of.fact.as_str(),
                of.contract.as_str(),
                of.is,
                of.at,
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            (
                "client-a",
                "client-a",
                "order-k1",
                "order",
                Judged::Conformant,
                None
            ),
            (
                "client-b",
                "client-b",
                "order-k2",
                "order",
                Judged::NonConformant,
                Some(6)
            ),
        ]
    );
    // Each line's contract leads to the Contracts page at it.
    let hrefs: Vec<_> = (told.bindings.iter())
        .map(|of| of.href.as_deref())
        .collect();
    assert_eq!(
        hrefs,
        [Some("cox://contract/#order"), Some("cox://contract/#order")]
    );
    let noted: Vec<_> = told
        .steps
        .iter()
        .map(|noted| (noted.at, noted.is, noted.who.as_deref()))
        .collect();
    assert_eq!(
        noted,
        [
            (3, Judged::Conformant, Some("client-a")),
            (6, Judged::NonConformant, Some("client-b")),
        ]
    );
    assert!(trace.steps[3].marks.contains(&crate::trace::Mark::Kept));
    assert!(trace.steps[6].marks.contains(&crate::trace::Mark::Breach));
    // The list's chip is the trace's verdict.
    let glimpse = match crate::trace::listed(&project.0, None) {
        crate::trace::Traces::Listed(listing) => listing
            .traces
            .into_iter()
            .find(|listed| listed.name == "two-clients-unkept")
            .map(|listed| listed.glance),
        crate::trace::Traces::Same { .. } => None,
    };
    let Some(crate::trace::Glance::Reads { check, .. }) = glimpse else {
        panic!("the trace is listed: {glimpse:?}");
    };
    assert_eq!(check.unwrap().is, Some(Judged::NonConformant));
}

#[test]
fn a_history_of_two_clients_is_taken_in_and_checked_for_each() {
    let project = two();
    let asked = history("two-taken", &["target/histories/two-clients.jsonl"]);
    let checked = project.checked(&asked);
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");
    let taken = project.text("traces/two-taken.json");
    let said: serde_json::Value = serde_json::from_str(&taken).unwrap();
    assert_eq!(said["contract"].as_array().map(Vec::len), Some(2));
    let check = several(&project, "two-taken");
    let parties: Vec<_> = check
        .bindings
        .iter()
        .map(|through| (through.party.as_str(), through.exercises[0].steps))
        .collect();
    assert_eq!(parties, [("client-a", [1, 3]), ("client-b", [4, 6])]);
    assert_eq!(
        check.trace[0].sha256,
        crate::trace::sha256(taken.as_bytes())
    );
}

/// `TWO` with the second client's three steps taken away.
fn one_asks() -> String {
    let mut said: serde_json::Value = serde_json::from_str(TWO).unwrap();
    said["steps"].as_array_mut().unwrap().truncate(3);
    serde_json::to_string_pretty(&said).unwrap()
}

#[test]
fn a_bound_party_that_asks_nothing_leaves_the_whole_check_inconclusive() {
    let project = two();
    project.write("traces/one-asks.json", &one_asks());
    // Whatever is given of an invariant, which is no party's.
    for line in ["one-asks", "one-asks --holds one-order-per-key"] {
        let ran = cli::Program::COX.ran(&project.0, &args(line));
        assert_eq!(ran.status, 3, "{line}: {}{}", ran.out, ran.err);
        // The party is named once, and its reason said once under the
        // trace's verdict and once as its binding's line.
        assert!(
            ran.out.starts_with(
                "\
one-asks through 2 bindings: inconclusive
  client-b sends no request: nothing of the contract happened for it in the trace
client-a against the contract order: conformant
"
            ),
            "{line}: {}",
            ran.out
        );
        let idle = "client-b against the contract order: inconclusive\n  the run  client-b \
                    sends no request: nothing of the contract happened for it in the trace\n";
        let given = "client-b against the contract order: inconclusive\n  given    \
                     one-order-per-key  conformant  one-order-per-key holds, as given.\n  the run  client-b sends \
                     no request: nothing of the contract happened for it in the trace\n";
        assert!(
            ran.out.contains(idle) || ran.out.contains(given),
            "{line}: {}",
            ran.out
        );
    }
    // What client-a showed is recorded, and what was given, once.
    let records = project.records();
    let said: Vec<_> = records
        .iter()
        .map(|record| {
            let said: serde_json::Value = serde_json::from_str(record).unwrap();
            let text = |key: &str| said[key].as_str().unwrap().to_owned();
            (text("for"), text("verdict"), text("reason"))
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                "place-new".to_owned(),
                "conformant".to_owned(),
                "client-a: POST /orders at step 1 in absent/none; client-a learns at step 3: \
                 placed/placed, as the rule expects."
                    .to_owned()
            ),
            (
                "one-order-per-key".to_owned(),
                "conformant".to_owned(),
                "one-order-per-key holds, as given.".to_owned()
            ),
        ]
    );
}

/// `TWO` with `change` made to its bindings.
fn rebound(change: impl FnOnce(&mut Vec<serde_json::Value>)) -> String {
    let mut said: serde_json::Value = serde_json::from_str(TWO).unwrap();
    change(said["contract"].as_array_mut().unwrap());
    serde_json::to_string_pretty(&said).unwrap()
}

#[test]
fn a_list_one_binding_of_which_does_not_fit_is_refused_whole_with_where_it_is() {
    let project = two();
    let before = project.files();
    let refused = |text: String| {
        project.write("traces/two-clients.json", &text);
        let ran = cli::Program::COX.ran(&project.0, &args("two-clients"));
        project.write("traces/two-clients.json", TWO);
        assert_eq!((ran.status, ran.out.as_str()), (2, ""), "{}", ran.err);
        ran.err
    };
    // The trace's file is written back, so only when it changed moves.
    let unchanged = |project: &Project| {
        let names = |files: Vec<(String, Vec<u8>, std::time::SystemTime)>| {
            let files = files.into_iter();
            files
                .map(|(name, bytes, _)| (name, bytes))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(project.files()), names(before.clone()));
    };

    let err = refused(rebound(|bindings| {
        bindings[1]["view"]["none"] = "nothing".into();
        bindings[1]["events"]["refund"] = serde_json::json!({ "does": "refund *" });
    }));
    assert!(
        err.starts_with(
            "\
cox: traces/two-clients.json does not bind the trace to a contract:
- contract[1].view.none: `nothing` is no view of the contract; it has: none, unknown, placed, cancelled
- contract[1].events.refund: the contract has no event `refund`; it has: place, query, retry, cancel, lost-request, lost-answer
"
        ),
        "{err}"
    );
    unchanged(&project);

    let err = refused(rebound(|bindings| {
        bindings[1]["view"]["of"] = "client-c".into();
    }));
    assert!(
        err.starts_with(
            "\
cox: traces/two-clients.json does not read:
- contract[1].view.of: no actor `client-c`
"
        ),
        "{err}"
    );

    let err = refused(rebound(|bindings| {
        bindings[1] = bindings[0].clone();
    }));
    assert!(
        err.starts_with(
            "\
cox: traces/two-clients.json does not read:
- contract[1]: the contract, the fact and the party of contract[0] again: a binding is one party's view of one fact by one contract
"
        ),
        "{err}"
    );

    let err = refused(rebound(Vec::clear));
    assert!(
        err.starts_with(
            "\
cox: traces/two-clients.json does not read:
- contract: a list of bindings has one at least
"
        ),
        "{err}"
    );

    let err = refused(rebound(|bindings| {
        for binding in bindings {
            binding["verdict_for"] = serde_json::json!(["one-order-per-key"]);
        }
    }));
    assert!(
        err.contains(
            "- contract[1].verdict_for[0]: `one-order-per-key` is named by contract[0] too: an \
             invariant is the contract's, not a party's, and the trace's own verdict is of it once"
        ),
        "{err}"
    );
    unchanged(&project);
}

/// The two clients, the second bound to a contract `refund` that has the
/// order contract's ids.
fn two_contracts() -> Project {
    let project = two();
    project.write("contracts/refund.json", CONTRACT);
    project.write(
        "traces/two-clients.json",
        &rebound(|bindings| bindings[1]["name"] = "refund".into()),
    );
    project
}

#[test]
fn an_invariant_two_bound_contracts_have_is_given_to_the_one_it_names() {
    let project = two_contracts();
    let ran = cli::Program::COX.ran(&project.0, &args("two-clients --holds one-order-per-key"));
    assert_eq!(
        (ran.status, ran.out.as_str(), ran.err.as_str()),
        (
            2,
            "",
            "\
cox: what is asked does not fit the contract:
- `one-order-per-key` is an invariant of order and of refund: say which contract's it is, as `order:one-order-per-key`
"
        )
    );
    let ran = cli::Program::COX.ran(&project.0, &args("two-clients --holds no-such"));
    assert_eq!(
        (ran.status, ran.err.as_str()),
        (
            2,
            "\
cox: what is asked does not fit the contract:
- `no-such` is no invariant of a contract the trace is bound to: order has one-order-per-key, retry-answers-the-first; refund has one-order-per-key, retry-answers-the-first
"
        )
    );
    assert!(!project.0.join("traces/two-clients.check.json").exists());

    let ran = cli::Program::COX.ran(
        &project.0,
        &args(
            "two-clients --violates refund:one-order-per-key --holds order:retry-answers-the-first",
        ),
    );
    assert_eq!(ran.status, 1, "{}{}", ran.out, ran.err);
    assert!(
        ran.out.ends_with(
            "\
wrote contracts/order.evidence.json: 2 records of cox check for two-clients (2 new)
wrote contracts/refund.evidence.json: 2 records of cox check for two-clients (2 new)
wrote traces/two-clients.check.json
"
        ),
        "{}",
        ran.out
    );
    let targets = |file: &str| -> Vec<(String, String)> {
        let said: serde_json::Value = serde_json::from_str(&project.text(file)).unwrap();
        let records = said["records"].as_array().unwrap().iter();
        records
            .map(|record| {
                let text = |key: &str| record[key].as_str().unwrap().to_owned();
                (text("for"), text("verdict"))
            })
            .collect()
    };
    let said = |target: &str, verdict: &str| (target.to_owned(), verdict.to_owned());
    assert_eq!(
        targets("contracts/order.evidence.json"),
        [
            said("place-new", "conformant"),
            said("retry-answers-the-first", "conformant")
        ]
    );
    assert_eq!(
        targets("contracts/refund.evidence.json"),
        [
            said("place-new", "conformant"),
            said("one-order-per-key", "non_conformant")
        ]
    );
    let check = several(&project, "two-clients");
    let contracts: Vec<_> = check
        .bindings
        .iter()
        .map(|through| (through.contract.file.as_str(), through.verdict.is))
        .collect();
    assert_eq!(
        contracts,
        [
            ("contracts/order.json", Judged::Conformant),
            ("contracts/refund.json", Judged::NonConformant)
        ]
    );
}

#[test]
fn a_binding_taken_to_another_contract_leaves_no_record_with_the_one_it_left() {
    let project = two_contracts();
    project.checked(&of("two-clients"));
    assert!(
        project
            .text("contracts/refund.evidence.json")
            .contains("two-clients")
    );

    project.write("traces/two-clients.json", TWO);
    let checked = project.checked(&of("two-clients"));
    assert_eq!(
        checked.wrote,
        [
            wrote(
                "contracts/refund.evidence.json",
                true,
                Some(("two-clients", 0, 0))
            ),
            wrote(
                "contracts/order.evidence.json",
                true,
                Some(("two-clients", 1, 1))
            ),
            wrote("traces/two-clients.check.json", true, None),
        ]
    );
    assert_eq!(
        project.text("contracts/refund.evidence.json"),
        "{\n  \"records\": []\n}\n"
    );

    // Bound once again, its check's file is a trace's bound once, and
    // the same check again changes nothing.
    project.write(
        "traces/two-clients.json",
        &rebound(|bindings| bindings.truncate(1)),
    );
    let checked = project.checked(&of("two-clients"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");
    let once = project.check_file("two-clients");
    assert_eq!(once.contract.name, "order");
    let before = project.files();
    project.check(&of("two-clients"), LATER).unwrap();
    assert_eq!(project.files(), before);
}

#[test]
fn a_list_of_one_binding_is_checked_and_written_as_the_one_binding_is() {
    let listed = {
        let mut said: serde_json::Value = serde_json::from_str(TRACE).unwrap();
        said["contract"] = serde_json::json!([said["contract"].clone()]);
        serde_json::to_string_pretty(&said).unwrap()
    };
    let once = {
        let said: serde_json::Value = serde_json::from_str(TRACE).unwrap();
        serde_json::to_string_pretty(&said).unwrap()
    };
    let written = |trace: &str| {
        let project = Project::with(&[
            ("contracts/order.json", CONTRACT),
            ("traces/order.json", trace),
        ]);
        let checked = project.checked(&of("order"));
        let check = project.check_file("order");
        (
            checked.to_string(),
            project.text("contracts/order.evidence.json"),
            (check.contract, check.verdict, check.exercises, check.ways),
            (check.given, check.findings),
        )
    };
    assert_eq!(written(&listed), written(&once));
}

#[test]
fn a_lens_binds_its_traces_for_several_parties_too_and_says_where_one_does_not_read() {
    let lens = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut said: serde_json::Value = serde_json::from_str(LENS).unwrap();
        let mut second = said["contract"].clone();
        change(&mut second);
        said["contract"] = serde_json::json!([said["contract"].clone(), second]);
        serde_json::to_string_pretty(&said).unwrap()
    };
    let project = Project::order();
    project.write(
        "traces/order.lens.json",
        &lens(&|second| second["view"]["of"] = "api".into()),
    );
    assert_eq!(
        project.refused(&of("order-retry")),
        Refused::Unreadable {
            file: "traces/order-retry.itf.json".to_owned(),
            problems: vec![
                "order.lens.json: contract[1].view.of: the lens reads no belief of `api` about \
                 `order`: give the actor `believes.order`"
                    .to_owned()
            ],
        }
    );

    // A list of the one binding the lens had draws and checks as it did.
    let listed = {
        let mut said: serde_json::Value = serde_json::from_str(LENS).unwrap();
        said["contract"] = serde_json::json!([said["contract"].clone()]);
        serde_json::to_string_pretty(&said).unwrap()
    };
    project.write("traces/order.lens.json", &listed);
    let checked = project.checked(&of("order-retry"));
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");
    assert_eq!(project.check_file("order-retry").exercises.len(), 2);
}

/// `TWO` with both clients bound to the one fact `order-k1`, which the
/// second believes of as it did of its own.
fn one_fact(steps: impl FnOnce(&mut Vec<serde_json::Value>)) -> String {
    let text = TWO.replace("order-k2", "order-k1");
    let mut said: serde_json::Value = serde_json::from_str(&text).unwrap();
    said["facts"].as_array_mut().unwrap().truncate(1);
    steps(said["steps"].as_array_mut().unwrap());
    serde_json::to_string_pretty(&said).unwrap()
}

#[test]
fn two_parties_bound_to_one_fact_leave_what_the_other_changes_or_waits_on_inconclusive() {
    let project = two();
    // One after the other: the first client's order changes the truth
    // under the second, which has no request open.
    project.write("traces/in-turn.json", &one_fact(|_| {}));
    let ran = cli::Program::COX.ran(&project.0, &args("in-turn"));
    assert_eq!(ran.status, 3, "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains(
            "the truth of order-k1 changes from absent to placed at step 2 (COMMIT order o1) \
             while client-b has no request open, and client-a, bound to order-k1 too by \
             contract[0], waits on it: likely client-a's doing, which this binding cannot tell: \
             bind each party to a fact of its own"
        ),
        "{}",
        ran.out
    );

    // At once: each waits on the fact while the other's request is open.
    project.write(
        "traces/at-once.json",
        &one_fact(|steps| {
            let second = steps.remove(3);
            steps.insert(1, second);
        }),
    );
    let ran = cli::Program::COX.ran(&project.0, &args("at-once"));
    assert_eq!(ran.status, 3, "{}{}", ran.out, ran.err);
    let check = several(&project, "at-once");
    let first = &check.bindings[0];
    assert_eq!(
        (first.exercises[0].why, first.exercises[0].says.as_str()),
        (
            crate::trace::Ruled::OtherWaits,
            "POST /orders at step 1 in absent/none; client-b waits on order-k1 too, at step 2: \
             the outcome may be its doing. client-b is bound to order-k1 too, by contract[1]: \
             bind each party to a fact of its own."
        )
    );
}

/// A repository in `directories/<name>` of `project` with the order
/// contract and a file it watches, committed: the commit.
fn repository(project: &Project, name: &str) -> String {
    let at = format!("directories/{name}");
    project.write(&format!("{at}/contracts/order.json"), CONTRACT);
    project.write(&format!("{at}/src/orders/service.ts"), "export {};\n");
    let folder = project.0.join(at);
    run_git(&folder, &["init", "--quiet"]).unwrap();
    run_git(&folder, &["add", "--all"]).unwrap();
    run_git(&folder, &["commit", "--quiet", "-m", name]).unwrap();
    let head = run_git(&folder, &["rev-parse", "HEAD"]).unwrap();
    head.trim().to_owned()
}

#[test]
fn a_history_bound_to_contracts_of_two_repositories_says_no_commit_of_its_own() {
    let project = Project::with(&[("target/histories/two.jsonl", HISTORY)]);
    let shop = repository(&project, "shop");
    let pay = repository(&project, "pay");
    assert_ne!(shop, pay);
    let commit_of = |file: &str| -> Vec<String> {
        let said: serde_json::Value = serde_json::from_str(&project.text(file)).unwrap();
        let records = said["records"].as_array().unwrap().iter();
        records
            .map(|record| record["commit"].as_str().unwrap().to_owned())
            .collect()
    };

    // Both bindings by the repository's own contract: its commit is the
    // history's.
    let asked = history("shop/two", &["target/histories/two.jsonl"]);
    project.checked(&asked);
    let taken: serde_json::Value =
        serde_json::from_str(&project.text("directories/shop/traces/two.json")).unwrap();
    assert_eq!(taken["about"]["commit"].as_str(), Some(shop.as_str()));

    // The second client by the other repository's: no one commit is the
    // history's, and each contract's records say its own.
    let header = HISTORY.replacen(
        r#"{"name":"order","state":{"fact":"order-k2"}"#,
        r#"{"name":"pay/order","state":{"fact":"order-k2"}"#,
        1,
    );
    assert_ne!(header, HISTORY);
    project.write("target/histories/two.jsonl", &header);
    let checked = project.checked(&asked);
    assert_eq!(checked.verdict, Judged::Conformant, "{checked}");
    assert_eq!(checked.contracts, ["shop/order", "pay/order"]);
    let taken: serde_json::Value =
        serde_json::from_str(&project.text("directories/shop/traces/two.json")).unwrap();
    assert_eq!(taken["about"].get("commit"), None, "{taken}");
    assert_eq!(
        commit_of("directories/shop/contracts/order.evidence.json"),
        [shop]
    );
    assert_eq!(
        commit_of("directories/pay/contracts/order.evidence.json"),
        [pay]
    );

    // And the same check again changes no file.
    let before = project.files();
    project.check(&asked, LATER).unwrap();
    assert_eq!(project.files(), before);
}

/// How many records of `contract` the Contracts page counts, and how many
/// of them it tells stale, or of freshness unknown.
fn standing_of(project: &Project, contract: &str) -> (usize, usize, usize) {
    let told = crate::contract::told_in(&project.0, contract, None, None).told;
    let crate::contract::Told::Drawn { contract, .. } = told else {
        panic!("the contract is not drawn: {told:?}");
    };
    let records = contract.summary.records.unwrap();
    (
        records.conformant + records.non_conformant + records.inconclusive,
        records.stale,
        records.freshness_unknown,
    )
}

#[test]
fn what_a_check_of_two_contracts_writes_makes_no_record_of_either_stale() {
    let project = two_contracts();
    let whole = CONTRACT.replace(r#""paths": ["src/orders/"]"#, r#""paths": ["."]"#);
    project.write("contracts/order.json", &whole);
    project.write("contracts/refund.json", &whole);
    project.write(
        "target/histories/two-clients.jsonl",
        &HISTORY.replacen(
            r#"{"name":"order","state":{"fact":"order-k2"}"#,
            r#"{"name":"refund","state":{"fact":"order-k2"}"#,
            1,
        ),
    );
    project.write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project.0, &["init", "--quiet"]).unwrap();
    let made = commit(&project);
    let asked = [
        of("two-clients"),
        history(
            "two-clients-history",
            &["target/histories/two-clients.jsonl"],
        ),
    ];
    let check = |now: &str| {
        for asked in &asked {
            let checked = project.check(asked, now).unwrap();
            assert_eq!(checked.contracts, ["order", "refund"], "{checked}");
            assert_eq!(checked.verdict, Judged::Conformant, "{checked}");
        }
    };
    let both = |project: &Project| {
        (
            standing_of(project, "order"),
            standing_of(project, "refund"),
        )
    };

    // Each contract's evidence, the check's file and the trace taken in
    // are written; none of them makes a record of either contract dirty
    // or stale.
    check(NOW);
    let fresh = ((2, 0, 0), (2, 0, 0));
    assert_eq!(both(&project), fresh);
    for file in [
        "contracts/order.evidence.json",
        "contracts/refund.evidence.json",
    ] {
        assert!(!project.text(file).contains("dirty"), "{file}");
    }
    let taken: serde_json::Value =
        serde_json::from_str(&project.text("traces/two-clients-history.json")).unwrap();
    assert_eq!(taken["about"]["commit"], made.as_str());

    // The page links each binding's line to its own contract.
    let told = project.drawn("two-clients").check.unwrap();
    let hrefs: Vec<_> = (told.bindings.iter())
        .map(|of| (of.contract.as_str(), of.href.as_deref()))
        .collect();
    assert_eq!(
        hrefs,
        [
            ("order", Some("cox://contract/#order")),
            ("refund", Some("cox://contract/#refund"))
        ]
    );

    // Check, commit, check: no file changes, and the records still say
    // the commit they were made at.
    let written = project.files();
    for _ in 0..2 {
        assert_ne!(commit(&project), made);
        assert_eq!(both(&project), fresh);
        check(LATER);
        assert_eq!(project.files(), written);
        assert_eq!(both(&project), fresh);
    }
    for file in [
        "contracts/order.evidence.json",
        "contracts/refund.evidence.json",
    ] {
        let evidence: serde_json::Value = serde_json::from_str(&project.text(file)).unwrap();
        let records = evidence["records"].as_array().unwrap();
        assert!(
            records
                .iter()
                .all(|record| record["commit"] == made.as_str()),
            "{file}: {records:?}"
        );
    }

    // An edit of the code still makes the records of both stale.
    project.write("src/orders/service.ts", "export const place = 2;\n");
    assert_eq!(both(&project), ((2, 2, 0), (2, 2, 0)));
}

const KEYS: &str = include_str!("../../trace/fixtures/one-client-two-keys.json");

/// One client that places an order under each of two keys, bound once
/// for each key's fact, its steps named by key.
fn keys() -> Project {
    Project::with(&[
        ("contracts/order.json", CONTRACT),
        ("traces/one-client-two-keys.json", KEYS),
    ])
}

#[test]
fn one_party_bound_to_two_facts_is_judged_by_each_binding_for_its_own_requests_alone() {
    let project = keys();
    let ran = cli::Program::COX.ran(&project.0, &args("one-client-two-keys"));
    assert_eq!(
        (ran.status, ran.out.as_str(), ran.err.as_str()),
        (
            0,
            "\
one-client-two-keys through 2 bindings: conformant
  2 bindings were checked, each conformant.
client-a on order-k1 against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 1–3  place-new  conformant  absent/none on place → placed/placed
client-a on order-k2 against the contract order: conformant
  1 item of the contract was exercised, as it says.
  steps 4–6  place-new  conformant  absent/none on place → placed/placed
wrote contracts/order.evidence.json: 1 record of cox check for one-client-two-keys (1 new)
wrote traces/one-client-two-keys.check.json
",
            ""
        )
    );
    // Each binding judged its own request and found nothing of the
    // other's: the step the other binding names is no finding of it.
    let check = several(&project, "one-client-two-keys");
    let through: Vec<_> = (check.bindings.iter())
        .map(|through| {
            let steps: Vec<_> = through.exercises.iter().map(|e| e.steps).collect();
            (through.fact.as_str(), steps, through.findings.len())
        })
        .collect();
    assert_eq!(
        through,
        [("order-k1", vec![[1, 3]], 0), ("order-k2", vec![[4, 6]], 0)]
    );
    let before = project.files();
    let again = cli::Program::COX.ran(&project.0, &args("one-client-two-keys"));
    assert_eq!(again.status, 0, "{}", again.err);
    assert_eq!(project.files(), before);
}

#[test]
fn two_bindings_of_one_party_that_name_one_step_are_refused_with_where_and_how() {
    let project = keys();
    // The same client, its two requests named alike, as the bindings
    // name them: which key a request is about cannot be told.
    let alike = KEYS
        .replace("POST /orders k1", "POST /orders")
        .replace("POST /orders k2", "POST /orders");
    project.write("traces/one-client-two-keys.json", &alike);
    let before = project.files();
    let ran = cli::Program::COX.ran(&project.0, &args("one-client-two-keys"));
    assert_eq!((ran.status, ran.out.as_str()), (2, ""), "{}", ran.err);
    assert!(
        ran.err.starts_with(
            "cox: traces/one-client-two-keys.json does not bind the trace to a contract:
- contract[0] and contract[1]: both bind client-a and both name step 1 (POST /orders), at \
             which it sends, so whether its request is about order-k1 or order-k2 cannot be \
             told: name the steps of each fact apart in the trace, and give each binding \
             `events` that name its own fact's steps alone

"
        ),
        "{}",
        ran.err
    );
    assert_eq!(project.files(), before);
}

#[test]
fn a_step_of_a_party_bound_twice_that_no_binding_names_is_a_finding_of_each() {
    let project = keys();
    project.write(
        "traces/one-client-two-keys.json",
        &KEYS.replace(
            "\"does\": \"POST /orders k2\", \"at\"",
            "\"does\": \"GET /orders\", \"at\"",
        ),
    );
    let ran = cli::Program::COX.ran(&project.0, &args("one-client-two-keys"));
    assert_eq!(ran.status, 3, "{}{}", ran.out, ran.err);
    let check = several(&project, "one-client-two-keys");
    let findings: Vec<_> = (check.bindings.iter())
        .map(|through| {
            let says = through.findings.iter().map(|f| f.says.as_str());
            (
                through.fact.as_str(),
                through.verdict.is,
                says.collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        findings,
        [
            (
                "order-k1",
                Judged::Inconclusive,
                vec![
                    "client-a sends at step 4 (GET /orders), which the binding's `events` \
                     name as no event of the contract"
                ]
            ),
            (
                "order-k2",
                Judged::Inconclusive,
                vec![
                    "client-a sends at step 4 (GET /orders), which the binding's `events` \
                     name as no event of the contract"
                ]
            ),
        ]
    );
    assert!(
        !project
            .text("contracts/order.evidence.json")
            .contains("non_conformant")
    );
}

#[test]
fn a_verdict_given_of_a_trace_bound_more_than_once_names_its_invariant() {
    let project = two();
    let ran = cli::Program::COX.ran(
        &project.0,
        &args("two-clients --violates one-order-per-key"),
    );
    assert_eq!(ran.status, 1, "{}{}", ran.out, ran.err);
    assert!(
        ran.out.starts_with(
            "\
two-clients through 2 bindings: non_conformant
  client-a: one-order-per-key is violated, as given.
"
        ),
        "{}",
        ran.out
    );
    let check = several(&project, "two-clients");
    let reasons: Vec<_> = (check.bindings.iter())
        .map(|through| through.verdict.reason.as_str())
        .collect();
    assert_eq!(reasons, ["one-order-per-key is violated, as given."; 2]);
}

#[test]
fn a_check_out_of_date_names_the_contracts_that_changed_of_several() {
    let project = two_contracts();
    project.checked(&of("two-clients"));
    let stands = || project.drawn("two-clients").check.unwrap().stands;
    assert_eq!(stands(), crate::trace::Stands::Current);

    let refund = project.text("contracts/refund.json");
    project.write("contracts/refund.json", &format!("{refund}\n"));
    assert_eq!(
        stands(),
        crate::trace::Stands::Stale {
            trace: false,
            contract: true,
            contracts: vec!["refund".to_owned()],
        }
    );
    project.write("contracts/order.json", &format!("{CONTRACT}\n"));
    assert_eq!(
        stands(),
        crate::trace::Stands::Stale {
            trace: false,
            contract: true,
            contracts: vec!["order".to_owned(), "refund".to_owned()],
        }
    );
}
