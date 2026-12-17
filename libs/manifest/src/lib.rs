//! Service manifest.
//!
//! The service manager reads the list of services to run from a small
//! INI-like file, `services.conf`:
//!
//! ```text
//! # Comments start with '#'.
//! [console]                  # service name
//! program = console          # program in the initrd (default: the name)
//! grants = ioports 0x3f8 8   # capabilities given to the service
//! restart = always           # never (default), on-failure or always
//!
//! [hello]
//! requires = console         # comma-separated services started first
//! max-restarts = 3           # restarts before giving up (default 3)
//! ```
//!
//! [`Manifest::parse`] validates the whole file: syntax, values, unknown
//! dependencies and dependency cycles are all reported with their line.

#![no_std]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

/// Longest service or program name.
pub const MAX_NAME_LEN: usize = 32;

/// When a service is started again after it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Restart {
    /// Never.
    #[default]
    Never,
    /// When it ends with anything but exit code 0.
    OnFailure,
    /// Whenever it ends, unless the system is stopping.
    Always,
}

/// A capability granted to a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    /// Access to `count` I/O ports starting at `first`.
    IoPorts {
        /// First port.
        first: u16,
        /// Number of ports.
        count: u32,
    },
}

/// A service declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Unique name.
    pub name: String,
    /// Program to run, from the initrd.
    pub program: String,
    /// Services that must be ready before this one starts, by index in
    /// [`Manifest::services`].
    pub requires: Vec<usize>,
    /// Capabilities given to the service.
    pub grants: Vec<Grant>,
    /// Restart policy.
    pub restart: Restart,
    /// Restarts allowed before the service is considered failed.
    pub max_restarts: u32,
    /// Line of the declaration.
    pub line: usize,
}

/// A validated list of services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Services, in declaration order.
    pub services: Vec<Service>,
    /// Indices of the services in an order where every service comes
    /// after those it requires; declaration order is kept otherwise.
    pub start_order: Vec<usize>,
}

/// A manifest error, with the line it was found on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Line number, starting at 1.
    pub line: usize,
    /// What is wrong.
    pub kind: ErrorKind,
}

/// Kinds of manifest errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// A line is neither a section header, a `key = value` pair nor a
    /// comment.
    Syntax,
    /// A `key = value` pair appears before any section.
    OutsideSection,
    /// A name is empty, too long or has characters other than ASCII
    /// letters, digits, `-` and `_`.
    BadName(String),
    /// Two services have the same name.
    DuplicateService(String),
    /// The key is not known.
    UnknownKey(String),
    /// The key appears twice in a section.
    DuplicateKey(String),
    /// The value of a key is invalid.
    BadValue(String),
    /// A service requires an undeclared service.
    UnknownDependency(String),
    /// A service requires itself, directly or not.
    DependencyCycle(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ErrorKind::Syntax => f.write_str("expected `[service]` or `key = value`"),
            ErrorKind::OutsideSection => f.write_str("setting outside a service section"),
            ErrorKind::BadName(name) => write!(f, "invalid name `{name}`"),
            ErrorKind::DuplicateService(name) => write!(f, "service `{name}` declared twice"),
            ErrorKind::UnknownKey(key) => write!(f, "unknown key `{key}`"),
            ErrorKind::DuplicateKey(key) => write!(f, "key `{key}` set twice"),
            ErrorKind::BadValue(value) => write!(f, "invalid value `{value}`"),
            ErrorKind::UnknownDependency(name) => write!(f, "unknown service `{name}`"),
            ErrorKind::DependencyCycle(name) => {
                write!(f, "service `{name}` depends on itself")
            }
        }
    }
}

/// A service as written, before dependencies are resolved.
struct Draft {
    service: Service,
    requires: Vec<(String, usize)>,
    keys: Vec<&'static str>,
}

impl Manifest {
    /// Parses and validates a manifest.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut drafts: Vec<Draft> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let error = |kind| Error { line, kind };
            let content = raw.split('#').next().unwrap_or("").trim();
            if content.is_empty() {
                continue;
            }
            if let Some(header) = content.strip_prefix('[') {
                let name = header
                    .strip_suffix(']')
                    .ok_or(error(ErrorKind::Syntax))?
                    .trim();
                check_name(name).map_err(error)?;
                if drafts.iter().any(|d| d.service.name == name) {
                    return Err(error(ErrorKind::DuplicateService(name.into())));
                }
                drafts.push(Draft {
                    service: Service {
                        name: name.into(),
                        program: name.into(),
                        requires: Vec::new(),
                        grants: Vec::new(),
                        restart: Restart::Never,
                        max_restarts: 3,
                        line,
                    },
                    requires: Vec::new(),
                    keys: Vec::new(),
                });
                continue;
            }
            let (key, value) = content.split_once('=').ok_or(error(ErrorKind::Syntax))?;
            let draft = drafts.last_mut().ok_or(error(ErrorKind::OutsideSection))?;
            set(draft, key.trim(), value.trim(), line).map_err(error)?;
        }
        resolve(drafts)
    }

    /// Returns the index of service `name`.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.services.iter().position(|s| s.name == name)
    }
}

fn check_name(name: &str) -> Result<(), ErrorKind> {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valid {
        Ok(())
    } else {
        Err(ErrorKind::BadName(name.into()))
    }
}

/// Applies `key = value` to the service being declared.
fn set(draft: &mut Draft, key: &str, value: &str, line: usize) -> Result<(), ErrorKind> {
    const KEYS: [&str; 5] = ["program", "requires", "grants", "restart", "max-restarts"];
    let key = *KEYS
        .iter()
        .find(|&&k| k == key)
        .ok_or_else(|| ErrorKind::UnknownKey(key.into()))?;
    if draft.keys.contains(&key) {
        return Err(ErrorKind::DuplicateKey(key.into()));
    }
    draft.keys.push(key);
    let bad_value = || ErrorKind::BadValue(value.into());
    let service = &mut draft.service;
    match key {
        "program" => {
            check_name(value)?;
            service.program = value.into();
        }
        "requires" => {
            for name in value.split(',').map(str::trim) {
                check_name(name)?;
                draft.requires.push((name.into(), line));
            }
        }
        "grants" => {
            for grant in value.split(',') {
                service
                    .grants
                    .push(parse_grant(grant).ok_or_else(bad_value)?);
            }
        }
        "restart" => {
            service.restart = match value {
                "never" => Restart::Never,
                "on-failure" => Restart::OnFailure,
                "always" => Restart::Always,
                _ => return Err(bad_value()),
            };
        }
        "max-restarts" => service.max_restarts = value.parse().map_err(|_| bad_value())?,
        _ => unreachable!("every key of KEYS is handled"),
    }
    Ok(())
}

/// Parses `ioports <first> <count>`.
fn parse_grant(text: &str) -> Option<Grant> {
    let mut words = text.split_whitespace();
    let kind = words.next()?;
    let first = parse_number(words.next()?)?;
    let count = parse_number(words.next()?)?;
    if kind != "ioports" || words.next().is_some() || count == 0 || first + count > 1 << 16 {
        return None;
    }
    Some(Grant::IoPorts {
        first: first as u16,
        count: count as u32,
    })
}

/// Parses a decimal or `0x`-prefixed hexadecimal number.
fn parse_number(text: &str) -> Option<u64> {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// Resolves dependency names and computes the start order.
fn resolve(drafts: Vec<Draft>) -> Result<Manifest, Error> {
    let names: Vec<String> = drafts.iter().map(|d| d.service.name.clone()).collect();
    let mut services = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let mut service = draft.service;
        for (name, line) in draft.requires {
            let index = names.iter().position(|n| *n == name).ok_or(Error {
                line,
                kind: ErrorKind::UnknownDependency(name),
            })?;
            if !service.requires.contains(&index) {
                service.requires.push(index);
            }
        }
        services.push(service);
    }

    // Repeatedly take the first service whose requirements are all placed.
    let mut start_order = Vec::with_capacity(services.len());
    let mut placed = alloc::vec![false; services.len()];
    while start_order.len() < services.len() {
        let next = (0..services.len())
            .find(|&i| !placed[i] && services[i].requires.iter().all(|&r| placed[r]));
        match next {
            Some(index) => {
                placed[index] = true;
                start_order.push(index);
            }
            None => {
                let stuck = (0..services.len())
                    .find(|&i| !placed[i])
                    .unwrap_or_default();
                return Err(Error {
                    line: services[stuck].line,
                    kind: ErrorKind::DependencyCycle(services[stuck].name.to_string()),
                });
            }
        }
    }
    Ok(Manifest {
        services,
        start_order,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "
        # Example
        [hello]
        requires = console, log   # comment
        restart = on-failure
        max-restarts = 5

        [log]
        requires = console

        [console]
        program = uart
        grants = ioports 0x3f8 8, ioports 96 1
        restart = always
    ";

    #[test]
    fn parses_services_and_dependencies() {
        let manifest = Manifest::parse(EXAMPLE).unwrap();
        let [hello, log, console] = &manifest.services[..] else {
            panic!("three services expected");
        };
        assert_eq!(hello.name, "hello");
        assert_eq!(hello.program, "hello");
        assert_eq!(hello.requires, [2, 1]);
        assert_eq!(hello.restart, Restart::OnFailure);
        assert_eq!(hello.max_restarts, 5);
        assert_eq!(hello.line, 3);
        assert_eq!(log.restart, Restart::Never);
        assert_eq!(log.max_restarts, 3);
        assert_eq!(console.program, "uart");
        assert_eq!(
            console.grants,
            [
                Grant::IoPorts {
                    first: 0x3f8,
                    count: 8
                },
                Grant::IoPorts {
                    first: 96,
                    count: 1
                }
            ]
        );
        assert_eq!(manifest.start_order, [2, 1, 0]);
        assert_eq!(manifest.find("log"), Some(1));
    }

    #[test]
    fn start_order_keeps_declaration_order_when_free() {
        let manifest = Manifest::parse("[a]\n[b]\nrequires = c\n[c]\n[d]").unwrap();
        assert_eq!(manifest.start_order, [0, 2, 1, 3]);
    }

    fn error(text: &str) -> Error {
        Manifest::parse(text).unwrap_err()
    }

    #[test]
    fn reports_errors_with_their_line() {
        let cases = [
            ("[a]\nnonsense", 2, ErrorKind::Syntax),
            ("[a\n", 1, ErrorKind::Syntax),
            ("restart = never", 1, ErrorKind::OutsideSection),
            ("[a b]", 1, ErrorKind::BadName("a b".into())),
            ("[]", 1, ErrorKind::BadName("".into())),
            ("[a]\n[a]", 2, ErrorKind::DuplicateService("a".into())),
            (
                "[a]\ncolour = red",
                2,
                ErrorKind::UnknownKey("colour".into()),
            ),
            (
                "[a]\nrestart = never\nrestart = always",
                3,
                ErrorKind::DuplicateKey("restart".into()),
            ),
            (
                "[a]\nrestart = sometimes",
                2,
                ErrorKind::BadValue("sometimes".into()),
            ),
            (
                "[a]\nmax-restarts = -1",
                2,
                ErrorKind::BadValue("-1".into()),
            ),
            (
                "[a]\ngrants = ioports 0xffff 2",
                2,
                ErrorKind::BadValue("ioports 0xffff 2".into()),
            ),
            (
                "[a]\ngrants = memory 0 1",
                2,
                ErrorKind::BadValue("memory 0 1".into()),
            ),
            (
                "[a]\nrequires = b",
                2,
                ErrorKind::UnknownDependency("b".into()),
            ),
            (
                "[a]\nrequires = a",
                1,
                ErrorKind::DependencyCycle("a".into()),
            ),
            (
                "[a]\nrequires = b\n[b]\nrequires = c\n[c]\nrequires = a",
                1,
                ErrorKind::DependencyCycle("a".into()),
            ),
        ];
        for (text, line, kind) in cases {
            assert_eq!(error(text), Error { line, kind }, "for {text:?}");
        }
    }

    #[test]
    fn errors_are_readable() {
        let message = error("[a]\nrequires = b").to_string();
        assert_eq!(message, "line 2: unknown service `b`");
    }
}
