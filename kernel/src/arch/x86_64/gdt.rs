//! Global descriptor table and task state segment.
//!
//! In long mode segmentation is mostly disabled, but the CPU still needs:
//! - code and data descriptors for kernel and user mode;
//! - a TSS, which provides the kernel stack used when an interrupt arrives
//!   from user mode (`rsp0`) and the interrupt stack table (IST), used to
//!   handle faults such as double faults on a known-good stack.
//!
//! The layout is fixed so that `syscall`/`sysret` can be configured later:
//! user data must directly precede user code.
//!
//! Only the bootstrap processor is supported for now: the GDT and TSS are
//! single static instances.

use core::arch::asm;
use core::mem::size_of;

use crate::sync::SpinLock;

/// Kernel code segment selector.
pub const KERNEL_CODE: u16 = 0x08;
/// Kernel data segment selector.
pub const KERNEL_DATA: u16 = 0x10;
/// User data segment selector (RPL 3).
#[expect(dead_code, reason = "used once user mode is implemented")]
pub const USER_DATA: u16 = 0x18 | 3;
/// User code segment selector (RPL 3).
#[expect(dead_code, reason = "used once user mode is implemented")]
pub const USER_CODE: u16 = 0x20 | 3;
/// TSS selector.
pub const TSS: u16 = 0x28;

/// Interrupt stack table slot used for double faults.
pub const IST_DOUBLE_FAULT: u8 = 1;
/// Interrupt stack table slot used for non-maskable interrupts.
pub const IST_NMI: u8 = 2;

const IST_STACK_SIZE: usize = 16 * 1024;

/// 64-bit task state segment.
#[derive(Debug, Clone, Copy)]
#[repr(C, packed(4))]
pub struct TaskStateSegment {
    reserved0: u32,
    /// Stacks loaded on a privilege change to rings 0–2.
    pub rsp: [u64; 3],
    reserved1: u64,
    /// Interrupt stack table; slot `n` is `ist[n - 1]`.
    pub ist: [u64; 7],
    reserved2: u64,
    reserved3: u16,
    /// Offset of the I/O permission bitmap (none: past the end).
    pub iomap_base: u16,
}

impl TaskStateSegment {
    const fn new() -> Self {
        Self {
            reserved0: 0,
            rsp: [0; 3],
            reserved1: 0,
            ist: [0; 7],
            reserved2: 0,
            reserved3: 0,
            iomap_base: size_of::<Self>() as u16,
        }
    }
}

#[repr(C, align(16))]
struct Stack([u8; IST_STACK_SIZE]);

static mut DOUBLE_FAULT_STACK: Stack = Stack([0; IST_STACK_SIZE]);
static mut NMI_STACK: Stack = Stack([0; IST_STACK_SIZE]);

static TSS_INSTANCE: SpinLock<TaskStateSegment> = SpinLock::new(TaskStateSegment::new());

/// Segment descriptors. Entries 5 and 6 hold the 16-byte TSS descriptor,
/// filled in at runtime because it contains the TSS address.
static GDT: SpinLock<[u64; 7]> = SpinLock::new([
    0,
    descriptor(true, 0),  // kernel code
    descriptor(false, 0), // kernel data
    descriptor(false, 3), // user data
    descriptor(true, 3),  // user code
    0,
    0,
]);

/// Builds a flat long-mode code or data segment descriptor.
const fn descriptor(code: bool, dpl: u64) -> u64 {
    const ACCESSED: u64 = 1 << 40;
    const WRITABLE: u64 = 1 << 41; // readable for code segments
    const EXECUTABLE: u64 = 1 << 43;
    const CODE_OR_DATA: u64 = 1 << 44;
    const PRESENT: u64 = 1 << 47;
    const LONG_MODE: u64 = 1 << 53;
    const LIMIT_4G: u64 = 0xf << 48 | 0xffff | 1 << 55; // limit + granularity

    let mut desc = ACCESSED | WRITABLE | CODE_OR_DATA | PRESENT | LIMIT_4G | (dpl << 45);
    if code {
        desc |= EXECUTABLE | LONG_MODE;
    } else {
        desc |= 1 << 54; // default operand size, ignored in long mode
    }
    desc
}

/// Builds the two halves of an available 64-bit TSS descriptor.
fn tss_descriptor(base: u64) -> (u64, u64) {
    let limit = (size_of::<TaskStateSegment>() - 1) as u64;
    let low = (limit & 0xffff)
        | ((base & 0xff_ffff) << 16)
        | (0x9 << 40) // type: available 64-bit TSS
        | (1 << 47) // present
        | (((limit >> 16) & 0xf) << 48)
        | (((base >> 24) & 0xff) << 56);
    (low, base >> 32)
}

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

/// Installs the GDT and TSS and reloads every segment register.
pub fn init() {
    {
        let mut tss = TSS_INSTANCE.lock();
        tss.ist[usize::from(IST_DOUBLE_FAULT) - 1] = stack_top(&raw const DOUBLE_FAULT_STACK);
        tss.ist[usize::from(IST_NMI) - 1] = stack_top(&raw const NMI_STACK);
    }

    let mut gdt = GDT.lock();
    let (low, high) = tss_descriptor(TSS_INSTANCE.data_ptr() as u64);
    gdt[5] = low;
    gdt[6] = high;

    let pointer = DescriptorTablePointer {
        limit: (size_of::<[u64; 7]>() - 1) as u16,
        base: gdt.as_ptr() as u64,
    };

    // SAFETY: the GDT is static and valid; the selectors reference its
    // entries. CS is reloaded with a far return since `mov cs` is invalid.
    unsafe {
        asm!(
            "lgdt [{pointer}]",
            "push {code}",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            "mov ds, {data:x}",
            "mov es, {data:x}",
            "mov ss, {data:x}",
            "xor {tmp:e}, {tmp:e}",
            "mov fs, {tmp:x}",
            "mov gs, {tmp:x}",
            "ltr {tss:x}",
            pointer = in(reg) &raw const pointer,
            code = in(reg) u64::from(KERNEL_CODE),
            data = in(reg) KERNEL_DATA,
            tss = in(reg) TSS,
            tmp = out(reg) _,
        );
    }
}

fn stack_top(stack: *const Stack) -> u64 {
    stack as u64 + IST_STACK_SIZE as u64
}

/// Returns the current code segment selector.
#[cfg_attr(not(feature = "ktest"), allow(dead_code))]
pub fn code_selector() -> u16 {
    let cs: u16;
    // SAFETY: reading CS has no side effects.
    unsafe { asm!("mov {:x}, cs", out(reg) cs, options(nomem, nostack, preserves_flags)) };
    cs
}

crate::ktest!(
    fn kernel_runs_with_vekotia_gdt() {
        assert_eq!(code_selector(), KERNEL_CODE);
        let tr: u16;
        // SAFETY: reading the task register has no side effects.
        unsafe { asm!("str {:x}", out(reg) tr, options(nomem, nostack, preserves_flags)) };
        assert_eq!(tr, TSS);
    }
);

crate::ktest!(
    fn segment_descriptors_are_well_formed() {
        // Values produced by common long-mode kernels for the same segments.
        assert_eq!(descriptor(true, 0), 0x00af_9b00_0000_ffff);
        assert_eq!(descriptor(false, 0), 0x00cf_9300_0000_ffff);
        assert_eq!(descriptor(true, 3), 0x00af_fb00_0000_ffff);
        assert_eq!(descriptor(false, 3), 0x00cf_f300_0000_ffff);
    }
);
