//! The licenses a Cox that is handed on carries: its own, and those of
//! what it is built from and holds.

use std::fs;
use std::path::Path;

use anyhow::{Context, bail};
use xshell::{Shell, cmd};

/// Where the text of a license comes from.
#[derive(Clone, Copy)]
enum Source {
    /// The workspace's `LICENSE`.
    Cox,
    /// CEF's own license, kept here: its distribution does not hold it.
    Cef,
    /// `CREDITS.html` of the CEF distribution, which lists what Chromium
    /// is built from.
    Chromium,
    /// What cargo-about lists of the crates.
    Crates,
}

/// Every file of licenses the app carries, by its name there. What the
/// app holds of another's work gets a line here.
const LICENSES: &[(&str, Source)] = &[
    ("Cox-LICENSE.txt", Source::Cox),
    ("CEF-LICENSE.txt", Source::Cef),
    ("Chromium-CREDITS.html", Source::Chromium),
    ("Rust-crates-LICENSES.txt", Source::Crates),
];

const CEF: &str = include_str!("../licenses/CEF.txt");

/// Writes the licenses of the crates Cox is built from, of the workspace
/// at `root`, to `out`. It fails when a crate's license cannot be listed,
/// or is not one `about.toml` accepts.
pub fn generate_crates(sh: &Shell, root: &Path, out: &Path) -> anyhow::Result<()> {
    let workspace = root.join("Cargo.toml");
    let config = root.join("about.toml");
    let manifest = root.join("crates/cox/Cargo.toml");
    let template = root.join("about.hbs");
    // `--frozen` keeps cargo-about from asking GitHub for each crate's
    // license, and needs every package of Cargo.lock downloaded.
    cmd!(sh, "cargo fetch --locked --manifest-path {workspace}").run()?;
    cmd!(
        sh,
        "cargo about generate -c {config} -m {manifest} --frozen --fail -o {out} {template}"
    )
    .run()
    .context("cargo-about failed; if it is not installed, run `cargo xtask setup`")
}

/// Puts every file of [`LICENSES`] in `folder`, for the workspace at
/// `root` and the CEF distribution in `cef_dir`.
pub fn put(sh: &Shell, root: &Path, cef_dir: &Path, folder: &Path) -> anyhow::Result<()> {
    put_with(root, cef_dir, folder, |out| generate_crates(sh, root, out))
}

/// As [`put`], with `crates` writing the crates' licenses to the path it
/// is given. It refuses a folder that ends up without a file of
/// [`LICENSES`], or with an empty one.
fn put_with(
    root: &Path,
    cef_dir: &Path,
    folder: &Path,
    crates: impl Fn(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    fs::create_dir_all(folder)?;
    for (name, source) in LICENSES {
        let file = folder.join(name);
        match source {
            Source::Cox => {
                fs::copy(root.join("LICENSE"), &file).context("the workspace has no LICENSE")?;
            }
            Source::Cef => fs::write(&file, CEF)?,
            Source::Chromium => {
                fs::copy(cef_dir.join("CREDITS.html"), &file)
                    .with_context(|| format!("{} has no CREDITS.html", cef_dir.display()))?;
            }
            Source::Crates => crates(&file)?,
        }
    }
    for (name, _) in LICENSES {
        let length = fs::metadata(folder.join(name)).map_or(0, |file| file.len());
        if length == 0 {
            bail!("the licenses have no {name}, or an empty one");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use xshell::Shell;

    use super::{CEF, put_with};

    /// A workspace and a CEF distribution in `folder`, each with what
    /// `put_with` reads of it.
    fn sources(folder: &Path) {
        fs::create_dir_all(folder.join("root")).unwrap();
        fs::create_dir_all(folder.join("cef")).unwrap();
        fs::write(folder.join("root/LICENSE"), "Cox's license").unwrap();
        fs::write(folder.join("cef/CREDITS.html"), "<p>Chromium's credits</p>").unwrap();
    }

    fn put(folder: &Path, crates: &str) -> anyhow::Result<()> {
        put_with(
            &folder.join("root"),
            &folder.join("cef"),
            &folder.join("licenses"),
            |out| Ok(fs::write(out, crates)?),
        )
    }

    #[test]
    fn the_licenses_of_cox_cef_chromium_and_the_crates_are_put() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        sources(folder.path());

        put(folder.path(), "the crates' licenses").unwrap();

        let read = |name: &str| fs::read_to_string(folder.path().join("licenses").join(name));
        assert_eq!(read("Cox-LICENSE.txt").unwrap(), "Cox's license");
        assert_eq!(read("CEF-LICENSE.txt").unwrap(), CEF);
        assert_eq!(
            read("Chromium-CREDITS.html").unwrap(),
            "<p>Chromium's credits</p>"
        );
        assert_eq!(
            read("Rust-crates-LICENSES.txt").unwrap(),
            "the crates' licenses"
        );
    }

    #[test]
    fn a_cef_without_its_credits_is_refused() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        sources(folder.path());
        fs::remove_file(folder.path().join("cef/CREDITS.html")).unwrap();

        let put = put(folder.path(), "the crates' licenses");

        let error = format!("{:#}", put.unwrap_err());
        assert!(error.contains("CREDITS.html"), "{error}");
    }

    #[test]
    fn an_empty_list_of_the_crates_licenses_is_refused() {
        let sh = Shell::new().unwrap();
        let folder = sh.create_temp_dir().unwrap();
        sources(folder.path());

        let put = put(folder.path(), "");

        let error = format!("{:#}", put.unwrap_err());
        assert!(error.contains("Rust-crates-LICENSES.txt"), "{error}");
    }
}
