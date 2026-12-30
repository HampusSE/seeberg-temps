use crate::{
    cpu::Cpu,
    gpu::Gpu,
    model::{Kind, Sample},
    shared::{self, Bridge},
    storage,
};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub interval: u64,
    pub paused: bool,
    pub reload: bool,
}
impl Default for Mode {
    fn default() -> Self {
        Self {
            interval: 2,
            paused: false,
            reload: false,
        }
    }
}
pub struct Reading {
    pub samples: Vec<Sample>,
    pub cpu_fault: Option<seeberg_temps::sensor::Fault>,
    pub at: Instant,
}
pub struct Monitor {
    pub data: Receiver<Reading>,
    pub control: Sender<Mode>,
}

struct Devices {
    cpu: Cpu,
    gpus: Vec<Gpu>,
    bridge: Option<Bridge>,
    last_wmi: Option<Instant>,
    disks: Vec<Sample>,
    last_disks: Option<Instant>,
}
impl Devices {
    fn new() -> Self {
        Self {
            cpu: Cpu::new(),
            gpus: Gpu::discover(),
            bridge: None,
            last_wmi: None,
            disks: vec![],
            last_disks: None,
        }
    }
    fn read(&mut self) -> Reading {
        let at = Instant::now();
        let mut extra = shared::hwinfo();
        if self.last_wmi.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.last_wmi = Some(Instant::now());
            self.bridge = Bridge::discover();
        }
        if let Some(b) = &self.bridge {
            extra.extend(b.read());
        }
        let mut result = Vec::new();
        let (cpu, cpu_fault) = self.cpu.sample();
        if cpu.value.is_some()
            || !extra
                .iter()
                .any(|s| s.kind == Kind::Cpu && s.value.is_some())
        {
            result.push(cpu);
        }
        result.extend(self.gpus.iter().map(Gpu::read));
        // Slow SMART polling separately from package and graphics sensors.
        if self.last_disks.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            self.disks = storage::sample();
            self.last_disks = Some(Instant::now());
        }
        result.extend(self.disks.iter().cloned());
        result.extend(extra);
        Reading {
            samples: result,
            at,
            cpu_fault,
        }
    }
}
impl Monitor {
    pub fn start() -> Self {
        let (control, commands) = mpsc::channel::<Mode>();
        let (send, data) = mpsc::sync_channel(2);
        std::thread::Builder::new()
            .name("Sensors".into())
            .spawn(move || {
                let mut cfg = Mode::default();
                let mut devices = Devices::new();
                loop {
                    if cfg.paused {
                        match commands.recv() {
                            Ok(c) => cfg = c,
                            Err(_) => break,
                        }
                        continue;
                    }
                    if cfg.reload {
                        devices = Devices::new();
                        cfg.reload = false;
                    }
                    let start = Instant::now();
                    if send.send(devices.read()).is_err() {
                        break;
                    }
                    let delay = Duration::from_secs(cfg.interval.clamp(1, 60))
                        .saturating_sub(start.elapsed());
                    match commands.recv_timeout(delay) {
                        Ok(c) => cfg = c,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            })
            .expect("sensor thread");
        Self { data, control }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receives_live_frame_then_can_pause() {
        let m = Monitor::start();
        let first = m.data.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!first.samples.is_empty());
        assert!(first.at.elapsed() < Duration::from_secs(10));
        m.control
            .send(Mode {
                paused: true,
                ..Mode::default()
            })
            .unwrap();
        assert!(m.data.recv_timeout(Duration::from_millis(120)).is_err());
        m.control
            .send(Mode {
                reload: true,
                ..Mode::default()
            })
            .unwrap();
        assert!(m.data.recv_timeout(Duration::from_secs(10)).is_ok());
    }
}
