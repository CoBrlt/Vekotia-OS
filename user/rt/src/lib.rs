//! Runtime of Vekotia user programs.
//!
//! A program depends on this crate, declares its entry point with
//! [`entry!`], and gets:
//! - the process entry point, which sets up the heap (`alloc` works) and
//!   calls `main`, then exits with code 0;
//! - a panic handler, which logs the message and exits with code
//!   [`PANIC_EXIT_CODE`];
//! - safe wrappers of the system calls: [`ipc`], [`process`], [`io`],
//!   [`time`] and the [`log!`] macro.
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//!
//! vekotia_rt::entry!(main);
//!
//! fn main() {
//!     vekotia_rt::log!("hello");
//! }
//! ```

#![no_std]

extern crate alloc;

mod heap;
pub mod io;
pub mod ipc;
pub mod log;
pub mod process;
mod start;
pub mod syscall;
pub mod time;

pub use vekotia_abi as abi;
pub use vekotia_abi::{Error, Handle, Message};

/// Exit code of a program that panicked.
pub const PANIC_EXIT_CODE: u64 = 101;

/// Result of a system call.
pub type Result<T> = core::result::Result<T, Error>;

/// Declares the function called when the program starts.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        extern "Rust" fn vekotia_main() {
            let main: fn() = $main;
            main()
        }
    };
}
