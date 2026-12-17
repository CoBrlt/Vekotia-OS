//! UCS-2 helpers.

use core::fmt;

use crate::proto::text::SimpleTextOutput;

/// Encodes an ASCII string literal as a null-terminated UCS-2 array at
/// compile time.
///
/// ```
/// const PATH: [u16; 4] = vekotia_uefi::text::ucs2(b"abc");
/// assert_eq!(PATH, [b'a' as u16, b'b' as u16, b'c' as u16, 0]);
/// ```
pub const fn ucs2<const N: usize>(ascii: &[u8]) -> [u16; N] {
    assert!(
        ascii.len() + 1 == N,
        "output must hold the string and a terminator"
    );
    let mut out = [0u16; N];
    let mut i = 0;
    while i < ascii.len() {
        assert!(ascii[i].is_ascii() && ascii[i] != 0);
        out[i] = ascii[i] as u16;
        i += 1;
    }
    out
}

/// [`fmt::Write`] adapter over a UEFI text output protocol.
///
/// Characters outside the Basic Multilingual Plane are replaced by `?`, and
/// `\n` is expanded to `\r\n`.
#[derive(Debug)]
pub struct ConsoleWriter {
    out: *mut SimpleTextOutput,
}

impl ConsoleWriter {
    /// Creates a writer.
    ///
    /// # Safety
    ///
    /// `out` must be a valid text output protocol and boot services must not
    /// have been exited while the writer is used.
    pub unsafe fn new(out: *mut SimpleTextOutput) -> Self {
        Self { out }
    }

    fn flush(&mut self, buf: &mut [u16], len: &mut usize) {
        buf[*len] = 0;
        // SAFETY: `out` is valid per the constructor contract and `buf` is
        // null-terminated.
        unsafe { ((*self.out).output_string)(self.out, buf.as_ptr()) };
        *len = 0;
    }
}

impl fmt::Write for ConsoleWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        const CAP: usize = 128;
        let mut buf = [0u16; CAP + 1];
        let mut len = 0;
        for c in s.chars() {
            if len + 2 >= CAP {
                self.flush(&mut buf, &mut len);
            }
            if c == '\n' {
                buf[len] = u16::from(b'\r');
                len += 1;
            }
            buf[len] = u16::try_from(u32::from(c)).unwrap_or(u16::from(b'?'));
            len += 1;
        }
        if len > 0 {
            self.flush(&mut buf, &mut len);
        }
        Ok(())
    }
}
