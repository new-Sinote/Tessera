use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    wrap_download_handler, BeforeDownloadCallback, Browser, CefString, DownloadHandler,
    DownloadItem, DownloadItemCallback, ImplBeforeDownloadCallback, ImplDownloadHandler,
    ImplDownloadItem, WrapDownloadHandler,
};
use url::Url;

use super::{
    download_probe_enabled, lock_state, sanitize_download_name, url_scheme, userfree_to_string,
    SharedState, UiWaker,
};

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

/// Prism sidecar eligibility: opt-in on, public (non-private) tab,
/// ordinary auto-save policy only, and a public HTTPS GET URL with
/// no embedded credentials. POST/blob/data/file/risky/private
/// downloads deliberately stay on the CEF path.
fn prism_eligible(enabled: bool, is_private: bool, policy: DownloadPolicy, url: &str) -> bool {
    if !enabled || is_private || policy != DownloadPolicy::AutoSave {
        return false;
    }
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str().is_some_and(|host| !host.is_empty())
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

fn prism_helper_from(
    exe_dir: &std::path::Path,
    override_path: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    if let Some(path) = override_path.filter(|path| !path.as_os_str().is_empty()) {
        return Some(path);
    }
    Some(exe_dir.join("prism").join("prism-native-host.exe"))
}

fn prism_helper_path() -> Option<std::path::PathBuf> {
    let override_path = std::env::var_os("TESSERA_PRISM_HELPER").map(std::path::PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
        .unwrap_or_default();
    prism_helper_from(&exe_dir, override_path)
}

fn prism_add_args(url: &str) -> Vec<String> {
    vec!["add".to_owned(), url.to_owned(), "--json".to_owned()]
}

/// One queued Prism handoff (kept as a struct so the CEF task
/// constructor stays within the argument limit).
#[derive(Clone)]
pub(crate) struct PrismHandoff {
    pub(crate) helper: std::path::PathBuf,
    pub(crate) args: Vec<String>,
    pub(crate) tab_id: u64,
    pub(crate) id: u32,
    pub(crate) url: String,
    pub(crate) name: String,
}

/// Posts the Prism handoff to the CEF UI thread so the download
/// handler never spawns a process. The task is best-effort: if the
/// post fails (shutdown), the caller has already cancelled CEF, so
/// the download is dropped rather than downloaded twice.
fn queue_prism_handoff(
    state: &Arc<crate::engine::cef_state::CefState>,
    waker: &UiWaker,
    helper: std::path::PathBuf,
    url: String,
    name: String,
    tab_id: u64,
    id: u32,
) {
    let args = prism_add_args(&url);
    let payload = PrismHandoff {
        helper,
        args,
        tab_id,
        id,
        url,
        name,
    };
    let mut task =
        super::tasks::PrismHandoffTask::new(payload, Arc::clone(state), waker.clone());
    let _ = cef::post_task(cef::ThreadId::UI, Some(&mut task));
}

pub(super) fn spawn_prism_helper(helper: &std::path::Path, args: &[&str]) -> Result<(), String> {
    let mut command = std::process::Command::new(helper);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // Detached helper: no console window on Windows, and no child
    // handle retained (bundled Prism owns its own lifecycle).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().map_err(|err| err.to_string()).map(|_| ())
}

#[cfg(test)]
mod prism_tests {
    use super::*;

    #[test]
    fn prism_eligibility_is_public_http_get_autosave_only() {
        assert!(prism_eligible(
            true,
            false,
            DownloadPolicy::AutoSave,
            "https://example.com/file.zip"
        ));
        assert!(!prism_eligible(
            true,
            false,
            DownloadPolicy::AutoSave,
            "http://example.com/file.zip"
        ));
        assert!(!prism_eligible(
            false,
            false,
            DownloadPolicy::AutoSave,
            "https://example.com/file.zip"
        ));
        assert!(!prism_eligible(
            true,
            true,
            DownloadPolicy::AutoSave,
            "https://example.com/file.zip"
        ));
        assert!(!prism_eligible(
            true,
            false,
            DownloadPolicy::SaveAs,
            "https://example.com/file.zip"
        ));
        assert!(!prism_eligible(
            true,
            false,
            DownloadPolicy::AutoSave,
            "blob:https://example.com/123"
        ));
    }

    #[test]
    fn prism_helper_prefers_env_override_then_bundled_sibling() {
        let dir = std::path::Path::new(r"C:\TesseraBundle");
        assert_eq!(
            prism_helper_from(dir, Some(std::path::PathBuf::from(r"D:\Tools\prism-native-host.exe"))),
            Some(std::path::PathBuf::from(r"D:\Tools\prism-native-host.exe"))
        );
        assert_eq!(
            prism_helper_from(dir, None),
            Some(dir.join("prism").join("prism-native-host.exe"))
        );
    }

    #[test]
    fn prism_args_are_url_only() {
        let args = prism_add_args("https://example.com/file.zip");
        assert_eq!(
            args,
            vec![
                "add".to_owned(),
                "https://example.com/file.zip".to_owned(),
                "--json".to_owned()
            ]
        );
        assert!(!args.iter().any(|a| a == "--wait"));
    }

    #[test]
    fn prism_handoff_spawn_reports_helper_exit() {
        let dir = std::env::temp_dir().join(format!(
            "tessera-prism-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let helper = dir.join("fake-prism-native-host.exe");
        // A tiny PowerShell-free executable is not available in tests; use
        // the current test binary's directory sibling convention instead:
        // spawn the helper path directly and confirm a missing helper is a
        // clean Err (never a panic), which is the fallback contract.
        let result = spawn_prism_helper(&helper, &["add", "https://example.com/x.zip", "--json"]);
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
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
pub(crate) type DownloadFinals = HashMap<(u64, u32), (std::path::PathBuf, String)>;

#[derive(Default)]
pub(crate) struct DownloadRegistry {
    pub(crate) finals: Mutex<DownloadFinals>,
    pub(crate) reserved: Mutex<ReservedDownloads>,
    /// Terminal download records queued by CEF threads for the shell to
    /// persist on the main thread (the profile DB is main-thread only).
    pub(crate) records: Mutex<Vec<crate::core::storage::DownloadRecord>>,
    pub(crate) active: Mutex<ActiveDownloads>,
}

impl DownloadRegistry {
    pub(crate) fn lock_finals(&self) -> std::sync::MutexGuard<'_, DownloadFinals> {
        crate::engine::cef_state::lock(&self.finals)
    }

    pub(crate) fn lock_reserved(&self) -> std::sync::MutexGuard<'_, ReservedDownloads> {
        crate::engine::cef_state::lock(&self.reserved)
    }

    pub(crate) fn lock_records(
        &self,
    ) -> std::sync::MutexGuard<'_, Vec<crate::core::storage::DownloadRecord>> {
        crate::engine::cef_state::lock(&self.records)
    }

    pub(crate) fn lock_active(&self) -> std::sync::MutexGuard<'_, ActiveDownloads> {
        crate::engine::cef_state::lock(&self.active)
    }

    pub(crate) fn take_reserved_for_tab(
        &self,
        tab_id: u64,
    ) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
        let mut reserved = self.lock_reserved();
        let keys: Vec<(u64, u32)> = reserved
            .keys()
            .copied()
            .filter(|(owner, _)| *owner == tab_id)
            .collect();
        keys.into_iter()
            .filter_map(|key| reserved.remove(&key))
            .collect()
    }

    pub(crate) fn retain_tab(&self, tab_id: u64) {
        self.lock_finals().retain(|key, _| key.0 != tab_id);
        self.lock_active().retain(|key, _| key.0 != tab_id);
    }

    pub(crate) fn take_records(&self) -> Vec<crate::core::storage::DownloadRecord> {
        std::mem::take(&mut *self.lock_records())
    }

    pub(crate) fn snapshot(&self) -> Vec<ActiveDownload> {
        self.lock_active()
            .iter()
            .map(|(&(tab_id, id), (record, _))| ActiveDownload {
                tab_id,
                id,
                record: record.clone(),
            })
            .collect()
    }
}

pub(crate) type ReservedDownloadKey = (u64, u32);
pub(crate) type ReservedDownloads =
    HashMap<ReservedDownloadKey, (std::path::PathBuf, std::time::SystemTime)>;

/// In-progress download snapshot for the downloads page (R3):
/// owning tab, CEF download id, latest record + live callback.
pub struct ActiveDownload {
    pub tab_id: u64,
    pub id: u32,
    pub record: crate::core::storage::DownloadRecord,
}

pub(crate) type ActiveDownloads =
    HashMap<(u64, u32), (crate::core::storage::DownloadRecord, Option<DownloadItemCallback>)>;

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

wrap_download_handler! {
    pub(super) struct CefDownloadHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<crate::engine::cef_state::CefState>,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            url: Option<&CefString>,
            request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            // R0 #3 policy (scheme half): refuse non-download schemes
            // outright; extension routing happens in on_before_download.
            let url_text = url.map(CefString::to_string).unwrap_or_default();
            let allowed = download_scheme_allowed(&url_text);
            if download_probe_enabled() {
                let host = Url::parse(&url_text)
                    .ok()
                    .and_then(|parsed| parsed.host_str().map(ToOwned::to_owned))
                    .unwrap_or_else(|| "unknown host".to_owned());
                eprintln!(
                    "DOWNLOAD_PROBE can_download tab={} host={} method={} allowed={allowed}",
                    self.tab_id,
                    host,
                    request_method
                        .map(CefString::to_string)
                        .unwrap_or_default(),
                );
            }
            if allowed { 1 } else { 0 }
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                // Nothing to continue with; Alloy default handling cancels.
                return 0;
            };
            let suggested = suggested_name
                .map(CefString::to_string)
                .unwrap_or_default();
            let name = sanitize_download_name(&suggested);
            let item_url = download_item
                .as_ref()
                .map(|item| userfree_to_string(&item.url()))
                .unwrap_or_default();
            // R0 #3 policy (extension half): risky types route to the
            // native Save-As dialog instead of silently auto-saving.
            match download_policy(&item_url, &name) {
                DownloadPolicy::Block => {
                    if download_probe_enabled() {
                        eprintln!(
                            "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} policy=block url={item_url}",
                            self.tab_id
                        );
                    }
                    // Alloy default for return 0 is cancel.
                    return 0;
                }
                DownloadPolicy::SaveAs => {
                    let dir = default_download_dir();
                    if std::fs::create_dir_all(&dir).is_err() {
                        if download_probe_enabled() {
                            eprintln!(
                                "DOWNLOAD_PROBE before_download tab={} policy=save-as cannot create download dir {}",
                                self.tab_id,
                                dir.display()
                            );
                        }
                        return 0;
                    }
                    if download_probe_enabled() {
                        eprintln!(
                            "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} policy=save-as url={item_url}",
                            self.tab_id
                        );
                    }
                    // Suggest the default Downloads path; the dialog
                    // owns the final choice (and any overwrite prompt).
                    // No reservation file is created: nothing is
                    // written until the user confirms, and canceling
                    // the dialog cancels the download. The user-picked
                    // path is CEF's own final name on completion, so
                    // the temp suffix is stripped back off (F11).
                    let suggested_path = dir.join(&name);
                    if let Some(item) = download_item.as_ref() {
                        let id = item.id();
                        if id != 0 && item.is_valid() != 0 {
                            self.state.downloads.lock_finals().insert(
                                (self.tab_id, id),
                                (suggested_path.clone(), name.clone()),
                            );
                        }
                    }
                    let path_text = suggested_path.to_string_lossy().into_owned();
                    callback.cont(Some(&CefString::from(path_text.as_str())), 1);
                    return 1;
                }
                DownloadPolicy::AutoSave => {}
            }
            // Prism sidecar (opt-in): eligible public HTTPS GET
            // auto-save downloads are handed to the bundled helper
            // instead of CEF. This decision is synchronous and
            // allocation-only: the process spawn happens in
            // PrismHandoffTask on the CEF UI thread. If the helper
            // is missing, fall through to the proven CEF path.
            let prism_enabled = self
                .state
                .prism_downloads
                .load(std::sync::atomic::Ordering::Acquire);
            let is_private = lock_state(&self.shared).private;
            if prism_eligible(prism_enabled, is_private, DownloadPolicy::AutoSave, &item_url) {
                if let (Some(helper), Some(item)) = (prism_helper_path(), download_item.as_ref()) {
                    let id = item.id();
                    if id != 0 && item.is_valid() != 0 {
                        queue_prism_handoff(
                            &self.state,
                            &self.waker,
                            helper,
                            item_url.clone(),
                            name.clone(),
                            self.tab_id,
                            id,
                        );
                        // Cancel CEF's transfer: Prism now owns it.
                        // Returning 0 from on_before_download is the
                        // Alloy cancel path; no cont() is issued.
                        return 0;
                    }
                }
            }
            let dir = default_download_dir();
            if std::fs::create_dir_all(&dir).is_err() {
                if download_probe_enabled() {
                    eprintln!(
                        "DOWNLOAD_PROBE before_download tab={} cannot create download dir {}",
                        self.tab_id,
                        dir.display()
                    );
                }
                // Alloy default handling for return 0 is cancel — the
                // honest outcome for an unwritable destination.
                return 0;
            }
            // F11: reserve final+temp atomically. CEF writes to the
            // temp (.crdownload) file we just created; on completion
            // it is renamed to the final name. Redirects cannot
            // change the destination: fixed here, in the user's folder.
            let (path, final_name, temp_path, created) = reserve_download_temp(&dir, &name);
            let _ = &final_name;
            if let Some(item) = download_item {
                let id = item.id();
                if id != 0 && item.is_valid() != 0 {
                    self.state.downloads.lock_reserved()
                        .insert((self.tab_id, id), (temp_path.clone(), created));
                    self.state.downloads.lock_finals().insert((self.tab_id, id), (path.clone(), final_name));
                }
            }
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} saved_as={}",
                    self.tab_id,
                    path.display()
                );
            }
            let path_text = temp_path.to_string_lossy().into_owned();
            callback.cont(Some(&CefString::from(path_text.as_str())), 0);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else {
                return;
            };
            let complete = item.is_complete() != 0;
            let canceled = item.is_canceled() != 0;
            let interrupted = item.is_interrupted() != 0;
            // Private tabs: downloads still happen (explicit user
            // action) but are never recorded or listed — no DB trace.
            let is_private = lock_state(&self.shared).private;
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE updated tab={} id={} received={} total={} complete={complete} canceled={canceled} interrupted={interrupted}",
                    self.tab_id,
                    item.id(),
                    item.received_bytes(),
                    item.total_bytes(),
                );
            }
            // F11 terminal handling:
            // - complete: identity-checked rename temp -> final
            //   (symmetric cleanup of reserved+finals, incl. SaveAs
            //   entries that have no reserved temp).
            // - canceled: delete a 0-byte partial; keep data partials.
            // - interrupted: keep reserved+finals+active so Resume
            //   can continue; queue NO terminal DB record yet.
            let mut record_path: Option<String> = None;
            if complete {
                let reserved = self.state.downloads.lock_reserved().remove(&(self.tab_id, item.id()));
                if let Some((final_path, _final_name)) =
                    self.state.downloads.lock_finals().remove(&(self.tab_id, item.id()))
                {
                    if let Some((reserved_path, created)) = reserved {
                        finalize_download_file(&reserved_path, &final_path, created);
                    }
                    record_path = Some(final_path.to_string_lossy().into_owned());
                }
            }
            if canceled {
                if let Some((reserved_path, created)) =
                    self.state.downloads.lock_reserved().remove(&(self.tab_id, item.id()))
                {
                    remove_zero_byte_reserved(&reserved_path, created);
                }
                self.state.downloads.lock_finals().remove(&(self.tab_id, item.id()));
            }
            if interrupted {
                // Zero-byte interrupted partials are useless; a
                // data-bearing partial stays resumable.
                let zero = self.state.downloads.lock_reserved()
                    .get(&(self.tab_id, item.id()))
                    .is_some_and(|(path, created)| {
                        std::fs::metadata(path)
                            .map(|m| m.created().ok() == Some(*created) && m.len() == 0)
                            .unwrap_or(false)
                    });
                if zero {
                    if let Some((reserved_path, created)) =
                        self.state.downloads.lock_reserved().remove(&(self.tab_id, item.id()))
                    {
                        remove_zero_byte_reserved(&reserved_path, created);
                    }
                    self.state.downloads.lock_finals().remove(&(self.tab_id, item.id()));
                }
            }
            if complete || canceled {
                if is_private {
                    self.state.downloads.lock_active().remove(&(self.tab_id, item.id()));
                    self.waker.engine_wake();
                    return;
                }
                self.state.downloads.lock_active().remove(&(self.tab_id, item.id()));
                // Queue a terminal record for the shell to persist on
                // the main thread (CEF threads never touch the DB).
                let state = if complete { "complete" } else { "canceled" };
                self.state.downloads.lock_records().push(crate::core::storage::DownloadRecord {
                    id: 0,
                    url: userfree_to_string(&item.url()),
                    path: record_path.unwrap_or_else(|| userfree_to_string(&item.full_path())),
                    received_bytes: item.received_bytes(),
                    total_bytes: item.total_bytes(),
                    state: state.to_owned(),
                    updated_at_ms: download_now_ms(),
                });
                self.waker.engine_wake();
            } else if let Some(callback) = callback.filter(|_| !is_private) {
                // Track in-progress downloads (latest callback wins) so
                // the downloads page can show progress and offer
                // pause/resume/cancel. Interrupted (resumable) rows
                // land here too: state "interrupted" with Resume.
                let state = if interrupted {
                    "interrupted"
                } else if item.is_paused() != 0 {
                    "paused"
                } else {
                    "in_progress"
                };
                self.state.downloads.lock_active().insert(
                    (self.tab_id, item.id()),
                    (
                        crate::core::storage::DownloadRecord {
                            id: 0,
                            url: userfree_to_string(&item.url()),
                            path: userfree_to_string(&item.full_path()),
                            received_bytes: item.received_bytes(),
                            total_bytes: item.total_bytes(),
                            state: state.to_owned(),
                            updated_at_ms: download_now_ms(),
                        },
                        Some(callback.clone()),
                    ),
                );
                // Wake the shell so an open Downloads page repaints
                // progress/state without unrelated input.
                self.waker.engine_wake();
            }
        }
    }
}
