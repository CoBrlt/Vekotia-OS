//! Vekotia UEFI bootloader.
//!
//! Loads `\vekotia\kernel.elf` from the boot volume, builds the kernel's
//! initial address space, collects the information described by the boot
//! protocol and transfers control to the kernel. See
//! `docs/architecture/boot-protocol.md`.

#![no_std]
#![no_main]

mod console;
mod error;
mod fs;
mod handoff;
mod loader;
mod memory;
mod paging;
mod system;

use vekotia_bootinfo::layout::{HHDM_OFFSET, KERNEL_STACK_SIZE, PAGE_SIZE, phys_to_hhdm};
use vekotia_bootinfo::{Framebuffer, Module, PixelFormat, Stack};
use vekotia_uefi::boot::memory_type;
use vekotia_uefi::proto::gop::{GraphicsOutput, pixel_format};
use vekotia_uefi::table::{ACPI_20_TABLE_GUID, ACPI_TABLE_GUID, SystemTable};
use vekotia_uefi::{Handle, Status};

use crate::error::BootError;

/// Path of the kernel image on the boot volume.
const KERNEL_PATH: [u16; 20] = vekotia_uefi::text::ucs2(b"\\vekotia\\kernel.elf");

/// Path of the optional initial ramdisk on the boot volume.
const INITRD_PATH: [u16; 20] = vekotia_uefi::text::ucs2(b"\\vekotia\\initrd.img");

/// UEFI memory types used to tag the bootloader's allocations, so that they
/// can be told apart in the final memory map.
pub mod oem_type {
    use vekotia_uefi::boot::memory_type::OS_RESERVED_MIN;

    /// Loaded kernel segments.
    pub const KERNEL: u32 = OS_RESERVED_MIN + 1;
    /// Initial kernel stack.
    pub const KERNEL_STACK: u32 = OS_RESERVED_MIN + 2;
    /// Page tables.
    pub const PAGE_TABLES: u32 = OS_RESERVED_MIN + 3;
    /// Boot information and memory map.
    pub const BOOT_INFO: u32 = OS_RESERVED_MIN + 4;
    /// Modules for the kernel, such as the initrd.
    pub const MODULES: u32 = OS_RESERVED_MIN + 5;
}

/// UEFI entry point.
#[unsafe(no_mangle)]
extern "efiapi" fn efi_main(image: Handle, system_table: *mut SystemTable) -> Status {
    // SAFETY: the firmware passes a valid system table to the entry point.
    unsafe { system::init(system_table) };
    console::clear();
    println!("Vekotia boot {}", env!("CARGO_PKG_VERSION"));

    match boot(image) {
        Ok(never) => match never {},
        Err(err) => {
            println!("boot: fatal: {err}");
            system::stall_seconds(10);
            err.status()
        }
    }
}

fn boot(image: Handle) -> Result<core::convert::Infallible, BootError> {
    system::disable_watchdog();

    let kernel_file = fs::read_file(image, &KERNEL_PATH, memory_type::LOADER_DATA)?
        .ok_or(BootError::MissingFile("\\vekotia\\kernel.elf"))?;
    println!("boot: kernel image: {} KiB", kernel_file.len() / 1024);

    let initrd = match fs::read_file(image, &INITRD_PATH, oem_type::MODULES)? {
        Some(data) => {
            println!("boot: initrd: {} KiB", data.len() / 1024);
            Module {
                address: phys_to_hhdm(data.as_ptr() as u64),
                size: data.len() as u64,
            }
        }
        None => {
            println!("boot: no initrd");
            Module::NONE
        }
    };

    let max_phys = memory::max_physical_address()?;
    let mut tables = paging::PageTables::new()?;
    tables.map_physical_memory(max_phys)?;
    println!("boot: physical memory mapped up to {:#x}", max_phys);

    let kernel = loader::load_kernel(kernel_file, &mut tables)?;
    println!("boot: kernel entry at {:#x}", kernel.entry);

    let stack_phys = system::allocate_pages(oem_type::KERNEL_STACK, KERNEL_STACK_SIZE / PAGE_SIZE)?;
    let stack = Stack {
        bottom: phys_to_hhdm(stack_phys),
        top: phys_to_hhdm(stack_phys + KERNEL_STACK_SIZE),
    };

    let framebuffer = find_framebuffer();
    if framebuffer.is_present() {
        println!(
            "boot: framebuffer {}x{}",
            framebuffer.width, framebuffer.height
        );
    } else {
        println!("boot: no framebuffer");
    }
    let rsdp_phys = find_rsdp();

    println!("boot: exiting boot services");
    let handoff = handoff::Handoff {
        image,
        page_tables: tables,
        kernel,
        stack,
        framebuffer,
        rsdp_phys,
        initrd,
        physical_memory_offset: HHDM_OFFSET,
    };
    // SAFETY: everything the kernel needs has been loaded and mapped.
    unsafe { handoff.exit_and_jump() }
}

/// Describes the GOP framebuffer, if a linear one is available.
fn find_framebuffer() -> Framebuffer {
    let Ok(gop) = system::locate_protocol::<GraphicsOutput>() else {
        return Framebuffer::NONE;
    };
    // SAFETY: the firmware returned a valid protocol whose mode and info
    // pointers stay valid until boot services are exited.
    let (mode, info) = unsafe {
        let mode = &*(*gop).mode;
        (mode, &*mode.info)
    };
    let format = match info.pixel_format {
        pixel_format::RGB_RESERVED_8BIT => PixelFormat::Rgb,
        pixel_format::BGR_RESERVED_8BIT => PixelFormat::Bgr,
        _ => return Framebuffer::NONE,
    };
    Framebuffer {
        address: phys_to_hhdm(mode.frame_buffer_base),
        size: mode.frame_buffer_size as u64,
        width: info.horizontal_resolution,
        height: info.vertical_resolution,
        stride: info.pixels_per_scan_line,
        format,
    }
}

/// Returns the physical address of the ACPI RSDP, preferring ACPI 2.0.
fn find_rsdp() -> u64 {
    let tables = system::configuration_tables();
    [ACPI_20_TABLE_GUID, ACPI_TABLE_GUID]
        .iter()
        .find_map(|guid| tables.iter().find(|t| t.vendor_guid == *guid))
        .map_or(0, |t| t.vendor_table as u64)
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    if system::boot_services_active() {
        println!("boot: panic: {info}");
    }
    loop {
        // SAFETY: halting has no memory-safety implications.
        unsafe { core::arch::asm!("cli; hlt", options(nomem, nostack)) };
    }
}
