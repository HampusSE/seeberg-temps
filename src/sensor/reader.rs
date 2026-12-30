//! Only fixed temperature reads, using two verified, compiled-in vendor modules.
use super::Fault;
use pawnio::{CpuVendor, MUTEX_ACCESS_PCI, NamedHardwareMutex, PawnIoModule};

const AMD: &[u8] = include_bytes!("../../third-party/pawnio/AMDFamily17.bin");
const INTEL: &[u8] = include_bytes!("../../third-party/pawnio/IntelMSR.bin");
const AMD_HASH: &str = "dae74615761b78bdf064dfb3e136252ddcc6fc727d88f14738d0e5800d427a91";
const INTEL_HASH: &str = "30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12";

pub(super) enum Reader {
    Amd(PawnIoModule),
    Intel(PawnIoModule),
}
impl Reader {
    pub(super) fn open() -> Result<Self, Fault> {
        if !pawnio::is_device_available() {
            return Err(Fault::Driver);
        }
        match pawnio::detect_cpu_vendor() {
            CpuVendor::Amd => {
                PawnIoModule::load_from_bytes_verified("AMDFamily17", AMD, AMD_HASH).map(Self::Amd)
            }
            CpuVendor::Intel => {
                PawnIoModule::load_from_bytes_verified("IntelMSR", INTEL, INTEL_HASH)
                    .map(Self::Intel)
            }
            CpuVendor::Other => return Err(Fault::Unsupported),
        }
        .map_err(|_| Fault::Unsupported)
    }
    pub(super) fn sample(&self) -> Result<f64, Fault> {
        self.measure().ok_or(Fault::Unavailable)
    }
    fn measure(&self) -> Option<f64> {
        match self {
            Reader::Amd(m) => {
                let _guard = NamedHardwareMutex::acquire(MUTEX_ACCESS_PCI).ok()?;
                let mut out = [0u64; 1];
                if m.execute("ioctl_read_smn", &[0x59800], &mut out).ok()? != 1 {
                    return None;
                }
                amd(out[0] as u32)
            }
            Reader::Intel(m) => {
                let read = |reg| {
                    let mut out = [0u64; 1];
                    (m.execute("ioctl_read_msr", &[reg], &mut out).ok()? == 1).then_some(out[0])
                };
                intel(read(0x1a2)?, read(0x1b1)?)
            }
        }
    }
}
fn amd(raw: u32) -> Option<f64> {
    // Zen Tctl is an 11-bit count of eighths of a degree. Either the range
    // flag or the special Tj selection encodes a -49 C offset. Apply it once.
    // See drivers/hwmon/k10temp.c, get_raw_temp, for the two encodings.
    let adjusted = raw & (1 << 19) != 0 || (raw >> 16) & 3 == 3;
    let value = f64::from(raw >> 21) / 8.0 - if adjusted { 49.0 } else { 0.0 };
    (raw != 0 && (-30.0..=135.0).contains(&value)).then_some(value)
}
fn intel(target: u64, status: u64) -> Option<f64> {
    let tj = ((target >> 16) & 255) as i32;
    if !(50..=125).contains(&tj) || status & (1 << 31) == 0 {
        return None;
    }
    let t = tj - ((status >> 16) & 127) as i32;
    (-30..=125).contains(&t).then_some(t.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_distribution_is_pinned() {
        pawnio::verify_sha256(AMD, AMD_HASH).unwrap();
        pawnio::verify_sha256(INTEL, INTEL_HASH).unwrap();
    }
    #[test]
    fn amd_thermal_range() {
        assert_eq!(amd(401 << 21), Some(50.125));
        assert_eq!(amd((800 << 21) | (1 << 19)), Some(51.0));
        assert_eq!(amd(0), None);
        assert_eq!(amd(u32::MAX), None);
    }
    #[test]
    fn amd_alternate_range_is_applied_once() {
        let raw = 800 << 21;
        assert_eq!(amd(raw | (3 << 16)), Some(51.0));
        assert_eq!(amd(raw | (3 << 16) | (1 << 19)), Some(51.0));
        assert_eq!(amd(raw | (1 << 16)), Some(100.0));
        assert_eq!(amd(raw | (2 << 16)), Some(100.0));
    }
    #[test]
    fn no_guessed_tjmax() {
        assert_eq!(intel(100 << 16, (1 << 31) | (35 << 16)), Some(65.0));
        assert_eq!(intel(0, 1 << 31), None);
        assert_eq!(intel(100 << 16, 0), None);
    }
}
