//! Vekotia microkernel.
//!
//! Entered from `vekotia-boot` following the boot protocol described in
//! `docs/architecture/boot-protocol.md`.

#![no_std]
#![no_main]

extern crate alloc;

mod arch;
mod boot;
mod ipc;
mod ktest;
mod log;
mod mm;
mod panic;
mod process;
mod sync;
mod syscall;
mod task;
mod time;

use vekotia_bootinfo::BootInfo;

/// Kernel entry point, jumped to by the bootloader.
///
/// The bootloader guarantees the CPU state documented in the boot protocol:
/// interrupts disabled, kernel stack set up and `boot_info` mapped.
#[unsafe(no_mangle)]
pub extern "sysv64" fn _start(boot_info: &'static BootInfo) -> ! {
    arch::early_init();

    kprintln!();
    info!("Vekotia kernel {}", env!("CARGO_PKG_VERSION"));

    let boot_info = boot::validate(boot_info);
    boot::report(boot_info);

    arch::init();
    mm::init(boot_info);
    task::init();
    arch::start_timer();

    info!("boot complete");

    #[cfg(feature = "ktest")]
    ktest::run_all();

    #[cfg(not(feature = "ktest"))]
    match process::start_init() {
        Ok(init) => {
            let status = init.wait();
            error!("init ended: {}", process::DisplayStatus(status));
            arch::shutdown(false)
        }
        Err(error) => {
            error!("cannot start init: {error}");
            loop {
                arch::wait_for_interrupt();
            }
        }
    }
}
