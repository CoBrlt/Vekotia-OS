//! Wait queues.

use alloc::collections::VecDeque;

use super::scheduler;
use super::thread::{ThreadId, ThreadState};
use crate::arch::interrupts::without_interrupts;
use crate::sync::SpinLock;

/// Why a wait ended without its condition being met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitError {
    /// The deadline passed.
    TimedOut,
    /// The thread was interrupted, see [`interrupt`](super::interrupt).
    Interrupted,
}

/// How long a thread accepts to wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    /// Tick at which the wait times out; `None` waits forever.
    pub deadline: Option<u64>,
    /// Whether [`interrupt`](super::interrupt) ends the wait.
    pub interruptible: bool,
}

impl Wait {
    /// Waits forever and ignores interruptions.
    pub const FOREVER: Self = Self {
        deadline: None,
        interruptible: false,
    };

    /// Waits until the condition holds or the thread is interrupted.
    pub const INTERRUPTIBLE: Self = Self {
        deadline: None,
        interruptible: true,
    };

    /// Waits for at most `ms` milliseconds (rounded up to whole ticks),
    /// or until the thread is interrupted. `ms == 0` only polls.
    pub fn timeout_ms(ms: u64) -> Self {
        let now = crate::time::ticks();
        let deadline = if ms == 0 {
            now
        } else {
            // One extra tick: the current one is already partly elapsed.
            now + (ms * crate::arch::TIMER_HZ).div_ceil(1000) + 1
        };
        Self {
            deadline: Some(deadline),
            interruptible: true,
        }
    }
}

/// A set of threads waiting for a condition.
#[derive(Debug, Default)]
pub struct WaitQueue {
    waiters: SpinLock<VecDeque<ThreadId>>,
}

impl WaitQueue {
    /// Creates an empty queue.
    pub const fn new() -> Self {
        Self {
            waiters: SpinLock::new(VecDeque::new()),
        }
    }

    /// Blocks the calling thread until `condition` returns `true`.
    pub fn wait_until(&self, condition: impl FnMut() -> bool) {
        self.wait(condition, Wait::FOREVER)
            .expect("an uninterruptible wait without deadline cannot fail");
    }

    /// Blocks the calling thread until `condition` returns `true`, the
    /// deadline of `wait` passes or, if allowed, the thread is
    /// interrupted. The condition is checked first, so a satisfied
    /// condition always wins.
    ///
    /// The condition is evaluated with interrupts disabled, and the thread
    /// registers itself before blocking without re-enabling them, so a
    /// wake-up cannot be lost on a single CPU. The condition must not block.
    pub fn wait(&self, mut condition: impl FnMut() -> bool, wait: Wait) -> Result<(), WaitError> {
        loop {
            let outcome = without_interrupts(|| {
                if condition() {
                    return Some(Ok(()));
                }
                let mut scheduler = scheduler::lock();
                if wait.interruptible && scheduler.current_interrupted() {
                    return Some(Err(WaitError::Interrupted));
                }
                if wait
                    .deadline
                    .is_some_and(|deadline| crate::time::ticks() >= deadline)
                {
                    return Some(Err(WaitError::TimedOut));
                }
                let id = scheduler.current_id();
                if let Some(deadline) = wait.deadline {
                    scheduler.sleep_until(deadline);
                }
                drop(scheduler);
                self.waiters.lock().push_back(id);
                scheduler::schedule(ThreadState::Blocked);

                // Woken by `wake_*`, the deadline or an interruption: forget
                // whichever registrations did not fire.
                self.waiters.lock().retain(|&waiter| waiter != id);
                if wait.deadline.is_some() {
                    scheduler::lock().cancel_sleep(id);
                }
                None
            });
            if let Some(outcome) = outcome {
                return outcome;
            }
        }
    }

    /// Wakes the longest-waiting thread, if any.
    pub fn wake_one(&self) {
        without_interrupts(|| {
            // A registered thread may already have been woken by its
            // deadline or an interruption: skip it, or the wake-up is lost.
            loop {
                let id = self.waiters.lock().pop_front();
                match id {
                    Some(id) if !scheduler::lock().wake(id) => continue,
                    _ => break,
                }
            }
        });
    }

    /// Wakes every waiting thread.
    pub fn wake_all(&self) {
        without_interrupts(|| {
            let waiters = core::mem::take(&mut *self.waiters.lock());
            let mut scheduler = scheduler::lock();
            for id in waiters {
                scheduler.wake(id);
            }
        });
    }
}
