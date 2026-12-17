//! Kernel heap.
//!
//! A first-fit free-list allocator over a dedicated virtual region. Free
//! blocks are kept sorted by address and merged with their neighbours when
//! freed. When no block fits, the heap grows by mapping fresh frames at its
//! end.
//!
//! The heap is protected by a spin lock that does not mask interrupts:
//! interrupt handlers must not allocate.

use core::alloc::{GlobalAlloc, Layout};
use core::mem::{align_of, size_of};
use core::ptr::{self, NonNull};

use vekotia_bootinfo::layout::PAGE_SIZE;

use super::layout::{KERNEL_HEAP_MAX_SIZE, KERNEL_HEAP_START};
use super::{VirtAddr, frame};
use crate::arch::paging::{AddressSpace, PageFlags};
use crate::sync::SpinLock;

/// Size of the heap mapped at initialisation.
const INITIAL_SIZE: usize = 256 * 1024;

/// Minimum amount by which the heap grows.
const MIN_GROWTH: usize = 64 * 1024;

/// Header stored at the start of each free block.
struct FreeBlock {
    size: usize,
    next: Option<NonNull<FreeBlock>>,
}

/// Smallest block, and granularity of every allocation.
const BLOCK_ALIGN: usize = size_of::<FreeBlock>();
const _: () = assert!(BLOCK_ALIGN.is_power_of_two() && BLOCK_ALIGN >= align_of::<FreeBlock>());

/// Heap state.
#[derive(Debug)]
struct Heap {
    /// First free block, lowest address first.
    head: Option<NonNull<FreeBlock>>,
    /// End of the mapped region.
    end: usize,
    /// Bytes currently free.
    free: usize,
}

// SAFETY: the free list is only reached through the global lock.
unsafe impl Send for Heap {}

/// Rounds an allocation request up to the heap's granularity.
fn block_layout(layout: Layout) -> (usize, usize) {
    let size = layout.size().max(1).next_multiple_of(BLOCK_ALIGN);
    let align = layout.align().max(BLOCK_ALIGN);
    (size, align)
}

impl Heap {
    const fn empty() -> Self {
        Self {
            head: None,
            end: KERNEL_HEAP_START as usize,
            free: 0,
        }
    }

    /// Carves `size` bytes aligned on `align` out of the first block that
    /// can hold them, leaving the rest of the block in the free list.
    fn allocate(&mut self, size: usize, align: usize) -> Option<NonNull<u8>> {
        let mut prev: Option<NonNull<FreeBlock>> = None;
        let mut current = self.head;
        while let Some(block) = current {
            // SAFETY: free list nodes are valid headers inside the heap.
            let (block_size, next) = unsafe { ((*block.as_ptr()).size, (*block.as_ptr()).next) };
            let start = block.as_ptr() as usize;
            let end = start + block_size;

            let mut alloc_start = start.next_multiple_of(align);
            // A gap in front must be able to hold a free block header.
            if alloc_start != start && alloc_start - start < BLOCK_ALIGN {
                alloc_start = (start + BLOCK_ALIGN).next_multiple_of(align);
            }
            let alloc_end = alloc_start + size;
            if alloc_end <= end {
                match prev {
                    // SAFETY: `prev` is a valid node of the list.
                    Some(prev) => unsafe { (*prev.as_ptr()).next = next },
                    None => self.head = next,
                }
                self.free -= block_size;
                // SAFETY: both pieces are unused parts of the removed block.
                unsafe {
                    self.insert(start, alloc_start - start);
                    self.insert(alloc_end, end - alloc_end);
                }
                return NonNull::new(alloc_start as *mut u8);
            }
            prev = current;
            current = next;
        }
        None
    }

    /// Adds `[addr, addr + size)` to the free list, merging it with
    /// adjacent free blocks. Does nothing if `size` is 0.
    ///
    /// # Safety
    ///
    /// The range must be mapped, unused, inside the heap and aligned on
    /// [`BLOCK_ALIGN`], and `size` a multiple of it.
    unsafe fn insert(&mut self, addr: usize, size: usize) {
        if size == 0 {
            return;
        }
        debug_assert!(addr.is_multiple_of(BLOCK_ALIGN) && size.is_multiple_of(BLOCK_ALIGN));

        // Find the last block before `addr`.
        let mut prev: Option<NonNull<FreeBlock>> = None;
        let mut next = self.head;
        while let Some(block) = next {
            if block.as_ptr() as usize > addr {
                break;
            }
            prev = next;
            // SAFETY: valid node.
            next = unsafe { (*block.as_ptr()).next };
        }

        let node = addr as *mut FreeBlock;
        let mut node_size = size;

        // Merge with the following block.
        if let Some(n) = next
            && addr + size == n.as_ptr() as usize
        {
            // SAFETY: valid node, being absorbed into the new one.
            unsafe {
                node_size += (*n.as_ptr()).size;
                next = (*n.as_ptr()).next;
            }
        }

        // Merge into the preceding block, or link the new node after it.
        match prev {
            // SAFETY: valid node.
            Some(p) if p.as_ptr() as usize + unsafe { (*p.as_ptr()).size } == addr => {
                // SAFETY: valid node, which absorbs the new range.
                unsafe {
                    (*p.as_ptr()).size += node_size;
                    (*p.as_ptr()).next = next;
                }
            }
            _ => {
                // SAFETY: the range is unused heap memory, suitably aligned
                // for a header.
                unsafe {
                    node.write(FreeBlock {
                        size: node_size,
                        next,
                    })
                };
                let link = NonNull::new(node);
                match prev {
                    // SAFETY: valid node.
                    Some(p) => unsafe { (*p.as_ptr()).next = link },
                    None => self.head = link,
                }
            }
        }
        self.free += size;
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
        unsafe { self.insert(start, size) };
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
        let (size, align) = block_layout(layout);
        let mut heap = self.0.lock();
        if let Some(ptr) = heap.allocate(size, align) {
            return ptr.as_ptr();
        }
        // Worst case: an alignment gap before the block.
        if heap.grow(size + align)
            && let Some(ptr) = heap.allocate(size, align)
        {
            return ptr.as_ptr();
        }
        ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let (size, _) = block_layout(layout);
        // SAFETY: `ptr` was returned by `alloc` with the same layout, so the
        // block is `size` bytes of heap memory, aligned on `BLOCK_ALIGN`.
        unsafe { self.0.lock().insert(ptr as usize, size) };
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
    (heap.end - KERNEL_HEAP_START as usize, heap.free)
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
