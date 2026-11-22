//! The OS's own error box, for a launch whose graphics did not start: gpui cannot draw anything then,
//! so [`crate::startup_failure`]'s window is no use.

use std::sync::atomic::{AtomicBool, Ordering};

use ym_i18n::{Str, t, tf};

/// Set once the main window opened; from then on gpui draws every error itself.
static MAIN_WINDOW_OPEN: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicBool = AtomicBool::new(false);

/// A panic on the main thread before the main window opened is gpui failing to set up its platform
/// or renderer (DirectX, DirectWrite, Metal, Vulkan); install after the telemetry hook so the panic
/// is reported before the box blocks.
pub fn install_startup_hook() {
    let next = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        next(info);
        if !MAIN_WINDOW_OPEN.load(Ordering::Relaxed) && std::thread::current().name() == Some("main") {
            let payload = info.payload();
            let detail = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or_default();
            show_once(&message("R90049", detail));
        }
    }));
}

/// The OS's own error text, unlike every other error: a graphics failure is usually the machine's, and
/// its error code is what the user can look up. Only an error without text falls back to [code].
pub fn message(code: &str, detail: &str) -> String {
    if detail.is_empty() { tf(Str::ErrorGeneric, &[&code]) } else { detail.to_owned() }
}

pub fn main_window_opened() {
    MAIN_WINDOW_OPEN.store(true, Ordering::Relaxed);
}

/// Blocks until the user closes the box.
pub fn show_once(message: &str) {
    if !SHOWN.swap(true, Ordering::Relaxed) {
        show(t(Str::AppName), message);
    }
}

#[cfg(target_os = "windows")]
fn show(title: &str, message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    // SAFETY: a modal box with no owner window, over two owned wide strings that outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(message), &HSTRING::from(title), MB_OK | MB_ICONERROR) };
}

#[cfg(target_os = "macos")]
fn show(title: &str, message: &str) {
    use objc2_core_foundation::{CFString, CFUserNotification, kCFUserNotificationStopAlertLevel};
    let (title, message) = (CFString::from_str(title), CFString::from_str(message));
    CFUserNotification::display_notice(
        0.,
        kCFUserNotificationStopAlertLevel,
        None,
        None,
        None,
        Some(&title),
        Some(&message),
        None,
    );
}

/// No toolkit runs without the graphics that failed: whichever dialog tool the desktop ships.
#[cfg(target_os = "linux")]
fn show(title: &str, message: &str) {
    use std::process::Command;
    let shown = |command: &mut Command| command.status().is_ok_and(|status| status.success());
    let _ = shown(Command::new("zenity").args(["--error", "--title", title, "--text", message]))
        || shown(Command::new("kdialog").args(["--title", title, "--error", message]));
}
