//! System call handlers.
//!
//! The architecture entry code calls [`handle`] with the system call
//! number and raw arguments, as described in the `vekotia-abi` crate, and
//! returns the result to user mode.

use alloc::sync::Arc;
use alloc::vec::Vec;

use vekotia_abi::{Error, ExitStatus, FOREVER, Handle, Message, SpawnArgs, Syscall};
use vekotia_bootinfo::layout::PAGE_SIZE;

use crate::arch::paging::PageFlags;
use crate::ipc::{self, RecvError, SendError};
use crate::log::Level;
use crate::process::{self, Object, Process, usermem};
use crate::task::{self, Wait};

/// Longest line accepted by `log`.
const MAX_LOG_LEN: usize = 256;

/// Largest channel capacity a process can request.
const MAX_CHANNEL_CAPACITY: u64 = 256;

/// Longest module or process name.
const MAX_NAME_LEN: usize = 48;

/// Most handles passed to a new process.
const MAX_SPAWN_HANDLES: usize = 32;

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
        Syscall::ChannelCreate => channel_create(args[0]),
        Syscall::Send => send(args[0], args[1]),
        Syscall::Recv => recv(args[0], args[1], args[2]),
        Syscall::HandleDup => handle_dup(args[0], args[1]),
        Syscall::HandleClose => {
            current()?.handles.lock().remove(args[0])?;
            Ok(0)
        }
        Syscall::ProcessSpawn => process_spawn(args[0]),
        Syscall::ProcessKill => {
            let Object::Process(target) = object(args[0])? else {
                return Err(Error::WrongHandleType);
            };
            target.kill();
            Ok(0)
        }
        Syscall::IoPortRead => ioport_read(args[0], args[1], args[2]),
        Syscall::IoPortWrite => ioport_write(args[0], args[1], args[2], args[3]),
        Syscall::IoPortGrant => ioport_grant(args[0], args[1], args[2]),
        Syscall::ModuleRead => module_read(args[0], args[1], args[2], args[3]),
        Syscall::MemoryGrow => memory_grow(args[0]),
        Syscall::Shutdown => shutdown(args[0]),
    }
}

/// The calling process.
fn current() -> Result<Arc<Process>, Error> {
    process::current().ok_or(Error::AccessDenied)
}

/// A copy of the object designated by `handle` in the calling process.
/// Copying lets blocking operations run without the table locked.
fn object(handle: u64) -> Result<Object, Error> {
    current()?.handles.lock().get(handle).cloned()
}

/// Adds `object` to the handles of the calling process.
fn insert(object: Object) -> Result<Handle, Error> {
    current()?.handles.lock().insert(object)
}

fn channel_create(capacity: u64) -> SyscallResult {
    if !(1..=MAX_CHANNEL_CAPACITY).contains(&capacity) {
        return Err(Error::InvalidArgument);
    }
    let (sender, receiver) = ipc::channel(capacity as usize);
    let process = current()?;
    let mut handles = process.handles.lock();
    let sender = handles.insert(Object::Sender { sender, badge: 0 })?;
    match handles.insert(Object::Receiver(Arc::new(receiver))) {
        Ok(receiver) => Ok(u64::from(sender) | u64::from(receiver) << 32),
        Err(error) => {
            handles.remove(u64::from(sender))?;
            Err(error)
        }
    }
}

fn send(handle: u64, message_ptr: u64) -> SyscallResult {
    let Object::Sender { sender, badge } = object(handle)? else {
        return Err(Error::WrongHandleType);
    };
    let mut message: Message = usermem::read_value(message_ptr)?;
    message.badge = badge;
    match sender.send_with(message, Wait::INTERRUPTIBLE) {
        Ok(()) => Ok(0),
        Err(SendError::Disconnected(_)) => Err(Error::Disconnected),
        // Interrupted: the process is being killed.
        Err(SendError::Full(_) | SendError::Interrupted(_)) => Err(Error::TimedOut),
    }
}

fn recv(handle: u64, message_ptr: u64, timeout_ms: u64) -> SyscallResult {
    let Object::Receiver(receiver) = object(handle)? else {
        return Err(Error::WrongHandleType);
    };
    // Check the destination first: a received message must not be lost.
    usermem::write_value(message_ptr, &Message::default())?;
    let wait = match timeout_ms {
        FOREVER => Wait::INTERRUPTIBLE,
        ms => Wait::timeout_ms(ms),
    };
    match receiver.recv_with(wait) {
        Ok(message) => {
            usermem::write_value(message_ptr, &message)?;
            Ok(0)
        }
        Err(RecvError::Disconnected) => Err(Error::Disconnected),
        Err(RecvError::TimedOut) if timeout_ms == 0 => Err(Error::Empty),
        Err(RecvError::Empty | RecvError::TimedOut | RecvError::Interrupted) => {
            Err(Error::TimedOut)
        }
    }
}

fn handle_dup(handle: u64, badge: u64) -> SyscallResult {
    let object = match (object(handle)?, badge) {
        (object, 0) => object,
        (Object::Sender { sender, badge: 0 }, badge) => Object::Sender { sender, badge },
        // Only unbadged senders can be badged, and only once.
        _ => return Err(Error::InvalidArgument),
    };
    insert(object).map(u64::from)
}

fn process_spawn(args_ptr: u64) -> SyscallResult {
    let args: SpawnArgs = usermem::read_value(args_ptr)?;
    let mut module = [0; MAX_NAME_LEN];
    let module = read_str(args.module_ptr, args.module_len, &mut module)?;
    let mut name = [0; MAX_NAME_LEN];
    let name = read_str(args.name_ptr, args.name_len, &mut name)?;

    let count = usize::try_from(args.handles_len)
        .ok()
        .filter(|&count| count <= MAX_SPAWN_HANDLES)
        .ok_or(Error::InvalidArgument)?;
    let mut handles = [0 as Handle; MAX_SPAWN_HANDLES];
    // SAFETY: reading the bytes of plain integers.
    let bytes = unsafe {
        core::slice::from_raw_parts_mut(
            handles.as_mut_ptr().cast::<u8>(),
            count * size_of::<Handle>(),
        )
    };
    usermem::read(args.handles_ptr, bytes)?;

    let parent = current()?;
    let (objects, notify) = {
        let table = parent.handles.lock();
        let objects = handles[..count]
            .iter()
            .map(|&handle| table.get(u64::from(handle)).cloned())
            .collect::<Result<Vec<_>, _>>()?;
        let notify = match args.notify {
            SpawnArgs::NO_NOTIFY => None,
            handle => match table.get(u64::from(handle))? {
                Object::Sender { sender, badge } => Some((sender.clone(), *badge)),
                _ => return Err(Error::WrongHandleType),
            },
        };
        (objects, notify)
    };

    let initrd = crate::boot::initrd().ok_or(Error::NotFound)?;
    let image = initrd.find(module).ok_or(Error::NotFound)?;
    let child = process::spawn(name, image.data, objects, notify)?;
    match parent.handles.lock().insert(Object::Process(child.clone())) {
        Ok(handle) => Ok(u64::from(handle) | child.id().0 << 32),
        Err(error) => {
            child.kill();
            Err(error)
        }
    }
}

fn ioport_read(handle: u64, port: u64, width: u64) -> SyscallResult {
    object(handle)?.allows_ports(port, width)?;
    // SAFETY: the process holds a capability for these ports, granted by
    // whoever owns the device behind them.
    unsafe { crate::arch::port::read(port as u16, width as u8) }
        .map(u64::from)
        .ok_or(Error::InvalidArgument)
}

fn ioport_write(handle: u64, port: u64, width: u64, value: u64) -> SyscallResult {
    object(handle)?.allows_ports(port, width)?;
    let value = u32::try_from(value).map_err(|_| Error::InvalidArgument)?;
    // SAFETY: as in `ioport_read`.
    if unsafe { crate::arch::port::write(port as u16, width as u8, value) } {
        Ok(0)
    } else {
        Err(Error::InvalidArgument)
    }
}

fn ioport_grant(handle: u64, first: u64, count: u64) -> SyscallResult {
    if count == 0 {
        return Err(Error::InvalidArgument);
    }
    object(handle)?.allows_ports(first, count)?;
    insert(Object::IoPorts {
        first: first as u16,
        count: count as u32,
    })
    .map(u64::from)
}

fn module_read(name_ptr: u64, name_len: u64, buffer_ptr: u64, buffer_len: u64) -> SyscallResult {
    let mut name = [0; MAX_NAME_LEN];
    let name = read_str(name_ptr, name_len, &mut name)?;
    let initrd = crate::boot::initrd().ok_or(Error::NotFound)?;
    let file = initrd.find(name).ok_or(Error::NotFound)?;
    let len = file
        .data
        .len()
        .min(usize::try_from(buffer_len).unwrap_or(usize::MAX));
    usermem::write(buffer_ptr, &file.data[..len])?;
    Ok(file.data.len() as u64)
}

fn shutdown(success: u64) -> SyscallResult {
    let process = current()?;
    if !process::is_init(&process) {
        return Err(Error::AccessDenied);
    }
    crate::info!(
        "shutdown requested by {} ({})",
        process.name(),
        if success != 0 { "success" } else { "failure" }
    );
    crate::arch::shutdown(success != 0)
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
