//! First user process, started by the kernel.

#![no_std]
#![no_main]

vekotia_rt::entry!(main);

fn main() {
    vekotia_rt::log!("init started at {} ms", vekotia_rt::time::uptime_ms());
    loop {
        vekotia_rt::time::sleep_ms(1000);
    }
}
