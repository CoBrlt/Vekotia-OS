//! In-kernel test harness.
//!
//! Tests are declared anywhere in the kernel with [`ktest!`](crate::ktest).
//! Each declaration places a [`KTest`] descriptor in the `.ktest` linker
//! section; with the `ktest` feature enabled, the kernel runs them all after
//! booting and reports the outcome to QEMU through `isa-debug-exit`. A
//! failing test panics, and the panic handler reports the failure.
//!
//! Without the feature, test functions and descriptors are not compiled.

/// A registered kernel test.
#[cfg(feature = "ktest")]
#[derive(Debug)]
#[repr(C)]
pub struct KTest {
    /// Fully qualified test name.
    pub name: &'static str,
    /// Test body; panics on failure.
    pub func: fn(),
}

/// Declares a kernel test.
///
/// ```ignore
/// ktest!(fn addition_works() {
///     assert_eq!(1 + 1, 2);
/// });
/// ```
#[macro_export]
macro_rules! ktest {
    (fn $name:ident() $body:block) => {
        #[cfg(feature = "ktest")]
        const _: () = {
            fn $name() $body

            #[used]
            #[unsafe(link_section = ".ktest")]
            static TEST: $crate::ktest::KTest = $crate::ktest::KTest {
                name: concat!(module_path!(), "::", stringify!($name)),
                func: $name,
            };
        };
    };
}

/// Returns every registered test.
#[cfg(feature = "ktest")]
fn tests() -> &'static [KTest] {
    unsafe extern "C" {
        static __ktest_start: u8;
        static __ktest_end: u8;
    }
    // SAFETY: the linker script delimits the `.ktest` section with these
    // symbols, and the section only contains `KTest` descriptors.
    unsafe {
        let start = (&raw const __ktest_start).cast::<KTest>();
        let end = (&raw const __ktest_end).cast::<KTest>();
        let len = (end as usize - start as usize) / core::mem::size_of::<KTest>();
        core::slice::from_raw_parts(start, len)
    }
}

/// Runs all tests and exits QEMU.
#[cfg(feature = "ktest")]
pub fn run_all() -> ! {
    use crate::arch::qemu::{ExitCode, exit};

    let tests = tests();
    crate::kprintln!("\nrunning {} kernel tests", tests.len());
    for test in tests {
        crate::kprint!(
            "test {} ... ",
            test.name
                .strip_prefix("vekotia_kernel::")
                .unwrap_or(test.name)
        );
        (test.func)();
        crate::kprintln!("ok");
    }
    crate::kprintln!("\nktest result: ok. {} passed", tests.len());
    exit(ExitCode::Success)
}
