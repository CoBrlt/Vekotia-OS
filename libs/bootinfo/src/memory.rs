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
    /// Modules loaded by the bootloader, such as the initrd.
    Modules = 13,
}

impl MemoryRegionKind {
    /// Returns `true` if the region is backed by RAM, whatever its current
    /// use, as opposed to MMIO, defective or unknown reserved ranges.
    pub fn is_ram(self) -> bool {
        !matches!(self, Self::Mmio | Self::Unusable | Self::Reserved)
    }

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

/// Sorts `regions` by start address and merges adjacent or overlapping
/// regions of the same kind, in place and without allocating.
///
/// Returns the number of regions kept at the front of the slice. Empty
/// regions are dropped. Overlapping regions of different kinds are kept as
/// they are: the firmware is not expected to report them.
pub fn normalize(regions: &mut [MemoryRegion]) -> usize {
    // Insertion sort: the input is short and usually already sorted.
    for i in 1..regions.len() {
        let mut j = i;
        while j > 0 && regions[j - 1].start > regions[j].start {
            regions.swap(j - 1, j);
            j -= 1;
        }
    }

    let mut len = 0;
    for i in 0..regions.len() {
        let region = regions[i];
        if region.len == 0 {
            continue;
        }
        if len > 0 {
            let last = &mut regions[len - 1];
            if last.kind == region.kind && region.start <= last.end() {
                let end = last.end().max(region.end());
                last.len = end - last.start;
                continue;
            }
        }
        regions[len] = region;
        len += 1;
    }
    len
}

#[cfg(test)]
mod tests {
    use super::MemoryRegionKind::{Kernel, Reserved, Usable};
    use super::*;

    const P: u64 = 0x1000;

    #[test]
    fn sorts_and_merges_adjacent_regions() {
        let mut regions = [
            MemoryRegion::new(4 * P, P, Usable),
            MemoryRegion::new(0, 2 * P, Usable),
            MemoryRegion::new(2 * P, 2 * P, Usable),
            MemoryRegion::new(6 * P, P, Kernel),
            MemoryRegion::new(5 * P, P, Reserved),
        ];
        let len = normalize(&mut regions);
        assert_eq!(
            regions[..len],
            [
                MemoryRegion::new(0, 5 * P, Usable),
                MemoryRegion::new(5 * P, P, Reserved),
                MemoryRegion::new(6 * P, P, Kernel),
            ]
        );
    }

    #[test]
    fn keeps_gaps_and_drops_empty_regions() {
        let mut regions = [
            MemoryRegion::new(0, P, Usable),
            MemoryRegion::new(P, 0, Usable),
            MemoryRegion::new(3 * P, P, Usable),
        ];
        let len = normalize(&mut regions);
        assert_eq!(
            regions[..len],
            [
                MemoryRegion::new(0, P, Usable),
                MemoryRegion::new(3 * P, P, Usable)
            ]
        );
    }

    #[test]
    fn classifies_ram() {
        assert!(Usable.is_ram() && Kernel.is_ram());
        assert!(!Reserved.is_ram() && !MemoryRegionKind::Mmio.is_ram());
        assert!(Usable.is_reclaimable_ram() && !Kernel.is_reclaimable_ram());
    }

    #[test]
    fn handles_empty_input() {
        assert_eq!(normalize(&mut []), 0);
    }
}
