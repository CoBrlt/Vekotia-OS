//! UEFI memory map retrieval and translation into the boot protocol format.

use core::{ptr, slice};

use vekotia_bootinfo::layout::{HHDM_MIN_SIZE, LARGE_PAGE_SIZE, PAGE_SIZE};
use vekotia_bootinfo::{MemoryRegion, MemoryRegionKind};
use vekotia_uefi::Status;
use vekotia_uefi::boot::{MemoryDescriptor, memory_type as mt};

use crate::error::BootError;
use crate::oem_type;
use crate::system;

/// A buffer holding a UEFI memory map.
#[derive(Debug)]
pub struct MemoryMapBuffer {
    buffer: *mut u8,
    capacity: usize,
    size: usize,
    descriptor_size: usize,
    /// Key identifying the current map, required by `ExitBootServices`.
    pub key: usize,
}

impl MemoryMapBuffer {
    /// Allocates a buffer large enough for the current memory map plus
    /// `extra` descriptors of slack, to absorb allocations made afterwards.
    pub fn allocate(extra: usize) -> Result<Self, BootError> {
        let (mut size, mut key, mut descriptor_size, mut version) = (0, 0, 0, 0);
        // SAFETY: querying the size with a null buffer is allowed.
        let status = unsafe {
            (system::boot_services().get_memory_map)(
                &mut size,
                ptr::null_mut(),
                &mut key,
                &mut descriptor_size,
                &mut version,
            )
        };
        if status != Status::BUFFER_TOO_SMALL {
            return Err(BootError::Uefi("GetMemoryMap", status));
        }
        // The pool allocation below may itself split a region.
        let capacity = size + (extra + 2) * descriptor_size;
        let buffer = system::allocate_pool(capacity)?;
        Ok(Self {
            buffer,
            capacity,
            size: 0,
            descriptor_size,
            key: 0,
        })
    }

    /// Fetches the current memory map into the buffer.
    ///
    /// After boot services are exited this may still be called, as required
    /// by the specification when `ExitBootServices` fails.
    pub fn refresh(&mut self) -> Result<(), BootError> {
        let mut size = self.capacity;
        let mut version = 0;
        // SAFETY: the buffer holds `capacity` bytes.
        unsafe {
            (system::boot_services().get_memory_map)(
                &mut size,
                self.buffer.cast(),
                &mut self.key,
                &mut self.descriptor_size,
                &mut version,
            )
        }
        .to_result()
        .map_err(|s| BootError::Uefi("GetMemoryMap", s))?;
        self.size = size;
        Ok(())
    }

    /// Maximum number of descriptors the buffer can hold.
    pub fn capacity(&self) -> usize {
        self.capacity / self.descriptor_size
    }

    /// Iterates over the descriptors of the last [`refresh`](Self::refresh).
    pub fn descriptors(&self) -> impl Iterator<Item = MemoryDescriptor> + '_ {
        // SAFETY: the firmware wrote `size` bytes into the buffer.
        let bytes = unsafe { slice::from_raw_parts(self.buffer, self.size) };
        bytes.chunks_exact(self.descriptor_size).map(|chunk| {
            // SAFETY: each chunk starts with a descriptor; the buffer may not
            // be suitably aligned for every stride, hence the unaligned read.
            unsafe { ptr::read_unaligned(chunk.as_ptr().cast::<MemoryDescriptor>()) }
        })
    }

    /// Returns the buffer to the firmware.
    pub fn free(self) {
        // SAFETY: the buffer comes from `allocate_pool` and is not used again.
        unsafe { system::free_pool(self.buffer) };
    }
}

/// Returns the end of physical memory to cover with the direct map: the end
/// of the highest RAM region reported by the firmware, rounded up to 2 MiB
/// and never below [`HHDM_MIN_SIZE`].
///
/// Reserved and MMIO ranges are ignored: firmware commonly reports reserved
/// holes near the top of the physical address space, which would make the
/// direct map needlessly large. MMIO below 4 GiB is covered by the minimum.
pub fn max_physical_address() -> Result<u64, BootError> {
    let mut map = MemoryMapBuffer::allocate(0)?;
    map.refresh()?;
    let end = map
        .descriptors()
        .filter(|d| region_kind(d.ty).is_ram())
        .map(|d| d.physical_start + d.number_of_pages * PAGE_SIZE)
        .max()
        .unwrap_or(0);
    map.free();
    Ok(end.next_multiple_of(LARGE_PAGE_SIZE).max(HHDM_MIN_SIZE))
}

/// Maps a UEFI memory type to the boot protocol classification.
pub fn region_kind(ty: u32) -> MemoryRegionKind {
    use MemoryRegionKind as K;
    match ty {
        mt::CONVENTIONAL => K::Usable,
        mt::LOADER_CODE | mt::LOADER_DATA | mt::BOOT_SERVICES_CODE | mt::BOOT_SERVICES_DATA => {
            K::BootloaderReclaimable
        }
        mt::RUNTIME_SERVICES_CODE | mt::RUNTIME_SERVICES_DATA => K::FirmwareRuntime,
        mt::ACPI_RECLAIM => K::AcpiReclaimable,
        mt::ACPI_NVS => K::AcpiNvs,
        mt::MMIO | mt::MMIO_PORT_SPACE => K::Mmio,
        mt::UNUSABLE => K::Unusable,
        oem_type::KERNEL => K::Kernel,
        oem_type::KERNEL_STACK => K::KernelStack,
        oem_type::PAGE_TABLES => K::PageTables,
        oem_type::BOOT_INFO => K::BootInfo,
        oem_type::MODULES => K::Modules,
        _ => K::Reserved,
    }
}

/// Converts the descriptors of `map` into `out` and normalises the result.
/// Returns the number of regions written.
pub fn convert(map: &MemoryMapBuffer, out: &mut [MemoryRegion]) -> usize {
    let mut len = 0;
    for (slot, d) in out.iter_mut().zip(map.descriptors()) {
        *slot = MemoryRegion::new(
            d.physical_start,
            d.number_of_pages * PAGE_SIZE,
            region_kind(d.ty),
        );
        len += 1;
    }
    vekotia_bootinfo::normalize(&mut out[..len])
}
