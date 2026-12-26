//! The Android SDK's programs: where its emulator and `adb` are, and
//! every SDK this machine has, for the human to choose among.
//!
//! An SDK is looked for where `ANDROID_HOME` names one, then
//! `ANDROID_SDK_ROOT`, then the settings ([`Places::sdk`]), then where
//! Android Studio puts it. The emulator is that of the first of them
//! that has one, and so is `adb`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::places::{Places, Source};

/// Where Homebrew puts the SDK's command-line tools, which Cox lists as
/// SDKs to choose, and looks in only once one is chosen.
pub const HOMEBREW: [&str; 2] = [
    "/opt/homebrew/share/android-commandlinetools",
    "/usr/local/share/android-commandlinetools",
];

/// The emulator's program: `emulator/emulator` in the first SDK that has
/// it, of those `env`, the environment's variables, and `places` lead to.
#[must_use]
pub fn emulator(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Option<PathBuf> {
    roots(env, places)
        .into_iter()
        .map(|(_, root)| emulator_in(&root))
        .find(|program| program.is_file())
}

/// `adb`: `platform-tools/adb` in the first SDK that has it, found as
/// [`emulator`] finds the emulator's.
#[must_use]
pub fn adb(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Option<PathBuf> {
    roots(env, places)
        .into_iter()
        .map(|(_, root)| adb_in(&root))
        .find(|program| program.is_file())
}

fn emulator_in(root: &Path) -> PathBuf {
    root.join("emulator").join("emulator")
}

fn adb_in(root: &Path) -> PathBuf {
    root.join("platform-tools").join("adb")
}

/// The SDKs Cox looks in, in the order it does, each with what names it.
fn roots(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Vec<(Source, PathBuf)> {
    let mut roots: Vec<(Source, PathBuf)> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(|name| {
            let root = env(name).filter(|root| !root.is_empty())?;
            Some((Source::Variable(name), PathBuf::from(root)))
        })
        .collect();
    roots.extend(places.sdk.clone().map(|root| (Source::Chosen, root)));
    if let Some(home) = env("HOME").map(PathBuf::from) {
        let studio = if cfg!(target_os = "macos") {
            home.join("Library/Android/sdk")
        } else {
            home.join("Android/Sdk")
        };
        roots.push((Source::Default, studio));
    }
    roots
}

/// A program of an SDK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    /// Its version, as the `source.properties` beside it says, as
    /// `36.2.12`, if it says.
    pub version: Option<String>,
}

impl Program {
    /// The program at `path`, if it is there, with the version the
    /// `source.properties` in its folder says, without running it.
    fn at(path: PathBuf) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        let properties = std::fs::read_to_string(path.with_file_name("source.properties"));
        let version = properties
            .ok()
            .and_then(|said| crate::avd::value(&said, "Pkg.Revision").map(str::to_owned));
        Some(Self { path, version })
    }
}

/// An SDK this machine has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sdk {
    /// What names it.
    pub source: Source,
    /// Its folder.
    pub root: PathBuf,
    /// Its emulator, if it has one.
    pub emulator: Option<Program>,
    /// Its `adb`, if it has one.
    pub adb: Option<Program>,
}

impl Sdk {
    /// The SDK in `root`, which `source` names.
    #[must_use]
    pub fn at(source: Source, root: PathBuf) -> Self {
        Self {
            source,
            emulator: Program::at(emulator_in(&root)),
            adb: Program::at(adb_in(&root)),
            root,
        }
    }
}

/// The SDKs this machine has, and the programs Cox runs of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sdks {
    /// Each SDK, once, those Cox looks in first, in the order it does.
    pub found: Vec<Sdk>,
    /// Which of them is in use: the first Cox looks in, if it looks in
    /// any. A program it lacks is the next one's that has it, so the
    /// programs that run may be another's.
    pub in_use: Option<usize>,
    /// The emulator Cox runs, as [`emulator`] finds it.
    pub emulator: Option<PathBuf>,
    /// The `adb` Cox runs, as [`adb`] finds it.
    pub adb: Option<PathBuf>,
}

/// Every SDK whose folder is there, of those `env` and `places` lead to,
/// then of `homebrew`, the folders Homebrew puts one in (see
/// [`HOMEBREW`]), with the programs Cox runs.
#[must_use]
pub fn found(
    env: impl Fn(&str) -> Option<OsString>,
    places: &Places,
    homebrew: &[PathBuf],
) -> Sdks {
    let looked_in = roots(&env, places);
    let in_use = looked_in.iter().any(|(_, root)| root.is_dir()).then_some(0);
    let brewed = homebrew.iter().map(|root| (Source::Homebrew, root.clone()));
    let mut found: Vec<Sdk> = Vec::new();
    for (source, root) in looked_in.into_iter().chain(brewed) {
        if root.is_dir() && found.iter().all(|sdk| sdk.root != root) {
            found.push(Sdk::at(source, root));
        }
    }
    Sdks {
        found,
        in_use,
        emulator: emulator(&env, places),
        adb: adb(&env, places),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env;
    use crate::scratch::Scratch;

    /// An SDK in `root`, with an emulator's program, which it gives.
    fn sdk(root: &Path) -> PathBuf {
        let program = root.join("emulator/emulator");
        std::fs::create_dir_all(root.join("emulator")).unwrap();
        std::fs::write(&program, "").unwrap();
        program
    }

    /// `adb` in the SDK in `root`, of `version`, which it gives.
    fn adb_of(root: &Path, version: &str) -> PathBuf {
        let program = root.join("platform-tools/adb");
        std::fs::create_dir_all(root.join("platform-tools")).unwrap();
        std::fs::write(&program, "").unwrap();
        std::fs::write(
            root.join("platform-tools/source.properties"),
            format!("Pkg.UserSrc=false\nPkg.Revision={version}\n"),
        )
        .unwrap();
        program
    }

    /// Where Android Studio puts the SDK, in `home`.
    fn studio_sdk(home: &Path) -> PathBuf {
        if cfg!(target_os = "macos") {
            home.join("Library/Android/sdk")
        } else {
            home.join("Android/Sdk")
        }
    }

    /// The settings naming the SDK in `root`.
    fn chosen(root: &Path) -> Places {
        Places {
            sdk: Some(root.to_owned()),
            avd: None,
        }
    }

    #[test]
    fn android_home_comes_before_android_sdk_root_and_android_studio() {
        let scratch = Scratch::new("sdk-android-home");
        let (named, root, home) = (
            scratch.path().join("named"),
            scratch.path().join("root"),
            scratch.path().join("home"),
        );
        let program = sdk(&named);
        sdk(&root);
        sdk(&studio_sdk(&home));
        let found = emulator(
            env(&[
                ("ANDROID_HOME", &named),
                ("ANDROID_SDK_ROOT", &root),
                ("HOME", &home),
            ]),
            &Places::default(),
        );
        assert_eq!(found, Some(program));
    }

    #[test]
    fn android_sdk_root_comes_before_android_studio() {
        let scratch = Scratch::new("sdk-sdk-root");
        let (root, home) = (scratch.path().join("root"), scratch.path().join("home"));
        let program = sdk(&root);
        sdk(&studio_sdk(&home));
        let found = emulator(
            env(&[("ANDROID_SDK_ROOT", &root), ("HOME", &home)]),
            &Places::default(),
        );
        assert_eq!(found, Some(program));
    }

    #[test]
    fn an_sdk_with_no_emulator_or_an_empty_variable_is_passed_over() {
        let scratch = Scratch::new("sdk-passed-over");
        let (bare, home) = (scratch.path().join("bare"), scratch.path().join("home"));
        std::fs::create_dir_all(&bare).unwrap();
        let program = sdk(&studio_sdk(&home));
        let found = emulator(
            env(&[
                ("ANDROID_HOME", &bare),
                ("ANDROID_SDK_ROOT", Path::new("")),
                ("HOME", &home),
            ]),
            &Places::default(),
        );
        assert_eq!(found, Some(program));
    }

    #[test]
    fn adb_is_in_the_sdks_platform_tools() {
        let scratch = Scratch::new("sdk-adb");
        let root = scratch.path().join("root");
        let program = adb_of(&root, "36.0.0");
        let found = adb(env(&[("ANDROID_HOME", &root)]), &Places::default());
        assert_eq!(found, Some(program));
    }

    #[test]
    fn no_sdk_has_no_emulator() {
        let scratch = Scratch::new("sdk-none");
        let found = emulator(env(&[("HOME", scratch.path())]), &Places::default());
        assert_eq!(found, None);
    }

    #[test]
    fn the_sdk_the_settings_name_comes_before_android_studio_and_after_the_variables() {
        let scratch = Scratch::new("sdk-chosen");
        let (named, set, home) = (
            scratch.path().join("named"),
            scratch.path().join("set"),
            scratch.path().join("home"),
        );
        let of_named = sdk(&named);
        let of_set = sdk(&set);
        let adb_of_set = adb_of(&set, "36.0.0");
        sdk(&studio_sdk(&home));
        adb_of(&studio_sdk(&home), "35.0.0");

        let none = [("HOME", home.as_path())];
        assert_eq!(emulator(env(&none), &chosen(&set)), Some(of_set));
        assert_eq!(adb(env(&none), &chosen(&set)), Some(adb_of_set.clone()));

        // The variable's SDK has no adb, so the settings' gives it.
        let variable = [("ANDROID_SDK_ROOT", named.as_path()), ("HOME", &home)];
        assert_eq!(emulator(env(&variable), &chosen(&set)), Some(of_named));
        assert_eq!(adb(env(&variable), &chosen(&set)), Some(adb_of_set));
    }

    #[test]
    fn every_sdk_there_is_found_once_with_its_versions_and_the_one_in_use() {
        let scratch = Scratch::new("sdk-found");
        let (set, home, brewed) = (
            scratch.path().join("set"),
            scratch.path().join("home"),
            scratch.path().join("brewed"),
        );
        let studio = studio_sdk(&home);
        let emulator = sdk(&studio);
        std::fs::write(
            studio.join("emulator/source.properties"),
            "Pkg.Desc=Android Emulator\nPkg.Revision=36.2.12\n",
        )
        .unwrap();
        let adb = adb_of(&studio, "36.0.0");
        let brewed_adb = adb_of(&brewed, "35.0.2");
        let homebrew = [brewed.clone(), scratch.path().join("gone")];

        // A variable that names the default SDK names it once, and one
        // that names no folder names nothing.
        let sdks = found(
            env(&[
                ("ANDROID_HOME", &scratch.path().join("missing")),
                ("ANDROID_SDK_ROOT", &studio),
                ("HOME", &home),
            ]),
            &chosen(&set),
            &homebrew,
        );
        let program = |path: &Path, version: &str| {
            Some(Program {
                path: path.to_owned(),
                version: Some(version.to_owned()),
            })
        };
        assert_eq!(
            sdks.found,
            [
                Sdk {
                    source: Source::Variable("ANDROID_SDK_ROOT"),
                    root: studio.clone(),
                    emulator: program(&emulator, "36.2.12"),
                    adb: program(&adb, "36.0.0"),
                },
                Sdk {
                    source: Source::Homebrew,
                    root: brewed.clone(),
                    emulator: None,
                    adb: program(&brewed_adb, "35.0.2"),
                },
            ]
        );
        assert_eq!((&sdks.emulator, &sdks.adb), (&Some(emulator), &Some(adb)));
        assert_eq!(sdks.in_use, Some(0));

        // Homebrew's is in use once the settings name it, and its adb
        // runs, but the emulator is still the default SDK's, as it has
        // none.
        let sdks = found(env(&[("HOME", &home)]), &chosen(&brewed), &homebrew);
        let sources: Vec<Source> = sdks.found.iter().map(|sdk| sdk.source).collect();
        assert_eq!(sources, [Source::Chosen, Source::Default]);
        assert_eq!(sdks.in_use, Some(0));
        assert_eq!(sdks.adb, Some(brewed_adb));
        assert_eq!(sdks.emulator, Some(studio.join("emulator/emulator")));

        // One Cox does not look in is listed, and not in use.
        let sdks = found(env(&[]), &Places::default(), &homebrew);
        assert_eq!(sdks.found[0].source, Source::Homebrew);
        assert_eq!(sdks.in_use, None);
    }

    #[test]
    fn a_program_with_no_properties_says_no_version_and_no_sdk_is_in_use_with_none_found() {
        let scratch = Scratch::new("sdk-no-version");
        let root = scratch.path().join("root");
        let emulator = sdk(&root);
        let sdks = found(env(&[("ANDROID_HOME", &root)]), &Places::default(), &[]);
        let program = Program {
            path: emulator,
            version: None,
        };
        assert_eq!(sdks.found[0].emulator, Some(program));
        assert_eq!(found(env(&[]), &Places::default(), &[]).in_use, None);
    }
}
