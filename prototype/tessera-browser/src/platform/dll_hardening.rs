//! DLL search-order hardening (S1).
//!
//! Two startup calls shrink the classic DLL-planting surface:
//! `SetDllDirectoryW("")` removes the application directory from the
//! default search for *implicit* loads, and
//! `SetDefaultDllDirectories(SYSTEM32 | APPLICATION_DIR)` makes the
//! default search SAFE_SEARCH_MODE (system dir first, then the app
//! dir) for loads that do not specify flags. CEF's own DLLs live in
//! the application directory (`libcef.dll`), which remains allowed —
//! that is the point of APPLICATION_DIR — while a stray DLL planted
//! beside the exe no longer wins over the system copy, and the
//! current directory is never searched.
//!
//! `ProcessImageLoadPolicy` (block non-system DLLs) is deliberately
//! NOT enabled here: it must be proven against CEF helpers and GPU
//! drivers first (S1 done-criterion). Until then this module only
//! *reports* (scan) and never blocks.
//!
//! Fails open: any error is logged to stderr and startup continues —
//! a hardened-but-working browser beats a bricked one, and the
//! bundled sandbox layout loads CEF through bootstrap.exe which
//! resolves its client DLL by full path anyway.

#![allow(unsafe_code)]

use std::path::{Path, PathBuf};

use windows_sys::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, SetDllDirectoryW, LOAD_LIBRARY_SEARCH_APPLICATION_DIR,
    LOAD_LIBRARY_SEARCH_SYSTEM32,
};

/// DLLs expected beside the executable / bundled layout. Anything
/// else ending in `.dll` is reported (not blocked) by the scan.
pub const EXPECTED_DLLS: &[&str] = &[
    "libcef.dll",
    "tessera_browser.dll",
    "chrome_elf.dll",
    "d3dcompiler_47.dll",
    "libEGL.dll",
    "libGLESv2.dll",
    "vk_swiftshader.dll",
    "vulkan-1.dll",
    "dxcompiler.dll",
    "dxil.dll",
];

/// Apply the S1 search-order policy. Best-effort; failures logged.
pub fn apply() {
    // SAFETY: empty wide string asks Windows to drop the app dir
    // from the implicit search path. No pointers outlive the call.
    let ok_empty = unsafe { SetDllDirectoryW(std::ptr::null()) };
    if ok_empty == 0 {
        eprintln!(
            "tessera: SetDllDirectoryW(\"\") failed ({}); continuing",
            std::io::Error::last_os_error()
        );
    }
    // SAFETY: flags are fixed constants; no pointers involved.
    let ok_default = unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR)
    };
    if ok_default == 0 {
        eprintln!(
            "tessera: SetDefaultDllDirectories failed ({}); continuing",
            std::io::Error::last_os_error()
        );
    }
}

/// Pure: is `name` an expected bundled DLL (case-insensitive)?
pub fn is_expected_dll(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXPECTED_DLLS.iter().any(|d| d.eq_ignore_ascii_case(&lower))
}

/// Pure: unexpected `.dll` names in a directory listing. Non-DLL
/// files and expected DLLs are excluded; result is sorted for
/// stable reporting.
pub fn unexpected_dlls(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = names
        .iter()
        .filter(|n| n.to_ascii_lowercase().ends_with(".dll") && !is_expected_dll(n))
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Scan `dir` for unexpected DLLs beside the exe and report them to
/// stderr. Reporting only — nothing is blocked or deleted here
/// (ProcessImageLoadPolicy is gated on live GPU/sandbox proof).
pub fn scan_beside_exe(dir: &Path) -> Vec<String> {
    let names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
            .collect(),
        Err(_) => return Vec::new(),
    };
    let unexpected = unexpected_dlls(&names);
    for name in &unexpected {
        eprintln!(
            "tessera: unexpected DLL beside executable (reported only): {}",
            dir.join(name).display()
        );
    }
    unexpected
}

/// Full path of the system Explorer (S1: never bare `explorer.exe`,
/// which resolves through the hardened search path / PATH).
pub fn system_explorer_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join("explorer.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unexpected_dll_detection_is_case_insensitive_and_sorted() {
        // S1: expected bundled DLLs pass in any case; strays report.
        let names = vec![
            "libcef.dll".to_owned(),
            "LIBCEF.DLL".to_owned(),
            "evil.dll".to_owned(),
            "notes.txt".to_owned(),
            "helper.DLL".to_owned(),
            "evil.dll".to_owned(),
            "tessera_browser.dll".to_owned(),
        ];
        assert_eq!(
            unexpected_dlls(&names),
            vec!["evil.dll".to_owned(), "helper.DLL".to_owned()]
        );
        assert!(is_expected_dll("Chrome_ELF.dll"));
        assert!(!is_expected_dll("payload.dll"));
        let explorer = system_explorer_path();
        assert!(explorer.ends_with("explorer.exe"));
        assert!(explorer.to_string_lossy().contains("System32"));
    }
}
