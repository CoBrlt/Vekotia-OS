//! System call handlers.
//!
//! The architecture entry code calls [`handle`] with the system call
//! number and raw arguments, as described in the `vekotia-abi` crate, and
//! returns the result to user mode.

use vekotia_abi::{Error, ExitStatus, Syscall};
use vekotia_bootinfo::layout::PAGE_SIZE;

use crate::arch::paging::PageFlags;
use crate::log::Level;
use crate::process::{self, usermem};
use crate::task;

/// Longest line accepted by `log`.
const MAX_LOG_LEN: usize = 256;

/// Result of a system call: the value returned in `rdx`, or an error.
pub type SyscallResult = Result<u64, Error>;

/// Executes system call `number` for the calling process.
pub fn handle(number: u64, args: [u64; 5]) -> SyscallResult {
    let syscall = Syscall::from_number(number).ok_or(Error::UnknownSyscall)?;
    match syscall {
        Syscall::Exit => process::exit_current(ExitStatus::Exited(args[0])),
        Syscall::Yield => {
            task::yield_now();
            Ok(0)
        }
        Syscall::Sleep => {
            // An interruption means the process is being killed, which
            // happens on the way back to user mode.
            let _ = task::sleep_ms_interruptible(args[0]);
            Ok(0)
        }
        Syscall::Log => log(args[0], args[1]),
        Syscall::Uptime => Ok(crate::time::uptime_ms()),
        Syscall::MemoryGrow => memory_grow(args[0]),
        _ => Err(Error::UnknownSyscall),
    }
}

/// Copies a UTF-8 string of at most `max` bytes from user memory.
fn read_str(address: u64, len: u64, buffer: &mut [u8]) -> Result<&str, Error> {
    let len = usize::try_from(len).map_err(|_| Error::InvalidArgument)?;
    let bytes = buffer.get_mut(..len).ok_or(Error::InvalidArgument)?;
    usermem::read(address, bytes)?;
    core::str::from_utf8(bytes).map_err(|_| Error::InvalidArgument)
}

fn log(address: u64, len: u64) -> SyscallResult {
    let mut buffer = [0; MAX_LOG_LEN];
    let text = read_str(address, len, &mut buffer)?;
    let process = process::current().ok_or(Error::AccessDenied)?;
    crate::log::log_as(
        Level::Info,
        process.name(),
        format_args!("{}", text.trim_end()),
    );
    Ok(0)
}

fn memory_grow(bytes: u64) -> SyscallResult {
    let size = bytes
        .checked_next_multiple_of(PAGE_SIZE)
        .ok_or(Error::InvalidArgument)?;
    let process = process::current().ok_or(Error::AccessDenied)?;
    let mut memory = process.memory.lock();
    let start = memory.heap_end;
    if size == 0 {
        return Ok(start);
    }
    if start + size > process::USER_HEAP_END {
        return Err(Error::OutOfMemory);
    }
    let space = memory.space.as_mut().ok_or(Error::AccessDenied)?;
    process::map_zeroed(
        space,
        start,
        size,
        PageFlags::USER | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
    )?;
    memory.heap_end = start + size;
    Ok(start)
}
