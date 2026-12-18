//! Single-instance protection for the shared CEF profile.
//!
//! CEF's singleton lock is keyed on `root_cache_path`; two instances
//! sharing it risk profile corruption, and a second `cef_initialize`
//! against a running singleton fails with an opaque error. A named
//! session mutex is the gate: the first process creates it and runs;
//! later processes detect it, activate the existing window, and exit
//! before any CEF initialization. Existence is the lock (no ownership
//! wait), so `WAIT_ABANDONED` cannot occur and a crashed primary never
//! leaves a stale lock (the kernel drops the object with its last
//! handle).
//!
//! Callers must invoke this only after helper-process detection
//! (`engine::cef::preflight`): CEF helpers are this same exe relaunched
//! with `--type=...` and must never touch the mutex.

#![allow(unsafe_code)]

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, FlashWindowEx, GetClassNameW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    FLASHWINFO, FLASHW_ALL, SW_RESTORE,
};

const MUTEX_NAME: &str = "Local\\Tessera.SingleInstance";

/// RAII owner of the named mutex handle. Dropping closes the handle;
/// the named binding in `main()` keeps it alive for the process life.
pub struct InstanceGuard {
    handle: HANDLE,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `handle` came from CreateMutexW and is owned solely
            // by this guard; it is closed exactly once here.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

pub enum AcquireOutcome {
    Primary(InstanceGuard),
    Secondary,
}

/// Try to become the single running instance.
///
/// `Ok(Secondary)` means another live instance already holds the mutex;
/// the caller should activate its window and exit without initializing
/// CEF. `Err` is a genuine CreateMutexW failure (null handle) — startup
/// aborts rather than running unsingletoned against the shared profile.
pub fn acquire() -> Result<AcquireOutcome, String> {
    let mut name_wide: Vec<u16> = MUTEX_NAME.encode_utf16().collect();
    name_wide.push(0);
    // Clear last-error first so a stale ERROR_ALREADY_EXISTS from an
    // earlier call on this thread cannot false-positive as Secondary
    // when this call creates the mutex new.
    // SAFETY: SetLastError(0) has no preconditions.
    unsafe {
        SetLastError(0);
    }
    // SAFETY: `name_wide` is a valid NUL-terminated UTF-16 string alive
    // for the call; a null SECURITY_ATTRIBUTES is documented as valid.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name_wide.as_ptr()) };
    // Capture immediately: last-error is thread-local and any intervening
    // Win32 call would clobber it.
    let last_error = unsafe { GetLastError() };
    if handle.is_null() {
        return Err(format!("CreateMutexW failed (error {last_error})"));
    }
    if last_error == ERROR_ALREADY_EXISTS {
        // SAFETY: `handle` is a valid mutex handle owned by this call;
        // closing our reference leaves the owner's untouched.
        unsafe {
            CloseHandle(handle);
        }
        return Ok(AcquireOutcome::Secondary);
    }
    Ok(AcquireOutcome::Primary(InstanceGuard { handle }))
}

struct WindowSearch {
    /// Normalized (verbatim-prefix stripped, lowercased) exe path.
    exe_lower: String,
    /// Lowercased exe file name for the fallback tier.
    exe_file_lower: String,
    /// Tier 1 (exact path) vs tier 2 (file name + " - Tessera" title).
    exact_only: bool,
    found: isize,
}

fn normalize_exe_path(path: &str) -> String {
    // QueryFullProcessImageNameW returns a plain DOS path while
    // current_exe() may carry a verbatim `\\?\` prefix; strip it so
    // exact matching is not defeated by the spelling difference.
    path.strip_prefix(r"\\?\").unwrap_or(path).to_lowercase()
}

// SAFETY: `lparam` points to a WindowSearch that outlives the EnumWindows
// call; the callback only reads it and writes `found`.
unsafe extern "system" fn find_window_for_exe(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = unsafe { &mut *(lparam as *mut WindowSearch) };
    // SAFETY: `hwnd` is a valid top-level window handle from EnumWindows;
    // visibility/class/text queries only read its metadata.
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut class_buffer = vec![0_u16; 64];
    let class_len =
        unsafe { GetClassNameW(hwnd, class_buffer.as_mut_ptr(), class_buffer.len() as i32) };
    if class_len > 0 {
        let class = String::from_utf16_lossy(&class_buffer[..class_len as usize]);
        if class == "ConsoleWindowClass" {
            return 1;
        }
    }
    let mut pid: u32 = 0;
    // SAFETY: `pid` outlives the call; null out-param is documented valid.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return 1;
    }
    // SAFETY: OpenProcess with query-limited access on a pid from the
    // same EnumWindows snapshot; handle is closed on every path below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return 1;
    }
    let mut buffer = vec![0_u16; 1024];
    let (ok, size) = loop {
        let mut size = buffer.len() as u32;
        // SAFETY: buffer outlives the call; size starts at capacity and
        // the kernel writes at most `size` wide chars (incl. NUL) into it.
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        if ok != 0 {
            break (ok, size);
        }
        // Capture before CloseHandle can clobber last-error.
        let error = unsafe { GetLastError() };
        if error != 122 || buffer.len() >= 32768 {
            break (ok, size);
        }
        buffer.resize(buffer.len() * 4, 0);
    };
    // SAFETY: `process` is the valid OpenProcess handle owned by this
    // callback invocation; closed exactly once here.
    unsafe {
        CloseHandle(process);
    }
    if ok == 0 {
        return 1;
    }
    let count = (size as usize).min(buffer.len());
    let path = normalize_exe_path(&String::from_utf16_lossy(&buffer[..count]));
    // Title gate in both tiers: same-exe processes also own invisible
    // helper/message windows (e.g. CEF's 16x16 window) that would
    // otherwise win tier-1 matching by z-order and receive the restore.
    // The main window title is "Tessera" at startup, later
    // "<tab title> - Tessera".
    let title_matches = {
        let mut title_buffer = vec![0_u16; 512];
        // SAFETY: `hwnd` is a valid EnumWindows window; buffer outlives
        // the call and is sized for the nMaxCount argument.
        let title_len =
            unsafe { GetWindowTextW(hwnd, title_buffer.as_mut_ptr(), title_buffer.len() as i32) };
        if title_len > 0 {
            let count = (title_len as usize).min(title_buffer.len());
            let title = String::from_utf16_lossy(&title_buffer[..count]);
            title == "Tessera" || title.ends_with(" - Tessera")
        } else {
            false
        }
    };
    if path == search.exe_lower && title_matches {
        search.found = hwnd as isize;
        return 0;
    }
    if !search.exact_only && title_matches {
        // Fallback tier: same executable file name under a different
        // path (debug vs release copies share the session mutex).
        let file_lower = path.rsplit('\\').next().unwrap_or(&path).to_owned();
        if file_lower == search.exe_file_lower {
            search.found = hwnd as isize;
            return 0;
        }
    }
    1
}

/// Find the already-running instance's top-level window and bring it to
/// the foreground on a best-effort basis. Matching is two-tier because
/// the mutex identity is session-wide while exe paths differ between
/// builds/copies: tier 1 is an exact normalized exe-path match; tier 2
/// falls back to same exe file name + " - Tessera" title suffix. If
/// foreground rights are denied, the window is flashed on the taskbar
/// instead. Returns true when a matching window was found.
pub fn activate_existing_instance() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_text = exe.to_string_lossy().into_owned();
    let exe_file_lower = exe_text
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&exe_text)
        .to_lowercase();
    let mut search = WindowSearch {
        exe_lower: normalize_exe_path(&exe_text),
        exe_file_lower,
        exact_only: true,
        found: 0,
    };
    // SAFETY: `search` outlives each EnumWindows call; the callback only
    // accesses it through the lparam pointer passed here.
    unsafe {
        EnumWindows(
            Some(find_window_for_exe),
            &mut search as *mut WindowSearch as LPARAM,
        );
    }
    if search.found == 0 {
        search.exact_only = false;
        // SAFETY: same as above; `search` still outlives the call.
        unsafe {
            EnumWindows(
                Some(find_window_for_exe),
                &mut search as *mut WindowSearch as LPARAM,
            );
        }
    }
    if search.found == 0 {
        return false;
    }
    let hwnd = search.found as HWND;
    // SAFETY: `hwnd` came from EnumWindows during this call and named a
    // visible top-level window of a same-executable process; these calls
    // only adjust its show state/foreground position.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        BringWindowToTop(hwnd);
        if SetForegroundWindow(hwnd) == 0 {
            let flash = FLASHWINFO {
                cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                hwnd,
                dwFlags: FLASHW_ALL,
                uCount: 3,
                dwTimeout: 0,
            };
            FlashWindowEx(&flash);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{acquire, AcquireOutcome};

    #[test]
    fn second_acquire_in_same_process_is_secondary() {
        // NOTE: this test acquires the real session mutex. When a Tessera
        // instance is running concurrently (dev machine), the first
        // acquire legitimately returns Secondary — skip assertions then
        // rather than failing. No other test touches the mutex.
        let first = acquire().expect("first acquire succeeds");
        let AcquireOutcome::Primary(guard) = first else {
            return;
        };
        let second = acquire().expect("second acquire succeeds");
        assert!(matches!(second, AcquireOutcome::Secondary));
        drop(guard);
        let third = acquire().expect("re-acquire after drop succeeds");
        assert!(matches!(third, AcquireOutcome::Primary(_)));
    }
}
