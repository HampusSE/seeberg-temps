#![windows_subsystem = "windows"]
mod gpu;
mod model;
mod storage;
fn main() {
    ui::run(app::Temps::new());
}
mod app;
mod chart;
mod cpu;
mod draw;
mod icons;
mod monitor;
mod shared;
mod ui;
#[cfg(test)]
fn app_for_test() -> impl ui::App {
    app::Temps::new()
}
