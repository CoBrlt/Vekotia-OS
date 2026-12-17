//! Reading files from the volume the bootloader was loaded from.

use core::ffi::c_void;
use core::{mem, ptr, slice};

use vekotia_bootinfo::layout::PAGE_SIZE;
use vekotia_uefi::proto::file::{
    FILE_INFO_GUID, FILE_MODE_READ, File, FileInfoHeader, SimpleFileSystem,
};
use vekotia_uefi::proto::loaded_image::LoadedImage;
use vekotia_uefi::{Handle, Status};

use crate::error::BootError;
use crate::system;

/// Closes a file handle when dropped.
struct FileGuard(*mut File);

impl Drop for FileGuard {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by the firmware and is closed once.
        unsafe { ((*self.0).close)(self.0) };
    }
}

/// Reads the whole file at `path` (null-terminated UCS-2) on the boot volume
/// into freshly allocated pages tagged with `memory_type`.
///
/// Returns `Ok(None)` if the file does not exist.
pub fn read_file(
    image: Handle,
    path: &[u16],
    memory_type: u32,
) -> Result<Option<&'static [u8]>, BootError> {
    let loaded_image = system::handle_protocol::<LoadedImage>(image)?;
    // SAFETY: the firmware returned a valid loaded image protocol.
    let device = unsafe { (*loaded_image).device_handle };
    let fs = system::handle_protocol::<SimpleFileSystem>(device)?;

    let mut root = ptr::null_mut();
    // SAFETY: `fs` is valid and `root` is a valid output location.
    unsafe { ((*fs).open_volume)(fs, &mut root) }
        .to_result()
        .map_err(|s| BootError::Uefi("OpenVolume", s))?;
    let root = FileGuard(root);

    let mut file = ptr::null_mut();
    // SAFETY: `root.0` is an open directory and `path` is null-terminated.
    match unsafe { ((*root.0).open)(root.0, &mut file, path.as_ptr(), FILE_MODE_READ, 0) } {
        Status::NOT_FOUND => return Ok(None),
        status => status
            .to_result()
            .map_err(|s| BootError::Uefi("Open file", s))?,
    }
    let file = FileGuard(file);

    let size = file_size(&file)?;
    let pages = (size as u64).div_ceil(PAGE_SIZE).max(1);
    let buffer = system::allocate_pages(memory_type, pages)?;

    let mut read = size;
    // SAFETY: `buffer` holds at least `size` bytes.
    unsafe { ((*file.0).read)(file.0, &mut read, buffer as *mut c_void) }
        .to_result()
        .map_err(|s| BootError::Uefi("Read file", s))?;
    if read != size {
        return Err(BootError::ShortRead);
    }

    // SAFETY: the pages are never freed and now hold `size` initialised bytes.
    Ok(Some(unsafe {
        slice::from_raw_parts(buffer as *const u8, size)
    }))
}

fn file_size(file: &FileGuard) -> Result<usize, BootError> {
    // EFI_FILE_INFO ends with the file name; reserve room for a long one.
    const BUF_SIZE: usize = mem::size_of::<FileInfoHeader>() + 512;
    let mut buf = [0u64; BUF_SIZE / 8];
    let mut size = BUF_SIZE;
    // SAFETY: `buf` is 8-byte aligned and `size` bytes long.
    unsafe { ((*file.0).get_info)(file.0, &FILE_INFO_GUID, &mut size, buf.as_mut_ptr().cast()) }
        .to_result()
        .map_err(|s| BootError::Uefi("GetInfo", s))?;
    // SAFETY: the firmware filled at least the fixed-size header.
    let info = unsafe { &*buf.as_ptr().cast::<FileInfoHeader>() };
    usize::try_from(info.file_size).map_err(|_| BootError::InvalidKernel("file too large"))
}
