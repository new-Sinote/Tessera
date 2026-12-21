//! Phase 6A tracking-parameter stripper (pure URL text transform).
//!
//! This module only rewrites query strings. It performs no I/O, no
//! network access, and no navigation. Wiring (copy-clean-link,
//! main-frame navigation, per-site Shields overrides) is a later
//! slice; until then nothing in the shell calls these functions.

/// Curated tracking parameter names (lowercase, exact match).
const TRACKING_PARAMS: &[&str] = &[
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "msclkid",
    "twclid",
    "yclid",
    "mc_cid",
    "mc_eid",
    "pk_campaign",
    "pk_kwd",
    "igsh",
    "si",
];

/// Whether one query key is a known tracking parameter.
/// Case-insensitive; `utm_*` / `mtm_*` prefixes always match.
pub fn is_tracking_param(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("utm_") || key.starts_with("mtm_") || TRACKING_PARAMS.contains(&key.as_str())
}

/// Returns `raw` with tracking query parameters removed.
/// `host_exempt == true` returns the input unchanged (per-site
/// Shields override seam for a later slice). Query-less URLs,
/// fragments, empty segments, percent-encoding, and non-ASCII
/// text are preserved byte-for-byte outside removed pairs.
pub fn strip_tracking_params(raw: &str, host_exempt: bool) -> String {
    if host_exempt {
        return raw.to_owned();
    }
    let (base, fragment) = match raw.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (raw, None),
    };
    let Some((path, query)) = base.split_once('?') else {
        return raw.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            // Empty segments (leading/trailing/doubled '&') survive
            // verbatim; only named tracking pairs drop.
            let key = pair.split_once('=').map_or(*pair, |(key, _)| key);
            key.is_empty() || !is_tracking_param(key)
        })
        .collect();
    let mut out = String::with_capacity(raw.len());
    out.push_str(path);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

/// Convenience: strip with no host exemption.
pub fn strip_tracking_params_default(raw: &str) -> String {
    strip_tracking_params(raw, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_known_and_prefixed_params_preserving_order() {
        assert_eq!(
            strip_tracking_params_default("https://example.com/?a=1&fbclid=x&b=2&utm_source=news"),
            "https://example.com/?a=1&b=2"
        );
        assert_eq!(
            strip_tracking_params_default("https://example.com/?MTM_CAMPAIGN=spring&ok=1"),
            "https://example.com/?ok=1"
        );
        // All curated names strip; lookalikes survive.
        for key in TRACKING_PARAMS {
            let url = format!("https://e.example/?{key}=v&keep=1");
            assert_eq!(
                strip_tracking_params_default(&url),
                "https://e.example/?keep=1",
                "{key} must strip"
            );
        }
        assert_eq!(
            strip_tracking_params_default("https://e.example/?fbclid_extra=1&utm=2&sit=3"),
            "https://e.example/?fbclid_extra=1&utm=2&sit=3",
            "near-miss keys are not tracking params"
        );
    }

    #[test]
    fn required_vectors_fragment_utf8_and_exemption() {
        // Template-encoding vector from the master prompt (a&b=c#d shape):
        // tracking pair before fragment drops, fragment survives.
        assert_eq!(
            strip_tracking_params_default("https://e.example/p?a=1&b=c#d"),
            "https://e.example/p?a=1&b=c#d"
        );
        assert_eq!(
            strip_tracking_params_default("https://e.example/p?gclid=9&a=1#d"),
            "https://e.example/p?a=1#d"
        );
        // UTF-8 value bytes preserved untouched.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?q=Straße&utm_medium=x"),
            "https://e.example/?q=Straße"
        );
        // Host exemption short-circuits everything.
        assert_eq!(
            strip_tracking_params("https://e.example/?gclid=9", true),
            "https://e.example/?gclid=9"
        );
    }

    #[test]
    fn no_query_question_and_bare_keys_edge_cases() {
        assert_eq!(
            strip_tracking_params_default("https://e.example/path"),
            "https://e.example/path"
        );
        assert_eq!(
            strip_tracking_params_default("https://e.example/path#frag"),
            "https://e.example/path#frag"
        );
        // Bare tracking key (no '=') strips; empty query drops the '?'.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?fbclid"),
            "https://e.example/"
        );
        assert_eq!(
            strip_tracking_params_default("https://e.example/?fbclid=1"),
            "https://e.example/"
        );
        // Second '?' inside a value stays in the value.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?next=/a?b=1&utm_campaign=x"),
            "https://e.example/?next=/a?b=1"
        );
        // Empty segments preserved.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?a=1&&gclid=2&"),
            "https://e.example/?a=1&&"
        );
        // Percent-encoded key names are NOT decoded (only literal names strip).
        assert_eq!(
            strip_tracking_params_default("https://e.example/?%75tm_source=x&a=1"),
            "https://e.example/?%75tm_source=x&a=1"
        );
    }

    #[test]
    fn is_tracking_param_case_and_prefixes() {
        assert!(is_tracking_param("FBCLID"));
        assert!(is_tracking_param("UtM_Source"));
        assert!(is_tracking_param("mtm_click"));
        assert!(!is_tracking_param("utm"));
        assert!(!is_tracking_param(""));
    }

    #[test]
    fn strip_regression_locks_fragment_order_and_substring_safety() {
        // Fragment split before query: tracking-looking text inside
        // the fragment is fragment text, never a param.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?a=1#x?fbclid=2"),
            "https://e.example/?a=1#x?fbclid=2"
        );
        // All params dropped: '?' omitted, fragment retained.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?gclid=1&utm_x=2#frag"),
            "https://e.example/#frag"
        );
        // Strip-level case folding on curated names.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?GCLID=1&Si=2&keep=1"),
            "https://e.example/?keep=1"
        );
        // Key-before-first-'=' only: values containing a tracker
        // name as text must survive.
        assert_eq!(
            strip_tracking_params_default("https://e.example/?data=fbclid=1&keep=1"),
            "https://e.example/?data=fbclid=1&keep=1"
        );
    }
}
