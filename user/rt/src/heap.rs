//! Global allocator, growing the process heap with `memory_grow`.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::{self, NonNull};

use vekotia_abi::Syscall;
use vekotia_heap::FreeListHeap;

use crate::syscall;

/// Smallest amount requested from the kernel at once.
const MIN_GROWTH: usize = 64 * 1024;

struct Allocator {
    heap: UnsafeCell<FreeListHeap>,
}

// SAFETY: processes are single-threaded, and the allocator is never used
// from an interrupt-like context, so accesses never overlap.
unsafe impl Sync for Allocator {}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator {
    heap: UnsafeCell::new(FreeListHeap::new()),
};

// SAFETY: allocations come from `FreeListHeap`, which returns blocks of the
// requested layout from regions given to it exclusively.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: see `Sync` above.
        let heap = unsafe { &mut *self.heap.get() };
        if let Some(block) = heap.allocate(layout) {
            return block.as_ptr();
        }
        let size = FreeListHeap::growth_for(layout).max(MIN_GROWTH);
        let Ok(start) = syscall::call(Syscall::MemoryGrow, [size as u64, 0, 0, 0, 0]) else {
            return ptr::null_mut();
        };
        // SAFETY: the kernel just mapped `size` bytes at `start` for this
        // process only.
        unsafe { heap.add_region(start as usize, size) };
        heap.allocate(layout)
            .map_or(ptr::null_mut(), NonNull::as_ptr)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: see `Sync` above; `ptr` was returned by `alloc` with
        // `layout`.
        unsafe {
            let heap = &mut *self.heap.get();
            heap.deallocate(NonNull::new_unchecked(ptr), layout);
        }
    }
}
