//! `EFI_STATUS` codes (Appendix D).

use core::fmt;

const ERROR_BIT: usize = 1 << (usize::BITS - 1);

/// A UEFI status code.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct Status(pub usize);

impl Status {
    /// The operation completed successfully.
    pub const SUCCESS: Self = Self(0);
    /// The image failed to load.
    pub const LOAD_ERROR: Self = Self(ERROR_BIT | 1);
    /// A parameter was incorrect.
    pub const INVALID_PARAMETER: Self = Self(ERROR_BIT | 2);
    /// The operation is not supported.
    pub const UNSUPPORTED: Self = Self(ERROR_BIT | 3);
    /// The buffer was not large enough to hold the requested data.
    pub const BUFFER_TOO_SMALL: Self = Self(ERROR_BIT | 5);
    /// A resource could not be allocated.
    pub const OUT_OF_RESOURCES: Self = Self(ERROR_BIT | 9);
    /// The item was not found.
    pub const NOT_FOUND: Self = Self(ERROR_BIT | 14);
    /// The operation was aborted.
    pub const ABORTED: Self = Self(ERROR_BIT | 21);

    /// Returns `true` if the status denotes an error.
    pub const fn is_error(self) -> bool {
        self.0 & ERROR_BIT != 0
    }

    /// Converts the status into a `Result`, treating warnings as success.
    pub fn to_result(self) -> Result<(), Status> {
        if self.is_error() { Err(self) } else { Ok(()) }
    }
}

impl fmt::Debug for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match *self {
            Self::SUCCESS => "SUCCESS",
            Self::LOAD_ERROR => "LOAD_ERROR",
            Self::INVALID_PARAMETER => "INVALID_PARAMETER",
            Self::UNSUPPORTED => "UNSUPPORTED",
            Self::BUFFER_TOO_SMALL => "BUFFER_TOO_SMALL",
            Self::OUT_OF_RESOURCES => "OUT_OF_RESOURCES",
            Self::NOT_FOUND => "NOT_FOUND",
            Self::ABORTED => "ABORTED",
            _ if self.is_error() => return write!(f, "ERROR({})", self.0 & !ERROR_BIT),
            _ => return write!(f, "WARNING({})", self.0),
        };
        f.write_str(name)
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_bit() {
        assert!(!Status::SUCCESS.is_error());
        assert!(Status::NOT_FOUND.is_error());
        assert!(Status(1).to_result().is_ok(), "warnings are not errors");
        assert_eq!(
            Status::BUFFER_TOO_SMALL.to_result(),
            Err(Status::BUFFER_TOO_SMALL)
        );
    }
}
