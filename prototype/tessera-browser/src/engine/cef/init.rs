use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use cef::args::Args;
use cef::{api_hash, execute_process, initialize, sys, CefString, LogSeverity, Settings};

use super::handlers::CefHostApp;
use super::{cef_cache_dir, INIT};

/// CEF 148+ requires every process to pin an API version through
/// `cef_api_hash` before any other CEF call; otherwise the first vtable
/// dispatch aborts with "called with invalid version -1".
fn pin_api_version() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
}

/// Windows sandbox context handed over by CEF's `bootstrap.exe` via
/// the client DLL's `RunWinMain` entry (sandbox feature). Stored as
/// `usize` because the raw pointer must cross the entry boundary into
/// `execute_process`/`initialize` calls made later on this thread.
/// Null in the plain (non-sandbox) binary path.
static SANDBOX_INFO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_sandbox_info(info: *mut u8) {
    SANDBOX_INFO.store(info as usize, Ordering::Release);
}

fn sandbox_info() -> *mut u8 {
    SANDBOX_INFO.load(Ordering::Acquire) as *mut u8
}

/// Process-wide CEF helper check. Must be called before any winit window or
/// event loop exists: CEF launches helper processes by re-running this
/// executable with `--type=...`, and `execute_process` runs them.
pub fn preflight() -> Option<i32> {
    // Check the process arguments directly: no CEF API may be called before
    // `execute_process` / `initialize` decides which role this process has.
    let is_helper = std::env::args()
        .skip(1)
        .any(|arg| arg == "--type" || arg.starts_with("--type="));
    if !is_helper {
        return None;
    }
    pin_api_version();
    let args = Args::new();
    // Custom schemes must register in EVERY process (cef_app_capi.h:
    // "called on the main thread for each process"); passing None here
    // left renderer helpers unaware of tessera:// and they refused to
    // commit its navigations. The app's state is unused in helpers.
    let mut app = CefHostApp::new(std::sync::Arc::new(
        crate::engine::cef_state::CefState::default(),
    ));
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox_info());
    if code >= 0 {
        Some(code)
    } else {
        None
    }
}

/// Write `crash_reporter.cfg` beside the exe if missing (R2). Local
/// storage only: no ServerURL, so crash dumps stay on this machine
/// under `%LOCALAPPDATA%\Tessera\User Data` (AppName). Best-effort —
/// a failure here must never block startup.
fn write_crash_reporter_config() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let path = dir.join("crash_reporter.cfg");
    if path.exists() {
        return;
    }
    let config = format!(
        "[Config]\nProductName=Tessera\nProductVersion={}\nAppName=Tessera\nMaxDatabaseSizeInMb=20\nMaxDatabaseAgeInDays=5\n",
        env!("CARGO_PKG_VERSION")
    );
    if let Err(err) = std::fs::write(&path, config) {
        eprintln!("tessera: crash_reporter.cfg write failed: {err}");
    }
}

/// R5 DevTools gate: human-facing DevTools and the remote-debugging
/// port are opt-in only, via `TESSERA_DEVTOOLS=1` (or `true`). Read
/// once at first use so a running process cannot toggle it.
static DEVTOOLS_ENABLED: OnceLock<bool> = OnceLock::new();

/// Pure parsing for the `TESSERA_DEVTOOLS` gate: true only for `1` or
/// `true` (case-insensitive, surrounding whitespace ignored).
pub(super) fn devtools_gate(env_value: Option<&str>) -> bool {
    env_value.is_some_and(|value| {
        let value = value.trim();
        value.eq_ignore_ascii_case("1") || value.eq_ignore_ascii_case("true")
    })
}

pub fn devtools_enabled() -> bool {
    *DEVTOOLS_ENABLED.get_or_init(|| {
        let value = std::env::var("TESSERA_DEVTOOLS").ok();
        devtools_gate(value.as_deref())
    })
}

pub(super) fn ensure_initialized(
    state: &std::sync::Arc<crate::engine::cef_state::CefState>,
) -> Result<(), String> {
    let result = INIT.get_or_init(|| {
        pin_api_version();
        let cache_dir = cef_cache_dir();
        std::fs::create_dir_all(&cache_dir)
            .map_err(|error| format!("cannot create CEF cache directory: {error}"))?;
        let cache_path = cache_dir.to_string_lossy().into_owned();
        write_crash_reporter_config();
        // Parse/load the adblock engine once (serialized cache in the
        // CEF cache dir; EasyList parse is ~100ms, paid at startup).
        let _ = state.adblock.ensure_loaded(&cache_dir);

        let settings = Settings {
            // Sandbox builds (bootstrap.exe + client DLL) run with the
            // Chromium sandbox; plain binary builds cannot (no token).
            no_sandbox: if cfg!(feature = "sandbox") { 0 } else { 1 },
            multi_threaded_message_loop: 1,
            // R5: remote debugging shares the DevTools env gate; 0
            // (CEF default, port closed) unless explicitly opted in.
            remote_debugging_port: if devtools_enabled() { 9222 } else { 0 },
            cache_path: CefString::from(cache_path.as_str()),
            root_cache_path: CefString::from(cache_path.as_str()),
            // Surface CEF warnings in dev builds (sandbox/GPU/fallback
            // diagnostics); release stays quiet.
            log_severity: if cfg!(debug_assertions) {
                LogSeverity::WARNING
            } else {
                LogSeverity::DISABLE
            },
            ..Default::default()
        };

        let args = Args::new();
        let mut app = CefHostApp::new(std::sync::Arc::clone(state));
        let code = initialize(
            Some(args.as_main_args()),
            Some(&settings),
            Some(&mut app),
            sandbox_info(),
        );
        // CEF's C API returns 1 (true) on success and 0 on failure.
        if code == 0 {
            return Err("cef_initialize returned 0 (failure)".to_owned());
        }
        Ok(())
    });
    match result {
        Ok(()) => Ok(()),
        Err(error) => Err(error.clone()),
    }
}
