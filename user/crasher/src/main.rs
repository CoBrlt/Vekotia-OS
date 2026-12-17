//! Example service: crashes on purpose, to exercise supervision.
//!
//! It writes to an unmapped address: the kernel ends the process, and the
//! service manager restarts it according to its policy.

#![no_std]
#![no_main]

use core::fmt::Write;

use vekotia_rt::console::Console;
use vekotia_rt::service::Service;

vekotia_rt::entry!(main);

/// An address no program maps.
const UNMAPPED: u64 = 0x1000;

fn main() {
    let service = Service::connect();
    let mut console = Console::new(service.dependency(0), "crasher");
    let _ = service.ready();
    let _ = writeln!(console, "about to write to {UNMAPPED:#x}");
    // SAFETY: none; the fault is the purpose. Inline assembly makes the
    // store happen without undefined behaviour in Rust terms.
    unsafe { core::arch::asm!("mov byte ptr [{}], 1", in(reg) UNMAPPED) };
    let _ = writeln!(console, "still alive?");
}
