//! Compilation and boot image assembly.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Options, Result};

/// UEFI target of the bootloader.
pub const BOOT_TARGET: &str = "x86_64-unknown-uefi";
/// Bare-metal target of the kernel.
pub const KERNEL_TARGET: &str = "x86_64-unknown-none";

/// User programs packed into the initrd: package and binary name. The
/// binary name is also the module name in the initrd.
pub const USER_PROGRAMS: &[(&str, &str)] = &[
    ("vekotia-init", "init"),
    ("vekotia-console", "console"),
    ("vekotia-hello", "hello"),
    ("vekotia-crasher", "crasher"),
    ("vekotia-stubborn", "stubborn"),
    ("vekotia-selftest", "selftest"),
];

/// What a boot image is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Image {
    /// The regular system.
    System,
    /// The kernel test harness (`ktest` feature).
    KernelTests,
    /// The regular kernel with the system test services.
    SystemTests,
}

impl Image {
    fn kernel_features(self) -> &'static [&'static str] {
        match self {
            Self::KernelTests => &["ktest"],
            Self::System | Self::SystemTests => &[],
        }
    }

    /// Service manifest packed as `services.conf`.
    fn services(self) -> &'static str {
        match self {
            Self::SystemTests => "user/services.test.conf",
            Self::System | Self::KernelTests => "user/services.conf",
        }
    }
}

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

/// Builds the user programs and returns their binaries, by module name.
///
/// They use the kernel's bare-metal target, but with other code generation
/// options: a regular code model and the user linker script. These options
/// replace the target flags of `.cargo/config.toml`, and a separate target
/// directory keeps both sets of artefacts.
fn build_user_programs(release: bool) -> Result<Vec<(&'static str, PathBuf)>> {
    let target_dir = root().join("target").join("user");
    let flags = [
        "-C".into(),
        "relocation-model=static".into(),
        "-C".into(),
        format!("link-arg=-T{}", root().join("user/user.ld").display()),
    ];
    let mut command = cargo();
    command
        .args(["build", "--target", KERNEL_TARGET, "--target-dir"])
        .arg(&target_dir)
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .env_remove("RUSTFLAGS");
    for (package, _) in USER_PROGRAMS {
        command.args(["--package", package]);
    }
    if release {
        command.arg("--release");
    }
    run_command(&mut command)?;

    let profile = if release { "release" } else { "debug" };
    let binaries = target_dir.join(KERNEL_TARGET).join(profile);
    Ok(USER_PROGRAMS
        .iter()
        .map(|&(_, binary)| (binary, binaries.join(binary)))
        .collect())
}

/// Builds everything and assembles the EFI system partition directory in
/// `build/<name>`. Returns the directory.
pub fn build_image(name: &str, options: Options, image: Image) -> Result<PathBuf> {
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
        image.kernel_features(),
    )?;

    let esp = root().join("build").join(name);
    if esp.exists() {
        fs::remove_dir_all(&esp).map_err(|e| format!("cannot clean {}: {e}", esp.display()))?;
    }
    copy(&boot, &esp.join("EFI/BOOT/BOOTX64.EFI"))?;
    copy(&kernel, &esp.join("vekotia/kernel.elf"))?;
    let mut modules = build_user_programs(options.release)?;
    modules.push(("services.conf", root().join(image.services())));
    write_initrd(&esp.join("vekotia/initrd.img"), &modules)?;
    Ok(esp)
}

/// `cargo xtask build`.
pub fn build(options: Options) -> Result<PathBuf> {
    let esp = build_image("esp", options, Image::System)?;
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
