//! Keeping the Mac awake while a chat works: while any chat is at work,
//! coxd keeps `caffeinate -i -w <coxd>` running, which holds a power
//! assertion that stops the system's idle sleep, and ends it once none
//! is, so that work handed to Cox goes on while the human is away.
//!
//! `caffeinate` rather than `IOKit`'s `IOPMAssertionCreateWithName`: it
//! needs no binding to `IOKit`, nor any unsafe code in coxd, and `-w` ties
//! the assertion to coxd from outside it, so that it goes with coxd
//! however coxd ends, killed too, with nothing of coxd's own to run then.
//! `-i` holds off idle sleep only, on battery too: it asks for no root,
//! and changes none of the system's power settings. A closed lid, or the
//! human choosing Sleep, still sleeps.
//!
//! Elsewhere than on macOS nothing is held.

use std::process::Stdio;

use tokio::process::{Child, Command};

/// What keeps the system from idle sleep while chats work: a program it
/// runs as long as it is to hold off sleep, or nothing.
pub struct Awake {
    /// The program and its arguments, or `None` to hold nothing.
    command: Option<Vec<String>>,
    /// The program running, while it holds off sleep.
    holding: Option<Child>,
}

impl Awake {
    /// Holds nothing, as in tests, or elsewhere than on macOS.
    #[must_use]
    pub const fn off() -> Self {
        Self {
            command: None,
            holding: None,
        }
    }

    /// Holds off the system's idle sleep with `caffeinate`, for as long
    /// as this process runs at most, on macOS; nothing elsewhere.
    #[must_use]
    pub fn caffeinate() -> Self {
        if cfg!(target_os = "macos") {
            Self::running(vec![
                "/usr/bin/caffeinate".to_owned(),
                "-i".to_owned(),
                "-w".to_owned(),
                std::process::id().to_string(),
            ])
        } else {
            Self::off()
        }
    }

    /// Holds off sleep by running `command` for as long as it is to.
    #[must_use]
    pub const fn running(command: Vec<String>) -> Self {
        Self {
            command: Some(command),
            holding: None,
        }
    }

    /// Holds off sleep if `at_work`, as a chat is, or lets it come.
    pub fn hold(&mut self, at_work: bool) {
        // One that ended by itself holds nothing.
        if let Some(child) = &mut self.holding
            && !matches!(child.try_wait(), Ok(None))
        {
            self.holding = None;
        }
        match (at_work, self.holding.is_some()) {
            (true, false) => self.start(),
            (false, true) => self.stop(),
            _ => {}
        }
    }

    /// Whether it holds off sleep now.
    #[must_use]
    pub const fn holds(&self) -> bool {
        self.holding.is_some()
    }

    fn start(&mut self) {
        let Some((program, args)) = self.command.as_ref().and_then(|c| c.split_first()) else {
            return;
        };
        match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
        {
            Ok(child) => {
                tracing::info!(pid = child.id(), "the Mac stays awake while chats work");
                self.holding = Some(child);
            }
            Err(error) => tracing::warn!("the Mac is not kept awake: {program}: {error}"),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.holding.take() {
            if let Err(error) = child.start_kill() {
                tracing::warn!("what keeps the Mac awake does not end: {error}");
            }
            // Reaped once it ended, rather than left a zombie.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            tracing::info!("no chat works: the Mac may sleep");
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use std::time::Duration;

    use super::Awake;

    /// A program that runs until it is ended, standing in for what holds
    /// off sleep.
    fn lasting() -> Vec<String> {
        vec!["/bin/sleep".to_owned(), "600".to_owned()]
    }

    #[tokio::test(flavor = "current_thread")]
    async fn it_runs_one_program_while_a_chat_works_and_ends_it_once_none_does() {
        let mut awake = Awake::running(lasting());
        awake.hold(false);
        assert!(!awake.holds(), "nothing at work, nothing held");

        awake.hold(true);
        let first = awake.holding.as_ref().and_then(tokio::process::Child::id);
        assert!(first.is_some(), "held while at work");
        awake.hold(true);
        assert_eq!(
            awake.holding.as_ref().and_then(tokio::process::Child::id),
            first,
            "the same one, not another"
        );

        awake.hold(false);
        assert!(!awake.holds(), "let go once none works");
        // Held again, it starts another.
        awake.hold(true);
        assert!(awake.holds());
        let mut held = awake.holding.take().unwrap();
        held.start_kill().unwrap();
        held.wait().await.unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn one_that_ended_by_itself_is_started_again() {
        let mut awake = Awake::running(vec!["/usr/bin/true".to_owned()]);
        awake.hold(true);
        awake.holding.as_mut().unwrap().wait().await.unwrap();
        awake.hold(true);
        assert!(awake.holds(), "started again");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_program_that_cannot_start_holds_nothing() {
        let mut awake = Awake::running(vec!["/nonexistent/caffeinate".to_owned()]);
        awake.hold(true);
        assert!(!awake.holds());
        assert!(!Awake::off().holds());
    }

    /// `caffeinate -w` ends as the process it watches does, killed too, so
    /// that what coxd holds goes with coxd however coxd ends.
    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "current_thread")]
    async fn caffeinate_ends_as_the_process_it_watches_is_killed() {
        let mut watched = tokio::process::Command::new("/bin/sleep")
            .arg("600")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut awake = Awake::running(vec![
            "/usr/bin/caffeinate".to_owned(),
            "-i".to_owned(),
            "-w".to_owned(),
            watched.id().unwrap().to_string(),
        ]);
        awake.hold(true);
        let mut caffeinate = awake.holding.take().unwrap();
        assert!(
            caffeinate.try_wait().unwrap().is_none(),
            "it holds while the process lives"
        );

        watched.start_kill().unwrap();
        watched.wait().await.unwrap();
        let ended = tokio::time::timeout(Duration::from_secs(10), caffeinate.wait()).await;
        assert!(
            ended.is_ok_and(|status| status.is_ok()),
            "it ended with the process"
        );
    }
}
