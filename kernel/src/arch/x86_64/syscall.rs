//! `syscall` instruction entry and transitions to user mode.
//!
//! `syscall` does not switch stacks: the entry code saves the user stack
//! pointer and loads the kernel stack of the running thread, published by
//! the scheduler through [`set_kernel_stack`]. A single CPU is supported,
//! so both are plain globals; per-CPU data will replace them with SMP.

use core::arch::{asm, global_asm};

use super::gdt;
use super::msr;

/// `IA32_EFER`.
const IA32_EFER: u32 = 0xc000_0080;
/// `IA32_STAR`: segment selectors for `syscall` and `sysret`.
const IA32_STAR: u32 = 0xc000_0081;
/// `IA32_LSTAR`: 64-bit `syscall` entry point.
const IA32_LSTAR: u32 = 0xc000_0082;
/// `IA32_FMASK`: RFLAGS bits cleared on `syscall`.
const IA32_FMASK: u32 = 0xc000_0084;

/// `EFER.SCE`: enables `syscall`/`sysret`.
const EFER_SCE: u64 = 1 << 0;

/// RFLAGS bits.
const RFLAGS_IF: u64 = 1 << 9;
const RFLAGS_TF: u64 = 1 << 8;
const RFLAGS_DF: u64 = 1 << 10;
const RFLAGS_AC: u64 = 1 << 18;
/// Bit 1 of RFLAGS is reserved and always set.
const RFLAGS_RESERVED: u64 = 1 << 1;

/// Top of the kernel stack of the running thread, loaded on `syscall`.
#[unsafe(no_mangle)]
static mut SYSCALL_KERNEL_RSP: u64 = 0;

/// User stack pointer, saved for the few instructions before it is pushed
/// on the kernel stack.
#[unsafe(no_mangle)]
static mut SYSCALL_USER_RSP: u64 = 0;

/// Registers saved by the `syscall` entry, from the lowest address.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct SyscallFrame {
    pub r9: u64,
    pub r8: u64,
    pub r10: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    /// System call number on entry, error code on return.
    pub rax: u64,
    /// User instruction pointer (saved in `rcx` by the CPU).
    pub rip: u64,
    /// User flags (saved in `r11` by the CPU).
    pub rflags: u64,
    /// User stack pointer.
    pub rsp: u64,
}

global_asm!(
    r#"
    .section .text.syscall, "ax"
    .global syscall_entry
syscall_entry:
    mov [rip + SYSCALL_USER_RSP], rsp
    mov rsp, [rip + SYSCALL_KERNEL_RSP]
    push qword ptr [rip + SYSCALL_USER_RSP]
    push r11
    push rcx
    push rax
    push rdi
    push rsi
    push rdx
    push r10
    push r8
    push r9
    // Ten quad words keep the 16-byte alignment of the stack top.
    mov rdi, rsp
    cld
    call {dispatch}
    pop r9
    pop r8
    pop r10
    pop rdx
    pop rsi
    pop rdi
    pop rax
    pop rcx
    pop r11
    // The handler may have enabled interrupts: mask them before running on
    // the user stack. `sysret` restores the user flags from r11.
    cli
    pop rsp
    sysretq
"#,
    dispatch = sym syscall_dispatch,
);

unsafe extern "C" {
    fn syscall_entry();
}

extern "sysv64" fn syscall_dispatch(frame: &mut SyscallFrame) {
    super::interrupts::enable();
    let args = [frame.rdi, frame.rsi, frame.rdx, frame.r10, frame.r8];
    let (error, value) = match crate::syscall::handle(frame.rax, args) {
        Ok(value) => (0, value),
        Err(error) => (error as u64, 0),
    };
    frame.rax = error;
    frame.rdx = value;
    crate::process::before_user_return();
    super::interrupts::disable();
}

/// Enables the `syscall` instruction.
pub fn init() {
    let star = u64::from(gdt::KERNEL_CODE) << 32
        // `sysret` loads SS from this base + 8 and CS from base + 16.
        | u64::from(gdt::USER_DATA - 8) << 48;
    // SAFETY: these MSRs exist on every x86_64 CPU; the selectors match
    // the GDT layout and the entry point handles every system call.
    unsafe {
        msr::write(IA32_STAR, star);
        msr::write(IA32_LSTAR, syscall_entry as *const () as u64);
        msr::write(IA32_FMASK, RFLAGS_IF | RFLAGS_TF | RFLAGS_DF | RFLAGS_AC);
        msr::write(IA32_EFER, msr::read(IA32_EFER) | EFER_SCE);
    }
}

/// Publishes the kernel stack of the thread about to run: used on
/// `syscall` and, through the TSS, on interrupts from user mode.
pub fn set_kernel_stack(top: u64) {
    // SAFETY: only written by the scheduler with interrupts disabled, and
    // only read by `syscall_entry` on the same CPU.
    unsafe { SYSCALL_KERNEL_RSP = top };
    gdt::set_interrupt_stack(top);
}

/// Returns `true` if `frame_cs`, the code segment saved in an interrupt
/// frame, belongs to user mode.
pub fn is_user_segment(frame_cs: u64) -> bool {
    frame_cs & 3 == 3
}

/// Leaves the kernel for user mode, at `entry` with stack pointer `stack`
/// and interrupts enabled. Every other register is zeroed so that no
/// kernel data leaks.
///
/// # Safety
///
/// The active address space must map `entry` and `stack` as user memory,
/// and the kernel stack of this thread must have been published with
/// [`set_kernel_stack`].
pub unsafe fn enter_user(entry: u64, stack: u64) -> ! {
    super::interrupts::disable();
    // SAFETY: guaranteed by the caller; `iretq` switches to ring 3 with the
    // user selectors of the GDT.
    unsafe {
        asm!(
            "push {ss}",
            "push {stack}",
            "push {rflags}",
            "push {cs}",
            "push {entry}",
            "xor eax, eax",
            "xor ebx, ebx",
            "xor ecx, ecx",
            "xor edx, edx",
            "xor esi, esi",
            "xor edi, edi",
            "xor ebp, ebp",
            "xor r8d, r8d",
            "xor r9d, r9d",
            "xor r10d, r10d",
            "xor r11d, r11d",
            "xor r12d, r12d",
            "xor r13d, r13d",
            "xor r14d, r14d",
            "xor r15d, r15d",
            "iretq",
            ss = in(reg) u64::from(gdt::USER_DATA),
            stack = in(reg) stack,
            rflags = in(reg) RFLAGS_IF | RFLAGS_RESERVED,
            cs = in(reg) u64::from(gdt::USER_CODE),
            entry = in(reg) entry,
            options(noreturn),
        )
    }
}
