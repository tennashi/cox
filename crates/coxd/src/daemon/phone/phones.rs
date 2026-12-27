//! The human's phones, as coxd lets them in: the link that pairs a
//! phone, and the phones that paired.
//!
//! The two hold different secrets, so that the link, which the human
//! scans, pastes and leaves in a browser's history, is not what a phone
//! is let in by for the 400 days its cookie lasts:
//!
//! - The link holds the secret coxd keeps in `state/phone-token`. It
//!   pairs phones until [`LINK_PAIRS_FOR`] after it first paired one,
//!   for the page the human puts on the Home Screen of the same phone to
//!   pair with it too. coxd makes the secret again as the link first
//!   pairs a phone, so the settings, once they read it again, and `cox
//!   --phone-link` give the next link, and the one used pairs nothing
//!   once that while is over, or coxd starts again.
//! - A phone that pairs is handed a secret of its own, in its cookie, of
//!   which coxd keeps only the SHA-256, in `state/phone-sessions.json`,
//!   for as long as the cookie lasts. Who reads the file, or learns the
//!   link, has no phone's cookie; who holds a cookie cannot pair another
//!   phone.
//!
//! The human unpairs every phone at once: coxd forgets them all, and
//! makes the link's secret again, in the two files (see [`forget_all`]),
//! whether it serves the page then or not. The page reads both files
//! again when they change, so what is in them is what holds.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context as _;

use hyper::header;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::COOKIE;
use crate::daemon::phone::push::Pushes;
use crate::host::secret::{self, Secret};
use crate::host::storage::{self, Kept};

/// How long a link goes on pairing phones after it first paired one.
const LINK_PAIRS_FOR: Duration = Duration::from_mins(10);

/// How long a phone stays paired, in seconds: as long as browsers keep
/// its cookie at most, 400 days.
pub(super) const PAIRED_FOR: u64 = 400 * 24 * 60 * 60;

/// How many phones stay paired: the one paired longest ago makes room
/// for the next, so that whoever holds a link while it pairs does not
/// fill the file.
const PHONES_AT_MOST: usize = 32;

/// The human's phones: the link that pairs one, the phones that paired,
/// which the page and the relay let in, and where coxd pushes to them,
/// unless it pushes nothing.
pub struct Phones {
    link: RefCell<Link>,
    paired: RefCell<Paired>,
    /// coxd's key and the phones it pushes to, unless it pushes nothing.
    pub(super) pushes: Option<Rc<RefCell<Pushes>>>,
}

/// The link that pairs a phone, by the secret in it.
struct Link {
    /// Where the secret is kept, for the settings and `cox --phone-link`
    /// to read; nowhere in a test.
    file: Option<PathBuf>,
    secret: Secret,
    /// The secrets before, each of which paired a phone, and until when
    /// each pairs more.
    used: Vec<(Secret, Instant)>,
}

/// The phones that paired, the last paired last.
struct Paired {
    /// Where they are kept; nowhere in a test.
    file: Option<PathBuf>,
    /// The file as it was when read or kept: another since means the
    /// phones were unpaired meanwhile.
    written: Option<Written>,
    phones: Vec<Phone>,
}

/// A phone that paired, as coxd keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Phone {
    /// The SHA-256 of the secret its cookie holds, in hex.
    cookie: String,
    /// When it paired, in seconds since 1970.
    paired: u64,
}

impl Phones {
    /// The phones coxd keeps as paired, which the link with `secret`
    /// pairs more of, pushed to as `pushes` says.
    #[must_use]
    pub fn open(secret: Secret, pushes: Option<Pushes>) -> Self {
        let paired = storage::path(Kept::PhoneSessions);
        if paired.is_none() {
            tracing::error!("the phones that pair are not kept: there is no place for them");
        }
        Self::kept_in(
            secret,
            storage::path(Kept::PhoneToken),
            paired.as_deref(),
            pushes,
        )
    }

    /// As [`Self::open`], the link's secret being kept in `link` and the
    /// phones in `paired`, or neither kept.
    pub(super) fn kept_in(
        secret: Secret,
        link: Option<PathBuf>,
        paired: Option<&Path>,
        pushes: Option<Pushes>,
    ) -> Self {
        Self {
            link: RefCell::new(Link {
                file: link,
                secret,
                used: Vec::new(),
            }),
            paired: RefCell::new(Paired::open(paired, now())),
            pushes: pushes.map(|pushes| Rc::new(RefCell::new(pushes))),
        }
    }

    /// One phone, paired already, whose cookie holds `cookie`, with
    /// nothing kept.
    #[cfg(test)]
    pub(super) fn holding(cookie: &str, pushes: Option<Pushes>) -> Self {
        let phones = Self::kept_in(Secret::kept("the-link").unwrap(), None, None, pushes);
        phones.paired.borrow_mut().phones.push(Phone {
            cookie: hashed(cookie),
            paired: now(),
        });
        phones
    }

    /// Pairs the phone that opened the link with `given` in it: the
    /// secret for its cookie, or `None` when the link pairs no phone.
    pub(super) fn pair(&self, given: &str) -> Option<Secret> {
        self.pair_at(given, Instant::now())
    }

    fn pair_at(&self, given: &str, at: Instant) -> Option<Secret> {
        let mut link = self.link.borrow_mut();
        link.follow();
        link.used.retain(|(_, until)| at < *until);
        let first = link.secret.is(given);
        let again = link.used.iter().any(|(used, _)| used.is(given));
        if !first && !again {
            return None;
        }
        let cookie = Secret::new()
            .inspect_err(|error| tracing::error!("no phone pairs: cannot make a secret: {error}"))
            .ok()?;
        self.paired.borrow_mut().add(&cookie, now());
        if first {
            link.renew(at);
        }
        Some(cookie)
    }

    /// Lets in no phone paired so far, the human having unpaired every
    /// phone, pairs phones only by the link with `secret` from now on,
    /// and pushes to none of them until it asks again.
    pub fn unpaired(&self, secret: String) {
        if let Ok(secret) = Secret::try_from(secret) {
            let mut link = self.link.borrow_mut();
            link.secret = secret;
            link.used.clear();
        }
        self.paired.borrow_mut().forget_all();
        if let Some(pushes) = &self.pushes {
            pushes.borrow_mut().forget_all();
        }
    }

    /// Whether a request with `headers` is the human's: holding, in its
    /// cookie, the secret of a phone that paired.
    pub(super) fn paired(&self, headers: &hyper::HeaderMap) -> bool {
        let mut paired = self.paired.borrow_mut();
        let now = now();
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|cookies| cookies.to_str().ok())
            .flat_map(|cookies| cookies.split(';'))
            .filter_map(|cookie| cookie.trim().strip_prefix(COOKIE)?.strip_prefix('='))
            .any(|given| paired.holds(given, now))
    }
}

impl Link {
    /// Takes up the secret its file holds when that is another, as once
    /// the human unpaired every phone while this page was not the one
    /// told: no link before it pairs a phone any more.
    fn follow(&mut self) {
        let kept = self.file.as_deref().map(secret::read_at);
        if let Some(Ok(Some(kept))) = kept
            && kept != self.secret
        {
            self.secret = kept;
            self.used.clear();
        }
    }

    /// Makes the secret again, the one so far having paired a phone at
    /// `at`, and keeps the new one where the settings read it. The one so
    /// far pairs phones a while longer.
    fn renew(&mut self, at: Instant) {
        let renewed = match &self.file {
            Some(file) => secret::renewed_at(file),
            None => Secret::new().map_err(anyhow::Error::from),
        };
        match renewed {
            Ok(renewed) => {
                let used = std::mem::replace(&mut self.secret, renewed);
                self.used.push((used, at + LINK_PAIRS_FOR));
            }
            Err(error) => {
                tracing::error!("the link that paired a phone goes on pairing phones: {error:#}");
            }
        }
    }
}

impl Paired {
    /// The phones kept in `file` that are still paired at `now`: none of
    /// a file that is not there, or that does not read, which coxd says.
    fn open(file: Option<&Path>, now: u64) -> Self {
        let kept = file.and_then(|file| match std::fs::read(file) {
            Ok(bytes) => serde_json::from_slice::<Vec<Phone>>(&bytes)
                .inspect_err(|error| {
                    tracing::error!(
                        "no phone is paired: {} does not read: {error}",
                        file.display()
                    );
                })
                .ok(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                tracing::error!(
                    "no phone is paired: cannot read {}: {error}",
                    file.display()
                );
                None
            }
        });
        let mut phones = kept.unwrap_or_default();
        phones.retain(|phone| phone.lasts(now));
        Self {
            file: file.map(Path::to_path_buf),
            written: file.and_then(written),
            phones,
        }
    }

    /// Reads the phones again when their file was written since, or is
    /// gone: the human unpaired them, and coxd did not tell this page.
    fn follow(&mut self, now: u64) {
        let Some(file) = &self.file else { return };
        if written(file) != self.written {
            *self = Self::open(Some(file), now);
        }
    }

    /// Whether `given` is the secret of a phone still paired at `now`.
    fn holds(&mut self, given: &str, now: u64) -> bool {
        self.follow(now);
        let given = hashed(given);
        self.phones
            .iter()
            .any(|phone| phone.cookie == given && phone.lasts(now))
    }

    /// Pairs a phone whose cookie holds `cookie`, at `now`.
    fn add(&mut self, cookie: &Secret, now: u64) {
        self.follow(now);
        self.phones.retain(|phone| phone.lasts(now));
        self.phones.push(Phone {
            cookie: hashed(cookie.told()),
            paired: now,
        });
        let over = self.phones.len().saturating_sub(PHONES_AT_MOST);
        self.phones.drain(..over);
        self.keep();
    }

    fn forget_all(&mut self) {
        self.phones.clear();
        self.keep();
    }

    /// Keeps the phones for the human alone. When that fails, a phone
    /// that paired stays so until coxd stops, and phones forgotten are
    /// paired again once it starts, which coxd says.
    fn keep(&mut self) {
        let Some(file) = &self.file else { return };
        if let Err(error) = keep_at(file, &self.phones) {
            tracing::error!("the phones paired are not kept: {error:#}");
        }
        self.written = written(file);
    }
}

/// Forgets every phone that paired, where coxd keeps them, for whichever
/// page serves the phones now or later to let none of them in.
///
/// # Errors
///
/// When there is no place they are kept in, or it cannot be written.
pub(super) fn forget_all() -> anyhow::Result<()> {
    let file = storage::path(Kept::PhoneSessions).context("there is no place for the phones")?;
    keep_at(&file, &[])
}

/// How many phones are paired now, as the file coxd keeps them in says.
pub(super) fn paired() -> usize {
    Paired::open(storage::path(Kept::PhoneSessions).as_deref(), now())
        .phones
        .len()
}

fn keep_at(file: &Path, phones: &[Phone]) -> anyhow::Result<()> {
    let json = serde_json::to_vec_pretty(phones)?;
    storage::keep_secret(file, &json).with_context(|| format!("cannot keep {}", file.display()))
}

/// What tells one writing of a file from the next: which file it is,
/// each being written as a new one put in place of the last, when it was
/// written, and its length.
type Written = (u64, Option<SystemTime>, u64);

/// `file` as it was last written, if it is there.
fn written(file: &Path) -> Option<Written> {
    use std::os::unix::fs::MetadataExt as _;

    let file = std::fs::metadata(file).ok()?;
    Some((file.ino(), file.modified().ok(), file.len()))
}

impl Phone {
    fn lasts(&self, now: u64) -> bool {
        now < self.paired.saturating_add(PAIRED_FOR)
    }
}

/// The SHA-256 of `secret`, in hex.
fn hashed(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = std::fmt::Write::write_fmt(&mut hex, format_args!("{byte:02x}"));
            hex
        })
}

/// Now, in seconds since 1970.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn cookie(secret: &str) -> hyper::HeaderMap {
        let mut headers = hyper::HeaderMap::new();
        let cookie = format!("a=b; {COOKIE}={secret}");
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        headers
    }

    /// The phones kept in `folder`, with the link's secret made there.
    fn kept_in(folder: &TempDir) -> Phones {
        let link = folder.join("phone-token");
        Phones::kept_in(
            secret::kept_at(&link).unwrap(),
            Some(link),
            Some(&folder.join("phone-sessions.json")),
            None,
        )
    }

    #[test]
    fn a_phone_is_let_in_by_a_secret_of_its_own_and_not_by_the_links() {
        let folder = TempDir::new();
        let phones = kept_in(&folder);
        let link = secret::kept_at(&folder.join("phone-token")).unwrap();

        assert!(phones.pair("guess").is_none());
        let one = phones.pair(link.told()).expect("the link pairs a phone");
        let other = phones.pair(link.told()).expect("and another, soon after");

        assert_ne!(one, other);
        assert_ne!(one, link);
        assert!(phones.paired(&cookie(one.told())));
        assert!(phones.paired(&cookie(other.told())));
        assert!(
            !phones.paired(&cookie(link.told())),
            "the link's secret is no cookie"
        );
        assert!(
            phones.pair(one.told()).is_none(),
            "a cookie's secret pairs no phone"
        );
        let kept = std::fs::read_to_string(folder.join("phone-sessions.json")).unwrap();
        assert!(
            !kept.contains(one.told()) && !kept.contains(other.told()),
            "the file holds no phone's secret: {kept}"
        );
        let mode = std::fs::metadata(folder.join("phone-sessions.json"))
            .unwrap()
            .permissions();
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
            0o600
        );

        // coxd starts again: the phones stay paired.
        let again = kept_in(&folder);
        assert!(again.paired(&cookie(one.told())));
    }

    #[test]
    fn a_link_that_paired_a_phone_pairs_more_only_for_a_while() {
        let folder = TempDir::new();
        let phones = kept_in(&folder);
        let file = folder.join("phone-token");
        let link = secret::kept_at(&file).unwrap();
        let start = Instant::now();

        assert!(phones.pair_at(link.told(), start).is_some());

        let next = secret::kept_at(&file).unwrap();
        assert_ne!(next, link, "the settings show another link from then on");
        let soon = start + Duration::from_mins(9);
        assert!(
            phones.pair_at(link.told(), soon).is_some(),
            "the Home Screen's page pairs with the same link"
        );
        assert!(
            phones
                .pair_at(link.told(), start + LINK_PAIRS_FOR)
                .is_none()
        );
        assert!(
            phones
                .pair_at(next.told(), start + LINK_PAIRS_FOR)
                .is_some()
        );

        // coxd starts again: the link that was used pairs nothing.
        let again = kept_in(&folder);
        assert!(again.pair_at(next.told(), start).is_none());
        assert!(again.pair_at(link.told(), start).is_none());
    }

    #[test]
    fn each_link_that_paired_a_phone_pairs_more_for_its_own_while() {
        let folder = TempDir::new();
        let phones = kept_in(&folder);
        let file = folder.join("phone-token");
        let first = secret::kept_at(&file).unwrap();
        let start = Instant::now();
        assert!(phones.pair_at(first.told(), start).is_some());
        let second = secret::kept_at(&file).unwrap();
        let later = start + Duration::from_mins(5);

        assert!(phones.pair_at(second.told(), later).is_some());

        assert!(phones.pair_at(first.told(), later).is_some());
        let first_over = start + LINK_PAIRS_FOR;
        assert!(phones.pair_at(first.told(), first_over).is_none());
        assert!(phones.pair_at(second.told(), first_over).is_some());
    }

    #[test]
    fn phones_unpaired_while_no_page_was_told_are_let_in_by_none() {
        let folder = TempDir::new();
        let file = folder.join("phone-token");
        let phones = kept_in(&folder);
        let link = secret::kept_at(&file).unwrap();
        let phone = phones.pair(link.told()).unwrap();
        let next = secret::kept_at(&file).unwrap();

        // As coxd unpairs every phone while it serves no page.
        keep_at(&folder.join("phone-sessions.json"), &[]).unwrap();
        let after = secret::renewed_at(&file).unwrap();

        assert!(!kept_in(&folder).paired(&cookie(phone.told())));
        assert!(
            !phones.paired(&cookie(phone.told())),
            "nor by a page that was being made meanwhile"
        );
        assert!(phones.pair(link.told()).is_none());
        assert!(phones.pair(next.told()).is_none());
        let again = phones.pair(after.told()).expect("the new link pairs");
        assert!(phones.paired(&cookie(again.told())));
    }

    #[test]
    fn a_phone_stays_paired_as_long_as_its_cookie_lasts_and_the_oldest_make_room() {
        let mut paired = Paired::open(None, 0);
        let first = Secret::new().unwrap();
        paired.add(&first, 1000);

        assert!(paired.holds(first.told(), 1000 + PAIRED_FOR - 1));
        assert!(!paired.holds(first.told(), 1000 + PAIRED_FOR));

        for _ in 0..PHONES_AT_MOST {
            paired.add(&Secret::new().unwrap(), 2000);
        }
        assert_eq!(paired.phones.len(), PHONES_AT_MOST);
        assert!(!paired.holds(first.told(), 2000));
    }

    #[test]
    fn unpairing_forgets_every_phone_and_the_link() {
        let folder = TempDir::new();
        let phones = kept_in(&folder);
        let file = folder.join("phone-token");
        let link = secret::kept_at(&file).unwrap();
        let phone = phones.pair(link.told()).unwrap();

        // As coxd does, having made the link's secret again.
        let after = secret::renewed_at(&file).unwrap();
        phones.unpaired(after.told().to_owned());

        assert!(!phones.paired(&cookie(phone.told())));
        assert!(
            phones.pair(link.told()).is_none(),
            "though it paired just now"
        );
        assert!(!kept_in(&folder).paired(&cookie(phone.told())));
        assert!(phones.pair(after.told()).is_some());
    }

    #[test]
    fn a_file_of_phones_that_does_not_read_pairs_none() {
        let folder = TempDir::new();
        std::fs::write(folder.join("phone-sessions.json"), "{").unwrap();

        let phones = kept_in(&folder);

        assert!(!phones.paired(&cookie("")));
        let link = secret::kept_at(&folder.join("phone-token")).unwrap();
        let phone = phones.pair(link.told()).unwrap();
        assert!(kept_in(&folder).paired(&cookie(phone.told())));
    }
}
