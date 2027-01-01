//! A coxd that runs chats for the coxd of another machine, on a thread
//! of the test's, its chats' agents `cox-fake-agent`.

use std::path::PathBuf;
use std::rc::Rc;

use cox_core::peer::Handle;
use cox_core::settings::Setting;
use cox_core::store::{ChatId, Store};
use coxd::testing::{scratch, waits};
use serde_json::Value;

/// A coxd on a thread of its own, its data in a folder of the test's own,
/// its chats' agents `cox-fake-agent` playing a scenario.
pub struct Runner {
    pub folder: PathBuf,
    /// Its window's socket, which it stops once it is taken away.
    socket: PathBuf,
    pub chats: PathBuf,
    pub projects: PathBuf,
    thread: Option<std::thread::JoinHandle<anyhow::Result<()>>>,
}

impl Runner {
    pub fn start(scenario: &Value) -> Self {
        let folder = scratch::made("peer");
        std::fs::write(folder.join("scenario.json"), scenario.to_string()).unwrap();
        Self::start_in(folder)
    }

    /// Starts it on what is kept in `folder`.
    fn start_in(folder: PathBuf) -> Self {
        let data = folder.join("data");
        let home = folder.join("home");
        let played = folder.join("scenario.json");
        let socket = data.join("run").join("coxd.sock");
        let chats = data.join("chats.sqlite");
        let thread = {
            let (socket, chats, home) = (socket.clone(), chats.clone(), home.clone());
            std::thread::spawn(move || {
                cox_core::storage::keep_on_this_thread(Some(data));
                let agents = coxd::programs::agents::Agents::new(
                    vec![
                        env!("CARGO_BIN_EXE_cox-fake-agent").to_owned(),
                        played.display().to_string(),
                    ],
                    Vec::new(),
                    Vec::new(),
                );
                let launcher = coxd::daemon::Launcher {
                    agents,
                    path: std::env::var_os("PATH").unwrap_or_default(),
                    exe: None,
                    dial: None,
                    mcp: None,
                };
                coxd::daemon::process::run(
                    &socket,
                    home,
                    move || {
                        Ok(coxd::daemon::process::Chats::kept(
                            Store::open(&chats).unwrap(),
                        ))
                    },
                    move || Rc::new(launcher),
                    &coxd::host::telemetry::Telemetry::off(),
                    || {},
                )
            })
        };
        let runner = Self {
            folder,
            projects: home.join("projects"),
            socket,
            chats,
            thread: Some(thread),
        };
        waits::until("coxd serves homes", || runner.homes().exists());
        runner
    }

    /// Stops it, and starts it again on what it kept.
    pub fn again(&mut self) {
        self.again_as(|_| ());
    }

    /// Stops it, writes to what it kept as `leave` does, as a coxd that
    /// stopped at that point leaves it, and starts it again.
    pub fn again_as(&mut self, leave: impl FnOnce(&Store)) {
        self.stop();
        leave(&Store::open(&self.chats).unwrap());
        *self = Self::start_in(self.folder.clone());
    }

    /// Stops it, if it runs: once it stopped, the socket is another's.
    fn stop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = std::fs::remove_file(&self.socket);
            let ran = thread.join();
            if !std::thread::panicking() {
                ran.unwrap().unwrap();
            }
        }
    }

    /// Where it makes the worktree of the project `shop`'s directory
    /// `app` for a chat on `branch`.
    pub fn worktree(&self, branch: &str) -> PathBuf {
        self.projects
            .join("shop")
            .join("worktrees")
            .join("app")
            .join(branch)
    }

    /// The socket homes reach it on.
    pub fn homes(&self) -> PathBuf {
        self.socket.with_file_name("peer.sock")
    }

    /// How many turns the chat it runs for `handle` ended, as it keeps
    /// them.
    pub fn turns_ended(&self, handle: &Handle) -> u64 {
        let (kept, chat) = self.guest(handle);
        kept.turns_ended(chat).unwrap()
    }

    /// The settings of the session of the chat it runs for `handle`, as
    /// it keeps them.
    pub fn settings(&self, handle: &Handle) -> Vec<Setting> {
        let (kept, chat) = self.guest(handle);
        kept.settings(chat).unwrap()
    }

    /// Whether the chat it runs for `handle` is marked done, as its home
    /// closed it.
    pub fn closed(&self, handle: &Handle) -> bool {
        let (kept, chat) = self.guest(handle);
        let chats = kept.chats().unwrap();
        chats
            .iter()
            .find(|kept| kept.id == chat)
            .is_some_and(|kept| kept.resolved.is_some())
    }

    /// The orders it was doing for `handle` as it kept them last, as JSON.
    pub fn doing(&self, handle: &Handle) -> String {
        let kept = Store::open(&self.chats).unwrap();
        let guests = kept.guests().unwrap();
        let guest = guests.into_iter().find(|guest| guest.handle == *handle);
        guest.unwrap().doing
    }

    fn guest(&self, handle: &Handle) -> (Store, ChatId) {
        let kept = Store::open(&self.chats).unwrap();
        let guest = kept
            .guests()
            .unwrap()
            .into_iter()
            .find(|guest| guest.handle == *handle)
            .unwrap();
        (kept, guest.chat)
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop();
    }
}
