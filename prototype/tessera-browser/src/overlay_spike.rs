//! G1 spike (2026-12-20): native Win32 popup overlay over the live CEF
//! child window — proves D1 (native popups, child stays live) before any
//! real overlay UI. Env-gated by the caller (`TESSERA_OVERLAY_SPIKE=1`);
//! not wired to product features.
//!
//! # Safety
//! All `unsafe` is confined to this module (window creation, message loop,
//! GDI painting). The popup runs on its own thread because winit's event
//! loop owns the main thread's queue; the wndproc only touches state
//! created for this popup and sent over channels. HWNDs are used only on
//! the creating thread. Drop posts WM_CLOSE and joins.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
    MapWindowPoints, SetBkMode, SetTextColor, TextOutW, HDC, HGDIOBJ, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_BACK, VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, RegisterClassW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, CREATESTRUCTW, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_ACTIVATEAPP, WM_CHAR, WM_CLOSE, WM_CREATE, WM_KEYDOWN, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_POPUP,
};

type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

struct PopupState {
    text: String,
    result: Sender<Option<String>>,
    done: Arc<AtomicBool>,
}

const CLASS_NAME: &[u16] = &[
    0x54, 0x65, 0x73, 0x73, 0x65, 0x72, 0x61, 0x4f, 0x76, 0x65, 0x72, 0x6c, 0x61, 0x79, 0x00,
];
const MAX_CHARS: usize = 256;

/// Handle to the spike popup. Dropping hides/joins the popup thread.
pub struct OverlayPopup {
    result_rx: Receiver<Option<String>>,
    close_tx: Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
    pub submitted: Option<String>,
}

impl OverlayPopup {
    /// Show the popup centered near the top of `parent`'s client area.
    /// `parent` is a live top-level HWND (isize).
    pub fn show(parent: isize) -> Option<Self> {
        let (result_tx, result_rx) = channel::<Option<String>>();
        let (close_tx, close_rx) = channel::<()>();
        let done = Arc::new(AtomicBool::new(false));
        let thread_done = Arc::clone(&done);
        let join = std::thread::spawn(move || {
            popup_thread(parent, result_tx, close_rx, thread_done);
        });
        Some(Self {
            result_rx,
            close_tx,
            join: Some(join),
            submitted: None,
        })
    }

    /// Non-blocking poll: Some(text) once submitted/cancelled, then None.
    pub fn poll_result(&mut self) -> Option<Option<String>> {
        match self.result_rx.try_recv() {
            Ok(value) => {
                let _ = self.close_tx.send(());
                Some(value)
            }
            Err(_) => None,
        }
    }

    pub fn dismiss(&mut self) {
        let _ = self.close_tx.send(());
    }
}

impl Drop for OverlayPopup {
    fn drop(&mut self) {
        let _ = self.close_tx.send(());
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn popup_thread(
    parent: isize,
    result: Sender<Option<String>>,
    close_rx: Receiver<()>,
    done: Arc<AtomicBool>,
) {
    // Close watcher: forward the channel close as WM_CLOSE to the popup.
    // SAFETY: see module docs (thread-local popup state, one window).
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(popup_wndproc as WndProc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: CLASS_NAME.as_ptr(),
        };
        let _atom = RegisterClassW(&raw const wc);

        // Position: center-top of the parent's client area, screen coords.
        let parent_hwnd = parent as HWND;
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let _ = GetClientRect(parent_hwnd, &mut client);
        let mut origin = POINT { x: 0, y: 0 };
        let _ = MapWindowPoints(parent_hwnd, std::ptr::null_mut(), &mut origin, 1);
        let width = 520;
        let height = 40;
        let cx = origin.x + (client.right - client.left).max(width) / 2;
        let x = cx - width / 2;
        let y = origin.y + 48;

        let state = Box::new(PopupState {
            text: String::new(),
            result,
            done: Arc::clone(&done),
        });
        let state_ptr = Box::into_raw(state) as *mut c_void;

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            CLASS_NAME.as_ptr(),
            CLASS_NAME.as_ptr(),
            WS_POPUP,
            x,
            y,
            width,
            height,
            parent_hwnd,
            std::ptr::null_mut(),
            instance,
            state_ptr,
        );
        if hwnd.is_null() {
            // Reclaim the state box; report cancel.
            let _reclaimed = Box::from_raw(state_ptr as *mut PopupState);
            return;
        }
        let _ = SetLayeredWindowAttributes(hwnd, 0, 255, 0);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            -1isize as *mut c_void, // HWND_TOPMOST
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _previous_focus = SetFocus(hwnd);
        // Create this thread's message queue before the closer thread
        // can post WM_QUIT (PostThreadMessage to a queueless thread fails).
        let mut bootstrap = MSG {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wParam: 0,
            lParam: 0,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        };
        let _ = windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
            &mut bootstrap,
            std::ptr::null_mut(),
            0,
            0,
            windows_sys::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
        );

        let popup_hwnd = hwnd as isize;
        // Thread-targeted quit: WM_CLOSE posted to a window owned by a
        // thread with no queue yet can be lost; WM_QUIT to this thread
        // is reliable (GetMessageW below creates the queue first).
        let thread_id = windows_sys::Win32::System::Threading::GetCurrentThreadId();
        let closer = std::thread::spawn(move || {
            let _ = close_rx.recv();
            if thread_id != 0 {
                let _ = windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    thread_id,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT,
                    0,
                    0,
                );
            }
            let _ = popup_hwnd;
        });

        let mut msg = MSG {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wParam: 0,
            lParam: 0,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        };
        loop {
            let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if got == 0 || got == -1 {
                break;
            }
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
            if done.load(Ordering::Acquire) {
                break;
            }
        }
        // Do not join the closer here: on the submit/cancel path its
        // channel is still open (result delivered, close not yet sent),
        // so joining would block until the handle drops. Detach instead;
        // it exits when OverlayPopup::drop sends on close_tx.
        drop(closer);
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: state pointer is set via CREATESTRUCTW lpCreateParams and
    // kept alive by the popup thread until WM_NCDESTROY handling below.
    unsafe {
        match msg {
            WM_CREATE => {
                let create = lparam as *const CREATESTRUCTW;
                if !create.is_null() {
                    let ptr = (*create).lpCreateParams;
                    let _ = SetWindowLongPtrW(hwnd, -21, ptr as isize); // GWLP_USERDATA
                }
                0
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc: HDC = BeginPaint(hwnd, &mut ps);
                if !hdc.is_null() {
                    let brush = CreateSolidBrush(0x00101010);
                    let mut rect = RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    };
                    let _ = GetClientRect(hwnd, &mut rect);
                    let _ = FillRect(hdc, &rect, brush as HGDIOBJ);
                    let _ = DeleteObject(brush as HGDIOBJ);
                    let _ = SetBkMode(hdc, 1); // TRANSPARENT
                    let _ = SetTextColor(hdc, 0x00EEEEEE);
                    let state = popup_state(hwnd);
                    let mut shown = String::from("Tessera overlay spike: ");
                    if let Some(state) = state {
                        shown.push_str(&state.text);
                        shown.push('|');
                    }
                    let wide: Vec<u16> = shown.encode_utf16().collect();
                    let _ = TextOutW(hdc, 10, 12, wide.as_ptr(), wide.len() as i32);
                    let _ = EndPaint(hwnd, &ps);
                }
                0
            }
            WM_CHAR => {
                if let Some(state) = popup_state(hwnd) {
                    let ch = wparam as u32;
                    if (0x20..=0x7e).contains(&ch) && state.text.chars().count() < MAX_CHARS {
                        state.text.push(ch as u8 as char);
                    }
                    let _ = InvalidateRect(hwnd, std::ptr::null(), 1);
                }
                0
            }
            WM_KEYDOWN => match wparam as u16 {
                VK_RETURN => submit(hwnd),
                VK_ESCAPE => cancel(hwnd),
                VK_BACK => {
                    if let Some(state) = popup_state(hwnd) {
                        state.text.pop();
                        let _ = InvalidateRect(hwnd, std::ptr::null(), 1);
                    }
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            },
            WM_ACTIVATEAPP => {
                // Deactivating the whole app hides the popup (cancel).
                if wparam == 0 {
                    cancel(hwnd)
                } else {
                    0
                }
            }
            WM_CLOSE => {
                // Posted by the close watcher (app teardown / dismiss):
                // finish as cancel unless already finished.
                if popup_state(hwnd).is_some() {
                    cancel(hwnd)
                } else {
                    0
                }
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

unsafe fn popup_state(hwnd: HWND) -> Option<&'static mut PopupState> {
    // SAFETY: pointer was installed in WM_CREATE from lpCreateParams and
    // is freed only by finish_popup, which clears GWLP_USERDATA first.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, -21);
        if ptr == 0 {
            None
        } else {
            Some(&mut *(ptr as *mut PopupState))
        }
    }
}

unsafe fn submit(hwnd: HWND) -> LRESULT {
    finish_popup(hwnd, true)
}

unsafe fn cancel(hwnd: HWND) -> LRESULT {
    finish_popup(hwnd, false)
}

unsafe fn finish_popup(hwnd: HWND, submitted: bool) -> LRESULT {
    // SAFETY: single popup thread owns the state; we send once, mark done,
    // hide, and free the box exactly once (GWLP_USERDATA cleared first so
    // no later message can resurrect the pointer).
    unsafe {
        if let Some(state) = popup_state(hwnd) {
            let value = if submitted {
                Some(state.text.clone())
            } else {
                None
            };
            let _ = state.result.send(value);
            state.done.store(true, Ordering::Release);
            let ptr = state as *mut PopupState;
            let _ = SetWindowLongPtrW(hwnd, -21, 0);
            let _ = ShowWindow(hwnd, SW_HIDE);
            drop(Box::from_raw(ptr));
        }
        0
    }
}
