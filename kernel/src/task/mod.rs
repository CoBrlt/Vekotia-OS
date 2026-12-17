//! Kernel threads and scheduling.
//!
//! Threads are preemptively scheduled in round-robin order: the timer
//! interrupt ends the running thread's time slice. A thread can also yield,
//! sleep, block on a [`WaitQueue`], or exit.
//!
//! The scheduler currently runs on the bootstrap processor only. Its state
//! is protected by a lock taken with interrupts disabled; on a single CPU
//! this also makes "enqueue on a wait queue, then block" atomic.

mod scheduler;
mod thread;
mod wait;

use alloc::boxed::Box;
use alloc::sync::Arc;

pub use thread::{ThreadId, ThreadState};
pub use wait::{Wait, WaitError, WaitQueue};

use crate::arch::interrupts::without_interrupts;
use crate::mm::PhysAddr;
use thread::Thread;

/// Length of a time slice, in timer ticks.
const TIME_SLICE_TICKS: u64 = 2;

/// Turns the boot context into the first thread and creates the idle
/// thread. Must run before any other function of this module.
pub fn init() {
    scheduler::init();
}

/// Spawns a kernel thread running `f`.
///
/// # Panics
///
/// Panics if no stack can be allocated.
pub fn spawn(name: &'static str, f: impl FnOnce() + Send + 'static) -> JoinHandle {
    spawn_in(name, None, f)
}

/// Spawns a thread running `f` in the address space whose root table is
/// `root` (`None`: the kernel's). The address space must outlive the
/// thread, or the thread must leave it first with
/// [`leave_address_space`].
///
/// # Panics
///
/// Panics if no stack can be allocated.
pub fn spawn_in(
    name: &'static str,
    root: Option<PhysAddr>,
    f: impl FnOnce() + Send + 'static,
) -> JoinHandle {
    let completion = Arc::new(Completion::default());
    let done = completion.clone();
    let body: Box<dyn FnOnce() + Send> = Box::new(move || {
        f();
        done.finished
            .store(true, core::sync::atomic::Ordering::Release);
        done.waiters.wake_all();
    });
    let mut thread = Thread::new(name, body).expect("cannot allocate a kernel stack");
    thread.root = root;
    let id = thread.id;
    without_interrupts(|| scheduler::lock().enqueue(thread));
    JoinHandle { id, completion }
}

/// Gives up the rest of the time slice to the next ready thread, if any.
pub fn yield_now() {
    without_interrupts(|| scheduler::schedule(ThreadState::Ready));
}

/// Blocks the calling thread for at least `ms` milliseconds.
pub fn sleep_ms(ms: u64) {
    let wait = Wait {
        interruptible: false,
        ..Wait::timeout_ms(ms.max(1))
    };
    let result = WaitQueue::new().wait(|| false, wait);
    debug_assert_eq!(result, Err(WaitError::TimedOut));
}

/// Like [`sleep_ms`], but returns early with `Err` if the thread is
/// interrupted.
pub fn sleep_ms_interruptible(ms: u64) -> Result<(), WaitError> {
    match WaitQueue::new().wait(|| false, Wait::timeout_ms(ms.max(1))) {
        Err(WaitError::TimedOut) => Ok(()),
        other => other.and(Err(WaitError::Interrupted)),
    }
}

/// Interrupts thread `id`: its interruptible waits, current and future,
/// fail with [`WaitError::Interrupted`]. Used to terminate processes.
/// Returns `false` if the thread does not exist.
pub fn interrupt(id: ThreadId) -> bool {
    without_interrupts(|| scheduler::lock().interrupt(id))
}

/// Terminates the calling thread.
pub fn exit() -> ! {
    without_interrupts(|| scheduler::schedule(ThreadState::Dead));
    unreachable!("a dead thread was scheduled again");
}

/// Moves the calling thread to the kernel address space.
pub fn leave_address_space() {
    without_interrupts(|| scheduler::lock().leave_address_space());
}

/// Identifier of the calling thread.
pub fn current_id() -> ThreadId {
    without_interrupts(|| scheduler::lock().current_id())
}

/// Called by the timer interrupt, with interrupts disabled.
pub fn on_tick(now: u64) {
    if scheduler::is_running() && scheduler::lock().tick(now) {
        scheduler::schedule(ThreadState::Ready);
    }
}

/// Entry point of every new thread, reached from the context switch
/// trampoline with the raw parts of its boxed body.
pub extern "sysv64" fn thread_entry(body_ptr: u64, _unused: u64) -> ! {
    scheduler::finish_switch();
    crate::arch::interrupts::enable();
    // SAFETY: `Thread::new` leaked exactly this box for this thread.
    let body = unsafe { Box::from_raw(body_ptr as *mut Box<dyn FnOnce() + Send>) };
    body();
    exit()
}

#[derive(Debug, Default)]
struct Completion {
    finished: core::sync::atomic::AtomicBool,
    waiters: WaitQueue,
}

/// Handle to a spawned thread.
#[derive(Debug)]
pub struct JoinHandle {
    id: ThreadId,
    completion: Arc<Completion>,
}

impl JoinHandle {
    /// Identifier of the thread.
    pub fn id(&self) -> ThreadId {
        self.id
    }

    /// Returns `true` once the thread body has returned.
    pub fn is_finished(&self) -> bool {
        self.completion
            .finished
            .load(core::sync::atomic::Ordering::Acquire)
    }

    /// Blocks until the thread body has returned.
    pub fn join(self) {
        let completion = &self.completion;
        completion.waiters.wait_until(|| self.is_finished());
    }
}

/// Snapshot of the scheduler state, for diagnostics.
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    /// Threads alive, including the idle thread.
    pub threads: usize,
    /// Context switches since boot.
    pub switches: u64,
}

/// Returns scheduler statistics.
pub fn stats() -> Stats {
    without_interrupts(|| scheduler::lock().stats())
}

#[cfg(feature = "ktest")]
mod tests;
