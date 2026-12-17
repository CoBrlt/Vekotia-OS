//! User processes.
//!
//! A process is a program running in user mode in its own address space.
//! For now each process has exactly one thread. The kernel learns which
//! process is running from the thread identifier, so that the scheduler
//! stays unaware of processes.
//!
//! A process ends when it calls `exit`, when it causes a CPU exception, or
//! when it is killed. Termination always runs on the process's own thread:
//! a kill only marks the process and interrupts its thread, which notices
//! on its next way back to user mode.

pub mod handle;
mod loader;
pub mod usermem;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use vekotia_abi::{Error, ExitStatus, Message, label};

use crate::arch::paging::AddressSpace;
use crate::ipc::Sender;
use crate::sync::SpinLock;
use crate::task::{self, ThreadId, WaitQueue};

pub use handle::{HandleTable, Object};
pub use loader::{USER_STACK_TOP, map_zeroed};

/// End of the heap area of a process.
pub const USER_HEAP_END: u64 = loader::USER_HEAP_START + loader::USER_HEAP_MAX_SIZE;

/// Unique process identifier. The first process gets 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProcessId(pub u64);

impl fmt::Display for ProcessId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Memory of a process: its address space and the bounds of its heap.
#[derive(Debug)]
pub struct Memory {
    /// The address space; `None` once the process has exited.
    pub space: Option<AddressSpace>,
    /// End of the heap area, grown by `memory_grow`.
    pub heap_end: u64,
}

/// A user process.
#[derive(Debug)]
pub struct Process {
    id: ProcessId,
    name: String,
    thread: SpinLock<Option<ThreadId>>,
    /// Address space and heap.
    pub memory: SpinLock<Memory>,
    /// Capabilities.
    pub handles: SpinLock<HandleTable>,
    /// Channel told about the end of the process, and the badge to use.
    notify: Option<(Sender, u64)>,
    killed: AtomicBool,
    status: SpinLock<Option<ExitStatus>>,
    exited: WaitQueue,
}

/// Running processes, by thread.
static RUNNING: SpinLock<BTreeMap<ThreadId, Arc<Process>>> = SpinLock::new(BTreeMap::new());

impl Process {
    /// Identifier.
    pub fn id(&self) -> ProcessId {
        self.id
    }

    /// Name, for diagnostics.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How the process ended, or `None` while it runs.
    pub fn status(&self) -> Option<ExitStatus> {
        *self.status.lock()
    }

    /// Blocks until the process has ended and returns how.
    pub fn wait(&self) -> ExitStatus {
        let mut status = None;
        self.exited.wait_until(|| {
            status = self.status();
            status.is_some()
        });
        status.expect("the wait ends once the status is set")
    }

    /// Terminates the process. Takes effect when its thread next heads
    /// back to user mode, which an interruption of any blocking wait makes
    /// immediate.
    pub fn kill(&self) {
        if self.killed.swap(true, Ordering::AcqRel) {
            return;
        }
        let thread = *self.thread.lock();
        if let Some(thread) = thread {
            if thread == task::current_id() {
                exit_current(ExitStatus::Killed);
            }
            task::interrupt(thread);
        }
    }
}

/// Identifier of the first process, started by the kernel.
static INIT_ID: AtomicU64 = AtomicU64::new(0);

/// Starts the ELF executable `image` as a new process called `name`,
/// holding `handles`. When it ends, a
/// [`PROCESS_EXITED`](label::PROCESS_EXITED) message is sent through the
/// `notify` sender, if any, with the given badge.
pub fn spawn(
    name: &str,
    image: &[u8],
    handles: Vec<Object>,
    notify: Option<(Sender, u64)>,
) -> Result<Arc<Process>, Error> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    let loaded = loader::load(image)?;
    let process = Arc::new(Process {
        id: ProcessId(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
        name: name.into(),
        thread: SpinLock::new(None),
        memory: SpinLock::new(Memory {
            space: None,
            heap_end: loader::USER_HEAP_START,
        }),
        handles: SpinLock::new(HandleTable::with(handles)),
        notify,
        killed: AtomicBool::new(false),
        status: SpinLock::new(None),
        exited: WaitQueue::new(),
    });
    let root = loaded.space.root();
    process.memory.lock().space = Some(loaded.space);

    // The thread must not run before it is registered: hold it with a
    // flag released once `RUNNING` knows it.
    let registered = Arc::new(AtomicBool::new(false));
    let ready = registered.clone();
    let entry = loaded.entry;
    let thread = task::spawn_in("user", Some(root), move || {
        while !ready.load(Ordering::Acquire) {
            task::yield_now();
        }
        // SAFETY: the loader mapped the entry point and the stack in this
        // thread's address space, and the scheduler published its kernel
        // stack.
        unsafe { crate::arch::syscall::enter_user(entry, USER_STACK_TOP) }
    });
    *process.thread.lock() = Some(thread.id());
    RUNNING.lock().insert(thread.id(), process.clone());
    registered.store(true, Ordering::Release);

    crate::debug!("process {} ({}) started", process.id, process.name);
    Ok(process)
}

/// Starts the first process, `init`, from the initrd. It receives a
/// handle to every I/O port, which it distributes to the drivers.
#[cfg(not(feature = "ktest"))]
pub fn start_init() -> Result<Arc<Process>, Error> {
    let initrd = crate::boot::initrd().ok_or(Error::NotFound)?;
    let image = initrd.find("init").ok_or(Error::NotFound)?;
    let init = spawn("init", image.data, alloc::vec![Object::ALL_IO_PORTS], None)?;
    INIT_ID.store(init.id.0, Ordering::Relaxed);
    Ok(init)
}

/// Returns `true` if `process` is the first process.
pub fn is_init(process: &Process) -> bool {
    process.id.0 == INIT_ID.load(Ordering::Relaxed)
}

/// Returns the process the calling thread belongs to.
pub fn current() -> Option<Arc<Process>> {
    RUNNING.lock().get(&task::current_id()).cloned()
}

/// Returns the running processes, in creation order.
pub fn list() -> Vec<Arc<Process>> {
    let mut processes: Vec<_> = RUNNING.lock().values().cloned().collect();
    processes.sort_by_key(|p| p.id);
    processes
}

/// Terminates the calling process with `status`.
///
/// # Panics
///
/// Panics if the calling thread is not a process.
pub fn exit_current(status: ExitStatus) -> ! {
    let process = RUNNING
        .lock()
        .remove(&task::current_id())
        .expect("only processes exit");
    let status = *process.status.lock().get_or_insert(status);

    task::leave_address_space();
    if let Some(space) = process.memory.lock().space.take() {
        // SAFETY: the thread left the address space, and the process will
        // never run again.
        unsafe { space.destroy_user() };
    }

    // Release the capabilities: peers see closed channels.
    let handles = core::mem::take(&mut *process.handles.lock());
    drop(handles);
    if let Some((sender, badge)) = &process.notify {
        let [kind, detail] = status.to_words();
        let mut message = Message::new(label::PROCESS_EXITED)
            .with(0, process.id.0)
            .with(1, kind)
            .with(2, detail);
        message.badge = *badge;
        if sender.try_send(message).is_err() {
            crate::warn!("exit notification of process {} lost", process.id);
        }
    }

    match status {
        ExitStatus::Exited(0) => crate::debug!("process {} ({}) exited", process.id, process.name),
        status => crate::info!(
            "process {} ({}) ended: {}",
            process.id,
            process.name,
            DisplayStatus(status)
        ),
    }
    process.exited.wake_all();
    drop(process);
    task::exit()
}

/// Called before every return to user mode: terminates the process if it
/// was killed.
pub fn before_user_return() {
    if let Some(process) = current()
        && process.killed.load(Ordering::Acquire)
    {
        drop(process);
        exit_current(ExitStatus::Killed);
    }
}

/// Called when the running process causes CPU exception `vector`.
pub fn on_user_fault(vector: u64, description: fmt::Arguments<'_>) -> ! {
    let name = current().map(|p| p.name.clone()).unwrap_or_default();
    crate::warn!("process {name} faulted: {description}");
    exit_current(ExitStatus::Faulted(vector))
}

/// Human-readable [`ExitStatus`].
pub struct DisplayStatus(pub ExitStatus);

impl fmt::Display for DisplayStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ExitStatus::Exited(code) => write!(f, "exit code {code}"),
            ExitStatus::Killed => f.write_str("killed"),
            ExitStatus::Faulted(vector) => write!(f, "CPU exception {vector}"),
        }
    }
}

#[cfg(feature = "ktest")]
mod tests;
