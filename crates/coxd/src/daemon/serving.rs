//! The pages an agent has served to the phone, as the human asked it
//! to: an HTML page of the Mac's files, which the stage shows the phone
//! as a picture alone, served with its folder for the human to touch it
//! there (see [`super::phone::mocks`]). The human's paired phone alone
//! reaches it, through the relay, as it reaches a sketch's mock.
//!
//! A folder is served for the chat that asked, until that chat stops it,
//! or is marked done, or coxd stops: what is served is kept in memory
//! alone, so that nothing is served that no chat at hand asked for.

use std::fmt::Write as _;
use std::path::Path;

use super::Daemon;
use super::phone::mocks::{self, Served, Serving};
use super::wire::FromDaemon;
use crate::agent::mcp::ServedAt;
use crate::storage::{self, Kept};

/// How a serving is told: its folder, and where it is served.
fn told(serving: &Serving) -> String {
    format!("{} (`/served/{}/`)", serving.folder.display(), serving.name)
}

impl Daemon {
    /// Serves the HTML page at `page`, a file or a folder with an
    /// `index.html`, to the phone, for the chat `key`, with `folder`, or
    /// else the folder it is in, and answers where the phone opens it. A
    /// page in a sketch is served already, with its sketch, so nothing
    /// more is served for it.
    ///
    /// # Errors
    ///
    /// When coxd serves the phone nothing, or `page` is no HTML page
    /// that the folder serves.
    pub(super) fn serve_page(
        &mut self,
        key: u64,
        page: &Path,
        folder: Option<&Path>,
    ) -> Result<ServedAt, String> {
        let mocks = self.mocks.clone().ok_or(
            "Nothing is served to the phone: Cox's page for the phone is off, or the port \
             after its relay's is taken. `phone` in settings.json turns the page on, which \
             Cox's daemon reads as it starts.",
        )?;
        if !page.exists() {
            return Err(format!("there is no file at {}", page.display()));
        }
        let sketches = storage::path(Kept::Sketches);
        if folder.is_none()
            && let Some(path) = mocks::address(sketches.as_deref(), &Served::default(), None, page)
        {
            return Ok(ServedAt {
                port: mocks.port,
                path,
                folder: None,
            });
        }
        let folder = match folder {
            Some(folder) => folder,
            None if page.is_dir() => page,
            None => page.parent().unwrap_or(page),
        };
        let before = mocks.served.of(key);
        let name = mocks.served.serve(key, folder)?;
        let Some(path) = mocks::address(None, &mocks.served, Some(key), page) else {
            if before.iter().all(|serving| serving.name != name) {
                mocks.served.stop(key, Some(&name), None);
            }
            return Err(format!(
                "{} is not served from {}: only an HTML page is, a file named `.html` or \
                 `.htm`, or a folder with an `index.html`, that is in the folder, not hidden \
                 by a name that starts with a dot, and no link out of the folder",
                page.display(),
                folder.display()
            ));
        };
        let folder = mocks
            .served
            .found(Some(&name), None)
            .pop()
            .map_or_else(|| folder.to_owned(), |serving| serving.folder);
        tracing::info!(key, name, folder = %folder.display(), "a folder is served to the phone");
        self.tell_phones(&FromDaemon::Staged {});
        Ok(ServedAt {
            port: mocks.port,
            path,
            folder: Some(folder),
        })
    }

    /// Stops serving what the chat `key` serves to the phone as `named`,
    /// or at `at`, a folder or a file in it; all it serves, when neither
    /// is given. Answers what stopped: what was not served stops none,
    /// and is no error.
    pub(super) fn stop_serving(
        &mut self,
        key: u64,
        named: Option<&str>,
        at: Option<&Path>,
    ) -> String {
        let Some(mocks) = self.mocks.clone() else {
            return "Nothing is served to the phone.".to_owned();
        };
        let stopped = mocks.served.stop(key, named, at);
        let list = |servings: &[Serving]| servings.iter().map(told).collect::<Vec<_>>().join(", ");
        let mut said = if !stopped.is_empty() {
            self.served_less(key, &stopped);
            format!("Stopped serving {} to the phone.", list(&stopped))
        } else if named.is_none() && at.is_none() {
            return "This chat serves nothing to the phone.".to_owned();
        } else {
            match mocks.served.found(named, at).first() {
                Some(other) => {
                    let whose = self
                        .slot(other.chat)
                        .and_then(|slot| slot.kept)
                        .map_or_else(
                            || "another chat".to_owned(),
                            |kept| format!("chat {}", kept.number()),
                        );
                    format!(
                        "This chat does not serve it: {whose} serves {}, until it stops it or \
                         is marked done.",
                        told(other)
                    )
                }
                None => "Nothing is served there, so nothing stopped.".to_owned(),
            }
        };
        let still = mocks.served.of(key);
        if !still.is_empty() {
            let _ = write!(said, " This chat still serves {}.", list(&still));
        }
        said
    }

    /// Stops serving all the chat `key` serves to the phone, as it is
    /// marked done.
    pub(super) fn end_servings(&mut self, key: u64) {
        let Some(mocks) = &self.mocks else {
            return;
        };
        let stopped = mocks.served.stop(key, None, None);
        if !stopped.is_empty() {
            self.served_less(key, &stopped);
        }
    }

    /// Says that the chat `key` serves `stopped` no more, to the log and
    /// to the phones, whose list of the stage's tabs told where each
    /// opened.
    fn served_less(&self, key: u64, stopped: &[Serving]) {
        for serving in stopped {
            tracing::info!(
                key,
                name = serving.name,
                folder = %serving.folder.display(),
                "a folder is served to the phone no more"
            );
        }
        self.tell_phones(&FromDaemon::Staged {});
    }
}
