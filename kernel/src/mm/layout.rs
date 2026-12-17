//! Kernel-private regions of the virtual address space.
//!
//! The regions shared with the bootloader (direct map, kernel image) are
//! defined in `vekotia_bootinfo::layout`. See
//! `docs/architecture/overview.md` for the full map.

/// Start of the kernel heap, right after the 64 TiB direct map.
pub const KERNEL_HEAP_START: u64 = 0xffff_c000_0000_0000;

/// Maximum size of the kernel heap.
pub const KERNEL_HEAP_MAX_SIZE: u64 = 64 * 1024 * 1024 * 1024;

/// Start of the kernel thread stack slots.
pub const KERNEL_STACKS_START: u64 = 0xffff_e000_0000_0000;

/// Virtual size of a stack slot, guard page included.
pub const KERNEL_STACK_SLOT_SIZE: u64 = 64 * 1024;

/// Maximum number of kernel stacks.
pub const KERNEL_STACK_SLOTS: u64 = 65_536;
