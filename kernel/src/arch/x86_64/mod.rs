//! x86_64 support.

pub mod gdt;
pub mod interrupts;
pub mod port;
#[cfg_attr(not(feature = "ktest"), allow(dead_code))]
pub mod qemu;
pub mod serial;

/// Earliest architecture initialisation, before logging is available.
pub fn early_init() {
    serial::COM1.lock().init();
}

/// Installs the kernel's own CPU structures, replacing the firmware's.
pub fn init() {
    gdt::init();
    interrupts::init();
    crate::debug!("gdt, tss and idt loaded");
}

/// Stops the current CPU forever, with interrupts disabled.
pub fn halt_forever() -> ! {
    loop {
        // SAFETY: disabling interrupts and halting has no memory-safety
        // implications.
        unsafe { core::arch::asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

/// Runs `f` with exclusive access to the early debug console.
pub fn with_debug_console(f: impl FnOnce(&mut dyn core::fmt::Write)) {
    f(&mut *serial::COM1.lock());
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
