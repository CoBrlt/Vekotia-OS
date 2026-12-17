//! Kernel logging to the early debug console.

use core::fmt;

/// Log severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Detailed diagnostics.
    Debug,
    /// Normal progress.
    Info,
    /// Something unexpected that the kernel can recover from.
    Warn,
    /// A failure.
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO ",
            Self::Warn => "WARN ",
            Self::Error => "ERROR",
        }
    }
}

/// Least severe level that is printed: everything in debug builds, but
/// not in release builds or under the test harness, whose output must stay
/// readable.
const MIN_LEVEL: Level = if cfg!(debug_assertions) && !cfg!(feature = "ktest") {
    Level::Debug
} else {
    Level::Info
};

/// Writes formatted text as is. Used by [`kprint!`](crate::kprint).
pub fn print(args: fmt::Arguments<'_>) {
    crate::arch::with_debug_console(|console| {
        let _ = console.write_fmt(args);
    });
}

/// Writes one log record. Used by the level macros.
pub fn log(level: Level, module: &str, args: fmt::Arguments<'_>) {
    let source = module.strip_prefix("vekotia_kernel::").unwrap_or("kernel");
    log_as(level, source, args);
}

/// Writes one log record on behalf of `source`, such as a process.
pub fn log_as(level: Level, source: &str, args: fmt::Arguments<'_>) {
    if level < MIN_LEVEL {
        return;
    }
    crate::arch::with_debug_console(|console| {
        let ms = crate::time::uptime_ms();
        let _ = writeln!(
            console,
            "[{:4}.{:03}] {} {}: {}",
            ms / 1000,
            ms % 1000,
            level.tag(),
            source,
            args
        );
    });
}

/// Prints to the debug console.
#[macro_export]
macro_rules! kprint {
    ($($arg:tt)*) => { $crate::log::print(format_args!($($arg)*)) };
}

/// Prints a line to the debug console.
#[macro_export]
macro_rules! kprintln {
    () => { $crate::kprint!("\n") };
    ($($arg:tt)*) => { $crate::kprint!("{}\n", format_args!($($arg)*)) };
}

/// Logs at [`Level::Debug`].
#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        $crate::log::log($crate::log::Level::Debug, module_path!(), format_args!($($arg)*))
    };
}

/// Logs at [`Level::Info`].
#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        $crate::log::log($crate::log::Level::Info, module_path!(), format_args!($($arg)*))
    };
}

/// Logs at [`Level::Warn`].
#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => {
        $crate::log::log($crate::log::Level::Warn, module_path!(), format_args!($($arg)*))
    };
}

/// Logs at [`Level::Error`].
#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        $crate::log::log($crate::log::Level::Error, module_path!(), format_args!($($arg)*))
    };
}
