//! Workstation-lock watcher (S2).
//!
//! Spawns a thread that waits on Windows session-change events
//! (`WTSRegisterSessionNotification` + a hidden message window) and
//! invokes the lock callback on `WTS_SESSION_LOCK`. Best-effort: any
//! failure logs and the thread exits — the vault defaults to locked
//! and the idle policy still applies, so a dead watcher weakens but
//! never breaks the S2 policy.

#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostQuitMessage,
    RegisterClassExW, TranslateMessage, CS_HREDRAW, CS_VREDRAW, MSG, WM_DESTROY, WNDCLASSEXW,
};

const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_LOCK: usize = 0x7;

/// Watcher handle. Dropping asks the thread to quit (best-effort).
pub struct SessionWatcher {
    stop: Arc<AtomicBool>,
    hwnd: HWND,
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if !self.hwnd.is_null() {
            // SAFETY: hwnd was created on the watcher thread as an
            // invisible message window; DestroyWindow is permitted
            // from any thread for top-level windows and posts
            // WM_DESTROY, which quits the loop.
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

/// Start watching for workstation-lock events. `on_lock` runs on the
/// watcher thread; keep it fast and non-blocking.
pub fn spawn<F>(on_lock: F) -> Option<SessionWatcher>
where
    F: Fn() + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    // HWND travels as usize (Send) and is cast back on the owner thread.
    let (tx, rx) = std::sync::mpsc::channel::<usize>();
    std::thread::Builder::new()
        .name("tessera-session-watch".to_owned())
        .spawn(move || run(stop_thread, tx, on_lock))
        .ok()?;
    let hwnd = rx.recv().ok()? as HWND;
    Some(SessionWatcher { stop, hwnd })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn run<F>(stop: Arc<AtomicBool>, tx: std::sync::mpsc::Sender<usize>, on_lock: F)
where
    F: Fn(),
{
    // SAFETY: buffers are stack-owned for the call duration; the
    // window procedure is a plain fn pointer; the loop pumps until
    // WM_QUIT / stop.
    unsafe {
        let class_name = wide("TesseraSessionWatch");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        if RegisterClassExW(&wc) == 0 {
            eprintln!("tessera: session watcher RegisterClassExW failed");
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide("Tessera session watch").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            eprintln!("tessera: session watcher CreateWindowExW failed");
            return;
        }
        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
            eprintln!("tessera: WTSRegisterSessionNotification failed; continuing without it");
        }
        let _ = tx.send(hwnd as usize);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            if stop.load(Ordering::Acquire) {
                PostQuitMessage(0);
                break;
            }
            let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if got <= 0 {
                break;
            }
            if msg.message == WM_WTSSESSION_CHANGE && msg.wParam == WTS_SESSION_LOCK {
                on_lock();
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: PostQuitMessage takes no pointers.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // SAFETY: DefWindowProcW is the standard default handler.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
