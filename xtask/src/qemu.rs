//! Running the boot image in QEMU with the OVMF firmware.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::build::{root, run_command};
use crate::{Options, Result};

/// Well-known locations of the OVMF code and variable store images.
const OVMF_CANDIDATES: &[(&str, &str)] = &[
    // Debian, Ubuntu
    (
        "/usr/share/OVMF/OVMF_CODE_4M.fd",
        "/usr/share/OVMF/OVMF_VARS_4M.fd",
    ),
    (
        "/usr/share/OVMF/OVMF_CODE.fd",
        "/usr/share/OVMF/OVMF_VARS.fd",
    ),
    // Arch Linux
    (
        "/usr/share/edk2/x64/OVMF_CODE.4m.fd",
        "/usr/share/edk2/x64/OVMF_VARS.4m.fd",
    ),
    // Fedora
    (
        "/usr/share/edk2/ovmf/OVMF_CODE.fd",
        "/usr/share/edk2/ovmf/OVMF_VARS.fd",
    ),
    // Images shipped with QEMU itself (Homebrew, source builds)
    (
        "/opt/homebrew/share/qemu/edk2-x86_64-code.fd",
        "/opt/homebrew/share/qemu/edk2-i386-vars.fd",
    ),
    (
        "/usr/local/share/qemu/edk2-x86_64-code.fd",
        "/usr/local/share/qemu/edk2-i386-vars.fd",
    ),
    (
        "/usr/share/qemu/edk2-x86_64-code.fd",
        "/usr/share/qemu/edk2-i386-vars.fd",
    ),
];

/// Firmware images to boot with.
#[derive(Debug)]
struct Ovmf {
    code: PathBuf,
    vars: PathBuf,
}

impl Ovmf {
    fn find() -> Result<Self> {
        if let (Some(code), Some(vars)) =
            (std::env::var_os("OVMF_CODE"), std::env::var_os("OVMF_VARS"))
        {
            return Ok(Self {
                code: code.into(),
                vars: vars.into(),
            });
        }
        OVMF_CANDIDATES
            .iter()
            .map(|(code, vars)| Self {
                code: code.into(),
                vars: vars.into(),
            })
            .find(|ovmf| ovmf.code.is_file() && ovmf.vars.is_file())
            .ok_or_else(|| {
                "OVMF firmware not found: install it (package `ovmf` or `edk2-ovmf`) \
                 or set OVMF_CODE and OVMF_VARS"
                    .into()
            })
    }
}

/// Builds the QEMU command line booting `esp`.
pub fn command(esp: &Path, options: Options) -> Result<Command> {
    let ovmf = Ovmf::find()?;

    // The variable store is writable: give each image its own copy.
    let vars = esp.with_extension("vars.fd");
    std::fs::copy(&ovmf.vars, &vars).map_err(|e| format!("cannot copy OVMF variables: {e}"))?;

    let mut qemu = Command::new("qemu-system-x86_64");
    qemu.current_dir(root());
    qemu.args(["-machine", "q35", "-m", "256M", "-no-reboot"]);
    qemu.arg("-drive").arg(format!(
        "if=pflash,format=raw,readonly=on,file={}",
        ovmf.code.display()
    ));
    qemu.arg("-drive")
        .arg(format!("if=pflash,format=raw,file={}", vars.display()));
    qemu.arg("-drive")
        .arg(format!("format=raw,file=fat:rw:{}", esp.display()));
    qemu.args(["-serial", "stdio"]);
    if options.headless {
        qemu.args(["-display", "none"]);
    }
    if options.gdb {
        qemu.args(["-s", "-S"]);
    }
    Ok(qemu)
}

/// `cargo xtask run`.
pub fn run(esp: &Path, options: Options) -> Result {
    if options.gdb {
        println!("QEMU is paused: attach with `gdb -ex 'target remote :1234'`");
    }
    run_command(&mut command(esp, options)?)
}
