//! Raw system calls, as specified by `vekotia-abi`.
//!
//! Prefer the typed wrappers of the other modules.

use core::arch::asm;

use vekotia_abi::{Error, Syscall};

/// Issues system call `number` with five arguments.
///
/// # Safety
///
/// Pointer arguments must be valid as the system call requires. The
/// kernel checks every pointer, so the worst outcome of a bad one is
/// [`Error::BadAddress`], but a buffer the kernel writes to must not be
/// in use elsewhere.
pub unsafe fn syscall(number: Syscall, args: [u64; 5]) -> Result<u64, Error> {
    let error: u64;
    let value: u64;
    // SAFETY: guaranteed by the caller; the kernel preserves every register
    // but rax, rdx and those `syscall` clobbers (rcx, r11).
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") number as u64 => error,
            in("rdi") args[0],
            in("rsi") args[1],
            inlateout("rdx") args[2] => value,
            in("r10") args[3],
            in("r8") args[4],
            out("rcx") _,
            out("r11") _,
            options(nostack),
        );
    }
    match error {
        0 => Ok(value),
        code => Err(Error::from_code(code).unwrap_or(Error::UnknownSyscall)),
    }
}

/// Issues a system call that takes no pointer argument.
pub fn call(number: Syscall, args: [u64; 5]) -> Result<u64, Error> {
    // SAFETY: no argument is a pointer.
    unsafe { syscall(number, args) }
}
