//! First user process: the service manager.
//!
//! Started by the kernel with a handle to every I/O port, init reads the
//! service manifest `services.conf` from the initrd, then starts each
//! service once the services it requires are ready, restarts them
//! according to their policy, answers status requests, and stops them all
//! in reverse order when a shutdown is requested. See the `service`
//! module of `vekotia-rt` for the protocol.

#![no_std]
#![no_main]

extern crate alloc;

mod manager;

use vekotia_manifest::Manifest;
use vekotia_rt::io::IoPorts;
use vekotia_rt::{log, process};

use manager::Manager;

/// Name of the manifest in the initrd.
const MANIFEST: &str = "services.conf";

vekotia_rt::entry!(main);

fn main() {
    let ports = IoPorts::from_handle(0);
    let manifest = match load_manifest() {
        Ok(manifest) => manifest,
        Err(error) => {
            log!("cannot load {MANIFEST}: {error}");
            let _ = process::shutdown(false);
            return;
        }
    };
    log!(
        "{} services declared in {MANIFEST}",
        manifest.services.len()
    );
    match Manager::new(manifest, ports) {
        Ok(mut manager) => manager.run(),
        Err(error) => {
            log!("cannot prepare the services: {error}");
            let _ = process::shutdown(false);
        }
    }
}

fn load_manifest() -> Result<Manifest, alloc::string::String> {
    use alloc::string::ToString;

    let data = process::read_module(MANIFEST).map_err(|e| e.to_string())?;
    let text = core::str::from_utf8(&data).map_err(|e| e.to_string())?;
    Manifest::parse(text).map_err(|e| e.to_string())
}
