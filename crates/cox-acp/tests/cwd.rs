//! An agent starts in the folder it is launched to work in, whatever
//! folder Cox itself runs in. The one test here changes the folder its
//! process runs in, so it has this file, and so a process, to itself.

use std::time::Duration;

#[tokio::test]
async fn an_agent_starts_in_its_folder_though_the_folder_cox_runs_in_is_gone() {
    let folder = tempfile::TempDir::new().unwrap();
    let works_in = std::fs::canonicalize(folder.path()).unwrap().join("chat");
    let gone = folder.path().join("gone");
    std::fs::create_dir(&works_in).unwrap();
    std::fs::create_dir(&gone).unwrap();
    std::env::set_current_dir(&gone).unwrap();
    std::fs::remove_dir(&gone).unwrap();
    assert!(std::env::current_dir().is_err(), "Cox runs in no folder");
    let script = r#"pwd -P > started-in
while read -r request; do
  id=$(printf '%s' "$request" | sed 's/.*"id":\("[^"]*"\).*/\1/')
  case "$request" in
    *'"method":"initialize"'*)
      echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"protocolVersion":1,"agentCapabilities":{}}}' ;;
    *'"method":"session/new"'*)
      echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"sessionId":"s"}}' ;;
  esac
done"#;

    let agent = cox_acp::launch(
        ["sh".to_owned(), "-c".to_owned(), script.to_owned()],
        &works_in,
    )
    .unwrap();
    let opening = cox_acp::Opening {
        cwd: works_in.clone(),
        ..cox_acp::Opening::default()
    };
    let connected = cox_acp::connect(
        agent,
        opening,
        |_| {},
        async |_, _| anyhow::bail!("no login"),
        async |session| Ok(session.id()),
    );
    let opened = tokio::time::timeout(Duration::from_secs(30), connected)
        .await
        .expect("the agent answers in time");

    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(
        std::fs::read_to_string(works_in.join("started-in")).unwrap(),
        format!("{}\n", works_in.display())
    );
}
