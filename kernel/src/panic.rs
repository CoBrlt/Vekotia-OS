//! Kernel panic handler.

use core::panic::PanicInfo;

use crate::arch;

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    // SAFETY: this CPU will never return to the code that held the lock.
    unsafe { arch::unlock_debug_console() };
    crate::kprintln!("\n[panic] {info}");
    arch::halt_forever()
}
