//! Virtual address space layout agreed upon by the bootloader and the kernel.
//!
//! See `docs/architecture/overview.md` and ADR 0003.

/// Size of a small page.
pub const PAGE_SIZE: u64 = 4096;

/// Size of a large (2 MiB) page.
pub const LARGE_PAGE_SIZE: u64 = 2 * 1024 * 1024;

/// Virtual base of the higher-half direct map of physical memory.
pub const HHDM_OFFSET: u64 = 0xffff_8000_0000_0000;

/// Virtual base at which the kernel image is linked.
pub const KERNEL_BASE: u64 = 0xffff_ffff_8000_0000;

/// Size of the initial kernel stack allocated by the bootloader.
pub const KERNEL_STACK_SIZE: u64 = 64 * 1024;

/// Minimum amount of physical address space covered by the direct map, so
/// that the usual MMIO ranges below 4 GiB (local APIC, I/O APIC, HPET…) are
/// always reachable.
pub const HHDM_MIN_SIZE: u64 = 4 * 1024 * 1024 * 1024;

/// Translates a physical address into its direct-map virtual address.
pub const fn phys_to_hhdm(phys: u64) -> u64 {
    phys + HHDM_OFFSET
}
