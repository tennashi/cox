//! An Android emulator on the stage: Cox starts one, or finds one already
//! running, and talks to it over its gRPC service, as Android Studio's
//! "Running Devices" does, to show its display and send it the human's
//! touches and keys, with no window of the emulator's own.
//!
//! - [`sdk`] finds the emulator's program, and [`avd`] the virtual
//!   devices it runs, and what each is, going by the environment and by
//!   the [`places`] the settings name.
//! - [`running`] finds the emulators running, by the files each writes
//!   of itself as it starts.
//! - [`device`] starts or reaches one emulator, streams its display and
//!   sends it input.
//! - [`ui`] reads the screen's elements, which [`adb`] asks the device
//!   for, with what else its gRPC service does not do.
//! - [`settle`] waits for the display to stop changing after an act.
//! - [`proto`] is the part of the emulator's gRPC service Cox uses, which
//!   `cox-fake-emulator` serves too.

pub mod adb;
pub mod avd;
pub mod device;
pub mod places;
pub mod running;
pub mod sdk;
pub mod settle;
pub mod ui;

#[cfg(test)]
mod scratch;

/// The environment's variables as `vars` says them, and no others.
#[cfg(test)]
fn env<'a>(
    vars: &'a [(&str, &std::path::Path)],
) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
    |name| {
        vars.iter()
            .find(|(var, _)| *var == name)
            .map(|(_, value)| value.as_os_str().to_owned())
    }
}

pub mod proto {
    #![expect(
        clippy::pedantic,
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        non_camel_case_types,
        reason = "the code tonic generates from the emulator's .proto"
    )]
    tonic::include_proto!("android.emulation.control");
}
