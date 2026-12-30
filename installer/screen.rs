use crate::{
    draw::*,
    icons::Icon,
    plan::{Done, Failure, Result},
    platform,
    ui::{App, Event, TOP},
};
use seeberg_temps::sensor;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
const TOGGLE: usize = 120;
const INSTALL: usize = 121;
const EXIT: usize = 122;
const OPEN: usize = 123;
const BACK: usize = 124;
const WIDTH: i32 = 660;
const HEIGHT: i32 = 514;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Choose,
    Working,
    Done(Done, Option<f64>),
    Failed(Failure),
    LaunchFailed,
}
type Completion = Result<(Done, Option<f64>)>;

// The driver may still be finishing device enumeration. A new helper request
// on each attempt avoids the viewer's normal 30 s back-off on the first read.
fn check_reading(
    state: Done,
    cpu: bool,
    mut query: impl FnMut() -> ResultReading,
    mut wait: impl FnMut(),
) -> Option<f64> {
    if state != Done::Installed || !cpu {
        return None;
    }
    for i in 0..3 {
        if i != 0 {
            wait();
        }
        match query() {
            Ok(value) => return Some(value),
            Err(sensor::Fault::Unsupported | sensor::Fault::Access) => break,
            Err(_) => (),
        }
    }
    None
}
type ResultReading = std::result::Result<f64, sensor::Fault>;

pub struct Setup {
    cpu: bool,
    has_driver: Option<bool>,
    installed: bool,
    had_helper: bool,
    elevated: bool,
    close: bool,
    page: Page,
    step: i32,
    worker: Option<Receiver<Completion>>,
}
impl Setup {
    pub fn new() -> Self {
        let installed = platform::installed();
        let had_helper = platform::helper();
        Self {
            cpu: !installed || had_helper,
            installed,
            had_helper,
            has_driver: sensor::driver_installed().ok(),
            elevated: platform::admin(),
            close: false,
            page: Page::Choose,
            step: 0,
            worker: None,
        }
    }
    #[cfg(test)]
    pub fn example() -> Self {
        Self {
            cpu: true,
            installed: false,
            had_helper: false,
            has_driver: Some(false),
            elevated: false,
            close: false,
            page: Page::Choose,
            step: 0,
            worker: None,
        }
    }
    fn begin(&mut self) {
        if self.page != Page::Choose || self.worker.is_some() {
            return;
        }
        let (send, recv) = mpsc::channel();
        let cpu = self.cpu;
        self.page = Page::Working;
        self.worker = Some(recv);
        std::thread::spawn(move || {
            let result = platform::request(cpu).map(|state| {
                let reading = check_reading(state, cpu, sensor::check_helper, || {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                });
                (state, reading)
            });
            let _ = send.send(result);
        });
    }
    fn tick(&mut self) {
        let Some(recv) = self.worker.as_ref() else {
            return;
        };
        self.step = (self.step + 1) % 24;
        self.page = match recv.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Page::Failed(Failure::Verify),
            Ok(Ok((result, t))) => Page::Done(result, t),
            Ok(Err(f)) => Page::Failed(f),
        };
        self.worker = None;
    }
    fn choose(&self, f: &mut Frame, a: Rect) {
        let p = f.p;
        let x = a.x;
        let y = a.y;
        let w = a.w;
        f.text(
            r(x, y, w - 96, 37),
            if self.installed {
                "Ändra Seeberg Temps"
            } else {
                "Installera Seeberg Temps"
            },
            bold(26),
            p.ink,
        );
        let tag = r(a.right() - 82, y + 6, 82, 26);
        f.round(tag, 5, p.card, Some(p.line));
        f.center(
            tag,
            concat!("v", env!("CARGO_PKG_VERSION")),
            bold(13),
            p.mint,
        );
        f.text(
            r(x, y + 41, w, 25),
            "Windows x64     ·     Alla användare     ·     Fungerar offline",
            regular(14),
            p.muted,
        );
        let card = r(x, y + 86, w, 188);
        f.panel(card);
        let row = r(x + 5, card.y + 5, w - 10, 81);
        f.icon(Icon::Wave, row.x + 30, row.y + 37, 23, p.mint);
        f.text(
            r(x + 64, row.y + 10, w - 152, 25),
            "Seeberg Temps",
            bold(16),
            p.ink,
        );
        f.text(
            r(x + 64, row.y + 38, w - 118, 25),
            "Temperaturer i realtid, historik och kompakt vy.",
            regular(14),
            p.body,
        );
        f.right(
            r(a.right() - 107, row.y + 10, 84, 25),
            "Ingår",
            bold(13),
            p.muted,
        );
        f.hline(card.x + 19, card.y + 85, w - 38, p.line);

        let opt = r(x + 5, card.y + 90, w - 10, 93);
        let hot = f.hit(TOGGLE, opt, "Välj eller välj bort CPU-stöd");
        if self.cpu || hot {
            f.round(opt, 6, if self.cpu { p.selected } else { p.hover }, None);
        }
        if f.focus == TOGGLE {
            f.round(
                opt,
                6,
                if self.cpu { p.selected } else { p.hover },
                Some(p.brand),
            );
        }
        f.icon(Icon::Cpu, opt.x + 30, opt.y + 44, 24, p.brand);
        f.text(
            r(x + 64, opt.y + 11, w - 115, 26),
            "CPU-temperatur",
            bold(16),
            p.ink,
        );
        let details = if !self.cpu && self.had_helper {
            "Hjälptjänsten tas bort. En redan installerad PawnIO-drivrutin finns kvar."
        } else if !self.cpu {
            "Avmarkerat. Installationen lägger inte till någon drivrutin eller hjälptjänst."
        } else if self.has_driver.is_none() {
            "Windows behöver kontrollera drivrutinen med administratörsbehörighet. PawnIO 2.2.0 ingår."
        } else if self.has_driver == Some(true) {
            "Använder befintlig PawnIO. En liten hjälptjänst läser endast temperaturen när Temps ber om den."
        } else {
            "Installerar den signerade drivrutinen PawnIO 2.2.0 och en liten hjälptjänst som körs vid behov."
        };
        f.wrap(
            r(x + 64, opt.y + 40, w - 132, 46),
            details,
            regular(14),
            p.body,
        );
        let box_ = r(opt.right() - 43, opt.y + 34, 21, 21);
        f.round(
            box_,
            5,
            if self.cpu { p.brand } else { p.bg },
            Some(if self.cpu { p.brand } else { p.muted }),
        );
        if self.cpu {
            f.icon(Icon::Check, box_.x + 10, box_.y + 10, 16, p.on_brand);
        }
        f.icon(Icon::Shield, x + 12, y + 306, 18, p.muted);
        let notice = if self.cpu {
            "Windows ber om behörighet vid installationen. PawnIO kan användas av flera appar och avinstalleras separat."
        } else if self.had_helper {
            "CPU-stödet kan läggas till igen genom att köra installationen på nytt."
        } else {
            "Bara Temps installeras. Du kan lägga till CPU-stöd senare genom att köra installationen på nytt."
        };
        f.wrap(r(x + 32, y + 296, w - 38, 50), notice, regular(13), p.muted);
        f.hline(x, y + 358, w, p.line);
        f.button(
            EXIT,
            r(a.right() - 258, y + 375, 106, 38),
            "Avbryt",
            Style::Plain,
        );
        f.button(
            INSTALL,
            r(a.right() - 140, y + 375, 140, 38),
            if self.installed {
                "Verkställ"
            } else {
                "Installera"
            },
            Style::Solid,
        );
    }
    fn outcome(&self, f: &mut Frame, a: Rect) {
        let p = f.p;
        let (ic, color, title, body) = match self.page {
            Page::Working => {
                let text = if self.cpu {
                    "Godkänn frågan i Windows. Vi kontrollerar drivrutinen, installerar Temps och provar CPU-sensorn."
                } else {
                    "Godkänn frågan i Windows. Vi installerar appen och lägger till den i Start-menyn."
                };
                (Icon::Cpu, p.brand, "Installerar Seeberg Temps", text.into())
            }
            Page::Failed(e) => {
                let title = if e == Failure::Cancelled {
                    "Installationen avbröts"
                } else {
                    "Installationen kunde inte slutföras"
                };
                (Icon::Warn, p.amber, title, e.detail())
            }
            Page::LaunchFailed => (
                Icon::Info, p.amber, "Öppna Temps från Start-menyn",
                "Installationen är klar. Öppna Seeberg Temps som vanlig användare från Start-menyn.".into(),
            ),
            Page::Done(Done::Restart, _) => (
                Icon::Refresh, p.amber, "Starta om när det passar",
                "Windows behöver en omstart för att slutföra installationen. Spara ditt arbete och starta om själv.".into(),
            ),
            Page::Done(Done::Installed, None) if self.cpu => (
                Icon::Info, p.amber, "Temps är installerat",
                "CPU-stödet är installerat men sensorn gav inget värde. Öppna Sensorkällor med F1 i Temps för mer information.".into(),
            ),
            Page::Done(Done::Installed, t) => {
                let text = if let Some(value) = t {
                    let degrees = format!("{value:.1}").replace('.', ",");
                    format!("CPU-sensorn svarar med {degrees} °C. Du hittar Seeberg Temps i Start-menyn.")
                } else {
                    "Du hittar Seeberg Temps i Start-menyn. CPU-stödet kan läggas till när du vill.".into()
                };
                (Icon::Check, p.mint, "Klart att använda", text)
            }
            Page::Choose => unreachable!(),
        };
        let cx = a.x + a.w / 2;
        let y = a.y;
        f.circle(cx as f32, (y + 98) as f32, 37., mix(p.bg, color, 12), 0.);
        f.icon(ic, cx, y + 98, 34, color);
        f.center(r(a.x, y + 154, a.w, 44), title, bold(24), p.ink);
        let box_ = r(a.x + 29, y + 217, a.w - 58, 98);
        f.panel(box_);
        f.wrap(box_.inset(22, 21), &body, regular(15), p.body);
        if self.page == Page::Working {
            let tx = a.x + 29;
            f.round(r(tx, y + 345, a.w - 58, 4), 2, p.line, None);
            let progress = 12 - (self.step - 12).abs();
            f.round(
                r(tx + (a.w - 161) * progress / 12, y + 345, 103, 4),
                2,
                p.mint,
                None,
            );
            return;
        }
        f.hline(a.x, y + 358, a.w, p.line);
        let can_open = matches!(self.page, Page::Done(Done::Installed, _)) && !self.elevated;
        let failed = matches!(self.page, Page::Failed(_));
        if can_open || failed {
            f.button(
                EXIT,
                r(a.right() - 258, y + 375, 106, 38),
                "Stäng",
                Style::Plain,
            );
            f.button(
                if can_open { OPEN } else { BACK },
                r(a.right() - 140, y + 375, 140, 38),
                if can_open { "Starta Temps" } else { "Tillbaka" },
                Style::Solid,
            );
        } else {
            f.button(
                EXIT,
                r(a.right() - 140, y + 375, 140, 38),
                "Stäng",
                Style::Solid,
            );
        }
    }
}
impl App for Setup {
    fn product(&self) -> &'static str {
        "Temps Setup"
    }
    fn dimensions(&self) -> (i32, i32, i32, i32) {
        (WIDTH, HEIGHT, 610, 500)
    }
    fn render(&self, f: &mut Frame) {
        let width = (f.w - 56).min(655);
        let a = r((f.w - width) / 2, TOP + (f.h - TOP - 413) / 2, width, 413);
        match self.page {
            Page::Choose => self.choose(f, a),
            _ => self.outcome(f, a),
        }
    }
    fn close_ok(&self) -> bool {
        self.worker.is_none()
    }
    fn wants_close(&self) -> bool {
        self.close
    }
    fn tick_ms(&self) -> u32 {
        if self.worker.is_some() { 100 } else { 0 }
    }
    fn event(&mut self, ev: Event) -> bool {
        if matches!(ev, Event::Tick) {
            self.tick();
            return true;
        }
        if self.worker.is_some() {
            return false;
        }
        match ev {
            Event::Click(TOGGLE) if self.page == Page::Choose => self.cpu = !self.cpu,
            Event::Click(INSTALL) => self.begin(),
            Event::Click(BACK) if matches!(self.page, Page::Failed(_)) => *self = Self::new(),
            Event::Click(OPEN)
                if matches!(self.page, Page::Done(Done::Installed, _)) && !self.elevated =>
            {
                if platform::launch_app().is_ok() {
                    self.close = true;
                } else {
                    self.page = Page::LaunchFailed;
                }
            }
            Event::Click(EXIT) | Event::Key(VK_ESCAPE, _) => self.close = true,
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui;

    #[test]
    fn setup_checks_only_a_requested_and_installed_helper() {
        for (state, cpu) in [(Done::Restart, true), (Done::Installed, false)] {
            assert_eq!(
                check_reading(state, cpu, || panic!("unexpected read"), || panic!()),
                None
            );
        }
        let mut readings = [Err(sensor::Fault::Service), Ok(48.625)].into_iter();
        let mut waits = 0;
        let value = check_reading(
            Done::Installed,
            true,
            || readings.next().unwrap(),
            || waits += 1,
        );
        assert_eq!(value, Some(48.625));
        assert_eq!(waits, 1);
        let result = check_reading(
            Done::Installed,
            true,
            || Err(sensor::Fault::Unsupported),
            || panic!(),
        );
        assert_eq!(result, None);
        let mut calls = 0;
        let result = check_reading(
            Done::Installed,
            true,
            || {
                calls += 1;
                Err(sensor::Fault::Driver)
            },
            || {},
        );
        assert_eq!(calls, 3);
        assert_eq!(result, None);
    }
    #[test]
    fn test_build_never_elevates_and_allows_retry() {
        let mut app = Setup::example();
        app.event(Event::Click(INSTALL));
        assert!(!app.close_ok());
        assert_eq!(app.page, Page::Working);
        app.event(Event::Click(EXIT));
        app.event(Event::Click(TOGGLE));
        assert!(app.cpu && !app.wants_close());
        let max = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !app.close_ok() && std::time::Instant::now() < max {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.event(Event::Tick);
        }
        assert_eq!(app.page, Page::Failed(Failure::Access(5)));
        assert!(app.close_ok());
        app.event(Event::Click(BACK));
        assert_eq!(app.page, Page::Choose);
    }
    #[test]
    fn only_a_click_can_request_setup() {
        let mut a = Setup::example();
        assert!(a.cpu);
        a.event(Event::Click(TOGGLE));
        assert!(!a.cpu);
        a.event(Event::Key(13, false));
        assert!(a.worker.is_none());
        a.event(Event::Click(EXIT));
        assert!(a.wants_close());
    }
    #[test]
    fn preview() {
        let mut a = Setup::example();
        ui::preview(&a, "setup", WIDTH, HEIGHT, false, 1.);
        a.cpu = false;
        ui::preview(&a, "setup-basic", 610, 500, true, 1.25);
        a.cpu = true;
        a.installed = true;
        a.has_driver = Some(true);
        a.had_helper = true;
        ui::preview(&a, "setup-existing", 610, 500, false, 1.);
        for (page, name) in [
            (Page::Working, "progress"),
            (Page::Done(Done::Installed, Some(49.5)), "success"),
            (Page::Done(Done::Installed, None), "missing"),
            (Page::Done(Done::Restart, None), "restart"),
            (Page::Failed(Failure::Driver(1603)), "failure"),
        ] {
            a.page = page;
            ui::preview(&a, &format!("setup-{name}"), 610, 500, false, 1.);
        }
    }
}
