use std::sync::{Mutex, OnceLock};

use cef::{request_context_create_context, RequestContext, RequestContextSettings};

use super::cef_cache_dir;

/// Shared ephemeral request context for private tabs (R1 #10):
/// no persistent cookies, empty cache path (in-memory). Created
/// lazily on the CEF UI thread (first private browser creation);
/// clones are refcounted wrappers.
static PRIVATE_CONTEXT: OnceLock<Option<RequestContext>> = OnceLock::new();

pub(super) fn private_request_context() -> Option<RequestContext> {
    PRIVATE_CONTEXT
        .get_or_init(|| {
            let settings = RequestContextSettings {
                persist_session_cookies: 0,
                ..Default::default()
            };
            request_context_create_context(Some(&settings), None)
        })
        .clone()
}

/// Per-Space request contexts (R4d): each non-legacy Space gets its own
/// persistent context under `cef-cache/spaces/<slug>-<hash8>/` (identity
/// is the cache path — CEF has no context name). F1: keyed by stable
/// Space id (`id:<n>`); the slug segment is cosmetic (hash kept only
/// for on-disk continuity of pre-F1 dirs — new dirs use the id form
/// via `space_cache_dir_for_key`). The legacy Space keeps the global
/// context so pre-R4d cookies/storage stay valid. Created lazily on
/// the CEF UI thread; `None` results are cached too (fail closed).
static SPACE_CONTEXTS: OnceLock<Mutex<std::collections::HashMap<String, Option<RequestContext>>>> =
    OnceLock::new();

fn space_cache_dir(space_name: &str) -> std::path::PathBuf {
    // Legacy (pre-F1) name-keyed dir: FNV-1a hash + slug. Kept only so
    // existing on-disk contexts are found after migration; new keys
    // use `space_cache_dir_for_key`.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in space_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let slug: String = space_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    cef_cache_dir()
        .join("spaces")
        .join(format!("{slug}-{hash:08x}"))
}

/// F1 id-keyed cache dir for a stable Space isolation key (`id:<n>`).
/// Falls back to the legacy name dir when the key is not in id form.
fn space_cache_dir_for_key(space_key: &str) -> std::path::PathBuf {
    match space_key.strip_prefix("id:") {
        Some(id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            cef_cache_dir().join("spaces").join(format!("space-{id}"))
        }
        _ => space_cache_dir(space_key),
    }
}

pub(super) fn space_request_context(space_key: &str) -> Option<RequestContext> {
    let contexts = SPACE_CONTEXTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut guard = match contexts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(cached) = guard.get(space_key) {
        return cached.clone();
    }
    let cache_dir = space_cache_dir_for_key(space_key);
    let _ = std::fs::create_dir_all(&cache_dir);
    let cache_path_string = cache_dir.to_string_lossy().into_owned();
    let settings = RequestContextSettings {
        cache_path: cef::CefString::from(cache_path_string.as_str()),
        persist_session_cookies: 0,
        ..Default::default()
    };
    let created = request_context_create_context(Some(&settings), None);
    guard.insert(space_key.to_owned(), created.clone());
    created
}
