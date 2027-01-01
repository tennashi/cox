//! The folders Cox makes for chats that work in one of their own, through
//! the daemon: while Git writes one, the rest goes on, and the chat it is
//! for opens once it is there.

use std::os::unix::fs::PermissionsExt as _;

use tokio::sync::oneshot::error::TryRecvError;

use super::*;
use crate::testing::waits::until;

/// The repository of the project [`shop_with_app`] makes in `home`.
fn app_in(home: &Path) -> PathBuf {
    home.join("shop")
        .join(crate::settings::DIRECTORIES)
        .join("app")
}

/// How many worktrees Git tells of the repository of the project
/// [`shop_with_app`] makes in `home`.
fn worktrees_in(home: &Path) -> usize {
    worktrees::of(&app_in(home), &home.join("shop")).len()
}

/// Returns once nothing is left of the folders Cox made for the chats of
/// the project [`shop_with_app`] makes in `home`.
fn no_folder_is_left(home: &Path) {
    let left = |folder: PathBuf| {
        std::fs::read_dir(folder).map_or(0, |entries| entries.filter_map(Result::ok).count())
    };
    until("no folder is left", || {
        worktrees_in(home) == 0 && left(home.join("shop/worktrees/app")) == 0
    });
}

/// Keeps Git from ending once it wrote a checkout of a repository, by the
/// hook it runs then, until it is let go, or its test's folder goes: well
/// past what a test waits for, two minutes or more, yet not for ever, for
/// a daemon that waits for it to fail its test rather than hang.
struct HeldGit {
    /// There while Git is held.
    holds: PathBuf,
    /// Made once a Git is held.
    held: PathBuf,
}

impl HeldGit {
    fn of(app: &Path) -> Self {
        let hooks = app.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let (holds, held) = (hooks.join("holds"), hooks.join("held"));
        std::fs::write(&holds, "").unwrap();
        let hook = hooks.join("post-checkout");
        let script = format!(
            "#!/bin/sh\ntouch '{}'\nwaited=0\n\
             while [ -e '{}' ] && [ $waited -lt 1200 ]; do sleep 0.1; waited=$((waited + 1)); done\n",
            held.display(),
            holds.display()
        );
        std::fs::write(&hook, script).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { holds, held }
    }

    /// Returns once a Git is held.
    fn holds_one(&self) {
        until("Git writes a checkout", || self.held.exists());
    }

    fn lets_go(&self) {
        std::fs::remove_file(&self.holds).unwrap();
    }
}

/// Has the agent of the chat `key` run a subagent in a worktree of `app` on
/// `branch`, made from `from`; answers where it hears how that opened.
fn runs_in_worktree(
    daemon: &mut Daemon,
    key: u64,
    branch: &str,
    from: Option<&str>,
) -> oneshot::Receiver<Result<OpenedChat, String>> {
    let (answer, opened) = oneshot::channel();
    daemon.asked(
        key,
        ChatRequest::OpenChat {
            text: "fix it".to_owned(),
            title: Some("Fix".to_owned()),
            setup: Setup::default(),
            agent: None,
            model: None,
            within: Box::new(Within::Here {
                project: None,
                worktree: Some(worktrees::Asked {
                    directory: "app".to_owned(),
                    branch: Some(branch.to_owned()),
                    from: from.map(str::to_owned),
                }),
            }),
            brief: Box::default(),
            answer,
        },
    );
    opened
}

#[test]
fn while_git_writes_a_worktree_and_gives_no_answer_another_chat_takes_a_line() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        daemon.act(ToDaemon::NewChat { folder: None });
        pump(&mut daemon, &mut heard).await;
        let other = daemon.shown.unwrap_or(daemon.chats[0].key);
        assert_ne!(other, key);
        let git = HeldGit::of(&app_in(&home));

        let mut opened = runs_in_worktree(&mut daemon, key, "fix", None);
        git.holds_one();
        submit(&mut daemon, other);
        pump(&mut daemon, &mut heard).await;

        let told = prompts_of(&agents, 1);
        assert!(told.iter().any(|told| told.contains("work")), "{told:?}");
        assert_eq!(
            opened.try_recv().unwrap_err(),
            TryRecvError::Empty,
            "the subagent waits for its worktree"
        );

        git.lets_go();
        made(&mut daemon, &mut heard).await;
        opened.try_recv().unwrap().unwrap();
        assert_eq!(worktrees_in(&home), 1);
    });
}

#[test]
fn a_subagent_opens_in_its_worktree_marked_as_its_own_once_git_made_it() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let git = HeldGit::of(&app_in(&home));

        let mut opened = runs_in_worktree(&mut daemon, key, "fix", None);
        git.holds_one();
        pump(&mut daemon, &mut heard).await;
        assert_eq!(opened.try_recv().unwrap_err(), TryRecvError::Empty);
        assert_eq!(agents.0.borrow().len(), 1, "no agent starts yet");

        git.lets_go();
        made(&mut daemon, &mut heard).await;
        let opened = opened.try_recv().unwrap().unwrap();
        assert_eq!(opened.name, "Fix");
        let listed = worktrees::of(&app_in(&home), &home.join("shop"));
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!(listed[0].branch.as_deref(), Some("fix"));
        assert_eq!(listed[0].made_for, Some(opened.number));
        let told = prompts_of(&agents, 1);
        assert!(told.iter().any(|told| told.contains("fix it")), "{told:?}");
    });
}

#[test]
fn a_worktree_asked_for_again_while_it_is_made_is_refused_and_another_is_not() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let git = HeldGit::of(&app_in(&home));
        let mut first = runs_in_worktree(&mut daemon, key, "fix", None);
        git.holds_one();

        let mut again = runs_in_worktree(&mut daemon, key, "fix", None);
        let mut other = runs_in_worktree(&mut daemon, key, "docs", None);

        let there = home.join("shop").join(worktrees::WORKTREES).join("app/fix");
        assert_eq!(
            again.try_recv().unwrap().unwrap_err(),
            format!(
                "there is a worktree at {} already: work there, or name another branch",
                there.display()
            )
        );
        git.lets_go();
        made(&mut daemon, &mut heard).await;
        assert!(first.try_recv().unwrap().is_ok());
        assert!(other.try_recv().unwrap().is_ok());
    });
}

#[test]
fn the_folder_of_a_chat_whose_opener_went_meanwhile_goes_and_no_chat_opens() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let app = app_in(&home);
        let git = HeldGit::of(&app);
        let mut docs = runs_in_worktree(&mut daemon, key, "docs", None);
        let mut fix = runs_in_worktree(&mut daemon, key, "fix", None);
        until("Git writes both", || worktrees_in(&home) == 2);
        git.holds_one();

        daemon.chats.clear();
        git.lets_go();
        made(&mut daemon, &mut heard).await;

        assert_eq!(docs.try_recv().unwrap_err(), TryRecvError::Closed);
        assert_eq!(fix.try_recv().unwrap_err(), TryRecvError::Closed);
        assert_eq!(daemon.chats.len(), 0);
        no_folder_is_left(&home);
    });
}

#[test]
fn a_chat_whose_agent_gave_the_call_up_meanwhile_does_not_open() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let git = HeldGit::of(&app_in(&home));
        let docs = runs_in_worktree(&mut daemon, key, "docs", None);
        let fix = runs_in_worktree(&mut daemon, key, "fix", None);
        until("Git writes both", || worktrees_in(&home) == 2);

        // As when the human stops the turn that asked for them.
        drop((docs, fix));
        git.lets_go();
        made(&mut daemon, &mut heard).await;

        assert_eq!(daemon.chats.len(), 1, "no chat opens");
        assert_eq!(agents.0.borrow().len(), 1, "no agent starts");
        no_folder_is_left(&home);
    });
}

#[test]
fn a_subagent_opens_under_a_chat_archived_meanwhile_whose_agent_works_on() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let git = HeldGit::of(&app_in(&home));
        let mut fix = runs_in_worktree(&mut daemon, key, "fix", None);
        git.holds_one();

        daemon.act(ToDaemon::Archive {
            key,
            archived: true,
        });
        git.lets_go();
        made(&mut daemon, &mut heard).await;

        let opened = fix.try_recv().unwrap().unwrap();
        assert_eq!(opened.name, "Fix");
        assert_eq!(worktrees_in(&home), 1);
    });
}

#[test]
fn a_folder_git_does_not_make_is_told_to_the_agent() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;

        let mut opened = runs_in_worktree(&mut daemon, key, "fix", Some("nowhere"));
        made(&mut daemon, &mut heard).await;
        assert_eq!(
            opened.try_recv().unwrap().unwrap_err(),
            "the repository has no commit nowhere"
        );
        assert_eq!(daemon.chats.len(), 1, "no chat opens");
    });
}

#[test]
fn a_project_stays_where_it_is_while_git_writes_a_folder_from_it() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let shop = daemon.slot(key).unwrap().project;
        let project = daemon.projects[shop].id.unwrap();
        let git = HeldGit::of(&app_in(&home));
        let mut fix = runs_in_worktree(&mut daemon, key, "fix", None);
        git.holds_one();

        daemon.rename_project(project, "store");
        assert!(home.join("shop").is_dir(), "it is not renamed");
        assert!(daemon.delete_project(shop).is_err(), "nor deleted");

        git.lets_go();
        made(&mut daemon, &mut heard).await;
        assert!(fix.try_recv().unwrap().is_ok(), "the subagent opens");
    });
}

#[test]
fn a_worktree_made_as_cox_looks_which_to_take_away_stays() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        // What Cox looks by is told before the chat opens, and it looks
        // once the worktree is the chat's.
        let busy = daemon.busy();
        let mut opened = runs_in_worktree(&mut daemon, key, "fix", None);
        made(&mut daemon, &mut heard).await;
        opened.try_recv().unwrap().unwrap();

        let shop = home.join("shop");
        assert_eq!(worktrees::tidy(&shop, &busy), []);
        assert_eq!(worktrees::of(&app_in(&home), &shop).len(), 1);
    });
}

/// Has Git wait, each time it looks how a worktree of the repository at
/// `app` stands, for `goes_on` to be there, and answers the file it makes
/// once it waits.
fn holds_looks(app: &Path, goes_on: &Path) -> PathBuf {
    let hook = app.join(".git/hooks/looks");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let held = app.join(".git/hooks/held");
    let script = format!(
        "#!/bin/sh\ntouch '{}'\nwaited=0\n\
         while [ ! -e '{}' ] && [ $waited -lt 1200 ]; do sleep 0.1; waited=$((waited + 1)); done\n\
         exit 1\n",
        held.display(),
        goes_on.display()
    );
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    cox_git::git::run(app, &["config", "core.fsmonitor", &hook.to_string_lossy()]).unwrap();
    held
}

#[test]
fn a_chat_that_goes_on_as_cox_takes_its_worktree_away_works_in_it() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;
        found_it(&mut daemon, &mut heard, &agents).await;
        let goes_on = home.join("goes-on");
        let held = holds_looks(&app_in(&home), &goes_on);
        daemon.resolve(look, ResolvedBy::Human);
        until("Cox looks at the worktree", || held.exists());

        let lets_go = std::thread::spawn(move || {
            // allow-sleep: that the chat waits for the look is no event.
            std::thread::sleep(Duration::from_millis(300));
            std::fs::write(goes_on, "").unwrap();
        });
        submit(&mut daemon, look);
        lets_go.join().unwrap();
        tidied(&mut daemon, &mut heard).await;

        assert_eq!(agents.0.borrow().last().unwrap().cwd, made);
        assert!(made.join(".git").exists(), "its worktree is there");
        let listed = worktrees::of(&app_in(&home), &home.join("shop"));
        assert_eq!(listed.len(), 1);
        assert!(listed[0].made_by_cox());
    });
}

#[test]
fn a_worktree_stays_until_the_turn_of_its_chat_done_stopped() {
    on_daemon(async {
        let home = TempDir::new();
        let agents = Rc::new(PlayedAgents::default());
        let (mut daemon, mut heard, key) = shop_with_app(&home, &agents).await;
        let (look, made) = looks_in_a_worktree(&mut daemon, &mut heard, &home, key).await;

        daemon.resolve(look, ResolvedBy::Human);
        tidied(&mut daemon, &mut heard).await;
        assert!(made.exists(), "its agent is at work there still");

        tells(
            agents.0.borrow().last().unwrap(),
            [AgentEvent::TurnEnded(cox_acp::StopReason::Cancelled)],
        );
        pump(&mut daemon, &mut heard).await;
        tidied(&mut daemon, &mut heard).await;
        assert!(!made.exists(), "it goes once the agent closed");
    });
}
