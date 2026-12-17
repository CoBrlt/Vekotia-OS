extern crate std;

use super::*;
use std::vec::Vec;

const ENTRY: u64 = 0xffff_ffff_8000_1000;

/// Builds a minimal executable with the given `(type, flags, vaddr, data,
/// mem_size)` segments.
fn build(segments: &[(u32, u32, u64, &[u8], u64)]) -> Vec<u8> {
    let phoff = EHDR_SIZE;
    let data_start = phoff + segments.len() * PHDR_SIZE;
    let mut image = Vec::new();

    image.extend_from_slice(&ELF_MAGIC);
    image.extend_from_slice(&[ELFCLASS64, ELFDATA2LSB, EV_CURRENT]);
    image.resize(16, 0);
    image.extend_from_slice(&ET_EXEC.to_le_bytes());
    image.extend_from_slice(&EM_X86_64.to_le_bytes());
    image.extend_from_slice(&1u32.to_le_bytes()); // e_version
    image.extend_from_slice(&ENTRY.to_le_bytes());
    image.extend_from_slice(&(phoff as u64).to_le_bytes());
    image.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
    image.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    image.extend_from_slice(&(EHDR_SIZE as u16).to_le_bytes());
    image.extend_from_slice(&(PHDR_SIZE as u16).to_le_bytes());
    image.extend_from_slice(&(segments.len() as u16).to_le_bytes());
    image.extend_from_slice(&[0; 6]); // e_shentsize, e_shnum, e_shstrndx
    assert_eq!(image.len(), EHDR_SIZE);

    let mut offset = data_start as u64;
    for &(p_type, flags, vaddr, data, mem_size) in segments {
        image.extend_from_slice(&p_type.to_le_bytes());
        image.extend_from_slice(&flags.to_le_bytes());
        image.extend_from_slice(&offset.to_le_bytes());
        image.extend_from_slice(&vaddr.to_le_bytes());
        image.extend_from_slice(&vaddr.to_le_bytes());
        image.extend_from_slice(&(data.len() as u64).to_le_bytes());
        image.extend_from_slice(&mem_size.to_le_bytes());
        image.extend_from_slice(&0x1000u64.to_le_bytes());
        offset += data.len() as u64;
    }
    for &(_, _, _, data, _) in segments {
        image.extend_from_slice(data);
    }
    image
}

#[test]
fn parses_valid_executable() {
    let image = build(&[
        (PT_LOAD, PF_R | PF_X, ENTRY, &[0x90, 0xc3], 2),
        (6, PF_R, 0, &[], 0), // PT_PHDR, ignored by load_segments
        (PT_LOAD, PF_R | PF_W, ENTRY + 0x1000, &[1, 2, 3], 0x2000),
    ]);
    let elf = ElfFile::parse(&image).unwrap();
    assert_eq!(elf.entry(), ENTRY);
    assert_eq!(elf.program_headers().count(), 3);

    let loads: Vec<_> = elf.load_segments().collect();
    assert_eq!(loads.len(), 2);
    assert!(loads[0].is_executable() && !loads[0].is_writable());
    assert!(loads[1].is_writable() && !loads[1].is_executable());
    assert_eq!(elf.segment_data(&loads[0]), &[0x90, 0xc3]);
    assert_eq!(elf.segment_data(&loads[1]), &[1, 2, 3]);
    assert_eq!(loads[1].mem_size, 0x2000);
}

#[test]
fn rejects_bad_headers() {
    let good = build(&[(PT_LOAD, PF_R, ENTRY, &[0], 1)]);

    let mut image = good.clone();
    image[0] = 0;
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::BadMagic);

    let mut image = good.clone();
    image[4] = 1;
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::NotElf64);

    let mut image = good.clone();
    image[5] = 2;
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::NotLittleEndian);

    let mut image = good.clone();
    image[16] = 3; // ET_DYN
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::NotExecutable);

    let mut image = good.clone();
    image[18] = 3; // EM_386
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::WrongMachine);

    let mut image = good;
    image[54] = 32;
    assert_eq!(
        ElfFile::parse(&image).unwrap_err(),
        Error::BadProgramHeaderSize
    );
}

#[test]
fn rejects_truncated_images() {
    let image = build(&[(PT_LOAD, PF_R, ENTRY, &[1, 2, 3, 4], 4)]);
    assert_eq!(ElfFile::parse(&image[..10]).unwrap_err(), Error::Truncated);
    assert_eq!(
        ElfFile::parse(&image[..EHDR_SIZE + 8]).unwrap_err(),
        Error::Truncated
    );
    assert_eq!(
        ElfFile::parse(&image[..image.len() - 1]).unwrap_err(),
        Error::SegmentOutOfBounds
    );
}

#[test]
fn rejects_inconsistent_segments() {
    let image = build(&[(PT_LOAD, PF_R, ENTRY, &[1, 2, 3, 4], 2)]);
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::BadSegmentSize);

    let image = build(&[(PT_LOAD, PF_R, u64::MAX - 1, &[1, 2, 3, 4], 4)]);
    assert_eq!(ElfFile::parse(&image).unwrap_err(), Error::BadSegmentSize);
}

#[test]
fn accepts_empty_program_header_table() {
    let image = build(&[]);
    let elf = ElfFile::parse(&image).unwrap();
    assert_eq!(elf.load_segments().count(), 0);
}
