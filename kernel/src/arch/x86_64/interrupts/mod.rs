//! Interrupt descriptor table, entry stubs and dispatch.

mod exceptions;
mod idt;

use core::arch::global_asm;
use core::fmt;

use crate::sync::SpinLock;

pub use idt::init;

global_asm!(include_str!("stubs.s"), options(att_syntax));

/// Size of each entry stub in `stubs.s`.
const STUB_SIZE: usize = 16;

/// Number of interrupt vectors.
pub const VECTOR_COUNT: usize = 256;

/// First vector available for hardware and software interrupts; vectors
/// below are reserved for CPU exceptions.
pub const FIRST_IRQ_VECTOR: u8 = 32;

/// State saved on interrupt entry.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct InterruptFrame {
    /// General purpose registers, in the order the common entry pushes them.
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
    /// Interrupt vector.
    pub vector: u64,
    /// Error code pushed by the CPU, or 0.
    pub error_code: u64,
    /// Interrupted instruction pointer.
    pub rip: u64,
    /// Interrupted code segment.
    pub cs: u64,
    /// Interrupted flags.
    pub rflags: u64,
    /// Interrupted stack pointer.
    pub rsp: u64,
    /// Interrupted stack segment.
    pub ss: u64,
}

impl fmt::Debug for InterruptFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "vector {} error {:#x}", self.vector, self.error_code)?;
        writeln!(
            f,
            "rip {:#018x} cs {:#06x} rflags {:#010x}",
            self.rip, self.cs, self.rflags
        )?;
        writeln!(f, "rsp {:#018x} ss {:#06x}", self.rsp, self.ss)?;
        writeln!(
            f,
            "rax {:#018x} rbx {:#018x} rcx {:#018x}",
            self.rax, self.rbx, self.rcx
        )?;
        writeln!(
            f,
            "rdx {:#018x} rsi {:#018x} rdi {:#018x}",
            self.rdx, self.rsi, self.rdi
        )?;
        writeln!(
            f,
            "rbp {:#018x} r8  {:#018x} r9  {:#018x}",
            self.rbp, self.r8, self.r9
        )?;
        writeln!(
            f,
            "r10 {:#018x} r11 {:#018x} r12 {:#018x}",
            self.r10, self.r11, self.r12
        )?;
        write!(
            f,
            "r13 {:#018x} r14 {:#018x} r15 {:#018x}",
            self.r13, self.r14, self.r15
        )
    }
}

/// Handler of a hardware or software interrupt vector.
pub type Handler = fn(&mut InterruptFrame);

static HANDLERS: SpinLock<[Option<Handler>; VECTOR_COUNT]> = SpinLock::new([None; VECTOR_COUNT]);

/// Registers `handler` for `vector`, which must not be a CPU exception.
///
/// # Panics
///
/// Panics if the vector is reserved or already has a handler.
pub fn register(vector: u8, handler: Handler) {
    assert!(
        vector >= FIRST_IRQ_VECTOR,
        "vector {vector} is reserved for exceptions"
    );
    let mut handlers = HANDLERS.lock();
    assert!(
        handlers[usize::from(vector)].is_none(),
        "vector {vector} already has a handler"
    );
    handlers[usize::from(vector)] = Some(handler);
}

/// Removes the handler of `vector`.
pub fn unregister(vector: u8) {
    HANDLERS.lock()[usize::from(vector)] = None;
}

/// Called by the common entry stub for every interrupt.
#[unsafe(no_mangle)]
extern "sysv64" fn interrupt_dispatch(frame: &mut InterruptFrame) {
    let vector = frame.vector as usize;
    if vector < usize::from(FIRST_IRQ_VECTOR) {
        exceptions::handle(frame);
    } else {
        // Copy the handler out so that it runs without the table locked.
        let handler = HANDLERS.lock()[vector];
        match handler {
            Some(handler) => handler(frame),
            None => crate::warn!("unhandled interrupt vector {vector}"),
        }
    }
    if super::syscall::is_user_segment(frame.cs) {
        crate::process::before_user_return();
    }
}

/// Enables maskable interrupts on the current CPU.
pub fn enable() {
    // SAFETY: the IDT is installed before interrupts are enabled.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) };
}

/// Disables maskable interrupts on the current CPU.
pub fn disable() {
    // SAFETY: masking interrupts has no memory-safety implications.
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) };
}

/// Returns `true` if maskable interrupts are enabled on the current CPU.
pub fn are_enabled() -> bool {
    let rflags: u64;
    // SAFETY: reading RFLAGS has no side effects.
    unsafe {
        core::arch::asm!("pushfq", "pop {}", out(reg) rflags, options(nomem, preserves_flags))
    };
    rflags & (1 << 9) != 0
}

/// Runs `f` with interrupts disabled, restoring the previous state after.
///
/// Locks that interrupt handlers may also take must only be held inside
/// such a section, otherwise a handler could spin forever on a lock held by
/// the code it interrupted.
pub fn without_interrupts<R>(f: impl FnOnce() -> R) -> R {
    let were_enabled = are_enabled();
    if were_enabled {
        disable();
    }
    let result = f();
    if were_enabled {
        enable();
    }
    result
}

crate::ktest!(
    fn entry_stubs_fit_their_slots() {
        unsafe extern "C" {
            static interrupt_stubs: u8;
            static interrupt_stubs_end: u8;
        }
        let start = &raw const interrupt_stubs as usize;
        let end = &raw const interrupt_stubs_end as usize;
        assert_eq!(start % STUB_SIZE, 0);
        assert!(end - start <= VECTOR_COUNT * STUB_SIZE);
        assert!(end - start > (VECTOR_COUNT - 1) * STUB_SIZE);
    }
);

crate::ktest!(
    fn breakpoint_exception_returns() {
        let before = exceptions::breakpoint_count();
        // SAFETY: `int3` is handled by the breakpoint handler, which returns.
        unsafe { core::arch::asm!("int3", options(nomem, nostack)) };
        assert_eq!(exceptions::breakpoint_count(), before + 1);
    }
);

crate::ktest!(
    fn software_interrupt_reaches_registered_handler() {
        use core::sync::atomic::{AtomicU64, Ordering};
        static SEEN: AtomicU64 = AtomicU64::new(0);

        const VECTOR: u8 = 0x80;
        register(VECTOR, |frame| {
            SEEN.store(frame.rax, Ordering::Relaxed);
            frame.rax = 0x1234;
        });
        let result: u64;
        // SAFETY: the vector has a handler that only modifies `rax`.
        unsafe {
            core::arch::asm!("int 0x80", inout("rax") 0xabcd_u64 => result, options(nostack))
        };
        unregister(VECTOR);

        assert_eq!(
            SEEN.load(Ordering::Relaxed),
            0xabcd,
            "handler sees the caller's registers"
        );
        assert_eq!(result, 0x1234, "handler can modify the caller's registers");
    }
);
