//! Physical frame allocator.
//!
//! A bitmap with one bit per 4 KiB frame, from address 0 up to the end of
//! the highest reclaimable RAM region. A set bit means the frame is in use
//! or not RAM. The bitmap itself lives in the first usable region large
//! enough to hold it, accessed through the direct map.
//!
//! Allocation is next-fit: the search starts where the previous one ended,
//! which keeps single-frame allocation fast. Contiguous runs (for DMA or
//! large pages) are supported with an alignment constraint.

use vekotia_bootinfo::layout::PAGE_SIZE;
use vekotia_bootinfo::{MemoryRegion, MemoryRegionKind};

use super::PhysAddr;
use crate::sync::SpinLock;

static ALLOCATOR: SpinLock<Option<FrameAllocator>> = SpinLock::new(None);

/// Bitmap frame allocator.
#[derive(Debug)]
pub struct FrameAllocator {
    bitmap: &'static mut [u64],
    frames: usize,
    free: usize,
    next: usize,
}

/// Usage statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Frames managed by the allocator.
    pub total: usize,
    /// Frames currently free.
    pub free: usize,
}

impl FrameAllocator {
    /// Builds an allocator over `regions`.
    ///
    /// Frames of [`MemoryRegionKind::Usable`] and
    /// [`MemoryRegionKind::BootloaderReclaimable`] regions are made
    /// available, except frame 0 (so that a null physical address is never
    /// handed out) and those holding the bitmap.
    ///
    /// # Safety
    ///
    /// `regions` must describe physical memory accurately, reclaimable
    /// regions must no longer be in use, and this must be called once.
    unsafe fn new(regions: &[MemoryRegion]) -> Self {
        let available = |r: &&MemoryRegion| {
            matches!(
                r.kind,
                MemoryRegionKind::Usable | MemoryRegionKind::BootloaderReclaimable
            )
        };

        let end = regions
            .iter()
            .filter(available)
            .map(MemoryRegion::end)
            .max()
            .unwrap_or(0);
        let frames = (end / PAGE_SIZE) as usize;
        let words = frames.div_ceil(64);
        let bitmap_bytes = (words * 8) as u64;

        let home = regions
            .iter()
            .filter(|r| r.kind == MemoryRegionKind::Usable && r.start != 0)
            .find(|r| r.len >= bitmap_bytes)
            .expect("no usable region can hold the frame bitmap");

        // SAFETY: the region is usable RAM reached through the direct map,
        // and nothing else refers to it yet.
        let bitmap = unsafe {
            core::slice::from_raw_parts_mut(PhysAddr::new(home.start).as_ptr::<u64>(), words)
        };
        bitmap.fill(u64::MAX);

        let mut allocator = Self {
            bitmap,
            frames,
            free: 0,
            next: 0,
        };
        for region in regions.iter().filter(available) {
            allocator.set_range(region.start, region.end(), false);
        }
        allocator.set_range(0, PAGE_SIZE, true);
        allocator.set_range(
            home.start,
            home.start + bitmap_bytes.next_multiple_of(PAGE_SIZE),
            true,
        );
        allocator
    }

    /// Marks the frames covering `[start, end)` as used or free, keeping the
    /// free count accurate. Partial frames at the edges are left untouched.
    fn set_range(&mut self, start: u64, end: u64, used: bool) {
        let first = start.div_ceil(PAGE_SIZE) as usize;
        let last = ((end / PAGE_SIZE) as usize).min(self.frames);
        for frame in first..last {
            if self.is_used(frame) != used {
                self.set(frame, used);
            }
        }
    }

    fn is_used(&self, frame: usize) -> bool {
        self.bitmap[frame / 64] & (1 << (frame % 64)) != 0
    }

    fn set(&mut self, frame: usize, used: bool) {
        if used {
            self.bitmap[frame / 64] |= 1 << (frame % 64);
            self.free -= 1;
        } else {
            self.bitmap[frame / 64] &= !(1 << (frame % 64));
            self.free += 1;
        }
    }

    /// Allocates one frame.
    pub fn allocate(&mut self) -> Option<PhysAddr> {
        if self.free == 0 {
            return None;
        }
        let words = self.bitmap.len();
        let start_word = self.next / 64;
        for i in 0..=words {
            let word = (start_word + i) % words;
            let bits = self.bitmap[word];
            if bits == u64::MAX {
                continue;
            }
            let frame = word * 64 + (!bits).trailing_zeros() as usize;
            if frame >= self.frames {
                continue;
            }
            self.set(frame, true);
            self.next = frame + 1;
            return Some(PhysAddr::new(frame as u64 * PAGE_SIZE));
        }
        None
    }

    /// Allocates `count` contiguous frames whose first address is a
    /// multiple of `align` bytes (a power of two, at least 4 KiB).
    pub fn allocate_contiguous(&mut self, count: usize, align: u64) -> Option<PhysAddr> {
        assert!(align.is_power_of_two() && align >= PAGE_SIZE);
        if count == 0 || count > self.free {
            return None;
        }
        let step = (align / PAGE_SIZE) as usize;
        let mut first = 0;
        while first + count <= self.frames {
            match (first..first + count).rev().find(|&f| self.is_used(f)) {
                // Restart after the used frame, at the next aligned position.
                Some(used) => first = (used + 1).next_multiple_of(step),
                None => {
                    for frame in first..first + count {
                        self.set(frame, true);
                    }
                    return Some(PhysAddr::new(first as u64 * PAGE_SIZE));
                }
            }
        }
        None
    }

    /// Returns `count` frames starting at `addr` to the allocator.
    ///
    /// # Panics
    ///
    /// Panics if `addr` is not frame-aligned, out of range, or if a frame is
    /// already free (double free).
    pub fn free(&mut self, addr: PhysAddr, count: usize) {
        assert!(addr.is_page_aligned(), "{addr:?} is not frame aligned");
        let first = (addr.as_u64() / PAGE_SIZE) as usize;
        assert!(
            first + count <= self.frames,
            "{addr:?} is outside managed memory"
        );
        for frame in first..first + count {
            assert!(
                self.is_used(frame),
                "double free of frame {:#x}",
                frame as u64 * PAGE_SIZE
            );
            self.set(frame, false);
        }
    }

    /// Returns usage statistics.
    pub fn stats(&self) -> Stats {
        Stats {
            total: self.frames,
            free: self.free,
        }
    }
}

/// Initialises the global allocator.
pub fn init(regions: &[MemoryRegion]) {
    let mut global = ALLOCATOR.lock();
    assert!(global.is_none(), "frame allocator initialised twice");
    // SAFETY: called once, with the bootloader's memory map, after the
    // kernel installed its own GDT and IDT and stopped using anything in
    // bootloader-reclaimable memory.
    let allocator = unsafe { FrameAllocator::new(regions) };
    let stats = allocator.stats();
    crate::info!(
        "frames: {} MiB free of {} MiB managed",
        (stats.free as u64 * PAGE_SIZE) >> 20,
        (stats.total as u64 * PAGE_SIZE) >> 20
    );
    *global = Some(allocator);
}

/// Runs `f` with the global allocator.
fn with<R>(f: impl FnOnce(&mut FrameAllocator) -> R) -> R {
    f(ALLOCATOR
        .lock()
        .as_mut()
        .expect("frame allocator not initialised"))
}

/// Allocates one zeroed frame.
pub fn allocate_zeroed() -> Option<PhysAddr> {
    let frame = with(FrameAllocator::allocate)?;
    // SAFETY: the frame was just allocated and is reached through the
    // direct map.
    unsafe { core::ptr::write_bytes(frame.as_ptr::<u8>(), 0, PAGE_SIZE as usize) };
    Some(frame)
}

/// Allocates one frame, with undefined contents.
pub fn allocate() -> Option<PhysAddr> {
    with(FrameAllocator::allocate)
}

/// Allocates `count` contiguous frames aligned on `align` bytes.
pub fn allocate_contiguous(count: usize, align: u64) -> Option<PhysAddr> {
    with(|a| a.allocate_contiguous(count, align))
}

/// Frees `count` frames starting at `addr`.
pub fn free(addr: PhysAddr, count: usize) {
    with(|a| a.free(addr, count));
}

/// Returns usage statistics of the global allocator.
pub fn stats() -> Stats {
    with(|a| a.stats())
}

crate::ktest!(
    fn frames_are_aligned_distinct_and_writable() {
        let before = stats();
        let a = allocate_zeroed().unwrap();
        let b = allocate_zeroed().unwrap();
        assert_ne!(a, b);
        assert!(a.is_page_aligned() && b.is_page_aligned());
        assert_ne!(a.as_u64(), 0, "frame 0 is never handed out");
        // SAFETY: `a` was just allocated and is mapped through the direct map.
        unsafe {
            let p = a.as_ptr::<u64>();
            assert_eq!(*p, 0);
            *p = 0xdead_beef;
            assert_eq!(*p, 0xdead_beef);
        }
        assert_eq!(stats().free, before.free - 2);
        free(a, 1);
        free(b, 1);
        assert_eq!(stats(), before);
    }
);

crate::ktest!(
    fn allocated_frames_are_usable_ram() {
        let info = crate::boot::info();
        // SAFETY: see `mm::init`.
        let regions = unsafe { info.memory_map.as_slice() };
        let frame = allocate().unwrap();
        let region = regions
            .iter()
            .find(|r| (r.start..r.end()).contains(&frame.as_u64()))
            .expect("frame lies in a memory map region");
        assert!(matches!(
            region.kind,
            MemoryRegionKind::Usable | MemoryRegionKind::BootloaderReclaimable
        ));
        free(frame, 1);
    }
);

crate::ktest!(
    fn contiguous_allocation_honours_alignment() {
        const ALIGN: u64 = 2 * 1024 * 1024;
        let before = stats();
        let run = allocate_contiguous(512, ALIGN).unwrap();
        assert!(run.is_aligned(ALIGN));
        assert_eq!(stats().free, before.free - 512);
        free(run, 512);
        assert_eq!(stats(), before);
    }
);
