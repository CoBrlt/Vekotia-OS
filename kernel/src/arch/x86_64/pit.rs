//! 8254 programmable interval timer, used only as a reference clock to
//! calibrate the local APIC timer.

use super::port::{inb, outb};

/// Input frequency of the PIT.
const FREQUENCY_HZ: u64 = 1_193_182;

const CHANNEL2_DATA: u16 = 0x42;
const COMMAND: u16 = 0x43;
/// Keyboard controller port B: gate and output of channel 2.
const PORT_B: u16 = 0x61;

/// Busy-waits for `ms` milliseconds (at most 50) using channel 2 in
/// one-shot mode, calling `start` right before the countdown begins.
pub fn wait_ms(ms: u64, start: impl FnOnce()) {
    assert!(
        ms > 0 && ms <= 50,
        "the 16-bit counter limits waits to ~54 ms"
    );
    let count = FREQUENCY_HZ * ms / 1000;
    // SAFETY: standard programming of PIT channel 2, whose output is only
    // wired to the (disabled) PC speaker and to port 0x61.
    unsafe {
        // Gate low, speaker off.
        let port_b = inb(PORT_B) & !0x03;
        outb(PORT_B, port_b);
        // Channel 2, lobyte/hibyte, mode 0 (interrupt on terminal count).
        outb(COMMAND, 0b1011_0000);
        outb(CHANNEL2_DATA, count as u8);
        outb(CHANNEL2_DATA, (count >> 8) as u8);
        // Raise the gate to start counting.
        start();
        outb(PORT_B, port_b | 0x01);
        // Output (bit 5) goes high at terminal count.
        while inb(PORT_B) & 0x20 == 0 {
            core::hint::spin_loop();
        }
        outb(PORT_B, port_b);
    }
}
