//! What a check keeps of what is not Cox's, and of what it was told
//! before: nobody's file goes, and no evidence says more than was found.

use std::process::Command;

use super::*;

const HISTORY: &str = "target/histories/lost-answer.jsonl";
const RUN: &str = "contracts/order/runs/lost-answer.json";

impl Project {
    fn has(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }

    /// Runs the `commands` a person is told to, in the project's folder,
    /// but for the check they end in.
    fn runs_commands(&self, commands: &[String]) {
        let commands: Vec<&str> = (commands.iter().map(String::as_str))
            .filter(|command| !command.contains("cox --check"))
            .collect();
        let ran = Command::new("sh")
            .args(["-ec", &commands.join("\n")])
            .current_dir(&*self.0)
            .status();
        assert!(ran.unwrap().success(), "{commands:#?}");
    }

    fn moves(&self) -> Vec<String> {
        let home = crate::shelf::Home {
            within: self.0.to_path_buf(),
            stem: "order".to_owned(),
        };
        crate::contract::moves(&named::Project::of(&self.0), &home)
    }
}

/// `trace` as a person makes it theirs.
fn titled(trace: &str, title: &str) -> String {
    let mut trace: serde_json::Value = serde_json::from_str(trace).unwrap();
    trace["title"] = title.into();
    trace.to_string()
}

#[test]
fn a_copy_of_a_run_that_was_taken_in_is_kept() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let copy = titled(&project.text(RUN), "The incident of May");
    project.write("contracts/order/runs/incident.json", &copy);
    // Also once it was checked, alone and with the others.
    for history in [&[HISTORY][..], &[], &[HISTORY], &[HISTORY]] {
        let all = project.contract("order", history).unwrap();
        assert_eq!(all.gone, [] as [&str; 0]);
        assert_eq!(project.text("contracts/order/runs/incident.json"), copy);
    }
    project.checked(&of("order/incident"));
    project.contract("order", &[HISTORY]).unwrap();
    assert!(project.has("contracts/order/runs/incident.json"));
}

#[test]
fn a_run_that_was_taken_in_and_changed_since_is_neither_written_over_nor_deleted() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let changed = titled(&project.text(RUN), "Mine now");
    project.write(RUN, &changed);
    for _ in 0..2 {
        let refused = project.contract("order", &[HISTORY]).unwrap_err();
        assert!(
            refused.to_string().contains("somebody changed it since"),
            "{refused}"
        );
        assert_eq!(project.text(RUN), changed);
        let other = ["target/histories/late-retry.jsonl"];
        assert_eq!(
            project.contract("order", &other).unwrap().gone,
            [] as [&str; 0]
        );
        assert_eq!(project.text(RUN), changed);
    }
}

#[test]
fn a_trace_saved_where_a_history_is_being_taken_in_is_not_written_over() {
    let project = Project::order();
    let of_folder = named::Project::of(&project.0);
    let asked = history("order/lost-answer", &[HISTORY]);
    let found = found(&of_folder, &project.0, &asked, Asked::Alone, NOW).unwrap();
    project.write(RUN, TRACE);
    assert_eq!(
        found.unchanged(&of_folder),
        Err(Refused::Changed {
            file: RUN.to_owned()
        })
    );
}

/// A contract's check reads nothing before it has the lock.
#[test]
fn a_trace_saved_while_a_contracts_check_waits_is_seen_by_it() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let mine = titled(&project.text(RUN), "Mine now");
    let held = write::lock(&project.0.join("contracts/order")).unwrap();
    std::thread::scope(|scope| {
        let check =
            scope.spawn(|| project.contract("order", &["target/histories/late-retry.jsonl"]));
        // allow-sleep: that the check waits for the lock is no event.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!project.has("contracts/order/runs/late-retry.json"));
        project.write(RUN, &mine);
        drop(held);
        assert_eq!(check.join().unwrap().unwrap().gone, [] as [&str; 0]);
    });
    assert_eq!(project.text(RUN), mine);
}

/// On a disk that takes both names for one file, as a Mac's.
#[test]
fn a_history_named_in_another_case_leaves_one_run_of_it() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    project.write("target/other/Lost-Answer.jsonl", LOST);
    let other = ["target/other/Lost-Answer.jsonl"];
    for _ in 0..2 {
        project.contract("order", &other).unwrap();
        let names = std::fs::read_dir(project.0.join("contracts/order/runs")).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names
            .filter(|name| name.to_lowercase().starts_with("lost-answer."))
            .collect();
        names.sort();
        assert_eq!(names, ["Lost-Answer.check.json", "Lost-Answer.json"]);
    }
    let both = project.contract("order", &[HISTORY, other[0]]).unwrap_err();
    assert!(both.to_string().contains("are both the run"), "{both}");
}

#[test]
fn a_file_of_another_tool_with_a_checks_name_is_kept() {
    let project = Project::order();
    let file = "contracts/order/runs/lint.check.json";
    project.write(file, r#"{ "tool": "lint", "passed": true }"#);
    let all = project.contract("order", &[HISTORY]).unwrap();
    assert_eq!(all.gone, [] as [&str; 0]);
    assert!(project.has(file));
}

#[test]
fn a_history_of_another_contract_is_no_run_of_this_one() {
    let project = Project::order();
    project.write("contracts/payment/contract.json", CONTRACT);
    let of_payment = LOST.replace(r#""name":"order""#, r#""name":"payment""#);
    let of_payment = of_payment.replace(r#""name": "order""#, r#""name": "payment""#);
    assert_ne!(of_payment, LOST);
    project.write("target/histories/pay.jsonl", &of_payment);
    let before = project.files();
    let refused = project.contract("order", &["target/histories/pay.jsonl"]);
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("names the contract payment"), "{refused}");
    assert_eq!(project.files(), before);
}

#[test]
fn what_was_given_of_an_invariant_holds_while_the_contract_says_the_same_of_it() {
    let project = Project::order();
    let id = "one-order-per-key";
    project.checked(&given("order/order-held", id, true));
    let given_now = || project.check_file("order/order-held").given.len();
    // Checked again alone, as the summary tells to, it is kept too; and
    // what is given again is in its place.
    project.checked(&of("order/order-held"));
    assert_eq!(given_now(), 1);
    project.checked(&given("order/order-held", id, false));
    let file = project.check_file("order/order-held");
    assert_eq!(file.given[0].is, Judged::NonConformant);
    project.contract("order", &[]).unwrap();
    assert_eq!(given_now(), 1);

    // Another part of the contract is no matter.
    let edited = CONTRACT.replace("Place an order", "Order");
    project.write("contracts/order/contract.json", &edited);
    project.contract("order", &[]).unwrap();
    assert_eq!(given_now(), 1);

    let mut contract: serde_json::Value = serde_json::from_str(CONTRACT).unwrap();
    let invariants = contract["invariants"].as_array_mut().unwrap();
    let invariant = invariants.iter_mut().find(|one| one["id"] == id).unwrap();
    invariant["says"] = "No key ever has two orders.".into();
    project.write("contracts/order/contract.json", &contract.to_string());
    project.contract("order", &[]).unwrap();
    assert_eq!(given_now(), 0, "it was given of other words");
}

#[test]
fn the_commands_that_move_a_run_bring_what_was_given_of_it() {
    let project = Project::order();
    project.checked(&given("order/order-held", "one-order-per-key", true));
    // As an earlier Cox had it: no evidence beside the run.
    let mut check: serde_json::Value =
        serde_json::from_str(&project.text("contracts/order/runs/order-held.check.json")).unwrap();
    check.as_object_mut().unwrap().remove("evidence");
    check["given"][0].as_object_mut().unwrap().remove("of");
    project.write("traces/order-held.check.json", &check.to_string());
    project.write("traces/order-held.itf.json", HELD);
    project.write("traces/order.lens.json", LENS);
    std::fs::remove_dir_all(project.0.join("contracts/order/runs")).unwrap();

    project.runs_commands(&project.moves());
    assert!(!project.has("traces/order-held.check.json"));
    project.contract("order", &[]).unwrap();
    let check = project.check_file("order/order-held");
    assert_eq!((check.given.len(), check.evidence.len()), (1, 1));
}

#[test]
fn a_move_writes_over_nothing_and_says_what_it_leaves() {
    let project = Project::order();
    project.write("traces/order-.json", TRACE);
    project.write("traces/order-late.json", TRACE);
    project.write("contracts/order/runs/late.json", TRACE);
    project.write("contracts/order/runs/order-late.json", TRACE);
    project.write("traces/order-shop.json", TRACE);
    project.write(
        "contracts/order/evidence.json",
        r#"{ "records": [{ "for": "place-new", "verdict": "conformant", "by": "shop", "trace": "order-shop" }] }"#,
    );
    let moves = project.moves();
    for said in [
        "mv -n traces/order-.json contracts/order/runs/order-.json",
        "mv -n traces/order-shop.json contracts/order/runs/order-shop.json",
        "# traces/order-late.json is not moved: contracts/order/runs/order-late.json would be in \
         its way. Rename or delete one of the two",
    ] {
        assert!(moves.iter().any(|command| command == said), "{moves:#?}");
    }
    project.runs_commands(&moves);
    let left = std::fs::read_dir(project.0.join("traces")).unwrap();
    assert_eq!(left.count(), 1);
}

#[test]
fn a_contract_with_no_run_is_told_no_check_to_run() {
    let project = Project::with(&[("contracts/order.json", CONTRACT)]);
    assert_eq!(
        project.moves(),
        [
            "mkdir -p contracts/order",
            "mv -n contracts/order.json contracts/order/contract.json"
        ]
    );
}

#[test]
fn evidence_left_where_it_was_before_is_told() {
    let project = Project::order();
    project.write("contracts/order.evidence.json", EVIDENCE);
    let refused = project.contract("order", &[]).unwrap_err().to_string();
    let command = "mv -n contracts/order.evidence.json contracts/order/evidence.json";
    assert!(refused.contains(command), "{refused}");
    project.runs_commands(&[command.to_owned()]);
    project.contract("order", &[]).unwrap();
}

#[test]
fn a_trace_of_a_contract_that_is_gone_is_no_run_of_the_other_alone() {
    let project = several::two_contracts();
    std::fs::remove_dir_all(project.0.join("contracts/refund")).unwrap();
    let refused = project.refused(&of("two-clients")).to_string();
    assert!(refused.contains("refund"), "{refused}");
    assert!(!refused.contains("mv -n"), "{refused}");
    assert_eq!(project.moves().len(), 1, "{:?}", project.moves());
}

#[test]
fn a_single_trace_of_a_contracts_name_is_told_to_have_another() {
    let project = several::two_contracts();
    let trace = project.text("traces/two-clients.json");
    project.write("traces/order.json", &trace);
    let crate::trace::Told::Invalid { problems, .. } =
        crate::trace::told(&project.0, "order", None)
    else {
        panic!("the name is the contract's");
    };
    assert!(
        problems[0].contains("give traces/order.json another name"),
        "{problems:?}"
    );
}

#[test]
fn evidence_with_more_in_it_than_records_refuses_no_check_that_writes_none() {
    let project = Project::order();
    project.write(
        "contracts/order/evidence.json",
        r#"{ "$schema": "evidence", "records": [] }"#,
    );
    project.contract("order", &[]).unwrap();
}

/// What the page says of the contract's records.
fn says(project: &Project) -> (usize, usize) {
    let (_, stale, unknown) = standing(project);
    (stale, unknown)
}

#[test]
fn a_run_that_goes_makes_no_other_record_dirty_or_stale() {
    let project = Project::order();
    project.write(
        "contracts/order/contract.json",
        &CONTRACT.replace(r#""paths": ["src/orders/"]"#, r#""paths": ["."]"#),
    );
    project.write("src/orders/service.ts", "export const place = 1;\n");
    run_git(&project.0, &["init", "--quiet"]).unwrap();
    commit(&project);
    let both = [HISTORY, "target/histories/late-retry.jsonl"];
    project.contract("order", &both).unwrap();
    commit(&project);
    project.contract("order", &both[..1]).unwrap();
    assert!(!project.has("contracts/order/runs/late-retry.json"));
    let files = project.files();
    project.contract("order", &both[..1]).unwrap();
    assert_eq!(project.files(), files);
    assert_eq!(says(&project), (0, 0));
    commit(&project);
    assert_eq!(says(&project), (0, 0));
}

#[test]
fn a_run_checked_again_with_the_others_is_no_run_of_newer_code() {
    let (project, made) = checkout();
    project.contract("order", &[]).unwrap();
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let moved = commit(&project);
    let commit_of = || project.found("order/order-retry").remove(0).commit;
    project.contract("order", &[]).unwrap();
    assert_eq!(commit_of(), Some(made));
    assert_ne!(says(&project).0, 0);
    // Who checks it alone says that it is.
    project.checked(&of("order/order-retry"));
    assert_eq!(commit_of(), Some(moved));
}

/// A contract of the project's folder has no text in the repository it
/// is measured in to tell by that it changed.
#[test]
fn evidence_of_an_earlier_contract_is_not_fresh_where_git_has_none_of_it() {
    let contract = CONTRACT.replacen('{', r#"{ "repository": "shop","#, 1);
    let contract = contract.replace("src/orders/", "directories/shop/src/orders/");
    let project = Project::order();
    project.write("contracts/order/contract.json", &contract);
    project.write("directories/shop/src/orders/service.ts", "export {};\n");
    let shop = project.0.join("directories/shop");
    for args in [
        &["init", "--quiet"][..],
        &["add", "--all"],
        &["commit", "--quiet", "-m", "c"],
    ] {
        run_git(&shop, args).unwrap();
    }
    project.contract("order", &[]).unwrap();
    assert_eq!(says(&project), (0, 0));
    let edited = contract.replace("Place an order", "Order");
    project.write("contracts/order/contract.json", &edited);
    assert_ne!(says(&project).0, 0);
    project.contract("order", &[]).unwrap();
    assert_eq!(says(&project), (0, 0));
}

const LATE_RETRY: &str = "target/histories/late-retry.jsonl";
const CHECK: &str = "contracts/order/runs/lost-answer.check.json";

impl Project {
    fn remove(&self, file: &str) {
        std::fs::remove_file(self.0.join(file)).unwrap();
    }

    /// Each invariant the check of `trace` was given, in order.
    fn given(&self, trace: &str) -> Vec<String> {
        let check = crate::trace::check_before(&self.0.join(Self::check_of(trace))).unwrap();
        let given = check.given().into_iter();
        let mut given: Vec<String> = given
            .map(|(of, given, _)| format!("{}:{}", of.name, given.invariant))
            .collect();
        given.sort();
        given
    }
}

#[test]
fn a_check_with_no_history_deletes_no_run() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let runs = project.0.join("contracts/order/runs");
    std::fs::hard_link(project.0.join(RUN), runs.join("hard.json")).unwrap();
    assert_eq!(
        project.contract("order", &[]).unwrap().gone,
        [] as [&str; 0]
    );
    assert!(project.has(RUN) && project.has(CHECK));
    // But for what is left of the check of a run that somebody deleted.
    project.remove(RUN);
    assert_eq!(project.contract("order", &[]).unwrap().gone, [CHECK]);
}

#[test]
fn a_run_with_no_check_is_written_over_only_by_the_same() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let made = project.text(RUN);
    project.remove(CHECK);
    // Whose it is cannot be told, so it stays as another history comes in.
    project.contract("order", &[LATE_RETRY]).unwrap();
    assert_eq!(project.text(RUN), made);
    // The same history makes it Cox's again.
    project.contract("order", &[HISTORY, LATE_RETRY]).unwrap();
    assert_eq!(
        project.contract("order", &[LATE_RETRY]).unwrap().gone,
        [CHECK, RUN]
    );

    project.contract("order", &[HISTORY]).unwrap();
    let mine = titled(&project.text(RUN), "Mine now");
    project.write(RUN, &mine);
    project.remove(CHECK);
    let refused = project.contract("order", &[HISTORY]).unwrap_err();
    assert!(refused.to_string().contains("lost its check"), "{refused}");
    assert_eq!(project.text(RUN), mine);
}

#[test]
fn evidence_judged_by_the_contract_as_it_is_now_is_not_of_an_earlier_one() {
    let (project, _) = checkout();
    project.contract("order", &[]).unwrap();
    commit(&project);
    let contract = project.text("contracts/order/contract.json");
    let reworded = contract.replace("the stored answer, order o1", "the answer kept, order o1");
    assert_ne!(contract, reworded);
    project.write("contracts/order/contract.json", &reworded);
    commit(&project);
    assert_ne!(says(&project).0, 0);
    project.contract("order", &[]).unwrap();
    commit(&project);
    assert_eq!(says(&project), (0, 0));
}

#[test]
fn a_run_first_checked_on_uncommitted_code_is_not_of_what_is_committed_later() {
    let (project, _) = checkout();
    project.write("src/orders/service.ts", "export const place = 2;\n");
    project.contract("order", &[]).unwrap();
    project.write("src/orders/service.ts", "export const place = 3;\n");
    commit(&project);
    project.contract("order", &[]).unwrap();
    let (stale, unknown) = says(&project);
    assert!(
        stale == 0 && unknown > 0,
        "{stale} stale, {unknown} unknown"
    );
    project.checked(&of("order/order-retry"));
    project.checked(&of("order/order-held"));
    assert_eq!(says(&project), (0, 0));
}

#[test]
fn another_lens_makes_no_run_newer_and_keeps_what_was_given_of_it() {
    let (project, made) = checkout();
    project.checked(&given("order/order-held", "one-order-per-key", true));
    project.write("src/orders/service.ts", "export const place = 2;\n");
    let lens = "contracts/order/runs/order.lens.json";
    project.write(lens, &titled(&project.text(lens), "Seen otherwise"));
    commit(&project);
    project.contract("order", &[]).unwrap();
    assert_eq!(project.found("order/order-held")[0].commit, Some(made));
    assert_eq!(
        project.given("order/order-held"),
        ["order:one-order-per-key"]
    );
}

/// Each check of a run alone reads what the other wrote.
#[test]
fn two_checks_of_one_run_at_once_keep_what_each_was_given() {
    let project = Project::order();
    let held = write::lock(&project.0.join("contracts/order")).unwrap();
    std::thread::scope(|scope| {
        for invariant in ["one-order-per-key", "retry-answers-the-first"] {
            let project = &project;
            scope.spawn(move || project.checked(&given("order/order-held", invariant, true)));
        }
        // allow-sleep: that the checks wait for the lock is no event.
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
    });
    assert_eq!(
        project.given("order/order-held"),
        ["order:one-order-per-key", "order:retry-answers-the-first"]
    );
}

#[test]
fn what_is_given_of_one_contract_is_not_in_the_place_of_anothers() {
    let project = super::several::two_contracts();
    for of in ["order", "refund"] {
        project.checked(&given(
            "two-clients",
            &format!("{of}:one-order-per-key"),
            true,
        ));
    }
    assert_eq!(
        project.given("two-clients"),
        ["order:one-order-per-key", "refund:one-order-per-key"]
    );
    // That a contract is gone changes nothing of the trace.
    project.remove("contracts/refund/contract.json");
    let home = crate::shelf::Home {
        within: project.0.to_path_buf(),
        stem: "order".to_owned(),
    };
    let (found, _) = crate::trace::found_of(&named::Project::of(&project.0), &home);
    assert!(!found.is_empty() && found.iter().all(|one| !one.changed.trace));
}

#[test]
fn a_disk_that_refuses_after_a_run_was_deleted_is_told_with_it() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    project.write("target/histories/z.jsonl", LATE);
    project.write("contracts/order/runs/z.check.json/in-the-way", "");
    let refused = project
        .contract("order", &["target/histories/z.jsonl"])
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains(&format!("Deleted before that: {CHECK}, {RUN}")),
        "{refused}"
    );
}

#[test]
fn a_move_names_the_lens_that_is_in_its_way_and_tells_names_apart_whatever_their_case() {
    let project = Project::order();
    project.write("traces/order.lens.json", LENS);
    project.write("traces/order-more.itf.json", RETRY);
    project.write("traces/big.json", TRACE);
    project.write("traces/order-Big.json", TRACE);
    let lens = LENS.replace("order-held", "order-more");
    project.write("traces/order.lens.json", &lens);
    let moves = project.moves();
    let blocked = "# traces/order-more.itf.json is not moved: \
                   contracts/order/runs/order.lens.json would be in its way";
    assert!(
        moves.iter().any(|command| command.starts_with(blocked)),
        "{moves:#?}"
    );
    // A trace of the other form would be a second one of the name.
    project.write("traces/order-two.json", TRACE);
    project.write("contracts/order/runs/two.itf.json", RETRY);
    let two = "mv -n traces/order-two.json contracts/order/runs/order-two.json";
    let moves = project.moves();
    assert!(moves.iter().any(|command| command == two), "{moves:#?}");
    let big = "mv -n traces/order-Big.json contracts/order/runs/order-Big.json";
    assert!(moves.iter().any(|command| command == big), "{moves:#?}");
}

/// `check` as an earlier Cox wrote it, for any trace: its evidence was
/// elsewhere.
fn by_an_earlier_cox(project: &Project, check: &str) {
    let mut said: serde_json::Value = serde_json::from_str(&project.text(check)).unwrap();
    said.as_object_mut().unwrap().remove("evidence").unwrap();
    project.write(check, &said.to_string());
}

#[test]
fn a_run_an_earlier_cox_checked_is_not_told_from_a_persons() {
    let project = Project::order();
    project.contract("order", &[HISTORY]).unwrap();
    let mine = titled(&project.text(RUN), "Mine now");
    project.write(RUN, &mine);
    project.checked(&of("order/lost-answer"));
    by_an_earlier_cox(&project, CHECK);
    for _ in 0..2 {
        let refused = project.contract("order", &[HISTORY]).unwrap_err();
        assert!(refused.to_string().contains("earlier Cox"), "{refused}");
        project.contract("order", &[LATE_RETRY]).unwrap();
        assert_eq!(project.text(RUN), mine);
    }
}

#[test]
fn a_run_an_earlier_cox_checked_is_of_no_code_that_is_known() {
    let (project, _) = checkout();
    project.contract("order", &[]).unwrap();
    for run in ["order-held", "order-retry"] {
        by_an_earlier_cox(&project, &format!("contracts/order/runs/{run}.check.json"));
    }
    project.write("src/orders/service.ts", "export const place = 2;\n");
    commit(&project);
    project.contract("order", &[]).unwrap();
    let (stale, unknown) = says(&project);
    assert!(
        stale == 0 && unknown > 0,
        "{stale} stale, {unknown} unknown"
    );
    assert_eq!(project.found("order/order-retry")[0].commit, None);
}

#[test]
fn a_contract_of_another_name_keeps_what_its_runs_were_given_and_makes_none_newer() {
    let (project, _) = checkout();
    project.checked(&given("order/order-held", "one-order-per-key", true));
    let [from, to] = ["contracts/order", "contracts/purchase"].map(|of| project.0.join(of));
    std::fs::rename(from, to).unwrap();
    let lens = "contracts/purchase/runs/order.lens.json";
    let named = project
        .text(lens)
        .replace("\"name\": \"order\"", "\"name\": \"purchase\"");
    project.write(lens, &named);
    project.contract("purchase", &[]).unwrap();
    let check = "contracts/purchase/runs/order-held.check.json";
    let check = crate::trace::check_before(&project.0.join(check)).unwrap();
    assert_eq!(check.given().len(), 1);
    assert_eq!(check.evidence()[0].commit, None);
}

#[test]
fn a_run_of_a_contract_just_moved_is_of_no_code_that_is_known_without_its_check() {
    let (project, _) = checkout();
    let record = r#"{ "records": [{ "for": "place-new", "verdict": "conformant",
        "by": "cox check", "trace": "order-retry", "commit": "3a4fe4ef" }] }"#;
    project.write("contracts/order/evidence.json", record);
    for _ in 0..2 {
        project.contract("order", &[]).unwrap();
        assert_eq!(project.found("order/order-retry")[0].commit, None);
    }
}

#[test]
fn a_move_deletes_no_copy_that_somebody_kept_of_a_run_of_the_model() {
    let project = Project::order();
    let mut made: serde_json::Value = serde_json::from_str(TRACE).unwrap();
    made["about"]["tool"] = "Cox's model of idempotent-retry (a79ec4ee)".into();
    for trace in ["order-model-one.normal", "why-we-changed-the-key"] {
        project.write(&format!("traces/{trace}.json"), &made.to_string());
    }
    let moves = project.moves();
    assert!(
        moves.contains(&"rm traces/order-model-one.normal.json".to_owned()),
        "{moves:#?}"
    );
    project.runs_commands(&moves);
    assert!(project.has("contracts/order/runs/why-we-changed-the-key.json"));
}
