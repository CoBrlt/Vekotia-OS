//! 4-level page tables.
//!
//! Page table pages are reached through the direct map, so the mapper works
//! on any address space, active or not.

use core::arch::asm;
use core::fmt;
use core::ops::BitOr;

use vekotia_bootinfo::layout::PAGE_SIZE;

use crate::mm::{PhysAddr, VirtAddr, frame};

/// Page table entry flags.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PageFlags(u64);

impl PageFlags {
    /// The entry is valid.
    pub const PRESENT: Self = Self(1 << 0);
    /// Writes are allowed.
    pub const WRITABLE: Self = Self(1 << 1);
    /// Accessible from user mode.
    pub const USER: Self = Self(1 << 2);
    /// Write-through caching.
    pub const WRITE_THROUGH: Self = Self(1 << 3);
    /// Caching disabled (MMIO).
    pub const NO_CACHE: Self = Self(1 << 4);
    /// Large page (in a PDPT or PD entry).
    pub const HUGE: Self = Self(1 << 7);
    /// Not flushed from the TLB on address space switches.
    pub const GLOBAL: Self = Self(1 << 8);
    /// Instruction fetches are forbidden.
    pub const NO_EXECUTE: Self = Self(1 << 63);

    /// No flag set.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns `true` if every flag of `other` is set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    const fn bits(self) -> u64 {
        self.0
    }

    const fn from_entry(entry: u64) -> Self {
        Self(entry & !ADDRESS_MASK)
    }
}

impl BitOr for PageFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl fmt::Debug for PageFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NAMES: [(PageFlags, &str); 8] = [
            (PageFlags::PRESENT, "P"),
            (PageFlags::WRITABLE, "W"),
            (PageFlags::USER, "U"),
            (PageFlags::WRITE_THROUGH, "WT"),
            (PageFlags::NO_CACHE, "NC"),
            (PageFlags::HUGE, "H"),
            (PageFlags::GLOBAL, "G"),
            (PageFlags::NO_EXECUTE, "NX"),
        ];
        let mut first = true;
        for (flag, name) in NAMES {
            if self.contains(flag) {
                if !first {
                    f.write_str("|")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

/// Reasons a mapping operation can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    /// The page is already mapped.
    AlreadyMapped,
    /// The page is not mapped.
    NotMapped,
    /// The address is covered by a large page, which this mapper does not
    /// split.
    InsideHugePage,
    /// No frame was available for a page table.
    OutOfMemory,
}

const ADDRESS_MASK: u64 = 0x000f_ffff_ffff_f000;
const ENTRIES: usize = 512;

/// Index of the first PML4 entry of the kernel half of the address space.
const KERNEL_HALF: usize = 256;

/// An address space, identified by its PML4.
#[derive(Debug)]
pub struct AddressSpace {
    pml4: PhysAddr,
}

impl AddressSpace {
    /// Returns the active address space.
    pub fn current() -> Self {
        let cr3: u64;
        // SAFETY: reading CR3 has no side effects.
        unsafe { asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags)) };
        Self {
            pml4: PhysAddr::new(cr3 & ADDRESS_MASK),
        }
    }

    /// Returns `true` if this address space is the active one.
    fn is_active(&self) -> bool {
        Self::current().pml4 == self.pml4
    }

    /// Maps the 4 KiB page at `virt` to the frame at `phys`. `PRESENT` is
    /// implied.
    pub fn map(
        &mut self,
        virt: VirtAddr,
        phys: PhysAddr,
        flags: PageFlags,
    ) -> Result<(), MapError> {
        assert!(virt.is_page_aligned() && phys.is_page_aligned());
        let entry = self.leaf_entry(virt, true)?;
        if *entry & PageFlags::PRESENT.bits() != 0 {
            return Err(MapError::AlreadyMapped);
        }
        *entry = phys.as_u64() | (flags | PageFlags::PRESENT).bits();
        Ok(())
    }

    /// Unmaps the 4 KiB page at `virt` and returns the frame it mapped.
    /// Intermediate tables are kept.
    pub fn unmap(&mut self, virt: VirtAddr) -> Result<PhysAddr, MapError> {
        assert!(virt.is_page_aligned());
        let entry = self.leaf_entry(virt, false)?;
        if *entry & PageFlags::PRESENT.bits() == 0 {
            return Err(MapError::NotMapped);
        }
        let phys = PhysAddr::new(*entry & ADDRESS_MASK);
        *entry = 0;
        if self.is_active() {
            flush(virt);
        }
        Ok(phys)
    }

    /// Returns the physical address `virt` translates to, and the flags of
    /// the leaf entry.
    pub fn translate(&self, virt: VirtAddr) -> Option<(PhysAddr, PageFlags)> {
        let mut table = self.pml4;
        for level in (1..=4).rev() {
            let entry = table_entries(table)[index(virt, level)];
            if entry & PageFlags::PRESENT.bits() == 0 {
                return None;
            }
            let is_leaf = level == 1 || (level <= 3 && entry & PageFlags::HUGE.bits() != 0);
            if is_leaf {
                let page_size = PAGE_SIZE << (9 * (level - 1));
                let base = entry & ADDRESS_MASK & !(page_size - 1);
                let offset = virt.as_u64() & (page_size - 1);
                return Some((PhysAddr::new(base + offset), PageFlags::from_entry(entry)));
            }
            table = PhysAddr::new(entry & ADDRESS_MASK);
        }
        unreachable!()
    }

    /// Walks to the page table entry mapping `virt` with 4 KiB pages,
    /// creating missing tables if `create` is set.
    fn leaf_entry(&mut self, virt: VirtAddr, create: bool) -> Result<&mut u64, MapError> {
        let mut table = self.pml4;
        for level in (2..=4).rev() {
            let entry = &mut table_entries(table)[index(virt, level)];
            if *entry & PageFlags::PRESENT.bits() == 0 {
                if !create {
                    return Err(MapError::NotMapped);
                }
                let new = frame::allocate_zeroed().ok_or(MapError::OutOfMemory)?;
                // Intermediate entries are permissive; leaves decide.
                let mut flags = PageFlags::PRESENT | PageFlags::WRITABLE;
                if index(virt, 4) < KERNEL_HALF {
                    flags = flags | PageFlags::USER;
                }
                *entry = new.as_u64() | flags.bits();
            } else if *entry & PageFlags::HUGE.bits() != 0 {
                return Err(MapError::InsideHugePage);
            }
            table = PhysAddr::new(*entry & ADDRESS_MASK);
        }
        Ok(&mut table_entries(table)[index(virt, 1)])
    }

    /// Removes every mapping of the user half and frees the page tables
    /// that described it. Used once at boot to drop the bootloader's
    /// identity map. Mapped frames themselves are not freed.
    ///
    /// # Safety
    ///
    /// Nothing may still use an address of the lower half.
    pub unsafe fn clear_user_half(&mut self) {
        let pml4 = table_entries(self.pml4);
        for entry in &mut pml4[..KERNEL_HALF] {
            if *entry & PageFlags::PRESENT.bits() != 0 {
                free_table(PhysAddr::new(*entry & ADDRESS_MASK), 3);
                *entry = 0;
            }
        }
        if self.is_active() {
            flush_all();
        }
    }
}

/// Frees a page table of the given level (3 = PDPT, 2 = PD, 1 = PT) and
/// every lower-level table it references.
fn free_table(table: PhysAddr, level: usize) {
    if level > 1 {
        for &entry in table_entries(table).iter() {
            let present = entry & PageFlags::PRESENT.bits() != 0;
            let huge = entry & PageFlags::HUGE.bits() != 0;
            if present && !huge {
                free_table(PhysAddr::new(entry & ADDRESS_MASK), level - 1);
            }
        }
    }
    frame::free(table, 1);
}

/// Index of `virt` in a table of the given level (4 = PML4 … 1 = PT).
fn index(virt: VirtAddr, level: usize) -> usize {
    ((virt.as_u64() >> (12 + 9 * (level - 1))) as usize) % ENTRIES
}

fn table_entries(table: PhysAddr) -> &'static mut [u64; ENTRIES] {
    // SAFETY: page tables are frames owned by the paging code and reached
    // through the direct map. Callers hold the only mutable path to the
    // address space they modify.
    unsafe { &mut *table.as_ptr::<[u64; ENTRIES]>() }
}

/// Invalidates the TLB entry of `virt` on the current CPU.
pub fn flush(virt: VirtAddr) {
    // SAFETY: `invlpg` only drops a cached translation.
    unsafe { asm!("invlpg [{}]", in(reg) virt.as_u64(), options(nostack, preserves_flags)) };
}

/// Invalidates all non-global TLB entries of the current CPU.
pub fn flush_all() {
    // SAFETY: reloading CR3 with its own value only flushes the TLB.
    unsafe {
        asm!("mov {0}, cr3", "mov cr3, {0}", out(reg) _, options(nostack, preserves_flags));
    }
}

crate::ktest!(
    fn identity_map_is_gone() {
        let space = AddressSpace::current();
        assert!(space.translate(VirtAddr::new(0x10_0000)).is_none());
        assert!(space.translate(VirtAddr::new(0)).is_none());
    }
);

crate::ktest!(
    fn kernel_image_is_mapped_with_segment_permissions() {
        unsafe extern "C" {
            static __text_start: u8;
            static __rodata_start: u8;
            static __data_start: u8;
        }
        let space = AddressSpace::current();
        let flags = |sym: *const u8| space.translate(VirtAddr::new(sym as u64)).unwrap().1;

        let text = flags(&raw const __text_start);
        assert!(!text.contains(PageFlags::WRITABLE) && !text.contains(PageFlags::NO_EXECUTE));
        let rodata = flags(&raw const __rodata_start);
        assert!(!rodata.contains(PageFlags::WRITABLE) && rodata.contains(PageFlags::NO_EXECUTE));
        let data = flags(&raw const __data_start);
        assert!(data.contains(PageFlags::WRITABLE) && data.contains(PageFlags::NO_EXECUTE));
    }
);

crate::ktest!(
    fn direct_map_translates_to_physical_addresses() {
        let phys = PhysAddr::new(0x0123_4567);
        let (translated, flags) = AddressSpace::current().translate(phys.to_virt()).unwrap();
        assert_eq!(translated, phys);
        assert!(flags.contains(PageFlags::HUGE | PageFlags::NO_EXECUTE));
    }
);

crate::ktest!(
    fn map_and_unmap_a_page() {
        const VIRT: VirtAddr = VirtAddr::new(0xffff_d000_0000_0000);
        let mut space = AddressSpace::current();
        let frame = frame::allocate_zeroed().unwrap();

        space
            .map(VIRT, frame, PageFlags::WRITABLE | PageFlags::NO_EXECUTE)
            .unwrap();
        assert_eq!(
            space.map(VIRT, frame, PageFlags::empty()),
            Err(MapError::AlreadyMapped)
        );
        assert_eq!(space.translate(VIRT).map(|(p, _)| p), Some(frame));

        // The same frame is visible through both mappings.
        // SAFETY: both addresses map the frame allocated above.
        unsafe {
            VIRT.as_ptr::<u64>().write_volatile(0x5eed);
            assert_eq!(frame.as_ptr::<u64>().read_volatile(), 0x5eed);
        }

        assert_eq!(space.unmap(VIRT), Ok(frame));
        assert_eq!(space.unmap(VIRT), Err(MapError::NotMapped));
        assert!(space.translate(VIRT).is_none());
        frame::free(frame, 1);
    }
);
