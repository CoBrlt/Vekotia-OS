//! Loading of ELF executables into new address spaces.

use vekotia_abi::{Error, USER_END, USER_IMAGE_BASE};
use vekotia_bootinfo::layout::PAGE_SIZE;
use vekotia_elf::ElfFile;

use crate::arch::paging::{AddressSpace, PageFlags};
use crate::mm::{VirtAddr, frame};

/// Start of the heap area grown by `memory_grow`. Program images must lie
/// below.
pub const USER_HEAP_START: u64 = 0x1000_0000_0000;

/// Maximum size of the heap area.
pub const USER_HEAP_MAX_SIZE: u64 = 256 * 1024 * 1024;

/// Initial stack pointer of a process. The page above stays unmapped.
pub const USER_STACK_TOP: u64 = USER_END - PAGE_SIZE;

/// Size of the stack of a process.
pub const USER_STACK_SIZE: u64 = 64 * 1024;

/// A program loaded in a fresh address space.
#[derive(Debug)]
pub struct Loaded {
    /// The address space.
    pub space: AddressSpace,
    /// Entry point.
    pub entry: u64,
}

/// Creates an address space holding the segments of `image` and a stack.
pub fn load(image: &[u8]) -> Result<Loaded, Error> {
    let elf = ElfFile::parse(image).map_err(|error| {
        crate::warn!("rejected executable: {error}");
        Error::BadExecutable
    })?;
    let mut space = AddressSpace::new_user().ok_or(Error::OutOfMemory)?;
    match populate(&mut space, &elf) {
        Ok(()) => Ok(Loaded {
            space,
            entry: elf.entry(),
        }),
        Err(error) => {
            // SAFETY: the address space was never activated.
            unsafe { space.destroy_user() };
            Err(error)
        }
    }
}

fn populate(space: &mut AddressSpace, elf: &ElfFile<'_>) -> Result<(), Error> {
    let image_range = USER_IMAGE_BASE..USER_HEAP_START;
    if !image_range.contains(&elf.entry()) {
        return Err(Error::BadExecutable);
    }
    for segment in elf.load_segments() {
        let start = segment.vaddr;
        let end = start
            .checked_add(segment.mem_size)
            .ok_or(Error::BadExecutable)?;
        if start % PAGE_SIZE != 0 || !image_range.contains(&start) || end > image_range.end {
            return Err(Error::BadExecutable);
        }
        let mut flags = PageFlags::USER;
        if segment.is_writable() {
            flags = flags | PageFlags::WRITABLE;
        }
        if !segment.is_executable() {
            flags = flags | PageFlags::NO_EXECUTE;
        }
        let data = elf.segment_data(&segment);
        let mut page = start;
        while page < end {
            let frame = frame::allocate_zeroed().ok_or(Error::OutOfMemory)?;
            space
                .map(VirtAddr::new(page), frame, flags)
                .map_err(|_| Error::BadExecutable)?;
            let offset = (page - start) as usize;
            if offset < data.len() {
                let chunk = &data[offset..data.len().min(offset + PAGE_SIZE as usize)];
                // SAFETY: the frame is freshly allocated and a page long.
                unsafe {
                    core::ptr::copy_nonoverlapping(chunk.as_ptr(), frame.as_ptr(), chunk.len());
                }
            }
            page += PAGE_SIZE;
        }
    }
    map_zeroed(
        space,
        USER_STACK_TOP - USER_STACK_SIZE,
        USER_STACK_SIZE,
        PageFlags::USER | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
    )
}

/// Maps `size` bytes of zeroed memory at `start`, both page aligned.
pub fn map_zeroed(
    space: &mut AddressSpace,
    start: u64,
    size: u64,
    flags: PageFlags,
) -> Result<(), Error> {
    for page in (start..start + size).step_by(PAGE_SIZE as usize) {
        let frame = frame::allocate_zeroed().ok_or(Error::OutOfMemory)?;
        if space.map(VirtAddr::new(page), frame, flags).is_err() {
            frame::free(frame, 1);
            return Err(Error::OutOfMemory);
        }
    }
    Ok(())
}
