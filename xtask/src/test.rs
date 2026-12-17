//! `cargo xtask test`: host unit tests, then the kernel tests and a system
//! test, each in its own QEMU boot.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::build::{Image, build_image, cargo, run_command};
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

/// QEMU exit status of a successful run (`(0x10 << 1) | 1`), written by
/// the kernel test harness or by a successful shutdown.
const QEMU_SUCCESS: i32 = 33;

/// Maximum duration of a boot in QEMU.
const TIMEOUT: Duration = Duration::from_secs(120);

/// Lines the system test must print, in this order.
const SYSTEM_TEST_EXPECTED: &[&str] = &[
    "init: console is ready",
    "[hello] Hello from user space!",
    "init: crasher failed (page fault), giving up",
    "[selftest] all checks passed",
    "init: stubborn did not stop in time, killing it",
    "init: all services stopped",
];

/// `cargo xtask test`.
pub fn test(options: Options) -> Result {
    let mut command = cargo();
    command.arg("test");
    for package in HOST_PACKAGES {
        command.args(["--package", package]);
    }
    run_command(&mut command)?;

    println!("\nbooting the test kernel in QEMU");
    let esp = build_image("test-esp", options, Image::KernelTests)?;
    match boot(&esp, options)? {
        (Some(QEMU_SUCCESS), _) => println!("kernel tests passed"),
        (Some(code), _) => return Err(format!("kernel tests failed (QEMU exit status {code})")),
        (None, _) => return Err(timed_out("kernel tests")),
    }

    println!("\nbooting the system test in QEMU");
    let esp = build_image("test-system-esp", options, Image::SystemTests)?;
    let (status, output) = boot(&esp, options)?;
    match status {
        Some(QEMU_SUCCESS) => {}
        Some(code) => return Err(format!("system test failed (QEMU exit status {code})")),
        None => return Err(timed_out("system test")),
    }
    let mut remaining = output.iter();
    for expected in SYSTEM_TEST_EXPECTED {
        if !remaining.any(|line| line.contains(expected)) {
            return Err(format!("system test output lacks `{expected}`"));
        }
    }
    println!("system test passed");
    Ok(())
}

fn timed_out(what: &str) -> String {
    format!("{what} timed out after {}s", TIMEOUT.as_secs())
}

/// Boots `esp` in QEMU with the `isa-debug-exit` device, echoing the
/// serial output. Returns the exit status (`None` on timeout) and the
/// output lines.
fn boot(esp: &Path, options: Options) -> Result<(Option<i32>, Vec<String>)> {
    let mut qemu = qemu::command(
        esp,
        Options {
            headless: true,
            gdb: false,
            ..options
        },
    )?;
    qemu.args(["-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"]);
    qemu.stdout(Stdio::piped()).stdin(Stdio::null());
    let mut child = qemu
        .spawn()
        .map_err(|e| format!("cannot start QEMU: {e}"))?;
    wait_streaming(&mut child)
}

/// Echoes QEMU's serial output line by line until it exits or [`TIMEOUT`]
/// elapses. Returns the exit status, or `None` on timeout, and the lines.
fn wait_streaming(child: &mut Child) -> Result<(Option<i32>, Vec<String>)> {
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

    let mut output = Vec::new();
    let mut echo = |line: Vec<u8>| {
        let line = clean(&line);
        println!("{line}");
        output.push(line);
    };
    let deadline = Instant::now() + TIMEOUT;
    loop {
        while let Ok(line) = receiver.try_recv() {
            echo(line);
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            // Drain what was printed right before exiting.
            thread::sleep(Duration::from_millis(50));
            while let Ok(line) = receiver.try_recv() {
                echo(line);
            }
            return Ok((status.code(), output));
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok((None, output));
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
