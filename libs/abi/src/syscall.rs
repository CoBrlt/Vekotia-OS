//! System call numbers and argument structures.

use crate::Handle;

/// System call numbers, passed in `rax`.
///
/// The arguments are listed in register order (`rdi`, `rsi`, `rdx`, `r10`,
/// `r8`); "→" gives the value returned in `rdx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum Syscall {
    /// `exit(code)`: terminates the calling process. Never returns.
    Exit = 0,
    /// `yield()`: gives up the rest of the time slice.
    Yield = 1,
    /// `sleep(ms)`: blocks for at least `ms` milliseconds.
    Sleep = 2,
    /// `log(ptr, len)`: writes a UTF-8 line to the kernel log.
    Log = 3,
    /// `uptime()` → milliseconds since the timer started.
    Uptime = 4,
    /// `channel_create(capacity)` → `sender | receiver << 32`: creates a
    /// channel and returns a handle to each end.
    ChannelCreate = 5,
    /// `send(handle, message_ptr)`: sends the [`Message`](crate::Message)
    /// at `message_ptr`, blocking while the channel is full. The kernel
    /// sets its badge from the handle.
    Send = 6,
    /// `recv(handle, message_ptr, timeout_ms)`: receives a message into
    /// `message_ptr`. A timeout of 0 polls; [`FOREVER`](crate::FOREVER)
    /// waits without limit.
    Recv = 7,
    /// `handle_dup(handle, badge)` → new handle to the same object. A
    /// non-zero `badge` badges a copy of an unbadged sender.
    HandleDup = 8,
    /// `handle_close(handle)`: removes a handle from the table.
    HandleClose = 9,
    /// `process_spawn(args_ptr)` → `handle | process_id << 32`: starts a
    /// program from the initrd, described by a [`SpawnArgs`], and returns
    /// a handle to the new process and its identifier.
    ProcessSpawn = 10,
    /// `process_kill(handle)`: terminates a process.
    ProcessKill = 11,
    /// `ioport_read(handle, port, width)` → value: reads an I/O port the
    /// handle grants access to. `width` is 1, 2 or 4 bytes.
    IoPortRead = 12,
    /// `ioport_write(handle, port, width, value)`: writes an I/O port.
    IoPortWrite = 13,
    /// `ioport_grant(handle, first, count)` → handle: creates a handle to
    /// a sub-range of the ports `handle` grants.
    IoPortGrant = 14,
    /// `module_read(name_ptr, name_len, buf_ptr, buf_len)` → size of the
    /// module: copies the start of an initrd file into the buffer.
    ModuleRead = 15,
    /// `memory_grow(bytes)` → address: extends the process heap area by
    /// `bytes` (rounded up to pages) of zeroed memory and returns the
    /// address of the new part.
    MemoryGrow = 16,
    /// `shutdown(success)`: stops the machine. Reserved to the first
    /// process.
    Shutdown = 17,
}

impl Syscall {
    /// Decodes a system call number.
    pub const fn from_number(number: u64) -> Option<Self> {
        Some(match number {
            0 => Self::Exit,
            1 => Self::Yield,
            2 => Self::Sleep,
            3 => Self::Log,
            4 => Self::Uptime,
            5 => Self::ChannelCreate,
            6 => Self::Send,
            7 => Self::Recv,
            8 => Self::HandleDup,
            9 => Self::HandleClose,
            10 => Self::ProcessSpawn,
            11 => Self::ProcessKill,
            12 => Self::IoPortRead,
            13 => Self::IoPortWrite,
            14 => Self::IoPortGrant,
            15 => Self::ModuleRead,
            16 => Self::MemoryGrow,
            17 => Self::Shutdown,
            _ => return None,
        })
    }
}

/// Arguments of [`Syscall::ProcessSpawn`].
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct SpawnArgs {
    /// Name of the program in the initrd (UTF-8).
    pub module_ptr: u64,
    /// Length of the module name.
    pub module_len: u64,
    /// Name of the process, for diagnostics (UTF-8).
    pub name_ptr: u64,
    /// Length of the process name.
    pub name_len: u64,
    /// Array of handles of the caller copied, in order, into the handle
    /// table of the new process.
    pub handles_ptr: u64,
    /// Number of handles to copy.
    pub handles_len: u64,
    /// Sender handle that receives a
    /// [`PROCESS_EXITED`](crate::label::PROCESS_EXITED) message when the
    /// process terminates, or [`SpawnArgs::NO_NOTIFY`].
    pub notify: Handle,
    /// Reserved, 0.
    pub reserved: u32,
}

impl SpawnArgs {
    /// No exit notification.
    pub const NO_NOTIFY: Handle = Handle::MAX;
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitStatus {
    /// The process called `exit` with this code.
    Exited(u64),
    /// Another process killed it.
    Killed,
    /// It caused the CPU exception with this vector.
    Faulted(u64),
}

impl ExitStatus {
    /// Encodes the status in two message words.
    pub const fn to_words(self) -> [u64; 2] {
        match self {
            Self::Exited(code) => [0, code],
            Self::Killed => [1, 0],
            Self::Faulted(vector) => [2, vector],
        }
    }

    /// Decodes two message words.
    pub const fn from_words(words: [u64; 2]) -> Option<Self> {
        match words {
            [0, code] => Some(Self::Exited(code)),
            [1, _] => Some(Self::Killed),
            [2, vector] => Some(Self::Faulted(vector)),
            _ => None,
        }
    }

    /// Returns `true` for a clean exit with code 0.
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Exited(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip() {
        for number in 0..=17 {
            assert_eq!(Syscall::from_number(number).unwrap() as u64, number);
        }
        assert_eq!(Syscall::from_number(18), None);
    }

    #[test]
    fn exit_status_round_trips() {
        for status in [
            ExitStatus::Exited(0),
            ExitStatus::Exited(42),
            ExitStatus::Killed,
            ExitStatus::Faulted(14),
        ] {
            assert_eq!(ExitStatus::from_words(status.to_words()), Some(status));
        }
        assert_eq!(ExitStatus::from_words([3, 0]), None);
    }

    #[test]
    fn spawn_args_layout() {
        assert_eq!(core::mem::size_of::<SpawnArgs>(), 56);
    }
}
