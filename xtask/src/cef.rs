//! The CEF a release is built with. cef-dll-sys's build downloads CEF
//! itself, and holds the archive against a SHA-1 that the server it
//! comes from gives, so whoever can change the one can change the other.
//! For a release, xtask downloads the archive first, takes it only when
//! it has the SHA-256 kept here, and names it to that build in
//! `CEF_PATH`.

use std::path::{Path, PathBuf};
use std::{fs, io};

use anyhow::{Context, bail, ensure};
use download_cef::{CefIndex, OsAndArch};
use sha2::{Digest, Sha256};

/// The CEF these archives are of: the one the `cef-dll-sys` of
/// `Cargo.lock` is built for.
const VERSION: &str = "152.0.6";

/// The SHA-256 of the minimal distribution of CEF [`VERSION`] for each
/// target Cox is built for. After a change of [`VERSION`], take them from
/// `shasum -a 256` of the archives, downloaded where no release is built.
const ARCHIVES: &[(&str, &str)] = &[
    (
        "aarch64-apple-darwin",
        "b0f277f1025dcedd690f59dfe3d1ec5e2f7f90564d0e5de997e6fc3c1febfa48",
    ),
    (
        "x86_64-apple-darwin",
        "a31e10da6eba49da1b29fd0266d784f489839f27a644ed86275fe1dabf8c300d",
    ),
    (
        "x86_64-unknown-linux-gnu",
        "daf8c2b6e63787d6a91d666205a8a4521419937eabaf47723738c86aea7135bd",
    ),
    (
        "aarch64-unknown-linux-gnu",
        "6a2448eccce01ab2495131f754a1c75a49333aa1678a95cb794dfe166cc477d2",
    ),
];

/// The file in a distribution that says which archive it was unpacked
/// from, written last: one without it is unpacked again.
const CHECKED: &str = "cox-checked.sha256";

/// The folder to name in `CEF_PATH` for a build of the workspace in
/// `root` on this machine, under `target_dir`, with the CEF of the
/// archive kept here unpacked in it: downloaded, unless an earlier build
/// left it.
pub fn checked(root: &Path, target_dir: &Path) -> anyhow::Result<PathBuf> {
    // With another CEF asked for, cef-dll-sys's build would find none
    // under `CEF_PATH` and download its own.
    check_version(root)?;
    let target = download_cef::DEFAULT_TARGET;
    let sha256 = kept(target)?;
    let cef_path = target_dir.join("cef");
    // Where cef-dll-sys's build looks under `CEF_PATH`.
    let versioned = cef_path.join(VERSION);
    let distribution = versioned.join(OsAndArch::try_from(target)?.to_string());
    let checked = distribution.join(CHECKED);
    if fs::read_to_string(&checked).is_ok_and(|of| of == sha256) {
        return Ok(cef_path);
    }
    // All of what a build that was stopped left, which unpacking would
    // not replace.
    if versioned.exists() {
        fs::remove_dir_all(&versioned)?;
    }
    let url = download_cef::default_download_url();
    println!("Downloading CEF {VERSION} for {target} from {url}");
    let index = CefIndex::download_from(&url).context("cannot read the list of CEF's builds")?;
    let version = index.platform(target)?.version(VERSION)?;
    let archive = version
        .download_archive_from(&url, &versioned, false)
        .context("cannot download CEF")?;
    check(&archive, sha256)?;
    let unpacked = download_cef::extract_target_archive(target, &archive, &versioned, false)?;
    version.write_archive_json(&unpacked)?;
    fs::remove_file(&archive)?;
    fs::write(checked, sha256)?;
    Ok(cef_path)
}

/// The SHA-256 kept for the archive of `target`.
fn kept(target: &str) -> anyhow::Result<&'static str> {
    ARCHIVES
        .iter()
        .find(|(of, _)| *of == target)
        .map(|(_, sha256)| *sha256)
        .with_context(|| format!("no SHA-256 is kept for the CEF of {target}"))
}

/// Checks that the file at `archive` has the SHA-256 `sha256`.
fn check(archive: &Path, sha256: &str) -> anyhow::Result<()> {
    let mut hasher = Sha256::new();
    io::copy(&mut fs::File::open(archive)?, &mut hasher)?;
    let found = format!("{:x}", hasher.finalize());
    if found != sha256 {
        bail!(
            "the SHA-256 of {} is {found}, not {sha256} as xtask/src/cef.rs keeps it: \
             the archive is not the one Cox was built with before",
            archive.display()
        );
    }
    Ok(())
}

/// Checks that the archives kept are of the CEF that the workspace's
/// `Cargo.lock`, in `root`, builds with.
fn check_version(root: &Path) -> anyhow::Result<()> {
    let lock = fs::read_to_string(root.join("Cargo.lock"))?;
    let built = lock
        .split_once("name = \"cef-dll-sys\"\nversion = \"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(version, _)| version)
        .context("Cargo.lock names cef-dll-sys")?;
    ensure!(
        built.ends_with(&format!("+{VERSION}")),
        "cef-dll-sys {built} is not built for CEF {VERSION}, whose archives xtask/src/cef.rs \
         keeps the SHA-256 of: change VERSION and ARCHIVES there"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use xshell::Shell;

    use super::{ARCHIVES, check, check_version, kept};

    #[test]
    fn an_archive_of_the_sha256_kept_is_taken_and_another_is_refused() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        let archive = folder.path().join("cef.tar.bz2");
        fs::write(&archive, "abc").unwrap();
        check(
            &archive,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .unwrap();

        fs::write(&archive, "abd").unwrap();
        let refused = check(
            &archive,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .unwrap_err()
        .to_string();
        assert!(
            refused.contains("a52d159f262b2c6ddb724a61840befc36eb30c88877a4030b65cbe86298449c9"),
            "{refused}"
        );
    }

    #[test]
    fn every_target_cox_is_built_for_has_a_sha256() {
        for target in [
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
        ] {
            let sha256 = kept(target).unwrap();
            assert_eq!(sha256.len(), 64, "{target}");
            assert!(sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }
        assert_eq!(ARCHIVES.len(), 4);
        assert!(kept("x86_64-pc-windows-msvc").is_err());
    }

    #[test]
    fn the_archives_are_of_the_cef_the_workspace_builds_with() {
        check_version(&crate::workspace_root()).unwrap();
    }

    #[test]
    fn a_workspace_built_with_another_cef_is_refused() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        fs::write(
            folder.path().join("Cargo.lock"),
            "[[package]]\nname = \"cef-dll-sys\"\nversion = \"153.0.0+153.0.1\"\n",
        )
        .unwrap();
        let refused = check_version(folder.path()).unwrap_err().to_string();
        assert!(refused.contains("153.0.0+153.0.1"), "{refused}");
    }
}
