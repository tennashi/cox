//! Git, run as a test's: apart from the human's own settings, and from a
//! repository the environment names, as when the tests run in a hook.

use std::path::Path;

/// Runs Git with `args` in `folder`, as a test's, and answers what it
/// printed; the test fails unless it succeeds.
pub fn git(folder: &Path, args: &[&str]) -> String {
    let ran = cox_git::git::command()
        .arg("-C")
        .arg(folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "git {args:?} in {}: {ran:?}",
        folder.display()
    );
    String::from_utf8_lossy(&ran.stdout).into_owned()
}
