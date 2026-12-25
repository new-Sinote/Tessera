//! `tessera://welcome` scheme handler: serves the static welcome wizard.
//!
//! Verified against the pinned `cef = "=158.1.1"` bindings
//! (`x86_64_pc_windows_msvc.rs`):
//! - Scheme registration: `App::on_register_custom_schemes(registrar)`
//!   with `SchemeRegistrar::add_custom_scheme(Some(&name), options: i32)`;
//!   `SchemeOptions::{STANDARD, SECURE, DISPLAY_ISOLATED, FETCH_ENABLED}`
//!   combined via `get_raw()` (no `BitOr` impl on the wrapper).
//! - Factory: `register_scheme_handler_factory(scheme, domain, factory)`
//!   returning `i32`, registered from
//!   `BrowserProcessHandler::on_context_initialized` (UI thread, after init).
//! - Factory trait: `SchemeHandlerFactory::create(browser, frame,
//!   scheme_name, request) -> Option<ResourceHandler>`
//!   (`wrap_scheme_handler_factory!`).
//! - Resource trait: `ResourceHandler::{open, response_headers, read}`
//!   (`wrap_resource_handler!`); same shapes as the pinned crate's own
//!   `StreamResourceHandler` wrapper example.
//! - `BrowserSettings.background_color: u32` exists (ARGB).
//!
//! Defense in depth for the bridge surface (spec §Bridge): factory creation
//! is gated to the welcome browser's main frame on the exact welcome
//! document (actions stricter: exact document URL, no unsettled frame),
//! `on_before_browse` admits only the exact `tessera://welcome` main-frame
//! navigation from that browser, and the resource request handler cancels
//! any other `tessera` scheme request (action URLs included).

use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    wrap_resource_handler, wrap_scheme_handler_factory, Browser, Callback, CefString,
    CefStringMultimap, Frame, ImplBrowser, ImplFrame, ImplRequest, ImplResourceHandler,
    ImplResponse, ImplSchemeHandlerFactory, Request, ResourceHandler, ResourceReadCallback,
    Response, SchemeHandlerFactory, WrapResourceHandler, WrapSchemeHandlerFactory,
};

use super::userfree_to_string;
use crate::engine::cef_state::CefState;

/// Temporary scheme-probe logging switch (`TESSERA_SCHEME_PROBE=1`).
pub(super) fn scheme_probe_enabled() -> bool {
    static PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PROBE.get_or_init(|| std::env::var("TESSERA_SCHEME_PROBE").as_deref() == Ok("1"))
}

/// The exact welcome document URLs (standard schemes normalize the empty
/// path to `/`, so both spellings name the same document). Alias of
/// the shared core literal — one definition for every gate.
pub(super) const WELCOME_URL_SLASH: &str = crate::core::welcome_action::WELCOME_DOCUMENT_URL_SLASH;

const WELCOME_HTML: &str = include_str!("../../../assets/welcome.html");

/// Strict CSP sent as a response header (the page meta tag carries the
/// same policy): nothing loads except this origin's fonts/images and the
/// same-scheme action endpoint. The one cross-origin image allowance
/// is `https://*/favicon.ico`: CEF `download_image` fetches through
/// this page's renderer, so the renderer-side fetch of a custom
/// Essential's own favicon must pass img-src (Task 5 live check:
/// without it the download completes with status 0).
const WELCOME_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; \
script-src 'unsafe-inline'; img-src 'self' data: https://*/favicon.ico; \
font-src 'self' data:; connect-src tessera:; base-uri 'none'; form-action 'none'";

/// Allowlisted subset fonts (Item 6: Latin WOFF2 subsets of the
/// shell's bundled Geist TTFs, generated dev-time by
/// `scripts/subset-welcome-fonts.py`). Single table: the route
/// allowlist and the served bytes both derive from it, so a name
/// can never be routable without bytes (or vice versa). SF names
/// were removed with the SF files and fail closed (NotFound).
const FONT_FILES: [(&str, &[u8]); 4] = [
    (
        "Geist-Regular.woff2",
        include_bytes!("../../../assets/fonts/Geist-Regular.woff2"),
    ),
    (
        "Geist-Medium.woff2",
        include_bytes!("../../../assets/fonts/Geist-Medium.woff2"),
    ),
    (
        "Geist-SemiBold.woff2",
        include_bytes!("../../../assets/fonts/Geist-SemiBold.woff2"),
    ),
    (
        "GeistMono-Regular.woff2",
        include_bytes!("../../../assets/fonts/GeistMono-Regular.woff2"),
    ),
];

/// Welcome browser first-frame background for the shell's current
/// appearance: must equal the HTML `--card` ground per scheme
/// (dark `#1f1f1f`, light `#ffffff`) so the first frame matches the
/// page card in either scheme. `creation.rs` consumes this helper;
/// the unit test pins both sides against the shipped HTML.
pub(super) fn welcome_background_color(dark: bool) -> u32 {
    if dark {
        0xFF1F_1F1F
    } else {
        0xFFFF_FFFF
    }
}

/// Route of a `tessera://welcome` request path (query split off for actions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SchemeRoute {
    Index,
    Font(String),
    Favicon(String),
    Action { event: String, query: String },
    NotFound,
}

/// Map a request path (+ optional query) to a route. Pure; unit-tested.
///
/// Traversal (`..` segments, backslashes), multi-segment font/favicon/
/// action remainders, unknown font names, and malformed hosts/events are
/// all `NotFound` — the handler never touches the filesystem, so a route
/// is only ever an allowlist lookup.
pub(super) fn route_for_path(path: &str) -> SchemeRoute {
    let (path_part, query) = match path.split_once('?') {
        Some((before, after)) => (before, after),
        None => (path, ""),
    };
    if path_part.is_empty() || path_part == "/" {
        return SchemeRoute::Index;
    }
    if path_part.contains("..") || path_part.contains('\\') {
        return SchemeRoute::NotFound;
    }
    let Some(rest) = path_part.strip_prefix('/') else {
        return SchemeRoute::NotFound;
    };
    let Some((head, tail)) = rest.split_once('/') else {
        return SchemeRoute::NotFound;
    };
    if tail.contains('/') {
        return SchemeRoute::NotFound;
    }
    match head {
        "fonts" => {
            if FONT_FILES.iter().any(|(name, _)| *name == tail) {
                SchemeRoute::Font(tail.to_owned())
            } else {
                SchemeRoute::NotFound
            }
        }
        "favicon" => {
            if valid_favicon_host(tail) {
                SchemeRoute::Favicon(tail.to_ascii_lowercase())
            } else {
                SchemeRoute::NotFound
            }
        }
        head if head == crate::core::welcome_action::WELCOME_ACTION_SEGMENT => {
            if !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_') {
                SchemeRoute::Action {
                    event: tail.to_owned(),
                    query: query.to_owned(),
                }
            } else {
                SchemeRoute::NotFound
            }
        }
        _ => SchemeRoute::NotFound,
    }
}

/// Per-label favicon host rules (the host-fetch boundary): ASCII,
/// at most 253 bytes overall, at least two labels, each label
/// 1..=63 bytes of `[a-zA-Z0-9-]` starting with a letter (never a
/// digit or hyphen) and never ending with a hyphen; the final label
/// (TLD) is alphabetic and at least 2 bytes. Empty labels (`a..b`)
/// fail the length check.
fn valid_favicon_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || !host.is_ascii() {
        return false;
    }
    let mut count = 0usize;
    let mut last_len = 0usize;
    let mut last_alpha = true;
    for label in host.split('.') {
        count += 1;
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        let bytes = label.as_bytes();
        let Some(&first) = bytes.first() else {
            return false;
        };
        if !first.is_ascii_alphabetic() || label.ends_with('-') {
            return false;
        }
        if !bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            return false;
        }
        last_len = label.len();
        last_alpha = bytes.iter().all(|byte| byte.is_ascii_alphabetic());
    }
    count >= 2 && last_len >= 2 && last_alpha
}

/// Lowercase-normalized favicon host, iff [`valid_favicon_host`]
/// accepts it. This normalized form is the only string ever
/// interpolated into a host-to-page script or a fetch URL.
pub(super) fn normalized_favicon_host(host: &str) -> Option<String> {
    let lowered = host.to_ascii_lowercase();
    valid_favicon_host(&lowered).then_some(lowered)
}

/// Host-to-page push script for an arrived favicon. Returns `None`
/// for any host the validator rejects, so raw page input can never
/// reach the script string (Task 5 ruling 3).
pub(super) fn welcome_favicon_script(host: &str) -> Option<String> {
    let host = normalized_favicon_host(host)?;
    Some(format!("window.__tesseraFavicon?.({host:?});"))
}

/// Cap on a host-to-page import-preview payload. The payloads are
/// bounded by construction (counts, ≤5-row samples, static reason
/// strings), so anything larger is not one of ours.
pub(super) const MAX_IMPORT_PREVIEW_PAYLOAD_BYTES: usize = 32 * 1024;

/// Host-to-page push script for an import preview/report/error
/// payload. The JSON is parsed, its `status` must be one of the
/// three payloads the page renders, and it is re-serialized before
/// interpolation — so untrusted sample text (bookmark titles/URLs
/// from a source profile) can never break out of the script string.
pub(super) fn welcome_import_preview_script(payload_json: &str) -> Option<String> {
    if payload_json.len() > MAX_IMPORT_PREVIEW_PAYLOAD_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(payload_json).ok()?;
    let status = value.get("status")?.as_str()?;
    if !matches!(status, "preview" | "report" | "error") {
        return None;
    }
    let json = serde_json::to_string(&value).ok()?;
    if json.len() > MAX_IMPORT_PREVIEW_PAYLOAD_BYTES {
        return None;
    }
    Some(format!("window.__tesseraImportPreview?.({json});"))
}

/// Cap on a host-to-page detected-browsers payload. Detector names
/// are static strings (≤16 entries by construction), so anything
/// larger is not one of ours.
pub(super) const MAX_DETECTED_PAYLOAD_BYTES: usize = 4 * 1024;

/// One detected display name: 1..=32 bytes of ASCII letters/spaces
/// (the detector's static names only). Anything else fails closed.
fn valid_detected_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|b| b.is_ascii_alphabetic() || b == b' ')
}

/// Exact per-browser ids the detected push may carry (one per
/// detector spec; see `platform::browser_detect::stable_id_for`).
const DETECTED_IDS: [&str; 7] = [
    "zen", "chrome", "edge", "brave", "firefox", "floorp", "vivaldi",
];
/// Grouped origin ids the detected push may carry (familiar-layout
/// mapping; several exact browsers share one group).
const DETECTED_ORIGINS: [&str; 5] = [
    "arczen",
    "chromeedge",
    "firefoxfloorp",
    "vivaldi",
    "braveprivacy",
];

/// Host-to-page push script for detected browsers (existence-only
/// detection; exact id + display name + origin group + importable
/// flag — no paths ever cross). The JSON array is parsed, every
/// entry validated against the allowlists above, and rebuilt with
/// only those four keys before re-serialization, mirroring the
/// import-preview push. Malformed or oversize payloads drop whole.
pub(super) fn welcome_detected_script(payload_json: &str) -> Option<String> {
    if payload_json.len() > MAX_DETECTED_PAYLOAD_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(payload_json).ok()?;
    let entries = value.as_array()?;
    if entries.len() > 16 {
        return None;
    }
    let mut clean: Vec<serde_json::Value> = Vec::with_capacity(entries.len());
    for entry in entries {
        let object = entry.as_object()?;
        let id = object.get("id")?.as_str()?;
        let name = object.get("name")?.as_str()?;
        let origin = object.get("origin")?.as_str()?;
        let importable = object.get("importable")?.as_bool()?;
        if !DETECTED_IDS.contains(&id)
            || !valid_detected_name(name)
            || !DETECTED_ORIGINS.contains(&origin)
        {
            return None;
        }
        clean.push(serde_json::json!({
            "id": id,
            "name": name,
            "origin": origin,
            "importable": importable,
        }));
    }
    let json = serde_json::to_string(&clean).ok()?;
    Some(format!("window.__tesseraDetected?.({json});"))
}

/// Cap on a host-to-page save-result payload (action + ok flag + a
/// short message): far above anything the shell builds.
pub(super) const MAX_SAVE_RESULT_PAYLOAD_BYTES: usize = 4 * 1024;
/// Cap on the save-result message text, in bytes.
const MAX_SAVE_RESULT_MESSAGE_BYTES: usize = 512;

/// Host-to-page push script for a confirmed save outcome
/// (complete/skip success or failure). Shown by the page only from
/// this push — a bridge request alone never advances to the done
/// screen. The payload is parsed, validated, and rebuilt with only
/// the three known keys before interpolation; anything malformed
/// or oversize drops whole.
pub(super) fn welcome_save_result_script(payload_json: &str) -> Option<String> {
    if payload_json.len() > MAX_SAVE_RESULT_PAYLOAD_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(payload_json).ok()?;
    let object = value.as_object()?;
    let action = object.get("action")?.as_str()?;
    if !matches!(action, "complete" | "skip") {
        return None;
    }
    let ok = object.get("ok")?.as_bool()?;
    let message = object.get("message")?.as_str()?;
    if message.len() > MAX_SAVE_RESULT_MESSAGE_BYTES {
        return None;
    }
    let clean = serde_json::json!({
        "action": action,
        "ok": ok,
        "message": message,
    });
    let json = serde_json::to_string(&clean).ok()?;
    Some(format!("window.__tesseraSaveResult?.({json});"))
}

/// May the detected-browsers push run for this load? Only the
/// welcome browser's main frame on the exact welcome document.
pub(super) fn welcome_detected_push_allowed(
    is_welcome: bool,
    is_main_frame: bool,
    frame_url: &str,
) -> bool {
    is_welcome && is_main_frame && is_welcome_document_url(frame_url)
}

fn is_welcome_document_url(url: &str) -> bool {
    crate::core::welcome_action::is_welcome_document_url(url)
}

/// Probe-log target for one factory request: action paths are
/// redacted wholesale (queries may carry Essential hosts) whenever
/// the URL path starts with the action prefix — classified or not —
/// and as a belt-and-braces measure for classified action routes.
/// Everything else logs in full. Pure; unit-tested.
pub(super) fn probe_log_target(url: &str, route: &SchemeRoute) -> String {
    let path = url::Url::parse(url)
        .map(|parsed| parsed.path().to_owned())
        .unwrap_or_default();
    // Task 4 ruling 1: an unparseable URL must fail closed — if the
    // raw string contains the action prefix, redact regardless of
    // parse success.
    let raw_action_shape = url.contains(crate::core::welcome_action::WELCOME_ACTION_PATH_PREFIX);
    if crate::core::welcome_action::welcome_action_path(&path)
        || raw_action_shape
        || matches!(route, SchemeRoute::Action { .. })
    {
        "<redacted welcome action>".to_owned()
    } else {
        url.to_owned()
    }
}

/// May this navigation to `url` proceed as the welcome document? Only the
/// exact welcome URL, only a main-frame navigation, only from a browser
/// flagged welcome at creation. Every other browser is cancelled.
pub(super) fn welcome_browse_allowed(
    url: &str,
    is_main_frame: bool,
    is_welcome_browser: bool,
) -> bool {
    is_welcome_browser && is_main_frame && is_welcome_document_url(url)
}

/// May the scheme factory create a handler for this browser/frame?
/// Layer 2 (spec §Bridge): only the welcome browser (CEF identifier
/// recorded at `on_after_created`, before any load dispatch), only its
/// main frame, and only while that frame is on the exact welcome
/// document — or before the initial navigation's URL settles (empty /
/// `about:blank`), which may load the document but never actions (see
/// [`action_factory_allowed`]).
pub(super) fn scheme_factory_allowed(
    browser_id: i32,
    welcome_browser_id: i32,
    frame_is_main: bool,
    frame_url: &str,
) -> bool {
    welcome_browser_id != 0
        && browser_id == welcome_browser_id
        && frame_is_main
        && (is_welcome_document_url(frame_url)
            || frame_url.is_empty()
            || frame_url == "about:blank")
}

/// May an **action** route pass the factory? Stricter than the document
/// gate: the exact welcome document URL is required (no unsettled
/// initial frame), via the pure core validator.
pub(super) fn action_factory_allowed(
    browser_id: i32,
    welcome_browser_id: i32,
    frame_is_main: bool,
    frame_url: &str,
) -> bool {
    frame_is_main
        && crate::core::welcome_action::welcome_action_allowed(
            frame_url,
            welcome_browser_id != 0 && browser_id == welcome_browser_id,
        )
}

/// Only GET may reach the handler; an empty method fails closed.
pub(super) fn request_method_allowed(method: &str) -> bool {
    method.eq_ignore_ascii_case("GET")
}

/// Bundled starter favicon bytes for a host, served locally.
/// `None` → fall through to the host-fetched cache, else 404 and the
/// page shows a letter tile.
pub(super) fn starter_favicon(host: &str) -> Option<(&'static [u8], &'static str)> {
    match host {
        "github.com" => Some((
            include_bytes!("../../../assets/favicons/favicon-github.ico"),
            "image/x-icon",
        )),
        "duckduckgo.com" => Some((
            include_bytes!("../../../assets/favicons/favicon-duckduckgo.ico"),
            "image/x-icon",
        )),
        "wikipedia.org" => Some((
            include_bytes!("../../../assets/favicons/favicon-wikipedia.ico"),
            "image/x-icon",
        )),
        "youtube.com" => Some((
            include_bytes!("../../../assets/favicons/favicon-youtube.ico"),
            "image/x-icon",
        )),
        "reddit.com" => Some((
            include_bytes!("../../../assets/favicons/favicon-reddit.png"),
            "image/png",
        )),
        "developer.mozilla.org" => Some((
            include_bytes!("../../../assets/favicons/favicon-mdn.png"),
            "image/png",
        )),
        _ => None,
    }
}

/// Subset font bytes from the single [`FONT_FILES`] table. The route
/// only ever passes table names, so `None` is unreachable in practice
/// and fails closed to a 404.
fn font_asset(name: &str) -> Option<&'static [u8]> {
    FONT_FILES
        .iter()
        .find(|(entry, _)| *entry == name)
        .map(|(_, bytes)| *bytes)
}

struct Served {
    status: i32,
    status_text: &'static str,
    mime: &'static str,
    headers: Vec<(String, String)>,
    body: Arc<Vec<u8>>,
}

fn not_found() -> Served {
    Served {
        status: 404,
        status_text: "Not Found",
        mime: "text/plain; charset=utf-8",
        headers: vec![("Cache-Control".to_owned(), "no-store".to_owned())],
        body: Arc::new(b"not found\n".to_vec()),
    }
}

/// Resolve a route to a full response. Pure (asset bytes are compile-time
/// includes); the action endpoint answers 204 after the factory has
/// validated and queued the action (invalid actions never reach here).
fn serve_route(route: &SchemeRoute) -> Served {
    serve_route_with_cache(route, None)
}

/// [`serve_route`] with the host-fetched favicon cache consulted for
/// the favicon route (bundled starters first, then cached bytes,
/// else 404). The factory looks up at most the one requested host.
fn serve_route_with_cache(route: &SchemeRoute, cached_favicon: Option<&[u8]>) -> Served {
    match route {
        SchemeRoute::Index => Served {
            status: 200,
            status_text: "OK",
            mime: "text/html",
            headers: vec![
                ("Cache-Control".to_owned(), "no-store".to_owned()),
                ("Content-Security-Policy".to_owned(), WELCOME_CSP.to_owned()),
            ],
            body: Arc::new(WELCOME_HTML.as_bytes().to_vec()),
        },
        SchemeRoute::Font(name) => match font_asset(name) {
            Some(bytes) => Served {
                status: 200,
                status_text: "OK",
                mime: "font/woff2",
                headers: vec![("Cache-Control".to_owned(), "no-store".to_owned())],
                body: Arc::new(bytes.to_vec()),
            },
            None => not_found(),
        },
        SchemeRoute::Favicon(host) => match starter_favicon(host) {
            Some((bytes, mime)) => Served {
                status: 200,
                status_text: "OK",
                mime,
                headers: vec![("Cache-Control".to_owned(), "no-store".to_owned())],
                body: Arc::new(bytes.to_vec()),
            },
            None => match cached_favicon {
                Some(bytes) => Served {
                    status: 200,
                    status_text: "OK",
                    // Host-fetched bytes are CEF-decoded PNG.
                    mime: "image/png",
                    headers: vec![("Cache-Control".to_owned(), "no-store".to_owned())],
                    body: Arc::new(bytes.to_vec()),
                },
                None => not_found(),
            },
        },
        SchemeRoute::Action { .. } => Served {
            status: 204,
            status_text: "No Content",
            mime: "text/plain; charset=utf-8",
            headers: vec![("Cache-Control".to_owned(), "no-store".to_owned())],
            body: Arc::new(Vec::new()),
        },
        SchemeRoute::NotFound => not_found(),
    }
}

wrap_resource_handler! {
    pub(super) struct WelcomeResourceHandler {
        status: i32,
        status_text: String,
        mime: String,
        headers: Vec<(String, String)>,
        body: Arc<Vec<u8>>,
        cursor: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            // Serve synchronously from bundled bytes: continue at once.
            if scheme_probe_enabled() {
                eprintln!(
                    "SCHEME_PROBE open status={} mime={} len={}",
                    self.status,
                    self.mime,
                    self.body.len()
                );
            }
            if let Some(handle_request) = handle_request {
                *handle_request = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if scheme_probe_enabled() {
                eprintln!("SCHEME_PROBE response_headers");
            }
            let Some(response) = response else {
                return;
            };
            response.set_status(self.status);
            response.set_status_text(Some(&CefString::from(self.status_text.as_str())));
            response.set_mime_type(Some(&CefString::from(self.mime.as_str())));
            if !self.headers.is_empty() {
                let mut map = CefStringMultimap::new();
                for (key, value) in &self.headers {
                    map.append(key, value);
                }
                response.set_header_map(Some(&mut map));
            }
            if let Some(response_length) = response_length {
                *response_length = i64::try_from(self.body.len()).unwrap_or(-1);
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: ::std::os::raw::c_int,
            bytes_read: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> ::std::os::raw::c_int {
            if bytes_to_read < 1 || data_out.is_null() {
                return 0;
            }
            let Some(bytes_read) = bytes_read else {
                return 0;
            };
            let mut cursor = crate::engine::cef_state::lock(&self.cursor);
            let start = (*cursor).min(self.body.len());
            let count = (bytes_to_read as usize).min(self.body.len() - start);
            if count > 0 {
                // SAFETY: CEF hands `data_out` as a writable buffer of at
                // least `bytes_to_read` bytes for this call (the
                // _cef_resource_handler_t::read contract), and `count`
                // never exceeds both that bound and the remaining body.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        self.body.as_ptr().add(start),
                        data_out,
                        count,
                    );
                }
                *cursor += count;
            }
            if scheme_probe_enabled() {
                eprintln!("SCHEME_PROBE read start={start} count={count} want={bytes_to_read}");
            }
            *bytes_read = i32::try_from(count).unwrap_or(0);
            // Pinned-crate StreamResourceHandler contract: 1 = bytes
            // delivered; 0 with bytes_read == 0 = response complete.
            i32::from(count > 0)
        }
    }
}

wrap_scheme_handler_factory! {
    pub(super) struct WelcomeSchemeFactory {
        state: Arc<CefState>,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let url = request
                .as_ref()
                .map(|request| userfree_to_string(&request.url()))
                .unwrap_or_default();
            let method = request
                .as_ref()
                .map(|request| userfree_to_string(&request.method()))
                .unwrap_or_default();
            let browser_id = browser.as_ref().map_or(0, |browser| browser.identifier());
            let frame_is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
            let frame_url = frame
                .as_ref()
                .map(|frame| userfree_to_string(&frame.url()))
                .unwrap_or_default();
            let welcome_id = self
                .state
                .welcome_browser_id
                .load(std::sync::atomic::Ordering::Acquire);
            let route = match url::Url::parse(&url) {
                Ok(parsed) => {
                    let path_and_query = match parsed.query() {
                        Some(query) => format!("{}?{query}", parsed.path()),
                        None => parsed.path().to_owned(),
                    };
                    route_for_path(&path_and_query)
                }
                Err(_) => SchemeRoute::NotFound,
            };
            let allowed = scheme_factory_allowed(browser_id, welcome_id, frame_is_main, &frame_url);
            if scheme_probe_enabled() {
                // Action queries may carry hosts: any action-shaped
                // path is redacted wholesale (see `probe_log_target`).
                eprintln!(
                    "SCHEME_PROBE create browser_id={browser_id} welcome_id={welcome_id} main={frame_is_main} frame_url={frame_url} url={} method={method} allowed={allowed}",
                    probe_log_target(&url, &route)
                );
            }
            if !allowed {
                // Not the welcome browser's welcome main frame: CEF sees
                // no handler (load fails closed). on_before_browse already
                // cancelled navigations; this covers subresource fetches
                // from regular sites.
                return None;
            }
            let served = if !request_method_allowed(&method) {
                not_found()
            } else if let SchemeRoute::Action { event, query } = &route {
                // Layer 2 for effects: exact welcome document only.
                if !action_factory_allowed(browser_id, welcome_id, frame_is_main, &frame_url) {
                    return None;
                }
                match crate::core::welcome_action::parse_welcome_action(event, query) {
                    Ok(action) => {
                        // Bounded queue: `false` means drop-newest at
                        // cap (no state change, so no wake needed).
                        if self.state.push_welcome_action(action) {
                            let waker =
                                crate::engine::cef_state::lock(&self.state.waker).clone();
                            if let Some(waker) = waker {
                                waker.engine_wake();
                            }
                        }
                        serve_route(&route)
                    }
                    Err(_) => not_found(),
                }
            } else {
                let cached_favicon = match &route {
                    SchemeRoute::Favicon(host) => self.state.welcome_favicon(host),
                    _ => None,
                };
                serve_route_with_cache(&route, cached_favicon.as_deref())
            };
            Some(WelcomeResourceHandler::new(
                served.status,
                served.status_text.to_owned(),
                served.mime.to_owned(),
                served.headers,
                served.body,
                Arc::new(Mutex::new(0)),
            ))
        }
    }
}

/// Register the `tessera` scheme factory for the `welcome` host. Called
/// from `on_context_initialized` (UI thread, after CEF init, before any
/// browser exists). Returns CEF's result code (1 = success).
pub(super) fn register_welcome_factory(state: &Arc<CefState>) -> i32 {
    let mut factory = WelcomeSchemeFactory::new(Arc::clone(state));
    cef::register_scheme_handler_factory(
        Some(&CefString::from("tessera")),
        Some(&CefString::from("welcome")),
        Some(&mut factory),
    )
}

#[cfg(test)]
mod tests {
    use super::{route_for_path, scheme_factory_allowed, welcome_browse_allowed, SchemeRoute};

    #[test]
    fn scheme_route_table() {
        assert_eq!(route_for_path("/"), SchemeRoute::Index);
        assert_eq!(route_for_path(""), SchemeRoute::Index);
        assert_eq!(
            route_for_path("/fonts/Geist-Regular.woff2"),
            SchemeRoute::Font("Geist-Regular.woff2".to_owned())
        );
        assert_eq!(
            route_for_path("/favicon/github.com"),
            SchemeRoute::Favicon("github.com".to_owned())
        );
        assert_eq!(
            route_for_path("/action/preview_preset?preset=calm"),
            SchemeRoute::Action {
                event: "preview_preset".to_owned(),
                query: "preset=calm".to_owned(),
            }
        );
        assert_eq!(
            route_for_path("/action/preview_preset"),
            SchemeRoute::Action {
                event: "preview_preset".to_owned(),
                query: String::new(),
            }
        );
        assert_eq!(route_for_path("/../settings"), SchemeRoute::NotFound);
        assert_eq!(route_for_path("/fonts/evil"), SchemeRoute::NotFound);
        assert_eq!(
            route_for_path("/fonts/../Geist-Regular.woff2"),
            SchemeRoute::NotFound
        );
        assert_eq!(
            route_for_path("/fonts/sub/Geist-Regular.woff2"),
            SchemeRoute::NotFound
        );
        assert_eq!(
            route_for_path("/favicon/github.com/extra"),
            SchemeRoute::NotFound
        );
        assert_eq!(route_for_path("/favicon/-bad-.com"), SchemeRoute::NotFound);
        assert_eq!(route_for_path("/action/"), SchemeRoute::NotFound);
        assert_eq!(route_for_path("/settings"), SchemeRoute::NotFound);
        assert_eq!(
            route_for_path("/favicon/GITHUB.COM"),
            SchemeRoute::Favicon("github.com".to_owned())
        );
    }

    #[test]
    fn welcome_browse_gate_matrix() {
        // Exact welcome document, main frame, welcome browser: allowed.
        assert!(welcome_browse_allowed("tessera://welcome", true, true));
        assert!(welcome_browse_allowed("tessera://welcome/", true, true));
        // Regular tab browser: never.
        assert!(!welcome_browse_allowed("tessera://welcome", true, false));
        assert!(!welcome_browse_allowed("tessera://welcome/", true, false));
        // Subframe from the welcome page itself: never a navigation.
        assert!(!welcome_browse_allowed("tessera://welcome", false, true));
        // Other tessera paths / hosts: never.
        assert!(!welcome_browse_allowed(
            "tessera://welcome/action/skip",
            true,
            true
        ));
        assert!(!welcome_browse_allowed("tessera://settings", true, true));
        assert!(!welcome_browse_allowed(
            "tessera://welcome.evil.com/",
            true,
            true
        ));
        assert!(!welcome_browse_allowed("https://welcome/", true, true));
    }

    #[test]
    fn scheme_factory_gate_matrix() {
        // Welcome browser, main frame on the welcome document: allowed.
        assert!(scheme_factory_allowed(7, 7, true, "tessera://welcome"));
        assert!(scheme_factory_allowed(7, 7, true, "tessera://welcome/"));
        // Welcome browser, main frame before the URL settles (initial
        // load): allowed for the document, never enough for actions
        // (see action_factory_gate_matrix).
        assert!(scheme_factory_allowed(7, 7, true, ""));
        assert!(scheme_factory_allowed(7, 7, true, "about:blank"));
        // Flipped Task 1 expectation: a subframe (or any frame not on
        // the welcome document) inside the welcome browser is refused.
        assert!(!scheme_factory_allowed(7, 7, false, "https://example.com/"));
        assert!(!scheme_factory_allowed(7, 7, true, "https://example.com/"));
        // Subframe on the welcome document: refused.
        assert!(!scheme_factory_allowed(7, 7, false, "tessera://welcome"));
        // Any other browser: refused, even with a welcome frame URL.
        assert!(!scheme_factory_allowed(9, 7, true, "tessera://welcome"));
        assert!(!scheme_factory_allowed(9, 7, true, "tessera://welcome/"));
        assert!(!scheme_factory_allowed(9, 7, true, "https://example.com/"));
        assert!(!scheme_factory_allowed(9, 0, true, "tessera://welcome"));
        assert!(!scheme_factory_allowed(0, 0, true, "tessera://welcome"));
    }

    #[test]
    fn action_factory_gate_matrix() {
        use super::action_factory_allowed;
        // Only the welcome browser's main frame on the exact welcome
        // document may pass an action route.
        assert!(action_factory_allowed(7, 7, true, "tessera://welcome"));
        assert!(action_factory_allowed(7, 7, true, "tessera://welcome/"));
        // Unsettled initial frame: document may load, actions may not.
        assert!(!action_factory_allowed(7, 7, true, ""));
        assert!(!action_factory_allowed(7, 7, true, "about:blank"));
        // Subframe / foreign frame / foreign browser: refused.
        assert!(!action_factory_allowed(7, 7, false, "tessera://welcome"));
        assert!(!action_factory_allowed(7, 7, true, "https://example.com/"));
        assert!(!action_factory_allowed(9, 7, true, "tessera://welcome"));
        assert!(!action_factory_allowed(7, 0, true, "tessera://welcome"));
        assert!(!action_factory_allowed(0, 0, true, "tessera://welcome"));
    }

    #[test]
    fn request_method_gate_fails_closed_on_empty() {
        use super::request_method_allowed;
        assert!(request_method_allowed("GET"));
        assert!(request_method_allowed("get"));
        assert!(!request_method_allowed(""));
        assert!(!request_method_allowed("POST"));
        assert!(!request_method_allowed("HEAD"));
    }

    #[test]
    fn shipped_page_has_no_page_side_escape_handler() {
        // Single-owner Esc: the shell owns Escape (CloseFindAction
        // priority); the shipped page must not swallow it.
        assert!(
            !super::WELCOME_HTML.contains("Escape"),
            "page must not handle Escape; the shell owns it"
        );
        // The Skip button still sends the skip action via skip().
        assert!(
            super::WELCOME_HTML.contains("notifyHost(\"skip\")"),
            "Skip button must still notify the host"
        );
    }

    #[test]
    fn shipped_page_host_validation_mirrors_server_bounds() {
        // Page-side Essential validation mirrors the server rules so a
        // bad host cannot be pinned locally then 404 at the bridge.
        assert!(
            super::WELCOME_HTML.contains("validEssentialHost"),
            "page needs the shared host validator"
        );
        assert!(
            super::WELCOME_HTML.contains("host.length > 253"),
            "page must enforce the 253-byte total cap"
        );
        assert!(
            super::WELCOME_HTML.contains("label.length > 63"),
            "page must enforce the 63-byte label cap"
        );
    }

    #[test]
    fn probe_log_target_redacts_action_paths() {
        use super::probe_log_target;
        // Ordinary requests log in full.
        assert_eq!(
            probe_log_target("tessera://welcome/", &SchemeRoute::Index),
            "tessera://welcome/"
        );
        assert_eq!(
            probe_log_target(
                "tessera://welcome/favicon/github.com",
                &SchemeRoute::Favicon("github.com".to_owned())
            ),
            "tessera://welcome/favicon/github.com"
        );
        // Classified actions redact the query (hosts live there).
        let redacted = probe_log_target(
            "tessera://welcome/action/add_essential?host=secret.example.com",
            &SchemeRoute::Action {
                event: "add_essential".to_owned(),
                query: "host=secret.example.com".to_owned(),
            },
        );
        assert!(!redacted.contains("secret"), "query leaked: {redacted}");
        // Action-shaped paths that did NOT classify (e.g. multi-segment
        // remainder -> NotFound) redact too: the path prefix decides.
        let unclassified = probe_log_target(
            "tessera://welcome/action/preview_preset/extra?host=secret.example.com",
            &SchemeRoute::NotFound,
        );
        assert!(
            !unclassified.contains("secret"),
            "unclassified action path leaked: {unclassified}"
        );
    }

    #[test]
    fn probe_log_target_redacts_unparseable_action_urls() {
        use super::probe_log_target;
        // Task 4 ruling: URL parsing failure must fail closed — a raw
        // URL containing the action prefix redacts even when `url`
        // cannot parse (bad host, relative string).
        for raw in [
            "http://exa mple.com/action/skip?preset=calm",
            "/action/preview_preset?preset=calm",
        ] {
            let target = probe_log_target(raw, &SchemeRoute::NotFound);
            assert!(
                !target.contains("preset") && !target.contains("calm"),
                "unparseable action URL leaked: {raw} -> {target}"
            );
        }
        // Unparseable non-action URLs still log in full (dev probe).
        let plain = probe_log_target("not a url at all", &SchemeRoute::NotFound);
        assert_eq!(plain, "not a url at all");
    }

    #[test]
    fn shipped_page_emits_checked_preset_on_preset_step_entry() {
        // Task 4 ruling: entering the preset step emits the checked
        // preset default so Finish-without-click persists the choice
        // the user actually saw (Balanced on first entry), not only
        // the snapshot on a re-run. The emit must carry the radio
        // VALUE (`balanced`, as the click path's ev.target.value
        // does) — the bridge validator rejects display names.
        let html = super::WELCOME_HTML;
        let anchor = html
            .find("step === 5")
            .expect("step machine must special-case the preset step");
        let window = &html[anchor..(anchor + 320).min(html.len())];
        assert!(
            window.contains("preview_preset"),
            "preset-step entry must emit preview_preset near the step gate: {window}"
        );
        assert!(
            window.contains("checkedInput(\"preset\")"),
            "the emitted preset must come from the checked radio input: {window}"
        );
        assert!(
            window.contains("pickedPreset.value")
                || window.contains("checkedInput(\"preset\").value"),
            "the emitted preset must be the radio value (id), not a display name: {window}"
        );
        assert!(
            !window.contains("checkedName(\"preset\")"),
            "display names are rejected by the bridge validator: {window}"
        );
    }

    #[test]
    fn starter_favicon_serves_bundled_bytes_and_unknown_host_404s() {
        use super::{serve_route, starter_favicon};
        let (bytes, mime) = starter_favicon("github.com").expect("starter bundled");
        let served = serve_route(&SchemeRoute::Favicon("github.com".to_owned()));
        assert_eq!(served.status, 200);
        assert_eq!(served.mime, mime);
        assert_eq!(served.body.as_slice(), bytes);
        let served = serve_route(&SchemeRoute::Favicon("unknown.example.com".to_owned()));
        assert_eq!(served.status, 404, "unknown host without cache 404s");
    }

    #[test]
    fn subset_fonts_serve_woff2_bytes_within_budget() {
        // Item 6: the allowlisted Geist subset fonts must actually
        // serve (200, font/woff2, WOFF2 magic) and stay small: all
        // four files target < 200 KB total (the subset script's cap).
        use super::{serve_route, FONT_FILES};
        let mut total = 0usize;
        for (name, _) in FONT_FILES {
            let served = serve_route(&SchemeRoute::Font(name.to_owned()));
            assert_eq!(
                served.status, 200,
                "{name} must serve, got {}",
                served.status
            );
            assert_eq!(served.mime, "font/woff2", "{name}");
            assert_eq!(&served.body[..4], b"wOF2", "{name} must be WOFF2");
            assert!(!served.body.is_empty(), "{name}");
            total += served.body.len();
        }
        assert!(
            total < 200 * 1024,
            "Geist subsets total {total} bytes, target < 200 KB"
        );
        assert_eq!(FONT_FILES.len(), 4, "exactly the four Geist subsets ship");
    }

    #[test]
    fn shipped_page_first_frame_background_matches_card_ground() {
        // Task 9 first-frame alignment (fix round 1: both schemes,
        // single-sourced): the HTML card grounds are #1f1f1f (dark)
        // and #ffffff (light); the creation-side browser background
        // must be the matching ARGB value for the shell's current
        // appearance, so changing either side alone fails here.
        use super::welcome_background_color;
        assert!(
            super::WELCOME_HTML.contains("html { background: var(--card); }"),
            "html background must be the card ground"
        );
        assert!(
            super::WELCOME_HTML.contains("--card: #1f1f1f;"),
            "dark card ground must stay #1f1f1f"
        );
        assert!(
            super::WELCOME_HTML.contains("--card: #ffffff;"),
            "light card ground must stay #ffffff"
        );
        assert_eq!(
            welcome_background_color(true),
            0xFF1F_1F1F,
            "dark browser background must match dark --card"
        );
        assert_eq!(
            welcome_background_color(false),
            0xFFFF_FFFF,
            "light browser background must match light --card"
        );
        // Creation must consume the shared helper, never a literal:
        // a hardcoded background in creation.rs fails this test.
        let creation_src = include_str!("creation.rs");
        assert!(
            creation_src.contains("welcome_background_color("),
            "creation.rs must derive the welcome background from the shared helper"
        );
        assert!(
            !creation_src.contains("0xFF1F_1F1F") && !creation_src.contains("0xFFFF_FFFF"),
            "creation.rs must not hardcode the welcome background"
        );
    }

    #[test]
    fn welcome_detected_script_validates_entries_before_interpolation() {
        use super::welcome_detected_script;
        // Exact entries round-trip parse + re-serialize with only the
        // four known keys (extra keys are dropped by the rebuild).
        let ok = welcome_detected_script(
            r#"[{"id":"chrome","name":"Google Chrome","origin":"chromeedge","importable":true,"path":"C:\\secret"}]"#,
        )
        .expect("valid entry");
        assert!(
            ok.starts_with("window.__tesseraDetected?.(") && ok.ends_with(");"),
            "{ok}"
        );
        assert!(ok.contains("\"id\":\"chrome\""), "{ok}");
        assert!(ok.contains("\"importable\":true"), "{ok}");
        assert!(!ok.contains("secret"), "no profile paths cross: {ok}");
        // Empty list is the honest no-browsers push.
        assert_eq!(
            welcome_detected_script("[]").as_deref(),
            Some("window.__tesseraDetected?.([]);")
        );
        // Non-arrays, non-objects, unknown ids/origins, bad names, and
        // non-bool importable are refused whole.
        for bad in [
            "{}",
            "[1]",
            "[\"Google Chrome\"]",
            r#"[{"id":"evil","name":"Google Chrome","origin":"chromeedge","importable":true}]"#,
            r#"[{"id":"chrome","name":"Google Chrome","origin":"evil","importable":true}]"#,
            r#"[{"id":"chrome","name":"a\"b","origin":"chromeedge","importable":true}]"#,
            r#"[{"id":"chrome","name":"Google Chrome","origin":"chromeedge","importable":"yes"}]"#,
            r#"[{"id":"chrome","name":"Google Chrome","origin":"chromeedge"}]"#,
        ] {
            assert_eq!(welcome_detected_script(bad), None, "{bad}");
        }
        let entry =
            r#"{"id":"chrome","name":"Google Chrome","origin":"chromeedge","importable":true}"#;
        let too_many = format!("[{}]", vec![entry; 17].join(","));
        assert_eq!(welcome_detected_script(&too_many), None);
        let oversize = format!(
            "{{\"names\":{}}}",
            "x".repeat(super::MAX_DETECTED_PAYLOAD_BYTES + 1)
        );
        assert_eq!(welcome_detected_script(&oversize), None);
    }

    #[test]
    fn welcome_detected_push_gate_requires_welcome_main_document() {
        use super::welcome_detected_push_allowed;
        assert!(welcome_detected_push_allowed(
            true,
            true,
            "tessera://welcome"
        ));
        assert!(welcome_detected_push_allowed(
            true,
            true,
            "tessera://welcome/"
        ));
        assert!(!welcome_detected_push_allowed(
            false,
            true,
            "tessera://welcome"
        ));
        assert!(!welcome_detected_push_allowed(
            true,
            false,
            "tessera://welcome"
        ));
        assert!(!welcome_detected_push_allowed(
            true,
            true,
            "https://example.com/"
        ));
        assert!(!welcome_detected_push_allowed(true, true, ""));
    }

    #[test]
    fn cached_favicon_serves_when_no_starter_matches() {
        use super::serve_route_with_cache;
        let cached = vec![0x89, b'P', b'N', b'G'];
        let served = serve_route_with_cache(
            &SchemeRoute::Favicon("news.ycombinator.com".to_owned()),
            Some(&cached),
        );
        assert_eq!(served.status, 200);
        assert_eq!(served.mime, "image/png");
        assert_eq!(served.body.as_slice(), cached.as_slice());
        // Bundled starters win over the cache (brief order).
        let served = serve_route_with_cache(
            &SchemeRoute::Favicon("github.com".to_owned()),
            Some(&cached),
        );
        assert_eq!(served.mime, "image/x-icon");
        assert_ne!(served.body.as_slice(), cached.as_slice());
    }

    #[test]
    fn favicon_route_rejects_malformed_hosts_per_label() {
        for path in [
            "/favicon/a..b.com",
            "/favicon/-example.com",
            "/favicon/example-.com",
            "/favicon/example.-com",
            "/favicon/1example.com",
            "/favicon/example.c",
            "/favicon/example.123",
            "/favicon/localhost",
        ] {
            assert_eq!(route_for_path(path), SchemeRoute::NotFound, "{path}");
        }
        let long_label = format!("/favicon/{}.com", "a".repeat(64));
        assert_eq!(route_for_path(&long_label), SchemeRoute::NotFound);
        let total_254 = format!(
            "/favicon/{}.{}.{}.{}.co",
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(59)
        );
        assert_eq!(route_for_path(&total_254), SchemeRoute::NotFound);
        assert_eq!(
            route_for_path("/favicon/News.YCombinator.COM"),
            SchemeRoute::Favicon("news.ycombinator.com".to_owned())
        );
    }

    #[test]
    fn welcome_favicon_script_validates_before_interpolation() {
        use super::welcome_favicon_script;
        assert_eq!(
            welcome_favicon_script("news.ycombinator.com").as_deref(),
            Some("window.__tesseraFavicon?.(\"news.ycombinator.com\");")
        );
        for bad in [
            "exa\"mple.com",
            "münchen.de",
            "-example.com",
            "a..b.com",
            "1example.com",
        ] {
            assert_eq!(welcome_favicon_script(bad), None, "{bad}");
        }
        let overlong = format!("{}.com", "a".repeat(250));
        assert_eq!(welcome_favicon_script(&overlong), None);
        assert_eq!(
            welcome_favicon_script("EXAMPLE.COM").as_deref(),
            Some("window.__tesseraFavicon?.(\"example.com\");"),
            "case normalizes before interpolation"
        );
    }

    #[test]
    fn welcome_import_preview_script_validates_before_interpolation() {
        use super::welcome_import_preview_script;
        // A normal payload object round-trips through parse +
        // re-serialize, so embedded quotes can never break out.
        let payload = r#"{"status":"preview","source":"Google Chrome","categories":[{"id":"bookmarks","state":"available","count":1,"sample":[{"title":"a\"b","url":"https://e.example/","folder":""}]}]}"#;
        let script = welcome_import_preview_script(payload).expect("valid payload");
        assert!(
            script.starts_with("window.__tesseraImportPreview?.("),
            "{script}"
        );
        assert!(script.ends_with(");"), "{script}");
        assert!(
            script.contains(r#""title":"a\"b""#),
            "quote stays escaped inside the JSON string: {script}"
        );
        // Non-objects, malformed JSON, and oversize payloads refused.
        for bad in ["", "null", "[]", "\"x\"", "{", "{\"status\":1,}"] {
            assert_eq!(welcome_import_preview_script(bad), None, "{bad}");
        }
        let oversize = format!(
            "{{\"status\":\"{}\"}}",
            "x".repeat(super::MAX_IMPORT_PREVIEW_PAYLOAD_BYTES + 1)
        );
        assert_eq!(welcome_import_preview_script(&oversize), None);
        // Unknown top-level status refused (page only renders these).
        assert_eq!(welcome_import_preview_script(r#"{"status":"bogus"}"#), None);
        assert_eq!(welcome_import_preview_script(r#"{"other":1}"#), None);
        for status in ["preview", "report", "error"] {
            let ok = format!(r#"{{"status":"{status}"}}"#);
            assert!(
                welcome_import_preview_script(&ok).is_some(),
                "status {status} is a known payload"
            );
        }
    }

    #[test]
    fn welcome_save_result_script_validates_before_interpolation() {
        use super::welcome_save_result_script;
        let ok = welcome_save_result_script(
            r#"{"action":"complete","ok":true,"message":"","extra":"drop me"}"#,
        )
        .expect("valid complete-ok");
        assert!(
            ok.starts_with("window.__tesseraSaveResult?.(") && ok.ends_with(");"),
            "{ok}"
        );
        assert!(!ok.contains("drop me"), "unknown keys dropped: {ok}");
        let fail = welcome_save_result_script(
            r#"{"action":"skip","ok":false,"message":"Could not save: \"disk\" locked"}"#,
        )
        .expect("valid skip-fail");
        assert!(
            fail.contains(r#""message":"Could not save: \"disk\" locked""#),
            "{fail}"
        );
        for bad in [
            "{}",
            "[]",
            r#"{"action":"bogus","ok":true,"message":""}"#,
            r#"{"action":"complete","ok":"yes","message":""}"#,
            r#"{"action":"complete","ok":true}"#,
            r#"{"action":"complete","ok":true,"message":1}"#,
        ] {
            assert_eq!(welcome_save_result_script(bad), None, "{bad}");
        }
        let long_message = format!(
            "{{\"action\":\"complete\",\"ok\":false,\"message\":\"{}\"}}",
            "x".repeat(513)
        );
        assert_eq!(welcome_save_result_script(&long_message), None);
    }

    #[test]
    fn shipped_page_uses_geist_fonts_and_sf_names_fail_closed() {
        // Item 6: the shell's bundled family/token (Geist / Geist
        // Mono, OFL) replaces the old proprietary family everywhere.
        for name in [
            "Geist-Regular.woff2",
            "Geist-Medium.woff2",
            "Geist-SemiBold.woff2",
            "GeistMono-Regular.woff2",
        ] {
            assert_eq!(
                route_for_path(&format!("/fonts/{name}")),
                SchemeRoute::Font(name.to_owned()),
                "{name} routable"
            );
        }
        for name in [
            "SF-PROFILE-A.woff2",
            "SF-PROFILE-B.woff2",
            "SF-PROFILE-C.woff2",
            "SF-PROFILE-D.woff2",
            "SF-PROFILE-E.woff2",
            "SF-PROFILE-F.woff2",
        ] {
            assert_eq!(
                route_for_path(&format!("/fonts/{name}")),
                SchemeRoute::NotFound,
                "SF name {name} fails closed"
            );
        }
        let html = super::WELCOME_HTML;
        for needle in [
            "\"Geist\"",
            "\"Geist Mono\"",
            "fonts/Geist-Regular.woff2",
            "fonts/Geist-Medium.woff2",
            "fonts/Geist-SemiBold.woff2",
            "fonts/GeistMono-Regular.woff2",
        ] {
            assert!(html.contains(needle), "page must reference {needle}");
        }
        for needle in ["SF ", "SF-"] {
            assert!(!html.contains(needle), "page must not reference {needle}");
        }
    }

    #[test]
    fn shipped_page_motion_stays_under_250ms_with_reduced_motion_off() {
        // Visual standard: motion under 250ms, none with reduced
        // motion. The 320ms riseIn exceeded it; every animation/
        // transition duration literal must now be <= 250ms except
        // the 0.01ms reduced-motion kill switch, and the reduced
        // media block must stay present.
        let html = super::WELCOME_HTML;
        assert!(
            html.contains("@media (prefers-reduced-motion: reduce)"),
            "reduced-motion block must stay"
        );
        assert!(
            html.contains("animation: none"),
            "reduced motion disables the rise animation"
        );
        for needle in ["320ms", "260ms"] {
            assert!(
                !html.contains(needle),
                "over-budget motion literal {needle} must not ship"
            );
        }
        assert!(html.contains("riseIn 240ms"), "rise retimed under budget");
    }

    #[test]
    fn shipped_page_compacts_at_short_heights_so_actions_stay_visible() {
        // Item 9 (900x600 screenshot): the actions row lives inside
        // the scrolling column, so at short viewport heights it was
        // pushed below the fold. A max-height compaction must exist
        // (tighter column padding + heading) without changing sizes
        // at normal heights.
        let html = super::WELCOME_HTML;
        assert!(
            html.contains("@media (max-height: 700px)"),
            "short-height compaction block must exist"
        );
        let anchor = html
            .find("@media (max-height: 700px)")
            .expect("compaction block present");
        let window = &html[anchor..(anchor + 400).min(html.len())];
        assert!(
            window.contains(".column"),
            "compaction tightens the column: {window}"
        );
        assert!(
            window.contains("section h2"),
            "compaction shrinks the heading: {window}"
        );
    }

    #[test]
    fn shipped_page_done_screen_has_indulge_without_restart_preview() {
        let html = super::WELCOME_HTML;
        assert!(
            html.contains("id=\"openBtn\">Indulge</button>"),
            "done screen keeps Indulge verbatim"
        );
        assert!(
            !html.contains("againBtn") && !html.contains("Restart preview"),
            "owner override: no Restart preview button or listener"
        );
        assert!(
            !html.contains("reset_preview"),
            "no page path sends reset_preview any more"
        );
    }

    #[test]
    fn shipped_page_has_import_preview_callback_and_honest_snapshot_copy() {
        let html = super::WELCOME_HTML;
        assert!(
            html.contains("window.__tesseraImportPreview"),
            "page must define the host import-preview push callback"
        );
        assert!(
            html.contains("Counts are from a snapshot"),
            "page must label counts as snapshot-at-preview values"
        );
        assert!(
            html.contains("import_preview_request"),
            "page must request the preview after the import ask"
        );
        assert!(
            html.contains("import_confirm"),
            "page must confirm with ticked categories"
        );
        assert!(
            !html.contains("You see an exact preview"),
            "preview counts are re-read at apply time; never promise exact"
        );
    }

    #[test]
    fn welcome_csp_allows_only_favicon_paths_cross_origin() {
        // CEF download_image fetches through the welcome renderer, so
        // img-src must admit exactly https://<host>/favicon.ico
        // (header + meta in agreement), and no broader https image
        // allowance may creep in.
        assert!(
            super::WELCOME_CSP.contains("img-src 'self' data: https://*/favicon.ico;"),
            "header CSP favicon allowance: {}",
            super::WELCOME_CSP
        );
        assert!(
            super::WELCOME_HTML.contains("img-src 'self' data: https://*/favicon.ico;"),
            "page meta CSP must mirror the header allowance"
        );
        assert!(
            !super::WELCOME_CSP.contains("img-src 'self' data: https:;")
                && !super::WELCOME_CSP.contains("img-src https:"),
            "no bare https: image allowance: {}",
            super::WELCOME_CSP
        );
    }

    #[test]
    fn shipped_page_has_favicon_push_callback_and_accurate_comment() {
        let html = super::WELCOME_HTML;
        assert!(
            html.contains("window.__tesseraFavicon"),
            "page must define the host favicon push callback"
        );
        assert!(
            html.contains("served locally"),
            "head comment must say bundled/custom favicons are served locally"
        );
        assert!(
            html.contains("fetched by the host via CEF"),
            "head comment must say custom hosts are fetched by the host via CEF"
        );
        assert!(
            html.contains("letter fallback"),
            "head comment must keep the letter-fallback truth for unfetched hosts"
        );
        assert!(
            html.contains("maxlength=\"253\""),
            "essential host input must cap overlong input like the server validator"
        );
    }

    #[test]
    fn not_found_carries_no_store() {
        use super::{serve_route, SchemeRoute};
        let served = serve_route(&SchemeRoute::NotFound);
        assert_eq!(served.status, 404);
        assert!(
            served
                .headers
                .iter()
                .any(|(key, value)| key == "Cache-Control" && value == "no-store"),
            "404 must carry Cache-Control: no-store, got {:?}",
            served.headers
        );
    }
}
