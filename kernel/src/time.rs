//! Kernel time keeping.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::arch;

static TICKS: AtomicU64 = AtomicU64::new(0);

/// Called by the architecture timer interrupt on every tick, with
/// interrupts disabled.
pub fn on_tick() {
    let now = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    crate::task::on_tick(now);
}

/// Number of timer ticks since the timer started.
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

/// Milliseconds elapsed since the timer started, at tick resolution.
pub fn uptime_ms() -> u64 {
    ticks() * 1000 / arch::TIMER_HZ
}

/// Waits for at least `ms` milliseconds without giving the CPU to other
/// threads, halting between ticks. Threads should use
/// [`task::sleep_ms`](crate::task::sleep_ms) instead.
pub fn busy_wait_ms(ms: u64) {
    let target = ticks() + ms.div_ceil(1000 / arch::TIMER_HZ) + 1;
    while ticks() < target {
        arch::wait_for_interrupt();
    }
}

crate::ktest!(
    fn timer_ticks_advance() {
        assert!(arch::interrupts::are_enabled());
        let start = ticks();
        busy_wait_ms(50);
        let elapsed = ticks() - start;
        assert!(elapsed >= 5, "expected at least 5 ticks, got {elapsed}");
    }
);

crate::ktest!(
    fn without_interrupts_restores_state() {
        use arch::interrupts::{are_enabled, without_interrupts};
        assert!(are_enabled());
        without_interrupts(|| {
            assert!(!are_enabled());
            without_interrupts(|| assert!(!are_enabled()));
            assert!(!are_enabled());
        });
        assert!(are_enabled());
    }
);

crate::ktest!(
    fn apic_timer_is_calibrated() {
        let per_ms = arch::apic::ticks_per_ms();
        // QEMU's APIC timer runs at 1 GHz, divided by 16; allow for any
        // plausible hardware between 1 MHz and 1 GHz after division.
        assert!(
            (1_000..=1_000_000).contains(&per_ms),
            "{per_ms} ticks per ms"
        );
    }
);
