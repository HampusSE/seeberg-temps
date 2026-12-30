//! WDDM 2.4+ exposes temperatures in tenths of a degree through gdi32, across vendors.
//! Layouts from d3dkmthk.h. No device writes, performance overlay or polling process.
use super::model::{Kind, Sample};
use std::ffi::c_void;
use std::mem::size_of;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Adapter {
    handle: u32,
    luid_lo: u32,
    luid_hi: i32,
    sources: u32,
    precise: i32,
}
#[repr(C)]
struct Adapters {
    count: u32,
    entries: *mut Adapter,
}
#[repr(C)]
struct Query {
    handle: u32,
    kind: i32,
    data: *mut c_void,
    size: u32,
}
#[repr(C)]
#[derive(Default)]
struct Performance {
    physical_index: u32,
    clocks_and_bandwidth: [u64; 5],
    fan: u32,
    power: u32,
    deci_c: u32,
    power_state: u8,
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTEnumAdapters2(adapters: *mut Adapters) -> i32;
    fn D3DKMTQueryAdapterInfo(query: *mut Query) -> i32;
    fn D3DKMTCloseAdapter(handle: *const u32) -> i32;
}
const DRIVER_DESCRIPTION: i32 = 65;
const ADAPTER_PERF_DATA: i32 = 62;
pub struct Gpu {
    adapter: Adapter,
    name: String,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            D3DKMTCloseAdapter(&self.adapter.handle);
        }
    }
}
fn query<T>(a: Adapter, kind: i32, data: &mut T) -> bool {
    let mut q = Query {
        handle: a.handle,
        kind,
        data: std::ptr::from_mut(data).cast(),
        size: size_of::<T>() as u32,
    };
    // SAFETY: local output storage has the size declared in q and outlives the synchronous call.
    unsafe { D3DKMTQueryAdapterInfo(&mut q) >= 0 }
}
impl Gpu {
    pub fn discover() -> Vec<Self> {
        let mut buf = [Adapter::default(); 64];
        let mut a = Adapters {
            count: buf.len() as u32,
            entries: buf.as_mut_ptr(),
        };
        if unsafe { D3DKMTEnumAdapters2(&mut a) } < 0 {
            return vec![];
        }
        buf.into_iter()
            .take(a.count as usize)
            .filter(|a| a.handle != 0)
            .enumerate()
            .filter_map(|(i, adapter)| {
                let mut description = [0u16; 4096];
                query(adapter, DRIVER_DESCRIPTION, &mut description);
                let len = description
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(description.len());
                let mut name = String::from_utf16_lossy(&description[..len])
                    .trim()
                    .to_owned();
                if name.is_empty() {
                    name = format!("GPU {}", i + 1);
                }
                let gpu = Gpu { adapter, name };
                if gpu.name.to_ascii_lowercase().contains("microsoft basic") {
                    None
                } else if gpu.adapter.sources != 0 || gpu.read().value.is_some() {
                    Some(gpu)
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn read(&self) -> Sample {
        let mut perf = Performance::default();
        let value = if query(self.adapter, ADAPTER_PERF_DATA, &mut perf)
            && (1..=1500).contains(&perf.deci_c)
        {
            Some(perf.deci_c as f64 / 10.0)
        } else {
            None
        };
        let id = format!(
            "wddm/{:08x}{:08x}",
            self.adapter.luid_hi, self.adapter.luid_lo
        );
        Sample::new(id, Kind::Gpu, self.name.clone(), "GPU", "WDDM", value)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_layout_x64() {
        assert_eq!(size_of::<Adapter>(), 20);
        assert_eq!(size_of::<Performance>(), 64);
        assert_eq!(std::mem::offset_of!(Performance, deci_c), 56);
        assert_eq!(size_of::<Query>(), 24);
    }
    #[test]
    fn inspect_gpu() {
        for g in Gpu::discover() {
            println!("{:?}", g.read());
        }
    }
}
