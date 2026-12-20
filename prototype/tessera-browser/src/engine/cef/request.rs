use std::sync::{Arc, Mutex, OnceLock};

use cef::{Basetime, ImplSslinfo, ImplX509CertPrincipal, ImplX509Certificate, Sslinfo};
use url::Url;

use super::super::same_url;
use super::{lock_state, userfree_to_string, LoadFailure, SharedState};

/// What `on_open_urlfrom_tab` should do for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenUrlAction {
    /// Not a new-tab intent: let the source browser navigate.
    ProceedSource,
    /// Intercept into a managed tab (and cancel the source navigation).
    Intercept,
    /// New-tab intent we refuse: cancel, never yank the source tab.
    CancelOnly,
}

pub(super) fn open_urlfrom_tab_action(
    disposition: i32,
    user_gesture: bool,
    url_empty: bool,
    shutting_down: bool,
) -> OpenUrlAction {
    if !(3..=6).contains(&disposition) {
        return OpenUrlAction::ProceedSource;
    }
    if shutting_down || !user_gesture || url_empty {
        return OpenUrlAction::CancelOnly;
    }
    OpenUrlAction::Intercept
}

/// Temporary request-probe logging switch (`TESSERA_REQUEST_PROBE=1`).
pub(super) static REQUEST_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn request_probe_enabled() -> bool {
    *REQUEST_PROBE.get_or_init(|| {
        std::env::var("TESSERA_REQUEST_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

/// Scheme of `url` for probe classification: the parsed scheme when the
/// URL parses, a lowercased scheme-like prefix before `:` when it does
/// not, else `"none"`.
pub(super) fn url_scheme(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        return parsed.scheme().to_owned();
    }
    match url.split_once(':') {
        Some((prefix, _))
            if !prefix.is_empty()
                && prefix
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic())
                && prefix
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.')) =>
        {
            prefix.to_ascii_lowercase()
        }
        _ => "none".to_owned(),
    }
}

/// R2 navigation scheme allowlist, applied in `on_before_browse` to
/// main-frame and subframe requests alike. Everything outside this
/// set (mailto:, tel:, custom app schemes, unknown, empty) is canceled
/// before CEF acts on it. `tessera://` never reaches CEF (shell-internal).
pub(super) fn browse_scheme_allowed(scheme: &str) -> bool {
    matches!(
        scheme,
        "http" | "https" | "file" | "data" | "blob" | "about"
    )
}

/// Fields of one `on_before_browse` observation, grouped so the probe
/// line builder stays a single pure function.
#[derive(Default)]
pub(super) struct BrowseProbeFields {
    pub(super) tab_id: u64,
    pub(super) is_main: bool,
    pub(super) user_gesture: i32,
    pub(super) is_redirect: i32,
    pub(super) transition: i32,
    pub(super) resource_type: i32,
    pub(super) method: String,
    pub(super) url: String,
}

/// One `before_browse` probe line. Pure so the format (incl. scheme
/// extraction and control-character flattening) is unit-testable.
pub(super) fn before_browse_probe_line(fields: &BrowseProbeFields) -> String {
    format!(
        "REQUEST_PROBE before_browse tab={} main={} gesture={} \
         redirect={} transition={} resource={} \
         method={} scheme={} url={}",
        fields.tab_id,
        fields.is_main,
        fields.user_gesture,
        fields.is_redirect,
        fields.transition,
        fields.resource_type,
        clean_cert_name(fields.method.clone()),
        url_scheme(&fields.url),
        clean_cert_name(fields.url.clone())
    )
}

/// What a certificate error code means for the user-facing message. The
/// numeric code is CEF's `cef_errorcode_t`; `details` carries the
/// presented certificate's subject/issuer/expiry when CEF provides
/// them (informational only — it never implies the cert was validated).
pub(super) fn cert_error_message(code: i32, request_url: &str, details: Option<&str>) -> String {
    let host = Url::parse(request_url)
        .ok()
        .and_then(|url| url.host_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "unknown host".to_owned());
    let suffix = details
        .filter(|text| !text.is_empty())
        .map(|text| format!(" ({text})"))
        .unwrap_or_default();
    format!("Certificate error ({code}): connection blocked for {host}{suffix}")
}

/// Convert a CEF basetime (microseconds since the Windows epoch) to a
/// UTC calendar date. Calls the sys-level conversion directly: the
/// safe wrapper (`time_from_basetime`) clones its out-param, converts
/// the clone, and never copies back — the caller's struct stays zeroed
/// (verified live against the pinned bindings).
pub(super) fn basetime_ymd(value: Basetime) -> Option<(i32, i32, i32)> {
    if value.val <= 0 {
        return None;
    }
    let mut time = cef::sys::_cef_time_t {
        year: 0,
        month: 0,
        day_of_week: 0,
        day_of_month: 0,
        hour: 0,
        minute: 0,
        second: 0,
        millisecond: 0,
    };
    // SAFETY: `time` is a live, exclusively owned struct passed by
    // mutable pointer for the duration of the call; `value` is converted
    // by value. The C function writes only through the out pointer.
    let rc = unsafe { cef::sys::cef_time_from_basetime(value.into(), &mut time) };
    if rc == 0 {
        return None;
    }
    if time.year <= 0 || !(1..=12).contains(&time.month) || !(1..=31).contains(&time.day_of_month) {
        return None;
    }
    Some((time.year, time.month, time.day_of_month))
}

/// Trim a cert-derived name and flatten control characters (incl.
/// newlines) to spaces so it is safe for single-line display/logging.
pub(super) fn clean_cert_name(raw: String) -> String {
    raw.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Extract human-readable details from the presented certificate, if
/// any. Every absent/empty field is skipped; `None` when nothing
/// usable was provided.
pub(super) fn cert_details(ssl_info: Option<&Sslinfo>) -> Option<String> {
    let cert = ssl_info.and_then(|info| info.x509_certificate())?;
    let mut parts = Vec::new();
    if let Some(subject) = cert.subject() {
        let name = clean_cert_name(userfree_to_string(&subject.display_name()));
        if !name.is_empty() {
            parts.push(format!("subject: {name}"));
        }
    }
    if let Some(issuer) = cert.issuer() {
        let name = clean_cert_name(userfree_to_string(&issuer.display_name()));
        if !name.is_empty() {
            parts.push(format!("issuer: {name}"));
        }
    }
    if let Some((year, month, day)) = basetime_ymd(cert.valid_expiry()) {
        parts.push(format!("expires: {year:04}-{month:02}-{day:02}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

/// Does `url` belong to the page this tab is currently showing/loading?
/// Matches the full URL or just the origin (auth challenges arrive by
/// origin). Guards the single-slot `SharedState.error` from cross-talk:
/// a subresource/proxy failure on a healthy page, or a late IO-thread
/// auth callback landing after a re-navigation, must not stamp its
/// error onto the wrong page.
pub(super) fn tab_url_matches(state: &SharedState, url: &str) -> bool {
    let candidates = [state.current_url.as_deref(), state.expected_url.as_deref()];
    candidates.into_iter().flatten().any(|candidate| {
        same_url(candidate, url)
            || match (Url::parse(candidate), Url::parse(url)) {
                (Ok(current), Ok(other)) => current.origin() == other.origin(),
                _ => false,
            }
    })
}

/// F8: hosts whose certificate we refused in this session. A later
/// navigation to the same origin is cancelled in `on_before_browse`
/// before CEF can show its Proceed interstitial — the shell's typed
/// TLS error page (F7) is the only surface, so nothing auto-continues
/// and there is no silent downgrade. Session-only by design (a restart
/// clears it; the user explicitly re-navigating re-asks Chromium).
pub(super) static CERT_DENIED_HOSTS: OnceLock<Mutex<std::collections::HashSet<String>>> =
    OnceLock::new();

pub(super) fn cert_denied_hosts() -> &'static Mutex<std::collections::HashSet<String>> {
    CERT_DENIED_HOSTS.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

pub(super) fn remember_cert_denied(host: &str) {
    if host.is_empty() {
        return;
    }
    let mut guard = match cert_denied_hosts().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert(host.to_ascii_lowercase());
}

pub(super) fn cert_host_denied(host: &str) -> bool {
    let guard = match cert_denied_hosts().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.contains(&host.to_ascii_lowercase())
}

/// Lowercase host of a URL (empty when unparseable). Pure; tested (F8).
pub(super) fn host_of_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(ToOwned::to_owned))
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Set the typed failure (+ text mirror) only when it belongs to this
/// tab's current navigation and the tab was not closed by the shell.
pub(super) fn set_tab_failure(shared: &Arc<Mutex<SharedState>>, url: &str, failure: LoadFailure) {
    let mut state = lock_state(shared);
    if !state.closed && tab_url_matches(&state, url) {
        state.error = Some(failure.detail().to_owned());
        state.failure = Some(failure);
        state.error_suspended = true;
    }
}

/// Set the tab's shell error only when the failure belongs to this tab's
/// current navigation and the tab was not closed by the shell.
pub(super) fn set_tab_error(shared: &Arc<Mutex<SharedState>>, url: &str, message: String) {
    let mut state = lock_state(shared);
    if !state.closed && tab_url_matches(&state, url) {
        state.error = Some(message);
    }
}
