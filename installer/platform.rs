//! Windows installation primitives, called only after an explicit Install click
//! and an elevated process start. Service creation/removal is handled by MSI.
use crate::{
    payload::{self, Stage},
    plan::{self, Backend, Done, Failure, Result},
};
use seeberg_temps::sensor;
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    System::{
        ApplicationInstallationAndServicing::*, Com::*,
        SystemInformation::IMAGE_FILE_MACHINE_AMD64, Threading::*,
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
pub const PRODUCT: &str = include_str!("product-code.txt");
const FAMILY: &str = "{AF6B59BA-CC24-4377-9BDD-C40914C6B41F}";
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}
fn feature(product: &[u16], name: &str) -> Result<bool> {
    let mut state = INSTALLSTATE_UNKNOWN;
    let status = unsafe {
        MsiQueryFeatureStateExW(
            product.as_ptr(),
            null(),
            MSIINSTALLCONTEXT_MACHINE,
            wide(name).as_ptr(),
            &mut state,
        )
    };
    match status {
        ERROR_SUCCESS => Ok(state == INSTALLSTATE_LOCAL),
        ERROR_UNKNOWN_PRODUCT | ERROR_UNKNOWN_FEATURE => Ok(false),
        _ => Err(Failure::Registry),
    }
}
pub fn installed() -> bool {
    feature(&wide(PRODUCT.trim()), "Temps").unwrap_or(false)
}
pub fn helper() -> bool {
    feature(&wide(PRODUCT.trim()), "Cpu").unwrap_or(false)
}
fn version(text: &str) -> Result<[u16; 3]> {
    let mut parts = text.split('.');
    let mut result = [0; 3];
    for field in &mut result {
        *field = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(Failure::Registry)?;
    }
    if parts.next().is_some() {
        return Err(Failure::Registry);
    }
    Ok(result)
}

/// Check machine registrations before starting the separate vendor installer.
/// A per-user registration cannot authorize replacement of a system service.
#[derive(Default, Debug)]
struct Prior {
    recognized: bool,
    owns_helper: bool,
}
fn related() -> Result<Prior> {
    let mut prior = Prior::default();
    let family = wide(FAMILY);
    let ours = version(env!("CARGO_PKG_VERSION"))?;
    for index in 0..64 {
        let mut code = [0u16; 39];
        let rc = unsafe { MsiEnumRelatedProductsW(family.as_ptr(), 0, index, code.as_mut_ptr()) };
        match rc {
            ERROR_NO_MORE_ITEMS => return Ok(prior),
            ERROR_SUCCESS => (),
            _ => return Err(Failure::Registry),
        }
        if !feature(&code, "Temps")? {
            continue;
        }
        let mut buf = [0u16; 64];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            MsiGetProductInfoExW(
                code.as_ptr(),
                null(),
                MSIINSTALLCONTEXT_MACHINE,
                INSTALLPROPERTY_VERSIONSTRING,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        if rc != ERROR_SUCCESS || len as usize >= buf.len() {
            return Err(Failure::Registry);
        }
        let text = String::from_utf16(&buf[..len as usize]).map_err(|_| Failure::Registry)?;
        let found = version(&text)?;
        if found > ours {
            return Err(Failure::Newer);
        }
        if found == ours && code.as_slice() != wide(PRODUCT.trim()) {
            return Err(Failure::Occupied);
        }
        prior.recognized = true;
        prior.owns_helper |= feature(&code, "Cpu")?;
    }
    Err(Failure::Registry)
}
fn supported() -> bool {
    let (mut arch, mut native) = (0, 0);
    let ok = unsafe { IsWow64Process2(GetCurrentProcess(), &mut arch, &mut native) } != 0;
    let build = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|s| s.parse::<u32>().ok());
    ok && native == IMAGE_FILE_MACHINE_AMD64 && build.is_some_and(|b| b >= 17763)
}
fn program_files() -> Result<PathBuf> {
    let mut ptr = null_mut();
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, 0, null_mut(), &mut ptr) < 0
            || ptr.is_null()
        {
            return Err(Failure::Location);
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(ptr, len)));
        CoTaskMemFree(ptr.cast());
        if !path.is_absolute() {
            return Err(Failure::Location);
        }
        Ok(path)
    }
}
fn check_location(root: &Path) -> Result<()> {
    for entry in [
        root.to_owned(),
        root.join("Seeberg Temps"),
        root.join("Seeberg Temps/Seeberg CPU.exe"),
        root.join("Seeberg Temps/Seeberg Temps.exe"),
        root.join("Seeberg Temps/THIRD-PARTY.txt"),
        root.join("Seeberg Temps/Licenser.zip"),
    ] {
        match fs::symlink_metadata(&entry) {
            Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 => {
                return Err(Failure::Location);
            }
            Ok(m) if entry == root || entry == root.join("Seeberg Temps") => {
                if !m.is_dir() {
                    return Err(Failure::Location);
                }
            }
            Ok(m) if !m.is_file() => return Err(Failure::Location),
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound && entry != root => (),
            Err(_) => return Err(Failure::Location),
        }
    }
    Ok(())
}
fn check_destination(root: &Path, prior: &Prior) -> Result<()> {
    check_location(root)?;
    if !prior.recognized {
        // Do not mix the privileged helper with an unrelated set of files.
        match fs::read_dir(root.join("Seeberg Temps")) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Err(Failure::Occupied);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(_) => return Err(Failure::Location),
        }
    }
    Ok(())
}
pub fn launch_app() -> Result<()> {
    let root = program_files()?;
    check_location(&root)?;
    if !installed() || admin() {
        return Err(Failure::Verify);
    }
    let folder = root.join("Seeberg Temps");
    Command::new(folder.join("Seeberg Temps.exe"))
        .current_dir(folder)
        .spawn()
        .map_err(|_| Failure::Verify)?;
    Ok(())
}
fn last_error() -> u32 {
    unsafe { GetLastError() }
}
pub fn running() -> bool {
    unsafe { !FindWindowW(wide("SeebergTemps").as_ptr(), null()).is_null() }
}

struct Windows {
    root: PathBuf,
    stage: Stage,
}
impl Backend for Windows {
    fn check(&self, cpu: bool) -> Result<()> {
        if running() {
            return Err(Failure::Running);
        }
        let prior = related()?;
        check_destination(&self.root, &prior)?;
        if cpu && !prior.owns_helper && sensor::helper_installed().map_err(|_| Failure::Registry)? {
            return Err(Failure::ExistingHelper);
        }
        Ok(())
    }
    fn driver_present(&self) -> Result<bool> {
        sensor::driver_installed().map_err(|_| Failure::Registry)
    }
    fn install_driver(&mut self) -> Result<u32> {
        if !self.stage.driver.is_file() {
            return Err(Failure::Registry);
        }
        // Vendor-documented normal signed installation only. No raw driver copy.
        let status = Command::new(&self.stage.driver)
            .args(["-install", "-silent"])
            .current_dir(self.stage.driver.parent().ok_or(Failure::Location)?)
            .status()
            .map_err(|e| Failure::Driver(e.raw_os_error().unwrap_or(1) as u32))?;
        status.code().map(|n| n as u32).ok_or(Failure::Verify)
    }
    fn install_package(&mut self, cpu: bool) -> Result<u32> {
        let product = wide(PRODUCT.trim());
        let args = plan::options(cpu, feature(&product, "Temps")?, feature(&product, "Cpu")?);
        let properties = wide(&args);
        let path = wide(&self.stage.msi);
        unsafe {
            let previous = MsiSetInternalUI(INSTALLUILEVEL_NONE, null_mut());
            let code = MsiInstallProductW(path.as_ptr(), properties.as_ptr());
            MsiSetInternalUI(previous, null_mut());
            Ok(code)
        }
    }
    fn confirm(&self, cpu: bool) -> Result<()> {
        let product = wide(PRODUCT.trim());
        if !feature(&product, "Temps")?
            || !self.root.join("Seeberg Temps/Seeberg Temps.exe").is_file()
            || feature(&product, "Cpu")? != cpu
        {
            return Err(Failure::Verify);
        }
        if cpu
            && (!sensor::helper_installed().map_err(|_| Failure::Verify)?
                || !self.root.join("Seeberg Temps/Seeberg CPU.exe").is_file()
                || !self.driver_present()?)
        {
            return Err(Failure::Verify);
        }
        Ok(())
    }
}
/// Keep concurrent elevated installers from racing between the presence check
/// and the driver install. A name collision is a busy result, never a wait.
struct Exclusive(HANDLE);
impl Exclusive {
    fn acquire(name: &str) -> Result<Self> {
        let name = wide(name);
        unsafe {
            SetLastError(ERROR_SUCCESS);
            let handle = CreateMutexW(null(), 0, name.as_ptr());
            let status = GetLastError();
            if handle.is_null() {
                return Err(Failure::Access(status));
            }
            let lock = Self(handle);
            if status == ERROR_ALREADY_EXISTS {
                return Err(Failure::Package(ERROR_INSTALL_ALREADY_RUNNING));
            }
            Ok(lock)
        }
    }
}
impl Drop for Exclusive {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
/// Private entry point for the UAC process. Only two fixed actions are valid.
/// No path, URL, MSI command line or executable can be supplied by the caller.
pub fn apply(cpu: bool) -> Result<Done> {
    if cfg!(test) || !admin() {
        return Err(Failure::Access(ERROR_ACCESS_DENIED));
    }
    if !supported() {
        return Err(Failure::Unsupported);
    }
    let _exclusive = Exclusive::acquire(r"Global\SeebergTemps.Setup")?;
    if running() {
        return Err(Failure::Running);
    }
    let root = program_files()?;
    check_location(&root)?;
    let needed = cpu && !sensor::driver_installed().map_err(|_| Failure::Registry)?;
    let stage = Stage::new(&root, needed)?;
    plan::run(&mut Windows { root, stage }, cpu)
}

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
pub fn request(cpu: bool) -> Result<Done> {
    if cfg!(test) {
        return Err(Failure::Access(ERROR_ACCESS_DENIED));
    }
    if running() {
        return Err(Failure::Running);
    }
    if !supported() {
        return Err(Failure::Unsupported);
    }
    if !payload::verified() {
        return Err(Failure::Integrity);
    }
    if admin() {
        return apply(cpu);
    }
    let path = std::env::current_exe().map_err(|_| Failure::Location)?;
    let filename = wide(&path);
    let dir = wide(program_files()?);
    let verb = wide("runas");
    let args = wide(plan::invocation(cpu));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: filename.as_ptr(),
        lpParameters: args.as_ptr(),
        lpDirectory: dir.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    unsafe {
        if CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return Err(Failure::Access(1));
        }
        let _init = Com;
        if ShellExecuteExW(&mut info) == 0 {
            let code = last_error();
            return Err(if code == ERROR_CANCELLED {
                Failure::Cancelled
            } else {
                Failure::Access(code)
            });
        }
        if info.hProcess.is_null() {
            return Err(Failure::Verify);
        }
        let mut code = 0;
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        if !ok {
            return Err(Failure::Verify);
        }
        plan::from_exit(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_installations_do_not_enter_the_driver_step_twice() {
        let key = format!(r"Local\SeebergSetupTest-{}", std::process::id());
        let first = Exclusive::acquire(&key).unwrap();
        assert!(matches!(
            Exclusive::acquire(&key),
            Err(Failure::Package(1618))
        ));
        drop(first);
        assert!(Exclusive::acquire(&key).is_ok());
    }
    #[test]
    fn numeric_versions_and_family_match_package() {
        assert!(version("0.12.0").unwrap() > version("0.2.0").unwrap());
        assert!(version("2.0.0").unwrap() > version("1.90.4").unwrap());
        for bad in ["0..0", "0.1.0.2", "0.2.test", "1.2"] {
            assert_eq!(version(bad), Err(Failure::Registry));
        }
        assert!(include_str!("Temps.wxs").contains(FAMILY.trim_matches(['{', '}'])));
        assert!(version(env!("CARGO_PKG_VERSION")).is_ok());
    }
    #[test]
    fn do_not_mix_unregistered_files_with_privileged_helper() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("dest-test-{}", std::process::id()));
        let app = root.join("Seeberg Temps");
        fs::create_dir_all(&app).unwrap();
        let file = app.join("unrelated.txt");
        assert_eq!(check_destination(&root, &Prior::default()), Ok(()));
        fs::File::create_new(&file).unwrap();
        assert_eq!(
            check_destination(&root, &Prior::default()),
            Err(Failure::Occupied)
        );
        assert_eq!(
            check_destination(
                &root,
                &Prior {
                    recognized: true,
                    owns_helper: false
                }
            ),
            Ok(())
        );
        fs::remove_file(file).unwrap();
        fs::remove_dir(app).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn guarded_windows_entrypoints_cannot_install_in_tests() {
        assert_eq!(request(true), Err(Failure::Access(5)));
        assert_eq!(apply(true), Err(Failure::Access(5)));
        assert!(program_files().unwrap().is_absolute());
        assert_eq!(PRODUCT.trim().len(), 38);
    }
}
