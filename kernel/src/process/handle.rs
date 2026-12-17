//! Handle tables: the capabilities of a process.
//!
//! A process can only act on kernel objects it holds a handle to. Handles
//! are obtained when the process is created (passed by its parent), by
//! creating objects, or by duplicating existing handles, possibly with
//! reduced rights: a badge on a sender, a sub-range of I/O ports.

use alloc::sync::Arc;
use alloc::vec::Vec;

use vekotia_abi::{Error, Handle};

use super::Process;
use crate::ipc::{Receiver, Sender};

/// Maximum number of handles a process can hold.
pub const MAX_HANDLES: usize = 256;

/// A kernel object designated by a handle.
#[derive(Debug, Clone)]
pub enum Object {
    /// Sending end of a channel. Every message sent through it carries
    /// `badge`.
    Sender {
        /// The channel end.
        sender: Sender,
        /// Badge stamped on messages; 0 for an unbadged sender.
        badge: u64,
    },
    /// Receiving end of a channel. Several handles, possibly in several
    /// processes, can share it.
    Receiver(Arc<Receiver>),
    /// A process, which can be killed.
    Process(Arc<Process>),
    /// Access to the I/O ports `first..first + count`.
    IoPorts {
        /// First port.
        first: u16,
        /// Number of ports.
        count: u32,
    },
}

impl Object {
    /// Grants access to every I/O port.
    pub const ALL_IO_PORTS: Self = Self::IoPorts {
        first: 0,
        count: 1 << 16,
    };

    /// Returns `true` if this object grants access to the `width` ports
    /// starting at `port`.
    pub fn allows_ports(&self, port: u64, width: u64) -> Result<(), Error> {
        let Self::IoPorts { first, count } = self else {
            return Err(Error::WrongHandleType);
        };
        let first = u64::from(*first);
        let end = first + u64::from(*count);
        if port >= first && port + width <= end {
            Ok(())
        } else {
            Err(Error::AccessDenied)
        }
    }
}

/// The handles of a process.
#[derive(Debug, Default)]
pub struct HandleTable {
    slots: Vec<Option<Object>>,
}

impl HandleTable {
    /// Creates a table holding `objects` as handles 0, 1...
    pub fn with(objects: Vec<Object>) -> Self {
        Self {
            slots: objects.into_iter().map(Some).collect(),
        }
    }

    /// Adds `object` in the lowest free slot.
    pub fn insert(&mut self, object: Object) -> Result<Handle, Error> {
        let index = match self.slots.iter().position(Option::is_none) {
            Some(index) => index,
            None if self.slots.len() < MAX_HANDLES => {
                self.slots.push(None);
                self.slots.len() - 1
            }
            None => return Err(Error::LimitReached),
        };
        self.slots[index] = Some(object);
        Ok(index as Handle)
    }

    /// Returns the object designated by `handle`.
    pub fn get(&self, handle: u64) -> Result<&Object, Error> {
        usize::try_from(handle)
            .ok()
            .and_then(|index| self.slots.get(index))
            .and_then(Option::as_ref)
            .ok_or(Error::BadHandle)
    }

    /// Removes `handle` and returns its object.
    pub fn remove(&mut self, handle: u64) -> Result<Object, Error> {
        usize::try_from(handle)
            .ok()
            .and_then(|index| self.slots.get_mut(index))
            .and_then(Option::take)
            .ok_or(Error::BadHandle)
    }

    /// Number of handles held.
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }
}
