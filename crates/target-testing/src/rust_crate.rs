//! The commands a test runs in the small crate it writes around generated Rust.

use std::io;
use std::path::Path;
use std::process::{Command, Output};

/// The lock file of the runtime crates, so a generated module is tested with the versions they are.
const RUST_LOCK_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/Cargo.lock");

/// Gives the crate at `root` the locked versions of the runtime crates.
///
/// # Errors
///
/// When the file cannot be copied.
pub fn copy_rust_lock_file(root: &Path) -> io::Result<()> {
    std::fs::copy(RUST_LOCK_FILE, root.join("Cargo.lock"))?;

    Ok(())
}

/// Runs `cargo` in the crate at `root`, with its own target directory.
///
/// # Errors
///
/// When the command cannot start.
pub fn cargo(root: &Path, arguments: &[&str]) -> io::Result<Output> {
    cargo_command(root)
        .args(arguments)
        .env_remove("RUSTFLAGS")
        .output()
}

/// `cargo doc` of the library of the crate at `root`, where a warning is an error.
///
/// # Errors
///
/// When the command cannot start.
pub fn cargo_doc(root: &Path) -> io::Result<Output> {
    cargo_command(root)
        .args(["doc", "--no-deps", "--lib"])
        .env("RUSTDOCFLAGS", "-D warnings")
        .output()
}

/// `rustfmt --check` of `files` of the crate at `root`.
///
/// # Errors
///
/// When the command cannot start.
pub fn check_format(root: &Path, files: &[&str]) -> io::Result<Output> {
    Command::new("rustfmt")
        .args(["--edition", "2024", "--check"])
        .args(files)
        .current_dir(root)
        .output()
}

/// Asserts that the command `what` succeeded, and shows what it printed otherwise.
///
/// # Panics
///
/// When it failed.
pub fn assert_succeeds(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what} failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cargo_command(root: &Path) -> Command {
    let mut command = Command::new("cargo");

    command
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"));

    command
}
