//! Inter-process communication.
//!
//! The first primitive is the bounded [`channel`] of fixed-size
//! [`Message`]s between kernel threads. See ADR 0005 for the rationale and
//! the planned evolution towards user-space endpoints.

mod channel;

pub use channel::{Receiver, RecvError, SendError, Sender, channel};

/// Number of payload words in a [`Message`].
pub const MESSAGE_WORDS: usize = 6;

/// A fixed-size IPC message: a label identifying the request or reply,
/// and a small payload. Its seven words fit in registers, which will let
/// system calls transfer it without touching memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(C)]
pub struct Message {
    /// Operation or reply code, defined by the protocol between the peers.
    pub label: u64,
    /// Payload.
    pub words: [u64; MESSAGE_WORDS],
}

impl Message {
    /// Creates a message with the given label and an empty payload.
    pub const fn new(label: u64) -> Self {
        Self {
            label,
            words: [0; MESSAGE_WORDS],
        }
    }

    /// Returns the message with `word` stored at `index`.
    pub const fn with(mut self, index: usize, word: u64) -> Self {
        self.words[index] = word;
        self
    }
}
