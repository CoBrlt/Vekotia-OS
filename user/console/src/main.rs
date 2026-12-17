//! Console service.
//!
//! Prints what its clients send, one line at a time and prefixed with the
//! client's name, on the first serial port. It drives the UART through an
//! I/O port capability granted by the service manager (its first extra
//! handle), and relies on the kernel having initialised the device.
//!
//! The protocol is described in the `console` module of `vekotia-rt`.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use vekotia_rt::console::{decode_label, label};
use vekotia_rt::io::IoPorts;
use vekotia_rt::service::{self, Service};
use vekotia_rt::{Message, Result, log};

/// Base port of COM1.
const COM1: u16 = 0x3f8;
/// Line status register offset.
const LINE_STATUS: u16 = 5;
/// Line status bit: the transmit holding register is empty.
const TRANSMIT_EMPTY: u8 = 1 << 5;
/// Longest line kept; longer lines are printed in pieces.
const MAX_LINE: usize = 512;

vekotia_rt::entry!(main);

/// The serial port.
struct Uart {
    ports: IoPorts,
}

impl Uart {
    fn write_byte(&self, byte: u8) -> Result<()> {
        while self.ports.read8(COM1 + LINE_STATUS)? & TRANSMIT_EMPTY == 0 {}
        self.ports.write8(COM1, byte)
    }

    fn write(&self, bytes: &[u8]) -> Result<()> {
        bytes.iter().try_for_each(|&byte| self.write_byte(byte))
    }
}

/// What the console knows about a client, by badge.
#[derive(Default)]
struct Client {
    name: String,
    line: Vec<u8>,
}

impl Client {
    fn print_line(&mut self, uart: &Uart) -> Result<()> {
        let name = if self.name.is_empty() {
            "?"
        } else {
            &self.name
        };
        uart.write(b"[")?;
        uart.write(name.as_bytes())?;
        uart.write(b"] ")?;
        uart.write(&self.line)?;
        uart.write(b"\r\n")?;
        self.line.clear();
        Ok(())
    }
}

fn main() {
    let service = Service::connect();
    let uart = Uart {
        ports: IoPorts::from_handle(service::extra_handle(0)),
    };
    if let Err(error) = uart.write(b"") {
        log!("no access to the serial port: {error}");
        return;
    }
    let mut clients: BTreeMap<u64, Client> = BTreeMap::new();
    let _ = service.ready();

    while let Ok(message) = service.inbox().recv() {
        if Service::is_stop(&message) {
            break;
        }
        if let Err(error) = handle(&uart, &mut clients, &message) {
            log!("cannot write to the serial port: {error}");
        }
    }
    for client in clients.values_mut().filter(|c| !c.line.is_empty()) {
        let _ = client.print_line(&uart);
    }
}

fn handle(uart: &Uart, clients: &mut BTreeMap<u64, Client>, message: &Message) -> Result<()> {
    let (operation, len) = decode_label(message.label);
    let bytes = message.bytes();
    let payload = &bytes[..len];
    let client = clients.entry(message.badge).or_default();
    match operation {
        label::NAME => client.name = String::from_utf8_lossy(payload).into(),
        label::WRITE => {
            for &byte in payload {
                match byte {
                    b'\n' => client.print_line(uart)?,
                    b'\r' => {}
                    byte => {
                        client.line.push(byte);
                        if client.line.len() >= MAX_LINE {
                            client.print_line(uart)?;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}
