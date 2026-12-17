//! Boot services (§7).

use core::ffi::c_void;

use crate::{Guid, Handle, Status, TableHeader};

/// `EFI_ALLOCATE_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum AllocateType {
    /// Any available range.
    AnyPages = 0,
    /// Any range below the given address.
    MaxAddress = 1,
    /// Exactly the given address.
    Address = 2,
}

/// `EFI_MEMORY_TYPE` values. Kept as plain integers because firmware may
/// report values outside the enumeration (OEM and OS ranges).
pub mod memory_type {
    /// Not usable.
    pub const RESERVED: u32 = 0;
    /// Code of a loaded UEFI application.
    pub const LOADER_CODE: u32 = 1;
    /// Data of a loaded UEFI application.
    pub const LOADER_DATA: u32 = 2;
    /// Boot services driver code.
    pub const BOOT_SERVICES_CODE: u32 = 3;
    /// Boot services driver data.
    pub const BOOT_SERVICES_DATA: u32 = 4;
    /// Runtime services driver code.
    pub const RUNTIME_SERVICES_CODE: u32 = 5;
    /// Runtime services driver data.
    pub const RUNTIME_SERVICES_DATA: u32 = 6;
    /// Free memory.
    pub const CONVENTIONAL: u32 = 7;
    /// Memory with detected errors.
    pub const UNUSABLE: u32 = 8;
    /// ACPI tables, reclaimable once parsed.
    pub const ACPI_RECLAIM: u32 = 9;
    /// ACPI firmware storage.
    pub const ACPI_NVS: u32 = 10;
    /// Memory-mapped I/O.
    pub const MMIO: u32 = 11;
    /// Memory-mapped I/O port space.
    pub const MMIO_PORT_SPACE: u32 = 12;
    /// Processor-reserved code.
    pub const PAL_CODE: u32 = 13;
    /// Persistent memory.
    pub const PERSISTENT: u32 = 14;
    /// First value of the range reserved for operating system loaders.
    pub const OS_RESERVED_MIN: u32 = 0x8000_0000;
}

/// `EFI_MEMORY_DESCRIPTOR`.
///
/// The firmware may use a larger stride than `size_of::<MemoryDescriptor>()`;
/// always iterate with the descriptor size returned by `GetMemoryMap`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct MemoryDescriptor {
    /// One of [`memory_type`].
    pub ty: u32,
    /// Physical start, 4 KiB aligned.
    pub physical_start: u64,
    /// Virtual start (only meaningful after `SetVirtualAddressMap`).
    pub virtual_start: u64,
    /// Number of 4 KiB pages.
    pub number_of_pages: u64,
    /// Capability attributes.
    pub attribute: u64,
}

type Unused = usize;

/// `EFI_BOOT_SERVICES`, up to `LocateProtocol`.
#[derive(Debug)]
#[repr(C)]
pub struct BootServices {
    /// Table header.
    pub hdr: TableHeader,
    raise_tpl: Unused,
    restore_tpl: Unused,
    /// `AllocatePages`.
    pub allocate_pages: unsafe extern "efiapi" fn(AllocateType, u32, usize, *mut u64) -> Status,
    /// `FreePages`.
    pub free_pages: unsafe extern "efiapi" fn(u64, usize) -> Status,
    /// `GetMemoryMap`.
    pub get_memory_map: unsafe extern "efiapi" fn(
        *mut usize,
        *mut MemoryDescriptor,
        *mut usize,
        *mut usize,
        *mut u32,
    ) -> Status,
    /// `AllocatePool`.
    pub allocate_pool: unsafe extern "efiapi" fn(u32, usize, *mut *mut u8) -> Status,
    /// `FreePool`.
    pub free_pool: unsafe extern "efiapi" fn(*mut u8) -> Status,
    create_event: Unused,
    set_timer: Unused,
    wait_for_event: Unused,
    signal_event: Unused,
    close_event: Unused,
    check_event: Unused,
    install_protocol_interface: Unused,
    reinstall_protocol_interface: Unused,
    uninstall_protocol_interface: Unused,
    /// `HandleProtocol`.
    pub handle_protocol: unsafe extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    reserved: Unused,
    register_protocol_notify: Unused,
    locate_handle: Unused,
    locate_device_path: Unused,
    install_configuration_table: Unused,
    load_image: Unused,
    start_image: Unused,
    exit: Unused,
    unload_image: Unused,
    /// `ExitBootServices`.
    pub exit_boot_services: unsafe extern "efiapi" fn(Handle, usize) -> Status,
    get_next_monotonic_count: Unused,
    /// `Stall` (microseconds).
    pub stall: unsafe extern "efiapi" fn(usize) -> Status,
    /// `SetWatchdogTimer`.
    pub set_watchdog_timer: unsafe extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    connect_controller: Unused,
    disconnect_controller: Unused,
    open_protocol: Unused,
    close_protocol: Unused,
    open_protocol_information: Unused,
    protocols_per_handle: Unused,
    locate_handle_buffer: Unused,
    /// `LocateProtocol`.
    pub locate_protocol:
        unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status,
}
