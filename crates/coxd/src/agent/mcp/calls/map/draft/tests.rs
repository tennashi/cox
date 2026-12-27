//! The tool and the prompt `draft_map`: what the prompt says, what the
//! tool answers of a repository and of a meaning, and what it refuses.

use std::path::Path;

use serde_json::json;

use super::*;

/// A folder that is no repository's, for a chat to work in.
const NOWHERE: &str = "/work/shop";

/// The text of the prompt `draft_map` with `arguments`, with the
/// human's workflow in `workflow`, for a chat in [`NOWHERE`].
fn draft_map_says(workflow: Option<&Path>, arguments: &serde_json::Value) -> String {
    let got = asked_in(workflow, arguments, Path::new(NOWHERE)).unwrap();
    got["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_draft_prompt_is_filled_with_its_argument_or_its_default_and_no_format_follows_it() {
    let given = draft_map_says(None, &json!({ "around": "store staff" }));
    assert!(
        given.starts_with(
            "Make the C4 map of this repository with me, from what Cox reads of it. Who uses \
             the system and what is around it, as I know it already: store staff."
        ),
        "{given}"
    );
    assert!(!given.contains("{around}"), "{given}");
    // It has the agent ask for the facts, settle the roles and what is
    // around the system, and only then answer the whole meaning.
    let asks = given.find("Call `draft_map` with no `meaning`").unwrap();
    let roles = given.find("Settle the roles").unwrap();
    let settles = given
        .find("Settle the system and what is around it with me")
        .unwrap();
    let answers = given
        .find("Call `draft_map` with the whole meaning")
        .unwrap();
    assert!(asks < roles && roles < settles && settles < answers);
    // The stores Cox cannot see follow the roles, and the ids that are
    // the agent's have a rule.
    let stores = given.find("Then add the stores Cox cannot see").unwrap();
    let ids = given.find("An id is yours to give only for").unwrap();
    assert!(roles < stores && stores < settles && settles < ids && ids < answers);
    assert!(
        given.ends_with("do not change `.gitignore`."),
        "the tool tells the form: {given}"
    );
    assert!(!given.contains("cox.C4Role("), "how the files are written");

    let defaulted = draft_map_says(None, &json!({}));
    assert!(
        defaulted.contains("as I know it already: for us to settle together."),
        "{defaulted}"
    );
    assert_eq!(draft_map_says(None, &json!({ "around": " " })), defaulted);
    assert_eq!(
        asked_in(None, &json!({ "around": 3 }), Path::new(NOWHERE)).unwrap_err(),
        "around is to be a string"
    );
    assert_eq!(
        prompt()["title"],
        "Draft the C4 map from the repository's facts"
    );
}

#[test]
fn the_draft_prompt_is_the_humans_once_they_keep_one() {
    let workflow = crate::testing::TempDir::new();
    let arguments = json!({ "around": "buyers" });
    let own = draft_map_says(Some(workflow.path()), &arguments);
    assert_eq!(own, draft_map_says(None, &arguments));

    std::fs::create_dir_all(workflow.path().join("map")).unwrap();
    std::fs::write(
        workflow.path().join("map/draft.md"),
        "Draft the system for {around}.\n",
    )
    .unwrap();
    let kept = draft_map_says(Some(workflow.path()), &arguments);
    let (text, placed) = kept.split_once("\n\n").unwrap();
    assert_eq!(text, "Draft the system for buyers.");
    assert_eq!(
        placed,
        crate::contracts::named::Project::of(Path::new(NOWHERE)).ael_told()
    );
    assert!(placed.contains("`/work/shop/`"), "{placed}");

    std::fs::remove_file(workflow.path().join("map/draft.md")).unwrap();
    assert_eq!(draft_map_says(Some(workflow.path()), &arguments), own);
}

/// A repository in a temporary folder, with a Go program in it.
fn go_repository() -> crate::testing::TempDir {
    let folder = crate::testing::TempDir::new();
    crate::testing::run_git(folder.path(), &["init", "--quiet"]).unwrap();
    std::fs::write(folder.path().join("go.mod"), "module example.com/scan\n").unwrap();
    std::fs::create_dir_all(folder.path().join("cmd/server")).unwrap();
    let entry = folder.path().join("cmd/server/main.go");
    std::fs::write(entry, "package main\n\nfunc main() {}\n").unwrap();
    folder
}

#[tokio::test]
async fn draft_map_tells_the_facts_of_the_chats_repository_and_the_form_of_the_meaning() {
    let folder = go_repository();
    let within = folder.path().join("cmd/server");
    let told = draft_map(&json!({}), &within).await.unwrap();
    assert!(
        told.contains("- `cmd/server`: a program `server`"),
        "{told}"
    );
    assert!(
        told.contains("container `server`: it can be started"),
        "{told}"
    );
    assert!(
        told.contains("Answer with `draft_map {\"meaning\": {...}}`"),
        "{told}"
    );
    assert!(
        !folder.path().join(".ael").exists(),
        "asking writes nothing"
    );
}

#[tokio::test]
async fn draft_map_answers_what_is_wrong_with_a_meaning_and_writes_nothing() {
    let folder = go_repository();
    let wrong = draft_map(&json!({ "meaning": [] }), folder.path()).await;
    assert!(wrong.unwrap_err().starts_with("meaning is to be an object"));
    let meaning = json!({ "meaning": { "system": { "title": "Scan" } } });
    let problems = draft_map(&meaning, folder.path()).await.unwrap_err();
    assert!(
        problems.starts_with("Nothing was written: the meaning has"),
        "{problems}"
    );
    assert!(
        problems.contains("as they stand, by their ids:\nContainers: `server`."),
        "{problems}"
    );
    assert!(
        problems.contains("`system.statement` is missing"),
        "{problems}"
    );
    assert!(!folder.path().join(".ael").exists());
}

#[tokio::test]
async fn draft_map_refuses_a_specification_somebody_wrote_or_git_tracks_and_a_folder_in_no_repository()
 {
    let folder = go_repository();
    std::fs::create_dir(folder.path().join(".ael")).unwrap();
    let system = folder.path().join(".ael/system.k");
    std::fs::write(&system, "import ael\n").unwrap();
    let refused = draft_map(&json!({}), folder.path()).await.unwrap_err();
    assert!(
        refused.starts_with("`.ael/system.k` is no draft of `draft_map`'s")
            && refused.contains("`make_map`"),
        "{refused}"
    );
    std::fs::remove_dir_all(folder.path().join(".ael")).unwrap();
    crate::map::ael::draft::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    assert!(system.is_file());
    let told = draft_map(&json!({}), folder.path()).await.unwrap();
    assert!(told.contains("- `cmd/server`"), "a draft is no refusal");
    crate::testing::run_git(folder.path(), &["add", ".ael"]).unwrap();
    let refused = draft_map(&json!({}), folder.path()).await.unwrap_err();
    assert!(
        refused.starts_with("Git tracks files of `.ael/` or `.cox/`")
            && refused.contains("`make_map`"),
        "{refused}"
    );
    assert_eq!(repository(folder.path()), Ok(folder.path()));
    assert!(
        repository(Path::new("/"))
            .unwrap_err()
            .contains("is in no Git repository")
    );
}

#[test]
fn draft_map_writes_where_the_project_keeps_the_specification_and_nothing_in_a_checkout() {
    use crate::testing::{run_git, untouched};
    let kept = crate::testing::TempDir::new();
    crate::map::ael::tests::programs(kept.path());
    let project = crate::testing::TempDir::new();
    let root = project.path();
    crate::placement::Placement::Project.keep(root).unwrap();
    let checkout = root.join("directories/scan");
    std::fs::create_dir_all(checkout.join("cmd/server")).unwrap();
    run_git(&checkout, &["init", "--quiet"]).unwrap();
    std::fs::write(checkout.join("go.mod"), "module example.com/scan\n").unwrap();
    let entry = checkout.join("cmd/server/main.go");
    std::fs::write(entry, "package main\n\nfunc main() {}\n").unwrap();
    run_git(&checkout, &["add", "-A"]).unwrap();
    run_git(&checkout, &["commit", "--quiet", "-m", "first"]).unwrap();
    let worktree = root.join("worktrees/scan/fix-retry");
    std::fs::create_dir_all(worktree.parent().unwrap()).unwrap();
    let add = ["worktree", "add", "--quiet", worktree.to_str().unwrap()];
    run_git(&checkout, &add).unwrap();
    let spec = root.join("ael/scan");
    let placed = format!("`.ael/` and `.cox/` are in `{}/`", spec.display());

    for cwd in [&checkout, &worktree] {
        let asked = untouched(cwd, || drafted(cwd, None, false)).unwrap();
        assert!(
            asked.contains("- `cmd/server`: a program `server`"),
            "{asked}"
        );
        assert!(asked.contains(&placed), "{asked}");
        assert!(!spec.exists(), "asking writes nothing");

        let told = untouched(cwd, || drafted(cwd, Some(&json!({})), true)).unwrap();
        assert!(told.starts_with("Wrote the map of `scan`"), "{told}");
        assert!(
            told.contains("pin/needs-update"),
            "what the check found: {told}"
        );
        assert!(told.contains(&placed), "{told}");
        assert!(spec.join(".ael/system.k").is_file());
        assert!(spec.join(".cox/c4.k").is_file());
        assert!(!cwd.join(".ael").exists() && !cwd.join(".cox").exists());
        std::fs::remove_dir_all(&spec).unwrap();
    }
    let runs = std::fs::read_to_string(kept.path().join("log")).unwrap();
    assert!(runs.contains("ael --no-daemon --root "), "{runs}");
    assert!(!runs.contains(&root.display().to_string()), "{runs}");

    // A specification the checkout has, committed, is neither read nor
    // written: it refuses nothing.
    std::fs::create_dir(checkout.join(".ael")).unwrap();
    std::fs::write(checkout.join(".ael/system.k"), "import ael\n").unwrap();
    run_git(&checkout, &["add", "-A"]).unwrap();
    run_git(&checkout, &["commit", "--quiet", "-m", "its own"]).unwrap();
    untouched(&checkout, || drafted(&checkout, Some(&json!({})), true)).unwrap();
    assert!(spec.join(".ael/system.k").is_file());
    assert_eq!(
        std::fs::read_to_string(checkout.join(".ael/system.k")).unwrap(),
        "import ael\n"
    );

    // One somebody wrote where the project keeps it is not written over.
    std::fs::write(spec.join(".ael/system.k"), "import ael\n").unwrap();
    let refused = drafted(&worktree, Some(&json!({})), true).unwrap_err();
    assert!(
        refused.starts_with("`.ael/system.k` is no draft of `draft_map`'s"),
        "{refused}"
    );
    assert!(refused.contains(&placed), "where that file is: {refused}");
    assert!(refused.ends_with(&Project::of(&worktree).ael_told()));
    std::fs::remove_dir_all(spec.join(".cox")).unwrap();
    std::fs::remove_file(spec.join(".ael/system.k")).unwrap();
    std::fs::remove_file(spec.join(".ael/containers.k")).unwrap();
    let refused = drafted(&worktree, None, false).unwrap_err();
    assert!(
        refused.contains(&format!("is in `{}`", spec.display())),
        "{refused}"
    );
    crate::map::ael::tools::on_this_thread(None);
}
