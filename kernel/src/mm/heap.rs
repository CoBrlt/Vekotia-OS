//! Kernel heap.
//!
//! The first-fit free-list allocator of `vekotia-heap`, over a dedicated
//! virtual region. When no block fits, the heap grows by mapping fresh
//! frames at its end.
//!
//! The heap is protected by a spin lock, which masks interrupts while
//! held. Interrupt handlers should still avoid allocating, as growing the
//! heap maps pages.

use core::alloc::{GlobalAlloc, Layout};
use core::ptr::{self, NonNull};

use vekotia_bootinfo::layout::PAGE_SIZE;
use vekotia_heap::FreeListHeap;

use super::layout::{KERNEL_HEAP_MAX_SIZE, KERNEL_HEAP_START};
use super::{VirtAddr, frame};
use crate::arch::paging::{AddressSpace, PageFlags};
use crate::sync::SpinLock;

/// Size of the heap mapped at initialisation.
const INITIAL_SIZE: usize = 256 * 1024;

/// Minimum amount by which the heap grows.
const MIN_GROWTH: usize = 64 * 1024;

/// Heap state.
#[derive(Debug)]
struct Heap {
    blocks: FreeListHeap,
    /// End of the mapped region.
    end: usize,
}

impl Heap {
    const fn empty() -> Self {
        Self {
            blocks: FreeListHeap::new(),
            end: KERNEL_HEAP_START as usize,
        }
    }

    /// Maps at least `min_size` more bytes at the end of the heap.
    fn grow(&mut self, min_size: usize) -> bool {
        let size = min_size
            .max(MIN_GROWTH)
            .next_multiple_of(PAGE_SIZE as usize);
        let start = self.end;
        if start + size > (KERNEL_HEAP_START + KERNEL_HEAP_MAX_SIZE) as usize {
            return false;
        }
        let mut space = AddressSpace::current();
        for offset in (0..size).step_by(PAGE_SIZE as usize) {
            let Some(frame) = frame::allocate() else {
                // Give back what was mapped so far.
                for undo in (0..offset).step_by(PAGE_SIZE as usize) {
                    let page = VirtAddr::new((start + undo) as u64);
                    if let Ok(frame) = space.unmap(page) {
                        frame::free(frame, 1);
                    }
                }
                return false;
            };
            let page = VirtAddr::new((start + offset) as u64);
            space
                .map(page, frame, PageFlags::WRITABLE | PageFlags::NO_EXECUTE)
                .expect("heap pages are never mapped twice");
        }
        self.end = start + size;
        // SAFETY: the range was just mapped and is unused.
        unsafe { self.blocks.add_region(start, size) };
        true
    }
}

/// The global kernel allocator.
struct KernelHeap(SpinLock<Heap>);

#[global_allocator]
static HEAP: KernelHeap = KernelHeap(SpinLock::new(Heap::empty()));

// SAFETY: allocations come from mapped heap memory, never overlap, and
// honour the requested size and alignment.
unsafe impl GlobalAlloc for KernelHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut heap = self.0.lock();
        if let Some(ptr) = heap.blocks.allocate(layout) {
            return ptr.as_ptr();
        }
        if heap.grow(FreeListHeap::growth_for(layout))
            && let Some(ptr) = heap.blocks.allocate(layout)
        {
            return ptr.as_ptr();
        }
        ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let ptr = NonNull::new(ptr).expect("deallocating a null pointer");
        // SAFETY: `ptr` was returned by `alloc` with the same layout.
        unsafe { self.0.lock().blocks.deallocate(ptr, layout) };
    }
}

/// Maps the initial heap.
pub fn init() {
    let mut heap = HEAP.0.lock();
    assert!(
        heap.grow(INITIAL_SIZE),
        "cannot map the initial kernel heap"
    );
    crate::debug!(
        "kernel heap: {} KiB at {:#x}",
        INITIAL_SIZE / 1024,
        KERNEL_HEAP_START
    );
}

/// Heap usage statistics: `(mapped bytes, free bytes)`.
pub fn stats() -> (usize, usize) {
    let heap = HEAP.0.lock();
    (
        heap.end - KERNEL_HEAP_START as usize,
        heap.blocks.free_bytes(),
    )
}

crate::ktest!(
    fn box_and_vec_work() {
        use alloc::boxed::Box;
        use alloc::vec::Vec;

        let boxed = Box::new(41u64);
        assert_eq!(*boxed + 1, 42);
        let v: Vec<u32> = (0..1000).collect();
        assert_eq!(v.iter().sum::<u32>(), 499_500);
    }
);

crate::ktest!(
    fn freed_memory_is_reused() {
        use alloc::vec::Vec;

        let (_, free_before) = stats();
        let blocks: Vec<Vec<u8>> = (1..64).map(|n| alloc::vec![n as u8; n * 37]).collect();
        for (n, block) in blocks.iter().enumerate() {
            assert!(
                block.iter().all(|&b| b == n as u8 + 1),
                "blocks do not overlap"
            );
        }
        drop(blocks);
        assert_eq!(stats().1, free_before, "all blocks returned and merged");
    }
);

crate::ktest!(
    fn large_aligned_allocations_grow_the_heap() {
        let (mapped_before, _) = stats();
        let layout = Layout::from_size_align(INITIAL_SIZE * 2, 4096).unwrap();
        // SAFETY: the layout has a non-zero size.
        let ptr = core::hint::black_box(unsafe { alloc::alloc::alloc(layout) });
        assert!(!ptr.is_null());
        assert!((ptr as usize).is_multiple_of(4096));
        // SAFETY: the allocation is `layout.size()` bytes long.
        unsafe {
            ptr.write_bytes(0xa5, layout.size());
            assert_eq!(*ptr.add(layout.size() - 1), 0xa5);
            alloc::alloc::dealloc(ptr, layout);
        }
        assert!(stats().0 > mapped_before);
    }
);
