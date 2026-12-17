//! System table and configuration tables (§4.3, §4.6).

use core::ffi::c_void;

use crate::boot::BootServices;
use crate::proto::text::SimpleTextOutput;
use crate::{Guid, Handle, TableHeader};

/// `EFI_SYSTEM_TABLE`.
#[derive(Debug)]
#[repr(C)]
pub struct SystemTable {
    /// Table header.
    pub hdr: TableHeader,
    /// Null-terminated UCS-2 firmware vendor string.
    pub firmware_vendor: *const u16,
    /// Firmware revision.
    pub firmware_revision: u32,
    /// Console input handle.
    pub console_in_handle: Handle,
    /// Console input protocol (unused).
    pub con_in: *mut c_void,
    /// Console output handle.
    pub console_out_handle: Handle,
    /// Console output protocol.
    pub con_out: *mut SimpleTextOutput,
    /// Standard error handle.
    pub standard_error_handle: Handle,
    /// Standard error protocol.
    pub std_err: *mut SimpleTextOutput,
    /// Runtime services (unused).
    pub runtime_services: *mut c_void,
    /// Boot services; invalid after `ExitBootServices`.
    pub boot_services: *mut BootServices,
    /// Number of entries in `configuration_table`.
    pub number_of_table_entries: usize,
    /// Vendor configuration tables (ACPI, SMBIOS…).
    pub configuration_table: *const ConfigurationTable,
}

impl SystemTable {
    /// Returns the configuration tables.
    ///
    /// # Safety
    ///
    /// The system table must be the valid one provided by the firmware.
    pub unsafe fn configuration_tables(&self) -> &[ConfigurationTable] {
        if self.configuration_table.is_null() {
            return &[];
        }
        // SAFETY: the firmware guarantees the pointer/length pair is valid.
        unsafe {
            core::slice::from_raw_parts(self.configuration_table, self.number_of_table_entries)
        }
    }
}

/// `EFI_CONFIGURATION_TABLE`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct ConfigurationTable {
    /// Identifies the table.
    pub vendor_guid: Guid,
    /// Address of the table.
    pub vendor_table: *mut c_void,
}

/// GUID of the ACPI 2.0+ RSDP configuration table.
pub const ACPI_20_TABLE_GUID: Guid = Guid::new(
    0x8868_e871,
    0xe4f1,
    0x11d3,
    [0xbc, 0x22, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81],
);

/// GUID of the ACPI 1.0 RSDP configuration table.
pub const ACPI_TABLE_GUID: Guid = Guid::new(
    0xeb9d_2d30,
    0x2d88,
    0x11d3,
    [0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d],
);
