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
#[cfg_attr(not(feature = "ktest"), allow(dead_code))]
pub fn breakpoint_count() -> u64 {
    BREAKPOINTS.load(Ordering::Relaxed)
}

/// Handles CPU exception `frame.vector`.
pub fn handle(frame: &mut InterruptFrame) {
    match frame.vector {
        BREAKPOINT => {
            BREAKPOINTS.fetch_add(1, Ordering::Relaxed);
            crate::debug!("breakpoint at {:#x}", frame.rip);
        }
        PAGE_FAULT => {
            let address: u64;
            // SAFETY: reading CR2 has no side effects.
            unsafe { asm!("mov {}, cr2", out(reg) address, options(nomem, nostack)) };
            panic!(
                "page fault at {:#x} ({})\n{:?}",
                address,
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
