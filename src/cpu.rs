use super::model::{Kind, Sample};
use seeberg_temps::sensor::{Fault, Sensor};

pub struct Cpu {
    sensor: Sensor,
    name: String,
}

impl Cpu {
    pub fn new() -> Self {
        let name = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
            .ok()
            .and_then(|k| k.get_value::<String, _>("ProcessorNameString").ok())
            .unwrap_or_else(|| "CPU".into())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            sensor: Sensor::discover(),
            name,
        }
    }
    pub fn sample(&mut self) -> (Sample, Option<Fault>) {
        let label = if self.sensor.amd {
            "CPU (Tctl)"
        } else {
            "CPU Package"
        };
        let reading = self.sensor.sample();
        (
            Sample::new(
                "cpu/0",
                Kind::Cpu,
                &self.name,
                label,
                "PawnIO",
                reading.ok(),
            ),
            reading.err(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_cpu() {
        let (s, fault) = Cpu::new().sample();
        assert_eq!(s.value.is_none(), fault.is_some());
        assert!(!s.name.is_empty());
    }
}
