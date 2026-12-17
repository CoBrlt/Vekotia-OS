//! Synchronisation primitives.

mod spin;

pub use spin::{SpinLock, SpinLockGuard};
