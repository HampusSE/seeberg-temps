//! Optional, read-only HWiNFO SM2 and Libre/OpenHardwareMonitor WMI bridges.
//! The application does not modify the other programs or their settings.
use crate::model::{Kind, Sample};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::{
        Memory::*,
        Threading::{
            MUTEX_MODIFY_STATE, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE,
            WaitForSingleObject,
        },
    },
};
use wmi::WMIConnection;

fn classify(name: &str, label: &str) -> Kind {
    let key = name.to_lowercase();
    let value = label.to_lowercase();
    if key.contains("gpu")
        || key.contains("radeon")
        || key.contains("geforce")
        || value.starts_with("gpu")
    {
        Kind::Gpu
    } else if key.contains("drive")
        || key.contains("nvme")
        || key.contains("storag")
        || key.contains("s.m.a.r.t.")
        || key.contains("/hdd")
        || key.contains("ssd")
        || value.contains("drive temperature")
    {
        Kind::Disk
    } else if key.contains("dimm") || key.contains("memory") || key.contains("ddr") {
        Kind::Memory
    } else if key.contains("cpu")
        || key.contains("ryzen")
        || key.contains("intel core")
        || value.starts_with("cpu ")
        || value.contains("tctl")
    {
        Kind::Cpu
    } else if [
        "board", "lpc", "superio", "ec:", "vrm", "chipset", "pch", "aorus", "nuvoton", "ite it",
        "asrock",
    ]
    .iter()
    .any(|k| key.contains(k) || value.contains(k))
    {
        Kind::Board
    } else {
        Kind::Other
    }
}
fn word(buf: &[u8], index: usize) -> Option<usize> {
    Some(u32::from_le_bytes(buf.get(index..index + 4)?.try_into().ok()?) as usize)
}
fn string(buf: &[u8]) -> String {
    String::from_utf8_lossy(buf.split(|c| *c == 0).next().unwrap_or(&[]))
        .trim()
        .to_owned()
}
fn table(buf: &[u8], at: usize, min_stride: usize) -> Option<(&[u8], usize)> {
    let (offset, stride, n) = (word(buf, at)?, word(buf, at + 4)?, word(buf, at + 8)?);
    if offset < 44 || !(min_stride..=8192).contains(&stride) || n > 32768 {
        return None;
    }
    let end = offset.checked_add(n.checked_mul(stride)?)?;
    Some((buf.get(offset..end)?, stride))
}
fn parse(buf: &[u8], now: i64) -> Option<Vec<Sample>> {
    if !matches!(buf.get(0..4)?, b"HWiS" | b"SiWH") || !matches!(word(buf, 4)?, 1 | 2) {
        return None;
    }
    let poll = i64::from_le_bytes(buf.get(12..20)?.try_into().ok()?);
    if !(-3..=20).contains(&now.saturating_sub(poll)) {
        return None;
    }
    let (groups, gs) = table(buf, 20, 264)?;
    let (values, vs) = table(buf, 32, 316)?;
    let mut result = Vec::new();
    for row in values
        .chunks_exact(vs)
        .filter(|r| word(r, 0) == Some(1))
        .take(256)
    {
        let index = word(row, 4)?;
        let Some(g) = groups.chunks_exact(gs).nth(index) else {
            continue;
        };
        let group = string(&g[8..136]);
        let name = if gs >= 392 {
            string(&g[264..392])
        } else {
            string(&g[136..264])
        };
        let orig = string(&row[12..140]);
        let label = if vs >= 460 {
            string(&row[316..444])
        } else {
            string(&row[140..268])
        };
        let unit = if vs >= 460 && row[444] != 0 {
            string(&row[444..460])
        } else {
            string(&row[268..284])
        };
        let raw = f64::from_le_bytes(row[284..292].try_into().ok()?);
        let c = if unit.ends_with('F') {
            (raw - 32.0) / 1.8
        } else if unit.ends_with('C') {
            raw
        } else {
            continue;
        };
        let kind = classify(&group, &orig);
        let id = format!("hw/{}/{}/{}", word(g, 0)?, word(g, 4)?, word(row, 8)?);
        let name = if name.is_empty() { group } else { name };
        let label = if label.is_empty() { orig } else { label };
        if !label.is_empty() && c.is_finite() {
            result.push(Sample::new(id, kind, name, label, "HWiNFO", Some(c)));
        }
    }
    Some(result)
}

struct PublisherLock(HANDLE);
impl Drop for PublisherLock {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}
impl PublisherLock {
    fn try_acquire(name: &str) -> Option<Self> {
        let label: Vec<_> = name.encode_utf16().chain([0]).collect();
        unsafe {
            let handle = OpenMutexW(
                SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
                0,
                label.as_ptr(),
            );
            // Some producers do not expose the optional mutex. Always check the
            // header again after copying, even if synchronized with the producer.
            if handle.is_null() {
                return Some(Self(handle));
            }
            match WaitForSingleObject(handle, 50) {
                WAIT_OBJECT_0 => Some(Self(handle)),
                WAIT_ABANDONED => {
                    drop(Self(handle));
                    None
                }
                _ => {
                    CloseHandle(handle);
                    None
                }
            }
        }
    }
}
fn snapshot(mapping: &str, mutex: &str) -> Option<Vec<u8>> {
    let path: Vec<_> = mapping.encode_utf16().chain([0]).collect();
    // SAFETY: mapped view is read-only. Check the actual committed region, never use a
    // producer-supplied size for copying, then release the view before interpreting it.
    unsafe {
        let file = OpenFileMappingW(FILE_MAP_READ, 0, path.as_ptr());
        if file.is_null() {
            return None;
        }
        let view = MapViewOfFile(file, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(file);
        if view.Value.is_null() {
            return None;
        }
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let size = size_of::<MEMORY_BASIC_INFORMATION>();
        let ok = VirtualQuery(view.Value, &mut info, size) == size
            && info.State == MEM_COMMIT
            && info.BaseAddress == view.Value
            && (44..=16 * 1024 * 1024).contains(&info.RegionSize);
        let mut bytes = None;
        if ok && let Some(_guard) = PublisherLock::try_acquire(mutex) {
            let mut copy = vec![0u8; info.RegionSize];
            let p = view.Value.cast::<u8>();
            let mut before = [0u8; 44];
            std::ptr::copy_nonoverlapping(p, before.as_mut_ptr(), before.len());
            std::ptr::copy_nonoverlapping(p, copy.as_mut_ptr(), copy.len());
            if (0..44).all(|i| before[i] == copy[i] && before[i] == p.add(i).read_volatile()) {
                bytes = Some(copy);
            }
        }
        UnmapViewOfFile(view);
        bytes
    }
}
pub fn hwinfo() -> Vec<Sample> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    snapshot(r"Global\HWiNFO_SENS_SM2", r"Global\HWiNFO_SM2_MUTEX")
        .and_then(|b| parse(&b, now))
        .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sensor {
    identifier: String,
    name: String,
    parent: String,
    value: Option<f64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Hardware {
    identifier: String,
    name: String,
}

pub struct Bridge {
    db: WMIConnection,
    source: &'static str,
    names: BTreeMap<String, String>,
}
impl Bridge {
    pub fn discover() -> Option<Self> {
        for source in ["LibreHardwareMonitor", "OpenHardwareMonitor"] {
            let Ok(db) = WMIConnection::with_namespace_path(&format!(r"ROOT\{source}")) else {
                continue;
            };
            let names = db
                .raw_query::<Hardware>("SELECT Identifier, Name FROM Hardware")
                .unwrap_or_default()
                .into_iter()
                .map(|h| (h.identifier, h.name))
                .collect();
            let bridge = Self { db, source, names };
            if !bridge.read().is_empty() {
                return Some(bridge);
            }
        }
        None
    }
    pub fn read(&self) -> Vec<Sample> {
        self.db
            .raw_query::<Sensor>(
                "SELECT Identifier, Name, Parent, Value FROM Sensor WHERE SensorType='Temperature'",
            )
            .unwrap_or_default()
            .into_iter()
            .take(256)
            .filter_map(|s| {
                let val = s.value?;
                let kind = classify(&s.parent, &s.name);
                let name = self
                    .names
                    .get(&s.parent)
                    .cloned()
                    .unwrap_or_else(|| s.parent.clone());
                Some(Sample::new(
                    format!("{}/{}", self.source, s.identifier),
                    kind,
                    name,
                    s.name,
                    self.source,
                    Some(val),
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn set(buf: &mut [u8], i: usize, n: u32) {
        buf[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    fn fixture() -> Vec<u8> {
        let mut data = vec![0u8; 44 + 392 + 460];
        data[..4].copy_from_slice(b"HWiS");
        set(&mut data, 4, 2);
        set(&mut data, 12, 1000);
        for (i, n) in [44, 392, 1, 436, 460, 1].into_iter().enumerate() {
            set(&mut data, 20 + i * 4, n)
        }
        let g = &mut data[44..];
        g[8..11].copy_from_slice(b"CPU");
        let v = &mut data[436..];
        set(v, 0, 1);
        v[12..19].copy_from_slice(b"Package");
        v[444..447].copy_from_slice("°F".as_bytes());
        v[284..292].copy_from_slice(&122f64.to_le_bytes());
        data
    }
    #[test]
    fn reads_private_map_and_handles_publisher_exit() {
        use windows_sys::Win32::Foundation::{
            ERROR_ALREADY_EXISTS, GetLastError, INVALID_HANDLE_VALUE,
        };
        let name = format!(
            r"Local\SeebergTempsTest-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        let data = fixture();
        // A private page-file backed mapping. Never create or write a vendor's mapping.
        let copy = unsafe {
            let file = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                data.len() as u32,
                wide.as_ptr(),
            );
            assert!(!file.is_null());
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            let dst = MapViewOfFile(file, FILE_MAP_WRITE, 0, 0, data.len());
            assert!(!dst.Value.is_null());
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst.Value.cast::<u8>(), data.len());
            let mutex = format!("{name}_lock");
            let label: Vec<_> = mutex.encode_utf16().chain([0]).collect();
            let lock = windows_sys::Win32::System::Threading::CreateMutexW(
                std::ptr::null(),
                1,
                label.as_ptr(),
            );
            assert!(!lock.is_null());
            let blocked =
                std::thread::scope(|s| s.spawn(|| snapshot(&name, &mutex)).join().unwrap());
            assert!(blocked.is_none());
            assert_ne!(ReleaseMutex(lock), 0);
            let copy = snapshot(&name, &mutex);
            assert_ne!(CloseHandle(lock), 0);
            assert_ne!(UnmapViewOfFile(dst), 0);
            assert_ne!(CloseHandle(file), 0);
            copy.unwrap()
        };
        assert!(snapshot(&name, "unused").is_none());
        assert_eq!(&copy[..data.len()], &data);
        assert_eq!(parse(&copy, 1001).unwrap()[0].value, Some(50.0));
        assert!(parse(&copy, 1030).is_none());
    }
    #[test]
    fn reads_known_temperature_not_other_units() {
        let mut data = fixture();
        let r = parse(&data, 1001).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].kind, Kind::Cpu);
        assert_eq!(r[0].value, Some(50.));
        set(&mut data, 436, 3);
        assert!(parse(&data, 1001).unwrap().is_empty());
    }
    #[test]
    fn rejects_expired_truncated_or_oversized_memory() {
        let mut data = fixture();
        assert!(parse(&data, 1030).is_none());
        for len in 0..data.len() {
            assert!(parse(&data[..len], 1001).is_none());
        }
        set(&mut data, 40, u32::MAX);
        assert!(parse(&data, 1001).is_none());
    }
    #[test]
    fn group_classification() {
        assert_eq!(classify("GPU [#0]", "GPU Memory"), Kind::Gpu);
        assert_eq!(classify("/amdcpu/0", "Tctl"), Kind::Cpu);
        assert_eq!(classify("DIMM 1", "Temperature"), Kind::Memory);
        assert_eq!(classify("ACPI", "TZ01"), Kind::Other);
    }
    #[test]
    fn inspect_external() {
        println!(
            "HWiNFO {} · WMI {}",
            hwinfo().len(),
            Bridge::discover().map_or(0, |x| x.read().len())
        );
    }
}
