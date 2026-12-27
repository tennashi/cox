//! Drafts the C4 map of a repository from a shell, as the tool
//! `draft_map` does for an agent:
//!
//! ```sh
//! draft_map facts <repo>            # what the tool answers without a meaning
//! draft_map facts <repo> --json     # the facts and the default plan, as JSON
//! draft_map write <repo> <meaning.json> [--defaults]
//! ```
//!
//! The check after a write runs `ael` and `kcl`, found as Cox finds them
//! (`COX_AEL_BIN` and `COX_KCL_BIN` name them). `COX_DATA` names the
//! folder Cox keeps its data in, where KCL's packages are, in place of
//! this build's own.

fn main() -> std::process::ExitCode {
    if let Some(data) = std::env::var_os("COX_DATA") {
        coxd::host::storage::keep_in(std::path::Path::new(&data));
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match coxd::draft_map(&arguments) {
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
