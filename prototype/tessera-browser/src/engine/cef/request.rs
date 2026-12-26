use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::rc::Rc;
use cef::{
    wrap_request_handler, AuthCallback, Basetime, Browser, Callback, CefString, Errorcode, Frame,
    ImplAuthCallback, ImplCallback, ImplFrame, ImplMediaAccessCallback, ImplRequest,
    ImplRequestHandler, ImplSslinfo, ImplX509CertPrincipal, ImplX509Certificate, Request,
    RequestHandler, ResourceRequestHandler, SelectClientCertificateCallback, Sslinfo,
    TerminationStatus, WindowOpenDisposition, WrapRequestHandler, X509Certificate,
};
use url::Url;

use crate::engine::{ProtocolConsentEvent, UiWaker};

use super::super::same_url;
use super::network::{https_first_enabled, https_upgrade};
use super::permission::{refresh_tab_suspension, PermissionCallback};
use super::{
    lock_state, userfree_to_string, vault_http_auth, CefResourceRequestHandler, LoadFailure,
    SharedState,
};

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

/// Extension-page exception: the extension popup/background browsers
/// may navigate within `tessera-extension://`. Background ids sit at
/// `u64::MAX - key - 1` (top band); popup ids at `u64::MAX/2 - key - 1`
/// (second band, just below the midpoint). Session tab ids start at 1
/// and the welcome is 0, so both bands are far above every real tab.
/// Regular tabs are additionally gated by `extension_page_browse_allowed`
/// against the one extension host their `SharedState` was opened for.
pub(super) fn extension_browse_allowed(scheme: &str, tab_id: u64) -> bool {
    if scheme != "tessera-extension" {
        return false;
    }
    // Background band: u64::MAX - key - 1 for small keys.
    // Popup band: u64::MAX/2 - key - 1 (just below the midpoint).
    tab_id > (u64::MAX / 2) - 1_000_000
}

/// Extension host a regular tab is allowed to load as an extension
/// page (`runtime.openOptionsPage`, `tabs.create` with a
/// `tessera-extension://` URL). `None` for every other URL, so the
/// default for ordinary web tabs stays fail-closed.
pub(super) fn extension_page_host_for_url(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    if parsed.scheme() != "tessera-extension" {
        return None;
    }
    let host = parsed.host_str()?;
    super::extensions::extension_scheme_host_allowed(host).then(|| host.to_owned())
}

/// Regular-tab extension-page gate: only a main-frame navigation to
/// the exact extension host pinned on the tab's `SharedState` is
/// allowed. Web content that later navigates the same tab to another
/// scheme loses the pin (see `on_before_browse`).
pub(super) fn extension_page_browse_allowed(
    scheme: &str,
    url_host: Option<&str>,
    is_main_frame: bool,
    pinned_host: Option<&str>,
) -> bool {
    scheme == "tessera-extension"
        && is_main_frame
        && matches!(
            (url_host, pinned_host),
            (Some(actual), Some(expected)) if actual == expected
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
#[derive(Default)]
pub(crate) struct CertRegistry {
    pub(crate) denied: Mutex<std::collections::HashSet<String>>,
}

impl CertRegistry {
    pub(crate) fn remember(&self, host: &str) {
        if host.is_empty() {
            return;
        }
        crate::engine::cef_state::lock(&self.denied).insert(host.to_ascii_lowercase());
    }

    pub(crate) fn is_denied(&self, host: &str) -> bool {
        crate::engine::cef_state::lock(&self.denied).contains(&host.to_ascii_lowercase())
    }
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

wrap_request_handler! {
    pub(super) struct CefRequestHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<crate::engine::cef_state::CefState>,
    }

    impl RequestHandler {
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            // S6: always install — on_protocol_execution must be
            // reachable even with the DNR blocker/cookies off (deny-first
            // is the only thing standing between a page and a silent OS
            // launch). The other callbacks no-op when their feature is
            // off (DNR returns Pass / cookie filter guards).
            let (is_private, is_welcome) = {
                let state = lock_state(&self.shared);
                (state.private, state.welcome)
            };
            Some(CefResourceRequestHandler::new(
                self.tab_id,
                is_navigation != 0,
                request_initiator
                    .map(CefString::to_string)
                    .unwrap_or_default(),
                is_private,
                is_welcome,
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            // R2 scheme allowlist (from the Task 5 probe): navigation
            // requests outside {http, https, file, data, blob, about}
            // are canceled here — mailto:/tel:/custom app schemes from
            // page content never start a navigation (no OS hand-off,
            // no error-page navigation). The request is read-only per
            // the CEF contract; we only read url/method/transition/
            // resource-type and never mutate it. Probe logging (Task 5)
            // is unchanged aside from the new `blocked` outcome.
            let url = request
                .as_ref()
                .map(|request| userfree_to_string(&request.url()))
                .unwrap_or_default();
            let scheme = url_scheme(&url);
            // Welcome exception (spec §Bridge layer 1): only the exact
            // tessera://welcome main-frame navigation, only from the
            // browser flagged welcome at creation. Every other browser
            // navigating there is cancelled below like any bad scheme.
            let is_main_frame = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
            let welcome_ok = scheme == "tessera"
                && super::scheme::welcome_browse_allowed(
                    &url,
                    is_main_frame,
                    lock_state(&self.shared).welcome,
                );
            let pinned_ext_host = lock_state(&self.shared).ext_page_host.clone();
            let url_host = Url::parse(&url)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_owned));
            let allowed = browse_scheme_allowed(&scheme)
                || welcome_ok
                || extension_browse_allowed(&scheme, self.tab_id)
                || extension_page_browse_allowed(
                    &scheme,
                    url_host.as_deref(),
                    is_main_frame,
                    pinned_ext_host.as_deref(),
                );
            // A regular extension-page tab keeps its host pin only while
            // it stays on that extension origin: any allowed main-frame
            // navigation to a web scheme clears it so ordinary content in
            // the same tab can never navigate back into extension pages.
            if allowed && is_main_frame && scheme != "tessera-extension" {
                let mut state = lock_state(&self.shared);
                state.ext_page_host = None;
            }
            // F8: a host whose certificate was refused earlier this
            // session never reaches Chromium again — cancel here and
            // show the typed TLS error page. Never silently continued,
            // never downgraded to http.
            if allowed
                && scheme == "https"
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                let host = host_of_url(&url);
                if self.state.certs.is_denied(&host) {
                    let detail = format!(
                        "Certificate refused earlier in this session: connection blocked for {host}"
                    );
                    let mut state = lock_state(&self.shared);
                    if !state.closed {
                        state.error = Some(detail.clone());
                        state.failure = Some(LoadFailure::Tls { url: url.clone(), detail });
                        state.error_suspended = true;
                    }
                    drop(state);
                    self.waker.engine_wake();
                    if request_probe_enabled() {
                        eprintln!(
                            "REQUEST_PROBE before_browse_cert_denied tab={} host={host}",
                            self.tab_id
                        );
                    }
                    return 1;
                }
            }
            // R6 HTTPS-first: upgrade insecure main-frame navigations
            // by canceling and loading the https URL in this tab.
            // Subresources/redirects are left to page/HSTS handling.
            if allowed
                && https_first_enabled()
                && scheme == "http"
                && is_redirect == 0
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(upgraded) = https_upgrade(&url) {
                    if let Some(frame) = frame {
                        frame.load_url(Some(&CefString::from(upgraded.as_str())));
                    }
                    return 1;
                }
            }
            // Phase 6E: tracking-param stripping for http(s)
            // main-frame GET navigations. Cancel + load the
            // cleaned URL so exactly one request leaves (the raw
            // URL never loads). Exempt: private tabs (never
            // rewritten), Shields `disable_param_stripping` hosts,
            // and non-GET requests (a cancel+GET would break POST
            // flows). Redirects are stripped too: each redirect
            // target is re-evaluated here as its own navigation.
            // Composes with HTTPS-first above: HTTP URLs it did
            // not handle (disabled, redirect target, or
            // non-upgradable) are stripped here; a cleaned
            // redirect target re-enters as a fresh navigation
            // and is upgraded then if HTTPS-first is on.
            if allowed
                && (scheme == "http" || scheme == "https")
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                let is_private = lock_state(&self.shared).private;
                let method = request
                    .as_ref()
                    .map(|r| userfree_to_string(&r.method()))
                    .unwrap_or_default();
                if !is_private && method.eq_ignore_ascii_case("GET") {
                    let exempt = {
                        let guard = crate::engine::cef_state::lock(&self.state.shields);
                        crate::core::shields::shields_host_key(&url)
                            .and_then(|key| guard.get(&key))
                            .is_some_and(|ov| ov.disable_param_stripping)
                    };
                    if !exempt {
                        let cleaned =
                            crate::core::links::strip_tracking_params(&url, false);
                        if cleaned != url {
                            if let Some(frame) = frame {
                                frame.load_url(Some(&CefString::from(cleaned.as_str())));
                            }
                            return 1;
                        }
                    }
                }
            }
            if request_probe_enabled() {
                let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
                let (method, transition, resource_type) = match request.as_ref() {
                    Some(request) => {
                        let transition_type = request.transition_type();
                        let transition_raw: cef::sys::cef_transition_type_t =
                            *transition_type.as_ref();
                        let resource = request.resource_type();
                        let resource_raw: cef::sys::cef_resource_type_t = *resource.as_ref();
                        (
                            userfree_to_string(&request.method()),
                            transition_raw as i32,
                            resource_raw as i32,
                        )
                    }
                    None => (String::new(), -1, -1),
                };
                eprintln!(
                    "{}",
                    before_browse_probe_line(&BrowseProbeFields {
                        tab_id: self.tab_id,
                        is_main,
                        user_gesture,
                        is_redirect,
                        transition,
                        resource_type,
                        method,
                        url: url.clone(),
                    })
                );
                if !allowed {
                    eprintln!(
                        "REQUEST_PROBE before_browse_blocked tab={} scheme={scheme}",
                        self.tab_id
                    );
                }
            }
            // S6: an offerable external scheme (mailto:/tel:/webcal:)
            // still cancels the navigation, but first offers the
            // user the consent prompt — page clicks often only ever
            // reach this callback, never on_protocol_execution.
            if !allowed && crate::core::protocol::scheme_offerable(&scheme) {
                let command = crate::core::protocol::target_command(&scheme);
                let app =
                    crate::core::protocol::target_label(&scheme, command.as_deref());
                self.waker.protocol_consent(ProtocolConsentEvent {
                    tab_id: self.tab_id,
                    url: url.clone(),
                    scheme: scheme.clone(),
                    app_label: app,
                });
            }
            if allowed { 0 } else { 1 }
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            // Ctrl/middle-click intents arrive here (not on_before_popup):
            // route new-tab dispositions into managed tabs and cancel the
            // same-tab navigation. Everything else proceeds in the source
            // browser exactly as before.
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let disposition = target_disposition.get_raw();
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE open_urlfrom_tab tab={} disposition={disposition} gesture={user_gesture} url={url}",
                    self.tab_id
                );
            }
            match open_urlfrom_tab_action(
                disposition,
                user_gesture != 0,
                url.is_empty(),
                self.state.lifecycle.shutting_down.load(Ordering::Acquire),
            ) {
                // Not a new-tab intent: proceed in the source browser.
                OpenUrlAction::ProceedSource => 0,
                // New-tab intent we refuse (no gesture/shutdown/empty):
                // cancel rather than yank the current tab to the URL.
                OpenUrlAction::CancelOnly => 1,
                OpenUrlAction::Intercept => {
                    let popup_tab_id = crate::core::allocate_tab_id();
                    let (opener_bounds, opener_private, opener_space_key) = {
                        let state = lock_state(&self.shared);
                        (state.bounds, state.private, state.space_key.clone())
                    };
                    // No CEF-created browser here: the shell create path
                    // builds it after adoption (create_posted=false).
                    self.state.popups.register(
                        popup_tab_id,
                        &url,
                        opener_bounds,
                        false,
                        opener_private,
                        opener_space_key,
                    );
                    let activate = disposition != 4; // not NEW_BACKGROUND_TAB
                    if !self.waker.open_popup_tab(
                        popup_tab_id,
                        self.tab_id,
                        url,
                        activate,
                        opener_private,
                    ) {
                        // Shell loop gone: roll back the registration so
                        // it cannot leak; the navigation is still canceled.
                        self.state.popups.cleanup_registration(popup_tab_id);
                    }
                    1
                }
            }
        }

        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            cert_error: Errorcode,
            request_url: Option<&CefString>,
            ssl_info: Option<&mut Sslinfo>,
            callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            // Policy (F8): Tessera never continues a bad-cert request —
            // return 1 and execute the callback's cancel() ourselves
            // (cont() would CONTINUE it). The typed TLS failure hides
            // the CEF child (error_suspended), so Chromium's own SSL
            // interstitial — and its Proceed link — is never reachable
            // in the shell; the shell error page (F7) with the accurate
            // ssl_info details is the only surface. The host is
            // remembered for the session, so later navigations are
            // cancelled in on_before_browse before CEF can re-ask.
            // Nothing is ever auto-continued or downgraded to http.
            let url = request_url.map(CefString::to_string).unwrap_or_default();
            let code = cef::sys::cef_errorcode_t::from(cert_error) as i32;
            let details = cert_details(ssl_info.as_deref());
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE certificate_error tab={} code={code} details={}",
                    self.tab_id,
                    details.as_deref().unwrap_or("")
                );
            }
            self.state.certs.remember(&host_of_url(&url));
            set_tab_failure(
                &self.shared,
                &url,
                LoadFailure::Tls {
                    url: url.clone(),
                    detail: cert_error_message(code, &url, details.as_deref()),
                },
            );
            if let Some(callback) = callback {
                callback.cancel();
            }
            self.waker.engine_wake();
            1
        }

        fn auth_credentials(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            is_proxy: ::std::os::raw::c_int,
            host: Option<&CefString>,
            port: ::std::os::raw::c_int,
            realm: Option<&CefString>,
            scheme: Option<&CefString>,
            callback: Option<&mut AuthCallback>,
        ) -> ::std::os::raw::c_int {
            // Policy: when CEF does consult this callback (proxy and
            // subresource challenges), authentication is denied in M1
            // (return 0 = cancel immediately, documented; no credentials
            // are ever supplied implicitly). Live-probed caveat: main-frame
            // basic auth in this Alloy build never reaches this handler —
            // Chromium shows its own sign-in dialog (explicit user typing)
            // and Cancel yields the 401 body. That Chromium default is
            // accepted for main-frame auth in M1; a shell prompt that owns
            // the flow end-to-end is M6 polish.
            let host_text = host.map(CefString::to_string).unwrap_or_default();
            let origin_text = origin_url.map(CefString::to_string).unwrap_or_default();
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE auth_credentials tab={} origin={} is_proxy={is_proxy} host={} port={port} realm={} scheme={}",
                    self.tab_id,
                    origin_text,
                    host_text,
                    realm.map(CefString::to_string).unwrap_or_default(),
                    scheme.map(CefString::to_string).unwrap_or_default(),
                );
            }
            // R6 step 6: vault-backed HTTP auth. Only for server (not
            // proxy) challenges with a callback, after Hello consent,
            // and only at the exact origin — the stored sealed blob is
            // unsealed here (contains "username\npassword"). Any
            // failure falls through to the deny path below; nothing is
            // ever supplied without consent + exact-origin match.
            // F9/F21: private tabs never read the vault (no Hello
            // prompt, no credential supply) — deny falls through.
            if is_proxy == 0 && !lock_state(&self.shared).private {
                if let Some(callback) = callback {
                    if let Some((username, password)) =
                        vault_http_auth(&origin_text, &host_text, port)
                    {
                        callback.cont(
                            Some(&CefString::from(username.as_str())),
                            Some(&CefString::from(password.as_str())),
                        );
                        return 1;
                    }
                }
            }
            set_tab_error(
                &self.shared,
                &origin_text,
                format!("Authentication required for {host_text} (no saved sign-in for this site)"),
            );
            self.waker.engine_wake();
            0
        }

        fn on_select_client_certificate(
            &self,
            _browser: Option<&mut Browser>,
            is_proxy: ::std::os::raw::c_int,
            host: Option<&CefString>,
            port: ::std::os::raw::c_int,
            certificates: Option<&[Option<X509Certificate>]>,
            _callback: Option<&mut SelectClientCertificateCallback>,
        ) -> ::std::os::raw::c_int {
            // Policy: present no client certificate in M1. Return 1 without
            // calling Select — documented as "continue without using any
            // certificate" — which also suppresses CEF's default selection
            // dialog (returning 0 would show it when a list is offered).
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE select_client_certificate tab={} is_proxy={is_proxy} host={} port={port} certs={}",
                    self.tab_id,
                    host.map(CefString::to_string).unwrap_or_default(),
                    certificates.map(<[Option<X509Certificate>]>::len).unwrap_or(0),
                );
            }
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            status: TerminationStatus,
            error_code: ::std::os::raw::c_int,
            error_string: Option<&CefString>,
        ) {
            // Surface renderer crashes as a load error instead of a frozen
            // page. Only the error slot is touched: a renderer crash does
            // not kill the browser or its HWND, and clearing created/hwnd
            // here would wedge the tab permanently (nothing re-sets them
            // except on_after_created, which will not fire again for this
            // browser). Memory-eviction terminations are proactive reclaim,
            // not crashes, and get no error. Shell-closed tabs are skipped
            // entirely (on_before_close owns that path).
            // TS_EVICTED_FOR_MEMORY == 6 in cef_termination_status_t; the
            // safe wrapper's get_raw() yields the i32 discriminant.
            let evicted = status.get_raw() == 6;
            let detail = error_string
                .map(CefString::to_string)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("exit code {error_code}"));
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE render_process_terminated tab={} status={status:?} detail={detail}",
                    self.tab_id
                );
            }
            // The renderer is gone: any pending JS dialog callback for
            // this tab is dead — drop it and dismiss the shell prompt
            // (same cleanup as on_before_close).
            for (request_id, _) in self.state.js_dialogs.take_for_tab(self.tab_id) {
                self.waker.js_dialog_cancelled(request_id);
            }
            for (request_id, entry) in self.state.permissions.take_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in self.state.context_menu.take_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
            {
                let mut state = lock_state(&self.shared);
                if !state.closed && !evicted {
                    state.failure = Some(LoadFailure::Crashed { detail: detail.clone() });
                    state.error_suspended = true;
                    state.error = Some(format!("Page crashed ({detail})"));
                }
            }
            self.waker.engine_wake();
        }
    }
}
