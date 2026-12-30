//! Temperatures are degrees Celsius internally. Missing samples break graphs and never become zero.
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Cpu,
    Gpu,
    Disk,
    Board,
    Memory,
    Other,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "Processor",
            Self::Gpu => "Grafikkort",
            Self::Disk => "Lagring",
            Self::Board => "Moderkort",
            Self::Memory => "Minne",
            Self::Other => "Övrigt",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub label: String,
    pub source: &'static str,
    pub value: Option<f64>,
}
impl Sample {
    pub fn new(
        id: impl Into<String>,
        kind: Kind,
        name: impl Into<String>,
        label: impl Into<String>,
        source: &'static str,
        value: Option<f64>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            label: label.into(),
            source,
            value: value.filter(|t| t.is_finite() && (-60.0..=180.0).contains(t)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Trace {
    pub sample: Sample,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub history: VecDeque<(u64, Option<f64>)>,
    pub seen: u64,
}

impl Trace {
    pub fn new(sample: Sample) -> Self {
        Self {
            sample,
            low: None,
            high: None,
            history: VecDeque::new(),
            seen: 0,
        }
    }
    fn push(&mut self, time: u64) {
        if let Some(t) = self.sample.value {
            self.low = Some(self.low.unwrap_or(t).min(t));
            self.high = Some(self.high.unwrap_or(t).max(t));
        }
        // Replace duplicates on refresh. Keep at most five minutes of one-second samples.
        if self.history.back().is_some_and(|p| p.0 == time) {
            self.history.pop_back();
        }
        self.history.push_back((time, self.sample.value));
        while self
            .history
            .front()
            .is_some_and(|p| time.saturating_sub(p.0) > 300)
        {
            self.history.pop_front();
        }
    }
}

#[derive(Default)]
pub struct History {
    pub traces: BTreeMap<String, Trace>,
    pub now: u64,
}
impl History {
    pub fn update(&mut self, samples: Vec<Sample>, now: u64) {
        if now < self.now {
            return;
        }
        self.now = now;
        for t in self.traces.values_mut() {
            t.sample.value = None;
        }
        for s in samples.into_iter().take(512) {
            let t = self
                .traces
                .entry(s.id.clone())
                .or_insert_with(|| Trace::new(s.clone()));
            t.seen = now;
            t.sample = s;
        }
        self.traces.retain(|_, t| {
            t.push(now);
            // A "no sensor" placeholder has no history to preserve when a real source appears.
            t.seen == now || (t.low.is_some() && now.saturating_sub(t.seen) <= 30)
        });
    }
    pub fn reset(&mut self) {
        for t in self.traces.values_mut() {
            t.low = None;
            t.high = None;
            t.history.clear();
            t.push(self.now);
        }
    }
    pub fn rows(&self) -> Vec<&Trace> {
        let mut rows: Vec<_> = self.traces.values().collect();
        // Keep the overview useful on machines with dozens of per-core sensors.
        // Stable IDs break ties even for identical models and translated labels.
        rows.sort_by_cached_key(|t| {
            let s = &t.sample;
            let label = s.label.to_ascii_lowercase();
            let detail = match s.kind {
                Kind::Cpu => {
                    !(label.contains("package")
                        || label.contains("tctl")
                        || label == "cpu"
                        || label == "cpu die (average)")
                }
                Kind::Gpu => !matches!(label.as_str(), "gpu" | "gpu core" | "gpu temperature"),
                Kind::Disk => label.contains("sensor ") || label.contains("temperature "),
                _ => false,
            };
            (
                detail,
                s.kind,
                s.value.is_none(),
                s.name.as_str(),
                s.label.as_str(),
                s.id.as_str(),
            )
        });
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(id: &str, x: f64) -> Sample {
        Sample::new(id, Kind::Cpu, "CPU", "Package", "test", Some(x))
    }
    #[test]
    fn gaps_do_not_invent_minimums() {
        let mut h = History::default();
        h.update(vec![s("a", 43.)], 0);
        h.update(vec![], 1);
        assert_eq!(h.traces["a"].low, Some(43.));
        assert_eq!(h.traces["a"].sample.value, None);
        h.update(vec![s("a", 70.)], 2);
        assert_eq!(h.traces["a"].high, Some(70.));
        h.reset();
        assert_eq!(h.traces["a"].low, Some(70.));
        h.update(vec![], 35);
        assert!(h.traces.is_empty());
    }
    #[test]
    fn new_sensor_replaces_empty_placeholder_and_cores_follow_overview() {
        let mut h = History::default();
        h.update(
            vec![Sample::new(
                "none",
                Kind::Cpu,
                "CPU",
                "Package",
                "test",
                None,
            )],
            0,
        );
        let core = Sample::new("core", Kind::Cpu, "CPU", "Core 1", "test", Some(42.0));
        let gpu = Sample::new("gpu", Kind::Gpu, "GPU", "GPU", "test", Some(43.0));
        h.update(vec![core, gpu, s("pkg", 55.)], 1);
        assert_eq!(
            h.rows()
                .iter()
                .map(|t| t.sample.id.as_str())
                .collect::<Vec<_>>(),
            ["pkg", "gpu", "core"]
        );
    }
    #[test]
    fn bounded_history_and_independent_ids() {
        let mut h = History::default();
        for n in 0..500 {
            h.update(vec![s("b", 60.), s("a", 52.)], n);
        }
        assert_eq!(h.traces["b"].history.len(), 301);
        assert_eq!(h.rows()[0].sample.id, "a");
        assert_eq!(h.rows()[1].high, Some(60.));
        assert!(s("test", f64::NAN).value.is_none());
        assert!(s("test", 1000.).value.is_none());
    }
}
