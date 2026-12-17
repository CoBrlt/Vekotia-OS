//! I/O port access, granted by capability.

use vekotia_abi::{Handle, Syscall};

use crate::{Result, syscall};

/// A handle granting access to a range of I/O ports.
#[derive(Debug)]
pub struct IoPorts(Handle);

impl IoPorts {
    /// Takes ownership of `handle`, which must designate I/O ports.
    pub const fn from_handle(handle: Handle) -> Self {
        Self(handle)
    }

    /// The handle.
    pub const fn handle(&self) -> Handle {
        self.0
    }

    /// Reads a byte from `port`.
    pub fn read8(&self, port: u16) -> Result<u8> {
        syscall::call(
            Syscall::IoPortRead,
            [u64::from(self.0), u64::from(port), 1, 0, 0],
        )
        .map(|value| value as u8)
    }

    /// Writes a byte to `port`.
    pub fn write8(&self, port: u16, value: u8) -> Result<()> {
        syscall::call(
            Syscall::IoPortWrite,
            [u64::from(self.0), u64::from(port), 1, u64::from(value), 0],
        )
        .map(drop)
    }

    /// Returns a handle to the `count` ports starting at `first`, which
    /// must lie within this range.
    pub fn grant(&self, first: u16, count: u32) -> Result<Self> {
        syscall::call(
            Syscall::IoPortGrant,
            [u64::from(self.0), u64::from(first), u64::from(count), 0, 0],
        )
        .map(|handle| Self(handle as Handle))
    }
}

impl Drop for IoPorts {
    fn drop(&mut self) {
        let _ = syscall::call(Syscall::HandleClose, [u64::from(self.0), 0, 0, 0, 0]);
    }
}
