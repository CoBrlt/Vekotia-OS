//! Wait queues.

use alloc::collections::VecDeque;

use super::scheduler;
use super::thread::{ThreadId, ThreadState};
use crate::arch::interrupts::without_interrupts;
use crate::sync::SpinLock;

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
    ///
    /// The condition is evaluated with interrupts disabled, and the thread
    /// registers itself before blocking without re-enabling them, so a
    /// wake-up cannot be lost on a single CPU. The condition must not block.
    pub fn wait_until(&self, mut condition: impl FnMut() -> bool) {
        loop {
            let satisfied = without_interrupts(|| {
                if condition() {
                    return true;
                }
                let id = scheduler::lock().current_id();
                self.waiters.lock().push_back(id);
                scheduler::schedule(ThreadState::Blocked);
                false
            });
            if satisfied {
                return;
            }
        }
    }

    /// Wakes the longest-waiting thread, if any.
    pub fn wake_one(&self) {
        without_interrupts(|| {
            let id = self.waiters.lock().pop_front();
            if let Some(id) = id {
                scheduler::lock().wake(id);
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
