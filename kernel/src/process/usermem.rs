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
