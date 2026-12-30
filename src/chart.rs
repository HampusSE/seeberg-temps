use crate::{draw::*, model::Trace};

pub fn number(c: f64, fahrenheit: bool) -> f64 {
    if fahrenheit { c * 1.8 + 32.0 } else { c }
}
pub fn unit(fahrenheit: bool) -> &'static str {
    if fahrenheit { "°F" } else { "°C" }
}
pub fn value(c: Option<f64>, fahrenheit: bool) -> String {
    c.map_or_else(
        || "–".into(),
        |v| format!("{:.1}", number(v, fahrenheit)).replace('.', ","),
    )
}
pub fn bounds(min: f64, max: f64) -> (f64, f64) {
    let step = ((max - min + 4.0) / 10.0).ceil().max(1.0) * 5.0;
    let mid = ((min + max) / 2.0 / 5.0).round() * 5.0;
    let range = step.max((mid - min).max(max - mid).ceil() + 1.0);
    (mid - range, mid + range)
}
pub struct Chart {
    pub now: u64,
    pub span: u64,
    pub interval: u64,
    pub fahrenheit: bool,
    pub accent: Color,
}
impl Chart {
    pub fn draw(&self, f: &Frame, a: Rect, t: &Trace) {
        let p = f.p;
        let (start, span) = (self.now as f64 - self.span as f64, self.span as f64);
        let points = t
            .history
            .iter()
            .filter(|(at, _)| *at as f64 >= start)
            .copied();
        let values = points
            .clone()
            .filter_map(|(_, n)| n.map(|v| number(v, self.fahrenheit)));
        let Some((lo, hi)) = values
            .map(|v| (v, v))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        else {
            f.center(a, "Väntar på mätvärden", regular(14), p.muted);
            return;
        };
        let (low, high) = bounds(lo, hi);
        let x = |at: u64| a.x as f32 + (((at as f64 - start) / span) * a.w as f64) as f32;
        let y = |v: f64| {
            a.y as f32 + ((high - number(v, self.fahrenheit)) / (high - low) * a.h as f64) as f32
        };
        for i in 0..=2 {
            let ypos = a.y + a.h * i / 2;
            let tick = high - (high - low) * f64::from(i) / 2.;
            f.hline(a.x, ypos, a.w, p.line);
            f.right(
                r(a.right() + 3, ypos - 10, 32, 20),
                &format!("{tick:.0}°"),
                regular(12),
                p.muted,
            );
        }
        let period = if self.span == 60 {
            "−1 min"
        } else {
            "−5 min"
        };
        f.text(r(a.x, a.bottom() + 6, 70, 19), period, regular(12), p.muted);
        f.right(
            r(a.right() - 44, a.bottom() + 6, 44, 19),
            "Nu",
            regular(12),
            p.muted,
        );
        let mut path = Vec::new();
        let flush = |path: &mut Vec<(f32, f32)>| {
            if path.len() > 1 {
                let mut area = path.clone();
                area.push((path.last().unwrap().0, a.bottom() as f32));
                area.push((path[0].0, a.bottom() as f32));
                f.polygon(&area, self.accent, 24);
                f.line(path, self.accent, 1.9);
            } else if let Some(q) = path.first() {
                f.circle(q.0, q.1, 2.4, self.accent, 0.);
            }
            path.clear();
        };
        let mut last = None;
        let mut near: Option<(u64, f64)> = None;
        for (at, v) in points {
            if last.is_some_and(|prev| at > prev + self.interval * 2 + 1) {
                flush(&mut path);
            }
            if let Some(v) = v {
                path.push((x(at), y(v)));
                if near
                    .is_none_or(|(a, _)| (x(at) - f.mx as f32).abs() < (x(a) - f.mx as f32).abs())
                {
                    near = Some((at, v));
                }
            } else {
                flush(&mut path)
            }
            last = Some(at);
        }
        flush(&mut path);
        if let Some(v) = t.sample.value {
            f.circle(x(self.now), y(v), 6., mix(p.card, self.accent, 24), 0.);
            f.circle(x(self.now), y(v), 3.4, self.accent, 0.);
        }
        if f.hot(a)
            && let Some((at, v)) = near
            && (x(at) - f.mx as f32).abs() < 18.
        {
            let tx = x(at) as i32;
            f.fill(r(tx, a.y, 1, a.h), mix(p.card, self.accent, 50));
            f.circle(x(at), y(v), 4., self.accent, 0.);
            let age = self.now.saturating_sub(at);
            let text = format!(
                "{} {}   ·   −{} s",
                value(Some(v), self.fahrenheit),
                unit(self.fahrenheit),
                age
            );
            let w = f.measure(&text, bold(12)) + 24;
            let bubble = r(
                (tx - w / 2).clamp(a.x, (a.right() - w).max(a.x)),
                a.y - 15,
                w,
                26,
            );
            f.round(bubble, 5, p.ink, None);
            f.center(bubble, &text, bold(12), p.bg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_before_rounding() {
        assert_eq!(value(Some(32.0), true), "89,6");
        assert_eq!(value(None, true), "–");
    }
    #[test]
    fn contains_entire_curve() {
        for (a, b) in [
            (-5., 101.),
            (50., 50.),
            (67.2, 74.9),
            (23., 114.),
            (-32., -21.),
        ] {
            let (lo, hi) = bounds(a, b);
            assert!(lo < a && hi > b && hi - lo >= 10.);
        }
    }
}
