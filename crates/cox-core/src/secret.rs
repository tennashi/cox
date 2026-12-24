//! A secret Cox makes, which whoever holds it is let in by: a phone
//! through the page coxd serves it, an agent's browser tools to the stage
//! of its chat.

use std::fmt;
use std::io::Read as _;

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

#[cfg(test)]
mod tests {
    use super::Secret;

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
}
