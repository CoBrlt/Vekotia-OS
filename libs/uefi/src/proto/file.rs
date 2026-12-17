//! Simple file system and file protocols (§13.4, §13.5).

use core::ffi::c_void;

use super::Protocol;
use crate::{Guid, Status};

/// `EFI_SIMPLE_FILE_SYSTEM_PROTOCOL`.
#[derive(Debug)]
#[repr(C)]
pub struct SimpleFileSystem {
    /// Protocol revision.
    pub revision: u64,
    /// `OpenVolume`: opens the root directory.
    pub open_volume: unsafe extern "efiapi" fn(*mut Self, *mut *mut File) -> Status,
}

// SAFETY: layout matches the specification for this GUID.
unsafe impl Protocol for SimpleFileSystem {
    const GUID: Guid = Guid::new(
        0x964e_5b22,
        0x6459,
        0x11d2,
        [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
    );
}

/// Open mode: read.
pub const FILE_MODE_READ: u64 = 0x1;

/// `EFI_FILE_PROTOCOL`, up to `GetInfo`.
#[derive(Debug)]
#[repr(C)]
pub struct File {
    /// Protocol revision.
    pub revision: u64,
    /// `Open`: opens a file relative to this directory.
    pub open: unsafe extern "efiapi" fn(*mut Self, *mut *mut File, *const u16, u64, u64) -> Status,
    /// `Close`.
    pub close: unsafe extern "efiapi" fn(*mut Self) -> Status,
    delete: usize,
    /// `Read`: reads up to `*size` bytes, updates `*size` with the amount read.
    pub read: unsafe extern "efiapi" fn(*mut Self, *mut usize, *mut c_void) -> Status,
    write: usize,
    get_position: usize,
    set_position: usize,
    /// `GetInfo`.
    pub get_info:
        unsafe extern "efiapi" fn(*mut Self, *const Guid, *mut usize, *mut c_void) -> Status,
}

/// GUID of the `EFI_FILE_INFO` information type.
pub const FILE_INFO_GUID: Guid = Guid::new(
    0x0957_6e92,
    0x6d3f,
    0x11d2,
    [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);

/// Fixed-size head of `EFI_FILE_INFO`; a variable-length file name follows.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct FileInfoHeader {
    /// Size of the whole structure, file name included.
    pub size: u64,
    /// File size in bytes.
    pub file_size: u64,
    /// Space consumed on the volume.
    pub physical_size: u64,
    /// Creation, last access and modification times (`EFI_TIME` × 3).
    pub times: [[u8; 16]; 3],
    /// File attributes.
    pub attribute: u64,
}
