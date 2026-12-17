//! Example service: greets through the console, then exits.
//!
//! Requires the console service (its first dependency handle).

#![no_std]
#![no_main]

use core::fmt::Write;

use vekotia_rt::console::Console;
use vekotia_rt::service::Service;
use vekotia_rt::time;

vekotia_rt::entry!(main);

fn main() {
    let service = Service::connect();
    let mut console = Console::new(service.dependency(0), "hello");
    let _ = service.ready();
    let _ = writeln!(console, "Hello from user space!");
    let _ = writeln!(
        console,
        "started at {} ms, in my own address space",
        time::uptime_ms()
    );
}
