//! QEMU-specific helpers.

use super::port::outl;

/// I/O port of the `isa-debug-exit` device configured by `cargo xtask test`.
const DEBUG_EXIT_PORT: u16 = 0xf4;

/// Exit status reported to the host. QEMU exits with `(code << 1) | 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ExitCode {
    /// Host exit status 33.
    Success = 0x10,
    /// Host exit status 35.
    Failure = 0x11,
}

/// Terminates QEMU with `code`. Halts if the `isa-debug-exit` device is
/// absent.
pub fn exit(code: ExitCode) -> ! {
    // SAFETY: on QEMU with isa-debug-exit this port only triggers the exit;
    // on other machines it is unused.
    unsafe { outl(DEBUG_EXIT_PORT, code as u32) };
    super::halt_forever()
}
