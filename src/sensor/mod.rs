//! Optional, demand-start CPU service. Standard users can ask for one reading.
//! No caller can pass a register, address, module or command to the helper.
mod client;
mod ipc;
mod reader;
mod service;

use reader::Reader;
pub use service::serve;
use std::time::{Duration, Instant};
use winreg::{
    RegKey,
    enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
};

pub const SERVICE_NAME: &str = "SeebergTempsCpu";
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}

/// Only a confirmed absence permits installation. An access error is never absence.
pub fn driver_installed() -> std::io::Result<bool> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    for (key, view) in [
        (r"SYSTEM\CurrentControlSet\Services\PawnIO", KEY_WOW64_64KEY),
        (
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
            KEY_WOW64_64KEY,
        ),
        (
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
            KEY_WOW64_32KEY,
        ),
    ] {
        match machine.open_subkey_with_flags(key, KEY_READ | view) {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Missing,
    NeedsHelper,
    Access,
    Service,
    Driver,
    Unsupported,
    Unavailable,
}

pub fn helper_installed() -> std::io::Result<bool> {
    client::installed()
}

/// Verify the installed service at the end of setup, even if the installer was
/// started as an administrator who could have accessed the driver directly.
pub fn check_helper() -> Result<f64, Fault> {
    client::read()
}

pub struct Sensor {
    direct: Option<Reader>,
    helper: Result<(), Fault>,
    retry: Option<Instant>,
    pub amd: bool,
}
impl Sensor {
    pub fn discover() -> Self {
        let direct = Reader::open().ok();
        let helper = if direct.is_some() {
            Ok(())
        } else {
            match client::installed() {
                Ok(true) => Ok(()),
                Ok(false) => match driver_installed() {
                    Ok(false) => Err(Fault::Missing),
                    Ok(true) => Err(Fault::NeedsHelper),
                    Err(_) => Err(Fault::Access),
                },
                Err(_) => Err(Fault::Access),
            }
        };
        Self {
            direct,
            helper,
            retry: None,
            amd: matches!(pawnio::detect_cpu_vendor(), pawnio::CpuVendor::Amd),
        }
    }
    pub fn sample(&mut self) -> Result<f64, Fault> {
        if let Some(reader) = &self.direct {
            return reader.sample();
        }
        self.helper?;
        if self
            .retry
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return Err(Fault::Service);
        }
        let result = client::read();
        self.retry = matches!(result, Err(Fault::Service | Fault::Access)).then(Instant::now);
        result
    }
}
