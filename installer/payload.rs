//! Both assets are read from this executable. There is no runtime download,
//! environment override, adjacent executable lookup, or unsigned driver choice.
use crate::plan::{Failure, Result};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};
use windows_sys::{
    Win32::{
        Foundation::INVALID_HANDLE_VALUE, Security::WinTrust::*,
        Storage::FileSystem::FILE_SHARE_READ, System::Com::CoCreateGuid,
    },
    core::GUID,
};

#[cfg(all(not(embedded_setup), not(debug_assertions), not(test)))]
compile_error!("Build the installer with scripts/setup.ps1 to embed its verified payload.");

const DRIVER_HASH: &str = "1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032";
#[cfg(embedded_setup)]
const DRIVER: &[u8] = include_bytes!(env!("SEEBERG_PAWNIO"));
#[cfg(embedded_setup)]
const MSI: &[u8] = include_bytes!(env!("SEEBERG_MSI"));
#[cfg(embedded_setup)]
const MSI_HASH: &str = env!("SEEBERG_MSI_SHA256");
#[cfg(not(embedded_setup))]
const DRIVER: &[u8] = &[];
#[cfg(not(embedded_setup))]
const MSI: &[u8] = &[];
#[cfg(not(embedded_setup))]
const MSI_HASH: &str = "";

pub fn verified() -> bool {
    verify_bytes(MSI, DRIVER)
}
fn verify_bytes(msi: &[u8], driver: &[u8]) -> bool {
    msi.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])
        && pawnio::verify_sha256(msi, MSI_HASH).is_ok()
        && driver.len() == 3410960
        && driver.starts_with(b"MZ")
        && pawnio::verify_sha256(driver, DRIVER_HASH).is_ok()
}

fn trusted_signature(path: &Path, file: &File) -> bool {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: file.as_raw_handle(),
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        // Exact vendor bytes are pinned separately. Windows evaluates the embedded
        // signature with local trust data and no network access or UI.
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    // SAFETY: File, path and state outlive both synchronous WinTrust calls.
    unsafe {
        let result = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut action, (&raw mut data).cast());
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(INVALID_HANDLE_VALUE, &mut action, (&raw mut data).cast());
        result == 0
    }
}

pub struct Stage {
    root: PathBuf,
    pub msi: PathBuf,
    pub driver: PathBuf,
    locks: Vec<File>,
}
impl Stage {
    pub fn new(parent: &Path, need_driver: bool) -> Result<Self> {
        if !verified() {
            return Err(Failure::Integrity);
        }
        let mut guid = GUID::from_u128(0);
        if unsafe { CoCreateGuid(&mut guid) } < 0 {
            return Err(Failure::Location);
        }
        let root = parent.join(format!(
            ".SeebergTemps-{:08x}{:04x}{:04x}{:016x}",
            guid.data1,
            guid.data2,
            guid.data3,
            u64::from_be_bytes(guid.data4)
        ));
        // Production caller passes the system Program Files directory. Never stage
        // privileged payloads under a path chosen by a non-elevated user.
        fs::create_dir(&root).map_err(|_| Failure::Location)?;
        let mut s = Self {
            msi: root.join("Temps.msi"),
            driver: root.join("PawnIO_setup.exe"),
            root,
            locks: Vec::new(),
        };
        s.locks.push(stage_file(&s.msi, MSI)?);
        if need_driver {
            let driver = stage_file(&s.driver, DRIVER)?;
            if !trusted_signature(&s.driver, &driver) {
                return Err(Failure::Integrity);
            }
            s.locks.push(driver);
        }
        Ok(s)
    }
}
fn stage_file(file: &Path, bytes: &[u8]) -> Result<File> {
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(file)
        .map_err(|_| Failure::Location)?;
    output
        .write_all(bytes)
        .and_then(|_| output.sync_all())
        .map_err(|_| Failure::Location)?;
    drop(output);
    // Keep an open read-only, deny-write/deny-delete handle until both installers exit.
    let mut locked = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(file)
        .map_err(|_| Failure::Location)?;
    let mut copy = Vec::with_capacity(bytes.len());
    (&mut locked)
        .take(bytes.len() as u64 + 1)
        .read_to_end(&mut copy)
        .map_err(|_| Failure::Location)?;
    if bytes != copy {
        return Err(Failure::Integrity);
    }
    std::io::Seek::rewind(&mut locked).map_err(|_| Failure::Location)?;
    Ok(locked)
}
impl Drop for Stage {
    fn drop(&mut self) {
        self.locks.clear();
        // These are the only two names created by Stage. No recursive deletion.
        let _ = fs::remove_file(&self.driver);
        let _ = fs::remove_file(&self.msi);
        let _ = fs::remove_dir(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(embedded_setup)]
    #[test]
    fn modified_payloads_fail_before_launch() {
        let mut msi = MSI.to_vec();
        let mut driver = DRIVER.to_vec();
        assert!(verify_bytes(&msi, &driver));
        msi[128] ^= 1;
        assert!(!verify_bytes(&msi, &driver));
        driver[256] ^= 1;
        assert!(!verify_bytes(MSI, &driver));
        assert!(!verify_bytes(&MSI[..77], DRIVER));
    }
    #[cfg(embedded_setup)]
    #[test]
    fn verify_stage_without_launching_anything() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("payload-test");
        fs::create_dir_all(&base).unwrap();
        let s = Stage::new(&base, true).unwrap();
        assert_eq!(fs::read(&s.driver).unwrap(), DRIVER);
        assert!(OpenOptions::new().write(true).open(&s.driver).is_err());
        assert!(OpenOptions::new().write(true).open(&s.msi).is_err());
        assert!(stage_file(&s.driver, b"other").is_err());
        let path = s.root.clone();
        drop(s);
        assert!(!path.exists());
        let no_driver = Stage::new(&base, false).unwrap();
        assert!(!no_driver.driver.exists());
    }
    #[cfg(not(embedded_setup))]
    #[test]
    fn missing_payload_cannot_start() {
        assert!(!verified());
    }
}
