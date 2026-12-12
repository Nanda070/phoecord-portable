//! A simple message box (the launcher has no console and no window of its own).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Error,
    Warning,
}

pub const TITLE: &str = "PhoeCord Portable";

#[cfg(windows)]
pub fn message(kind: Kind, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_ICONWARNING, MB_OK, MessageBoxW,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (text, title) = (wide(text), wide(TITLE));
    let icon = match kind {
        Kind::Error => MB_ICONERROR,
        Kind::Warning => MB_ICONWARNING,
    };
    // SAFETY: both buffers are NUL-terminated and live for the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | icon,
        );
    }
}

#[cfg(not(windows))]
pub fn message(_kind: Kind, text: &str) {
    eprintln!("{TITLE}: {text}");
}
