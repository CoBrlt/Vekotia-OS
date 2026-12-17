//! IPC messages.

/// Number of payload words in a [`Message`].
pub const MESSAGE_WORDS: usize = 5;

/// A fixed-size IPC message.
///
/// The `badge` is not chosen by the sender: the kernel copies it from the
/// sender handle used to send the message. A server hands out differently
/// badged handles to its clients and uses the badge to tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[repr(C)]
pub struct Message {
    /// Operation or reply code, defined by the protocol between the peers.
    pub label: u64,
    /// Identifies the sender handle; set by the kernel.
    pub badge: u64,
    /// Payload.
    pub words: [u64; MESSAGE_WORDS],
}

impl Message {
    /// Maximum number of bytes [`Message::with_bytes`] can carry.
    pub const MAX_BYTES: usize = MESSAGE_WORDS * 8;

    /// Creates a message with the given label and an empty payload.
    pub const fn new(label: u64) -> Self {
        Self {
            label,
            badge: 0,
            words: [0; MESSAGE_WORDS],
        }
    }

    /// Returns the message with `word` stored at `index`.
    pub const fn with(mut self, index: usize, word: u64) -> Self {
        self.words[index] = word;
        self
    }

    /// Returns the message carrying `bytes` (at most
    /// [`MAX_BYTES`](Self::MAX_BYTES), the rest is dropped) in its payload.
    /// The length is not stored: protocols carry it in the label or a
    /// convention such as NUL padding.
    pub fn with_bytes(mut self, bytes: &[u8]) -> Self {
        let mut raw = [0u8; Self::MAX_BYTES];
        let len = bytes.len().min(Self::MAX_BYTES);
        raw[..len].copy_from_slice(&bytes[..len]);
        for (word, chunk) in self.words.iter_mut().zip(raw.as_chunks::<8>().0) {
            *word = u64::from_le_bytes(*chunk);
        }
        self
    }

    /// Returns the payload as bytes.
    pub fn bytes(&self) -> [u8; Self::MAX_BYTES] {
        let mut raw = [0u8; Self::MAX_BYTES];
        for (chunk, word) in raw.as_chunks_mut::<8>().0.iter_mut().zip(self.words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        raw
    }
}

/// Labels of the messages sent by the kernel itself. They live at the top
/// of the label space; protocols between programs use lower values.
pub mod label {
    /// A process has terminated. Sent to the exit notification channel
    /// given to `process_spawn`. `words[0]` is the process identifier,
    /// `words[1]` and `words[2]` the encoded
    /// [`ExitStatus`](crate::ExitStatus).
    pub const PROCESS_EXITED: u64 = 0xffff_ffff_0000_0001;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_seven_words() {
        assert_eq!(core::mem::size_of::<Message>(), 56);
    }

    #[test]
    fn bytes_round_trip() {
        let message = Message::new(1).with_bytes(b"hello, world");
        assert_eq!(&message.bytes()[..12], b"hello, world");
        assert!(message.bytes()[12..].iter().all(|&b| b == 0));

        let long = [b'x'; 64];
        let message = Message::new(1).with_bytes(&long);
        assert_eq!(message.bytes(), [b'x'; Message::MAX_BYTES]);
    }
}
