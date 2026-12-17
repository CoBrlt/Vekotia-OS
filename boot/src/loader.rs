//! Loading the kernel ELF image.

use vekotia_bootinfo::KernelImage;
use vekotia_bootinfo::layout::{KERNEL_BASE, PAGE_SIZE};
use vekotia_elf::ElfFile;

use crate::error::BootError;
use crate::paging::{PageTables, flags};
use crate::{oem_type, system};

/// A kernel loaded in memory and mapped in the page tables.
#[derive(Debug)]
pub struct LoadedKernel {
    /// Virtual address of the entry point.
    pub entry: u64,
    /// Placement of the image.
    pub image: KernelImage,
}

/// Loads every `PT_LOAD` segment of `file` into one contiguous physical
/// block and maps each segment with its own permissions.
pub fn load_kernel(file: &[u8], tables: &mut PageTables) -> Result<LoadedKernel, BootError> {
    let elf = ElfFile::parse(file)?;

    let mut start = u64::MAX;
    let mut end = 0;
    for ph in elf.load_segments() {
        if ph.vaddr < KERNEL_BASE {
            return Err(BootError::InvalidKernel("segment below KERNEL_BASE"));
        }
        start = start.min(ph.vaddr);
        end = end.max(ph.vaddr + ph.mem_size);
    }
    if start >= end {
        return Err(BootError::InvalidKernel("no loadable segment"));
    }
    if !(start..end).contains(&elf.entry()) {
        return Err(BootError::InvalidKernel("entry point outside the image"));
    }

    let virt_base = start & !(PAGE_SIZE - 1);
    let size = end.next_multiple_of(PAGE_SIZE) - virt_base;
    let phys_base = system::allocate_pages(oem_type::KERNEL, size / PAGE_SIZE)?;

    for ph in elf.load_segments() {
        let data = elf.segment_data(&ph);
        let dest = phys_base + (ph.vaddr - virt_base);
        // SAFETY: `dest..dest + file_size` lies within the freshly allocated,
        // identity-mapped block; the BSS part is already zeroed.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), dest as *mut u8, data.len());
        }

        let mut page_flags = flags::PRESENT;
        if ph.is_writable() {
            page_flags |= flags::WRITABLE;
        }
        if !ph.is_executable() {
            page_flags |= flags::NO_EXECUTE;
        }

        let first = ph.vaddr & !(PAGE_SIZE - 1);
        let last = (ph.vaddr + ph.mem_size).next_multiple_of(PAGE_SIZE);
        for virt in (first..last).step_by(PAGE_SIZE as usize) {
            tables.map_page(virt, phys_base + (virt - virt_base), page_flags)?;
        }
    }

    Ok(LoadedKernel {
        entry: elf.entry(),
        image: KernelImage {
            phys_base,
            virt_base,
            size,
        },
    })
}
