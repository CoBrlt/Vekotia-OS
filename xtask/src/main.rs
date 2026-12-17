//! Vekotia build tool. Run `cargo xtask help` for usage.

mod build;
mod check;
mod qemu;
mod test;

use std::process::ExitCode;

const USAGE: &str = "\
Usage: cargo xtask <command> [options]

Commands:
  build    Build the bootloader and kernel and assemble the boot image
  run      Build, then boot the image in QEMU
  test     Run host unit tests, then the kernel and system tests in QEMU
  check    Check formatting and run clippy on every target
  help     Show this message

Options:
  --release    Build with optimisations (build, run, test)
  --headless   Do not open a QEMU window; serial output only (run)
  --gdb        Start QEMU paused, with a GDB server on :1234 (run)

Environment:
  OVMF_CODE, OVMF_VARS   Paths to the OVMF firmware images, if they are not
                         found in the usual locations
";

/// Options shared by the commands.
#[derive(Debug, Default, Clone, Copy)]
pub struct Options {
    /// Build in release mode.
    pub release: bool,
    /// No graphical window.
    pub headless: bool,
    /// Wait for a debugger.
    pub gdb: bool,
}

/// Error type of the tool: a message for the user.
pub type Result<T = ()> = std::result::Result<T, String>;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".into());

    let mut options = Options::default();
    for arg in args {
        match arg.as_str() {
            "--release" => options.release = true,
            "--headless" => options.headless = true,
            "--gdb" => options.gdb = true,
            other => return usage_error(&format!("unknown option `{other}`")),
        }
    }

    let result = match command.as_str() {
        "build" => build::build(options).map(|_| ()),
        "run" => build::build(options).and_then(|image| qemu::run(&image, options)),
        "test" => test::test(options),
        "check" => check::check(),
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        other => return usage_error(&format!("unknown command `{other}`")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("error: {message}\n\n{USAGE}");
    ExitCode::from(2)
}
