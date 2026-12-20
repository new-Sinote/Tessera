use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use cef::{post_task, DownloadItemCallback, ThreadId};

use super::{download_probe_enabled, url_scheme, DownloadActionTask};

/// R0 #3 download policy outcome for one download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DownloadPolicy {
    /// Ordinary types auto-save to the Downloads folder as before.
    AutoSave,
    /// Executable/script types never auto-save: the user must pick a
    /// destination in the native Save-As dialog first.
    SaveAs,
    /// Schemes that can never legitimately be downloads are refused.
    Block,
}

/// Schemes from which downloads may proceed. Everything else
/// (`javascript:`, `mailto:`, custom app schemes, …) is refused in
/// `can_download` before Chromium starts a transfer.
pub(super) fn download_scheme_allowed(url: &str) -> bool {
    matches!(
        url_scheme(url).as_str(),
        "http" | "https" | "blob" | "data" | "file"
    )
}

/// Executable/script extensions that must not auto-save silently.
/// Matched on the sanitized suggested name's final extension.
pub(super) fn download_extension_risky(name: &str) -> bool {
    let Some(index) = name.rfind('.') else {
        return false;
    };
    if index == 0 {
        return false;
    }
    let ext = &name[index + 1..];
    [
        "exe",
        "msi",
        "msp",
        "msix",
        "msixbundle",
        "appx",
        "appxbundle",
        "appref-ms",
        "bat",
        "cmd",
        "com",
        "scr",
        "pif",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "jar",
        "dll",
        "drv",
        "sys",
        "reg",
        "lnk",
        "hta",
        "cpl",
        "inf",
        "msc",
        "gadget",
        "application",
        "shb",
    ]
    .iter()
    .any(|risky| ext.eq_ignore_ascii_case(risky))
}

/// Pure policy decision: scheme gate first, then risky-extension
/// routing. `name` must already be sanitized.
pub(super) fn download_policy(url: &str, name: &str) -> DownloadPolicy {
    if !download_scheme_allowed(url) {
        return DownloadPolicy::Block;
    }
    if download_extension_risky(name) {
        return DownloadPolicy::SaveAs;
    }
    DownloadPolicy::AutoSave
}

/// Reserve a non-existing path for `name` inside `dir`, appending
/// ` (1)`, ` (2)`, … before the extension on collision. Reservation is
/// atomic (`create_new`): the empty file is created here so concurrent
/// same-name downloads cannot receive the same destination, and a
/// pre-planted symlink at the candidate path fails the reservation
/// instead of being followed. CEF then writes into the reserved file.
/// The name itself (already sanitized) cannot escape `dir`; the symlink
/// case is a local-filesystem precondition only.
#[cfg(test)]
pub(super) fn unique_download_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    reserve_unique_path(dir, name).0
}

/// Atomically reserve `name` in `dir` and return (path, creation time).
/// The creation time is read from the file we just created, so the
/// identity check in finalize/remove is real (never UNIX_EPOCH).
fn reserve_unique_path(
    dir: &std::path::Path,
    name: &str,
) -> (std::path::PathBuf, std::time::SystemTime) {
    let try_reserve = |candidate: &std::path::Path| {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(candidate)
            .is_ok()
    };
    let created_of = |path: &std::path::Path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.created())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    };
    let candidate = dir.join(name);
    if try_reserve(&candidate) {
        let created = created_of(&candidate);
        return (candidate, created);
    }
    let (stem, ext) = match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    };
    let mut suffix = 1_u64;
    loop {
        let numbered = dir.join(format!("{stem} ({suffix}){ext}"));
        if try_reserve(&numbered) {
            let created = created_of(&numbered);
            return (numbered, created);
        }
        suffix += 1;
    }
}

/// F11: reserve the final path AND its `.crdownload` temp atomically.
/// Returns (final_path, final_name, temp_path, temp_created). The
/// temp file is created by us (real creation time for the identity
/// check); the final placeholder is NOT created — rename fills it.
/// Numbering derives from the final name so temps stay unique too:
/// `probe (1).txt` / `probe (1).txt.crdownload`.
pub(super) fn reserve_download_temp(
    dir: &std::path::Path,
    name: &str,
) -> (
    std::path::PathBuf,
    String,
    std::path::PathBuf,
    std::time::SystemTime,
) {
    // Number on the FINAL name first, then derive the temp name
    // from it, so stripping ".crdownload" always yields the final
    // name (`probe (1).txt.crdownload` -> `probe (1).txt`).
    let (stem, ext) = match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    };
    let mut suffix = 0_u64;
    loop {
        let final_name = if suffix == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({suffix}){ext}")
        };
        let temp_name = temp_download_name(&final_name);
        let (temp_path, created) = reserve_unique_path(dir, &temp_name);
        let reserved_name = temp_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if reserved_name == temp_name {
            let final_path = dir.join(&final_name);
            return (final_path, final_name, temp_path, created);
        }
        suffix += 1;
    }
}

/// Reserved download paths by CEF download id: (owning tab, path).
/// Reservation creates the target file before CEF writes (atomicity), so
/// an unfinished download would otherwise leave a 0-byte or partial file
/// behind: terminal updates remove the entry (canceled/interrupted also
/// delete the file), and browser close deletes any still-reserved files
/// for the tab — CEF silently abandons downloads on browser destruction
/// without a terminal update (probed live: connection aborted, no
/// canceled/interrupted callback).
/// Keyed by (owning tab, CEF download id) so a cancel on one tab can
/// never delete another tab's reserved file even if CEF ids collide.
/// The stored creation time is the file identity check before deletion:
/// a path the user replaced after reservation must not be unlinked.
/// Value: (path, creation time at reservation).
/// F11: final destination per in-flight download: (final path, final
/// name). Set in on_before_download (auto-save and Save-As paths),
/// consumed in on_download_updated on completion.
pub(super) type DownloadFinals = HashMap<(u64, u32), (std::path::PathBuf, String)>;
static DOWNLOAD_FINALS: OnceLock<Mutex<DownloadFinals>> = OnceLock::new();

pub(super) fn lock_download_finals() -> std::sync::MutexGuard<'static, DownloadFinals> {
    let finals = DOWNLOAD_FINALS.get_or_init(|| Mutex::new(HashMap::new()));
    match finals.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(super) type ReservedDownloadKey = (u64, u32);
pub(super) type ReservedDownloads =
    HashMap<ReservedDownloadKey, (std::path::PathBuf, std::time::SystemTime)>;

static DOWNLOAD_RESERVED: OnceLock<Mutex<ReservedDownloads>> = OnceLock::new();

pub(super) fn lock_download_reserved() -> std::sync::MutexGuard<'static, ReservedDownloads> {
    let reserved = DOWNLOAD_RESERVED.get_or_init(|| Mutex::new(HashMap::new()));
    match reserved.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Terminal download records queued by CEF threads for the shell to
/// persist on the main thread (the profile DB is main-thread only).
static DOWNLOAD_RECORDS: OnceLock<Mutex<Vec<crate::core::storage::DownloadRecord>>> =
    OnceLock::new();

pub(super) fn lock_download_records(
) -> std::sync::MutexGuard<'static, Vec<crate::core::storage::DownloadRecord>> {
    let records = DOWNLOAD_RECORDS.get_or_init(|| Mutex::new(Vec::new()));
    match records.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Drain queued terminal download records (called on the main thread).
pub fn take_download_records() -> Vec<crate::core::storage::DownloadRecord> {
    std::mem::take(&mut *lock_download_records())
}

/// In-progress download snapshot for the downloads page (R3):
/// owning tab, CEF download id, latest record + live callback.
pub struct ActiveDownload {
    pub tab_id: u64,
    pub id: u32,
    pub record: crate::core::storage::DownloadRecord,
}

pub(super) type ActiveDownloads =
    HashMap<(u64, u32), (crate::core::storage::DownloadRecord, DownloadItemCallback)>;

static DOWNLOAD_ACTIVE: OnceLock<Mutex<ActiveDownloads>> = OnceLock::new();

pub(super) fn lock_download_active() -> std::sync::MutexGuard<'static, ActiveDownloads> {
    let active = DOWNLOAD_ACTIVE.get_or_init(|| Mutex::new(HashMap::new()));
    match active.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Snapshot of in-progress downloads (called on the main thread).
pub fn active_downloads() -> Vec<ActiveDownload> {
    lock_download_active()
        .iter()
        .map(|(&(tab_id, id), (record, _))| ActiveDownload {
            tab_id,
            id,
            record: record.clone(),
        })
        .collect()
}

/// Cancel/pause/resume an in-progress download (called on the main
/// thread; the CEF callback itself runs on the UI thread via task).
pub fn download_action(tab_id: u64, id: u32, action: DownloadAction) {
    let mut task = DownloadActionTask::new(tab_id, id, action as i32);
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

#[derive(Debug, Clone, Copy)]
pub enum DownloadAction {
    Cancel = 0,
    Pause = 1,
    Resume = 2,
}

pub(super) fn download_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Remove every reserved path belonging to a tab (browser closing),
/// returning (path, creation time) pairs for identity-checked deletion.
pub(super) fn take_download_reserved_for_tab(
    tab_id: u64,
) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
    let mut reserved = lock_download_reserved();
    let keys: Vec<(u64, u32)> = reserved
        .keys()
        .copied()
        .filter(|(owner, _)| *owner == tab_id)
        .collect();
    keys.into_iter()
        .filter_map(|key| reserved.remove(&key))
        .collect()
}

/// F11: in-progress (temp) name for a download. Pure; tested.
pub(super) fn temp_download_name(final_name: &str) -> String {
    format!("{final_name}.crdownload")
}

/// F11 completion action: rename the verified temp file into place.
/// Identity check (`created`): a path
/// the user replaced after reservation is never clobbered/moved.
/// Best-effort: failures are logged under the probe flag, never fatal.
pub(super) fn finalize_download_file(
    temp: &std::path::Path,
    final_path: &std::path::Path,
    created: std::time::SystemTime,
) {
    let unchanged = std::fs::metadata(temp)
        .and_then(|meta| meta.created())
        .map(|current| current == created)
        .unwrap_or(false);
    if !unchanged {
        if download_probe_enabled() {
            eprintln!(
                "DOWNLOAD_PROBE cannot finalize replaced download file {}",
                temp.display()
            );
        }
        return;
    }
    if std::fs::rename(temp, final_path).is_err() {
        // Cross-volume or locked: fall back to copy+remove so the user
        // still gets their file under the final name.
        if let Err(error) = std::fs::copy(temp, final_path).and_then(|_| std::fs::remove_file(temp))
        {
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE cannot finalize download {} -> {}: {error}",
                    temp.display(),
                    final_path.display()
                );
            }
        }
    }
}

/// F11: delete a canceled/interrupted download's partial file only when
/// it is 0 bytes — a partial with data stays for a possible resume
/// (CEF does not report resumable interruptions here, so the record
/// says interrupted; the bytes are never silently destroyed).
/// Identity-checked like `finalize_download_file`.
pub(super) fn remove_zero_byte_reserved(path: &std::path::Path, created: std::time::SystemTime) {
    let zero = std::fs::metadata(path)
        .map(|meta| meta.created().ok() == Some(created) && meta.len() == 0)
        .unwrap_or(false);
    if !zero {
        return;
    }
    if let Err(error) = std::fs::remove_file(path) {
        if download_probe_enabled() {
            eprintln!(
                "DOWNLOAD_PROBE cannot delete zero-byte partial {}: {error}",
                path.display()
            );
        }
    }
}

/// M1 download destination: the user's Downloads folder. A settings
/// override arrives with the M4 downloads UI.
pub(super) fn default_download_dir() -> std::path::PathBuf {
    match std::env::var_os("USERPROFILE") {
        Some(profile) => std::path::PathBuf::from(profile).join("Downloads"),
        None => std::env::temp_dir().join("Downloads"),
    }
}
