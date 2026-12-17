//! Thread control blocks.

use alloc::boxed::Box;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::arch::context;
use crate::mm::stack::KernelStack;
use crate::mm::{PhysAddr, VirtAddr};

/// Unique thread identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThreadId(u64);

impl ThreadId {
    fn allocate() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl fmt::Display for ThreadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Scheduling state of a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    /// Waiting for the CPU.
    Ready,
    /// Running on the CPU.
    Running,
    /// Waiting for an event.
    Blocked,
    /// Finished; its resources are released after the next switch.
    Dead,
}

/// A kernel thread.
#[derive(Debug)]
pub struct Thread {
    /// Identifier.
    pub id: ThreadId,
    /// Name, for diagnostics.
    pub name: &'static str,
    /// Scheduling state.
    pub state: ThreadState,
    /// Stack pointer saved while the thread is not running.
    pub saved_rsp: u64,
    /// Set by [`interrupt`](super::interrupt): interruptible waits fail.
    pub interrupted: bool,
    /// Address space the thread runs in; `None` for the kernel's.
    pub root: Option<PhysAddr>,
    /// Own stack; `None` for the boot thread, which runs on the stack set
    /// up by the bootloader.
    _stack: Option<KernelStack>,
}

impl Thread {
    /// Creates a ready thread that will run `body` on a fresh stack.
    pub fn new(name: &'static str, body: Box<dyn FnOnce() + Send>) -> Option<Box<Self>> {
        let stack = KernelStack::new()?;
        let body = Box::into_raw(Box::new(body)) as u64;
        // SAFETY: the stack is mapped, unused and its top is page aligned.
        let saved_rsp = unsafe { context::prepare_stack(stack.top(), body, 0) };
        Some(Box::new(Self {
            id: ThreadId::allocate(),
            name,
            state: ThreadState::Ready,
            saved_rsp,
            interrupted: false,
            root: None,
            _stack: Some(stack),
        }))
    }

    /// Top of the thread's own kernel stack, if it has one.
    pub fn kernel_stack_top(&self) -> Option<VirtAddr> {
        self._stack.as_ref().map(KernelStack::top)
    }

    /// Describes the code currently running as a thread.
    pub fn bootstrap(name: &'static str) -> Box<Self> {
        Box::new(Self {
            id: ThreadId::allocate(),
            name,
            state: ThreadState::Running,
            saved_rsp: 0,
            interrupted: false,
            root: None,
            _stack: None,
        })
    }
}
