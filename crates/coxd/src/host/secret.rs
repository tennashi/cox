//! The secrets coxd keeps in files of the data folder, each the human's
//! alone to read: what a phone pairs with (see [`crate::daemon::phone`]),
//! and what an agent's browser tools reach the stage with (see
//! [`stage`]).

use std::path::Path;

use anyhow::Context as _;
pub use cox_core::secret::Secret;

use crate::host::storage::{self, Kept};

/// The secret the browser tools of every chat's agent name as they
/// connect to the stage, through the chat's door and the window's relay
/// (see `crate::daemon::chat::door` and `cox_browser::relay`), which both let
/// in no one who does not name it: they listen on ports of `127.0.0.1`,
/// which anything on the machine reaches. coxd makes it the first time,
/// and it stays, so that an agent that outlives a window, or a window
/// that outlives coxd, still reaches the other.
///
/// The tools are told it on their command line, which the machine's other
/// users read too, with `ps`: it keeps out what does not look for it, as
/// a page in a browser or a program trying ports, not who does. And
/// behind the relay, the browser's own `DevTools` port takes anyone on
/// the machine who finds it, with no secret: Chromium has none for it.
///
/// # Errors
///
/// When there is no place to keep it, or it cannot be read, made or
/// kept.
pub fn stage() -> anyhow::Result<Secret> {
    kept(Kept::StageSecret)
}

/// [`stage`], for the window, which leaves making it to coxd, so that the
/// two never make one each: `None` until coxd made it.
///
/// # Errors
///
/// When there is no place it is kept in, or it cannot be read.
pub fn stage_made() -> anyhow::Result<Option<Secret>> {
    read_at(&place(Kept::StageSecret)?)
}

/// The secret kept as `kept`, made and kept the first time.
///
/// # Errors
///
/// When there is no place to keep it, or it cannot be read, made or
/// kept.
pub fn kept(kept: Kept) -> anyhow::Result<Secret> {
    kept_at(&place(kept)?)
}

/// A new secret, kept as `kept` in place of the one before.
///
/// # Errors
///
/// When there is no place to keep it, or it cannot be made or kept.
pub fn renewed(kept: Kept) -> anyhow::Result<Secret> {
    renewed_at(&place(kept)?)
}

fn place(kept: Kept) -> anyhow::Result<std::path::PathBuf> {
    storage::path(kept).context("there is no place for the secret")
}

pub(crate) fn read_at(file: &Path) -> anyhow::Result<Option<Secret>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Secret::kept(&text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", file.display())),
    }
}

pub(crate) fn kept_at(file: &Path) -> anyhow::Result<Secret> {
    match read_at(file)? {
        Some(secret) => Ok(secret),
        None => renewed_at(file),
    }
}

pub(crate) fn renewed_at(file: &Path) -> anyhow::Result<Secret> {
    let secret = Secret::new().context("cannot make a secret")?;
    storage::keep_secret(file, secret.told().as_bytes())
        .with_context(|| format!("cannot keep {}", file.display()))?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_secret_is_made_once_kept_for_the_human_alone_and_made_again_when_asked() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = TempDir::new();
        let file = folder.join("secret");
        assert_eq!(read_at(&file).unwrap(), None);

        let secret = kept_at(&file).unwrap();

        assert_eq!(kept_at(&file).unwrap(), secret);
        assert_eq!(read_at(&file).unwrap(), Some(secret.clone()));
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let renewed = renewed_at(&file).unwrap();
        assert_ne!(renewed, secret);
        assert_eq!(kept_at(&file).unwrap(), renewed);
    }
}
