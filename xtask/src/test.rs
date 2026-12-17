//! `cargo xtask test`: host unit tests, then kernel tests inside QEMU.

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::build::{build_image, cargo, run_command};
use crate::{Options, Result, qemu};

/// Libraries whose unit tests run on the host.
pub const HOST_PACKAGES: &[&str] = &[
    "vekotia-abi",
    "vekotia-bootinfo",
    "vekotia-elf",
    "vekotia-heap",
    "vekotia-initrd",
    "vekotia-manifest",
    "vekotia-rt",
    "vekotia-uefi",
    "xtask",
];

/// QEMU exit status written by the kernel on success (`(0x10 << 1) | 1`).
const QEMU_SUCCESS: i32 = 33;

/// Maximum duration of the in-QEMU test run.
const TIMEOUT: Duration = Duration::from_secs(120);

/// `cargo xtask test`.
pub fn test(options: Options) -> Result {
    let mut command = cargo();
    command.arg("test");
    for package in HOST_PACKAGES {
        command.args(["--package", package]);
    }
    run_command(&mut command)?;

    let esp = build_image("test-esp", options, &["ktest"])?;
    let mut qemu = qemu::command(
        &esp,
        Options {
            headless: true,
            gdb: false,
            ..options
        },
    )?;
    qemu.args(["-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"]);
    qemu.stdout(Stdio::piped()).stdin(Stdio::null());

    println!("\nbooting the test kernel in QEMU");
    let mut child = qemu
        .spawn()
        .map_err(|e| format!("cannot start QEMU: {e}"))?;
    let status = wait_streaming(&mut child)?;

    match status {
        Some(QEMU_SUCCESS) => {
            println!("kernel tests passed");
            Ok(())
        }
        Some(code) => Err(format!("kernel tests failed (QEMU exit status {code})")),
        None => Err(format!(
            "kernel tests timed out after {}s",
            TIMEOUT.as_secs()
        )),
    }
}

/// Echoes QEMU's serial output line by line until it exits or [`TIMEOUT`]
/// elapses. Returns the exit status, or `None` on timeout.
fn wait_streaming(child: &mut Child) -> Result<Option<i32>> {
    let stdout = child.stdout.take().expect("stdout is piped");
    let (lines, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout)
            .split(b'\n')
            .map_while(|line| line.ok())
        {
            if lines.send(line).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + TIMEOUT;
    loop {
        while let Ok(line) = receiver.try_recv() {
            println!("{}", clean(&line));
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            // Drain what was printed right before exiting.
            thread::sleep(Duration::from_millis(50));
            while let Ok(line) = receiver.try_recv() {
                println!("{}", clean(&line));
            }
            return Ok(status.code());
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Strips ANSI escape sequences (emitted by the firmware console) and
/// carriage returns from a line of serial output.
fn clean(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                if chars.peek() == Some(&'[') {
                    chars.next();
                    // Parameters and intermediates, then one final byte.
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() || c == '~' {
                            break;
                        }
                    }
                }
            }
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn strips_escape_sequences() {
        assert_eq!(clean(b"\x1b[0m\x1b[37m\x1b[40mhello\r"), "hello");
        assert_eq!(clean(b"\x1b[=3hBdsDxe: ok"), "BdsDxe: ok");
        assert_eq!(clean(b"plain"), "plain");
    }
}
