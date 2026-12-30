#![windows_subsystem = "windows"]
// Reuse the native shell, renderer and typography from the portable viewer.
#[path = "../src/draw.rs"]
mod draw;
#[path = "../src/icons.rs"]
mod icons;
mod payload;
mod plan;
mod platform;
mod screen;
#[allow(dead_code)]
#[path = "../src/ui.rs"]
mod ui;

fn main() {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let mut args = std::env::args_os().skip(1);
    if let Some(first) = args.next() {
        if args.next().is_none()
            && let Some(cpu) = first.to_str().and_then(plan::parse)
        {
            std::process::exit(plan::exit_code(platform::apply(cpu)) as i32);
        }
        std::process::exit(87);
    }
    ui::run(screen::Setup::new());
}

#[cfg(test)]
fn app_for_test() -> impl ui::App {
    screen::Setup::example()
}
