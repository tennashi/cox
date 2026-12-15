//! The files a check writes: each whole, by a rename over the one
//! before, and not at all when its text would not change, so that a
//! check run again touches nothing; and the lock that keeps two checks
//! from reading one evidence file and each writing its own records over
//! the other's.

use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many files this process began to write.
static WRITTEN: AtomicU64 = AtomicU64::new(0);

/// The lock on a folder of contracts, held until it is dropped, or the
/// process ends.
pub(super) struct Lock(#[expect(dead_code, reason = "held, to be let go when dropped")] File);

/// Waits for the lock on `folder`, which is there, and takes it.
pub(super) fn lock(folder: &Path) -> std::io::Result<Lock> {
    let file = File::open(folder)?;
    file.lock()?;
    Ok(Lock(file))
}

/// Makes `text` the text of `file`, in a folder that is made if it is
/// not there, and answers whether the file changed: one that says `text`
/// already is left as it is, its time too.
pub(super) fn file(file: &Path, text: &str) -> std::io::Result<bool> {
    if std::fs::read(file).is_ok_and(|before| before == text.as_bytes()) {
        return Ok(false);
    }
    let folder = file.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    // No name a trace's file or a contract's has, should it be left; and
    // one of its own for each writing, of this process and of others.
    let nth = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let beside = folder.join(format!(".{name}.{}-{nth}.tmp", std::process::id()));
    let written = File::create(&beside).and_then(|mut new| {
        new.write_all(text.as_bytes())?;
        new.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&beside, file));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    renamed.map(|()| true)
}
