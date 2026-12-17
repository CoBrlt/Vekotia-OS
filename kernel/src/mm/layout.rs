//! Kernel-private regions of the virtual address space.
//!
//! The regions shared with the bootloader (direct map, kernel image) are
//! defined in `vekotia_bootinfo::layout`. See
//! `docs/architecture/overview.md` for the full map.

/// Start of the kernel heap, right after the 64 TiB direct map.
pub const KERNEL_HEAP_START: u64 = 0xffff_c000_0000_0000;

/// Maximum size of the kernel heap.
pub const KERNEL_HEAP_MAX_SIZE: u64 = 64 * 1024 * 1024 * 1024;
