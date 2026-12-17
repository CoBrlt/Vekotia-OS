//! Time.

use vekotia_abi::Syscall;

use crate::syscall;

/// Milliseconds since the system started.
pub fn uptime_ms() -> u64 {
    syscall::call(Syscall::Uptime, [0; 5]).unwrap_or(0)
}

/// Blocks for at least `ms` milliseconds.
pub fn sleep_ms(ms: u64) {
    let _ = syscall::call(Syscall::Sleep, [ms, 0, 0, 0, 0]);
}

/// Gives up the rest of the time slice.
pub fn yield_now() {
    let _ = syscall::call(Syscall::Yield, [0; 5]);
}
