//! System call interface between the Vekotia kernel and user programs.
//!
//! This crate is the single definition of the binary contract: system call
//! numbers, error codes, the IPC [`Message`] and the structures passed by
//! pointer. Both sides depend on it, so they cannot disagree.
//!
//! # Calling convention
//!
//! A program issues the `syscall` instruction with the number in `rax` and
//! up to five arguments in `rdi`, `rsi`, `rdx`, `r10` and `r8`. On return,
//! `rax` holds `0` or an [`Error`] code and `rdx` holds the result value.
//! `rcx` and `r11` are clobbered by the instruction; every other register
//! is preserved.
//!
//! # Handles
//!
//! A process designates kernel objects through handles: small integers
//! indexing its handle table. See [`Handle`] and the `handle_*` calls.

#![no_std]

mod message;
mod syscall;

pub use message::{MESSAGE_WORDS, Message, label};
pub use syscall::{ExitStatus, SpawnArgs, Syscall};

use core::fmt;

/// Index of a kernel object in the handle table of a process.
pub type Handle = u32;

/// Timeout value meaning "wait forever".
pub const FOREVER: u64 = u64::MAX;

/// Lowest address user programs are linked at.
pub const USER_IMAGE_BASE: u64 = 0x40_0000;

/// End (exclusive) of the user half of the address space.
pub const USER_END: u64 = 0x0000_8000_0000_0000;

/// System call error codes, returned in `rax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum Error {
    /// The system call number is unknown.
    UnknownSyscall = 1,
    /// An argument is out of range or malformed.
    InvalidArgument = 2,
    /// A pointer argument does not designate accessible user memory.
    BadAddress = 3,
    /// The handle does not exist in the caller's table.
    BadHandle = 4,
    /// The handle exists but designates another kind of object.
    WrongHandleType = 5,
    /// The handle does not grant the requested access.
    AccessDenied = 6,
    /// The kernel ran out of memory.
    OutOfMemory = 7,
    /// The other end of a channel is gone.
    Disconnected = 8,
    /// The operation did not complete before its timeout.
    TimedOut = 9,
    /// No message is pending (non-blocking receive).
    Empty = 10,
    /// The requested module does not exist in the initrd.
    NotFound = 11,
    /// The executable is not a valid program.
    BadExecutable = 12,
    /// A fixed limit was reached (handles, processes...).
    LimitReached = 13,
}

impl Error {
    /// Decodes a non-zero `rax` value.
    pub const fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            1 => Self::UnknownSyscall,
            2 => Self::InvalidArgument,
            3 => Self::BadAddress,
            4 => Self::BadHandle,
            5 => Self::WrongHandleType,
            6 => Self::AccessDenied,
            7 => Self::OutOfMemory,
            8 => Self::Disconnected,
            9 => Self::TimedOut,
            10 => Self::Empty,
            11 => Self::NotFound,
            12 => Self::BadExecutable,
            13 => Self::LimitReached,
            _ => return None,
        })
    }

    /// Short description.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownSyscall => "unknown system call",
            Self::InvalidArgument => "invalid argument",
            Self::BadAddress => "bad address",
            Self::BadHandle => "bad handle",
            Self::WrongHandleType => "wrong handle type",
            Self::AccessDenied => "access denied",
            Self::OutOfMemory => "out of memory",
            Self::Disconnected => "disconnected",
            Self::TimedOut => "timed out",
            Self::Empty => "no message",
            Self::NotFound => "not found",
            Self::BadExecutable => "bad executable",
            Self::LimitReached => "limit reached",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_round_trip() {
        for code in 1..=13 {
            let error = Error::from_code(code).unwrap();
            assert_eq!(error as u64, code);
        }
        assert_eq!(Error::from_code(0), None);
        assert_eq!(Error::from_code(14), None);
    }
}
