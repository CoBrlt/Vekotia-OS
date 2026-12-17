//! Validation and reporting of the information received from the bootloader.

use vekotia_bootinfo::{BOOTINFO_VERSION, BootInfo, MemoryRegionKind};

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
