//! Phase 6B: per-site Shields overrides (pure data + store keys).
//!
//! An override relaxes one or more engine-enforced privacy layers for
//! one origin (third-party cookies, referrer, WebRTC, param stripping)
//! without dropping global blocking; the UX offers one-click
//! single-layer toggles. Ads/trackers and cosmetic filtering are owned
//! by the bundled uBlock Origin Lite extension (Task 9), so their
//! per-site state lives in the extension popup, not in this struct.
//! Param stripping is enforced engine-side in `on_before_browse` (6E).
//! This module is data + persistence keys only. Private-tab rule:
//! callers must never persist overrides for private tabs (shell-side
//! rule, storage doc; the store itself is host-keyed only).

use serde::{Deserialize, Serialize};

/// Per-site Shields relaxation (all false = global defaults).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteShieldsOverride {
    /// Allow third-party cookies (save + send) for this origin.
    pub allow_third_party_cookies: bool,
    /// Send the full cross-origin Referer (no trimming).
    pub allow_full_referrer: bool,
    /// Allow WebRTC without IP-leak protection for this origin.
    pub allow_webrtc: bool,
    /// Keep tracking query parameters (no stripping) for this origin.
    pub disable_param_stripping: bool,
}

impl SiteShieldsOverride {
    /// True when every layer is at its global default (no row needed).
    pub fn is_default(&self) -> bool {
        !self.allow_third_party_cookies
            && !self.allow_full_referrer
            && !self.allow_webrtc
            && !self.disable_param_stripping
    }
}

/// Storage key for an origin: lowercased host for http(s) URLs
/// only (`None` for empty/internal/non-http(s) inputs, so callers
/// can never persist junk keys like "about" or "tessera").
/// Deliberately independent of the display helper `host_of`
/// (which also strips `www.`): keys keep the full host so a UI
/// tweak there cannot orphan stored rows. IPv6 literals keep
/// their brackets. ASCII-lowercased (CEF origins are punycode).
pub fn shields_host_key(origin_or_url: &str) -> Option<String> {
    let rest = origin_or_url
        .strip_prefix("https://")
        .or_else(|| origin_or_url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        // IPv6 literal: keep "[addr]" (port after ']' dropped).
        let end = rest.find(']')?;
        &host_port[..=end + 1]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// Bitmask packing for the `shields_overrides.mask` column.
///
/// Bits 0 (ads/trackers) and 2 (cosmetic filters) are retired since
/// Task 9 (the uBlock Origin Lite extension owns those layers) and are
/// kept reserved so existing rows keep their live bits: 1 = third-party
/// cookies, 3 = full referrer, 4 = WebRTC, 5 = param stripping.
pub fn override_to_mask(ov: &SiteShieldsOverride) -> i64 {
    let mut mask: i64 = 0;
    if ov.allow_third_party_cookies {
        mask |= 1 << 1;
    }
    if ov.allow_full_referrer {
        mask |= 1 << 3;
    }
    if ov.allow_webrtc {
        mask |= 1 << 4;
    }
    if ov.disable_param_stripping {
        mask |= 1 << 5;
    }
    mask
}

/// Unpacks a stored mask (retired bits 0/2 and unknown high bits are
/// ignored, so pre-Task-9 rows migrate tolerantly without a write).
pub fn override_from_mask(mask: i64) -> SiteShieldsOverride {
    SiteShieldsOverride {
        allow_third_party_cookies: mask & (1 << 1) != 0,
        allow_full_referrer: mask & (1 << 3) != 0,
        allow_webrtc: mask & (1 << 4) != 0,
        disable_param_stripping: mask & (1 << 5) != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_override_is_empty_and_round_trips() {
        assert!(SiteShieldsOverride::default().is_default());
        assert_eq!(override_to_mask(&SiteShieldsOverride::default()), 0);
        assert_eq!(override_from_mask(0), SiteShieldsOverride::default());
        let full = SiteShieldsOverride {
            allow_third_party_cookies: true,
            allow_full_referrer: true,
            allow_webrtc: true,
            disable_param_stripping: true,
        };
        assert!(!full.is_default());
        // Stored layout keeps bits 1, 3, 4, 5 (bits 0 and 2 are retired
        // ads/cosmetic relaxations and stay reserved).
        assert_eq!(override_to_mask(&full), 0b11_1010);
        assert_eq!(override_from_mask(0b11_1010), full);
        // Legacy masks carrying the retired ads (bit 0) / cosmetic (bit 2)
        // bits still read tolerantly: retired bits are ignored.
        assert_eq!(override_from_mask(0b11_1111), full);
        assert_eq!(
            override_from_mask(0b0000_0101),
            SiteShieldsOverride::default()
        );
        // Unknown high bits are ignored, known bits survive.
        assert_eq!(
            override_from_mask(0b11_1010 | (1 << 40)),
            full,
            "high bits ignored"
        );
        let one = SiteShieldsOverride {
            disable_param_stripping: true,
            ..SiteShieldsOverride::default()
        };
        assert_eq!(override_to_mask(&one), 1 << 5);
        assert_eq!(override_from_mask(override_to_mask(&one)), one);
    }

    #[test]
    fn host_key_lowercases_and_extracts_host() {
        // Scheme match is exact-lowercase (CEF origins arrive
        // normalized); uppercase scheme yields no key.
        assert_eq!(shields_host_key("HTTPS://EXAMPLE.COM/Path?q=1"), None);
        assert_eq!(
            shields_host_key("https://EXAMPLE.COM/Path?q=1").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            shields_host_key("https://Sub.Example.ORG:8443/x").as_deref(),
            Some("sub.example.org")
        );
        // Full host kept (no www folding) so display tweaks cannot orphan rows.
        assert_eq!(
            shields_host_key("https://www.example.com/").as_deref(),
            Some("www.example.com")
        );
        // IPv6 literals keep brackets, port dropped.
        assert_eq!(
            shields_host_key("https://[::1]:8443/x").as_deref(),
            Some("[::1]")
        );
        // Non-http(s) / empty never produce a storable key.
        assert_eq!(shields_host_key(""), None);
        assert_eq!(shields_host_key("about:blank"), None);
        assert_eq!(shields_host_key("tessera://settings"), None);
        assert_eq!(shields_host_key("https://"), None);
    }
}
