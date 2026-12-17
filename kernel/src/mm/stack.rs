//! Kernel thread stacks.
//!
//! Each stack lives in its own slot of a dedicated virtual region. The
//! lowest page of a slot is never mapped: a stack overflow hits this guard
//! page and faults instead of silently corrupting neighbouring memory.

use alloc::vec::Vec;

use vekotia_bootinfo::layout::PAGE_SIZE;

use super::layout::{KERNEL_STACK_SLOT_SIZE, KERNEL_STACK_SLOTS, KERNEL_STACKS_START};
use super::{VirtAddr, frame};
use crate::arch::paging::{AddressSpace, PageFlags};
use crate::sync::SpinLock;

/// Usable size of a kernel thread stack.
pub const STACK_SIZE: u64 = 32 * 1024;

const _: () = assert!(STACK_SIZE + PAGE_SIZE <= KERNEL_STACK_SLOT_SIZE);

struct Slots {
    next: u64,
    released: Vec<u64>,
}

static SLOTS: SpinLock<Slots> = SpinLock::new(Slots {
    next: 0,
    released: Vec::new(),
});

/// A mapped kernel stack, unmapped and freed on drop.
#[derive(Debug)]
pub struct KernelStack {
    slot: u64,
}

impl KernelStack {
    /// Allocates and maps a stack. Returns `None` when out of memory or
    /// slots.
    pub fn new() -> Option<Self> {
        let slot = {
            let mut slots = SLOTS.lock();
            match slots.released.pop() {
                Some(slot) => slot,
                None if slots.next < KERNEL_STACK_SLOTS => {
                    slots.next += 1;
                    slots.next - 1
                }
                None => return None,
            }
        };
        let stack = Self { slot };

        let mut space = AddressSpace::current();
        let mut page = stack.bottom();
        while page < stack.top() {
            let Some(frame) = frame::allocate() else {
                // `drop(stack)` unmaps the pages mapped so far.
                return None;
            };
            space
                .map(page, frame, PageFlags::WRITABLE | PageFlags::NO_EXECUTE)
                .expect("stack slots are never mapped twice");
            page = VirtAddr::new(page.as_u64() + PAGE_SIZE);
        }
        Some(stack)
    }

    fn slot_base(&self) -> u64 {
        KERNEL_STACKS_START + self.slot * KERNEL_STACK_SLOT_SIZE
    }

    /// Lowest usable address, right above the guard page.
    pub fn bottom(&self) -> VirtAddr {
        VirtAddr::new(self.slot_base() + PAGE_SIZE)
    }

    /// Address one past the highest byte; the initial stack pointer.
    pub fn top(&self) -> VirtAddr {
        VirtAddr::new(self.slot_base() + PAGE_SIZE + STACK_SIZE)
    }
}

impl Drop for KernelStack {
    fn drop(&mut self) {
        let mut space = AddressSpace::current();
        let mut page = self.bottom();
        while page < self.top() {
            if let Ok(frame) = space.unmap(page) {
                frame::free(frame, 1);
            }
            page = VirtAddr::new(page.as_u64() + PAGE_SIZE);
        }
        SLOTS.lock().released.push(self.slot);
    }
}

crate::ktest!(
    fn stacks_have_a_guard_page() {
        let stack = KernelStack::new().unwrap();
        let space = AddressSpace::current();
        let guard = VirtAddr::new(stack.bottom().as_u64() - PAGE_SIZE);
        assert!(space.translate(guard).is_none());
        assert!(space.translate(stack.bottom()).is_some());
        let last = VirtAddr::new(stack.top().as_u64() - PAGE_SIZE);
        assert!(space.translate(last).is_some());

        let free_before = frame::stats().free;
        drop(stack);
        assert_eq!(
            frame::stats().free,
            free_before + (STACK_SIZE / PAGE_SIZE) as usize
        );
    }
);
