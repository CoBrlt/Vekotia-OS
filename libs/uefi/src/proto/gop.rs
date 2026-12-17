//! `EFI_GRAPHICS_OUTPUT_PROTOCOL` (§12.9).

use super::Protocol;
use crate::Guid;

/// Graphics output protocol, up to `mode`.
#[derive(Debug)]
#[repr(C)]
pub struct GraphicsOutput {
    query_mode: usize,
    set_mode: usize,
    blt: usize,
    /// Current mode.
    pub mode: *const GraphicsMode,
}

// SAFETY: layout matches the specification for this GUID.
unsafe impl Protocol for GraphicsOutput {
    const GUID: Guid = Guid::new(
        0x9042_a9de,
        0x23dc,
        0x4a38,
        [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a],
    );
}

/// `EFI_GRAPHICS_OUTPUT_PROTOCOL_MODE`.
#[derive(Debug)]
#[repr(C)]
pub struct GraphicsMode {
    /// Number of modes supported.
    pub max_mode: u32,
    /// Current mode number.
    pub mode: u32,
    /// Information about the current mode.
    pub info: *const GraphicsModeInfo,
    /// Size of `info`.
    pub size_of_info: usize,
    /// Physical address of the linear framebuffer.
    pub frame_buffer_base: u64,
    /// Size of the framebuffer in bytes.
    pub frame_buffer_size: usize,
}

/// `EFI_GRAPHICS_PIXEL_FORMAT`.
pub mod pixel_format {
    /// 8-bit red, green, blue, reserved.
    pub const RGB_RESERVED_8BIT: u32 = 0;
    /// 8-bit blue, green, red, reserved.
    pub const BGR_RESERVED_8BIT: u32 = 1;
    /// Layout described by a bit mask.
    pub const BIT_MASK: u32 = 2;
    /// No linear framebuffer, only `Blt`.
    pub const BLT_ONLY: u32 = 3;
}

/// `EFI_GRAPHICS_OUTPUT_MODE_INFORMATION`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct GraphicsModeInfo {
    /// Structure version.
    pub version: u32,
    /// Horizontal resolution in pixels.
    pub horizontal_resolution: u32,
    /// Vertical resolution in pixels.
    pub vertical_resolution: u32,
    /// One of [`pixel_format`].
    pub pixel_format: u32,
    /// Red, green, blue and reserved masks for [`pixel_format::BIT_MASK`].
    pub pixel_information: [u32; 4],
    /// Pixels per scan line (≥ horizontal resolution).
    pub pixels_per_scan_line: u32,
}
