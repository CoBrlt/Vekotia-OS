//! CPU exception handlers.

use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

use super::InterruptFrame;

const NAMES: [&str; 32] = [
    "divide error",
    "debug",
    "non-maskable interrupt",
    "breakpoint",
    "overflow",
    "bound range exceeded",
    "invalid opcode",
    "device not available",
    "double fault",
    "coprocessor segment overrun",
    "invalid TSS",
    "segment not present",
    "stack-segment fault",
    "general protection fault",
    "page fault",
    "reserved",
    "x87 floating-point exception",
    "alignment check",
    "machine check",
    "SIMD floating-point exception",
    "virtualization exception",
    "control protection exception",
    "reserved",
    "reserved",
    "reserved",
    "reserved",
    "reserved",
    "reserved",
    "hypervisor injection exception",
    "VMM communication exception",
    "security exception",
    "reserved",
];

const BREAKPOINT: u64 = 3;
const PAGE_FAULT: u64 = 14;

static BREAKPOINTS: AtomicU64 = AtomicU64::new(0);

/// Number of breakpoint exceptions handled so far.
pub fn breakpoint_count() -> u64 {
    BREAKPOINTS.load(Ordering::Relaxed)
}

/// Handles CPU exception `frame.vector`.
pub fn handle(frame: &mut InterruptFrame) {
    if crate::arch::syscall::is_user_segment(frame.cs) {
        handle_user(frame);
    }
    match frame.vector {
        BREAKPOINT => {
            BREAKPOINTS.fetch_add(1, Ordering::Relaxed);
            crate::debug!("breakpoint at {:#x}", frame.rip);
        }
        PAGE_FAULT => {
            panic!(
                "page fault at {:#x} ({})\n{:?}",
                fault_address(),
                PageFaultError(frame.error_code),
                frame
            );
        }
        vector => panic!(
            "unhandled exception: {}\n{:?}",
            NAMES[vector as usize], frame
        ),
    }
}

/// Handles an exception raised by user code: the process is terminated.
fn handle_user(frame: &InterruptFrame) -> ! {
    let name = NAMES[frame.vector as usize];
    if frame.vector == PAGE_FAULT {
        crate::process::on_user_fault(
            frame.vector,
            format_args!(
                "{} at {:#x} ({}), rip {:#x}",
                name,
                fault_address(),
                PageFaultError(frame.error_code),
                frame.rip
            ),
        )
    } else {
        crate::process::on_user_fault(
            frame.vector,
            format_args!(
                "{} (error {:#x}), rip {:#x}",
                name, frame.error_code, frame.rip
            ),
        )
    }
}

/// Address that caused the last page fault.
fn fault_address() -> u64 {
    let address: u64;
    // SAFETY: reading CR2 has no side effects.
    unsafe { asm!("mov {}, cr2", out(reg) address, options(nomem, nostack)) };
    address
}

/// Human-readable decoding of a page fault error code.
struct PageFaultError(u64);

impl core::fmt::Display for PageFaultError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let bit = |n: u32| self.0 & (1 << n) != 0;
        f.write_str(if bit(0) {
            "protection violation"
        } else {
            "page not present"
        })?;
        f.write_str(if bit(1) { ", write" } else { ", read" })?;
        if bit(2) {
            f.write_str(", user mode")?;
        }
        if bit(3) {
            f.write_str(", reserved bit set")?;
        }
        if bit(4) {
            f.write_str(", instruction fetch")?;
        }
        Ok(())
    }
}
