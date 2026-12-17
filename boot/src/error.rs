//! Bootloader errors.

use core::fmt;

use vekotia_uefi::Status;

/// Reasons the bootloader can fail.
#[derive(Debug)]
pub enum BootError {
    /// A UEFI call failed.
    Uefi(&'static str, Status),
    /// The kernel image is not a valid ELF executable.
    Elf(vekotia_elf::Error),
    /// The kernel image violates the boot protocol.
    InvalidKernel(&'static str),
    /// A virtual page was mapped twice.
    AlreadyMapped(u64),
    /// A required file is missing from the boot volume.
    MissingFile(&'static str),
    /// A file was not read completely.
    ShortRead,
}

impl BootError {
    /// UEFI status to return to the firmware.
    pub fn status(&self) -> Status {
        match self {
            Self::Uefi(_, status) => *status,
            Self::Elf(_) | Self::InvalidKernel(_) | Self::ShortRead => Status::LOAD_ERROR,
            Self::MissingFile(_) => Status::NOT_FOUND,
            Self::AlreadyMapped(_) => Status::ABORTED,
        }
    }
}

impl From<vekotia_elf::Error> for BootError {
    fn from(err: vekotia_elf::Error) -> Self {
        Self::Elf(err)
    }
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uefi(call, status) => write!(f, "{call} failed: {status}"),
            Self::Elf(err) => write!(f, "invalid kernel image: {err}"),
            Self::InvalidKernel(why) => write!(f, "invalid kernel image: {why}"),
            Self::AlreadyMapped(addr) => write!(f, "virtual page {addr:#x} mapped twice"),
            Self::MissingFile(path) => write!(f, "{path} not found on the boot volume"),
            Self::ShortRead => f.write_str("file read was incomplete"),
        }
    }
}
