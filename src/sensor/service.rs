//! Windows service entry point. There is deliberately no command-line interface.
use super::{SERVICE_NAME, ipc, reader::Reader, wide};
use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{
        Services::*,
        Threading::{GetCurrentProcessId, SetEvent},
    },
};

// The dispatcher holds this event until every callback has returned.
static STOP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

pub fn serve() {
    let Ok(stop) = ipc::Handle::stop() else {
        return;
    };
    let mut name = wide(SERVICE_NAME);
    let entries = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    STOP.store(stop.0, Ordering::Release);
    // SAFETY: name, event and table live until the dispatcher returns.
    unsafe {
        StartServiceCtrlDispatcherW(entries.as_ptr());
    }
    STOP.store(null_mut(), Ordering::Release);
}
unsafe extern "system" fn control(code: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match code {
        SERVICE_CONTROL_STOP => {
            let stop = STOP.load(Ordering::Acquire);
            if !stop.is_null() {
                unsafe {
                    SetEvent(stop);
                }
            }
            ERROR_SUCCESS
        }
        SERVICE_CONTROL_INTERROGATE => ERROR_SUCCESS,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}
fn state(phase: u32, error: u32) -> SERVICE_STATUS {
    SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: phase,
        dwControlsAccepted: if phase == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP
        } else {
            0
        },
        dwWin32ExitCode: error,
        dwWaitHint: if phase == SERVICE_START_PENDING {
            3000
        } else {
            0
        },
        dwCheckPoint: u32::from(phase == SERVICE_START_PENDING),
        ..Default::default()
    }
}
unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let h = unsafe {
        RegisterServiceCtrlHandlerExW(wide(SERVICE_NAME).as_ptr(), Some(control), null_mut())
    };
    if h.is_null() {
        return;
    }
    let report = |phase, err| unsafe { SetServiceStatus(h, &state(phase, err)) != 0 };
    report(SERVICE_START_PENDING, 0);
    let run = || -> std::io::Result<()> {
        let channel = ipc::channel(unsafe { GetCurrentProcessId() });
        let publisher = ipc::Publisher::create(&channel)?;
        if !report(SERVICE_RUNNING, 0) {
            return Err(std::io::Error::last_os_error());
        }
        // No driver access until the first request. Reopen after temporary driver failures.
        let mut reader = None;
        let mut failed = None::<Instant>;
        let stop = std::mem::ManuallyDrop::new(ipc::Handle(STOP.load(Ordering::Acquire)));
        publisher.run(&stop, ipc::IDLE_MS, || {
            if failed.is_some_and(|t| t.elapsed() >= Duration::from_secs(8)) {
                reader = None;
                failed = None;
            }
            let value = reader.get_or_insert_with(Reader::open);
            let result = match value {
                Ok(device) => device.sample(),
                Err(e) => Err(*e),
            };
            if result.is_err() {
                failed.get_or_insert_with(Instant::now);
            } else {
                failed = None;
            }
            result
        })
    };
    let error = run().err().map_or(ERROR_SUCCESS, |e| {
        e.raw_os_error().map_or(ERROR_GEN_FAILURE, |v| v as u32)
    });
    report(SERVICE_STOPPED, error);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_stop_only_after_start() {
        assert_eq!(state(SERVICE_START_PENDING, 0).dwControlsAccepted, 0);
        assert_eq!(
            state(SERVICE_RUNNING, 0).dwControlsAccepted,
            SERVICE_ACCEPT_STOP
        );
        assert_eq!(state(SERVICE_STOPPED, 5).dwWin32ExitCode, 5);
    }
}
