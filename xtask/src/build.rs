//! Compilation and boot image assembly.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Options, Result};

/// UEFI target of the bootloader.
pub const BOOT_TARGET: &str = "x86_64-unknown-uefi";
/// Bare-metal target of the kernel.
pub const KERNEL_TARGET: &str = "x86_64-unknown-none";

/// Returns the workspace root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace")
        .into()
}

/// Runs `command`, failing with a readable message if it does not succeed.
pub fn run_command(command: &mut Command) -> Result {
    let status = command
        .status()
        .map_err(|e| format!("cannot run {command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed with {status}"))
    }
}

/// Returns a `cargo` command running from the workspace root.
pub fn cargo() -> Command {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.current_dir(root());
    command
}

/// Builds `package` for `target` and returns the path of its binary.
fn build_package(
    package: &str,
    target: &str,
    binary: &str,
    release: bool,
    features: &[&str],
) -> Result<PathBuf> {
    let mut command = cargo();
    command.args(["build", "--package", package, "--target", target]);
    if release {
        command.arg("--release");
    }
    if !features.is_empty() {
        command.arg("--features").arg(features.join(","));
    }
    run_command(&mut command)?;

    let profile = if release { "release" } else { "debug" };
    Ok(root()
        .join("target")
        .join(target)
        .join(profile)
        .join(binary))
}

/// Builds everything and assembles the EFI system partition directory in
/// `build/<name>`. Returns the directory.
pub fn build_image(name: &str, options: Options, kernel_features: &[&str]) -> Result<PathBuf> {
    let boot = build_package(
        "vekotia-boot",
        BOOT_TARGET,
        "vekotia-boot.efi",
        options.release,
        &[],
    )?;
    let kernel = build_package(
        "vekotia-kernel",
        KERNEL_TARGET,
        "vekotia-kernel",
        options.release,
        kernel_features,
    )?;

    let esp = root().join("build").join(name);
    if esp.exists() {
        fs::remove_dir_all(&esp).map_err(|e| format!("cannot clean {}: {e}", esp.display()))?;
    }
    copy(&boot, &esp.join("EFI/BOOT/BOOTX64.EFI"))?;
    copy(&kernel, &esp.join("vekotia/kernel.elf"))?;
    write_initrd(&esp.join("vekotia/initrd.img"), &[])?;
    Ok(esp)
}

/// `cargo xtask build`.
pub fn build(options: Options) -> Result<PathBuf> {
    let esp = build_image("esp", options, &[])?;
    println!("boot image: {}", esp.display());
    Ok(esp)
}

fn copy(from: &Path, to: &Path) -> Result {
    let parent = to.parent().expect("destination has a parent");
    fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

/// Packs `files` (name, path on the host) into an initrd at `to`.
fn write_initrd(to: &Path, files: &[(&str, PathBuf)]) -> Result {
    let mut contents = Vec::new();
    for (name, path) in files {
        let data = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        contents.push((*name, data));
    }
    let entries: Vec<(&str, &[u8])> = contents
        .iter()
        .map(|(name, data)| (*name, data.as_slice()))
        .collect();
    fs::write(to, vekotia_initrd::build(&entries))
        .map_err(|e| format!("cannot write {}: {e}", to.display()))
}
