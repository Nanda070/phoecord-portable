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
        MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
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
            MB_OK | MB_SETFOREGROUND | icon,
        );
    }
}

#[cfg(not(windows))]
pub fn message(_kind: Kind, text: &str) {
    eprintln!("{TITLE}: {text}");
}

/// OK / Cancel question. `true` for OK.
#[cfg(windows)]
pub fn confirm(text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONINFORMATION, MB_OKCANCEL, MB_SETFOREGROUND, MessageBoxW,
    };
    let (text, title) = (wide(text), wide(TITLE));
    // SAFETY: both buffers are NUL-terminated and live for the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OKCANCEL | MB_SETFOREGROUND | MB_ICONINFORMATION,
        ) == IDOK
    }
}

#[cfg(not(windows))]
pub fn confirm(text: &str) -> bool {
    eprintln!("{TITLE}: {text}");
    true
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A small window with one line of text, so a long first start does not look dead. It lives on
/// its own thread and goes when the value is dropped.
pub struct Progress {
    shared: std::sync::Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct Shared {
    text: std::sync::Mutex<String>,
    stop: std::sync::atomic::AtomicBool,
}

impl Progress {
    pub fn open(text: &str) -> Progress {
        let shared = std::sync::Arc::new(Shared {
            text: std::sync::Mutex::new(text.to_string()),
            stop: std::sync::atomic::AtomicBool::new(false),
        });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("progress window".into())
            .spawn(move || window(&theirs))
            .ok();
        Progress { shared, thread }
    }

    /// Shows `text`; the window follows within a moment.
    pub fn set(&self, text: &str) {
        if let Ok(mut t) = self.shared.text.lock() {
            *t = text.to_string();
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        self.shared
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The window: a plain top-level `STATIC` control (title bar, no buttons) and a message loop that
/// copies the shared text into it.
#[cfg(windows)]
fn window(shared: &Shared) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
        PeekMessageW, SetWindowTextW, TranslateMessage, WS_CAPTION, WS_VISIBLE,
    };
    const SS_CENTER: u32 = 0x1;
    const SS_CENTERIMAGE: u32 = 0x200;
    let first = shared.text.lock().map(|t| t.clone()).unwrap_or_default();
    let class = wide("STATIC");
    // SAFETY: NUL-terminated buffers that outlive the call; no parent, menu or instance.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            wide(&first).as_ptr(),
            WS_CAPTION | WS_VISIBLE | SS_CENTER | SS_CENTERIMAGE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            440,
            110,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    let mut shown = first;
    while !shared.stop.load(Ordering::Relaxed) {
        // SAFETY: `msg` is plain data filled by PeekMessageW; `hwnd` is this thread's window.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let now = shared.text.lock().map(|t| t.clone()).unwrap_or_default();
            if now != shown {
                SetWindowTextW(hwnd, wide(&now).as_ptr());
                shown = now;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    // SAFETY: the window belongs to this thread.
    unsafe { DestroyWindow(hwnd) };
}

#[cfg(not(windows))]
fn window(shared: &Shared) {
    while !shared.stop.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_progress_window_opens_updates_and_closes() {
        let p = Progress::open("one");
        p.set("two");
        std::thread::sleep(std::time::Duration::from_millis(150));
        drop(p);
    }
}
