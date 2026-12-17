//! Construction of the kernel's initial 4-level page tables.
//!
//! While boot services are active, physical memory is identity-mapped, so
//! page table pages are accessed through their physical address.

use vekotia_bootinfo::layout::{HHDM_OFFSET, LARGE_PAGE_SIZE, PAGE_SIZE};

use crate::error::BootError;
use crate::{oem_type, system};

/// Page table entry flags.
pub mod flags {
    /// The entry is valid.
    pub const PRESENT: u64 = 1 << 0;
    /// Writes are allowed.
    pub const WRITABLE: u64 = 1 << 1;
    /// The entry maps a 2 MiB page (in a page directory).
    pub const HUGE: u64 = 1 << 7;
    /// Instruction fetches are forbidden.
    pub const NO_EXECUTE: u64 = 1 << 63;
}

const ENTRIES: usize = 512;
const ADDRESS_MASK: u64 = 0x000f_ffff_ffff_f000;

/// Page tables under construction.
#[derive(Debug)]
pub struct PageTables {
    pml4: u64,
}

impl PageTables {
    /// Allocates an empty PML4.
    pub fn new() -> Result<Self, BootError> {
        Ok(Self {
            pml4: allocate_table()?,
        })
    }

    /// Physical address of the PML4, to be loaded into `CR3`.
    pub fn root(&self) -> u64 {
        self.pml4
    }

    /// Identity-maps `[0, end)` and maps it again at [`HHDM_OFFSET`], using
    /// 2 MiB pages. The identity mapping stays executable because the
    /// bootloader runs from it while switching to these tables.
    pub fn map_physical_memory(&mut self, end: u64) -> Result<(), BootError> {
        use flags::*;
        let mut phys = 0;
        while phys < end {
            self.map(phys, phys, PRESENT | WRITABLE, true)?;
            self.map(
                HHDM_OFFSET + phys,
                phys,
                PRESENT | WRITABLE | NO_EXECUTE,
                true,
            )?;
            phys += LARGE_PAGE_SIZE;
        }
        Ok(())
    }

    /// Maps the 4 KiB page at `virt` to `phys` with `flags`.
    pub fn map_page(&mut self, virt: u64, phys: u64, flags: u64) -> Result<(), BootError> {
        self.map(virt, phys, flags, false)
    }

    fn map(&mut self, virt: u64, phys: u64, flags: u64, huge: bool) -> Result<(), BootError> {
        let (page_size, levels) = if huge {
            (LARGE_PAGE_SIZE, 2)
        } else {
            (PAGE_SIZE, 3)
        };
        debug_assert!(virt.is_multiple_of(page_size) && phys.is_multiple_of(page_size));

        let mut table = self.pml4;
        for level in 0..levels {
            let shift = 39 - 9 * level;
            let entry = entry_mut(table, virt, shift);
            if *entry & flags::PRESENT == 0 {
                *entry = allocate_table()? | flags::PRESENT | flags::WRITABLE;
            } else if *entry & flags::HUGE != 0 {
                return Err(BootError::AlreadyMapped(virt));
            }
            table = *entry & ADDRESS_MASK;
        }

        let shift = if huge { 21 } else { 12 };
        let entry = entry_mut(table, virt, shift);
        if *entry & flags::PRESENT != 0 {
            return Err(BootError::AlreadyMapped(virt));
        }
        *entry = phys | flags | if huge { flags::HUGE } else { 0 };
        Ok(())
    }
}

fn entry_mut(table: u64, virt: u64, shift: u32) -> &'static mut u64 {
    let index = ((virt >> shift) as usize) % ENTRIES;
    // SAFETY: `table` is an identity-mapped page table page allocated by
    // `allocate_table`, and `index` is in bounds.
    unsafe { &mut *(table as *mut u64).add(index) }
}

fn allocate_table() -> Result<u64, BootError> {
    system::allocate_pages(oem_type::PAGE_TABLES, 1)
}
