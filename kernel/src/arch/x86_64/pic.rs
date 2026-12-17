//! Legacy 8259 programmable interrupt controllers.
//!
//! The kernel uses the local APIC; the legacy PICs are remapped away from
//! the exception vectors and fully masked, so that a spurious legacy
//! interrupt cannot be mistaken for a CPU exception.

use super::port::outb;

const MASTER_COMMAND: u16 = 0x20;
const MASTER_DATA: u16 = 0x21;
const SLAVE_COMMAND: u16 = 0xa0;
const SLAVE_DATA: u16 = 0xa1;

/// First vector of the remapped legacy interrupts (16 vectors).
pub const LEGACY_VECTOR_BASE: u8 = 0x20;

/// Remaps and masks both PICs.
pub fn disable() {
    // SAFETY: standard 8259 initialisation sequence (ICW1–ICW4), followed
    // by masking every line.
    unsafe {
        outb(MASTER_COMMAND, 0x11); // ICW1: init, expect ICW4
        outb(SLAVE_COMMAND, 0x11);
        outb(MASTER_DATA, LEGACY_VECTOR_BASE); // ICW2: vector offsets
        outb(SLAVE_DATA, LEGACY_VECTOR_BASE + 8);
        outb(MASTER_DATA, 4); // ICW3: slave on IRQ2
        outb(SLAVE_DATA, 2);
        outb(MASTER_DATA, 0x01); // ICW4: 8086 mode
        outb(SLAVE_DATA, 0x01);
        outb(MASTER_DATA, 0xff); // mask everything
        outb(SLAVE_DATA, 0xff);
    }
}
