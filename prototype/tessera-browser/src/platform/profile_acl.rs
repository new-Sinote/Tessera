//! Profile-directory ACL policy (S2).
//!
//! The profile directory holds `profile.db` (history, credentials,
//! permissions) and `settings.json`. If it is world-writable
//! (Everyone / BUILTIN Users with write data), any local user can
//! tamper with it, so startup refuses to use it and degrades to
//! session-only operation with a visible notice. The check is
//! read-only (`GetFileSecurityW` + DACL walk): it never modifies
//! ACLs. On Unix it falls back to mode bits.

#![allow(unsafe_code)]

use std::path::Path;

/// Is this path world-writable (anyone-can-write)? Missing paths
/// and unreadable ACLs report false (never brick startup on a
/// probe failure; the per-user %APPDATA% default is private).
pub fn is_world_writable(path: &Path) -> bool {
    #[cfg(windows)]
    {
        windows_world_writable(path)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o002 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        false
    }
}

/// Refusal message when the profile dir is world-writable.
pub fn refusal_message(path: &Path) -> String {
    format!(
        "Profile directory {} is writable by everyone; refusing to store your profile there. Tighten its permissions or move Tessera to a private folder.",
        path.display()
    )
}

#[cfg(windows)]
fn windows_world_writable(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GENERIC_ALL, GENERIC_WRITE};
    use windows_sys::Win32::Security::{
        AclSizeInformation, GetAce, GetAclInformation, GetFileSecurityW, ACCESS_ALLOWED_ACE,
        ACE_HEADER, ACL, ACL_SIZE_INFORMATION, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };

    const FILE_WRITE_DATA: u32 = 0x0001_0000;
    const FILE_ADD_FILE: u32 = 0x0002_0000;
    const FILE_APPEND_DATA: u32 = 0x0004_0000;
    // Everyone (S-1-1-0) and BUILTIN\Users (S-1-5-32-545) SID words.
    const EVERYONE: [u32; 2] = [0x0000_0001, 0x0000_0005];
    const BUILTIN_USERS: [u32; 4] = [0x0000_0001, 0x0000_0005, 0x0000_0020, 0x0000_0220];

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // Two-pass GetFileSecurityW: size probe, then the descriptor.
    // SAFETY: wide is NUL-terminated and outlives the calls; the
    // descriptor buffer is freed exactly once below.
    unsafe {
        let mut needed: u32 = 0;
        let _ = GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed == 0 || needed > 1_048_576 {
            return false;
        }
        let mut sd_buf: Vec<u8> = vec![0; needed as usize];
        let sd = sd_buf.as_mut_ptr() as PSECURITY_DESCRIPTOR;
        // SAFETY: sd points at `needed` writable bytes.
        if GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION,
            sd,
            needed,
            &mut needed,
        ) == 0
        {
            return false;
        }
        let mut dacl_present: windows_sys::core::BOOL = 0;
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut defaulted: windows_sys::core::BOOL = 0;
        // SAFETY: sd was just produced by GetFileSecurityW.
        if windows_sys::Win32::Security::GetSecurityDescriptorDacl(
            sd,
            &mut dacl_present,
            &mut dacl,
            &mut defaulted,
        ) == 0
            || dacl_present == 0
            || dacl.is_null()
        {
            return false;
        }
        let mut size_info: ACL_SIZE_INFORMATION = std::mem::zeroed();
        let ok = GetAclInformation(
            dacl,
            &mut size_info as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of_val(&size_info) as u32,
            AclSizeInformation,
        );
        if ok == 0 {
            return false;
        }
        for i in 0..size_info.AceCount {
            let mut ace: *mut std::ffi::c_void = std::ptr::null_mut();
            if GetAce(dacl, i, &mut ace) == 0 || ace.is_null() {
                continue;
            }
            let header = &*(ace as *const ACE_HEADER);
            if header.AceType != 0 {
                continue; // ACCESS_ALLOWED_ACE_TYPE
            }
            let allowed = &*(ace as *const ACCESS_ALLOWED_ACE);
            let mask = allowed.Mask;
            let writes = mask & GENERIC_WRITE != 0
                || mask & GENERIC_ALL != 0
                || mask & FILE_WRITE_DATA != 0
                || mask & FILE_ADD_FILE != 0
                || mask & FILE_APPEND_DATA != 0;
            if !writes {
                continue;
            }
            let sid_words = &allowed.SidStart as *const u32;
            // SID layout: revision(1B) subauth-count(1B) authority(6B)
            // then sub-authorities. Read the count byte directly.
            let raw = ace as *const u8;
            let count = *raw.add(std::mem::offset_of!(ACCESS_ALLOWED_ACE, SidStart) + 1) as usize;
            let sid = std::slice::from_raw_parts(sid_words.add(2), count + 2);
            if sid_starts_with(sid, &EVERYONE) || sid_starts_with(sid, &BUILTIN_USERS) {
                return true;
            }
        }
        false
    }
}

#[cfg(windows)]
fn sid_starts_with(sid: &[u32], prefix: &[u32]) -> bool {
    sid.len() >= prefix.len() && sid[..prefix.len()] == prefix[..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_path_is_not_world_writable() {
        // S2: probe failure / absent dir must not brick startup.
        assert!(!is_world_writable(Path::new(
            "C:\\definitely\\not\\a\\real\\tessera\\profile\\dir"
        )));
        assert!(
            refusal_message(Path::new(r"C:\Users\x\AppData\Roaming\Tessera"))
                .contains("writable by everyone")
        );
    }
}
