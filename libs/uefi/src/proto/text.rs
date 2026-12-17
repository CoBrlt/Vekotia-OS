//! `EFI_SIMPLE_TEXT_OUTPUT_PROTOCOL` (§12.4).

use core::ffi::c_void;

use crate::Status;

/// Text console output, up to `clear_screen`.
#[derive(Debug)]
#[repr(C)]
pub struct SimpleTextOutput {
    /// `Reset`.
    pub reset: unsafe extern "efiapi" fn(*mut Self, bool) -> Status,
    /// `OutputString`: writes a null-terminated UCS-2 string.
    pub output_string: unsafe extern "efiapi" fn(*mut Self, *const u16) -> Status,
    test_string: usize,
    query_mode: usize,
    set_mode: usize,
    /// `SetAttribute`.
    pub set_attribute: unsafe extern "efiapi" fn(*mut Self, usize) -> Status,
    /// `ClearScreen`.
    pub clear_screen: unsafe extern "efiapi" fn(*mut Self) -> Status,
    set_cursor_position: usize,
    enable_cursor: usize,
    mode: *mut c_void,
}
