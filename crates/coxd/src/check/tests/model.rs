//! The model of a pattern's contract and its test helper, from their
//! doors: what they write, what they leave, and what they answer. The
//! simulator is played here by the runs Quint wrote, but for the last
//! test, which runs Quint.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::check::model::{Quint, Simulates, Start, named, tried_by};
use crate::testing::{TempDir, program};
use crate::trace::{Told, told};

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");
/// Runs Quint wrote: of 6 steps, the work done twice; of 12, a request
/// lost, one delivered twice and an answer lost, and answered.
const BROKEN: &str = include_str!("../../pattern/fixtures/broken.itf.json");
const ANSWERED: &str = include_str!("../../pattern/fixtures/answered.itf.json");

const SILENT: &str = "traces/place-order-model-answer-lost-silent.json";

fn contract(replays: &str, faults: &[&str]) -> String {
    let mut said: Value = serde_json::from_str(PLACE_ORDER).unwrap();
    said["server"]["replays"] = json!(replays);
    said["faults"] = json!(faults);
    said.to_string()
}

fn project(replays: &str, faults: &[&str]) -> Project {
    Project::with(&[("contracts/place-order.json", &contract(replays, faults))])
}

/// A simulator that finds a break of the faults `broken`, and a run to
/// show of every other, in as few steps as the run Quint wrote has.
fn plays(broken: &'static [&'static str]) -> impl Fn(&Path, &[String]) -> std::io::Result<String> {
    move |within, args| {
        let told = |option: &str| {
            let told = args.iter().find_map(|arg| arg.strip_prefix(option));
            told.unwrap().to_owned()
        };
        let fault = within.file_name().unwrap().to_str().unwrap();
        let (run, steps) = match told("--invariant=").as_str() {
            "ranOnce" if broken.contains(&fault) => (BROKEN, 6),
            "noneSeen" => (ANSWERED, 12),
            _ => (ANSWERED, usize::MAX),
        };
        let run = if told("--max-steps=").parse::<usize>().unwrap() < steps {
            ANSWERED.replace("\"violation\"", "\"ok\"")
        } else {
            run.to_owned()
        };
        std::fs::write(within.join(told("--out-itf=")), run)?;
        Ok(String::new())
    }
}

impl Project {
    fn modelled(&self, simulates: &Simulates<'_>) -> Result<Modelled, Refused> {
        let project = crate::named::Project::of(&self.0);
        tried_by(&project, &named(&project, "place-order")?, simulates)
    }

    /// The files that are not as they were `before`.
    fn since(&self, before: &[(String, Vec<u8>, std::time::SystemTime)]) -> Vec<String> {
        let now = self.files().into_iter();
        now.filter(|file| !before.contains(file))
            .map(|(name, ..)| name)
            .collect()
    }

    /// What the model says of each fault the run `name` covers.
    fn covered(&self, name: &str) -> BTreeMap<&'static str, Option<(String, Judged)>> {
        let Told::Drawn { trace, .. } = told(&self.0, name, None) else {
            panic!("{name} does not read");
        };
        let covered = trace.pattern.unwrap().covered.into_iter();
        covered
            .map(|fault| {
                (
                    fault.fault,
                    fault.model.map(|model| (model.trace, model.is)),
                )
            })
            .collect()
    }
}

#[test]
fn a_run_of_each_fault_is_written_as_a_trace_and_nothing_else() {
    let project = project(
        "undelivered",
        &["request_lost", "request_twice", "answer_lost_silent"],
    );
    let before = project.files();
    let modelled = project.modelled(&plays(&["answer_lost_silent"])).unwrap();

    assert_eq!(
        modelled.breaks(),
        Some("place-order-model-answer-lost-silent")
    );
    assert_eq!(
        modelled.to_string(),
        "\
the model of the contract place-order:
  request_lost        no break found in 10000 random runs of up to 20 steps: place-order-model-request-lost
  request_twice       no break found in 10000 random runs of up to 20 steps: place-order-model-request-twice
  answer_lost_silent  breaks: place-order-model-answer-lost-silent
  Taken for granted in each: Every resend, and every request that comes late or twice, is handled within 30 s of the first run: with a give-up of 10 s, that is the first 3 sends.
wrote traces/place-order-model-request-lost.json
wrote traces/place-order-model-request-twice.json
wrote traces/place-order-model-answer-lost-silent.json
The model is made from the contract alone and shows nothing of the code, so no evidence was written.
"
    );
    assert_eq!(
        project.since(&before),
        [
            SILENT,
            "traces/place-order-model-request-lost.json",
            "traces/place-order-model-request-twice.json",
        ]
    );

    let again = project.modelled(&plays(&["answer_lost_silent"])).unwrap();
    assert!(again.wrote.iter().all(|wrote| !wrote.changed), "{again}");
}

#[test]
fn every_fault_together_is_tried_once_none_broke_alone() {
    let project = project("any", &["request_lost", "request_twice"]);
    let modelled = project.modelled(&plays(&["all"])).unwrap();
    assert_eq!(modelled.breaks(), Some("place-order-model-all"));
    assert!(
        modelled
            .to_string()
            .contains("\n  all of them together  breaks: place-order-model-all\n"),
        "{modelled}"
    );

    // The run of all of them is of the contract as it was, once one
    // breaks alone.
    let modelled = project.modelled(&plays(&["request_twice"])).unwrap();
    assert!(
        modelled.to_string().contains(
            "\ntraces/place-order-model-all.json is from an earlier run of the model, and this \
             one did not make it again: it can go\n"
        ),
        "{modelled}"
    );
}

#[test]
fn a_fault_that_never_comes_to_an_answer_has_no_run_to_show() {
    let project = project("any", &["request_lost"]);
    let never = |within: &Path, args: &[String]| {
        let out = args.iter().find_map(|arg| arg.strip_prefix("--out-itf="));
        let ok = ANSWERED.replace("\"violation\"", "\"ok\"");
        std::fs::write(within.join(out.unwrap()), ok).map(|()| String::new())
    };
    let modelled = project.modelled(&never).unwrap();
    assert_eq!((modelled.breaks(), modelled.wrote.len()), (None, 0));
    assert!(
        modelled.to_string().contains(
            "\n  request_lost  no break found in 10000 random runs of up to 20 steps, and no run \
             in which it happened and was answered\n"
        ),
        "{modelled}"
    );
}

#[test]
fn a_trace_the_model_did_not_write_is_not_written_over() {
    let project = project("undelivered", &["request_lost", "answer_lost_silent"]);
    for (file, text) in [
        (SILENT, TRACE),
        ("traces/place-order-model-all.itf.json", RETRY),
    ] {
        project.write(file, text);
        let before = project.files();
        let asked = Mutex::new(0);
        let refused = project
            .modelled(&|_, _| {
                *asked.lock().unwrap() += 1;
                Ok(String::new())
            })
            .unwrap_err();
        assert!(
            matches!(&refused, Refused::InTheWay { file: in_the_way, .. } if in_the_way == file),
            "{refused}"
        );
        assert_eq!(*asked.lock().unwrap(), 0, "it is told before Quint is run");
        assert_eq!(
            (project.files(), project.text(file).as_str()),
            (before, text)
        );
        std::fs::remove_file(project.0.join(file)).unwrap();
    }
}

#[test]
fn a_simulator_that_fails_writes_nothing_and_says_what_it_printed() {
    let project = project("undelivered", &["request_lost", "answer_lost_silent"]);
    let before = project.files();
    let well = plays(&["answer_lost_silent"]);
    let refused = project.modelled(&|within, args| {
        if within.ends_with("request_lost") {
            Ok("quint ended with exit status: 1:\nerror: parsing failed".to_owned())
        } else {
            well(within, args)
        }
    });
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the model was not tried: quint ended with exit status: 1:\nerror: parsing failed"
    );
    assert_eq!(project.files(), before);
}

#[test]
fn a_run_tells_what_the_model_found_of_the_contract_as_it_is_now() {
    let project = project("undelivered", &["request_lost", "answer_lost_silent"]);
    project.write(
        "traces/run.json",
        &json!({ "title": "A run", "run_of": "place-order",
                 "events": [{ "at": 0, "event": "sent", "n": 1 }] })
        .to_string(),
    );
    let tag = || match told(&project.0, "run", None) {
        Told::Drawn { tag, .. } => tag,
        other => panic!("{other:?}"),
    };
    let none = BTreeMap::from([("request_lost", None), ("answer_lost_silent", None)]);
    let (covered, before) = (project.covered("run"), tag());
    assert_eq!(covered, none);

    project.modelled(&plays(&["answer_lost_silent"])).unwrap();
    assert_ne!(tag(), before, "the page is told of the model's runs");
    let of = |fault: &str, is| Some((format!("place-order-model-{fault}"), is));
    // Quint's run of the request lost has a request delivered twice,
    // which this contract takes for granted does not happen.
    let covered = project.covered("run");
    assert_eq!(
        covered["answer_lost_silent"],
        of("answer-lost-silent", Judged::NonConformant)
    );
    assert_eq!(covered["request_lost"], None);

    // Made from other numbers than the contract says now.
    project.write(
        "contracts/place-order.json",
        &contract("any", &["request_lost", "answer_lost_silent"]),
    );
    assert_eq!(project.covered("run"), none);
}

#[test]
fn checking_a_run_of_the_model_leaves_no_evidence() {
    let project = project("undelivered", &["request_lost", "answer_lost_silent"]);
    project.modelled(&plays(&["answer_lost_silent"])).unwrap();
    // Nor does it make another record stale, whatever a contract watches.
    let (traces, file) = SILENT.split_once('/').unwrap();
    assert!(crate::trace::written_by_a_check(
        &project.0.join(traces),
        file
    ));
    let before = project.files();
    let checked = project.checked(&of("place-order-model-answer-lost-silent"));
    assert_eq!(checked.verdict, Judged::NonConformant);
    assert!(
        checked.to_string().contains(
            "\n  It is a run of the contract's own model, which shows nothing of the code: no \
             record of it is kept.\n"
        ),
        "{checked}"
    );
    let new = project.since(&before);
    assert_eq!(
        new,
        ["traces/place-order-model-answer-lost-silent.check.json"]
    );
}

#[test]
fn a_test_helper_is_written_with_the_contracts_numbers_over_one_before() {
    let project = project("any", &["request_lost"]);
    let helper = |file: &str| test_helper(&project.0, "place-order", Path::new(file));
    let wrote = helper("test/retry.ts").unwrap();
    assert_eq!(wrote.to_string(), "wrote test/retry.ts");
    let first = project.text("test/retry.ts");
    assert!(first.contains("\"contract\":\"place-order\""));
    assert_eq!(
        helper("test/../test/retry.ts").unwrap().to_string(),
        "test/retry.ts is as it was"
    );

    let contract = contract("any", &["request_lost", "answer_lost_silent"]);
    project.write("contracts/place-order.json", &contract);
    assert!(helper("test/retry.ts").unwrap().changed);
    assert_ne!(project.text("test/retry.ts"), first);

    let mine = "const CONTRACT = \"place-order\";\n";
    project.write("test/mine.ts", mine);
    assert!(matches!(
        helper("test/mine.ts"),
        Err(Refused::InTheWay { file, .. }) if file == "test/mine.ts"
    ));
    assert_eq!(project.text("test/mine.ts"), mine);
}

#[test]
fn only_a_contract_of_a_pattern_has_a_model_and_a_test_helper() {
    let project = Project::order();
    let before = project.files();
    let plain = "what is asked does not fit the contract:\n- contracts/order.json names no \
                 `pattern`: only a contract of one has a model and a test helper";
    let file = Path::new("retry.ts");
    assert_eq!(model(&project.0, "order").unwrap_err().to_string(), plain);
    assert_eq!(
        test_helper(&project.0, "order", file)
            .unwrap_err()
            .to_string(),
        plain
    );
    assert!(matches!(
        model(&project.0, "nothing"),
        Err(Refused::Missing {
            what: Kind::Contract,
            ..
        })
    ));
    assert_eq!(project.files(), before);
}

/// An `npx` in `folder` that may not write npm's own cache, as `code`
/// says, and that answers once it is given one.
fn npx(folder: &Path, code: &str) -> String {
    let npx = folder.join("npx");
    program(&npx);
    let text = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = --cache ]; then echo \"$@\" >> \"$2/asked\"; exit 0; fi\n\
         echo 'npm error code {code}' >&2\n\
         echo 'npm error   sudo chown -R 501:20 \"/home/.npm\"' >&2\n\
         exit 1\n"
    );
    std::fs::write(&npx, text).unwrap();
    npx.to_str().unwrap().to_owned()
}

fn cache_of(temp: &Path) -> Option<PathBuf> {
    let mut entries = std::fs::read_dir(temp).unwrap().map(|entry| entry.unwrap());
    entries
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("cox-quint@1.2.3-")
        })
        .map(|entry| entry.path())
}

#[test]
fn where_npm_may_not_write_its_cache_it_is_given_one_that_is_kept() {
    use std::os::unix::fs::PermissionsExt as _;

    for code in ["EPERM", "EACCES", "EROFS"] {
        let temp = TempDir::new();
        let npx = npx(&temp, code);
        let starts = [Start {
            program: &npx,
            before: &["-y", "@example/quint@1.2.3"],
        }];
        for _ in 0..2 {
            let quint = Quint::found(&starts, &temp).unwrap();
            let ran = quint.run(&temp, &["run".to_owned()]).unwrap();
            assert!(ran.success());
        }

        let cache = cache_of(&temp).unwrap();
        let mode = std::fs::metadata(&cache).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let asked = std::fs::read_to_string(cache.join("asked")).unwrap();
        let line = |last: &str| {
            let cache = cache.display();
            format!("--cache {cache} --prefer-offline -y @example/quint@1.2.3 {last}\n")
        };
        assert_eq!(asked, [line("--version"), line("run")].concat().repeat(2));

        // With no network, npm fails before it may not write.
        self::npx(&temp, "ENOTFOUND");
        assert!(Quint::found(&starts, &temp).is_ok());

        // What it holds is run, so one others may write is not used.
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o777)).unwrap();
        let refused = Quint::found(&starts, &temp).unwrap_err();
        assert!(refused.contains("take it away"), "{refused}");
    }
}

#[test]
fn another_failure_of_npm_is_told_as_it_is() {
    let temp = TempDir::new();
    let npx = npx(&temp, "ENOTFOUND");
    let starts = [Start {
        program: &npx,
        before: &["-y", "@example/quint@1.2.3"],
    }];
    let failed = Quint::found(&starts, &temp).unwrap_err();
    assert!(failed.contains("npm error code ENOTFOUND"), "{failed}");
    assert_eq!(cache_of(&temp), None);
}

/// The specification against Quint itself: which faults each server's
/// rule breaks on, and that every run it writes is, read back, what it
/// was looked for as.
///
/// ```sh
/// cargo test -p coxd --lib check::tests::model::quint -- --ignored
/// ```
#[test]
#[ignore = "runs Quint for minutes, which npm fetches when it is not on the PATH"]
fn quint_breaks_each_servers_rule_on_the_faults_it_does_not_bear() {
    const ALL: [&str; 6] = [
        "request_lost",
        "answer_lost_closed",
        "answer_lost_silent",
        "request_late",
        "request_twice",
        "resend_late",
    ];
    let mut wrong = Vec::new();
    for (replays, broken) in [
        ("any", &["resend_late"][..]),
        (
            "undelivered",
            &[
                "answer_lost_silent",
                "request_late",
                "request_twice",
                "resend_late",
            ],
        ),
        (
            "never",
            &[
                "answer_lost_closed",
                "answer_lost_silent",
                "request_late",
                "request_twice",
                "resend_late",
            ],
        ),
    ] {
        let project = project(replays, &ALL);
        model(&project.0, "place-order").unwrap();
        for (fault, model) in project.covered("place-order-model-resend-late") {
            let (_, is) = model.unwrap_or_else(|| panic!("{replays}: {fault} has no run"));
            if (is == Judged::NonConformant) != broken.contains(&fault) {
                wrong.push((replays, fault, is));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
