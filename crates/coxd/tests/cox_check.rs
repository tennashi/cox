//! `cox-check` as a process, as a test script or CI runs it.

use std::process::{Command, Stdio};

use coxd::contracts::check::cli::Program;

#[test]
fn cox_check_checks_as_the_check_does() {
    coxd::testing::check::agrees(Program::COX_CHECK, |folder, args| {
        Command::new(env!("CARGO_BIN_EXE_cox-check"))
            .args(args)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    });
}
