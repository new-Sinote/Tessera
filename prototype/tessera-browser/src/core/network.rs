//! Network-activity inventory (S5).
//!
//! One row per thing Tessera can send over the network, with a
//! disable switch. The Privacy settings page renders this table;
//! every row must name its endpoint class, cadence, payload, and
//! whether the user can turn it off. Rows whose traffic does not
//! exist yet (update check, filter-list refresh) are labelled
//! `NotImplemented` — they send nothing today, and the UI says so.
//!
//! Inventory method (S5 done-criterion): every `https://` literal in
//! `src/` was audited — the only network-shaped constants are the
//! DuckDuckGo search template (user-initiated navigation, not a
//! background fetch) and test fixtures. CEF page traffic is the
//! user's own browsing and is listed as its own row.
//!
//! Owner decisions recorded 2026-12-20:
//! - G5 Safe Browsing: `none` — no Google Safe Browsing lookups and
//!   no local/remote reputation list is shipped.
//! - S8 crash reports: local-only — no upload server exists and
//!   none will be contacted; dumps stay on this machine.

/// Whether an endpoint class sends traffic today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointState {
    /// Sends traffic now (user-initiated or page-driven).
    Live,
    /// Designed but not wired — sends nothing.
    NotImplemented,
    /// Never sends by construction (local-only).
    LocalOnly,
}

/// One network-activity row (S5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkEndpoint {
    /// Stable settings/dashboard id.
    pub id: &'static str,
    /// Human title for the Privacy page.
    pub title: &'static str,
    /// Endpoint class / host pattern, e.g. "any site you visit".
    pub target: &'static str,
    /// When it fires.
    pub cadence: &'static str,
    /// What leaves the machine.
    pub payload: &'static str,
    /// Can the user disable it in Settings?
    pub disableable: bool,
    pub state: EndpointState,
}

/// The complete inventory. Order is the dashboard order.
pub const NETWORK_ENDPOINTS: &[NetworkEndpoint] = &[
    NetworkEndpoint {
        id: "web_pages",
        title: "Web pages you visit",
        target: "Any site you open in a tab (through CEF/Chromium)",
        cadence: "Only when you navigate or a page loads subresources",
        payload: "Normal browser traffic: DNS, TLS, cookies per your settings",
        disableable: false,
        state: EndpointState::Live,
    },
    NetworkEndpoint {
        id: "search",
        title: "Search from the address bar",
        target: "duckduckgo.com (search template in Settings)",
        cadence: "Only when you submit a search",
        payload: "Your query text",
        disableable: false,
        state: EndpointState::Live,
    },
    NetworkEndpoint {
        id: "update_check",
        title: "Update check",
        target: "(not wired)",
        cadence: "Designed: weekly, version-only",
        payload: "Designed: current version string only; no identifiers",
        disableable: true,
        state: EndpointState::NotImplemented,
    },
    NetworkEndpoint {
        id: "filter_lists",
        title: "Filter-list refresh",
        target: "(not wired — bundled extension rulesets are local)",
        cadence: "Designed: manual refresh of enabled lists only",
        payload: "Designed: list URLs only; no browsing data",
        disableable: true,
        state: EndpointState::NotImplemented,
    },
    NetworkEndpoint {
        id: "safe_browsing",
        title: "Safe Browsing",
        target: "None — owner decision G5: no Safe Browsing service",
        cadence: "Never",
        payload: "Nothing; no URL reputation lookups are sent",
        disableable: false,
        state: EndpointState::LocalOnly,
    },
    NetworkEndpoint {
        id: "crash_reports",
        title: "Crash reports",
        target: "Nowhere — owner decision S8: local-only, no upload server",
        cadence: "On renderer/browser crash (local dump only)",
        payload: "Nothing leaves the machine; no upload server exists",
        disableable: true,
        state: EndpointState::LocalOnly,
    },
    NetworkEndpoint {
        id: "telemetry",
        title: "Telemetry / analytics",
        target: "None — Tessera ships no telemetry",
        cadence: "Never",
        payload: "Nothing",
        disableable: false,
        state: EndpointState::LocalOnly,
    },
];

/// Look up an endpoint by id.
pub fn endpoint(id: &str) -> Option<&'static NetworkEndpoint> {
    NETWORK_ENDPOINTS.iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_covers_every_traffic_class() {
        // S5: ids unique; the two designed-but-unbuilt classes are
        // present and honestly labelled; telemetry/crash never send.
        let mut ids: Vec<&str> = NETWORK_ENDPOINTS.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), NETWORK_ENDPOINTS.len(), "ids unique");
        assert_eq!(
            endpoint("update_check").map(|e| e.state),
            Some(EndpointState::NotImplemented)
        );
        assert_eq!(
            endpoint("filter_lists").map(|e| e.state),
            Some(EndpointState::NotImplemented)
        );
        assert_eq!(
            endpoint("telemetry").map(|e| e.state),
            Some(EndpointState::LocalOnly)
        );
        assert_eq!(
            endpoint("crash_reports").map(|e| e.state),
            Some(EndpointState::LocalOnly)
        );
        // G5 owner decision: Safe Browsing is none/local-only.
        assert_eq!(
            endpoint("safe_browsing").map(|e| e.state),
            Some(EndpointState::LocalOnly)
        );
        assert!(!endpoint("safe_browsing").is_some_and(|e| e.disableable));
        assert!(endpoint("web_pages").is_some());
        assert!(endpoint("search").is_some());
        assert!(endpoint("update_check").is_some_and(|e| e.disableable));
        assert!(endpoint("filter_lists").is_some_and(|e| e.disableable));
        assert!(endpoint("nope").is_none());
    }
}
