//! Processes and the initrd.

use alloc::vec;
use alloc::vec::Vec;

use vekotia_abi::{Handle, SpawnArgs, Syscall};

use crate::ipc::Sender;
use crate::{Result, syscall};

/// Terminates the calling process with `code`.
pub fn exit(code: u64) -> ! {
    let _ = syscall::call(Syscall::Exit, [code, 0, 0, 0, 0]);
    unreachable!("exit returned")
}

/// A child process.
#[derive(Debug)]
pub struct Process {
    handle: Handle,
    id: u64,
}

impl Process {
    /// The handle.
    pub const fn handle(&self) -> Handle {
        self.handle
    }

    /// The process identifier, as found in exit notifications.
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Terminates the process.
    pub fn kill(&self) -> Result<()> {
        syscall::call(Syscall::ProcessKill, [u64::from(self.handle), 0, 0, 0, 0]).map(drop)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = syscall::call(Syscall::HandleClose, [u64::from(self.handle), 0, 0, 0, 0]);
    }
}

/// Starts program `module` of the initrd as a process named `name`. The
/// child receives copies of `handles`, as its handles 0, 1... When it ends,
/// `notify` (if given) receives a
/// [`PROCESS_EXITED`](crate::abi::label::PROCESS_EXITED) message.
pub fn spawn(
    module: &str,
    name: &str,
    handles: &[Handle],
    notify: Option<&Sender>,
) -> Result<Process> {
    let args = SpawnArgs {
        module_ptr: module.as_ptr() as u64,
        module_len: module.len() as u64,
        name_ptr: name.as_ptr() as u64,
        name_len: name.len() as u64,
        handles_ptr: handles.as_ptr() as u64,
        handles_len: handles.len() as u64,
        notify: notify.map_or(SpawnArgs::NO_NOTIFY, Sender::handle),
        reserved: 0,
    };
    // SAFETY: the kernel only reads `args` and the memory it points to.
    unsafe { syscall::syscall(Syscall::ProcessSpawn, [&raw const args as u64, 0, 0, 0, 0]) }.map(
        |value| Process {
            handle: value as Handle,
            id: value >> 32,
        },
    )
}

/// Reads file `name` of the initrd.
pub fn read_module(name: &str) -> Result<Vec<u8>> {
    let read = |buffer: &mut [u8]| {
        // SAFETY: the kernel writes at most `buffer.len()` bytes into it.
        unsafe {
            syscall::syscall(
                Syscall::ModuleRead,
                [
                    name.as_ptr() as u64,
                    name.len() as u64,
                    buffer.as_mut_ptr() as u64,
                    buffer.len() as u64,
                    0,
                ],
            )
        }
    };
    let size = read(&mut [])? as usize;
    let mut data = vec![0; size];
    read(&mut data)?;
    Ok(data)
}

/// Stops the machine. Only the first process may do so.
pub fn shutdown(success: bool) -> Result<()> {
    syscall::call(Syscall::Shutdown, [u64::from(success), 0, 0, 0, 0]).map(drop)
}
