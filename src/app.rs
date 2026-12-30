use crate::{
    chart::{Chart, unit, value},
    draw::*,
    icons::Icon,
    model::{History, Kind, Trace},
    monitor::{Mode, Monitor},
    ui::{self, App, BOTTOM, Event, TOP},
};
use seeberg_temps::sensor::Fault;
use std::time::Instant;
use windows_sys::Win32::{System::SystemInformation::GetLocalTime, UI::Input::KeyboardAndMouse::*};
const PAUSE: usize = 1;
const UNIT: usize = 2;
const INTERVAL: usize = 3;
const RESET: usize = 4;
const HELP: usize = 5;
const ONE: usize = 6;
const FIVE: usize = 7;
const COMPACT: usize = 8;
const REFRESH: usize = 9;
const HWI: usize = 10;
const PAWN: usize = 11;
const BACK: usize = 12;
const PIN: usize = 13;
const MINI_ROW: i32 = 47;
const MINI_HEIGHT: i32 = 385;
const MAIN_HEIGHT: i32 = 684;
const ROW: usize = 100;
const PAD: i32 = 21;
const ROW_H: i32 = 54;
const HERO: i32 = 184;
fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::Cpu => Icon::Cpu,
        Kind::Gpu => Icon::Gpu,
        Kind::Disk => Icon::Disk,
        Kind::Memory => Icon::Memory,
        Kind::Board => Icon::Board,
        Kind::Other => Icon::Temperature,
    }
}
fn accent(p: Palette, kind: Kind) -> Color {
    match kind {
        Kind::Cpu => p.brand,
        Kind::Gpu => p.mint,
        Kind::Disk => p.violet,
        Kind::Memory => p.amber,
        Kind::Board => p.brand,
        Kind::Other => p.body,
    }
}
fn short_name(name: &str) -> String {
    let mut s = name.to_owned();
    for suffix in [
        " 4-Core Processor",
        " 6-Core Processor",
        " 8-Core Processor",
        " 12-Core Processor",
        " 16-Core Processor",
        " 24-Core Processor",
        " 32-Core Processor",
        " 64-Core Processor",
    ] {
        if let Some(v) = s.strip_suffix(suffix) {
            s = v.to_owned();
            break;
        }
    }
    s.replace("(R)", "").replace("(TM)", "")
}

pub struct Temps {
    monitor: Option<Monitor>,
    cpu_fault: Option<Fault>,
    history: History,
    config: Mode,
    selected: String,
    start: usize,
    height: i32,
    begin: Instant,
    updated: Option<Instant>,
    stamp: String,
    span: u64,
    fahrenheit: bool,
    help: bool,
    compact: bool,
    pinned: bool,
    minimized: bool,
    stale: bool,
    message: Option<(String, Instant)>,
}
impl Temps {
    pub fn new() -> Self {
        let mut app = Self::empty();
        app.monitor = Some(Monitor::start());
        app
    }
    fn empty() -> Self {
        Self {
            monitor: None,
            cpu_fault: None,
            history: History::default(),
            config: Mode::default(),
            selected: String::new(),
            start: 0,
            height: MAIN_HEIGHT,
            begin: Instant::now(),
            updated: None,
            stamp: String::new(),
            span: 60,
            fahrenheit: false,
            help: false,
            compact: false,
            pinned: false,
            minimized: false,
            stale: false,
            message: None,
        }
    }
    fn table_y(&self) -> i32 {
        if self.compact {
            TOP + 64
        } else {
            TOP + 64 + HERO + 16
        }
    }
    fn visible(&self) -> usize {
        if self.compact && !self.help {
            return ((self.height - TOP - 52 - BOTTOM - 9) / MINI_ROW).max(1) as usize;
        }
        ((self.height - BOTTOM - self.table_y() - 59) / ROW_H).max(1) as usize
    }
    fn send(&self, reload: bool) {
        if let Some(m) = &self.monitor {
            let mut cfg = self.config;
            cfg.reload = reload;
            if self.minimized {
                cfg.interval = cfg.interval.max(10);
            }
            let _ = m.control.send(cfg);
        }
    }
    fn note(&mut self, s: &str) {
        self.message = Some((s.into(), Instant::now()));
    }
    fn current<'a>(&self, rows: &[&'a Trace]) -> Option<&'a Trace> {
        rows.iter()
            .copied()
            .find(|t| t.sample.id == self.selected)
            .or_else(|| rows.iter().copied().find(|t| t.sample.value.is_some()))
            .or_else(|| rows.first().copied())
    }
    fn sync_selection(&mut self) {
        let rows = self.history.rows();
        self.selected = self
            .current(&rows)
            .map(|t| t.sample.id.clone())
            .unwrap_or_default();
        self.start = self.start.min(rows.len().saturating_sub(self.visible()));
    }
    fn tick(&mut self) -> bool {
        let mut change = false;
        if self
            .message
            .as_ref()
            .is_some_and(|m| m.1.elapsed().as_secs() >= 4)
        {
            self.message = None;
            change = true;
        }
        if let Some(m) = &self.monitor {
            while let Ok(reading) = m.data.try_recv() {
                if self.config.paused {
                    continue;
                }
                let at = reading.at.saturating_duration_since(self.begin).as_secs();
                self.cpu_fault = reading.cpu_fault;
                self.history.update(reading.samples, at);
                self.updated = Some(reading.at);
                let mut local = windows_sys::Win32::Foundation::SYSTEMTIME::default();
                unsafe {
                    GetLocalTime(&mut local);
                }
                self.stamp = format!(
                    "{:02}:{:02}:{:02}",
                    local.wHour, local.wMinute, local.wSecond
                );
                self.stale = false;
                change = true;
            }
        }
        if !self.minimized
            && !self.config.paused
            && !self.stale
            && self
                .updated
                .is_some_and(|at| at.elapsed().as_secs() > self.config.interval * 3 + 4)
        {
            self.stale = true;
            self.history
                .update(Vec::new(), self.begin.elapsed().as_secs());
            change = true;
        }
        if change {
            self.sync_selection();
        }
        change && !self.minimized
    }
    fn choose(&mut self, n: usize) {
        let rows = self.history.rows();
        if let Some(t) = rows.get(n) {
            self.selected = t.sample.id.clone();
            if n < self.start {
                self.start = n
            }
            if n >= self.start + self.visible() {
                self.start = n + 1 - self.visible();
            }
        }
    }
    fn move_by(&mut self, d: i32) {
        let rows = self.history.rows();
        if rows.is_empty() {
            return;
        }
        let n = rows
            .iter()
            .position(|t| t.sample.id == self.selected)
            .unwrap_or_default();
        let to = (n as i32 + d).clamp(0, rows.len() as i32 - 1);
        self.choose(to as usize)
    }
    fn click(&mut self, id: usize) {
        match id {
            HELP | BACK => self.help = !self.help,
            PAUSE => {
                self.config.paused = !self.config.paused;
                self.send(false);
            }
            INTERVAL => {
                self.config.interval = match self.config.interval {
                    1 => 2,
                    2 => 5,
                    _ => 1,
                };
                self.send(false);
            }
            RESET => {
                self.history.reset();
                self.note("Min, max och kurvor nollställda");
            }
            UNIT => self.fahrenheit = !self.fahrenheit,
            PIN if self.compact => self.pinned = !self.pinned,
            COMPACT => {
                self.compact = !self.compact;
                self.sync_selection();
            }
            ONE => self.span = 60,
            FIVE => self.span = 300,
            REFRESH => {
                self.config.paused = false;
                self.send(true);
                self.help = false;
                self.note("Söker efter sensorer …");
            }
            HWI => {
                if !ui::launch("https://www.hwinfo.com/") {
                    self.note("Kunde inte öppna hwinfo.com")
                }
            }
            PAWN => {
                if !ui::launch("https://pawnio.eu/") {
                    self.note("Kunde inte öppna pawnio.eu")
                }
            }
            n if n >= ROW => {
                let index = n - ROW;
                if self
                    .history
                    .rows()
                    .get(index)
                    .is_some_and(|t| t.sample.value.is_none())
                {
                    self.help = true;
                } else {
                    self.choose(index)
                }
            }
            _ => {}
        }
    }
    fn header(&self, f: &mut Frame) {
        let p = f.p;
        let y = TOP + 15;
        f.text(r(PAD, TOP, 226, 64), "Temperaturer", bold(25), p.ink);
        let x = f.w - PAD;
        f.tool(
            HELP,
            r(x - 34, y, 34, 34),
            Icon::Info,
            "Sensorkällor och hjälp",
            false,
        );
        f.tool(
            COMPACT,
            r(x - 72, y, 34, 34),
            Icon::Wave,
            "Kompakt läge · G",
            false,
        );
        f.tool(
            RESET,
            r(x - 110, y, 34, 34),
            Icon::Reset,
            "Nollställ min, max och kurvor",
            false,
        );
        f.tool(
            PAUSE,
            r(x - 148, y, 34, 34),
            if self.config.paused {
                Icon::Play
            } else {
                Icon::Pause
            },
            if self.config.paused {
                "Fortsätt mäta · blanksteg"
            } else {
                "Pausa · blanksteg"
            },
            self.config.paused,
        );
        f.fill(r(x - 159, y + 7, 1, 20), p.line);
        let a = r(x - 227, y, 58, 34);
        let hot = f.hit(INTERVAL, a, "Byt mätintervall · 1, 2 eller 5 sekunder");
        f.round(a, 6, if hot { p.hover } else { p.field }, Some(p.line));
        f.icon(Icon::Clock, a.x + 14, y + 17, 14, p.muted);
        f.center(
            r(a.x + 23, y, 30, 34),
            &format!("{} s", self.config.interval),
            bold(13),
            p.body,
        );
        let a = r(x - 278, y, 43, 34);
        let hot = f.hit(UNIT, a, "Byt mellan Celsius och Fahrenheit");
        f.round(a, 6, if hot { p.hover } else { p.field }, Some(p.line));
        f.center(a, unit(self.fahrenheit), bold(14), p.body);
    }
    fn hero(&self, f: &mut Frame, t: &Trace) {
        let p = f.p;
        let a = r(PAD, TOP + 64, f.w - 2 * PAD, HERO);
        f.panel(a);
        let s = &t.sample;
        let col = accent(p, s.kind);
        let x = a.x + 21;
        let split = a.x + (a.w * 37 / 100).clamp(242, 420);
        let width = split - x - 12;
        f.icon(icon(s.kind), x + 10, a.y + 28, 21, col);
        f.text(
            r(x + 29, a.y + 15, width - 29, 26),
            s.kind.name(),
            bold(14),
            col,
        );
        let shown = value(s.value, self.fahrenheit);
        f.text(r(x - 2, a.y + 39, width, 73), &shown, bold(56), p.ink);
        let dx = f.measure(&shown, bold(56));
        if s.value.is_some() {
            f.text(
                r(x + dx + 5, a.y + 47, 51, 34),
                unit(self.fahrenheit),
                regular(25),
                p.muted,
            );
        }
        f.text(
            r(x, a.y + 112, width, 24),
            &short_name(&s.name),
            bold(15),
            p.ink,
        );
        f.text(
            r(x, a.y + 138, width, 24),
            &format!("{}  ·  {}", s.label, s.source),
            regular(13),
            p.muted,
        );
        let bx = a.right() - 125;
        let controls = r(bx, a.y + 13, 107, 28);
        f.round(controls, 6, p.bg, Some(p.weak));
        for (k, n, id) in [(0, 1, ONE), (1, 5, FIVE)] {
            let area = r(bx + 3 + k * 51, a.y + 16, 50, 22);
            let active = self.span == n * 60;
            let hot = f.hit(id, area, "");
            if active || hot {
                f.round(area, 4, if active { p.selected } else { p.hover }, None);
            }
            f.center(
                area,
                &format!("{n} min"),
                bold(12),
                if active { p.brand } else { p.muted },
            );
        }
        f.text(
            r(split, a.y + 13, (bx - split - 7).max(1), 28),
            "Historik",
            bold(13),
            p.body,
        );
        Chart {
            now: self.history.now,
            span: self.span,
            interval: self.config.interval,
            fahrenheit: self.fahrenheit,
            accent: col,
        }
        .draw(f, r(split, a.y + 60, a.right() - split - 59, 88), t);
    }
    fn list(&self, f: &mut Frame, rows: &[&Trace]) {
        let p = f.p;
        let y = self.table_y();
        let a = r(PAD, y, f.w - PAD * 2, f.h - BOTTOM - y - 13);
        f.panel(a);
        let col = (a.w / 8).clamp(77, 114);
        let last = a.right() - 23;
        let first = last - col * 2;
        f.text(r(a.x + 18, y + 1, 174, 38), "Komponent", bold(13), p.muted);
        for (i, key) in ["Nu", "Lägst", "Högst"].iter().enumerate() {
            f.right(
                r(first + i as i32 * col - col + 6, y + 1, col - 6, 38),
                key,
                bold(13),
                p.muted,
            );
        }
        f.hline(a.x + 1, y + 39, a.w - 2, p.line);
        let visible = self.visible();
        for (n, t) in rows.iter().enumerate().skip(self.start).take(visible) {
            let row = r(
                a.x + 5,
                y + 42 + (n - self.start) as i32 * ROW_H,
                a.w - 10,
                ROW_H - 2,
            );
            let s = &t.sample;
            let selected = s.id == self.selected;
            let color = accent(p, s.kind);
            let hint = if s.value.is_none() {
                "Visa hur du ansluter en sensor".into()
            } else if f.measure(&s.name, bold(14)) > first - col - row.x - 64 {
                format!("{} · {}", s.name, s.label)
            } else {
                String::new()
            };
            let hot = f.hit(ROW + n, row, &hint);
            if selected || hot {
                f.round(row, 5, if selected { p.selected } else { p.hover }, None);
            } else if n != self.start {
                f.hline(row.x + 13, row.y - 1, row.w - 26, p.weak);
            }
            if selected {
                f.round(r(row.x, row.y + 10, 3, row.h - 20), 1, p.brand, None);
            }
            let icon_c = if s.value.is_some() { color } else { p.muted };
            f.icon(icon(s.kind), row.x + 25, row.y + 26, 21, icon_c);
            let name = r(row.x + 49, row.y + 5, first - col - row.x - 60, 22);
            f.text(
                name,
                &short_name(&s.name),
                bold(14),
                if selected { p.ink } else { p.body },
            );
            let subtitle = if s.value.is_none() {
                format!("{}  ·  Ingen avläsning", s.kind.name())
            } else {
                format!("{}  ·  {}", s.label, s.source)
            };
            f.text(name.shift(0, 19), &subtitle, regular(12), p.muted);
            if s.value.is_none() && t.low.is_none() {
                f.right(
                    r(first - col + 5, row.y, 3 * col - 28, row.h),
                    "Anslut sensor",
                    bold(13),
                    p.brand,
                );
                f.icon(Icon::Right, last - 5, row.y + 26, 14, p.brand);
            } else {
                for (i, v) in [s.value, t.low, t.high].into_iter().enumerate() {
                    let val = if v.is_some() {
                        format!("{}°", value(v, self.fahrenheit))
                    } else {
                        "–".into()
                    };
                    f.right(
                        r(first + i as i32 * col - col + 4, row.y, col - 4, row.h),
                        &val,
                        if i == 0 { bold(16) } else { regular(15) },
                        if i == 0 { p.ink } else { p.body },
                    );
                }
            }
        }
        f.scroll_bar(
            r(a.right() - 7, y + 44, 4, a.h - 52),
            rows.len(),
            visible,
            self.start,
        );
    }

    fn mini(&self, f: &mut Frame, rows: &[&Trace]) {
        let p = f.p;
        f.text(r(17, TOP, 156, 48), "Temperaturer", bold(17), p.ink);
        let x = f.w - 13;
        let y = TOP + 8;
        f.tool(
            COMPACT,
            r(x - 32, y, 32, 32),
            Icon::Open,
            "Visa historik · G",
            true,
        );
        f.tool(
            PIN,
            r(x - 68, y, 32, 32),
            Icon::Pin,
            "Alltid överst · P",
            self.pinned,
        );
        f.tool(
            PAUSE,
            r(x - 104, y, 32, 32),
            if self.config.paused {
                Icon::Play
            } else {
                Icon::Pause
            },
            "Pausa eller fortsätt · blanksteg",
            self.config.paused,
        );
        let u = r(x - 153, y, 39, 32);
        let active = f.hit(UNIT, u, "Byt enhet");
        f.round(u, 5, if active { p.hover } else { p.field }, Some(p.line));
        f.center(u, unit(self.fahrenheit), bold(13), p.body);
        let a = r(10, TOP + 48, f.w - 20, f.h - BOTTOM - TOP - 57);
        f.panel(a);
        if rows.is_empty() {
            f.center(a, "Söker efter sensorer …", regular(14), p.muted)
        }
        for (i, t) in rows
            .iter()
            .enumerate()
            .skip(self.start)
            .take(self.visible())
        {
            let s = &t.sample;
            let b = r(
                a.x + 4,
                a.y + 3 + (i - self.start) as i32 * MINI_ROW,
                a.w - 8,
                MINI_ROW - 1,
            );
            let hot = f.hit(
                ROW + i,
                b,
                &format!("{} · {} · {}", s.name, s.label, s.source),
            );
            if hot {
                f.round(b, 5, p.hover, None)
            } else if i > self.start {
                f.hline(a.x + 13, b.y, a.w - 26, p.weak);
            }
            f.icon(
                icon(s.kind),
                b.x + 19,
                b.y + 23,
                18,
                if s.value.is_some() {
                    accent(p, s.kind)
                } else {
                    p.muted
                },
            );
            let text = r(b.x + 38, b.y + 3, b.w - 145, 22);
            f.text(text, &short_name(&s.name), bold(14), p.body);
            f.text(text.shift(0, 17), &s.label, regular(12), p.muted);
            let right = r(b.right() - 112, b.y, 97, b.h);
            if s.value.is_some() {
                f.right(
                    right,
                    &format!("{}°", value(s.value, self.fahrenheit)),
                    bold(19),
                    p.ink,
                );
            } else {
                f.right(right, "Anslut", bold(13), p.brand);
            }
        }
        f.scroll_bar(
            r(a.right() - 7, a.y + 6, 4, a.h - 12),
            rows.len(),
            self.visible(),
            self.start,
        );
    }
    fn cpu_help(&self) -> &'static str {
        match self.cpu_fault {
            None if self.updated.is_none() => {
                "Välj CPU-temperatur i Seeberg Temps Setup för inbyggd avläsning på många AMD- och Intel-processorer."
            }
            None => {
                "CPU-temperaturen läses direkt via PawnIO. Inget annat sensorprogram behöver vara igång."
            }
            Some(Fault::Missing) => {
                "Välj CPU-temperatur i Seeberg Temps Setup. Den signerade drivrutinen och hjälptjänsten ingår."
            }
            Some(Fault::NeedsHelper) => {
                "PawnIO finns. Välj CPU-temperatur i Seeberg Temps Setup för att läsa av processorn som vanlig användare."
            }
            Some(Fault::Access) => {
                "Windows nekade åtkomst till CPU-tjänsten. Reparera CPU-stödet med Seeberg Temps Setup."
            }
            Some(Fault::Driver) => {
                "PawnIO svarar inte. Starta om Windows om du nyss installerat drivrutinen och försök sedan igen."
            }
            Some(Fault::Service) => {
                "CPU-tjänsten svarar inte. Tryck F5 eller reparera CPU-stödet med Seeberg Temps Setup."
            }
            Some(Fault::Unsupported) => {
                "PawnIO saknar stöd för den här processorn eller modulen. En annan sensorkälla kan ge ett värde."
            }
            Some(Fault::Unavailable) => {
                "CPU-sensorn gav inget giltigt värde. Försök igen med F5 eller välj en annan källa."
            }
        }
    }
    fn sources(&self, f: &mut Frame) {
        let p = f.p;
        let x = PAD;
        f.tool(
            BACK,
            r(x, TOP + 15, 34, 34),
            Icon::Left,
            "Tillbaka · Esc",
            false,
        );
        f.text(r(x + 46, TOP, 320, 64), "Sensorkällor", bold(24), p.ink);
        f.button(
            REFRESH,
            r(f.w - x - 141, TOP + 15, 141, 34),
            "Sök efter sensorer",
            Style::Solid,
        );
        let y = TOP + 64;
        let a = r(x, y, f.w - 2 * x, f.h - y - BOTTOM - 14);
        f.panel(a);
        let h = ((a.h - 14) / 4).min(108);
        let cards = [
            (
                Icon::Temperature,
                "CPU via PawnIO",
                self.cpu_help(),
                PAWN,
                "pawnio.eu",
            ),
            (
                Icon::Monitor,
                "HWiNFO64",
                "Starta HWiNFO64 och slå på Shared Memory Support i inställningarna. Låt det vara öppet för fler mätpunkter.",
                HWI,
                "hwinfo.com",
            ),
            (
                Icon::Board,
                "LibreHardwareMonitor",
                "Om programmet delar temperaturer via WMI visas de automatiskt. Även OpenHardwareMonitor stöds.",
                0,
                "",
            ),
            (
                Icon::Gpu,
                "Grafikkort och lagring",
                "Windows läser grafikdrivrutinen och diskar med SMART. Lagring kontrolleras högst var tionde sekund.",
                0,
                "",
            ),
        ];
        for (i, (ic, title, body, id, link)) in cards.iter().enumerate() {
            let y = a.y + 7 + h * i as i32;
            if i > 0 {
                f.hline(x + 18, y, a.w - 36, p.line);
            }
            f.icon(*ic, x + 33, y + 25, 20, p.brand);
            let area = r(x + 59, y + 11, a.w - 185, 24);
            f.text(area, title, bold(15), p.ink);
            f.wrap(
                r(
                    area.x,
                    y + 36,
                    if *id == 0 { a.w - 90 } else { a.w - 196 },
                    h - 36,
                ),
                body,
                regular(13),
                p.muted,
            );
            if *id != 0 {
                let b = r(a.right() - 124, y + (h - 32) / 2, 104, 32);
                let hot = f.hit(*id, b, "Öppna webbplats i webbläsaren");
                f.round(b, 5, if hot { p.hover } else { p.field }, Some(p.line));
                f.center(r(b.x + 3, b.y, 79, b.h), link, bold(12), p.brand);
                f.icon(Icon::Open, b.right() - 15, b.y + 16, 13, p.brand);
            }
        }
        if a.h > 4 * h + 48 {
            f.text(
                r(x + 24, a.bottom() - 46, a.w - 48, 28),
                "CPU-tjänsten körs vid behov. Mätvärdena sparas bara i minnet.",
                regular(13),
                p.muted,
            );
        }
    }
    fn footer(&self, f: &Frame, rows: &[&Trace]) {
        let p = f.p;
        let y = f.h - BOTTOM;
        f.hline(0, y, f.w, p.line);
        let active = rows.iter().filter(|s| s.sample.value.is_some()).count();
        let (status, c) = if self.config.paused {
            ("Pausad", p.amber)
        } else if self.stale {
            ("Fördröjd", p.amber)
        } else if rows.is_empty() {
            ("Söker …", p.muted)
        } else if active == 0 {
            ("Inga värden", p.amber)
        } else {
            ("Mäter", p.mint)
        };
        f.dot(PAD + 3, y + 16, 3.4, c);
        if self.compact && !self.help {
            f.text(
                r(37, y, f.w - 153, BOTTOM),
                &format!("{status}   ·   {active} av {} mätpunkter", rows.len()),
                regular(12),
                p.muted,
            );
            f.right(
                r(f.w - 113, y, 92, BOTTOM),
                &self.stamp,
                regular(12),
                p.muted,
            );
            return;
        }
        let mut left = format!("{status}     ·     {active} av {} mätpunkter", rows.len());
        if let Some((note, _)) = &self.message {
            left = note.clone()
        }
        f.text(
            r(PAD + 15, y, f.w - 285, BOTTOM),
            &left,
            regular(12),
            p.muted,
        );
        if !self.stamp.is_empty() {
            f.right(
                r(f.w - 249, y, 249 - PAD, BOTTOM),
                &format!("Senast mätt   {}", self.stamp),
                regular(12),
                p.muted,
            );
        }
    }
}
impl App for Temps {
    fn product(&self) -> &'static str {
        "Temps"
    }
    fn dimensions(&self) -> (i32, i32, i32, i32) {
        if self.compact && !self.help {
            (432, MINI_HEIGHT, 398, 243)
        } else {
            (844, MAIN_HEIGHT, 668, 520)
        }
    }
    fn pinned(&self) -> bool {
        self.compact && !self.help && self.pinned
    }
    fn tick_ms(&self) -> u32 {
        if self.config.paused && self.message.is_none() {
            0
        } else if self.minimized {
            1000
        } else {
            250
        }
    }
    fn render(&self, f: &mut Frame) {
        let rows = self.history.rows();
        if self.help {
            self.sources(f)
        } else if self.compact {
            self.mini(f, &rows);
        } else {
            self.header(f);
            if let Some(t) = self.current(&rows) {
                self.hero(f, t);
                self.list(f, &rows);
            } else {
                let area = r(PAD, TOP + 64, f.w - PAD * 2, f.h - TOP - BOTTOM - 80);
                f.panel(area);
                f.center(area, "Söker efter sensorer …", regular(17), f.p.muted);
            }
        }
        self.footer(f, &rows);
    }
    fn hover_updates(&self, _x: i32, y: i32) -> bool {
        !self.help && !self.compact && (TOP + 64..TOP + 64 + HERO).contains(&y)
    }
    fn event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Tick => return self.tick(),
            Event::Resize(_, h) => {
                self.height = h;
                self.sync_selection();
            }
            Event::Minimize(v) => {
                self.minimized = v;
                self.send(false);
            }
            Event::Click(i) => self.click(i),
            Event::Wheel(d) if !self.help => {
                let max = self.history.traces.len().saturating_sub(self.visible());
                self.start = (self.start as i32 + d * 2).clamp(0, max as i32) as usize;
            }
            Event::Key(VK_F5, _) => self.click(REFRESH),
            Event::Key(VK_F1, _) => self.click(HELP),
            Event::Key(VK_ESCAPE, _) => self.help = false,
            Event::Key(k, _) if !self.help => match k {
                VK_DOWN => self.move_by(1),
                VK_UP => self.move_by(-1),
                VK_NEXT => self.move_by(self.visible() as i32),
                VK_PRIOR => self.move_by(-(self.visible() as i32)),
                VK_HOME => self.choose(0),
                VK_END => self.choose(self.history.traces.len().saturating_sub(1)),
                VK_SPACE => self.click(PAUSE),
                VK_R => self.click(RESET),
                VK_G => self.click(COMPACT),
                VK_P => self.click(PIN),
                VK_RETURN => {
                    if self
                        .current(&self.history.rows())
                        .is_some_and(|t| t.sample.value.is_none())
                    {
                        self.help = true;
                    }
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sample;
    fn demo() -> Temps {
        let mut a = Temps::empty();
        for sec in 0..=60 {
            let t = sec as f64;
            let v = 51.0
                + ((t / 6.0).sin() * 3.2)
                + (t * 1.7).sin() * 1.25
                + if (20..28).contains(&sec) { 4.2 } else { 0. };
            a.history.update(
                vec![
                    Sample::new(
                        "cpu",
                        Kind::Cpu,
                        "AMD Ryzen 7 7700X",
                        "CPU (Tctl)",
                        "PawnIO",
                        Some(v),
                    ),
                    Sample::new(
                        "gpu",
                        Kind::Gpu,
                        "AMD Radeon RX 7800 XT",
                        "GPU",
                        "WDDM",
                        Some(54. + (t / 7.).sin()),
                    ),
                    Sample::new(
                        "disk1",
                        Kind::Disk,
                        "Crucial MX500",
                        "SATA",
                        "ATA SMART",
                        Some(39.),
                    ),
                    Sample::new(
                        "disk2",
                        Kind::Disk,
                        "Samsung SSD 980 PRO",
                        "NVMe",
                        "NVMe SMART",
                        Some(49.),
                    ),
                    Sample::new(
                        "memory",
                        Kind::Memory,
                        "DDR5 · DIMM A2",
                        "DIMM",
                        "HWiNFO",
                        Some(41.5),
                    ),
                ],
                sec,
            );
        }
        a.sync_selection();
        a.stamp = "14:30:00".into();
        a
    }
    #[test]
    fn switch_rows_and_units_without_losing_history() {
        let mut a = demo();
        a.move_by(1);
        assert_eq!(a.selected, "gpu");
        a.click(UNIT);
        assert!(a.fahrenheit);
        assert!(a.history.traces["cpu"].history.len() > 1);
        a.click(RESET);
        assert_eq!(a.history.traces["cpu"].history.len(), 1);
    }
    #[test]
    fn snapshots() {
        let mut a = demo();
        assert_eq!(a.visible(), 5);
        ui::preview(&a, "temps-demo", 844, MAIN_HEIGHT, false, 1.);
        a.height = 520;
        ui::preview(&a, "temps-small", 668, 520, true, 1.);
        a.help = true;
        a.cpu_fault = Some(Fault::Missing);
        ui::preview(&a, "temps-help", 668, 520, false, 1.);
        a.cpu_fault = None;
        a.help = false;
        a.height = MAIN_HEIGHT;
        ui::preview(&a, "temps-light", 844, MAIN_HEIGHT, true, 1.5);
        a.click(COMPACT);
        a.height = MINI_HEIGHT;
        assert_eq!(a.visible(), 5);
        ui::preview(&a, "temps-compact", 432, MINI_HEIGHT, false, 1.);
        a.height = 243;
        ui::preview(&a, "temps-compact-small", 398, 243, true, 1.25);
    }
    #[test]
    #[ignore = "Read-only one minute sensor run for a real local preview"]
    fn minute_trace() {
        let mut a = Temps::new();
        let start = Instant::now();
        let mut frames = 0;
        let mut previous = None;
        while start.elapsed().as_secs() < 65 {
            a.tick();
            if a.updated != previous {
                frames += 1;
                previous = a.updated;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(frames >= 25, "Only {frames} frames in 65 seconds");
        println!("{frames} frames");
        for r in a.history.rows() {
            println!(
                "{:?} {} {:?} .. {:?}",
                r.sample.kind, r.sample.source, r.low, r.high
            );
        }
        ui::preview(&a, "temps-minute", 844, MAIN_HEIGHT, false, 1.);
    }
    #[test]
    fn actual_readings() {
        let mut a = Temps::new();
        for _ in 0..125 {
            a.tick();
            if !a.history.traces.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        assert!(!a.history.traces.is_empty());
        ui::preview(&a, "temps-live", 844, MAIN_HEIGHT, false, 1.);
    }
}
