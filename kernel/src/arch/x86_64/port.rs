//! I/O port access.

use core::arch::asm;

/// Writes a byte to an I/O port.
///
/// # Safety
///
/// Writing to an I/O port can have arbitrary side effects on the hardware;
/// the caller must know the device behind `port`.
#[inline]
pub unsafe fn outb(port: u16, value: u8) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags))
    };
}

/// Reads a byte from an I/O port.
///
/// # Safety
///
/// Reading an I/O port can have side effects on the hardware; the caller
/// must know the device behind `port`.
#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack, preserves_flags))
    };
    value
}

/// Writes a 32-bit value to an I/O port.
///
/// # Safety
///
/// Same as [`outb`].
#[inline]
pub unsafe fn outl(port: u16, value: u32) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem, nostack, preserves_flags))
    };
}

/// Writes a 16-bit value to an I/O port.
///
/// # Safety
///
/// Same as [`outb`].
#[inline]
pub unsafe fn outw(port: u16, value: u16) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") value, options(nomem, nostack, preserves_flags))
    };
}

/// Reads a 16-bit value from an I/O port.
///
/// # Safety
///
/// Same as [`inb`].
#[inline]
pub unsafe fn inw(port: u16) -> u16 {
    let value: u16;
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("in ax, dx", out("ax") value, in("dx") port, options(nomem, nostack, preserves_flags))
    };
    value
}

/// Reads a 32-bit value from an I/O port.
///
/// # Safety
///
/// Same as [`inb`].
#[inline]
pub unsafe fn inl(port: u16) -> u32 {
    let value: u32;
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("in eax, dx", out("eax") value, in("dx") port, options(nomem, nostack, preserves_flags))
    };
    value
}

/// Reads `width` (1, 2 or 4) bytes from an I/O port.
///
/// # Safety
///
/// Same as [`inb`].
pub unsafe fn read(port: u16, width: u8) -> Option<u32> {
    // SAFETY: guaranteed by the caller.
    unsafe {
        Some(match width {
            1 => u32::from(inb(port)),
            2 => u32::from(inw(port)),
            4 => inl(port),
            _ => return None,
        })
    }
}

/// Writes the low `width` (1, 2 or 4) bytes of `value` to an I/O port.
/// Returns `false` for an invalid width.
///
/// # Safety
///
/// Same as [`outb`].
pub unsafe fn write(port: u16, width: u8, value: u32) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        match width {
            1 => outb(port, value as u8),
            2 => outw(port, value as u16),
            4 => outl(port, value),
            _ => return false,
        }
    }
    true
}
