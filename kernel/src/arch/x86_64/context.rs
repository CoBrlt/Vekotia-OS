//! Kernel thread context switching.
//!
//! A suspended thread is fully described by its saved stack pointer: the
//! callee-saved registers and the resume address are on its stack. Caller-
//! saved registers need no saving because `switch` is an ordinary function
//! call for the compiler.

use core::arch::global_asm;

use crate::mm::VirtAddr;

global_asm!(
    r#"
    .section .text.context, "ax"
    .global context_switch
// context_switch(save: *mut u64 [rdi], load: u64 [rsi])
context_switch:
    push rbp
    push rbx
    push r12
    push r13
    push r14
    push r15
    mov [rdi], rsp
    mov rsp, rsi
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    ret

// First code run by a new thread: forwards the values prepared by
// `prepare_stack` in r12 and r13 to `thread_entry(r12, r13)`.
context_trampoline:
    mov rdi, r12
    mov rsi, r13
    call {entry}
    ud2
"#,
    entry = sym crate::task::thread_entry,
);

unsafe extern "sysv64" {
    fn context_switch(save: *mut u64, load: u64);
    fn context_trampoline();
}

/// Number of quad words `context_switch` keeps on a suspended stack.
const SAVED_WORDS: u64 = 7; // six registers and the return address

/// Prepares a fresh stack so that switching to it calls
/// `thread_entry(arg0, arg1)`. Returns the stack pointer to switch to.
///
/// # Safety
///
/// `top` must be the 16-byte aligned top of a mapped, unused stack.
pub unsafe fn prepare_stack(top: VirtAddr, arg0: u64, arg1: u64) -> u64 {
    // After popping the saved words, `rsp` must be 16-byte aligned for the
    // `call` in the trampoline: leave one padding slot below `top`.
    let rsp = top.as_u64() - 8 * (SAVED_WORDS + 2);
    let frame = rsp as *mut u64;
    // SAFETY: the words written lie within the stack.
    unsafe {
        frame.add(0).write(0); // r15
        frame.add(1).write(0); // r14
        frame.add(2).write(arg1); // r13
        frame.add(3).write(arg0); // r12
        frame.add(4).write(0); // rbx
        frame.add(5).write(0); // rbp
        frame.add(6).write(context_trampoline as *const () as u64);
        frame.add(7).write(0); // padding
    }
    rsp
}

/// Saves the current context into `*save` and resumes the context whose
/// stack pointer is `load`.
///
/// # Safety
///
/// Interrupts must be disabled. `load` must come from [`prepare_stack`] or
/// from an earlier `switch`, and its stack must still be mapped. `save` must
/// stay valid until this context is resumed.
pub unsafe fn switch(save: *mut u64, load: u64) {
    // SAFETY: guaranteed by the caller.
    unsafe { context_switch(save, load) };
}
