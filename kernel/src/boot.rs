//! Validation and reporting of the information received from the bootloader.

use core::sync::atomic::{AtomicPtr, Ordering};

use vekotia_bootinfo::{BOOTINFO_VERSION, BootInfo, MemoryRegionKind};

static BOOT_INFO: AtomicPtr<BootInfo> = AtomicPtr::new(core::ptr::null_mut());

/// Returns the boot information recorded by [`validate`].
#[cfg_attr(not(feature = "ktest"), allow(dead_code))]
pub fn info() -> &'static BootInfo {
    let info = BOOT_INFO.load(Ordering::Acquire);
    assert!(!info.is_null(), "boot information not validated yet");
    // SAFETY: only valid, 'static boot information is ever stored.
    unsafe { &*info }
}

/// Checks that `info` follows the boot protocol version this kernel was
/// built for, and panics otherwise.
pub fn validate(info: &'static BootInfo) -> &'static BootInfo {
    if !info.is_valid() {
        crate::error!(
            "unsupported boot information: magic {:#x}, version {} (expected {}), size {}",
            info.magic,
            info.version,
            BOOTINFO_VERSION,
            info.size,
        );
        panic!("incompatible bootloader");
    }
    BOOT_INFO.store(core::ptr::from_ref(info).cast_mut(), Ordering::Release);
    info
}

/// Logs a summary of the boot information.
pub fn report(info: &BootInfo) {
    // SAFETY: the bootloader guarantees the map stays valid and untouched
    // while the kernel runs, and nothing reclaims its memory yet.
    let regions = unsafe { info.memory_map.as_slice() };

    let mut usable = 0;
    let mut reclaimable = 0;
    for region in regions {
        crate::debug!(
            "  {:#014x}..{:#014x} {:?}",
            region.start,
            region.end(),
            region.kind
        );
        match region.kind {
            MemoryRegionKind::Usable => usable += region.len,
            kind if kind.is_reclaimable_ram() => reclaimable += region.len,
            _ => {}
        }
    }
    crate::info!(
        "memory: {} regions, {} MiB usable, {} MiB reclaimable",
        regions.len(),
        usable >> 20,
        reclaimable >> 20
    );
    crate::info!(
        "kernel image: {:#x} -> phys {:#x} ({} KiB)",
        info.kernel.virt_base,
        info.kernel.phys_base,
        info.kernel.size >> 10
    );

    let fb = &info.framebuffer;
    if fb.is_present() {
        crate::info!(
            "framebuffer: {}x{} {:?} at {:#x}",
            fb.width,
            fb.height,
            fb.format,
            fb.address
        );
    } else {
        crate::info!("framebuffer: none");
    }
    if info.rsdp_phys != 0 {
        crate::info!("acpi: rsdp at {:#x}", info.rsdp_phys);
    } else {
        crate::warn!("acpi: no rsdp");
    }
}

crate::ktest!(
    fn boot_info_is_valid() {
        let info = info();
        assert!(info.is_valid());
        assert_eq!(
            info.physical_memory_offset,
            vekotia_bootinfo::layout::HHDM_OFFSET
        );
    }
);

crate::ktest!(
    fn memory_map_is_sorted_and_disjoint() {
        // SAFETY: see `report`.
        let regions = unsafe { info().memory_map.as_slice() };
        assert!(!regions.is_empty());
        for pair in regions.windows(2) {
            assert!(
                pair[0].end() <= pair[1].start,
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
        for region in regions {
            assert_eq!(region.start % 4096, 0);
            assert_eq!(region.len % 4096, 0);
        }
    }
);

crate::ktest!(
    fn memory_map_describes_boot_allocations() {
        // SAFETY: see `report`.
        let regions = unsafe { info().memory_map.as_slice() };
        let info = info();
        let contains = |phys: u64, kind: MemoryRegionKind| {
            regions
                .iter()
                .any(|r| r.kind == kind && (r.start..r.end()).contains(&phys))
        };
        let hhdm = info.physical_memory_offset;

        assert!(contains(info.kernel.phys_base, MemoryRegionKind::Kernel));
        assert!(contains(
            info.stack.bottom - hhdm,
            MemoryRegionKind::KernelStack
        ));
        assert!(contains(
            info.memory_map.regions - hhdm,
            MemoryRegionKind::BootInfo
        ));
        assert!(
            regions
                .iter()
                .any(|r| r.kind == MemoryRegionKind::PageTables)
        );
        assert!(regions.iter().any(|r| r.kind == MemoryRegionKind::Usable));
    }
);

crate::ktest!(
    fn kernel_runs_on_boot_stack() {
        let info = info();
        let local = 0u8;
        let sp = core::ptr::from_ref(&local) as u64;
        assert!((info.stack.bottom..info.stack.top).contains(&sp));
    }
);

crate::ktest!(
    fn entry_point_lies_in_kernel_image() {
        let info = info();
        let entry = crate::_start as *const () as u64;
        assert!((info.kernel.virt_base..info.kernel.virt_base + info.kernel.size).contains(&entry));
    }
);
