//! First-fit free-list allocator core.
//!
//! [`FreeListHeap`] manages memory regions handed to it with
//! [`add_region`](FreeListHeap::add_region). Free blocks are kept in a
//! singly linked list sorted by address, whose nodes live inside the free
//! memory itself; adjacent free blocks are merged when memory is returned.
//!
//! The allocator neither obtains memory nor locks: the kernel heap and the
//! user-space runtime wrap it, each with its own way to grow and its own
//! synchronisation.

#![no_std]

use core::alloc::Layout;
use core::mem::{align_of, size_of};
use core::ptr::NonNull;

/// Header stored at the start of each free block.
struct FreeBlock {
    size: usize,
    next: Option<NonNull<FreeBlock>>,
}

/// Granularity and minimum alignment of every block.
pub const BLOCK_ALIGN: usize = size_of::<FreeBlock>();
const _: () = assert!(BLOCK_ALIGN.is_power_of_two() && BLOCK_ALIGN >= align_of::<FreeBlock>());

/// A first-fit allocator over caller-provided memory.
#[derive(Debug)]
pub struct FreeListHeap {
    head: Option<NonNull<FreeBlock>>,
    free: usize,
}

// SAFETY: the heap exclusively owns the memory of its free blocks; moving it
// to another thread moves that ownership.
unsafe impl Send for FreeListHeap {}

impl Default for FreeListHeap {
    fn default() -> Self {
        Self::new()
    }
}

impl FreeListHeap {
    /// Creates a heap without memory.
    pub const fn new() -> Self {
        Self {
            head: None,
            free: 0,
        }
    }

    /// Bytes currently free.
    pub fn free_bytes(&self) -> usize {
        self.free
    }

    /// Size and alignment actually reserved for `layout`.
    fn block_layout(layout: Layout) -> (usize, usize) {
        let size = layout.size().max(1).next_multiple_of(BLOCK_ALIGN);
        let align = layout.align().max(BLOCK_ALIGN);
        (size, align)
    }

    /// Amount of fresh contiguous memory that is always enough to satisfy
    /// `layout`, alignment gap included. Used to decide how much to grow.
    pub fn growth_for(layout: Layout) -> usize {
        let (size, align) = Self::block_layout(layout);
        size + align
    }

    /// Hands `[start, start + size)` to the heap. Unaligned edges are
    /// trimmed.
    ///
    /// # Safety
    ///
    /// The range must be valid, writable memory, owned by nobody else for
    /// the lifetime of the heap.
    pub unsafe fn add_region(&mut self, start: usize, size: usize) {
        let aligned_start = start.next_multiple_of(BLOCK_ALIGN);
        let end = (start + size) & !(BLOCK_ALIGN - 1);
        if end > aligned_start {
            // SAFETY: guaranteed by the caller, range aligned above.
            unsafe { self.insert(aligned_start, end - aligned_start) };
        }
    }

    /// Allocates a block for `layout` from the first free block that can
    /// hold it.
    pub fn allocate(&mut self, layout: Layout) -> Option<NonNull<u8>> {
        let (size, align) = Self::block_layout(layout);
        let mut prev: Option<NonNull<FreeBlock>> = None;
        let mut current = self.head;
        while let Some(block) = current {
            // SAFETY: free list nodes are valid headers inside free memory.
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

    /// Returns a block to the heap.
    ///
    /// # Safety
    ///
    /// `ptr` must come from [`allocate`](Self::allocate) on this heap with
    /// the same `layout`, and must not be used afterwards.
    pub unsafe fn deallocate(&mut self, ptr: NonNull<u8>, layout: Layout) {
        let (size, _) = Self::block_layout(layout);
        // SAFETY: the block is `size` bytes of this heap's memory, aligned
        // on `BLOCK_ALIGN`.
        unsafe { self.insert(ptr.as_ptr() as usize, size) };
    }

    /// Adds `[addr, addr + size)` to the free list, merging it with
    /// adjacent free blocks. Does nothing if `size` is 0.
    ///
    /// # Safety
    ///
    /// The range must be unused memory owned by the heap, aligned on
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
                let node = addr as *mut FreeBlock;
                // SAFETY: the range is unused memory, aligned for a header.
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
}

#[cfg(test)]
mod tests;
