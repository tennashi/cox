//! Tells the drift of the map of a checkout, and the grain of its code,
//! from a shell, as the Map tab's Drift and Grain list them, with the
//! indexes given:
//!
//! ```sh
//! map_drift beside <checkout> <index>...
//! map_drift apart <project> <repository> <checkout> <index>...
//! ```
//!
//! `ael` and `kcl` are found as Cox finds them (`COX_AEL_BIN` and
//! `COX_KCL_BIN` name them). `COX_DATA` names the folder Cox keeps its
//! data in, where KCL's packages are, in place of this build's own.

fn main() -> std::process::ExitCode {
    if let Some(data) = std::env::var_os("COX_DATA") {
        coxd::host::storage::keep_in(std::path::Path::new(&data));
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match coxd::map_drift(&arguments) {
        Ok(told) => {
            println!("{told}");
            std::process::ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::FAILURE
        }
    }
}
