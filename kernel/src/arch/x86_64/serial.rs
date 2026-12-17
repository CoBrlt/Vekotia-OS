//! 16550 UART, used as the early debug console.

use core::fmt;

use super::port::{inb, outb};
use crate::sync::SpinLock;

/// First serial port.
pub static COM1: SpinLock<SerialPort> = SpinLock::new(SerialPort::new(0x3f8));

/// A 16550-compatible UART.
#[derive(Debug)]
pub struct SerialPort {
    base: u16,
    ready: bool,
}

const DATA: u16 = 0;
const INTERRUPT_ENABLE: u16 = 1;
const FIFO_CONTROL: u16 = 2;
const LINE_CONTROL: u16 = 3;
const MODEM_CONTROL: u16 = 4;
const LINE_STATUS: u16 = 5;
const SCRATCH: u16 = 7;

const LINE_STATUS_TX_EMPTY: u8 = 1 << 5;

impl SerialPort {
    /// Describes the UART at I/O base `base`. Call [`init`](Self::init)
    /// before use.
    pub const fn new(base: u16) -> Self {
        Self { base, ready: false }
    }

    /// Configures the UART for 115200 baud, 8N1, FIFOs enabled, no
    /// interrupts. Does nothing if no UART answers at this address.
    pub fn init(&mut self) {
        // SAFETY: these are the standard 16550 registers.
        unsafe {
            // Probe through the scratch register.
            outb(self.base + SCRATCH, 0x5a);
            if inb(self.base + SCRATCH) != 0x5a {
                return;
            }
            outb(self.base + INTERRUPT_ENABLE, 0x00);
            outb(self.base + LINE_CONTROL, 0x80); // DLAB on
            outb(self.base + DATA, 0x01); // divisor low: 115200 baud
            outb(self.base + INTERRUPT_ENABLE, 0x00); // divisor high
            outb(self.base + LINE_CONTROL, 0x03); // 8N1, DLAB off
            outb(self.base + FIFO_CONTROL, 0xc7); // enable + clear, 14-byte threshold
            outb(self.base + MODEM_CONTROL, 0x03); // DTR + RTS
        }
        self.ready = true;
    }

    /// Sends one byte, waiting for the transmitter to be ready.
    pub fn write_byte(&mut self, byte: u8) {
        if !self.ready {
            return;
        }
        // SAFETY: the UART was probed and initialised.
        unsafe {
            while inb(self.base + LINE_STATUS) & LINE_STATUS_TX_EMPTY == 0 {
                core::hint::spin_loop();
            }
            outb(self.base + DATA, byte);
        }
    }

    /// Sends a string, translating `\n` into `\r\n`.
    pub fn write_str(&mut self, s: &str) {
        for byte in s.bytes() {
            if byte == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(byte);
        }
    }
}

impl fmt::Write for SerialPort {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        SerialPort::write_str(self, s);
        Ok(())
    }
}
