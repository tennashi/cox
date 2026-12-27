//! The Android SDK and the virtual devices of this machine, as the window
//! finds them: by the environment's variables, then by what the human
//! chose on the settings screen (see [`coxd::settings::Android`]), then
//! where Android Studio puts each (see [`cox_android::sdk`] and
//! [`cox_android::avd`]).
//!
//! The settings are read each time one is asked for, so that what the
//! human chooses holds for the next device started, without Cox starting
//! again. The devices' tabs, the agents' tools and the settings' Android
//! pane all ask here, so that the pane shows what runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;

use cox_android::avd::{self, Avd, Home};
use cox_android::device::Emulator;
use cox_android::places::Places;
use cox_android::running::{self, Running};
use cox_android::sdk::{self, Sdks};

/// What of the machine around Cox says where Android's folders are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// The environment's variables, each by its name, those that are
    /// set: `HOME` and those that name an SDK or the devices' folder.
    pub variables: HashMap<String, OsString>,
    /// The folders Homebrew puts the SDK's command-line tools in.
    pub homebrew: Vec<PathBuf>,
}

thread_local! {
    /// Where a test has Android's folders looked for, on its thread.
    static ON_THIS_THREAD: RefCell<Option<Around>> = const { RefCell::new(None) };
}

/// Has Android's folders looked for in `around` on this thread from now
/// on, in place of this machine as Cox's environment says it, or there
/// again for `None`: a test's, which looks in folders of its own.
pub fn look_on_this_thread(around: Option<Around>) {
    ON_THIS_THREAD.with(|kept| *kept.borrow_mut() = around);
}

/// What the variable `name` of the environment is set to.
fn env(name: &str) -> Option<OsString> {
    let tests = ON_THIS_THREAD.with(|kept| {
        let kept = kept.borrow();
        kept.as_ref()
            .map(|around| around.variables.get(name).cloned())
    });
    tests.unwrap_or_else(|| std::env::var_os(name))
}

/// The folders Homebrew puts the SDK's command-line tools in.
fn homebrew() -> Vec<PathBuf> {
    let tests = ON_THIS_THREAD.with(|kept| {
        let kept = kept.borrow();
        kept.as_ref().map(|around| around.homebrew.clone())
    });
    tests.unwrap_or_else(|| sdk::HOMEBREW.map(PathBuf::from).to_vec())
}

/// The folders the settings name now.
fn places() -> Places {
    let kept = coxd::settings::android();
    Places {
        sdk: kept.sdk,
        avd: kept.avd,
    }
}

/// What a device's emulator is started with: the SDK's program, if one
/// is found, and the devices' folder to tell it of.
#[must_use]
pub fn emulator() -> Emulator {
    let places = places();
    Emulator {
        program: sdk::emulator(env, &places),
        avds: avd::for_emulator(env, &places),
    }
}

/// The SDK's `adb`, if one is found.
#[must_use]
pub fn adb() -> Option<PathBuf> {
    sdk::adb(env, &places())
}

/// The folder the virtual devices are read from.
#[must_use]
pub fn avd_home() -> Option<PathBuf> {
    avd::home(env, &places())
}

/// The virtual devices, by name.
#[must_use]
pub fn avds() -> Vec<Avd> {
    avd::all(env, &places())
}

/// Every SDK this machine has, with the programs Cox runs of them.
#[must_use]
pub fn sdks() -> Sdks {
    sdk::found(env, &places(), &homebrew())
}

/// Every folder the virtual devices may be in, the one they are read
/// from first.
#[must_use]
pub fn avd_homes() -> Vec<Home> {
    avd::found(env, &places())
}

/// The emulators running now.
#[must_use]
pub fn running() -> Vec<Running> {
    running::in_folders(&running::folders_from(env))
}
