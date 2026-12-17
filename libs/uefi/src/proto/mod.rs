//! Protocols used by the bootloader.

pub mod file;
pub mod gop;
pub mod loaded_image;
pub mod text;

use crate::Guid;

/// Implemented by protocol interface structures, binding them to their GUID.
///
/// # Safety
///
/// `GUID` must identify a protocol whose interface has exactly the layout of
/// `Self`.
pub unsafe trait Protocol {
    /// The protocol GUID.
    const GUID: Guid;
}
