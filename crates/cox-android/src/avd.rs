//! The virtual devices (AVDs) the emulator runs, as Android Studio's
//! Device Manager keeps them: each is `<name>.ini` in the AVDs' folder,
//! which names the folder of the device, `<name>.avd`, whose `config.ini`
//! says what it is. Cox lists them and says what each is; making one,
//! changing it, deleting it, and the system images they run, are left to
//! Android Studio.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::places::{Places, Source};

/// A virtual device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avd {
    /// Its name, as `emulator -avd` takes it.
    pub name: String,
    /// The name the human gave it, or its name.
    pub title: String,
    /// The phone it is made as, as `pixel_9`, if it says.
    pub model: Option<String>,
    /// The Android API level it runs, as `35`, if it says.
    pub api: Option<String>,
    /// The size of its display, in its own pixels, if it says.
    pub display: Option<(u32, u32)>,
    /// Its folder.
    pub folder: PathBuf,
}

/// The AVDs' folder: the first of those `env`, the environment's
/// variables, and `places` lead to.
#[must_use]
pub fn home(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Option<PathBuf> {
    let first = homes(env, places).into_iter().next();
    first.map(|(_, folder)| folder)
}

/// The folders the AVDs may be in, the one they are read from first,
/// each with what names it: `ANDROID_AVD_HOME`, as the SDK's tools find
/// it, then `avd` in `ANDROID_EMULATOR_HOME` and in `ANDROID_USER_HOME`,
/// then the settings' ([`Places::avd`]), then `~/.android/avd`.
fn homes(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Vec<(Source, PathBuf)> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    let named = |name: &'static str, within: &str| {
        let folder = PathBuf::from(set(name)?);
        Some((Source::Variable(name), folder.join(within)))
    };
    let home = set("HOME").map(|home| PathBuf::from(home).join(".android/avd"));
    [
        named("ANDROID_AVD_HOME", ""),
        named("ANDROID_EMULATOR_HOME", "avd"),
        named("ANDROID_USER_HOME", "avd"),
        places.avd.clone().map(|folder| (Source::Chosen, folder)),
        home.map(|folder| (Source::Default, folder)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The AVDs' folder to tell the emulator Cox starts of, as its
/// `ANDROID_AVD_HOME`: the one the settings name, while Cox reads the
/// devices there, since the emulator reads no settings. With none, its
/// own environment leads it to the folder Cox reads.
#[must_use]
pub fn for_emulator(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Option<PathBuf> {
    match homes(env, places).into_iter().next() {
        Some((Source::Chosen, folder)) => Some(folder),
        _ => None,
    }
}

/// A folder the AVDs may be in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    /// What names it.
    pub source: Source,
    pub folder: PathBuf,
    /// The virtual devices in it, by name.
    pub avds: Vec<Avd>,
}

/// The folders the AVDs may be in, of those `env` and `places` lead to,
/// each once: first the one Cox reads them from (see [`home`]), there or
/// not, then the others that are there.
#[must_use]
pub fn found(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Vec<Home> {
    let mut found: Vec<Home> = Vec::new();
    for (source, folder) in homes(env, places) {
        let listed = found.iter().any(|home| home.folder == folder);
        if !listed && (found.is_empty() || folder.is_dir()) {
            found.push(Home {
                source,
                avds: in_folder(&folder),
                folder,
            });
        }
    }
    found
}

/// The virtual devices in the AVDs' folder, by name.
#[must_use]
pub fn all(env: impl Fn(&str) -> Option<OsString>, places: &Places) -> Vec<Avd> {
    home(env, places).map_or_default(|home| in_folder(&home))
}

/// The virtual devices in `home`, by name.
#[must_use]
pub fn in_folder(home: &Path) -> Vec<Avd> {
    let Ok(entries) = std::fs::read_dir(home) else {
        return Vec::new();
    };
    let mut avds: Vec<Avd> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.strip_suffix(".ini")?.to_owned();
            let ini = std::fs::read_to_string(&path).ok()?;
            Some(read(name, home, &ini))
        })
        .collect();
    avds.sort_by(|a, b| a.name.cmp(&b.name));
    avds
}

/// The device `name`, whose `<name>.ini` in `home` says `ini`.
fn read(name: String, home: &Path, ini: &str) -> Avd {
    let folder = value(ini, "path")
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .or_else(|| value(ini, "path.rel").map(|relative| home.join("..").join(relative)))
        .unwrap_or_else(|| home.join(format!("{name}.avd")));
    let config = std::fs::read_to_string(folder.join("config.ini")).unwrap_or_default();
    let api = value(ini, "target")
        .or_else(|| value(&config, "image.sysdir.1"))
        .and_then(api_of);
    let display = value(&config, "hw.lcd.width")
        .zip(value(&config, "hw.lcd.height"))
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    Avd {
        title: value(&config, "avd.ini.displayname").map_or_else(|| name.clone(), str::to_owned),
        model: value(&config, "hw.device.name").map(str::to_owned),
        api,
        display,
        folder,
        name,
    }
}

/// The value of `key` in `ini`, a `key=value` a line.
pub(crate) fn value<'a>(ini: &'a str, key: &str) -> Option<&'a str> {
    ini.lines()
        .find_map(|line| {
            let (found, value) = line.split_once('=')?;
            (found.trim() == key).then(|| value.trim())
        })
        .filter(|value| !value.is_empty())
}

/// The API level in `android-35`, or a path with it, as
/// `system-images/android-35/google_apis/arm64-v8a/`.
fn api_of(text: &str) -> Option<String> {
    text.split(['/', '\\'])
        .find_map(|part| part.strip_prefix("android-"))
        .map(str::to_owned)
}

/// Writes a device `name` in `home`, as Android Studio would, with
/// `config`, for `cox-fake-emulator` and the tests to have one.
///
/// # Errors
///
/// When its files cannot be written.
pub fn write(home: &Path, name: &str, config: &str) -> std::io::Result<PathBuf> {
    let folder = home.join(format!("{name}.avd"));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("config.ini"), config)?;
    std::fs::write(
        home.join(format!("{name}.ini")),
        format!(
            "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{name}.avd\n",
            folder.display()
        ),
    )?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env;
    use crate::scratch::Scratch;

    #[test]
    fn says_what_each_device_is() {
        let scratch = Scratch::new("avd-says");
        let home = scratch.path();
        let folder = write(
            home,
            "oes-handy",
            "avd.ini.displayname=OES Handy\nhw.device.name=pixel_9\n\
             image.sysdir.1=system-images/android-35/google_apis/arm64-v8a/\n\
             hw.lcd.width=1080\nhw.lcd.height=2424\n",
        )
        .unwrap();
        assert_eq!(
            in_folder(home),
            [Avd {
                name: "oes-handy".into(),
                title: "OES Handy".into(),
                model: Some("pixel_9".into()),
                api: Some("35".into()),
                display: Some((1080, 2424)),
                folder,
            }]
        );
    }

    #[test]
    fn a_device_that_says_nothing_is_titled_by_its_name() {
        let scratch = Scratch::new("avd-bare");
        let folder = write(scratch.path(), "bare", "").unwrap();
        assert_eq!(
            in_folder(scratch.path()),
            [Avd {
                name: "bare".into(),
                title: "bare".into(),
                model: None,
                api: None,
                display: None,
                folder,
            }]
        );
    }

    #[test]
    fn devices_come_by_name() {
        let scratch = Scratch::new("avd-by-name");
        for name in ["zeta", "alpha", "mid"] {
            write(scratch.path(), name, "").unwrap();
        }
        let names: Vec<String> = in_folder(scratch.path())
            .into_iter()
            .map(|avd| avd.name)
            .collect();
        assert_eq!(names, ["alpha", "mid", "zeta"]);
    }

    #[test]
    fn a_folder_that_is_not_there_has_no_devices() {
        let scratch = Scratch::new("avd-missing");
        assert_eq!(in_folder(&scratch.path().join("missing")), []);
    }

    #[test]
    fn the_api_level_of_the_target_comes_before_the_images() {
        let scratch = Scratch::new("avd-target");
        let home = scratch.path();
        let folder = write(
            home,
            "targeted",
            "image.sysdir.1=system-images/android-34/google_apis/arm64-v8a/\n",
        )
        .unwrap();
        std::fs::write(
            home.join("targeted.ini"),
            format!("path={}\ntarget=android-36\n", folder.display()),
        )
        .unwrap();
        assert_eq!(in_folder(home)[0].api.as_deref(), Some("36"));
    }

    #[test]
    fn the_api_level_is_read_from_the_image_with_its_minor_version() {
        let scratch = Scratch::new("avd-image");
        write(
            scratch.path(),
            "minor",
            "image.sysdir.1=system-images/android-36.1/google_apis_playstore/arm64-v8a/\n",
        )
        .unwrap();
        assert_eq!(in_folder(scratch.path())[0].api.as_deref(), Some("36.1"));
    }

    #[test]
    fn an_image_with_no_api_level_says_none() {
        let scratch = Scratch::new("avd-no-api");
        write(scratch.path(), "odd", "image.sysdir.1=google_apis/\n").unwrap();
        assert_eq!(in_folder(scratch.path())[0].api, None);
    }

    #[test]
    fn a_device_whose_path_is_gone_is_found_by_its_relative_path() {
        let scratch = Scratch::new("avd-relative");
        let home = scratch.path().join("avd");
        write(&home, "moved", "hw.lcd.width=1\nhw.lcd.height=2\n").unwrap();
        std::fs::write(
            home.join("moved.ini"),
            "path=/gone/moved.avd\npath.rel=avd/moved.avd\n",
        )
        .unwrap();
        let found = &in_folder(&home)[0];
        assert_eq!(found.folder, home.join("..").join("avd/moved.avd"));
        assert_eq!(found.display, Some((1, 2)), "its config is read there");
    }

    /// The settings naming the AVDs' folder `folder`.
    fn chosen(folder: &str) -> Places {
        Places {
            sdk: None,
            avd: Some(PathBuf::from(folder)),
        }
    }

    #[test]
    fn android_avd_home_comes_first() {
        let found = home(
            env(&[
                ("ANDROID_AVD_HOME", Path::new("/avds")),
                ("ANDROID_EMULATOR_HOME", Path::new("/emulator")),
                ("ANDROID_USER_HOME", Path::new("/user")),
                ("HOME", Path::new("/home")),
            ]),
            &chosen("/set"),
        );
        assert_eq!(found, Some(PathBuf::from("/avds")));
    }

    #[test]
    fn android_emulator_home_comes_before_android_user_home() {
        let found = home(
            env(&[
                ("ANDROID_AVD_HOME", Path::new("")),
                ("ANDROID_EMULATOR_HOME", Path::new("/emulator")),
                ("ANDROID_USER_HOME", Path::new("/user")),
                ("HOME", Path::new("/home")),
            ]),
            &chosen("/set"),
        );
        assert_eq!(found, Some(PathBuf::from("/emulator/avd")));
    }

    #[test]
    fn android_user_home_comes_before_the_settings_and_home() {
        let found = home(
            env(&[
                ("ANDROID_USER_HOME", Path::new("/user")),
                ("HOME", Path::new("/home")),
            ]),
            &chosen("/set"),
        );
        assert_eq!(found, Some(PathBuf::from("/user/avd")));
    }

    #[test]
    fn the_folder_the_settings_name_comes_before_home() {
        let with_home = [("HOME", Path::new("/home"))];
        assert_eq!(home(env(&with_home), &chosen("/set")), Some("/set".into()));
        assert_eq!(home(env(&[]), &chosen("/set")), Some("/set".into()));
    }

    #[test]
    fn with_no_android_variable_or_setting_the_devices_are_in_home() {
        let found = home(env(&[("HOME", Path::new("/home"))]), &Places::default());
        assert_eq!(found, Some(PathBuf::from("/home/.android/avd")));
        assert_eq!(home(env(&[]), &Places::default()), None);
    }

    #[test]
    fn the_emulator_is_told_of_the_folder_only_the_settings_name() {
        let with_home = [("HOME", Path::new("/home"))];
        let told = for_emulator(env(&with_home), &chosen("/set"));
        assert_eq!(told, Some("/set".into()));
        assert_eq!(for_emulator(env(&with_home), &Places::default()), None);
        let with_variable = [("ANDROID_USER_HOME", Path::new("/user"))];
        assert_eq!(for_emulator(env(&with_variable), &chosen("/set")), None);
    }

    #[test]
    fn every_folder_there_is_found_once_with_its_devices_the_one_read_first() {
        let scratch = Scratch::new("avd-found");
        let (set, home) = (scratch.path().join("set"), scratch.path().join("home"));
        let default = home.join(".android/avd");
        write(&set, "work", "").unwrap();
        write(&default, "alpha", "").unwrap();
        write(&default, "beta", "").unwrap();
        let places = Places {
            sdk: None,
            avd: Some(set.clone()),
        };
        let listed = |homes: &[Home]| -> Vec<(Source, PathBuf, usize)> {
            let listed = homes
                .iter()
                .map(|home| (home.source, home.folder.clone(), home.avds.len()));
            listed.collect()
        };

        let homes = found(env(&[("HOME", &home)]), &places);
        assert_eq!(
            listed(&homes),
            [
                (Source::Chosen, set.clone(), 1),
                (Source::Default, default.clone(), 2)
            ]
        );
        assert_eq!(homes[0].avds[0].name, "work");

        // The one a variable names is read though it is not there, and
        // one that names the default's folder names it once.
        let gone = scratch.path().join("gone");
        let homes = found(
            env(&[
                ("ANDROID_AVD_HOME", &gone),
                ("ANDROID_USER_HOME", &home.join(".android")),
                ("HOME", &home),
            ]),
            &places,
        );
        assert_eq!(
            listed(&homes),
            [
                (Source::Variable("ANDROID_AVD_HOME"), gone, 0),
                (Source::Variable("ANDROID_USER_HOME"), default, 2),
                (Source::Chosen, set, 1),
            ]
        );
    }
}
