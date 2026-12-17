//! Minimal, allocation-free ELF64 parser.
//!
//! Only what is needed to load a statically linked x86_64 executable is
//! supported: header validation and iteration over program headers. All
//! reads are bounds-checked, so a malformed image yields an [`Error`] and
//! never undefined behaviour.

#![no_std]

use core::fmt;

/// Program header type of a loadable segment.
pub const PT_LOAD: u32 = 1;
/// Segment flag: executable.
pub const PF_X: u32 = 1;
/// Segment flag: writable.
pub const PF_W: u32 = 2;
/// Segment flag: readable.
pub const PF_R: u32 = 4;

const ELF_MAGIC: [u8; 4] = [0x7f, b'E', b'L', b'F'];
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const EV_CURRENT: u8 = 1;
const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const EHDR_SIZE: usize = 64;
const PHDR_SIZE: usize = 56;

/// Reasons an image can be rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The image is smaller than a structure it should contain.
    Truncated,
    /// The magic number is not `\x7fELF`.
    BadMagic,
    /// Not a 64-bit image.
    NotElf64,
    /// Not little-endian.
    NotLittleEndian,
    /// Unknown ELF version.
    BadVersion,
    /// Not an executable (`ET_EXEC`).
    NotExecutable,
    /// Not built for x86_64.
    WrongMachine,
    /// `e_phentsize` does not match the ELF64 program header size.
    BadProgramHeaderSize,
    /// A segment's file range lies outside the image.
    SegmentOutOfBounds,
    /// A segment has `p_filesz > p_memsz` or an overflowing address range.
    BadSegmentSize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::Truncated => "image is truncated",
            Self::BadMagic => "bad ELF magic",
            Self::NotElf64 => "not a 64-bit ELF image",
            Self::NotLittleEndian => "not a little-endian ELF image",
            Self::BadVersion => "unsupported ELF version",
            Self::NotExecutable => "not an executable (ET_EXEC) image",
            Self::WrongMachine => "not an x86_64 image",
            Self::BadProgramHeaderSize => "unexpected program header size",
            Self::SegmentOutOfBounds => "segment data lies outside the image",
            Self::BadSegmentSize => "invalid segment size",
        };
        f.write_str(msg)
    }
}

fn read_u16(data: &[u8], off: usize) -> Result<u16, Error> {
    let bytes = data.get(off..off + 2).ok_or(Error::Truncated)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], off: usize) -> Result<u32, Error> {
    let bytes = data.get(off..off + 4).ok_or(Error::Truncated)?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap_or_default()))
}

fn read_u64(data: &[u8], off: usize) -> Result<u64, Error> {
    let bytes = data.get(off..off + 8).ok_or(Error::Truncated)?;
    Ok(u64::from_le_bytes(bytes.try_into().unwrap_or_default()))
}

/// A validated ELF64 x86_64 executable.
#[derive(Clone, Copy)]
pub struct ElfFile<'a> {
    data: &'a [u8],
    entry: u64,
    phoff: usize,
    phnum: usize,
}

impl fmt::Debug for ElfFile<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ElfFile")
            .field("len", &self.data.len())
            .field("entry", &format_args!("{:#x}", self.entry))
            .field("phnum", &self.phnum)
            .finish()
    }
}

impl<'a> ElfFile<'a> {
    /// Validates `data` as an ELF64 little-endian x86_64 executable and
    /// checks that every program header and segment lies within it.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < EHDR_SIZE {
            return Err(Error::Truncated);
        }
        if data[0..4] != ELF_MAGIC {
            return Err(Error::BadMagic);
        }
        if data[4] != ELFCLASS64 {
            return Err(Error::NotElf64);
        }
        if data[5] != ELFDATA2LSB {
            return Err(Error::NotLittleEndian);
        }
        if data[6] != EV_CURRENT {
            return Err(Error::BadVersion);
        }
        if read_u16(data, 16)? != ET_EXEC {
            return Err(Error::NotExecutable);
        }
        if read_u16(data, 18)? != EM_X86_64 {
            return Err(Error::WrongMachine);
        }

        let entry = read_u64(data, 24)?;
        let phoff = usize::try_from(read_u64(data, 32)?).map_err(|_| Error::Truncated)?;
        let phentsize = usize::from(read_u16(data, 54)?);
        let phnum = usize::from(read_u16(data, 56)?);

        if phnum != 0 && phentsize != PHDR_SIZE {
            return Err(Error::BadProgramHeaderSize);
        }
        let table_end = phnum
            .checked_mul(PHDR_SIZE)
            .and_then(|size| size.checked_add(phoff))
            .ok_or(Error::Truncated)?;
        if table_end > data.len() {
            return Err(Error::Truncated);
        }

        let file = Self {
            data,
            entry,
            phoff,
            phnum,
        };
        for ph in file.program_headers() {
            let ph = ph?;
            ph.validate(data.len())?;
        }
        Ok(file)
    }

    /// Virtual address of the entry point.
    pub fn entry(&self) -> u64 {
        self.entry
    }

    /// Iterates over all program headers.
    pub fn program_headers(&self) -> ProgramHeaders<'a> {
        ProgramHeaders {
            data: self.data,
            phoff: self.phoff,
            index: 0,
            count: self.phnum,
        }
    }

    /// Iterates over `PT_LOAD` segments only.
    ///
    /// Headers were validated by [`ElfFile::parse`], so this never fails.
    pub fn load_segments(&self) -> impl Iterator<Item = ProgramHeader> + 'a {
        self.program_headers()
            .filter_map(Result::ok)
            .filter(|ph| ph.p_type == PT_LOAD)
    }

    /// Returns the file bytes of a segment (`p_filesz` bytes at `p_offset`).
    pub fn segment_data(&self, ph: &ProgramHeader) -> &'a [u8] {
        // Bounds were checked in `parse`.
        &self.data[ph.offset as usize..(ph.offset + ph.file_size) as usize]
    }
}

/// An ELF64 program header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramHeader {
    /// Segment type (`PT_*`).
    pub p_type: u32,
    /// Segment flags (`PF_*`).
    pub flags: u32,
    /// Offset of the segment data in the file.
    pub offset: u64,
    /// Virtual address of the segment in memory.
    pub vaddr: u64,
    /// Physical address (unused by Vekotia).
    pub paddr: u64,
    /// Number of bytes in the file.
    pub file_size: u64,
    /// Number of bytes in memory (≥ `file_size`, the rest is zeroed).
    pub mem_size: u64,
    /// Required alignment.
    pub align: u64,
}

impl ProgramHeader {
    fn read(data: &[u8], off: usize) -> Result<Self, Error> {
        Ok(Self {
            p_type: read_u32(data, off)?,
            flags: read_u32(data, off + 4)?,
            offset: read_u64(data, off + 8)?,
            vaddr: read_u64(data, off + 16)?,
            paddr: read_u64(data, off + 24)?,
            file_size: read_u64(data, off + 32)?,
            mem_size: read_u64(data, off + 40)?,
            align: read_u64(data, off + 48)?,
        })
    }

    fn validate(&self, image_len: usize) -> Result<(), Error> {
        if self.p_type != PT_LOAD {
            return Ok(());
        }
        if self.file_size > self.mem_size || self.vaddr.checked_add(self.mem_size).is_none() {
            return Err(Error::BadSegmentSize);
        }
        let end = self
            .offset
            .checked_add(self.file_size)
            .ok_or(Error::SegmentOutOfBounds)?;
        if end > image_len as u64 {
            return Err(Error::SegmentOutOfBounds);
        }
        Ok(())
    }

    /// Returns `true` if the segment is writable.
    pub fn is_writable(&self) -> bool {
        self.flags & PF_W != 0
    }

    /// Returns `true` if the segment is executable.
    pub fn is_executable(&self) -> bool {
        self.flags & PF_X != 0
    }
}

/// Iterator returned by [`ElfFile::program_headers`].
#[derive(Debug, Clone)]
pub struct ProgramHeaders<'a> {
    data: &'a [u8],
    phoff: usize,
    index: usize,
    count: usize,
}

impl Iterator for ProgramHeaders<'_> {
    type Item = Result<ProgramHeader, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let off = self.phoff + self.index * PHDR_SIZE;
        self.index += 1;
        Some(ProgramHeader::read(self.data, off))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.count - self.index;
        (left, Some(left))
    }
}

#[cfg(test)]
mod tests;
