//! The tests of `build.rs`, which Cargo builds to run before coxd and
//! not to test.

#[expect(
    dead_code,
    reason = "the tests run what reads the sources, not what finds and hashes them"
)]
#[path = "../build.rs"]
mod build;
