use super::{Fault, SERVICE_NAME, ipc, wide};
use std::{
    io,
    ptr::null,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::*, System::Services::*};

struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
impl Service {
    fn open(access: u32) -> io::Result<Self> {
        let manager = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT) };
        if manager.is_null() {
            return Err(io::Error::last_os_error());
        }
        let manager = Self(manager);
        let handle = unsafe { OpenServiceW(manager.0, wide(SERVICE_NAME).as_ptr(), access) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
    fn state(&self) -> Result<SERVICE_STATUS_PROCESS, Fault> {
        let mut s = SERVICE_STATUS_PROCESS::default();
        let mut needed = 0;
        if unsafe {
            QueryServiceStatusEx(
                self.0,
                SC_STATUS_PROCESS_INFO,
                (&raw mut s).cast(),
                size_of::<SERVICE_STATUS_PROCESS>() as u32,
                &mut needed,
            )
        } == 0
        {
            return Err(Fault::Service);
        }
        Ok(s)
    }
}

pub(super) fn installed() -> io::Result<bool> {
    match Service::open(SERVICE_QUERY_STATUS) {
        Ok(_) => Ok(true),
        Err(e) if e.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) => Ok(false),
        Err(e) => Err(e),
    }
}
fn open_error(e: io::Error) -> Fault {
    if e.kind() == io::ErrorKind::PermissionDenied {
        Fault::Access
    } else {
        Fault::Service
    }
}
pub(super) fn read() -> Result<f64, Fault> {
    let service = Service::open(SERVICE_QUERY_STATUS | SERVICE_START).map_err(open_error)?;
    let begin = Instant::now();
    let mut started = false;
    while begin.elapsed() < Duration::from_millis(2200) {
        let s = service.state()?;
        match s.dwCurrentState {
            SERVICE_RUNNING if s.dwProcessId != 0 => {
                let name = ipc::channel(s.dwProcessId);
                let value = ipc::request(&name)?;
                let still = service.state()?;
                if still.dwCurrentState != SERVICE_RUNNING || still.dwProcessId != s.dwProcessId {
                    return Err(Fault::Service);
                }
                return Ok(value);
            }
            SERVICE_STOPPED if !started => {
                // Only this one installed service. No arguments or configuration changes.
                if unsafe { StartServiceW(service.0, 0, null()) } == 0 {
                    let e = io::Error::last_os_error();
                    if e.raw_os_error() != Some(ERROR_SERVICE_ALREADY_RUNNING as i32) {
                        return Err(open_error(e));
                    }
                }
                started = true;
            }
            SERVICE_START_PENDING | SERVICE_STOP_PENDING => (),
            _ => return Err(Fault::Service),
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err(Fault::Service)
}
