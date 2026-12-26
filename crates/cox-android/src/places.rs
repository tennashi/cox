//! Where the human said the Android SDK and the virtual devices are, as
//! Cox's settings keep it, and what names each folder Cox finds of them.
//!
//! This crate reads no settings: whoever asks it for the emulator, `adb`
//! or the devices hands it the [`Places`] the settings name, beside the
//! environment's variables, which come before them.

use std::fmt;
use std::path::PathBuf;

/// The folders the settings name, each unless they name none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// The Android SDK, as `ANDROID_HOME` would name it.
    pub sdk: Option<PathBuf>,
    /// The AVDs' folder, as `ANDROID_AVD_HOME` would name it.
    pub avd: Option<PathBuf>,
}

/// What names a folder Cox finds an SDK or the virtual devices in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A variable of the environment, by its name, as `ANDROID_HOME`.
    Variable(&'static str),
    /// The settings: the human chose it.
    Chosen,
    /// Nothing: it is where Android Studio puts it.
    Default,
    /// Nothing: it is where Homebrew puts the command-line tools.
    Homebrew,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Variable(name) => name,
            Self::Chosen => "Chosen",
            Self::Default => "Default",
            Self::Homebrew => "Homebrew",
        })
    }
}
