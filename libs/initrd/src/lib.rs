//! Initial ramdisk archive.
//!
//! The initrd is loaded in memory by the bootloader and holds the first
//! user programs and their configuration, until a file system exists. Its
//! format is deliberately minimal, little-endian throughout:
//!
//! ```text
//! offset  size        content
//! 0       8           magic "VKINITRD"
//! 8       4           format version (1)
//! 12      4           number of entries N
//! 16      8           total archive size in bytes
//! 24      8           reserved, 0
//! 32      64 * N      entries: name (48 bytes, UTF-8, NUL-padded),
//!                     data offset (8), data size (8)
//! ...                 file data, each file aligned on 16 bytes
//! ```
//!
//! Parsing never panics and never reads outside the archive.

#![no_std]

#[cfg(any(test, feature = "alloc"))]
extern crate alloc;

use core::fmt;

/// Magic number at the start of an archive.
pub const MAGIC: [u8; 8] = *b"VKINITRD";
/// Format version described by this crate.
pub const VERSION: u32 = 1;
/// Maximum length of a file name, in bytes.
pub const NAME_LEN: usize = 48;

const HEADER_SIZE: usize = 32;
const ENTRY_SIZE: usize = NAME_LEN + 16;
/// Alignment of every file in the archive.
pub const DATA_ALIGN: usize = 16;

/// Reasons an archive can be rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The archive is smaller than its header or entry table.
    Truncated,
    /// Wrong magic number.
    BadMagic,
    /// Unsupported format version.
    BadVersion,
    /// The size recorded in the header does not match the data.
    BadSize,
    /// An entry name is not valid UTF-8.
    BadName,
    /// An entry's data lies outside the archive.
    EntryOutOfBounds,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Truncated => "archive is truncated",
            Self::BadMagic => "bad initrd magic",
            Self::BadVersion => "unsupported initrd version",
            Self::BadSize => "archive size mismatch",
            Self::BadName => "entry name is not UTF-8",
            Self::EntryOutOfBounds => "entry data lies outside the archive",
        })
    }
}

fn u32_at(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(data[off..off + 4].try_into().unwrap_or_default())
}

fn u64_at(data: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(data[off..off + 8].try_into().unwrap_or_default())
}

/// A validated archive.
#[derive(Clone, Copy)]
pub struct Initrd<'a> {
    data: &'a [u8],
    count: usize,
}

impl fmt::Debug for Initrd<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.files().map(|file| (file.name, file.data.len())))
            .finish()
    }
}

/// A file of the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File<'a> {
    /// File name.
    pub name: &'a str,
    /// File contents.
    pub data: &'a [u8],
}

impl<'a> Initrd<'a> {
    /// Validates an archive and all its entries.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < HEADER_SIZE {
            return Err(Error::Truncated);
        }
        if data[..8] != MAGIC {
            return Err(Error::BadMagic);
        }
        if u32_at(data, 8) != VERSION {
            return Err(Error::BadVersion);
        }
        let count = u32_at(data, 12) as usize;
        if u64_at(data, 16) != data.len() as u64 {
            return Err(Error::BadSize);
        }
        let table_end = count
            .checked_mul(ENTRY_SIZE)
            .and_then(|size| size.checked_add(HEADER_SIZE))
            .ok_or(Error::Truncated)?;
        if table_end > data.len() {
            return Err(Error::Truncated);
        }
        let initrd = Self { data, count };
        for index in 0..count {
            initrd.entry(index)?;
        }
        Ok(initrd)
    }

    fn entry(&self, index: usize) -> Result<File<'a>, Error> {
        let off = HEADER_SIZE + index * ENTRY_SIZE;
        let raw_name = &self.data[off..off + NAME_LEN];
        let name_len = raw_name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        let name = core::str::from_utf8(&raw_name[..name_len]).map_err(|_| Error::BadName)?;
        let start = u64_at(self.data, off + NAME_LEN);
        let size = u64_at(self.data, off + NAME_LEN + 8);
        let end = start.checked_add(size).ok_or(Error::EntryOutOfBounds)?;
        if end > self.data.len() as u64 {
            return Err(Error::EntryOutOfBounds);
        }
        Ok(File {
            name,
            data: &self.data[start as usize..end as usize],
        })
    }

    /// Number of files.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Returns `true` if the archive holds no file.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Iterates over the files, in archive order.
    pub fn files(&self) -> impl Iterator<Item = File<'a>> + '_ {
        // Entries were validated by `parse`.
        (0..self.count).filter_map(|index| self.entry(index).ok())
    }

    /// Finds a file by name.
    pub fn find(&self, name: &str) -> Option<File<'a>> {
        self.files().find(|file| file.name == name)
    }
}

/// Builds an archive holding `files`, in order.
///
/// # Panics
///
/// Panics if a name is empty, longer than [`NAME_LEN`] bytes or contains a
/// NUL byte.
#[cfg(any(test, feature = "alloc"))]
pub fn build(files: &[(&str, &[u8])]) -> alloc::vec::Vec<u8> {
    let mut out = alloc::vec::Vec::new();
    let data_start = (HEADER_SIZE + files.len() * ENTRY_SIZE).next_multiple_of(DATA_ALIGN);

    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(files.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // total size, patched below
    out.extend_from_slice(&0u64.to_le_bytes());

    let mut offset = data_start;
    for (name, data) in files {
        assert!(
            !name.is_empty() && name.len() <= NAME_LEN && !name.contains('\0'),
            "invalid initrd file name {name:?}"
        );
        let mut raw_name = [0u8; NAME_LEN];
        raw_name[..name.len()].copy_from_slice(name.as_bytes());
        out.extend_from_slice(&raw_name);
        out.extend_from_slice(&(offset as u64).to_le_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        offset = (offset + data.len()).next_multiple_of(DATA_ALIGN);
    }
    for (_, data) in files {
        out.resize(out.len().next_multiple_of(DATA_ALIGN), 0);
        out.extend_from_slice(data);
    }
    let total = out.len() as u64;
    out[16..24].copy_from_slice(&total.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let image = build(&[
            ("init", b"\x7fELF..."),
            ("services.conf", b"service a\n"),
            ("empty", b""),
        ]);
        let initrd = Initrd::parse(&image).unwrap();
        assert_eq!(initrd.len(), 3);
        assert_eq!(initrd.find("init").unwrap().data, b"\x7fELF...");
        assert_eq!(initrd.find("services.conf").unwrap().data, b"service a\n");
        assert_eq!(initrd.find("empty").unwrap().data, b"");
        assert!(initrd.find("missing").is_none());
        for file in initrd.files() {
            let offset = file.data.as_ptr() as usize - image.as_ptr() as usize;
            assert_eq!(offset % DATA_ALIGN, 0);
        }
    }

    #[test]
    fn rejects_corruption() {
        let image = build(&[("a", b"hello")]);
        assert_eq!(Initrd::parse(&image[..10]).unwrap_err(), Error::Truncated);
        assert_eq!(
            Initrd::parse(&image[..image.len() - 1]).unwrap_err(),
            Error::BadSize
        );

        let mut bad = image.clone();
        bad[0] = b'X';
        assert_eq!(Initrd::parse(&bad).unwrap_err(), Error::BadMagic);

        let mut bad = image.clone();
        bad[8] = 2;
        assert_eq!(Initrd::parse(&bad).unwrap_err(), Error::BadVersion);

        let mut bad = image.clone();
        bad[12] = 200; // entry count far beyond the table
        assert_eq!(Initrd::parse(&bad).unwrap_err(), Error::Truncated);

        let mut bad = image.clone();
        bad[HEADER_SIZE + NAME_LEN + 8] = 0xff; // data size
        assert_eq!(Initrd::parse(&bad).unwrap_err(), Error::EntryOutOfBounds);

        let mut bad = image;
        bad[HEADER_SIZE] = 0xff; // invalid UTF-8 name
        assert_eq!(Initrd::parse(&bad).unwrap_err(), Error::BadName);
    }

    #[test]
    #[should_panic(expected = "invalid initrd file name")]
    fn rejects_long_names() {
        build(&[(&"x".repeat(NAME_LEN + 1), b"")]);
    }
}
