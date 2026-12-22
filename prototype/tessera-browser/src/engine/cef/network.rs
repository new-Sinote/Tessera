use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use cef::rc::Rc;
use cef::{
    wrap_cookie_access_filter, wrap_resource_request_handler, Browser, Callback, CefString, Cookie,
    CookieAccessFilter, Frame, ImplCookieAccessFilter, ImplFrame, ImplRequest,
    ImplResourceRequestHandler, Request, ResourceRequestHandler, Response, ReturnValue,
    WrapCookieAccessFilter, WrapResourceRequestHandler,
};

use crate::engine::{ProtocolConsentEvent, UiWaker};

use super::request::{request_probe_enabled, url_scheme};

use super::userfree_to_string;

/// R3 adblock: bundled EasyList snapshot (`assets/easylist.txt`,
/// fetched 2026-12-19 from easylist.to; an `easylist.txt` beside the
/// exe overrides it for updates). Parsed once at engine init and
/// cached serialized (`easylist.bin`) in the CEF cache dir. Local
/// only — no runtime list fetching yet.
#[derive(Default)]
pub(crate) struct AdblockRegistry {
    pub(crate) engine: OnceLock<Option<Arc<adblock::Engine>>>,
}

impl AdblockRegistry {
    /// Load the engine once (serialized cache in `cache_dir`); later
    /// calls return the cached slot unchanged.
    pub(crate) fn ensure_loaded(
        &self,
        cache_dir: &std::path::Path,
    ) -> &Option<Arc<adblock::Engine>> {
        self.engine.get_or_init(|| load_adblock_engine(cache_dir))
    }

    pub(crate) fn loaded_engine(&self) -> Option<&Arc<adblock::Engine>> {
        self.engine.get().and_then(|engine| engine.as_ref())
    }
}
static ADBLOCK_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub(super) static ADBLOCK_BLOCKED_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn adblock_enabled() -> bool {
    ADBLOCK_ENABLED.load(Ordering::Acquire)
}

pub fn set_adblock_enabled(enabled: bool) {
    ADBLOCK_ENABLED.store(enabled, Ordering::Release);
}

pub fn adblock_blocked_count() -> u64 {
    ADBLOCK_BLOCKED_COUNT.load(Ordering::Acquire)
}

/// R6 privacy enforcement switches (settings-synced atomics, same
/// pattern as adblock). Defaults match `PrivacySettings` defaults.
static BLOCK_THIRD_PARTY_COOKIES: AtomicBool = AtomicBool::new(true);
static HTTPS_FIRST: AtomicBool = AtomicBool::new(true);
static BLOCK_FINGERPRINTING: AtomicBool = AtomicBool::new(true);

pub fn block_third_party_cookies_enabled() -> bool {
    BLOCK_THIRD_PARTY_COOKIES.load(Ordering::Acquire)
}

pub fn set_block_third_party_cookies(enabled: bool) {
    BLOCK_THIRD_PARTY_COOKIES.store(enabled, Ordering::Release);
}

pub fn https_first_enabled() -> bool {
    HTTPS_FIRST.load(Ordering::Acquire)
}

pub fn set_https_first(enabled: bool) {
    HTTPS_FIRST.store(enabled, Ordering::Release);
}

pub fn block_fingerprinting_enabled() -> bool {
    BLOCK_FINGERPRINTING.load(Ordering::Acquire)
}

pub fn set_block_fingerprinting(enabled: bool) {
    BLOCK_FINGERPRINTING.store(enabled, Ordering::Release);
}

/// HTTPS-first upgrade (R6): an `http://` main-frame navigation becomes
/// `https://` (same host/port/path/query/fragment). Returns the upgraded
/// URL when an upgrade applies. Loopback hosts (`localhost`,
/// `127.0.0.0/8`, `[::1]`) are exempt: they are potentially trustworthy
/// origins (secure contexts without TLS, like Chrome) and an upgrade
/// would break local dev servers with a spurious SSL error.
/// Pure and unit-tested.
pub(super) fn https_upgrade(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    if is_loopback_authority(rest) {
        return None;
    }
    Some(format!("https://{rest}"))
}

/// Loopback authority check: host part (before `:` port or `/` path,
/// IPv6 brackets kept) is `localhost`, `127.x.x.x`, or `[::1]`.
fn is_loopback_authority(rest: &str) -> bool {
    // Strip userinfo first (http://127.0.0.1@evil.com/ is evil.com).
    let rest = rest.rsplit('@').next().unwrap_or(rest);
    let host = if let Some(stripped) = rest.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        rest.split([':', '/']).next().unwrap_or("")
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower == "::1" {
        return true;
    }
    // Dotted-quad 127.0.0.0/8 only (127.example.com is a hostname).
    let mut octets = lower.split('.');
    octets.next() == Some("127")
        && octets.clone().count() == 3
        && octets.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// F4: Shields override for a request's first-party host (snapshot
/// read on the CEF UI thread; empty = global defaults).
fn shields_override_for(
    state: &crate::engine::cef_state::CefState,
    first_party_url: &str,
) -> crate::core::shields::SiteShieldsOverride {
    let Some(key) = crate::core::shields::shields_host_key(first_party_url) else {
        return Default::default();
    };
    let guard = crate::engine::cef_state::lock(&state.shields);
    guard.get(&key).copied().unwrap_or_default()
}

/// Is this URL a welcome bridge action request (`tessera://welcome/action/…`)?
/// Pure classification for the layer-2 resource gate; unit-tested.
fn is_welcome_action_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|parsed| {
        parsed.scheme() == "tessera"
            && parsed.host_str() == Some("welcome")
            && parsed.path().starts_with("/action/")
    })
}

/// F4: strict referrer trimming for cross-origin requests (unless
/// the site allows the full referrer): https->http drops entirely,
/// cross-origin keeps origin only, same-origin keeps full.
/// Pure and unit-tested.
pub(super) fn trimmed_referrer(referrer: &str, target: &str) -> Option<String> {
    let (ref_scheme, ref_host) = split_scheme_host(referrer)?;
    let (tgt_scheme, tgt_host) = split_scheme_host(target)?;
    // W11 (audit): downgrade check FIRST (same-host https->http
    // must still drop), then same-origin full, else origin-only
    // with port preserved.
    if ref_scheme == "https" && tgt_scheme == "http" {
        return None;
    }
    if ref_host == tgt_host {
        return Some(referrer.to_owned());
    }
    Some(format!("{ref_scheme}://{ref_host}/"))
}

fn split_scheme_host(url: &str) -> Option<(&str, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = if hostport.starts_with('[') {
        // Keep "[addr]" plus ":port" when present.
        match hostport.split(']').nth(1) {
            Some(rest) if rest.starts_with(':') => hostport.to_owned(),
            _ => hostport.split(']').next().unwrap_or(hostport).to_owned() + "]",
        }
    } else {
        // Keep host:port (origins are scheme+host+port).
        hostport.to_owned()
    };
    let host = host
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some((scheme, host))
    }
}

/// Third-party determination for the cookie filter (R6): a cookie is
/// third-party when the request's first-party-for-cookies origin host
/// differs from the cookie's domain host (scheme ignored). Empty or
/// unparsable values fail open (first-party) — blocking there would
/// break same-site flows CEF already vetted. Pure and unit-tested.
fn is_third_party_cookie(first_party_url: &str, cookie_domain: &str) -> bool {
    let first_host = url_host(first_party_url);
    let cookie_host = url_host(cookie_domain);
    match (first_host, cookie_host) {
        (Some(first), Some(cookie)) => !(first == cookie || cookie.ends_with(&format!(".{first}"))),
        _ => false,
    }
}

/// Best-effort fingerprinting reduction injected on main-frame load
/// end (R6). Reduces entropy of the cheapest identifying signals;
/// pages can still read coarse data (UA, screen size) — this is
/// reduction, not invisibility, and the setting copy says so.
pub(super) const FINGERPRINT_REDUCTION_SCRIPT: &str = "\
try{Object.defineProperty(navigator,'webdriver',{get:()=>undefined,configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'languages',{get:()=>['en-US','en'],configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'hardwareConcurrency',{get:()=>4,configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'deviceMemory',{get:()=>8,configurable:true});}catch(e){}\
try{const _gl=()=>{const c=document.createElement('canvas');return c.getContext('webgl')||c.getContext('experimental-webgl');};\
if(!window.__tesseraFp){window.__tesseraFp=1;const orig=HTMLCanvasElement.prototype.toDataURL;\
HTMLCanvasElement.prototype.toDataURL=function(){try{const x=document.createElement('canvas');x.width=this.width;x.height=this.height;const ctx=x.getContext('2d');ctx.drawImage(this,0,0);return orig.call(x);}catch(e){return orig.apply(this,arguments);}};}}catch(e){}";

/// F4 WebRTC leak control: force `RTCPeerConnection` to relay-only
/// (no direct UDP candidates leak the real IP past a proxy/VPN).
/// Best-effort page-world patch at load start (same posture as the
/// fingerprint script); sites with a Shields allow-webrtc override
/// skip it entirely.
pub(super) const WEBRTC_UDP_RESTRICT_SCRIPT: &str = "try{const OrigRTC=window.RTCPeerConnection;if(OrigRTC&&!OrigRTC.__tessera){\
const Wrapped=function(cfg,...rest){cfg=cfg||{};cfg.iceTransportPolicy='relay';return new OrigRTC(cfg,...rest);};\
Wrapped.prototype=OrigRTC.prototype;Object.setPrototypeOf(Wrapped,OrigRTC);Wrapped.__tessera=1;\
window.RTCPeerConnection=Wrapped;}}catch(e){}";

fn url_host(value: &str) -> Option<String> {
    let rest = value
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(value);
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = if let Some(after) = hostport.strip_prefix('[') {
        after.split(']').next()?
    } else {
        hostport.split(':').next()?
    };
    let host = host
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// FNV-1a 64-bit hash — cache-invalidation fingerprint for the list
/// text (not security-relevant; std's SipHash would also do).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub(super) fn load_adblock_engine(cache_dir: &std::path::Path) -> Option<Arc<adblock::Engine>> {
    // Resolve the list text first so the serialized cache can be
    // validated against it: an external easylist.txt (or a new bundled
    // snapshot in a new build) must not be shadowed forever by a stale
    // easylist.bin from the persistent CEF cache dir.
    let text = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("easylist.txt")))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(|| include_str!("../../../assets/easylist.txt").to_owned());
    let fingerprint = format!("{:016x}", fnv1a64(text.as_bytes()));
    let bin_path = cache_dir.join("easylist.bin");
    let meta_path = cache_dir.join("easylist.bin.meta");
    let cache_valid = std::fs::read_to_string(&meta_path)
        .map(|stored| stored.trim() == fingerprint)
        .unwrap_or(false);
    if cache_valid {
        if let Ok(bytes) = std::fs::read(&bin_path) {
            let mut engine = adblock::Engine::new_with_list_text(String::new());
            if engine.deserialize(&bytes).is_ok() {
                return Some(Arc::new(engine));
            }
            eprintln!("tessera: adblock serialized cache unreadable; reparsing list");
        }
    }
    let engine = adblock::Engine::new_with_list_text(text);
    if let Err(err) = std::fs::write(&bin_path, engine.serialize()) {
        eprintln!("tessera: adblock cache write failed: {err}");
    } else {
        let _ = std::fs::write(&meta_path, &fingerprint);
    }
    Some(Arc::new(engine))
}

/// Map a CEF `cef_resource_type_t` discriminant to an adblock-rust
/// request-type string.
pub(super) fn adblock_request_type(resource_type: i32) -> &'static str {
    match resource_type {
        0 => "document",
        1 => "subdocument",
        2 => "stylesheet",
        3 => "script",
        4 | 12 => "image",
        5 => "font",
        7 | 17 => "object",
        8 => "media",
        13 => "xmlhttprequest",
        14 => "ping",
        16 => "csp_report",
        _ => "other",
    }
}

wrap_cookie_access_filter! {
    pub(super) struct CefThirdPartyCookieFilter {
        state: Arc<crate::engine::cef_state::CefState>,
        is_private: bool,
    }

    impl CookieAccessFilter {
        fn can_send_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            if self.is_private {
                // M3 (audit): private tabs ignore Shields
                // relaxations and the global 3P block alike here —
                // CEF's ephemeral context already isolates them;
                // allow (no filter interference).
                return 1;
            }
            third_party_cookie_decision(&self.state, request, cookie)
        }

        fn can_save_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            if self.is_private {
                // M3 (audit): private tabs ignore Shields
                // relaxations and the global 3P block alike here —
                // CEF's ephemeral context already isolates them;
                // allow (no filter interference).
                return 1;
            }
            third_party_cookie_decision(&self.state, request, cookie)
        }
    }
}

/// R6/F4 third-party cookie decision: 1 = allow, 0 = block. Blocks
/// only when the setting is on, the cookie is cross-site, and the
/// first-party site has not allowed third-party cookies via Shields.
/// Unparsable pieces fail open.
fn third_party_cookie_decision(
    state: &crate::engine::cef_state::CefState,
    request: Option<&mut Request>,
    cookie: Option<&Cookie>,
) -> ::std::os::raw::c_int {
    if !block_third_party_cookies_enabled() {
        return 1;
    }
    let Some(request) = request else { return 1 };
    let Some(cookie) = cookie else { return 1 };
    let first_party = userfree_to_string(&request.first_party_for_cookies());
    if shields_override_for(state, &first_party).allow_third_party_cookies {
        return 1;
    }
    let domain = CefString::to_string(&cookie.domain);
    if is_third_party_cookie(&first_party, &domain) {
        0
    } else {
        1
    }
}

wrap_resource_request_handler! {
    pub(super) struct CefResourceRequestHandler {
        tab_id: u64,
        is_navigation: bool,
        request_initiator: String,
        is_private: bool,
        is_welcome: bool,
        waker: UiWaker,
        state: Arc<crate::engine::cef_state::CefState>,
    }

    impl ResourceRequestHandler {
        fn on_protocol_execution(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            allow_os_execution: Option<&mut ::std::os::raw::c_int>,
        ) {
            let url = request
                .as_ref()
                .map(|r| userfree_to_string(&r.url()))
                .unwrap_or_default();
            // Welcome scheme (verified live): CEF routes the welcome
            // browser's own tessera:// main navigation through this
            // callback, and denying OS execution here stops the renderer
            // committing the document. The welcome browser's scheme is
            // handled in-process by our factory — leave CEF's default.
            // Any other browser reaching for tessera:// is denied below.
            if url_scheme(&url) == "tessera" && self.is_welcome {
                return;
            }
            // S6: a page wants to hand off to an OS app. Never allow
            // silently — deny first, then let the shell prompt with
            // the exact URL + target app; only an explicit user
            // answer may re-launch (see core::protocol).
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
            let scheme = crate::core::protocol::scheme_of(&url);
            if crate::core::protocol::scheme_offerable(&scheme) {
                let command = crate::core::protocol::target_command(&scheme);
                let app = crate::core::protocol::target_label(&scheme, command.as_deref());
                if request_probe_enabled() {
                    eprintln!(
                        "REQUEST_PROBE protocol_execution_denied scheme={scheme} app={app} url={url}"
                    );
                }
                // S6: hand the exact URL + target app to the shell
                // consent prompt. Execution stays denied here; only
                // an explicit user approval relaunches (shell side).
                self.waker.protocol_consent(ProtocolConsentEvent {
                    tab_id: self.tab_id,
                    url,
                    scheme,
                    app_label: app,
                });
            } else if request_probe_enabled() {
                eprintln!("REQUEST_PROBE protocol_execution_blocked scheme={scheme} url={url}");
            }
        }

        fn cookie_access_filter(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<CookieAccessFilter> {
            // R6/F4: install when blocking is on OR any site allows
            // third-party cookies via Shields (per-site relaxation
            // needs the filter to let those through). None keeps
            // CEF defaults untouched.
            let any_allow = {
                let guard = crate::engine::cef_state::lock(&self.state.shields);
                guard.values().any(|ov| ov.allow_third_party_cookies)
            };
            if block_third_party_cookies_enabled() || any_allow {
                Some(CefThirdPartyCookieFilter::new(
                    Arc::clone(&self.state),
                    self.is_private,
                ))
            } else {
                None
            }
        }

        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let url = userfree_to_string(&request.url());
            if url.is_empty() {
                return ReturnValue::CONTINUE;
            }
            // Welcome scheme gate (spec §Bridge layer 2): `tessera://`
            // requests exist only inside the welcome browser; any regular
            // tab reaching for them (fetch, img, iframe) is cancelled.
            // Action URLs are stricter still: only the welcome browser's
            // main frame while it sits on the exact welcome document may
            // load one — a subframe or settled foreign frame is cancelled
            // here, before the factory ever sees it. Other welcome
            // requests (document, fonts, favicons) pass straight through
            // to the scheme factory (no referrer/adblock mangling).
            if url_scheme(&url) == "tessera" {
                if !self.is_welcome {
                    return ReturnValue::CANCEL;
                }
                if is_welcome_action_url(&url) {
                    let frame_ok = frame.as_ref().is_some_and(|frame| {
                        frame.is_main() != 0
                            && crate::core::welcome_action::welcome_action_allowed(
                                &userfree_to_string(&frame.url()),
                                true,
                            )
                    });
                    if !frame_ok {
                        return ReturnValue::CANCEL;
                    }
                }
                return ReturnValue::CONTINUE;
            }
            // F4: per-site Shields relaxations for this request's
            // first-party (referrer/initiator) host. Private tabs
            // ignore relaxations entirely (global defaults apply).
            let first_party = {
                let referrer = userfree_to_string(&request.referrer_url());
                if referrer.is_empty() {
                    self.request_initiator.clone()
                } else {
                    referrer
                }
            };
            let shields = if self.is_private {
                crate::core::shields::SiteShieldsOverride::default()
            } else {
                shields_override_for(&self.state, &first_party)
            };
            // B4 (audit): referrer trimming is INDEPENDENT of the
            // adblock gate and of the ads relaxation — it runs for
            // every request (navigations included) unless this site
            // explicitly allows the full referrer.
            if !shields.allow_full_referrer {
                let referrer = userfree_to_string(&request.referrer_url());
                if !referrer.is_empty() {
                    match trimmed_referrer(&referrer, &url) {
                        Some(trimmed) => {
                            request.set_referrer(
                                Some(&CefString::from(trimmed.as_str())),
                                cef::ReferrerPolicy::ORIGIN_CLEAR_ON_TRANSITION_FROM_SECURE_TO_INSECURE,
                            );
                        }
                        None => {
                            request.set_referrer(
                                None,
                                cef::ReferrerPolicy::NO_REFERRER,
                            );
                        }
                    }
                }
            }
            if self.is_navigation || !adblock_enabled() || shields.allow_ads_trackers {
                return ReturnValue::CONTINUE;
            }
            let Some(engine) = self.state.adblock.loaded_engine() else {
                return ReturnValue::CONTINUE;
            };
            let source = {
                let referrer = userfree_to_string(&request.referrer_url());
                if referrer.is_empty() {
                    self.request_initiator.clone()
                } else {
                    referrer
                }
            };
            if source.is_empty() {
                // No initiator/referrer: adblock-rust would treat the
                // request as third-party, over-matching third-party-only
                // rules (e.g. favicons). Fail open instead.
                return ReturnValue::CONTINUE;
            }
            let resource = request.resource_type();
            let resource_raw: cef::sys::cef_resource_type_t = *resource.as_ref();
            let method = userfree_to_string(&request.method());
            let Ok(blocking_request) = adblock::request::Request::new(
                &url,
                &source,
                adblock_request_type(resource_raw as i32),
                if method.is_empty() { "GET" } else { &method },
            ) else {
                return ReturnValue::CONTINUE;
            };
            if engine.check_network_request(&blocking_request).should_block() {
                let count =
                    ADBLOCK_BLOCKED_COUNT.fetch_add(1, Ordering::AcqRel) + 1;
                if request_probe_enabled() {
                    eprintln!("REQUEST_PROBE adblock_blocked url={url}");
                }
                // Wake at most every 16 blocks (settings counter
                // refresh); per-request wakes storm the UI thread.
                if count.is_multiple_of(16) {
                    self.waker.engine_wake();
                }
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::https_upgrade;

    #[test]
    fn https_upgrade_skips_loopback_hosts() {
        // Loopback is a secure context without TLS: upgrading breaks
        // local dev servers (ERR_SSL_PROTOCOL_ERROR). Chrome exempts
        // the same hosts; Tessera now matches.
        assert_eq!(https_upgrade("http://127.0.0.1:8765/x.html"), None);
        assert_eq!(https_upgrade("http://127.0.0.1/x"), None);
        assert_eq!(https_upgrade("http://127.5.0.9/x"), None);
        assert_eq!(https_upgrade("http://localhost:3000/app"), None);
        assert_eq!(https_upgrade("http://LOCALHOST/x"), None);
        assert_eq!(https_upgrade("http://[::1]:8080/x"), None);
        // Non-loopback still upgrades.
        assert_eq!(
            https_upgrade("http://example.com/x"),
            Some("https://example.com/x".to_owned())
        );
        assert_eq!(
            https_upgrade("http://127.example.com/x"),
            Some("https://127.example.com/x".to_owned())
        );
        // Already-https / malformed stay untouched.
        assert_eq!(https_upgrade("https://example.com/x"), None);
        assert_eq!(https_upgrade("http://"), None);
    }

    #[test]
    fn welcome_action_url_classification() {
        use super::is_welcome_action_url;
        assert!(is_welcome_action_url("tessera://welcome/action/skip"));
        assert!(is_welcome_action_url(
            "tessera://welcome/action/preview_preset?preset=calm"
        ));
        assert!(!is_welcome_action_url("tessera://welcome/"));
        assert!(!is_welcome_action_url(
            "tessera://welcome/favicon/github.com"
        ));
        assert!(!is_welcome_action_url(
            "tessera://welcome.evil.com/action/skip"
        ));
        assert!(!is_welcome_action_url("https://example.com/action/skip"));
        assert!(!is_welcome_action_url("not a url"));
    }

    #[test]
    fn injected_scripts_start_with_try() {
        // Regression pin (found in the welcome live check): the WebRTC
        // script began `"<TAB>ry{` — Rust reads `\t` as a tab escape, so
        // every load logged an Uncaught SyntaxError and the patch never
        // applied. Both injected scripts must start with `try{`.
        assert!(super::WEBRTC_UDP_RESTRICT_SCRIPT.starts_with("try{"));
        assert!(super::FINGERPRINT_REDUCTION_SCRIPT.starts_with("try{"));
    }

    #[test]
    fn trimmed_referrer_follows_strict_origin_rules() {
        use super::trimmed_referrer;
        // Same-origin: full referrer kept.
        assert_eq!(
            trimmed_referrer("https://a.example/x/y?q=1", "https://a.example/z"),
            Some("https://a.example/x/y?q=1".to_owned())
        );
        // Cross-origin https->https: origin only.
        assert_eq!(
            trimmed_referrer("https://a.example/x/y", "https://b.example/z"),
            Some("https://a.example/".to_owned())
        );
        // Downgrade https->http: dropped entirely.
        assert_eq!(
            trimmed_referrer("https://a.example/x", "http://b.example/z"),
            None
        );
        // Unparsable inputs drop.
        assert_eq!(trimmed_referrer("not a url", "https://b.example/"), None);
    }
}
