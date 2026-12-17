//! Firmware text console, usable until boot services are exited.

use core::fmt::{self, Write};

use vekotia_uefi::text::ConsoleWriter;

use crate::system;

/// Prints to the firmware console if it is still available.
pub fn print(args: fmt::Arguments<'_>) {
    if !system::boot_services_active() {
        return;
    }
    // SAFETY: boot services are active, so `con_out` is valid.
    let mut writer = unsafe { ConsoleWriter::new(system::system_table().con_out) };
    let _ = writer.write_fmt(args);
}

/// Clears the screen.
pub fn clear() {
    let out = system::system_table().con_out;
    // SAFETY: boot services are active, so `out` is valid.
    unsafe { ((*out).clear_screen)(out) };
}

/// Prints a line to the firmware console.
#[macro_export]
macro_rules! println {
    () => { $crate::console::print(format_args!("\n")) };
    ($($arg:tt)*) => {
        $crate::console::print(format_args!("{}\n", format_args!($($arg)*)))
    };
}
