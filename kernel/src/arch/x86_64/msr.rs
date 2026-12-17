//! Model-specific registers.

use core::arch::asm;

/// `IA32_APIC_BASE`.
pub const IA32_APIC_BASE: u32 = 0x1b;

/// Reads a model-specific register.
///
/// # Safety
///
/// `msr` must exist on this CPU, otherwise a #GP is raised.
pub unsafe fn read(msr: u32) -> u64 {
    let (low, high): (u32, u32);
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!("rdmsr", in("ecx") msr, out("eax") low, out("edx") high, options(nomem, nostack))
    };
    u64::from(high) << 32 | u64::from(low)
}

/// Writes a model-specific register.
///
/// # Safety
///
/// `msr` must exist on this CPU and `value` must be valid for it; MSRs
/// control fundamental processor behaviour.
pub unsafe fn write(msr: u32, value: u64) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        asm!(
            "wrmsr",
            in("ecx") msr,
            in("eax") value as u32,
            in("edx") (value >> 32) as u32,
            options(nostack),
        )
    };
}
