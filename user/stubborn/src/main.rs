//! Test service: ignores stop requests, so that the service manager has
//! to kill it when the system stops.

#![no_std]
#![no_main]

use vekotia_rt::service::Service;
use vekotia_rt::time;

vekotia_rt::entry!(main);

fn main() {
    let service = Service::connect();
    let _ = service.ready();
    loop {
        time::sleep_ms(1000);
    }
}
