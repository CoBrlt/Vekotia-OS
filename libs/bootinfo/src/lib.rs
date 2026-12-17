//! Vekotia boot protocol.
//!
//! This crate is the single source of truth for the binary contract between
//! the bootloader (`vekotia-boot`) and the kernel (`vekotia-kernel`). Every
//! type is `#[repr(C)]` and only contains plain integers, so both sides agree
//! on the layout regardless of compiler version.
//!
//! See `docs/architecture/boot-protocol.md` for the prose specification.

#![no_std]

pub mod layout;
mod memory;

pub use memory::{MemoryRegion, MemoryRegionKind, normalize};

/// Magic value stored in [`BootInfo::magic`] (`"VEKOBOOT"` in little endian).
pub const BOOTINFO_MAGIC: u64 = u64::from_le_bytes(*b"VEKOBOOT");

/// Version of the boot protocol described by this crate.
///
/// Must be incremented whenever the layout of [`BootInfo`] or of any type it
/// references changes.
pub const BOOTINFO_VERSION: u32 = 2;

/// Information handed by the bootloader to the kernel entry point.
///
/// All addresses stored in this structure are **virtual** addresses valid in
/// the address space set up by the bootloader, unless the field name ends in
/// `_phys`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct BootInfo {
    /// Must be [`BOOTINFO_MAGIC`].
    pub magic: u64,
    /// Must be [`BOOTINFO_VERSION`].
    pub version: u32,
    /// Size in bytes of this structure, as seen by the bootloader.
    pub size: u32,
    /// Physical memory map, sorted by start address, without overlaps.
    pub memory_map: MemoryMap,
    /// Virtual address at which all physical memory is mapped.
    pub physical_memory_offset: u64,
    /// Where the kernel image was loaded.
    pub kernel: KernelImage,
    /// Initial kernel stack.
    pub stack: Stack,
    /// Linear framebuffer, if the firmware provided one.
    pub framebuffer: Framebuffer,
    /// Physical address of the ACPI RSDP, or 0 if not found.
    pub rsdp_phys: u64,
    /// Initial ramdisk, empty if none was found.
    pub initrd: Module,
}

impl BootInfo {
    /// Returns `true` if the magic number, version and size all match what
    /// this crate expects.
    pub fn is_valid(&self) -> bool {
        self.magic == BOOTINFO_MAGIC
            && self.version == BOOTINFO_VERSION
            && self.size as usize == core::mem::size_of::<Self>()
    }
}

/// Location of the memory region array.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct MemoryMap {
    /// Virtual address of the first [`MemoryRegion`].
    pub regions: u64,
    /// Number of regions.
    pub len: u64,
}

impl MemoryMap {
    /// Returns the regions as a slice.
    ///
    /// # Safety
    ///
    /// `regions` must point to `len` initialised [`MemoryRegion`]s that stay
    /// valid and unmodified for `'a`.
    pub unsafe fn as_slice<'a>(&self) -> &'a [MemoryRegion] {
        if self.len == 0 {
            return &[];
        }
        // SAFETY: guaranteed by the caller.
        unsafe {
            core::slice::from_raw_parts(self.regions as *const MemoryRegion, self.len as usize)
        }
    }
}

/// A file loaded in memory by the bootloader for the kernel.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Module {
    /// Virtual address of the first byte; 0 if absent.
    pub address: u64,
    /// Size in bytes; 0 if absent.
    pub size: u64,
}

impl Module {
    /// A placeholder describing an absent module.
    pub const NONE: Self = Self {
        address: 0,
        size: 0,
    };

    /// Returns the contents.
    ///
    /// # Safety
    ///
    /// The module must have been loaded by the bootloader, and its memory
    /// must stay valid and unmodified for `'a`.
    pub unsafe fn as_slice<'a>(&self) -> &'a [u8] {
        if self.size == 0 {
            return &[];
        }
        // SAFETY: guaranteed by the caller.
        unsafe { core::slice::from_raw_parts(self.address as *const u8, self.size as usize) }
    }
}

/// Placement of the kernel image.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct KernelImage {
    /// Physical address of the lowest loaded segment.
    pub phys_base: u64,
    /// Virtual address of the lowest loaded segment.
    pub virt_base: u64,
    /// Size in bytes of the virtual range spanned by the loaded segments.
    pub size: u64,
}

/// Initial kernel stack. The stack grows down from `top`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Stack {
    /// Virtual address of the lowest byte of the stack.
    pub bottom: u64,
    /// Virtual address one past the highest byte of the stack.
    pub top: u64,
}

/// Pixel layout of a [`Framebuffer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PixelFormat {
    /// No framebuffer is available.
    None = 0,
    /// 32 bits per pixel: red, green, blue, reserved (byte order).
    Rgb = 1,
    /// 32 bits per pixel: blue, green, red, reserved (byte order).
    Bgr = 2,
}

/// Linear framebuffer description.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Framebuffer {
    /// Virtual address of the first pixel.
    pub address: u64,
    /// Total size in bytes.
    pub size: u64,
    /// Visible width in pixels.
    pub width: u32,
    /// Visible height in pixels.
    pub height: u32,
    /// Number of **pixels** between the start of two consecutive lines.
    pub stride: u32,
    /// Pixel layout; [`PixelFormat::None`] if no framebuffer is present.
    pub format: PixelFormat,
}

impl Framebuffer {
    /// A placeholder describing the absence of a framebuffer.
    pub const NONE: Self = Self {
        address: 0,
        size: 0,
        width: 0,
        height: 0,
        stride: 0,
        format: PixelFormat::None,
    };

    /// Returns `true` if a framebuffer is described.
    pub fn is_present(&self) -> bool {
        self.format != PixelFormat::None && self.address != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, size_of};

    #[test]
    fn magic_spells_vekoboot() {
        assert_eq!(&BOOTINFO_MAGIC.to_le_bytes(), b"VEKOBOOT");
    }

    /// Guards the binary layout: any change here is a protocol change and
    /// must come with a [`BOOTINFO_VERSION`] bump.
    #[test]
    fn layout_is_stable() {
        assert_eq!(size_of::<MemoryRegion>(), 24);
        assert_eq!(size_of::<MemoryMap>(), 16);
        assert_eq!(size_of::<KernelImage>(), 24);
        assert_eq!(size_of::<Stack>(), 16);
        assert_eq!(size_of::<Framebuffer>(), 32);
        assert_eq!(size_of::<Module>(), 16);
        assert_eq!(size_of::<BootInfo>(), 136);
        assert_eq!(align_of::<BootInfo>(), 8);
    }

    #[test]
    fn validity_check() {
        let mut info = BootInfo {
            magic: BOOTINFO_MAGIC,
            version: BOOTINFO_VERSION,
            size: size_of::<BootInfo>() as u32,
            memory_map: MemoryMap { regions: 0, len: 0 },
            physical_memory_offset: layout::HHDM_OFFSET,
            kernel: KernelImage {
                phys_base: 0,
                virt_base: 0,
                size: 0,
            },
            stack: Stack { bottom: 0, top: 0 },
            framebuffer: Framebuffer::NONE,
            rsdp_phys: 0,
            initrd: Module::NONE,
        };
        assert!(info.is_valid());
        info.version += 1;
        assert!(!info.is_valid());
    }
}
