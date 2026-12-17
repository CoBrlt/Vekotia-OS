//! Static checks: formatting and lints.

use crate::Result;
use crate::build::{BOOT_TARGET, KERNEL_TARGET, cargo, run_command};

/// `cargo xtask check`.
pub fn check() -> Result {
    run_command(cargo().args(["fmt", "--all", "--check"]))?;

    // Host crates: the libraries (with their tests) and xtask.
    run_command(cargo().args([
        "clippy",
        "--package",
        "vekotia-bootinfo",
        "--package",
        "vekotia-elf",
        "--package",
        "vekotia-heap",
        "--package",
        "vekotia-initrd",
        "--package",
        "vekotia-uefi",
        "--package",
        "xtask",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]))?;
    run_command(cargo().args([
        "clippy",
        "--package",
        "vekotia-boot",
        "--target",
        BOOT_TARGET,
        "--",
        "-D",
        "warnings",
    ]))?;
    // The kernel is linted with the test harness, which exercises its whole
    // API, and without it. Some kernel services are only used by tests until
    // the code that needs them lands, so dead code and unused re-exports are
    // allowed in the latter.
    run_command(cargo().args([
        "clippy",
        "--package",
        "vekotia-kernel",
        "--target",
        KERNEL_TARGET,
        "--features",
        "ktest",
        "--",
        "-D",
        "warnings",
    ]))?;
    run_command(cargo().args([
        "clippy",
        "--package",
        "vekotia-kernel",
        "--target",
        KERNEL_TARGET,
        "--",
        "-D",
        "warnings",
        "-A",
        "dead_code",
        "-A",
        "unused_imports",
    ]))?;
    Ok(())
}
