//! Client of the console service.
//!
//! The console prints text sent by its clients, one line at a time,
//! prefixed with the name each client registered.

use core::fmt;

use vekotia_abi::Message;

use crate::Result;
use crate::ipc::Sender;

/// Message labels of the console protocol. The low 32 bits of a label
/// select the operation; for [`WRITE`](label::WRITE) and
/// [`NAME`](label::NAME), the high 32 bits give the number of payload
/// bytes.
pub mod label {
    /// Appends text to the client's current line; a `\n` prints it.
    pub const WRITE: u64 = 1;
    /// Sets the name printed in front of the client's lines.
    pub const NAME: u64 = 2;
}

/// Splits a console label into operation and payload length.
pub fn decode_label(label: u64) -> (u64, usize) {
    (
        label & 0xffff_ffff,
        ((label >> 32) as usize).min(Message::MAX_BYTES),
    )
}

/// A connection to the console.
#[derive(Debug)]
pub struct Console {
    sender: Sender,
}

impl Console {
    /// Connects through `sender`, a sender to the console's inbox, and
    /// registers `name`.
    pub fn new(sender: Sender, name: &str) -> Self {
        let console = Self { sender };
        let _ = console.send(label::NAME, name.as_bytes());
        console
    }

    fn send(&self, operation: u64, bytes: &[u8]) -> Result<()> {
        for chunk in bytes.chunks(Message::MAX_BYTES) {
            let label = operation | (chunk.len() as u64) << 32;
            self.sender.send(&Message::new(label).with_bytes(chunk))?;
        }
        Ok(())
    }

    /// Writes `text`.
    pub fn write(&self, text: &str) -> Result<()> {
        self.send(label::WRITE, text.as_bytes())
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write(s).map_err(|_| fmt::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_carry_the_payload_length() {
        assert_eq!(decode_label(label::WRITE | 12 << 32), (label::WRITE, 12));
        assert_eq!(decode_label(label::NAME | 99 << 32), (label::NAME, 40));
    }
}
