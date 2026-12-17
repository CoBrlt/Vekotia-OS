//! Process tests, with small user programs written in assembly.

use alloc::vec::Vec;
use core::arch::global_asm;

use vekotia_abi::{ExitStatus, USER_IMAGE_BASE};

use super::*;

global_asm!(
    r#"
    .section .rodata.user_programs, "a"

    .global user_exit_42, user_exit_42_end
user_exit_42:
    mov edi, 42
    xor eax, eax
    syscall
    ud2
user_exit_42_end:

    .global user_invalid_opcode, user_invalid_opcode_end
user_invalid_opcode:
    ud2
user_invalid_opcode_end:

    .global user_read_kernel, user_read_kernel_end
user_read_kernel:
    movabs rax, 0xffffffff80000000
    mov rax, qword ptr [rax]
    ud2
user_read_kernel_end:

    .global user_privileged, user_privileged_end
user_privileged:
    cli
    ud2
user_privileged_end:

    .global user_spin, user_spin_end
user_spin:
    jmp user_spin
user_spin_end:

    .global user_heap, user_heap_end
user_heap:
    mov eax, 16
    mov edi, 4096
    syscall
    test rax, rax
    jnz 1f
    mov qword ptr [rdx], 7
    mov rdi, qword ptr [rdx]
    xor eax, eax
    syscall
1:  ud2
user_heap_end:

    .global user_syscalls, user_syscalls_end
user_syscalls:
    // A bad pointer is reported, not fatal.
    mov eax, 3
    mov edi, 0xdead0000
    mov esi, 10
    syscall
    cmp rax, 3
    jne 1f
    // A valid line is logged.
    mov eax, 3
    lea rdi, [rip + 2f]
    mov esi, 20
    syscall
    test rax, rax
    jnz 1f
    // Unknown system calls fail cleanly.
    mov eax, 1000
    syscall
    cmp rax, 1
    jne 1f
    mov eax, 4
    syscall
    mov rdi, rdx
    xor eax, eax
    syscall
1:  ud2
2:  .ascii "hello from user mode"
user_syscalls_end:
"#
);

macro_rules! program {
    ($name:ident) => {{
        unsafe extern "C" {
            static $name: u8;
        }
        let start = &raw const $name;
        // The end label is the name followed by `_end`.
        let end = {
            unsafe extern "C" {
                #[link_name = concat!(stringify!($name), "_end")]
                static END: u8;
            }
            &raw const END
        };
        // SAFETY: both labels delimit the same block of `.rodata`.
        unsafe { core::slice::from_raw_parts(start, end as usize - start as usize) }
    }};
}

/// Wraps position-independent machine code in a minimal ELF executable:
/// one read-and-execute segment holding the headers and the code.
fn tiny_elf(code: &[u8]) -> Vec<u8> {
    const HEADERS: u64 = 64 + 56;
    let size = HEADERS + code.len() as u64;
    let mut elf = Vec::new();
    elf.extend_from_slice(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");
    elf.extend_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    elf.extend_from_slice(&62u16.to_le_bytes()); // EM_X86_64
    elf.extend_from_slice(&1u32.to_le_bytes());
    elf.extend_from_slice(&(USER_IMAGE_BASE + HEADERS).to_le_bytes()); // entry
    elf.extend_from_slice(&64u64.to_le_bytes()); // program headers
    elf.extend_from_slice(&0u64.to_le_bytes()); // section headers
    elf.extend_from_slice(&0u32.to_le_bytes());
    for half in [64u16, 56, 1, 64, 0, 0] {
        elf.extend_from_slice(&half.to_le_bytes());
    }
    elf.extend_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    elf.extend_from_slice(&5u32.to_le_bytes()); // PF_R | PF_X
    for word in [0, USER_IMAGE_BASE, USER_IMAGE_BASE, size, size, 0x1000] {
        elf.extend_from_slice(&word.to_le_bytes());
    }
    elf.extend_from_slice(code);
    elf
}

fn run(code: &[u8]) -> ExitStatus {
    spawn("test", &tiny_elf(code), Vec::new(), None)
        .unwrap()
        .wait()
}

crate::ktest!(
    fn user_program_exits_with_its_code() {
        assert_eq!(run(program!(user_exit_42)), ExitStatus::Exited(42));
    }
);

crate::ktest!(
    fn user_faults_end_the_process_only() {
        assert_eq!(run(program!(user_invalid_opcode)), ExitStatus::Faulted(6));
        assert_eq!(run(program!(user_read_kernel)), ExitStatus::Faulted(14));
        assert_eq!(run(program!(user_privileged)), ExitStatus::Faulted(13));
    }
);

crate::ktest!(
    fn system_calls_validate_their_arguments() {
        let start = crate::time::uptime_ms();
        let ExitStatus::Exited(uptime) = run(program!(user_syscalls)) else {
            panic!("the program failed");
        };
        assert!(uptime >= start);
        assert_eq!(run(program!(user_heap)), ExitStatus::Exited(7));
    }
);

crate::ktest!(
    fn spinning_process_is_preempted_and_killed() {
        let process = spawn("spinner", &tiny_elf(program!(user_spin)), Vec::new(), None).unwrap();
        task::sleep_ms(30);
        assert_eq!(process.status(), None, "kernel threads still run");
        assert!(list().iter().any(|p| p.id() == process.id()));
        process.kill();
        assert_eq!(process.wait(), ExitStatus::Killed);
        assert!(list().iter().all(|p| p.id() != process.id()));
    }
);

crate::ktest!(
    fn processes_release_their_memory() {
        let image = tiny_elf(program!(user_heap));
        // Warm up: the kernel heap may grow on first use.
        spawn("warm-up", &image, Vec::new(), None).unwrap().wait();
        task::sleep_ms(20);
        let before = crate::mm::frame::stats().free;
        for _ in 0..8 {
            assert_eq!(
                spawn("heap", &image, Vec::new(), None).unwrap().wait(),
                ExitStatus::Exited(7)
            );
        }
        task::sleep_ms(20);
        assert_eq!(crate::mm::frame::stats().free, before);
    }
);

crate::ktest!(
    fn invalid_executables_are_rejected() {
        assert_eq!(
            spawn("bad", b"not an elf", Vec::new(), None).unwrap_err(),
            Error::BadExecutable
        );
        let mut elf = tiny_elf(program!(user_exit_42));
        // Move the entry point into the kernel half.
        elf[24..32].copy_from_slice(&0xffff_ffff_8000_0000u64.to_le_bytes());
        assert_eq!(
            spawn("bad", &elf, Vec::new(), None).unwrap_err(),
            Error::BadExecutable
        );
    }
);

global_asm!(
    r#"
    .section .rodata.user_programs, "a"

    // Receives a message on handle 0, increments its first word and sends
    // it back through handle 1.
    .global user_echo, user_echo_end
user_echo:
    sub rsp, 64
    mov eax, 7
    xor edi, edi
    mov rsi, rsp
    mov rdx, -1
    syscall
    test rax, rax
    jnz 1f
    add qword ptr [rsp + 16], 1
    mov eax, 6
    mov edi, 1
    mov rsi, rsp
    syscall
    test rax, rax
    jnz 1f
    xor edi, edi
    xor eax, eax
    syscall
1:  ud2
user_echo_end:

    // Blocks forever receiving on handle 0.
    .global user_wait, user_wait_end
user_wait:
    sub rsp, 64
    mov eax, 7
    xor edi, edi
    mov rsi, rsp
    mov rdx, -1
    syscall
    ud2
user_wait_end:

    // Narrows handle 0 (every port) to COM1, then uses its scratch
    // register. Exits with the value read back.
    .global user_ports, user_ports_end
user_ports:
    mov eax, 14
    xor edi, edi
    mov esi, 0x3f8
    mov edx, 8
    syscall
    test rax, rax
    jnz 1f
    mov r12, rdx
    mov eax, 13
    mov rdi, r12
    mov esi, 0x3ff
    mov edx, 1
    mov r10d, 0x5a
    syscall
    test rax, rax
    jnz 1f
    mov eax, 12
    mov rdi, r12
    mov esi, 0x3ff
    mov edx, 1
    syscall
    test rax, rax
    jnz 1f
    mov rbx, rdx
    // Ports outside the grant are refused.
    mov eax, 12
    mov rdi, r12
    mov esi, 0x60
    mov edx, 1
    syscall
    cmp rax, 6
    jne 1f
    mov rdi, rbx
    xor eax, eax
    syscall
1:  ud2
user_ports_end:

    // Badges a copy of sender handle 0 with 77, sends through it, closes
    // it, then exits with the error of a send through the closed handle.
    .global user_dup, user_dup_end
user_dup:
    mov eax, 8
    xor edi, edi
    mov esi, 77
    syscall
    test rax, rax
    jnz 1f
    mov rbx, rdx
    sub rsp, 64
    mov qword ptr [rsp], 3
    mov qword ptr [rsp + 8], 12345
    mov eax, 6
    mov rdi, rbx
    mov rsi, rsp
    syscall
    test rax, rax
    jnz 1f
    mov eax, 9
    mov rdi, rbx
    syscall
    test rax, rax
    jnz 1f
    mov eax, 6
    mov rdi, rbx
    mov rsi, rsp
    syscall
    mov rdi, rax
    xor eax, eax
    syscall
1:  ud2
user_dup_end:
"#
);

fn spawn_with(code: &[u8], handles: Vec<Object>) -> Arc<Process> {
    spawn("test", &tiny_elf(code), handles, None).unwrap()
}

crate::ktest!(
    fn processes_exchange_messages_through_handles() {
        let (request_tx, request_rx) = crate::ipc::channel(1);
        let (reply_tx, reply_rx) = crate::ipc::channel(1);
        let process = spawn_with(
            program!(user_echo),
            alloc::vec![
                Object::Receiver(Arc::new(request_rx)),
                Object::Sender {
                    sender: reply_tx,
                    badge: 5,
                },
            ],
        );
        assert_eq!(process.handles.lock().len(), 2);
        request_tx.send(Message::new(9).with(0, 41)).unwrap();
        let reply = reply_rx.recv().unwrap();
        assert_eq!((reply.label, reply.words[0]), (9, 42));
        assert_eq!(reply.badge, 5, "the kernel stamps the handle's badge");
        assert_eq!(process.wait(), ExitStatus::Exited(0));
        assert_eq!(process.handles.lock().len(), 0, "handles are released");
        assert!(reply_rx.recv().is_err(), "the reply channel is closed");
    }
);

crate::ktest!(
    fn exit_is_notified_with_the_badge() {
        let (tx, rx) = crate::ipc::channel(1);
        let process = spawn(
            "notified",
            &tiny_elf(program!(user_exit_42)),
            Vec::new(),
            Some((tx, 9)),
        )
        .unwrap();
        let message = rx.recv().unwrap();
        assert_eq!(message.label, vekotia_abi::label::PROCESS_EXITED);
        assert_eq!(message.badge, 9);
        assert_eq!(message.words[0], process.id().0);
        assert_eq!(
            ExitStatus::from_words([message.words[1], message.words[2]]),
            Some(ExitStatus::Exited(42))
        );
    }
);

crate::ktest!(
    fn blocked_process_can_be_killed() {
        let (tx, rx) = crate::ipc::channel(1);
        let process = spawn_with(
            program!(user_wait),
            alloc::vec![Object::Receiver(Arc::new(rx))],
        );
        task::sleep_ms(20);
        assert_eq!(process.status(), None);
        process.kill();
        assert_eq!(process.wait(), ExitStatus::Killed);
        assert!(matches!(
            tx.send(Message::new(0)),
            Err(crate::ipc::SendError::Disconnected(_))
        ));
    }
);

crate::ktest!(
    fn io_port_capabilities_are_enforced() {
        let process = spawn_with(program!(user_ports), alloc::vec![Object::ALL_IO_PORTS]);
        assert_eq!(process.wait(), ExitStatus::Exited(0x5a));
        // Without a capability, the grant fails: the program faults.
        assert_eq!(
            spawn_with(program!(user_ports), Vec::new()).wait(),
            ExitStatus::Faulted(6)
        );
    }
);

crate::ktest!(
    fn badged_duplicates_and_closed_handles() {
        let (tx, rx) = crate::ipc::channel(1);
        let process = spawn_with(
            program!(user_dup),
            alloc::vec![Object::Sender {
                sender: tx,
                badge: 0
            }],
        );
        let message = rx.recv().unwrap();
        assert_eq!(
            (message.label, message.badge),
            (3, 77),
            "the badge is not forgeable"
        );
        assert_eq!(process.wait(), ExitStatus::Exited(Error::BadHandle as u64));
    }
);
