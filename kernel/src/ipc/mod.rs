//! Inter-process communication.
//!
//! The primitive is the bounded [`channel`] of fixed-size [`Message`]s.
//! Kernel threads use it directly; processes reach it through handles and
//! system calls. See ADR 0005 for the rationale.

mod channel;

pub use channel::{Receiver, RecvError, SendError, Sender, channel};
pub use vekotia_abi::Message;
