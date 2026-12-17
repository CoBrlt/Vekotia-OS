//! Physical memory map.

/// Usage of a physical memory region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum MemoryRegionKind {
    /// Free RAM, usable by the kernel.
    Usable = 1,
    /// RAM used by the firmware or the bootloader during boot (UEFI boot
    /// services, loader code and data). It becomes usable once the kernel no
    /// longer needs anything the bootloader left there.
    BootloaderReclaimable = 2,
    /// Loaded kernel segments.
    Kernel = 3,
    /// Initial kernel stack.
    KernelStack = 4,
    /// Page tables built by the bootloader and currently active.
    PageTables = 5,
    /// The [`BootInfo`](crate::BootInfo) structure and the memory map itself.
    BootInfo = 6,
    /// ACPI tables, reclaimable once parsed.
    AcpiReclaimable = 7,
    /// ACPI non-volatile storage; must be preserved.
    AcpiNvs = 8,
    /// UEFI runtime services code and data; must be preserved.
    FirmwareRuntime = 9,
    /// Memory-mapped I/O reported by the firmware.
    Mmio = 10,
    /// Memory with detected errors.
    Unusable = 11,
    /// Any other reserved range.
    Reserved = 12,
}

impl MemoryRegionKind {
    /// Returns `true` if the region is RAM that the kernel may eventually
    /// reuse for its own allocations.
    pub fn is_reclaimable_ram(self) -> bool {
        matches!(
            self,
            Self::Usable | Self::BootloaderReclaimable | Self::AcpiReclaimable
        )
    }
}

/// A contiguous range of physical memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct MemoryRegion {
    /// Physical start address, aligned to 4 KiB.
    pub start: u64,
    /// Length in bytes, a multiple of 4 KiB.
    pub len: u64,
    /// What the region is used for.
    pub kind: MemoryRegionKind,
    /// Reserved, always 0.
    pub _reserved: u32,
}

impl MemoryRegion {
    /// Creates a region.
    pub const fn new(start: u64, len: u64, kind: MemoryRegionKind) -> Self {
        Self {
            start,
            len,
            kind,
            _reserved: 0,
        }
    }

    /// One past the last physical address of the region.
    pub const fn end(&self) -> u64 {
        self.start + self.len
    }
}
