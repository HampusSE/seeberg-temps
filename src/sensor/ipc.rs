//! The service publishes a single aligned word. The only input is a wakeup event.
//! A local interactive client gets read access to the page and signal access to
//! the event. Access to the driver stays with the driver vendor's default ACL.
use super::{Fault, wide};
use std::{
    io,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, SECURITY_ATTRIBUTES},
    System::{Memory::*, SystemInformation::GetTickCount64, Threading::*},
};

const READ_TTL: u64 = 400;
pub(super) const IDLE_MS: u32 = 20_000;
pub(super) fn channel(pid: u32) -> String {
    format!(r"Global\SeebergTemps.Cpu.v1.{pid}")
}

// 48-bit boot-relative millisecond clock, 16-bit eighth-degree reading or error.
// One atomic load never observes a value from a different sample's timestamp.
fn pack(at: u64, result: Result<f64, Fault>) -> u64 {
    let code = match result {
        Ok(v) if v.is_finite() && (-30.0..=135.0).contains(&v) => ((v + 40.) * 8.).round() as u16,
        Err(Fault::Driver) => 1,
        Err(Fault::Unsupported) => 2,
        _ => 3,
    };
    (at << 16) | code as u64
}
fn decode(raw: u64, now: u64) -> Option<Result<f64, Fault>> {
    if raw == 0 || now.checked_sub(raw >> 16)? > READ_TTL {
        return None;
    }
    Some(match raw as u16 {
        1 => Err(Fault::Driver),
        2 => Err(Fault::Unsupported),
        3 => Err(Fault::Unavailable),
        n @ 80..=1400 => Ok(f64::from(n) / 8. - 40.),
        _ => return None,
    })
}

pub(super) struct Handle(pub(super) HANDLE);
impl Handle {
    fn open(h: HANDLE) -> io::Result<Self> {
        if h.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
    fn created(h: HANDLE) -> io::Result<Self> {
        let last = unsafe { GetLastError() };
        let owned = Self::open(h)?;
        if last == ERROR_ALREADY_EXISTS {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(owned)
    }
    pub(super) fn stop() -> io::Result<Self> {
        Self::open(unsafe { CreateEventW(null(), 1, 0, null()) })
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

struct Descriptor(*mut std::ffi::c_void);
impl Descriptor {
    fn new(sddl: &str) -> io::Result<Self> {
        let mut p = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(sddl).as_ptr(),
                SDDL_REVISION_1,
                &mut p,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(p))
    }
    fn attrs(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}
impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
struct View(MEMORY_MAPPED_VIEW_ADDRESS);
impl View {
    fn open(h: &Handle, access: FILE_MAP) -> io::Result<Self> {
        let v = unsafe { MapViewOfFile(h.0, access, 0, 0, size_of::<AtomicU64>()) };
        if v.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(v))
    }
    // Windows maps an entire page at an allocation-granularity aligned address.
    // The mapping survives the file handle. The reference cannot outlive this view.
    fn word(&self) -> &AtomicU64 {
        unsafe { &*self.0.Value.cast::<AtomicU64>() }
    }
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.0);
        }
    }
}

pub(super) struct Publisher {
    page: View,
    // Keep an open handle so the name is present while the service is running.
    _mapping: Handle,
    request: Handle,
}
impl Publisher {
    pub(super) fn create(name: &str) -> io::Result<Self> {
        let read = Descriptor::new("D:P(A;;GA;;;SY)(A;;0x0004;;;IU)")?;
        let signal = Descriptor::new("D:P(A;;GA;;;SY)(A;;0x0002;;;IU)")?;
        let path = wide(name);
        let evt = wide(&format!("{name}.Request"));
        // Fail closed on any name collision. Never publish to a pre-existing view.
        let mapping = Handle::created(unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                &read.attrs(),
                PAGE_READWRITE,
                0,
                8,
                path.as_ptr(),
            )
        })?;
        let page = View::open(&mapping, FILE_MAP_WRITE)?;
        let request =
            Handle::created(unsafe { CreateEventW(&signal.attrs(), 0, 0, evt.as_ptr()) })?;
        Ok(Self {
            page,
            _mapping: mapping,
            request,
        })
    }
    pub(super) fn run(
        &self,
        stop: &Handle,
        idle_ms: u32,
        mut sample: impl FnMut() -> Result<f64, Fault>,
    ) -> io::Result<()> {
        let handles = [stop.0, self.request.0];
        let mut last = None::<Instant>;
        loop {
            let state = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, idle_ms) };
            if state == WAIT_OBJECT_0 || state == WAIT_TIMEOUT {
                return Ok(());
            }
            if state != WAIT_OBJECT_0 + 1 {
                return Err(io::Error::last_os_error());
            }
            // Limit hardware reads even when more than one session is running.
            if let Some(t) = last
                && t.elapsed() < Duration::from_millis(250)
            {
                if unsafe { WaitForSingleObject(stop.0, 15) } == WAIT_OBJECT_0 {
                    return Ok(());
                }
                continue;
            }
            let value = sample();
            self.page
                .word()
                .store(pack(unsafe { GetTickCount64() }, value), Ordering::Release);
            last = Some(Instant::now());
        }
    }
}

pub(super) fn request(name: &str) -> Result<f64, Fault> {
    let file = Handle::open(unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr()) })
        .map_err(|_| Fault::Service)?;
    let view = View::open(&file, FILE_MAP_READ).map_err(|_| Fault::Service)?;
    let evt = Handle::open(unsafe {
        OpenEventW(
            EVENT_MODIFY_STATE,
            0,
            wide(&format!("{name}.Request")).as_ptr(),
        )
    })
    .map_err(|_| Fault::Access)?;
    if unsafe { SetEvent(evt.0) } == 0 {
        return Err(Fault::Access);
    }
    let start = Instant::now();
    loop {
        let data = view.word().load(Ordering::Acquire);
        if let Some(result) = decode(data, unsafe { GetTickCount64() }) {
            return result;
        }
        if start.elapsed() >= Duration::from_millis(450) {
            return Err(Fault::Service);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local() -> String {
        format!(
            r"Local\SeebergTempsTest-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        )
    }

    #[test]
    fn temperatures_and_explicit_gaps() {
        for value in [-30., 0., 40.125, 66.875, 135.] {
            assert_eq!(decode(pack(1500, Ok(value)), 1501), Some(Ok(value)));
        }
        for issue in [Fault::Driver, Fault::Unsupported, Fault::Unavailable] {
            assert_eq!(decode(pack(9, Err(issue)), 10), Some(Err(issue)));
        }
        assert_eq!(
            decode(pack(42, Ok(f64::NAN)), 43),
            Some(Err(Fault::Unavailable))
        );
        assert_eq!(decode(pack(200, Ok(70.0)), 601), None);
        assert_eq!(decode(pack(200, Ok(70.0)), 199), None);
        assert_eq!(decode(0, 0), None);
        assert_eq!(decode(pack(200, Ok(70.0)) | 65535, 200), None);
    }

    #[test]
    fn private_sensor_page_only_exposes_measurements_and_goes_idle() {
        let name = local();
        let other = name.clone();
        let (ready, wait) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            let stop = Handle::stop().unwrap();
            let server = Publisher::create(&other).unwrap();
            ready.send(()).unwrap();
            let mut reads = 0;
            server
                .run(&stop, 650, || {
                    reads += 1;
                    Ok(46.875)
                })
                .unwrap();
            reads
        });
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(request(&name), Ok(46.875));
        let write = unsafe { OpenFileMappingW(FILE_MAP_WRITE, 0, wide(&name).as_ptr()) };
        assert!(write.is_null());
        assert_eq!(t.join().unwrap(), 1);
        assert_eq!(request(&name), Err(Fault::Service));
    }

    #[test]
    fn separate_process_read_only() {
        const READER: &str = "SEEBERG_TEST_READER";
        if let Ok(name) = std::env::var(READER) {
            assert!(name.starts_with(r"Local\SeebergTempsTest-"));
            let write = unsafe { OpenFileMappingW(FILE_MAP_WRITE, 0, wide(&name).as_ptr()) };
            assert!(write.is_null());
            assert_eq!(unsafe { GetLastError() }, ERROR_ACCESS_DENIED);
            assert_eq!(request(&name), Ok(55.25));
            return;
        }
        let name = local();
        let other = name.clone();
        let (ready, wait) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let stop = Handle::stop().unwrap();
            let page = Publisher::create(&other).unwrap();
            ready.send(()).unwrap();
            let mut reads = 0;
            page.run(&stop, 3000, || {
                reads += 1;
                // End the test as soon as the client has a fresh reading.
                assert_ne!(unsafe { SetEvent(stop.0) }, 0);
                Ok(55.25)
            })
            .unwrap();
            reads
        });
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "sensor::ipc::tests::separate_process_read_only",
                "--test-threads=1",
            ])
            .env(READER, &name)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        assert_eq!(server.join().unwrap(), 1);
        assert_eq!(request(&name), Err(Fault::Service));
    }

    #[test]
    fn no_overwrite_and_stop_without_sampling() {
        let name = local();
        let publisher = Publisher::create(&name).unwrap();
        assert!(Publisher::create(&name).is_err());
        let stop = Handle::stop().unwrap();
        assert_ne!(unsafe { SetEvent(stop.0) }, 0);
        publisher
            .run(&stop, 100, || panic!("must not read CPU"))
            .unwrap();
    }
}
