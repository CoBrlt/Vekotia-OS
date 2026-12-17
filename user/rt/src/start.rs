//! Process entry point and panic handler.

use core::arch::global_asm;
use core::panic::PanicInfo;

global_asm!(
    r#"
    .section .text._start, "ax"
    .global _start
_start:
    // The kernel starts processes with an aligned, empty stack; the call
    // pushes a return address as the System V ABI expects.
    and rsp, -16
    call {start}
    ud2
"#,
    start = sym rt_start,
);

unsafe extern "Rust" {
    /// Defined by the program with [`entry!`](crate::entry).
    fn vekotia_main();
}

extern "sysv64" fn rt_start() -> ! {
    // SAFETY: `entry!` defines this function with this signature.
    unsafe { vekotia_main() };
    crate::process::exit(0)
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    crate::log!("panic: {}", info);
    crate::process::exit(crate::PANIC_EXIT_CODE)
}
