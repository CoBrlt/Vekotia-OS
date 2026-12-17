//! System test, run by `cargo xtask test` with `services.test.conf`.
//!
//! Waits for the example services to settle, checks the state the service
//! manager reports for each of them and a few isolation guarantees, then
//! asks for a shutdown whose success reflects the outcome. The machine
//! exits QEMU with the matching status.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use vekotia_rt::abi::ExitStatus;
use vekotia_rt::console::Console;
use vekotia_rt::io::IoPorts;
use vekotia_rt::service::{Service, State, StatusEntry};
use vekotia_rt::{Error, Message, ipc, process, time};

vekotia_rt::entry!(main);

/// Longest time the example services may take to settle.
const SETTLE_TIMEOUT_MS: u64 = 5000;

fn main() {
    let service = Service::connect();
    let mut console = Console::new(service.dependency(0), "selftest");
    let _ = service.ready();

    let outcome = run(&service, &mut console);
    let _ = match &outcome {
        Ok(()) => writeln!(console, "all checks passed"),
        Err(reason) => writeln!(console, "FAILED: {reason}"),
    };
    let _ = service.request_shutdown(outcome.is_ok());
    service.wait_for_stop()
}

fn run(service: &Service, console: &mut Console) -> Result<(), String> {
    let status = settled_status(service)?;
    let entry = |name: &str| {
        status
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| format!("{name} is not reported"))
    };

    let console_entry = entry("console")?;
    expect(console_entry.state == State::Running, "console runs")?;
    let hello = entry("hello")?;
    expect(hello.state == State::Exited, "hello has finished")?;
    expect(
        hello.last_exit == Some(ExitStatus::Exited(0)),
        "hello exited cleanly",
    )?;
    let crasher = entry("crasher")?;
    expect(crasher.state == State::Failed, "crasher was given up")?;
    expect(crasher.restarts == 2, "crasher was restarted twice")?;
    expect(
        crasher.last_exit == Some(ExitStatus::Faulted(14)),
        "crasher ended with a page fault",
    )?;
    expect(entry("stubborn")?.state == State::Running, "stubborn runs")?;
    expect(entry("selftest")?.state == State::Running, "selftest runs")?;
    let _ = writeln!(console, "service states are as expected");

    // Capabilities: no access without a handle, no shutdown but by init.
    let forged = IoPorts::from_handle(200);
    expect(
        forged.read8(0x60) == Err(Error::BadHandle),
        "forged handles are refused",
    )?;
    core::mem::forget(forged);
    expect(
        process::shutdown(true) == Err(Error::AccessDenied),
        "only init may stop the machine",
    )?;
    expect(
        process::spawn("missing", "missing", &[], None).err() == Some(Error::NotFound),
        "unknown programs are reported",
    )?;

    // Messages carry the badge of the sending handle, not a forged one.
    let (sender, receiver) = ipc::channel(2).map_err(|e| format!("channel: {e}"))?;
    let badged = sender.badged(42).map_err(|e| format!("badge: {e}"))?;
    let mut message = Message::new(7);
    message.badge = 1234;
    badged.send(&message).map_err(|e| format!("send: {e}"))?;
    let received = receiver.recv().map_err(|e| format!("recv: {e}"))?;
    expect(
        received.badge == 42 && received.label == 7,
        "badges are set by the kernel",
    )?;
    expect(
        receiver.recv_timeout(10) == Err(Error::TimedOut),
        "receive times out",
    )?;
    let _ = writeln!(console, "capability checks passed");
    Ok(())
}

/// Polls the service manager until the crasher has been given up.
fn settled_status(service: &Service) -> Result<Vec<StatusEntry>, String> {
    let deadline = time::uptime_ms() + SETTLE_TIMEOUT_MS;
    loop {
        let status = service
            .request_status()
            .map_err(|e| format!("status request: {e}"))?;
        let settled = status
            .iter()
            .any(|e| e.name == "crasher" && e.state == State::Failed);
        if settled {
            return Ok(status);
        }
        if time::uptime_ms() > deadline {
            return Err("the example services did not settle".into());
        }
        time::sleep_ms(50);
    }
}

fn expect(condition: bool, what: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("expected: {what}"))
    }
}
