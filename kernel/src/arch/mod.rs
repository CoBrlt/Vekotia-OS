//! Architecture-specific code.
//!
//! The rest of the kernel only uses the items re-exported here, so that a
//! future port only has to provide another implementation of this module.

#[cfg(target_arch = "x86_64")]
mod x86_64;

#[cfg(target_arch = "x86_64")]
pub use self::x86_64::*;
