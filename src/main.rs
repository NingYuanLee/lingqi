#![windows_subsystem = "windows"]

mod animation;
mod atlas;
mod bluetooth;
mod battery_badge;
mod calendar;
mod material;
mod codex;
mod dock;
mod overlay;
mod performance;
mod pet;
mod posture;
mod screen;
mod settings;
mod silhouette;
mod tray;
mod theme;
mod ui;
mod weather;
mod weather_icon;

pub(crate) fn region_debug_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::args_os().skip(1).any(|arg| arg == "--debug-regions"))
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn main() {
    if let Err(error) = ui::run() {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                wide(&error).as_ptr(),
                wide("灵栖").as_ptr(),
                0x10,
            );
        }
    }
}
