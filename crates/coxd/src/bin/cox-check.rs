//! `cox-check <contract> ...`: the check of `cox --check`, as a program of
//! its own for a test script or CI. It is built from coxd alone, with
//! nothing of the window, so that the machine that builds it needs none
//! of the system libraries the window links, and no CEF.

use std::process::ExitCode;

use coxd::contracts::check::cli::Program;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    Program::COX_CHECK.run(&args)
}
