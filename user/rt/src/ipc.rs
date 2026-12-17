//! Channels.
//!
//! [`Sender`] and [`Receiver`] own a handle and close it when dropped.

use vekotia_abi::{FOREVER, Handle, Message, Syscall};

use crate::{Result, syscall};

/// Closes `handle`.
fn close(handle: Handle) {
    let _ = syscall::call(Syscall::HandleClose, [u64::from(handle), 0, 0, 0, 0]);
}

/// Duplicates `handle`, badging the copy if `badge` is not 0.
fn dup(handle: Handle, badge: u64) -> Result<Handle> {
    syscall::call(Syscall::HandleDup, [u64::from(handle), badge, 0, 0, 0]).map(|h| h as Handle)
}

/// Creates a channel holding up to `capacity` pending messages (1 to 256).
pub fn channel(capacity: usize) -> Result<(Sender, Receiver)> {
    let pair = syscall::call(Syscall::ChannelCreate, [capacity as u64, 0, 0, 0, 0])?;
    Ok((Sender(pair as Handle), Receiver((pair >> 32) as Handle)))
}

/// Sending end of a channel.
#[derive(Debug)]
pub struct Sender(Handle);

impl Sender {
    /// Takes ownership of `handle`, which must designate a sender.
    pub const fn from_handle(handle: Handle) -> Self {
        Self(handle)
    }

    /// The handle.
    pub const fn handle(&self) -> Handle {
        self.0
    }

    /// Sends `message`, blocking while the channel is full. Its badge is
    /// set by the kernel.
    pub fn send(&self, message: &Message) -> Result<()> {
        // SAFETY: the kernel reads the message only.
        unsafe {
            syscall::syscall(
                Syscall::Send,
                [u64::from(self.0), message as *const _ as u64, 0, 0, 0],
            )
        }
        .map(drop)
    }

    /// Returns another handle to the same channel. Messages sent through
    /// it carry `badge`, which must not be 0, and this handle must be
    /// unbadged.
    pub fn badged(&self, badge: u64) -> Result<Self> {
        dup(self.0, badge).map(Self)
    }

    /// Returns another handle to the same channel, with the same badge.
    pub fn try_clone(&self) -> Result<Self> {
        dup(self.0, 0).map(Self)
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        close(self.0);
    }
}

/// Receiving end of a channel.
#[derive(Debug)]
pub struct Receiver(Handle);

impl Receiver {
    /// Takes ownership of `handle`, which must designate a receiver.
    pub const fn from_handle(handle: Handle) -> Self {
        Self(handle)
    }

    /// The handle.
    pub const fn handle(&self) -> Handle {
        self.0
    }

    /// Waits for the next message. Fails with
    /// [`Error::Disconnected`](crate::Error::Disconnected) once every
    /// sender is gone.
    pub fn recv(&self) -> Result<Message> {
        self.recv_timeout(FOREVER)
    }

    /// Waits at most `ms` milliseconds for the next message.
    pub fn recv_timeout(&self, ms: u64) -> Result<Message> {
        let mut message = Message::default();
        // SAFETY: the kernel writes a `Message` into `message`.
        unsafe {
            syscall::syscall(
                Syscall::Recv,
                [u64::from(self.0), &raw mut message as u64, ms, 0, 0],
            )
        }?;
        Ok(message)
    }

    /// Returns the next message if one is pending.
    pub fn try_recv(&self) -> Result<Message> {
        self.recv_timeout(0)
    }

    /// Returns another handle to the same channel end.
    pub fn try_clone(&self) -> Result<Self> {
        dup(self.0, 0).map(Self)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        close(self.0);
    }
}
