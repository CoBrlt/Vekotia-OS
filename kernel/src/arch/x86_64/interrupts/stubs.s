/*
 * Interrupt entry stubs (AT&T syntax).
 *
 * One 16-byte stub per vector, starting at `interrupt_stubs`. Each stub
 * pushes a dummy error code when the CPU does not push one, then the vector
 * number, and jumps to the common entry, which saves the general purpose
 * registers and calls `interrupt_dispatch(&mut InterruptFrame)`.
 *
 * Stack layout seen by the dispatcher (low to high addresses):
 *   r15 ... rax | vector | error code | rip cs rflags rsp ss
 */

    .section .text.interrupts, "ax"
    .balign 16
    .global interrupt_stubs
interrupt_stubs:
    .set vector, 0
    .rept 256
    .balign 16
    .if (vector == 8) || ((vector >= 10) && (vector <= 14)) || (vector == 17) || (vector == 21) || (vector == 29) || (vector == 30)
    .else
    pushq $0
    .endif
    pushq $vector
    jmp interrupt_common
    .set vector, vector + 1
    .endr
    .global interrupt_stubs_end
interrupt_stubs_end:

interrupt_common:
    pushq %rax
    pushq %rbx
    pushq %rcx
    pushq %rdx
    pushq %rsi
    pushq %rdi
    pushq %rbp
    pushq %r8
    pushq %r9
    pushq %r10
    pushq %r11
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15
    /* The CPU aligned the stack before pushing its frame; 22 pushed quad
     * words keep it 16-byte aligned for the call. */
    movq %rsp, %rdi
    cld
    call interrupt_dispatch
    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %r11
    popq %r10
    popq %r9
    popq %r8
    popq %rbp
    popq %rdi
    popq %rsi
    popq %rdx
    popq %rcx
    popq %rbx
    popq %rax
    addq $16, %rsp
    iretq
