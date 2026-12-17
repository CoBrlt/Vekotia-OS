//! Memory management.
//!
//! - [`addr`]: physical and virtual address types;
//! - [`frame`]: allocator of physical 4 KiB frames.

pub mod addr;
pub mod frame;

pub use addr::PhysAddr;

use vekotia_bootinfo::BootInfo;

/// Initialises memory management from the boot memory map.
pub fn init(boot_info: &BootInfo) {
    // SAFETY: the bootloader guarantees the memory map is valid; it lives in
    // a `BootInfo` region that the frame allocator never hands out.
    let regions = unsafe { boot_info.memory_map.as_slice() };
    frame::init(regions);
}
