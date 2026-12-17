//! Scheduler tests.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::*;

/// Waits until exited threads have been reaped.
fn settle() {
    sleep_ms(20);
}

crate::ktest!(
    fn spawned_thread_runs_and_joins() {
        let value = Arc::new(AtomicU64::new(0));
        let seen = value.clone();
        let main = current_id();
        let handle = spawn("worker", move || {
            assert_ne!(current_id(), main);
            seen.store(42, Ordering::SeqCst);
        });
        let id = handle.id();
        handle.join();
        assert_ne!(id, main);
        assert_eq!(value.load(Ordering::SeqCst), 42);
    }
);

crate::ktest!(
    fn many_threads_complete_and_are_reaped() {
        settle();
        let before = stats();
        let baseline = before.threads;
        let counter = Arc::new(AtomicU64::new(0));
        let handles: Vec<_> = (0..32)
            .map(|_| {
                let counter = counter.clone();
                spawn("counter", move || {
                    for _ in 0..10 {
                        counter.fetch_add(1, Ordering::Relaxed);
                        yield_now();
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join();
        }
        assert_eq!(counter.load(Ordering::Relaxed), 320);
        settle();
        assert_eq!(stats().threads, baseline, "exited threads are freed");
        assert!(
            stats().switches >= before.switches + 320,
            "every yield switched threads"
        );
    }
);

crate::ktest!(
    fn busy_threads_are_preempted() {
        // Neither thread yields: the spinner only finishes if the timer
        // preempts it so that the setter can run.
        let flag = Arc::new(AtomicBool::new(false));
        let spin_flag = flag.clone();
        let spinner = spawn("spinner", move || {
            while !spin_flag.load(Ordering::Acquire) {
                core::hint::spin_loop();
            }
        });
        let setter = spawn("setter", move || flag.store(true, Ordering::Release));
        spinner.join();
        setter.join();
    }
);

crate::ktest!(
    fn sleeping_threads_wake_up_in_time() {
        let start = crate::time::ticks();
        sleep_ms(50);
        let elapsed = crate::time::ticks() - start;
        assert!(
            (5..=10).contains(&elapsed),
            "slept {elapsed} ticks for 50 ms"
        );
    }
);

crate::ktest!(
    fn wait_queue_wakes_waiters() {
        let queue = Arc::new(WaitQueue::new());
        let ready = Arc::new(AtomicBool::new(false));
        let (q, r) = (queue.clone(), ready.clone());
        let waiter = spawn("waiter", move || q.wait_until(|| r.load(Ordering::Acquire)));
        sleep_ms(20);
        assert!(
            !waiter.is_finished(),
            "waiter blocks until the condition holds"
        );
        ready.store(true, Ordering::Release);
        queue.wake_all();
        waiter.join();
    }
);

crate::ktest!(
    fn waits_time_out() {
        let queue = WaitQueue::new();
        let start = crate::time::ticks();
        assert_eq!(
            queue.wait(|| false, Wait::timeout_ms(30)),
            Err(WaitError::TimedOut)
        );
        assert!((3..=5).contains(&(crate::time::ticks() - start)));
        assert_eq!(queue.wait(|| true, Wait::timeout_ms(0)), Ok(()));
        assert_eq!(
            queue.wait(|| false, Wait::timeout_ms(0)),
            Err(WaitError::TimedOut)
        );
    }
);

crate::ktest!(
    fn interruption_ends_interruptible_waits_only() {
        let queue = Arc::new(WaitQueue::new());
        let ready = Arc::new(AtomicBool::new(false));
        let outcome = Arc::new(AtomicU64::new(0));
        let (q, r, o) = (queue.clone(), ready.clone(), outcome.clone());
        let waiter = spawn("waiter", move || {
            let first = q.wait(|| false, Wait::INTERRUPTIBLE);
            o.store(
                1 + u64::from(first == Err(WaitError::Interrupted)),
                Ordering::SeqCst,
            );
            // Further interruptible waits fail at once; others still block.
            assert_eq!(sleep_ms_interruptible(1000), Err(WaitError::Interrupted));
            q.wait_until(|| r.load(Ordering::Acquire));
        });
        sleep_ms(20);
        assert_eq!(outcome.load(Ordering::SeqCst), 0);
        assert!(interrupt(waiter.id()));
        sleep_ms(20);
        assert_eq!(outcome.load(Ordering::SeqCst), 2);
        assert!(!waiter.is_finished(), "uninterruptible waits still block");
        ready.store(true, Ordering::Release);
        queue.wake_all();
        waiter.join();
    }
);

crate::ktest!(
    fn wake_one_skips_waiters_that_timed_out() {
        let queue = Arc::new(WaitQueue::new());
        let ready = Arc::new(AtomicBool::new(false));
        let (q1, r1) = (queue.clone(), ready.clone());
        let impatient = spawn("impatient", move || {
            let result = q1.wait(|| r1.load(Ordering::Acquire), Wait::timeout_ms(10));
            assert_eq!(result, Err(WaitError::TimedOut));
        });
        let (q2, r2) = (queue.clone(), ready.clone());
        let patient = spawn("patient", move || {
            q2.wait_until(|| r2.load(Ordering::Acquire))
        });
        impatient.join();
        ready.store(true, Ordering::Release);
        queue.wake_one();
        patient.join();
    }
);
