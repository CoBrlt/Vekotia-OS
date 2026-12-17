//! x86_64 support.

pub mod apic;
pub mod context;
pub mod gdt;
pub mod interrupts;
pub mod msr;
pub mod paging;
pub mod pic;
pub mod pit;
pub mod port;
pub mod qemu;
pub mod serial;
pub mod syscall;

/// Earliest architecture initialisation, before logging is available.
pub fn early_init() {
    serial::COM1.lock().init();
}

/// Installs the kernel's own CPU structures, replacing the firmware's.
pub fn init() {
    gdt::init();
    interrupts::init();
    syscall::init();
    crate::debug!("gdt, tss, idt and syscall entry loaded");
}

/// Starts the timer interrupt and enables interrupts. Requires the kernel
/// heap and memory management to be initialised.
pub fn start_timer() {
    apic::init();
    interrupts::enable();
}

/// Frequency of the timer interrupt.
pub const TIMER_HZ: u64 = apic::TIMER_HZ;

/// Returns the CPU timestamp counter, for coarse measurements.
pub fn timestamp() -> u64 {
    let (low, high): (u32, u32);
    // SAFETY: `rdtsc` only reads the timestamp counter.
    unsafe { core::arch::asm!("rdtsc", out("eax") low, out("edx") high, options(nomem, nostack)) };
    u64::from(high) << 32 | u64::from(low)
}

/// Waits for the next interrupt.
pub fn wait_for_interrupt() {
    // SAFETY: `sti; hlt` atomically enables interrupts and halts, so an
    // interrupt arriving in between cannot be missed.
    unsafe { core::arch::asm!("sti", "hlt", options(nomem, nostack)) };
}

/// Stops the machine. Under QEMU with the `isa-debug-exit` device, QEMU
/// exits with a status reflecting `success`; otherwise the CPU halts.
pub fn shutdown(success: bool) -> ! {
    let code = if success {
        qemu::ExitCode::Success
    } else {
        qemu::ExitCode::Failure
    };
    qemu::exit(code)
}

/// Stops the current CPU forever, with interrupts disabled.
pub fn halt_forever() -> ! {
    loop {
        // SAFETY: disabling interrupts and halting has no memory-safety
        // implications.
        unsafe { core::arch::asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

/// Runs `f` with exclusive access to the early debug console. Interrupts
/// are disabled meanwhile, so that handlers may log too.
pub fn with_debug_console(f: impl FnOnce(&mut dyn core::fmt::Write)) {
    interrupts::without_interrupts(|| f(&mut *serial::COM1.lock()));
}

/// Makes the debug console usable from the panic handler even if the
/// panicking code held its lock.
///
/// # Safety
///
/// Only to be called once the code holding the lock will never run again.
pub unsafe fn unlock_debug_console() {
    // SAFETY: guaranteed by the caller.
    unsafe { serial::COM1.force_unlock() };
}
