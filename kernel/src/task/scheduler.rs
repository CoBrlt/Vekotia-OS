//! Round-robin scheduler.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use super::thread::{Thread, ThreadId, ThreadState};
use super::{Stats, TIME_SLICE_TICKS};
use crate::arch;
use crate::arch::paging::AddressSpace;
use crate::mm::PhysAddr;
use crate::sync::{SpinLock, SpinLockGuard};

/// Scheduler state.
#[derive(Debug)]
pub struct Scheduler {
    current: Option<Box<Thread>>,
    /// The idle thread, when it is not running.
    idle: Option<Box<Thread>>,
    idle_id: Option<ThreadId>,
    ready: VecDeque<Box<Thread>>,
    blocked: BTreeMap<ThreadId, Box<Thread>>,
    /// `(wake-up tick, thread)` pairs of sleeping threads.
    sleeping: Vec<(u64, ThreadId)>,
    /// A thread that exited; freed by the next thread to run.
    zombie: Option<Box<Thread>>,
    slice_end: u64,
    switches: u64,
    /// Address space currently loaded in CR3.
    active_root: Option<PhysAddr>,
}

static SCHEDULER: SpinLock<Scheduler> = SpinLock::new(Scheduler {
    current: None,
    idle: None,
    idle_id: None,
    ready: VecDeque::new(),
    blocked: BTreeMap::new(),
    sleeping: Vec::new(),
    zombie: None,
    slice_end: 0,
    switches: 0,
    active_root: None,
});

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Locks the scheduler. Interrupts must be disabled.
pub fn lock() -> SpinLockGuard<'static, Scheduler> {
    debug_assert!(!arch::interrupts::are_enabled());
    SCHEDULER.lock()
}

/// Returns `true` once [`init`] has run.
pub fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Adopts the boot context as the `kmain` thread and creates the idle
/// thread.
pub fn init() {
    let idle = Thread::new(
        "idle",
        Box::new(|| {
            loop {
                arch::wait_for_interrupt();
            }
        }),
    )
    .expect("cannot allocate the idle thread");

    arch::interrupts::without_interrupts(|| {
        let mut scheduler = lock();
        assert!(scheduler.current.is_none(), "scheduler initialised twice");
        scheduler.idle_id = Some(idle.id);
        scheduler.idle = Some(idle);
        scheduler.current = Some(Thread::bootstrap("kmain"));
    });
    RUNNING.store(true, Ordering::Release);
    crate::info!("round-robin, {} ticks per slice", TIME_SLICE_TICKS);
}

impl Scheduler {
    /// Makes a new thread runnable.
    pub fn enqueue(&mut self, thread: Box<Thread>) {
        self.ready.push_back(thread);
    }

    /// Identifier of the running thread.
    pub fn current_id(&self) -> ThreadId {
        self.current.as_ref().expect("scheduler is initialised").id
    }

    /// Moves a blocked thread to the ready queue. Returns `false`, doing
    /// nothing, if the thread is not blocked.
    pub fn wake(&mut self, id: ThreadId) -> bool {
        match self.blocked.remove(&id) {
            Some(mut thread) => {
                thread.state = ThreadState::Ready;
                self.ready.push_back(thread);
                true
            }
            None => false,
        }
    }

    /// Records that the current thread wants to be woken at tick `wake_at`.
    pub fn sleep_until(&mut self, wake_at: u64) {
        let id = self.current_id();
        self.sleeping.push((wake_at, id));
    }

    /// Forgets the pending wake-up times of thread `id`.
    pub fn cancel_sleep(&mut self, id: ThreadId) {
        self.sleeping.retain(|&(_, sleeper)| sleeper != id);
    }

    /// Marks thread `id` as interrupted and wakes it if it is blocked:
    /// its current and future interruptible waits fail. Returns `false` if
    /// the thread does not exist.
    pub fn interrupt(&mut self, id: ThreadId) -> bool {
        let thread = core::iter::once(self.current.as_deref_mut())
            .flatten()
            .chain(self.ready.iter_mut().map(|t| &mut **t))
            .chain(self.blocked.values_mut().map(|t| &mut **t))
            .find(|t| t.id == id);
        match thread {
            Some(thread) => {
                thread.interrupted = true;
                self.wake(id);
                true
            }
            None => false,
        }
    }

    /// Moves the current thread back to the kernel address space, so that
    /// its own can be destroyed.
    pub fn leave_address_space(&mut self) {
        self.current
            .as_mut()
            .expect("scheduler is initialised")
            .root = None;
        if self.active_root.take().is_some() {
            // SAFETY: the kernel address space is permanent.
            unsafe { AddressSpace::activate(AddressSpace::kernel().root()) };
        }
    }

    /// Returns `true` if the current thread has been interrupted.
    pub fn current_interrupted(&self) -> bool {
        self.current.as_ref().is_some_and(|t| t.interrupted)
    }

    /// Accounts for a timer tick. Returns `true` if the current thread
    /// should be preempted.
    pub fn tick(&mut self, now: u64) -> bool {
        let mut i = 0;
        while i < self.sleeping.len() {
            if self.sleeping[i].0 <= now {
                let (_, id) = self.sleeping.swap_remove(i);
                self.wake(id);
            } else {
                i += 1;
            }
        }
        let idle = self.current.as_ref().map(|t| t.id) == self.idle_id;
        !self.ready.is_empty() && (idle || now >= self.slice_end)
    }

    /// Returns statistics.
    pub fn stats(&self) -> Stats {
        let threads = usize::from(self.current.is_some())
            + usize::from(self.idle.is_some())
            + self.ready.len()
            + self.blocked.len()
            + usize::from(self.zombie.is_some());
        Stats {
            threads,
            switches: self.switches,
        }
    }
}

/// Puts the current thread in `state` and runs the next ready thread. If
/// `state` is [`ThreadState::Ready`] and no other thread is ready, returns
/// immediately. Interrupts must be disabled.
pub fn schedule(state: ThreadState) {
    debug_assert!(!arch::interrupts::are_enabled());
    let mut scheduler = lock();

    let next = match scheduler.ready.pop_front() {
        Some(next) => next,
        None if state == ThreadState::Ready => return,
        None => scheduler.idle.take().expect("the idle thread never blocks"),
    };

    let mut prev = scheduler.current.take().expect("scheduler is initialised");
    prev.state = state;
    let save: *mut u64 = &mut prev.saved_rsp;
    let is_idle = Some(prev.id) == scheduler.idle_id;
    match state {
        ThreadState::Ready if is_idle => scheduler.idle = Some(prev),
        ThreadState::Ready => scheduler.ready.push_back(prev),
        ThreadState::Blocked => {
            assert!(!is_idle, "the idle thread cannot block");
            scheduler.blocked.insert(prev.id, prev);
        }
        ThreadState::Dead => {
            assert!(scheduler.zombie.is_none(), "previous zombie not reaped");
            scheduler.zombie = Some(prev);
        }
        ThreadState::Running => unreachable!("cannot switch to the running state"),
    }

    let mut next = next;
    next.state = ThreadState::Running;
    let load = next.saved_rsp;
    if let Some(top) = next.kernel_stack_top() {
        arch::syscall::set_kernel_stack(top.as_u64());
    }
    if next.root != scheduler.active_root {
        let root = next.root.unwrap_or_else(|| AddressSpace::kernel().root());
        // SAFETY: a thread's address space outlives the thread, and the
        // kernel's is permanent.
        unsafe { AddressSpace::activate(root) };
        scheduler.active_root = next.root;
    }
    scheduler.current = Some(next);
    scheduler.slice_end = crate::time::ticks() + TIME_SLICE_TICKS;
    scheduler.switches += 1;
    drop(scheduler);

    // SAFETY: interrupts are disabled; `save` points into a boxed thread
    // that stays alive while suspended (zombies are only freed by
    // `finish_switch` once another thread runs).
    unsafe { arch::context::switch(save, load) };
    finish_switch();
}

/// Completes a switch on the side of the thread that now runs: frees the
/// thread that exited, if any.
pub fn finish_switch() {
    let zombie = lock().zombie.take();
    if let Some(thread) = zombie {
        crate::debug!("thread {} ({}) exited", thread.id, thread.name);
    }
}
