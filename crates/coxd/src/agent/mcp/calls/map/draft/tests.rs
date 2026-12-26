//! The tool and the prompt `draft_map`: what the prompt says, what the
//! tool answers of a repository and of a meaning, and what it refuses.

use std::path::Path;

use serde_json::json;

use super::*;

/// The text of the prompt `draft_map` with `arguments`, with the
/// human's workflow in `workflow`.
fn draft_map_says(workflow: Option<&Path>, arguments: &serde_json::Value) -> String {
    let got = asked_in(workflow, arguments).unwrap();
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
        asked_in(None, &json!({ "around": 3 })).unwrap_err(),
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
    assert_eq!(
        draft_map_says(Some(workflow.path()), &arguments),
        "Draft the system for buyers."
    );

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
    crate::ael::draft::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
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
