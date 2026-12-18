//! What an agent says as it asks the human to log in reaches whoever
//! asks them, before they log in and after.

use std::sync::Mutex;
use std::time::Duration;

/// What Gemini CLI says of an account it lets log in and then refuses.
const REFUSAL: &str = "This client is no longer supported. Set GOOGLE_CLOUD_PROJECT.";

/// An agent that lets the human log in, and refuses every session with
/// `error`, the JSON of an error.
fn agent(error: &str) -> impl cox_acp::Transport {
    let script = format!(
        r#"while read -r request; do
  id=$(printf '%s' "$request" | sed 's/.*"id":\("[^"]*"\).*/\1/')
  case "$request" in
    *'"method":"initialize"'*)
      echo '{{"jsonrpc":"2.0","id":'"$id"',"result":{{"protocolVersion":1,"agentCapabilities":{{}},"authMethods":[{{"id":"oauth","name":"Log in with Google"}}]}}}}' ;;
    *'"method":"authenticate"'*)
      echo '{{"jsonrpc":"2.0","id":'"$id"',"result":{{}}}}' ;;
    *'"method":"session/new"'*)
      echo '{{"jsonrpc":"2.0","id":'"$id"',"error":{error}}}' ;;
  esac
done"#
    );
    cox_acp::launch(
        ["sh".to_owned(), "-c".to_owned(), script],
        std::path::Path::new("/"),
    )
    .unwrap()
}

/// Why the human is asked to log in, each time they are, by an agent
/// that refuses every session with `error`: they log in once, and give
/// up when asked again.
async fn asked(error: &str) -> Vec<Option<String>> {
    let folder = tempfile::TempDir::new().unwrap();
    let opening = cox_acp::Opening {
        cwd: folder.path().to_owned(),
        ..cox_acp::Opening::default()
    };
    let whys = Mutex::new(Vec::new());
    let connected = cox_acp::connect(
        agent(error),
        opening,
        |_| {},
        async |methods, why| {
            let mut whys = whys.lock().unwrap();
            whys.push(why);
            anyhow::ensure!(whys.len() < 2, "the human gave up");
            Ok(cox_acp::Login::Authenticate(methods[0].id.clone()))
        },
        async |_| Ok(()),
    );
    let opened = tokio::time::timeout(Duration::from_secs(30), connected)
        .await
        .expect("the agent answers in time");
    assert!(opened.is_err(), "the agent opened no session");
    whys.into_inner().unwrap()
}

#[tokio::test]
async fn why_the_agent_refuses_a_session_is_told_with_the_ask_to_log_in() {
    let error = format!(r#"{{"code":-32000,"message":"{REFUSAL}"}}"#);

    let whys = asked(&error).await;

    assert_eq!(
        whys,
        [Some(REFUSAL.to_owned()), Some(REFUSAL.to_owned())],
        "before the human logged in, and after the agent let them"
    );
}

#[tokio::test]
async fn an_agent_that_only_asks_to_log_in_gives_no_reason() {
    let whys = asked(r#"{"code":-32000,"message":"Authentication required"}"#).await;

    assert_eq!(whys, [None, None]);
}
