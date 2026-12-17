extern crate std;

use std::vec::Vec;

use super::*;

/// A heap over a leaked, suitably aligned buffer.
fn heap(size: usize) -> (FreeListHeap, usize) {
    let buffer: &'static mut [u128] = Vec::leak(std::vec![0u128; size / 16]);
    let start = buffer.as_mut_ptr() as usize;
    let mut heap = FreeListHeap::new();
    // SAFETY: the leaked buffer is owned by the heap from now on.
    unsafe { heap.add_region(start, size) };
    (heap, start)
}

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).unwrap()
}

#[test]
fn allocations_are_aligned_and_disjoint() {
    let (mut heap, start) = heap(64 * 1024);
    let mut blocks = Vec::new();
    for (i, align) in [1, 8, 16, 64, 256, 4096]
        .into_iter()
        .cycle()
        .take(30)
        .enumerate()
    {
        let l = layout(i * 7 + 1, align);
        let p = heap.allocate(l).expect("enough memory").as_ptr() as usize;
        assert_eq!(p % align, 0);
        assert!(p >= start && p + l.size() <= start + 64 * 1024);
        blocks.push((p, l));
    }
    blocks.sort_by_key(|b| b.0);
    for pair in blocks.windows(2) {
        assert!(pair[0].0 + pair[0].1.size() <= pair[1].0, "blocks overlap");
    }
}

#[test]
fn freeing_everything_restores_one_block() {
    let (mut heap, _) = heap(16 * 1024);
    let total = heap.free_bytes();
    let blocks: Vec<_> = (1..40)
        .map(|n| (heap.allocate(layout(n * 13, 16)).unwrap(), n))
        .collect();
    assert!(heap.free_bytes() < total);
    // Free in an interleaved order to exercise merging on both sides.
    for (ptr, n) in blocks
        .iter()
        .step_by(2)
        .chain(blocks.iter().skip(1).step_by(2))
    {
        // SAFETY: allocated above with this layout.
        unsafe { heap.deallocate(*ptr, layout(n * 13, 16)) };
    }
    assert_eq!(heap.free_bytes(), total);
    // A single block spanning everything is available again.
    assert!(heap.allocate(layout(total, 16)).is_some());
}

#[test]
fn exhaustion_is_reported() {
    let (mut heap, _) = heap(4096);
    assert!(heap.allocate(layout(8192, 16)).is_none());
    let a = heap.allocate(layout(4096, 16)).unwrap();
    assert!(heap.allocate(layout(1, 1)).is_none());
    // SAFETY: allocated above.
    unsafe { heap.deallocate(a, layout(4096, 16)) };
    assert!(heap.allocate(layout(1, 1)).is_some());
}

#[test]
fn regions_can_be_added_later() {
    let (mut heap, _) = heap(1024);
    assert!(heap.allocate(layout(2048, 16)).is_none());
    let extra: &'static mut [u128] =
        Vec::leak(std::vec![0u128; FreeListHeap::growth_for(layout(2048, 16)) / 16]);
    // SAFETY: the leaked buffer is handed over to the heap.
    unsafe { heap.add_region(extra.as_mut_ptr() as usize, extra.len() * 16) };
    assert!(heap.allocate(layout(2048, 16)).is_some());
}

#[test]
fn random_workload_keeps_accounting_exact() {
    let (mut heap, _) = heap(256 * 1024);
    let total = heap.free_bytes();
    let mut live: Vec<(NonNull<u8>, Layout, u8)> = Vec::new();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..5000 {
        if live.len() < 100 && next() % 3 != 0 {
            let l = layout((next() % 2000 + 1) as usize, 1 << (next() % 8));
            if let Some(p) = heap.allocate(l) {
                let tag = next() as u8;
                // SAFETY: freshly allocated block of `l.size()` bytes.
                unsafe { p.as_ptr().write_bytes(tag, l.size()) };
                live.push((p, l, tag));
            }
        } else if !live.is_empty() {
            let (p, l, tag) = live.swap_remove((next() as usize) % live.len());
            // SAFETY: live block written above; nobody else wrote it.
            let intact = unsafe { std::slice::from_raw_parts(p.as_ptr(), l.size()) };
            assert!(intact.iter().all(|&b| b == tag), "block was overwritten");
            // SAFETY: allocated with `l`.
            unsafe { heap.deallocate(p, l) };
        }
    }
    for (p, l, _) in live {
        // SAFETY: allocated with `l`.
        unsafe { heap.deallocate(p, l) };
    }
    assert_eq!(heap.free_bytes(), total);
}
