//! Interrupt descriptor table.

use core::arch::asm;
use core::mem::size_of;

use super::{STUB_SIZE, VECTOR_COUNT};
use crate::arch::x86_64::gdt;
use crate::sync::SpinLock;

/// A 16-byte interrupt gate descriptor.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
struct Gate {
    offset_low: u16,
    selector: u16,
    /// Bits 0–2: IST slot (0 = none).
    ist: u8,
    /// Type (0xE: interrupt gate), DPL and present bit.
    attributes: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl Gate {
    const MISSING: Self = Self {
        offset_low: 0,
        selector: 0,
        ist: 0,
        attributes: 0,
        offset_mid: 0,
        offset_high: 0,
        reserved: 0,
    };

    /// An interrupt gate (interrupts disabled on entry) to `handler`,
    /// callable from ring `dpl` with `int n`.
    fn new(handler: u64, ist: u8, dpl: u8) -> Self {
        const PRESENT: u8 = 1 << 7;
        const INTERRUPT_GATE: u8 = 0xe;
        Self {
            offset_low: handler as u16,
            selector: gdt::KERNEL_CODE,
            ist,
            attributes: PRESENT | (dpl << 5) | INTERRUPT_GATE,
            offset_mid: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }
}

static IDT: SpinLock<[Gate; VECTOR_COUNT]> = SpinLock::new([Gate::MISSING; VECTOR_COUNT]);

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

/// Fills the IDT with the entry stubs and loads it.
pub fn init() {
    unsafe extern "C" {
        static interrupt_stubs: u8;
    }
    let stubs = &raw const interrupt_stubs as u64;

    let mut idt = IDT.lock();
    for (vector, gate) in idt.iter_mut().enumerate() {
        let ist = match vector {
            2 => gdt::IST_NMI,
            8 => gdt::IST_DOUBLE_FAULT,
            _ => 0,
        };
        *gate = Gate::new(stubs + (vector * STUB_SIZE) as u64, ist, 0);
    }

    let pointer = DescriptorTablePointer {
        limit: (size_of::<[Gate; VECTOR_COUNT]>() - 1) as u16,
        base: idt.as_ptr() as u64,
    };
    // SAFETY: the IDT is static and every gate points to a valid stub.
    unsafe { asm!("lidt [{}]", in(reg) &raw const pointer, options(readonly, nostack)) };
}
