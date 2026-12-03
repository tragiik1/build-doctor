//! Mouse side buttons as campaign keys. Windows has no hotkey for a mouse
//! button, so while a route runs with one chosen, a low-level mouse hook
//! watches for it. The hook only looks: every click goes on to the game
//! unchanged, nothing is sent to the game and nothing is read but which
//! button went down. While a key is being chosen in Settings, the hook
//! also tells the page which side button was pressed.

use tauri::AppHandle;

/// The names a side button is stored under: back (4) and forward (5).
pub const BUTTONS: [&str; 2] = ["Mouse4", "Mouse5"];

/// Windows' number for a side button (XBUTTON1, XBUTTON2), or None for a
/// keyboard key.
pub fn button(key: &str) -> Option<u16> {
    match key {
        "Mouse4" => Some(1),
        "Mouse5" => Some(2),
        _ => None,
    }
}

/// Watches for the side buttons that move the route on and back; `None`
/// for both stops watching (unless a key is being chosen).
pub fn watch(app: &AppHandle, next: Option<u16>, back: Option<u16>) {
    imp::watch(app, Some((next, back)));
}

/// While a key is being chosen in Settings, a side button press is sent
/// to the page instead of moving the route.
pub fn choosing(app: &AppHandle, on: bool) {
    imp::choosing(app, on);
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
    use std::sync::{Mutex, OnceLock};
    use tauri::{AppHandle, Emitter};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW,
        PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_QUIT,
        WM_XBUTTONDOWN,
    };

    static APP: OnceLock<AppHandle> = OnceLock::new();
    // 0: no button. Read by the hook on every mouse event, so kept lock-free.
    static NEXT: AtomicU16 = AtomicU16::new(0);
    static BACK: AtomicU16 = AtomicU16::new(0);
    static CHOOSING: AtomicBool = AtomicBool::new(false);
    /// The event the main window gets with a side button's name, while a
    /// key is being chosen.
    const CHOSEN: &str = "side-button";
    // The thread that holds the hook, while there is one.
    static THREAD: Mutex<Option<u32>> = Mutex::new(None);

    pub fn choosing(app: &AppHandle, on: bool) {
        CHOOSING.store(on, Ordering::SeqCst);
        watch(app, None);
    }

    /// Sets the route's buttons (when given) and holds the hook exactly
    /// while something needs it.
    pub fn watch(app: &AppHandle, buttons: Option<(Option<u16>, Option<u16>)>) {
        let _ = APP.set(app.clone());
        if let Some((next, back)) = buttons {
            NEXT.store(next.unwrap_or(0), Ordering::SeqCst);
            BACK.store(back.unwrap_or(0), Ordering::SeqCst);
        }
        let wanted = NEXT.load(Ordering::SeqCst) != 0
            || BACK.load(Ordering::SeqCst) != 0
            || CHOOSING.load(Ordering::SeqCst);
        let Ok(mut thread) = THREAD.lock() else {
            return;
        };
        match (wanted, *thread) {
            (true, None) => *thread = start(),
            (false, Some(id)) => {
                // SAFETY: posts a message to a thread id this module made.
                unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
                *thread = None;
            }
            _ => {}
        }
    }

    /// Hooks the mouse on a thread of its own (a low-level hook is called
    /// on the thread that set it, which must pump messages), and gives
    /// that thread's id, or None if Windows refused the hook.
    fn start() -> Option<u32> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: plain Win32 calls with valid pointers to a local MSG;
            // the hook is removed on the same thread that set it.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                // Makes this thread's message queue, so the quit message
                // posted later has somewhere to go.
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let hook = SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(on_mouse),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                if hook.is_null() {
                    eprintln!("The mouse buttons cannot be watched: Windows refused the hook.");
                    let _ = tx.send(None);
                    return;
                }
                let _ = tx.send(Some(GetCurrentThreadId()));
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(hook);
            }
        });
        rx.recv().ok().flatten()
    }

    /// Called by Windows for every mouse event. Must return quickly
    /// (Windows drops a slow hook), so the step runs on another thread.
    unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && wparam == WM_XBUTTONDOWN as WPARAM {
            // SAFETY: for WH_MOUSE_LL, lparam points to an MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            let button = (info.mouseData >> 16) as u16;
            if CHOOSING.load(Ordering::SeqCst) {
                let name = match button {
                    1 => Some("Mouse4"),
                    2 => Some("Mouse5"),
                    _ => None,
                };
                if let (Some(name), Some(app)) = (name, APP.get()) {
                    let _ = app.emit_to("main", CHOSEN, name);
                }
                // SAFETY: forwards the event unchanged.
                return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
            }
            let step = if button == NEXT.load(Ordering::SeqCst) {
                Some(true)
            } else if button == BACK.load(Ordering::SeqCst) {
                Some(false)
            } else {
                None
            };
            if let (Some(next), Some(app)) = (step, APP.get()) {
                let app = app.clone();
                std::thread::spawn(move || crate::step_route(&app, next));
            }
        }
        // Always passed on: the click still reaches the game.
        // SAFETY: forwards the event unchanged, as every hook must.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod imp {
    use tauri::AppHandle;

    /// Mouse buttons are watched on Windows only.
    pub fn watch(_app: &AppHandle, _buttons: Option<(Option<u16>, Option<u16>)>) {}

    pub fn choosing(_app: &AppHandle, _on: bool) {}
}
