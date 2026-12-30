//! PhysicalDrive handles are opened with desired access 0. Query only, never raw I/O.
use super::model::{Kind, Sample};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{IO::DeviceIoControl, Ioctl::*},
};

struct Disk(HANDLE);
impl Drop for Disk {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Disk {
    fn ata(&self) -> Option<f64> {
        let mut b = [0u8; 516];
        let mut count = 0u32;
        // STORAGE_PREDICT_FAILURE = status + 512 bytes of vendor data.
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_STORAGE_PREDICT_FAILURE,
                null(),
                0,
                b.as_mut_ptr().cast(),
                516,
                &mut count,
                null_mut(),
            )
        };
        if ok == 0 || count != 516 {
            return None;
        }
        ata_temperature(&b[4..])
    }
    fn open(n: usize) -> Option<Self> {
        let path: Vec<_> = format!(r"\\.\PhysicalDrive{n}")
            .encode_utf16()
            .chain([0])
            .collect();
        let disk = unsafe {
            CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        (disk != INVALID_HANDLE_VALUE).then(|| Self(disk))
    }
    fn query(&self, prop: i32, nvme: bool) -> Option<Vec<u8>> {
        let mut input = [0u32; 12];
        input[0] = prop as u32; // PropertyStandardQuery = 0
        if nvme {
            // STORAGE_PROTOCOL_SPECIFIC_DATA, NVMe SMART / Health log, 512 bytes.
            input[2] = ProtocolTypeNvme as u32;
            input[3] = NVMeDataTypeLogPage as u32;
            input[4] = 2;
            input[6] = 40;
            input[7] = 512;
        }
        let mut out = vec![0u8; 4096];
        let mut bytes = 0;
        // SAFETY: lengths are byte counts. Both buffers are live until DeviceIoControl returns.
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_STORAGE_QUERY_PROPERTY,
                input.as_ptr().cast::<c_void>(),
                if nvme { 48 } else { 12 },
                out.as_mut_ptr().cast(),
                out.len() as u32,
                &mut bytes,
                null_mut(),
            )
        };
        if ok == 0 || bytes as usize > out.len() {
            return None;
        }
        out.truncate(bytes as usize);
        Some(out)
    }
}
fn ata_temperature(page: &[u8]) -> Option<f64> {
    if page.len() != 512
        || page[0..2] == [0, 0]
        || page.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0
    {
        return None;
    }
    // ATA SMART attribute 194, or airflow temperature 190 if unavailable.
    for wanted in [194, 190] {
        for attr in page[2..362].as_chunks::<12>().0 {
            if attr[0] == wanted && (1..=125).contains(&attr[5]) {
                return Some(f64::from(attr[5]));
            }
        }
    }
    None
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn device_name(b: &[u8]) -> Option<String> {
    let offset = u32_at(b, 16)? as usize;
    if offset < 36 {
        return None;
    }
    let s = b.get(offset..)?.split(|x| *x == 0).next()?;
    let name = String::from_utf8_lossy(s).trim().to_string();
    (!name.is_empty()).then_some(name)
}
fn descriptor(b: &[u8]) -> Vec<(u16, f64)> {
    if b.len() < 40 || u32_at(b, 4).unwrap_or(0) < 40 {
        return vec![];
    }
    let count = u16::from_le_bytes([b[12], b[13]]);
    b[24..]
        .as_chunks::<16>()
        .0
        .iter()
        .take(usize::from(count).min(32))
        .filter_map(|row| {
            let index = u16::from_le_bytes([row[0], row[1]]);
            let temp = i16::from_le_bytes([row[2], row[3]]);
            (temp != 0 && (-40..=145).contains(&temp)).then_some((index, f64::from(temp)))
        })
        .collect()
}
fn smart(b: &[u8]) -> Option<Vec<(u16, f64)>> {
    if u32_at(b, 8)? != ProtocolTypeNvme as u32 || u32_at(b, 12)? != NVMeDataTypeLogPage as u32 {
        return None;
    }
    let off = u32_at(b, 24)? as usize;
    let length = u32_at(b, 28)? as usize;
    if off < 40 || length < 3 {
        return None;
    }
    let log = b.get(8 + off..8 + off + length)?;
    // NVME_HEALTH_INFO_LOG. Index 0 is the device composite. An additional
    // sensor's physical location is vendor-defined, so keep its original index.
    let mut temperatures = Vec::new();
    for index in 0u16..=8 {
        let pos = if index == 0 {
            1
        } else {
            200 + 2 * usize::from(index - 1)
        };
        let Some(raw) = log.get(pos..pos + 2) else {
            break;
        };
        let temp = f64::from(u16::from_le_bytes([raw[0], raw[1]])) - 273.15;
        if (-40.0..=145.0).contains(&temp) {
            temperatures.push((index, temp.round()));
        }
    }
    (!temperatures.is_empty()).then_some(temperatures)
}

pub fn sample() -> Vec<Sample> {
    let mut result = Vec::new();
    for n in 0..32 {
        let Some(disk) = Disk::open(n) else { continue };
        let Some(props) = disk.query(StorageDeviceProperty, false) else {
            continue;
        };
        let name = device_name(&props).unwrap_or_else(|| format!("Disk {n}"));
        let nvme = u32_at(&props, 28) == Some(17);
        let mut temps = Vec::new();
        for prop in [
            StorageDeviceTemperatureProperty,
            StorageAdapterTemperatureProperty,
        ] {
            if let Some(b) = disk.query(prop, false) {
                temps = descriptor(&b);
            }
            if !temps.is_empty() {
                break;
            }
        }
        let mut source = "Windows Storage";
        if temps.is_empty() && nvme {
            for prop in [
                StorageDeviceProtocolSpecificProperty,
                StorageAdapterProtocolSpecificProperty,
            ] {
                if let Some(t) = disk.query(prop, true).and_then(|b| smart(&b)) {
                    temps = t;
                    source = "NVMe SMART";
                    break;
                }
            }
        }
        if temps.is_empty()
            && matches!(u32_at(&props, 28), Some(3 | 11 | 1))
            && let Some(t) = disk.ata()
        {
            temps.push((0, t));
            source = "ATA SMART";
        }
        let id = format!("disk/{n}/{name}");
        let label = if nvme {
            "NVMe"
        } else if source == "ATA SMART" {
            "SATA"
        } else {
            "Disk"
        };
        if temps.is_empty() {
            result.push(Sample::new(
                format!("{id}/0"),
                Kind::Disk,
                name,
                label,
                source,
                None,
            ));
        } else {
            for (index, t) in temps {
                let zone = if index == 0 {
                    label.to_owned()
                } else {
                    format!("{label} · sensor {index}")
                };
                result.push(Sample::new(
                    format!("{id}/{index}"),
                    Kind::Disk,
                    &name,
                    zone,
                    source,
                    Some(t),
                ));
            }
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_and_sentinel() {
        let mut b = [0u8; 40];
        b[4] = 40;
        b[12] = 255;
        b[26] = 38;
        assert_eq!(descriptor(&b), vec![(0, 38.)]);
        b[26] = 0;
        b[27] = 128;
        assert!(descriptor(&b).is_empty());
        for len in 0..40 {
            assert!(descriptor(&b[..len]).is_empty());
        }
    }
    #[test]
    fn log_is_relative_to_protocol_header() {
        let mut b = [0u8; 560];
        b[8] = 3;
        b[12] = 2;
        b[24] = 40;
        b[29] = 2;
        b[49..51].copy_from_slice(&313u16.to_le_bytes());
        assert_eq!(smart(&b), Some(vec![(0, 40.)]));
        b[248..250].copy_from_slice(&312u16.to_le_bytes());
        b[262..264].copy_from_slice(&331u16.to_le_bytes());
        assert_eq!(smart(&b), Some(vec![(0, 40.), (1, 39.), (8, 58.)]));
        assert!(smart(&b[..559]).is_none());
        b[24] = 39;
        assert!(smart(&b).is_none());
    }
    #[test]
    fn inspect_disks() {
        println!("{:#?}", sample());
    }
    #[test]
    fn ata_prefers_temperature_and_checks_checksum() {
        let mut data = [0u8; 512];
        data[0] = 1;
        data[2] = 190;
        data[7] = 30;
        data[14] = 194;
        data[19] = 34;
        data[511] = data.iter().fold(0u8, |a, b| a.wrapping_sub(*b));
        assert_eq!(ata_temperature(&data), Some(34.));
        data[7] = 40;
        assert_eq!(ata_temperature(&data), None);
    }
}
