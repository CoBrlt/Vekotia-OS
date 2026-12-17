//! Local APIC and its timer.
//!
//! The local APIC registers are reached through the direct map. Their
//! physical page is uncacheable through the firmware's MTRR setup, which
//! takes precedence over the write-back attribute of the direct map.

use core::sync::atomic::{AtomicU64, Ordering};

use super::interrupts::{self, InterruptFrame};
use super::{msr, pic, pit};
use crate::mm::PhysAddr;

/// Vector of the local APIC timer.
pub const TIMER_VECTOR: u8 = 0x30;
/// Vector of spurious interrupts.
pub const SPURIOUS_VECTOR: u8 = 0xff;

/// Timer frequency.
pub const TIMER_HZ: u64 = 100;

const REG_ID: usize = 0x020;
const REG_TPR: usize = 0x080;
const REG_EOI: usize = 0x0b0;
const REG_SPURIOUS: usize = 0x0f0;
const REG_LVT_TIMER: usize = 0x320;
const REG_TIMER_INITIAL: usize = 0x380;
const REG_TIMER_CURRENT: usize = 0x390;
const REG_TIMER_DIVIDE: usize = 0x3e0;

const APIC_BASE_ENABLE: u64 = 1 << 11;
const SPURIOUS_ENABLE: u32 = 1 << 8;
const LVT_MASKED: u32 = 1 << 16;
const LVT_PERIODIC: u32 = 1 << 17;
const DIVIDE_BY_16: u32 = 0b0011;

/// Direct-map address of the local APIC registers.
static BASE: AtomicU64 = AtomicU64::new(0);
/// Timer ticks per millisecond, measured at boot.
static TICKS_PER_MS: AtomicU64 = AtomicU64::new(0);

fn read(reg: usize) -> u32 {
    let base = BASE.load(Ordering::Relaxed);
    debug_assert_ne!(base, 0);
    // SAFETY: `base` maps the local APIC register page; registers are
    // 32-bit and 16-byte aligned.
    unsafe { ((base as usize + reg) as *const u32).read_volatile() }
}

fn write(reg: usize, value: u32) {
    let base = BASE.load(Ordering::Relaxed);
    debug_assert_ne!(base, 0);
    // SAFETY: as in `read`.
    unsafe { ((base as usize + reg) as *mut u32).write_volatile(value) };
}

/// Returns the local APIC ID of the current CPU.
pub fn id() -> u32 {
    read(REG_ID) >> 24
}

/// Signals the end of the current interrupt.
pub fn end_of_interrupt() {
    write(REG_EOI, 0);
}

/// Measured timer ticks per millisecond.
pub fn ticks_per_ms() -> u64 {
    TICKS_PER_MS.load(Ordering::Relaxed)
}

/// Disables the legacy PICs, enables the local APIC and starts its timer
/// at [`TIMER_HZ`]. Each tick calls [`crate::time::on_tick`].
pub fn init() {
    pic::disable();

    // SAFETY: IA32_APIC_BASE exists on every x86_64 CPU.
    let apic_base = unsafe { msr::read(msr::IA32_APIC_BASE) };
    // SAFETY: setting the global enable bit keeps the base address.
    unsafe { msr::write(msr::IA32_APIC_BASE, apic_base | APIC_BASE_ENABLE) };
    let phys = PhysAddr::new(apic_base & 0x000f_ffff_ffff_f000);
    BASE.store(phys.to_virt().as_u64(), Ordering::Relaxed);

    write(REG_TPR, 0);
    write(REG_SPURIOUS, SPURIOUS_ENABLE | u32::from(SPURIOUS_VECTOR));
    interrupts::register(SPURIOUS_VECTOR, |_| {});

    // Count down from the maximum during 10 ms of PIT time.
    write(REG_TIMER_DIVIDE, DIVIDE_BY_16);
    write(REG_LVT_TIMER, LVT_MASKED);
    const CALIBRATION_MS: u64 = 10;
    pit::wait_ms(CALIBRATION_MS, || write(REG_TIMER_INITIAL, u32::MAX));
    let elapsed = u64::from(u32::MAX - read(REG_TIMER_CURRENT));
    write(REG_TIMER_INITIAL, 0);
    let per_ms = (elapsed / CALIBRATION_MS).max(1);
    TICKS_PER_MS.store(per_ms, Ordering::Relaxed);

    interrupts::register(TIMER_VECTOR, timer_interrupt);
    write(REG_LVT_TIMER, LVT_PERIODIC | u32::from(TIMER_VECTOR));
    write(
        REG_TIMER_INITIAL,
        u32::try_from(per_ms * 1000 / TIMER_HZ).unwrap_or(u32::MAX),
    );

    crate::info!(
        "local apic {}: timer at {} kHz after division, {} Hz tick",
        id(),
        per_ms,
        TIMER_HZ
    );
}

fn timer_interrupt(_frame: &mut InterruptFrame) {
    // Acknowledge first: the tick may switch to another thread, which can
    // run for a long time before this handler returns.
    end_of_interrupt();
    crate::time::on_tick();
}
