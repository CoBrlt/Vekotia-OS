//! Access to the UEFI system table and thin wrappers around boot services.

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

use vekotia_bootinfo::layout::PAGE_SIZE;
use vekotia_uefi::Handle;
use vekotia_uefi::boot::{AllocateType, BootServices};
use vekotia_uefi::proto::Protocol;
use vekotia_uefi::table::{ConfigurationTable, SystemTable};

use crate::error::BootError;

static SYSTEM_TABLE: AtomicPtr<SystemTable> = AtomicPtr::new(ptr::null_mut());

/// Records the system table.
///
/// # Safety
///
/// `table` must be the system table passed to the image entry point.
pub unsafe fn init(table: *mut SystemTable) {
    SYSTEM_TABLE.store(table, Ordering::Release);
}

/// Forgets the system table. Called right before `ExitBootServices`, after
/// which boot services and the console must no longer be used.
pub fn retire() {
    SYSTEM_TABLE.store(ptr::null_mut(), Ordering::Release);
}

/// Returns `true` until [`retire`] is called.
pub fn boot_services_active() -> bool {
    !SYSTEM_TABLE.load(Ordering::Acquire).is_null()
}

/// Returns the system table.
///
/// # Panics
///
/// Panics if boot services have been exited.
pub fn system_table() -> &'static SystemTable {
    let table = SYSTEM_TABLE.load(Ordering::Acquire);
    assert!(!table.is_null(), "boot services are no longer available");
    // SAFETY: the pointer was provided by the firmware and stays valid until
    // `retire` is called.
    unsafe { &*table }
}

/// Returns the boot services table.
pub fn boot_services() -> &'static BootServices {
    // SAFETY: valid while boot services are active, which `system_table`
    // asserts.
    unsafe { &*system_table().boot_services }
}

/// Disables the firmware watchdog, which would otherwise reset the machine
/// after five minutes.
pub fn disable_watchdog() {
    // SAFETY: valid arguments; failure is harmless.
    unsafe { (boot_services().set_watchdog_timer)(0, 0, 0, ptr::null()) };
}

/// Busy-waits for `seconds`.
pub fn stall_seconds(seconds: usize) {
    if boot_services_active() {
        // SAFETY: `Stall` has no preconditions.
        unsafe { (boot_services().stall)(seconds * 1_000_000) };
    }
}

/// Allocates `count` contiguous, zeroed 4 KiB pages tagged with `memory_type`.
pub fn allocate_pages(memory_type: u32, count: u64) -> Result<u64, BootError> {
    let mut address = 0u64;
    // SAFETY: `address` is a valid output location.
    unsafe {
        (boot_services().allocate_pages)(
            AllocateType::AnyPages,
            memory_type,
            count as usize,
            &mut address,
        )
    }
    .to_result()
    .map_err(|status| BootError::Uefi("AllocatePages", status))?;

    // SAFETY: the firmware just handed us `count` pages at `address`, which
    // is identity-mapped while boot services are active.
    unsafe { ptr::write_bytes(address as *mut u8, 0, (count * PAGE_SIZE) as usize) };
    Ok(address)
}

/// Allocates `size` bytes from the pool as `LoaderData`.
pub fn allocate_pool(size: usize) -> Result<*mut u8, BootError> {
    let mut buffer = ptr::null_mut();
    // SAFETY: `buffer` is a valid output location.
    unsafe {
        (boot_services().allocate_pool)(
            vekotia_uefi::boot::memory_type::LOADER_DATA,
            size,
            &mut buffer,
        )
    }
    .to_result()
    .map_err(|status| BootError::Uefi("AllocatePool", status))?;
    Ok(buffer)
}

/// Returns a pool allocation to the firmware.
///
/// # Safety
///
/// `buffer` must come from [`allocate_pool`] and not be used afterwards.
pub unsafe fn free_pool(buffer: *mut u8) {
    // SAFETY: guaranteed by the caller.
    unsafe { (boot_services().free_pool)(buffer) };
}

/// Retrieves protocol `P` from `handle`.
pub fn handle_protocol<P: Protocol>(handle: Handle) -> Result<*mut P, BootError> {
    let mut interface: *mut c_void = ptr::null_mut();
    // SAFETY: valid GUID and output pointers.
    unsafe { (boot_services().handle_protocol)(handle, &P::GUID, &mut interface) }
        .to_result()
        .map_err(|status| BootError::Uefi("HandleProtocol", status))?;
    Ok(interface.cast())
}

/// Finds the first instance of protocol `P`.
pub fn locate_protocol<P: Protocol>() -> Result<*mut P, BootError> {
    let mut interface: *mut c_void = ptr::null_mut();
    // SAFETY: valid GUID and output pointers; no registration key.
    unsafe { (boot_services().locate_protocol)(&P::GUID, ptr::null_mut(), &mut interface) }
        .to_result()
        .map_err(|status| BootError::Uefi("LocateProtocol", status))?;
    Ok(interface.cast())
}

/// Returns the firmware configuration tables.
pub fn configuration_tables() -> &'static [ConfigurationTable] {
    // SAFETY: the system table is the firmware-provided one.
    unsafe { system_table().configuration_tables() }
}
