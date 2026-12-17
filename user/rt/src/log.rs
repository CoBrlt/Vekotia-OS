//! Diagnostic output to the kernel log.
//!
//! Lines are tagged with the process name by the kernel. Regular program
//! output goes through the console service instead.

use core::fmt::{self, Write};

use vekotia_abi::Syscall;

use crate::syscall;

/// Longest line the kernel accepts.
const MAX_LINE: usize = 256;

struct LineBuffer {
    bytes: [u8; MAX_LINE],
    len: usize,
}

impl Write for LineBuffer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        // Truncate on a character boundary when the line is too long.
        let room = MAX_LINE - self.len;
        let mut end = s.len().min(room);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.bytes[self.len..self.len + end].copy_from_slice(&s.as_bytes()[..end]);
        self.len += end;
        Ok(())
    }
}

/// Writes one line to the kernel log. Used by [`log!`](crate::log!).
pub fn write(args: fmt::Arguments<'_>) {
    let mut line = LineBuffer {
        bytes: [0; MAX_LINE],
        len: 0,
    };
    let _ = line.write_fmt(args);
    write_str_raw(&line.bytes[..line.len]);
}

fn write_str_raw(text: &[u8]) {
    // SAFETY: the kernel only reads the buffer.
    let _ = unsafe {
        syscall::syscall(
            Syscall::Log,
            [text.as_ptr() as u64, text.len() as u64, 0, 0, 0],
        )
    };
}

/// Formats a line into the kernel log.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::write(format_args!($($arg)*)) };
}
