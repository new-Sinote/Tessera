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
//! is gated to the welcome browser, `on_before_browse` admits only the
//! exact `tessera://welcome` main-frame navigation from that browser, and
//! the resource request handler cancels any other `tessera` scheme request.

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
/// path to `/`, so both spellings name the same document).
pub(super) const WELCOME_URL: &str = "tessera://welcome";
pub(super) const WELCOME_URL_SLASH: &str = "tessera://welcome/";

const WELCOME_HTML: &str = include_str!("../../../assets/welcome.html");

/// Strict CSP sent as a response header (the page meta tag carries the
/// same policy): nothing loads except this origin's fonts/images and the
/// same-scheme action endpoint.
const WELCOME_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; \
script-src 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; \
connect-src tessera:; base-uri 'none'; form-action 'none'";

/// Allowlisted subset font file names (Task 9 lands the bytes; until then
/// the handler answers 404 and the page falls back to system fonts).
const FONT_ALLOWLIST: [&str; 6] = [
    "SF-Pro-Display-Regular.woff2",
    "SF-Pro-Display-Medium.woff2",
    "SF-Pro-Text-Regular.woff2",
    "SF-Pro-Text-Medium.woff2",
    "SF-Mono-Regular.woff2",
    "SF-Mono-Medium.woff2",
];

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
            if FONT_ALLOWLIST.contains(&tail) {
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
        "action" => {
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

fn valid_favicon_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host.contains('.')
        && host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-'))
}

/// May this navigation to `url` proceed as the welcome document? Only the
/// exact welcome URL, only a main-frame navigation, only from a browser
/// flagged welcome at creation. Every other browser is cancelled.
pub(super) fn welcome_browse_allowed(
    url: &str,
    is_main_frame: bool,
    is_welcome_browser: bool,
) -> bool {
    is_welcome_browser && is_main_frame && (url == WELCOME_URL || url == WELCOME_URL_SLASH)
}

/// May the scheme factory create a handler for this browser/frame? The
/// welcome browser's CEF identifier (recorded at `on_after_created`) is
/// the primary gate; a requesting main frame already on the welcome
/// document covers the initial load racing that callback. A regular
/// site's frame URL is its own origin, so it can never pass the fallback.
pub(super) fn scheme_factory_allowed(
    browser_id: i32,
    welcome_browser_id: i32,
    frame_is_main: bool,
    frame_url: &str,
) -> bool {
    (welcome_browser_id != 0 && browser_id == welcome_browser_id)
        || (frame_is_main && (frame_url == WELCOME_URL || frame_url == WELCOME_URL_SLASH))
}

/// Bundled starter favicon bytes for a host (Task 4 adds host-fetched
/// cache entries here). `None` → 404 and the page shows a letter tile.
fn starter_favicon(host: &str) -> Option<(&'static [u8], &'static str)> {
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

/// Subset font bytes by allowlisted name. Task 9 supplies the WOFF2 files
/// (`include_bytes!` under `assets/fonts/`); until then every allowlisted
/// name 404s and the page uses its system-font fallback stack.
fn font_asset(_name: &str) -> Option<&'static [u8]> {
    None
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
        headers: Vec::new(),
        body: Arc::new(b"not found\n".to_vec()),
    }
}

/// Resolve a route to a full response. Pure (asset bytes are compile-time
/// includes); the action endpoint is a 204 acknowledgement in this spike —
/// the validated bridge queue lands in the next task.
fn serve_route(route: &SchemeRoute) -> Served {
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
            None => not_found(),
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
            if scheme_probe_enabled() {
                eprintln!(
                    "SCHEME_PROBE create browser_id={browser_id} welcome_id={welcome_id} main={frame_is_main} frame_url={frame_url} url={url} method={method} allowed={}",
                    scheme_factory_allowed(browser_id, welcome_id, frame_is_main, &frame_url)
                );
            }
            if !scheme_factory_allowed(browser_id, welcome_id, frame_is_main, &frame_url) {
                // Not the welcome browser: CEF sees no handler (load fails
                // closed). on_before_browse already cancelled navigations;
                // this covers subresource fetches from regular sites.
                return None;
            }
            let served = if !method.eq_ignore_ascii_case("GET") && !method.is_empty() {
                not_found()
            } else {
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
                serve_route(&route)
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
            route_for_path("/fonts/SF-Pro-Text-Regular.woff2"),
            SchemeRoute::Font("SF-Pro-Text-Regular.woff2".to_owned())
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
            route_for_path("/fonts/../SF-Pro-Text-Regular.woff2"),
            SchemeRoute::NotFound
        );
        assert_eq!(
            route_for_path("/fonts/sub/SF-Pro-Text-Regular.woff2"),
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
        // Known welcome browser id: allowed even before the frame URL settles.
        assert!(scheme_factory_allowed(7, 7, false, "https://example.com/"));
        // Unknown browser whose requesting frame is the welcome main frame
        // (initial load racing on_after_created): allowed.
        assert!(scheme_factory_allowed(9, 7, true, "tessera://welcome"));
        assert!(scheme_factory_allowed(9, 7, true, "tessera://welcome/"));
        // Any other browser/frame: refused.
        assert!(!scheme_factory_allowed(9, 7, true, "https://example.com/"));
        assert!(!scheme_factory_allowed(9, 7, false, "tessera://welcome"));
        assert!(!scheme_factory_allowed(9, 0, true, "https://example.com/"));
    }
}
