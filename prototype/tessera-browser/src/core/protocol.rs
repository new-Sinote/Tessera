//! External-protocol handling policy (S6).
//!
//! A page asking to open `mailto:…`, `tel:…` or `webcal:…` must
//! never silently launch an OS handler. This module is the pure
//! policy half: which schemes may be *offered* to the user, and
//! which app the OS will run for a scheme. The shell prompt (exact
//! URL + target app, explicit consent) is the execution half; the
//! CEF `on_protocol_execution` callback always starts by denying
//! OS execution and only the user's explicit answer re-allows it.
//!
//! Default-browser handling is detection-only here: Tessera never
//! registers itself silently; the OS-supported prompt lives in
//! Settings → Privacy (see `is_default_browser`). Registration as
//! a protocol handler requires owner-approved installer work (R3).

#![allow(unsafe_code)]

use std::path::PathBuf;

/// Schemes a page may ask to hand off, subject to user consent.
pub const OFFERABLE_SCHEMES: &[&str] = &["mailto", "tel", "webcal"];

/// Pure: may this scheme be offered to the user for OS handoff?
/// Anything else (custom app schemes, javascript:, data:, …) is
/// refused outright and never reaches a prompt.
pub fn scheme_offerable(scheme: &str) -> bool {
    OFFERABLE_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str())
}

/// Pure: extract the (lowercased) scheme of a URL, or "" if none.
pub fn scheme_of(url: &str) -> String {
    match url.find(':') {
        Some(i)
            if i > 0
                && url[..i]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) =>
        {
            url[..i].to_ascii_lowercase()
        }
        _ => String::new(),
    }
}

/// Registry command that the OS would run for `scheme`
/// (`HKCR\<scheme>\shell\open\command`), read at prompt time so
/// the user sees the exact target. Read-only; None when absent.
pub fn target_command(scheme: &str) -> Option<String> {
    #[cfg(windows)]
    {
        windows_target_command(scheme)
    }
    #[cfg(not(windows))]
    {
        let _ = scheme;
        None
    }
}

/// Short human label for the target app (first quoted token of the
/// command, else the scheme). Pure; tested.
pub fn target_label(scheme: &str, command: Option<&str>) -> String {
    match command {
        Some(cmd) if !cmd.trim().is_empty() => {
            let trimmed = cmd.trim();
            if let Some(rest) = trimmed.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    let path = &rest[..end];
                    let name = PathBuf::from(path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_owned());
                    if !name.is_empty() {
                        return name;
                    }
                }
            }
            trimmed
                .split_whitespace()
                .next()
                .unwrap_or(scheme)
                .to_owned()
        }
        _ => scheme.to_owned(),
    }
}

/// Pure gate for an approved relaunch (S6): the URL must target an
/// offerable scheme with a non-empty target and contain no control
/// characters (which could smuggle a second directive past the
/// shell dialog). The shell shows the exact stored URL and approves
/// it verbatim — nothing is reconstructed here.
pub fn launch_target_ok(url: &str) -> bool {
    !url.is_empty()
        && url.len() <= 4096
        && !url.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
        && scheme_offerable(&scheme_of(url))
        && url
            .split_once(':')
            .is_some_and(|(_, rest)| !rest.is_empty())
}

/// Launch the OS handler for a user-approved URL (S6). Windows:
/// `ShellExecuteW("open", url)` after [`launch_target_ok`]; true
/// only when the shell reports success (return value > 32). Other
/// platforms: false (fail closed — no handler is ever guessed).
pub fn launch_approved(url: &str) -> bool {
    if !launch_target_ok(url) {
        return false;
    }
    #[cfg(windows)]
    {
        windows_launch_approved(url)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn windows_launch_approved(url: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;
    let wide_url: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let wide_op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: both buffers are NUL-terminated and outlive the call;
    // hwnd/parameters/directory are null per the ShellExecuteW
    // contract (no parameters — the URL is the file argument).
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide_op.as_ptr(),
            wide_url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    // HINSTANCE > 32 means success (legacy shell contract).
    result as isize > 32
}

/// Is Tessera the default http/https browser? Detection only (S6):
/// reads the UserChoice ProgID. Never writes registration — the
/// OS-supported "make default" flow is user-initiated in Settings.
pub fn is_default_browser() -> bool {
    #[cfg(windows)]
    {
        windows_is_default_browser()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn windows_target_command(scheme: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};
    let subkey = format!(r"{scheme}\shell\open\command");
    let wide_key: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf: Vec<u16> = vec![0; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffers are stack-owned and sized for the call.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            wide_key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let used = (size as usize) / 2;
    let text: String = String::from_utf16_lossy(&buf[..used.min(buf.len())]);
    let text = text.trim_end_matches('\0').trim().to_owned();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(windows)]
fn windows_is_default_browser() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    // UserChoice ProgId for http; Tessera's ProgID would be
    // "TesseraHTM" once registered (R3 installer work).
    let subkey = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice";
    let wide_key: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_name: Vec<u16> = "ProgId".encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf: Vec<u16> = vec![0; 512];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffers stack-owned and sized for the call.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide_key.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            &mut size,
        )
    };
    if rc != 0 {
        return false;
    }
    let used = (size as usize) / 2;
    let text = String::from_utf16_lossy(&buf[..used.min(buf.len())]);
    text.trim_end_matches('\0')
        .eq_ignore_ascii_case("TesseraHTM")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_target_validation_gates_relaunch() {
        // S6: only offerable schemes with a real target may relaunch;
        // control characters and empty targets are refused.
        assert!(launch_target_ok("mailto:someone@example.com"));
        assert!(launch_target_ok("tel:+15551234567"));
        assert!(launch_target_ok("webcal://calendar.example/feed.ics"));
        assert!(!launch_target_ok("https://example.com"));
        assert!(!launch_target_ok("slack://open"));
        assert!(!launch_target_ok("javascript:alert(1)"));
        assert!(!launch_target_ok("mailto:"));
        assert!(!launch_target_ok(""));
        assert!(!launch_target_ok("mailto:a@b\nInjected: x"));
        assert!(!launch_target_ok("tel:+123\0"));
    }

    #[test]
    fn offerable_schemes_and_target_labels() {
        // S6 pure policy: only mailto/tel/webcal offered; labels
        // derive from the registry command without inventing apps.
        assert!(scheme_offerable("mailto"));
        assert!(scheme_offerable("TEL"));
        assert!(scheme_offerable("webcal"));
        assert!(!scheme_offerable("slack"));
        assert!(!scheme_offerable("javascript"));
        assert!(!scheme_offerable(""));
        assert_eq!(scheme_of("mailto:a@b.com"), "mailto");
        assert_eq!(scheme_of("TEL:+123"), "tel");
        assert_eq!(scheme_of("no-scheme"), "");
        assert_eq!(scheme_of("://bad"), "");
        assert_eq!(
            target_label("mailto", Some(r#""C:\Program Files\Mail\app.exe" "%1""#)),
            "app"
        );
        assert_eq!(target_label("tel", Some("phone.exe %1")), "phone.exe");
        assert_eq!(target_label("webcal", None), "webcal");
        assert_eq!(target_label("mailto", Some("")), "mailto");
    }
}
