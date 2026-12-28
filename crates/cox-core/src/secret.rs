//! A secret Cox makes, which whoever holds it is let in by: a phone
//! through the page coxd serves it, an agent's browser tools to the stage
//! of its chat (see [`stage`]). Each is kept in a file of the data folder,
//! the human's alone to read.

use std::fmt;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

use crate::storage::{self, Kept};

/// A secret: 32 bytes of chance, written as 64 hex digits, so that it
/// goes in an address or a cookie as it is.
///
/// [`Secret::is`] takes as long whatever of the same length is given,
/// so that the time an answer takes tells nothing of the secret; `==`
/// does not, and is for two secrets Cox holds. `{:?}` does not show it,
/// so that the log does not hold it by mistake.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// A new secret, from the system's source of chance.
    ///
    /// # Errors
    ///
    /// When the system gives none.
    pub fn new() -> std::io::Result<Self> {
        let mut random = [0_u8; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        Ok(Self(random.iter().fold(String::new(), |mut hex, byte| {
            let _ = fmt::Write::write_fmt(&mut hex, format_args!("{byte:02x}"));
            hex
        })))
    }

    /// The secret `text` holds, as a file it is kept in does, or `None`
    /// when it holds nothing.
    #[must_use]
    pub fn kept(text: &str) -> Option<Self> {
        let text = text.trim();
        (!text.is_empty()).then(|| Self(text.to_owned()))
    }

    /// The secret, to hand to whoever is to hold it, or to keep.
    #[must_use]
    pub fn told(&self) -> &str {
        &self.0
    }

    /// Whether `given` is the secret.
    #[must_use]
    pub fn is(&self, given: &str) -> bool {
        let (secret, given) = (self.0.as_bytes(), given.as_bytes());
        secret.len() == given.len()
            && secret
                .iter()
                .zip(given)
                .fold(0, |differ, (a, b)| differ | (a ^ b))
                == 0
    }

    /// Whether the path of an address, as `/devtools/browser/<secret>`,
    /// ends in the secret, with or without a query after it.
    #[must_use]
    pub fn ends(&self, path: &str) -> bool {
        let path = path.split_once('?').map_or(path, |(path, _)| path);
        path.rsplit_once('/').is_some_and(|(_, last)| self.is(last))
    }
}

/// The secret `text` is, as one told by [`Secret::told`], or `text` back
/// when it holds nothing.
impl TryFrom<String> for Secret {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        if text.trim().is_empty() {
            Err(text)
        } else if text.trim().len() == text.len() {
            Ok(Self(text))
        } else {
            Ok(Self(text.trim().to_owned()))
        }
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// The secret the browser tools of every chat's agent name as they
/// connect to the stage, through the chat's door and the window's relay
/// (see `coxd::daemon::chat::door` and `cox_browser::relay`), which both let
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

fn place(kept: Kept) -> anyhow::Result<PathBuf> {
    storage::path(kept).context("there is no place for the secret")
}

/// The secret kept in `file`, or `None` when there is none yet.
///
/// # Errors
///
/// When it cannot be read.
pub fn read_at(file: &Path) -> anyhow::Result<Option<Secret>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Secret::kept(&text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", file.display())),
    }
}

/// The secret kept in `file`, made and kept the first time.
///
/// # Errors
///
/// When it cannot be read, made or kept.
pub fn kept_at(file: &Path) -> anyhow::Result<Secret> {
    match read_at(file)? {
        Some(secret) => Ok(secret),
        None => renewed_at(file),
    }
}

/// A new secret, kept in `file` in place of the one before.
///
/// # Errors
///
/// When it cannot be made or kept.
pub fn renewed_at(file: &Path) -> anyhow::Result<Secret> {
    let secret = Secret::new().context("cannot make a secret")?;
    storage::keep_secret(file, secret.told().as_bytes())
        .with_context(|| format!("cannot keep {}", file.display()))?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_secret_is_another_and_is_only_itself() {
        let (one, other) = (Secret::new().unwrap(), Secret::new().unwrap());
        assert_eq!(one.told().len(), 64);
        assert_ne!(one, other);
        assert!(one.is(one.told()));
        assert!(!one.is(other.told()));
        assert!(!one.is(&one.told()[1..]));
        assert!(!one.is(""));
    }

    #[test]
    fn a_path_ends_in_the_secret_as_its_last_part() {
        let secret = Secret::kept(" abc\n").unwrap();
        assert!(secret.ends("/devtools/browser/abc"));
        assert!(secret.ends("/abc?x=1"));
        assert!(!secret.ends("/devtools/browser"));
        assert!(!secret.ends("/abc/devtools"));
        assert!(!secret.ends("abc"));
        assert!(!secret.ends("/devtools/browser/abcd"));
        assert_eq!(Secret::kept(" \n"), None);
        assert_eq!(Secret::try_from("abc".to_owned()), Ok(secret));
        assert_eq!(Secret::try_from(" ".to_owned()), Err(" ".to_owned()));
    }

    #[test]
    fn a_secret_is_not_shown_in_the_log() {
        let secret = Secret::kept("abc").unwrap();
        assert!(!format!("{secret:?}").contains("abc"));
    }

    #[test]
    fn a_secret_is_made_once_kept_for_the_human_alone_and_made_again_when_asked() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = tempfile::TempDir::new().unwrap();
        let file = folder.path().join("secret");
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
