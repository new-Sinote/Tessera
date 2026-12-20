use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use cef::rc::Rc;
use cef::{
    wrap_cookie_access_filter, Browser, CefString, Cookie, CookieAccessFilter, Frame,
    ImplCookieAccessFilter, ImplRequest, Request, Response, WrapCookieAccessFilter,
};

use super::userfree_to_string;

/// R3 adblock: bundled EasyList snapshot (`assets/easylist.txt`,
/// fetched 2026-12-19 from easylist.to; an `easylist.txt` beside the
/// exe overrides it for updates). Parsed once at engine init and
/// cached serialized (`easylist.bin`) in the CEF cache dir. Local
/// only — no runtime list fetching yet.
pub(super) static ADBLOCK_ENGINE: OnceLock<Option<Arc<adblock::Engine>>> = OnceLock::new();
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
/// URL when an upgrade applies. Pure and unit-tested.
pub(super) fn https_upgrade(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    Some(format!("https://{rest}"))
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

pub(super) fn adblock_engine() -> Option<&'static Arc<adblock::Engine>> {
    ADBLOCK_ENGINE.get().and_then(|engine| engine.as_ref())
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
    }

    impl CookieAccessFilter {
        fn can_send_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            third_party_cookie_decision(request, cookie)
        }

        fn can_save_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            third_party_cookie_decision(request, cookie)
        }
    }
}

/// R6 third-party cookie decision: 1 = allow, 0 = block. Blocks only
/// when the setting is on and the cookie is cross-site relative to the
/// request's first-party origin. Unparsable pieces fail open.
fn third_party_cookie_decision(
    request: Option<&mut Request>,
    cookie: Option<&Cookie>,
) -> ::std::os::raw::c_int {
    if !block_third_party_cookies_enabled() {
        return 1;
    }
    let Some(request) = request else { return 1 };
    let Some(cookie) = cookie else { return 1 };
    let first_party = userfree_to_string(&request.first_party_for_cookies());
    let domain = CefString::to_string(&cookie.domain);
    if is_third_party_cookie(&first_party, &domain) {
        0
    } else {
        1
    }
}
