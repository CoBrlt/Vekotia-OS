//! Access to the memory of the calling process.
//!
//! System calls receive raw user addresses. They are never dereferenced
//! directly: every page is looked up in the process's page tables, must be
//! user accessible (and writable for writes), and is reached through the
//! direct map. A bad pointer therefore yields [`Error::BadAddress`]
//! instead of a kernel fault.

use vekotia_abi::{Error, USER_END};
use vekotia_bootinfo::layout::PAGE_SIZE;

use super::current;
use crate::arch::paging::PageFlags;
use crate::mm::VirtAddr;

/// Calls `f` with each piece of the user range `[address, address + len)`
/// as a kernel pointer and its length, page by page.
fn for_each_page(
    address: u64,
    len: usize,
    write: bool,
    mut f: impl FnMut(*mut u8, usize),
) -> Result<(), Error> {
    let end = address
        .checked_add(len as u64)
        .filter(|&end| end <= USER_END)
        .ok_or(Error::BadAddress)?;
    let process = current().ok_or(Error::BadAddress)?;
    let memory = process.memory.lock();
    let space = memory.space.as_ref().ok_or(Error::BadAddress)?;

    let mut cursor = address;
    while cursor < end {
        let (phys, flags) = space
            .translate(VirtAddr::new(cursor))
            .ok_or(Error::BadAddress)?;
        if !flags.contains(PageFlags::USER) || (write && !flags.contains(PageFlags::WRITABLE)) {
            return Err(Error::BadAddress);
        }
        let chunk = (PAGE_SIZE - cursor % PAGE_SIZE).min(end - cursor);
        f(phys.as_ptr(), chunk as usize);
        cursor += chunk;
    }
    Ok(())
}

/// Copies user memory at `address` into `buffer`.
pub fn read(address: u64, buffer: &mut [u8]) -> Result<(), Error> {
    let mut done = 0;
    for_each_page(address, buffer.len(), false, |source, len| {
        // SAFETY: `source` is valid for `len` bytes (checked above) and
        // `buffer` has room for them.
        unsafe { core::ptr::copy_nonoverlapping(source, buffer[done..].as_mut_ptr(), len) };
        done += len;
    })
}

/// Copies `data` to user memory at `address`.
pub fn write(address: u64, data: &[u8]) -> Result<(), Error> {
    let mut done = 0;
    for_each_page(address, data.len(), true, |target, len| {
        // SAFETY: `target` is valid and writable for `len` bytes (checked
        // above) and `data` holds them.
        unsafe { core::ptr::copy_nonoverlapping(data[done..].as_ptr(), target, len) };
        done += len;
    })
}

/// Reads a `T` from user memory. `T` must be valid for any bit pattern.
pub fn read_value<T: Copy + Default>(address: u64) -> Result<T, Error> {
    let mut value = T::default();
    // SAFETY: `T` is plain data, so any byte content is a valid value.
    let bytes =
        unsafe { core::slice::from_raw_parts_mut((&raw mut value).cast::<u8>(), size_of::<T>()) };
    read(address, bytes)?;
    Ok(value)
}

/// Writes a `T` to user memory.
pub fn write_value<T: Copy>(address: u64, value: &T) -> Result<(), Error> {
    // SAFETY: reading the bytes of a `Copy` value.
    let bytes =
        unsafe { core::slice::from_raw_parts((&raw const *value).cast::<u8>(), size_of::<T>()) };
    write(address, bytes)
}
