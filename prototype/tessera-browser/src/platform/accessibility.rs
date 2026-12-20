//! Windows accessibility probes (F5): OS high-contrast state via
//! `SystemParametersInfoW(SPI_GETHIGHCONTRAST)`. Read-only; any
//! failure reports false (normal Pure Black palette).
//!
//! Mirrors `session_watch.rs`: `#![allow(unsafe_code)]` module with
//! SAFETY comments per block. Windows-only; other platforms false.
//! Uses a local repr(C) mirror of HIGHCONTRASTW so no extra
//! windows-sys feature is needed beyond Win32_UI_WindowsAndMessaging
//! (already enabled): cbSize(u32), dwFlags(u32), lpszDefaultScheme.

#![allow(unsafe_code)]

/// True when Windows high-contrast mode is on (HCF_HIGHCONTRASTON).
#[cfg(windows)]
pub fn high_contrast_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST};

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        flags: u32,
        default_scheme: *mut u16,
    }

    // SAFETY: allocating a zeroed, correctly-sized struct and asking
    // the OS to fill it by mutable pointer for the duration of the
    // call is the documented SystemParametersInfoW contract for
    // SPI_GETHIGHCONTRAST; uiParam is the exact struct size.
    unsafe {
        let mut hc = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            flags: 0,
            default_scheme: std::ptr::null_mut(),
        };
        let ok = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            std::mem::size_of::<HighContrastW>() as u32,
            &mut hc as *mut _ as *mut std::ffi::c_void,
            0,
        );
        ok != 0 && (hc.flags & 1) != 0 // HCF_HIGHCONTRASTON == 0x1
    }
}

#[cfg(not(windows))]
pub fn high_contrast_on() -> bool {
    false
}
