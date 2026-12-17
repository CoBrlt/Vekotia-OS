//! Memory management.
//!
//! - [`addr`]: physical and virtual address types;
//! - [`frame`]: allocator of physical 4 KiB frames.

pub mod addr;
pub mod frame;

pub use addr::{PhysAddr, VirtAddr};

use vekotia_bootinfo::BootInfo;

/// Initialises memory management from the boot memory map.
pub fn init(boot_info: &BootInfo) {
    // SAFETY: the bootloader guarantees the memory map is valid; it lives in
    // a `BootInfo` region that the frame allocator never hands out.
    let regions = unsafe { boot_info.memory_map.as_slice() };
    frame::init(regions);

    // The bootloader's identity map is no longer needed: everything the
    // kernel uses is reached through the higher half.
    // SAFETY: the kernel, its stack and the boot information are all
    // accessed through higher-half addresses.
    unsafe { crate::arch::paging::AddressSpace::current().clear_user_half() };
    crate::debug!("identity map removed");
}
