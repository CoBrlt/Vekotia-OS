//! Exiting boot services and jumping to the kernel.

use core::convert::Infallible;
use core::mem::size_of;

use vekotia_bootinfo::layout::{PAGE_SIZE, phys_to_hhdm};
use vekotia_bootinfo::{
    BOOTINFO_MAGIC, BOOTINFO_VERSION, BootInfo, Framebuffer, MemoryMap, MemoryRegion, Module, Stack,
};
use vekotia_uefi::Handle;

use crate::error::BootError;
use crate::loader::LoadedKernel;
use crate::memory::{self, MemoryMapBuffer};
use crate::paging::PageTables;
use crate::{oem_type, println, system};

/// Everything gathered before leaving the firmware.
#[derive(Debug)]
pub struct Handoff {
    /// Handle of the bootloader image.
    pub image: Handle,
    /// Kernel page tables.
    pub page_tables: PageTables,
    /// Loaded kernel.
    pub kernel: LoadedKernel,
    /// Initial kernel stack.
    pub stack: Stack,
    /// Framebuffer description.
    pub framebuffer: Framebuffer,
    /// ACPI RSDP physical address.
    pub rsdp_phys: u64,
    /// Initial ramdisk.
    pub initrd: Module,
    /// Direct map base.
    pub physical_memory_offset: u64,
}

impl Handoff {
    /// Exits boot services, fills in the [`BootInfo`] and jumps to the
    /// kernel. Only returns if exiting boot services fails.
    ///
    /// # Safety
    ///
    /// The kernel must be loaded and mapped in `page_tables`, together with
    /// the direct map of physical memory.
    pub unsafe fn exit_and_jump(self) -> Result<Infallible, BootError> {
        // Allocate everything up front: no allocation is possible once boot
        // services are gone. The slack absorbs the BootInfo allocation.
        let mut map = MemoryMapBuffer::allocate(8)?;
        let capacity = map.capacity();
        let info_size = size_of::<BootInfo>() + capacity * size_of::<MemoryRegion>();
        let info_phys =
            system::allocate_pages(oem_type::BOOT_INFO, (info_size as u64).div_ceil(PAGE_SIZE))?;

        map.refresh()?;
        // SAFETY: the key comes from the map just retrieved.
        let mut status =
            unsafe { (system::boot_services().exit_boot_services)(self.image, map.key) };
        if status.is_error() {
            // The map changed in between (e.g. an event fired): the
            // specification allows retrying with a fresh key.
            map.refresh()?;
            // SAFETY: same as above.
            status = unsafe { (system::boot_services().exit_boot_services)(self.image, map.key) };
        }
        if status.is_error() {
            println!("boot: ExitBootServices failed: {status}");
            return Err(BootError::Uefi("ExitBootServices", status));
        }
        system::retire();

        // From here on, only identity-mapped memory is touched.
        let regions_phys = info_phys + size_of::<BootInfo>() as u64;
        // SAFETY: the BootInfo pages hold `capacity` regions after the header.
        let regions =
            unsafe { core::slice::from_raw_parts_mut(regions_phys as *mut MemoryRegion, capacity) };
        let len = memory::convert(&map, regions);

        let info = BootInfo {
            magic: BOOTINFO_MAGIC,
            version: BOOTINFO_VERSION,
            size: size_of::<BootInfo>() as u32,
            memory_map: MemoryMap {
                regions: phys_to_hhdm(regions_phys),
                len: len as u64,
            },
            physical_memory_offset: self.physical_memory_offset,
            kernel: self.kernel.image,
            stack: self.stack,
            framebuffer: self.framebuffer,
            rsdp_phys: self.rsdp_phys,
            initrd: self.initrd,
        };
        // SAFETY: the page is identity-mapped, suitably aligned and owned.
        unsafe { (info_phys as *mut BootInfo).write(info) };

        // SAFETY: the page tables map the kernel, its stack and the BootInfo.
        unsafe {
            jump_to_kernel(
                self.page_tables.root(),
                self.stack.top,
                self.kernel.entry,
                phys_to_hhdm(info_phys),
            )
        }
    }
}

/// Switches to the kernel address space and stack, then jumps to `entry`
/// with `boot_info` as first argument.
///
/// # Safety
///
/// `pml4` must map the currently executing code at its identity address, as
/// well as `stack_top`, `entry` and `boot_info`.
unsafe fn jump_to_kernel(pml4: u64, stack_top: u64, entry: u64, boot_info: u64) -> ! {
    const EFER: u32 = 0xc000_0080;
    const EFER_NXE: u64 = 1 << 11;
    const CR0_WP: u64 = 1 << 16;

    // SAFETY: we run at CPL 0 in long mode. NXE is enabled before loading
    // page tables that use the NX bit, otherwise those entries would be
    // considered malformed.
    unsafe {
        core::arch::asm!(
            "cli",
            // EFER.NXE
            "mov ecx, {efer}",
            "rdmsr",
            "or eax, {nxe}",
            "wrmsr",
            // CR0.WP
            "mov rax, cr0",
            "or rax, {wp}",
            "mov cr0, rax",
            // Address space and stack switch.
            "mov cr3, r8",
            "mov rsp, r9",
            "xor ebp, ebp",
            "push rbp",
            "jmp r10",
            efer = const EFER,
            nxe = const EFER_NXE,
            wp = const CR0_WP,
            // Fixed registers: rax, rcx and rdx are clobbered above.
            in("r8") pml4,
            in("r9") stack_top,
            in("r10") entry,
            in("rdi") boot_info,
            options(noreturn),
        )
    }
}
