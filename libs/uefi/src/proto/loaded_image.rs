//! `EFI_LOADED_IMAGE_PROTOCOL` (§9.1).

use core::ffi::c_void;

use super::Protocol;
use crate::table::SystemTable;
use crate::{Guid, Handle};

/// Describes a loaded UEFI image, up to `image_size`.
#[derive(Debug)]
#[repr(C)]
pub struct LoadedImage {
    /// Protocol revision.
    pub revision: u32,
    /// Handle of the image that loaded this one.
    pub parent_handle: Handle,
    /// The system table.
    pub system_table: *mut SystemTable,
    /// Handle of the device the image was loaded from.
    pub device_handle: Handle,
    /// Device path of the image file.
    pub file_path: *mut c_void,
    reserved: *mut c_void,
    /// Size of `load_options`, in bytes.
    pub load_options_size: u32,
    /// Command line passed to the image.
    pub load_options: *mut c_void,
    /// Base address of the image in memory.
    pub image_base: *mut c_void,
    /// Size of the image in memory.
    pub image_size: u64,
}

// SAFETY: layout matches the specification for this GUID.
unsafe impl Protocol for LoadedImage {
    const GUID: Guid = Guid::new(
        0x5b1b_31a1,
        0x9562,
        0x11d2,
        [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
    );
}
