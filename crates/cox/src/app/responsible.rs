//! Having macOS hold the window responsible for itself, whatever started
//! it.
//!
//! macOS asks the process responsible for an app, not the app, what it
//! may reach of what the system guards (TCC), and reads the usage
//! descriptions of that process's `Info.plist`. An app the system opens,
//! as from the Finder, is responsible for itself. One a program starts
//! has that program's responsible process instead, and hands it on to
//! what it starts in turn: a window started from a shell, or by an agent,
//! and each window that restarts from it (see [`crate::app::restart`]). When
//! that process's `Info.plist` lacks the description, macOS ends Cox as a
//! page reaches for Bluetooth, which signing in with a passkey does.
//!
//! So the window starts itself again in its place, as the same process,
//! disclaiming whoever was responsible for it, as Chromium's
//! `LaunchOptions::disclaim_responsibility` does for what it starts.
//! macOS tells no process who is responsible for it, so the window does
//! so each time it starts, and marks that it did in its environment.

use std::ffi::{CString, OsStr, OsString};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};

/// Set to the process that started itself again, for it to find.
const MARK: &str = "COX_RESPONSIBLE_FOR_ITSELF";

unsafe extern "C" {
    /// Of macOS's `libsystem`, with no header: has what is spawned with
    /// `attr` be responsible for itself.
    fn responsibility_spawnattrs_setdisclaim(
        attr: *mut libc::posix_spawnattr_t,
        disclaim: libc::c_int,
    ) -> libc::c_int;
}

/// Has macOS hold this process responsible for itself, by starting it
/// again in its place, with its command line and environment, unless it
/// did already. Call it first, while Cox has no other thread: it returns
/// only in the process that is, or when it could not be started again.
///
/// # Errors
///
/// When the process could not be started again: it goes on with whoever
/// was responsible for it.
pub fn own() -> Result<(), String> {
    let pid = std::process::id();
    if marked(std::env::var_os(MARK).as_deref(), pid) {
        // SAFETY: `main` calls this first, before any thread of Cox's
        // starts, so none reads the environment meanwhile.
        unsafe { std::env::remove_var(MARK) };
        return Ok(());
    }
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let program = c_string(program.into_os_string())?;
    let args = std::env::args_os()
        .map(c_string)
        .collect::<Result<Vec<_>, _>>()?;
    let environment = std::env::vars_os()
        .filter(|(name, _)| name != MARK)
        .chain([(OsString::from(MARK), OsString::from(pid.to_string()))])
        .map(|(name, value)| {
            let mut variable = name.into_vec();
            variable.push(b'=');
            variable.extend(value.into_vec());
            c_string(OsString::from_vec(variable))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Err(start_again(&program, &args, &environment))
}

/// Whether `mark`, what [`MARK`] is set to, says the process `pid`
/// started itself again: one that only inherited the mark, as a window
/// this one restarts would, is another process.
fn marked(mark: Option<&OsStr>, pid: u32) -> bool {
    mark.is_some_and(|mark| mark.as_bytes() == pid.to_string().as_bytes())
}

fn c_string(text: OsString) -> Result<CString, String> {
    CString::new(text.into_vec()).map_err(|error| error.to_string())
}

/// Replaces this process with `program`, responsible for itself, and
/// answers why it could not.
fn start_again(program: &CString, args: &[CString], environment: &[CString]) -> String {
    let pointers = |strings: &[CString]| -> Vec<*mut libc::c_char> {
        strings
            .iter()
            .map(|string| string.as_ptr().cast_mut())
            .chain([std::ptr::null_mut()])
            .collect()
    };
    let (args, environment) = (pointers(args), pointers(environment));
    let failed = |code: libc::c_int| std::io::Error::from_raw_os_error(code).to_string();
    // SAFETY: the attributes are made before they are used and taken away
    // after; the program, and the arrays of arguments and of variables,
    // each ended by a null pointer, are C strings that outlive the call.
    unsafe {
        let mut attributes: libc::posix_spawnattr_t = std::ptr::null_mut();
        let code = libc::posix_spawnattr_init(&raw mut attributes);
        if code != 0 {
            return failed(code);
        }
        let mut code = libc::posix_spawnattr_setflags(
            &raw mut attributes,
            libc::c_short::try_from(libc::POSIX_SPAWN_SETEXEC).unwrap_or_default(),
        );
        if code == 0 {
            code = responsibility_spawnattrs_setdisclaim(&raw mut attributes, 1);
        }
        if code == 0 {
            code = libc::posix_spawn(
                std::ptr::null_mut(),
                program.as_ptr(),
                std::ptr::null(),
                &raw const attributes,
                args.as_ptr(),
                environment.as_ptr(),
            );
        }
        libc::posix_spawnattr_destroy(&raw mut attributes);
        failed(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_process_that_started_itself_again_is_marked() {
        assert!(marked(Some(OsStr::new("42")), 42));
        assert!(
            !marked(Some(OsStr::new("41")), 42),
            "a window restarted from a marked one"
        );
        assert!(!marked(None, 42));
    }
}
