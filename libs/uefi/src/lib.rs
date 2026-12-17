//! Minimal UEFI bindings.
//!
//! Only the parts of the UEFI 2.x specification used by the Vekotia
//! bootloader are described. Tables are declared up to the last member the
//! project needs: they are only ever accessed through firmware-provided
//! pointers, so omitting trailing members is sound. Unused function pointers
//! in the middle of a table are kept as `usize` placeholders to preserve the
//! layout.
//!
//! References are to the UEFI Specification, version 2.10.

#![no_std]

pub mod boot;
pub mod proto;
pub mod status;
pub mod table;
pub mod text;

use core::ffi::c_void;

pub use status::Status;

/// Opaque handle to a set of protocols (`EFI_HANDLE`).
pub type Handle = *mut c_void;

/// A UEFI GUID (`EFI_GUID`), in its in-memory mixed-endian layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl Guid {
    /// Builds a GUID from the fields of its textual representation
    /// `data1-data2-data3-data4[0..2]-data4[2..8]`.
    pub const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self {
            data1,
            data2,
            data3,
            data4,
        }
    }
}

/// Header shared by all UEFI tables (`EFI_TABLE_HEADER`, §4.2).
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct TableHeader {
    /// Table-specific signature.
    pub signature: u64,
    /// Specification revision the table conforms to.
    pub revision: u32,
    /// Size in bytes of the entire table, header included.
    pub header_size: u32,
    /// CRC32 of the table.
    pub crc32: u32,
    /// Reserved, must be 0.
    pub reserved: u32,
}
