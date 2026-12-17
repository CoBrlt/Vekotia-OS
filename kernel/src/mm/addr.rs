//! Address types.
//!
//! Distinct types for physical and virtual addresses prevent passing one
//! where the other is expected. Physical memory is reached through the
//! higher-half direct map set up by the bootloader.

use core::fmt;

use vekotia_bootinfo::layout::{HHDM_OFFSET, PAGE_SIZE};

/// A physical memory address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct PhysAddr(u64);

/// A virtual memory address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct VirtAddr(u64);

impl PhysAddr {
    /// Wraps a raw physical address.
    pub const fn new(addr: u64) -> Self {
        Self(addr)
    }

    /// Returns the raw address.
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Returns the address of this byte in the direct map.
    pub const fn to_virt(self) -> VirtAddr {
        VirtAddr(self.0 + HHDM_OFFSET)
    }

    /// Returns a pointer to this physical address through the direct map.
    pub const fn as_ptr<T>(self) -> *mut T {
        self.to_virt().as_ptr()
    }

    /// Returns `true` if the address is a multiple of `align`.
    pub const fn is_aligned(self, align: u64) -> bool {
        self.0.is_multiple_of(align)
    }

    /// Returns `true` if the address starts a 4 KiB frame.
    pub const fn is_page_aligned(self) -> bool {
        self.is_aligned(PAGE_SIZE)
    }
}

impl VirtAddr {
    /// Wraps a raw virtual address.
    pub const fn new(addr: u64) -> Self {
        Self(addr)
    }

    /// Returns the raw address.
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Returns the address as a raw pointer.
    pub const fn as_ptr<T>(self) -> *mut T {
        self.0 as *mut T
    }

    /// Returns `true` if the address is a multiple of `align`.
    pub const fn is_aligned(self, align: u64) -> bool {
        self.0.is_multiple_of(align)
    }

    /// Returns `true` if the address starts a 4 KiB page.
    pub const fn is_page_aligned(self) -> bool {
        self.is_aligned(PAGE_SIZE)
    }
}

impl fmt::Debug for PhysAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PhysAddr({:#x})", self.0)
    }
}

impl fmt::Debug for VirtAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VirtAddr({:#x})", self.0)
    }
}

impl fmt::LowerHex for PhysAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::LowerHex::fmt(&self.0, f)
    }
}

impl fmt::LowerHex for VirtAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::LowerHex::fmt(&self.0, f)
    }
}

crate::ktest!(
    fn physical_addresses_translate_through_the_direct_map() {
        let phys = PhysAddr::new(0x1234_5000);
        assert!(phys.is_page_aligned() && !PhysAddr::new(0x10).is_page_aligned());
        assert_eq!(phys.to_virt(), VirtAddr::new(HHDM_OFFSET + 0x1234_5000));
        assert_eq!(phys.to_virt().as_u64(), phys.as_ptr::<u8>() as u64);
        assert!(VirtAddr::new(0x20_0000).is_aligned(0x20_0000));
        assert!(!VirtAddr::new(0x1001).is_page_aligned());
    }
);
