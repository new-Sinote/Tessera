//! Validated `tessera://welcome` bridge actions (spec §Bridge).
//!
//! Pure: the scheme handler hands the raw event/query here and only
//! validated actions may enter the engine queue. Unit-tested without CEF.

/// Maximum accepted action query length, in bytes. The page sends a
/// handful of short enum/host params; anything longer is refused before
/// any parsing.
pub const MAX_QUERY_BYTES: usize = 512;

/// Shared `tessera://welcome` literals. The scheme handler, the
/// resource-request gate, and the frame gate all classify through
/// these constants/predicates so the bridge surface has exactly one
/// definition (no duplicated string matching across engine modules).
pub const WELCOME_SCHEME: &str = "tessera";
/// Welcome document host segment (`tessera://welcome`).
pub const WELCOME_HOST: &str = "welcome";
/// Exact welcome document URL.
pub const WELCOME_DOCUMENT_URL: &str = "tessera://welcome";
/// Welcome document URL with the slash standard schemes normalize to.
pub const WELCOME_DOCUMENT_URL_SLASH: &str = "tessera://welcome/";
/// Path prefix of bridge action requests (`/action/<event>`).
pub const WELCOME_ACTION_PATH_PREFIX: &str = "/action/";
/// First path segment of bridge action requests.
pub const WELCOME_ACTION_SEGMENT: &str = "action";

/// Is this URL the exact welcome document (either slash spelling)?
pub fn is_welcome_document_url(url: &str) -> bool {
    url == WELCOME_DOCUMENT_URL || url == WELCOME_DOCUMENT_URL_SLASH
}

/// Does this URL path name a bridge action request?
pub fn welcome_action_path(path: &str) -> bool {
    path.starts_with(WELCOME_ACTION_PATH_PREFIX)
}

/// Is this URL a welcome bridge action request
/// (`tessera://welcome/action/…`)? Pure classification shared by the
/// scheme factory and the resource-request gate.
pub fn is_welcome_action_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|parsed| {
        parsed.scheme() == WELCOME_SCHEME
            && parsed.host_str() == Some(WELCOME_HOST)
            && welcome_action_path(parsed.path())
    })
}

/// One validated action from the welcome page bridge. Produced only by
/// [`parse_welcome_action`]; the shell drains these from the engine
/// queue and applies effects (Task 3 owns the effects).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WelcomeAction {
    SelectBrowser(String),
    PreviewPreset(String),
    PreviewOrigin(String),
    PreviewCustom {
        density: String,
        saver: String,
    },
    ToggleEssential(Vec<String>),
    AddEssential(String),
    /// `import_preview_request?browser=<origin group>`: build a
    /// snapshot preview for that browser group (shell resolves the
    /// detected profile; never reads live files on the page thread).
    ImportPreviewRequest(String),
    /// `import_confirm?categories=<id,id,…>`: apply exactly the
    /// ticked categories of the built preview. Category ids are the
    /// importer's `bookmarks|history|cookies|passwords`; an empty
    /// list is a deliberate no-op confirm.
    ImportConfirm(Vec<String>),
    Complete,
    OpenNewTab,
    Skip,
    ResetPreview,
}

/// Frame gate for the bridge (pure): only the welcome browser, only
/// while its main frame sits on the exact welcome document URL. The
/// scheme factory and the resource request handler enforce the
/// main-frame half; this is the URL+browser half they share.
pub fn welcome_action_allowed(frame_url: &str, browser_is_welcome: bool) -> bool {
    browser_is_welcome && is_welcome_document_url(frame_url)
}

const BROWSER_IDS: [&str; 12] = [
    "arczen",
    "chromeedge",
    "firefoxfloorp",
    "vivaldi",
    "braveprivacy",
    "fresh",
    // Exact per-browser stable ids (one detected browser each);
    // `vivaldi` above doubles as its exact id (sole group member).
    "zen",
    "chrome",
    "edge",
    "brave",
    "firefox",
    "floorp",
];
/// Import-preview sources: exact ids plus legacy origin groups
/// (back-compat). `fresh` has nothing to preview.
const IMPORT_SOURCE_IDS: [&str; 11] = [
    "arczen",
    "chromeedge",
    "firefoxfloorp",
    "vivaldi",
    "braveprivacy",
    "zen",
    "chrome",
    "edge",
    "brave",
    "firefox",
    "floorp",
];
const ORIGIN_IDS: [&str; 5] = [
    "arczen",
    "chromeedge",
    "firefoxfloorp",
    "vivaldi",
    "braveprivacy",
];
const PRESET_IDS: [&str; 5] = ["calm", "balanced", "workspace", "privacy", "everything"];
const DENSITY_IDS: [&str; 2] = ["comfortable", "compact"];
const SAVER_IDS: [&str; 3] = ["relaxed", "balanced", "aggressive"];
/// Import category ids the page may tick on the preview step. The
/// shell intersects these with the built preview before applying.
const IMPORT_CATEGORY_IDS: [&str; 4] = ["bookmarks", "history", "cookies", "passwords"];

/// Parse and validate one bridge action. `event` is the path segment
/// after `/action/`; `query` is the raw (still percent-encoded) query
/// string. Any unknown event, malformed/duplicate/unknown parameter,
/// out-of-allowlist value, invalid host, or overlong query is refused.
pub fn parse_welcome_action(event: &str, query: &str) -> Result<WelcomeAction, String> {
    if query.len() > MAX_QUERY_BYTES {
        return Err("welcome action query too long".to_owned());
    }
    match event {
        "select_browser" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["browser"])?;
            Ok(WelcomeAction::SelectBrowser(enum_value(
                required(&params, "browser")?,
                &BROWSER_IDS,
            )?))
        }
        "preview_preset" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["preset"])?;
            Ok(WelcomeAction::PreviewPreset(enum_value(
                required(&params, "preset")?,
                &PRESET_IDS,
            )?))
        }
        "preview_origin" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["origin"])?;
            Ok(WelcomeAction::PreviewOrigin(enum_value(
                required(&params, "origin")?,
                &ORIGIN_IDS,
            )?))
        }
        "preview_custom" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["density", "saver"])?;
            Ok(WelcomeAction::PreviewCustom {
                density: enum_value(required(&params, "density")?, &DENSITY_IDS)?,
                saver: enum_value(required(&params, "saver")?, &SAVER_IDS)?,
            })
        }
        "toggle_essential" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["hosts"])?;
            let raw = required(&params, "hosts")?;
            if raw.is_empty() {
                return Ok(WelcomeAction::ToggleEssential(Vec::new()));
            }
            let mut hosts = Vec::new();
            for host in raw.split(',') {
                hosts.push(normalize_host(host)?);
            }
            Ok(WelcomeAction::ToggleEssential(hosts))
        }
        "add_essential" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["host"])?;
            Ok(WelcomeAction::AddEssential(normalize_host(required(
                &params, "host",
            )?)?))
        }
        "import_preview_request" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["browser"])?;
            // Exact ids + origin groups (`fresh` has nothing to preview).
            Ok(WelcomeAction::ImportPreviewRequest(enum_value(
                required(&params, "browser")?,
                &IMPORT_SOURCE_IDS,
            )?))
        }
        "import_confirm" => {
            let params = parse_params(query)?;
            reject_unknown(&params, &["categories"])?;
            let raw = required(&params, "categories")?;
            if raw.is_empty() {
                return Ok(WelcomeAction::ImportConfirm(Vec::new()));
            }
            let mut categories: Vec<String> = Vec::new();
            for category in raw.split(',') {
                let category = enum_value(category, &IMPORT_CATEGORY_IDS)?;
                if categories.contains(&category) {
                    return Err("duplicate welcome import category".to_owned());
                }
                categories.push(category);
            }
            Ok(WelcomeAction::ImportConfirm(categories))
        }
        "complete" => {
            reject_query(query)?;
            Ok(WelcomeAction::Complete)
        }
        "open_new_tab" => {
            reject_query(query)?;
            Ok(WelcomeAction::OpenNewTab)
        }
        "skip" => {
            reject_query(query)?;
            Ok(WelcomeAction::Skip)
        }
        "reset_preview" => {
            reject_query(query)?;
            Ok(WelcomeAction::ResetPreview)
        }
        _ => Err("unknown welcome action event".to_owned()),
    }
}

/// No-parameter events refuse any query at all, even a well-formed
/// one: a stray parameter means the request is not the page's plain
/// terminal signal.
fn reject_query(query: &str) -> Result<(), String> {
    if query.is_empty() {
        Ok(())
    } else {
        Err("welcome action takes no parameters".to_owned())
    }
}

fn parse_params(query: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    if query.is_empty() {
        return Ok(out);
    }
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            return Err("welcome action parameter without value".to_owned());
        };
        if key.is_empty() {
            return Err("welcome action parameter without a name".to_owned());
        }
        let key = decode_component(key);
        if out.iter().any(|(seen, _)| seen == &key) {
            return Err("duplicate welcome action parameter".to_owned());
        }
        out.push((key, decode_component(value)));
    }
    Ok(out)
}

fn decode_component(raw: &str) -> String {
    crate::core::percent_decode(&raw.replace('+', " "))
}

fn required<'a>(params: &'a [(String, String)], key: &str) -> Result<&'a str, String> {
    params
        .iter()
        .find(|(seen, _)| seen == key)
        .map(|(_, value)| value.as_str())
        .ok_or_else(|| "missing welcome action parameter".to_owned())
}

fn reject_unknown(params: &[(String, String)], allowed: &[&str]) -> Result<(), String> {
    if params
        .iter()
        .any(|(key, _)| !allowed.contains(&key.as_str()))
    {
        return Err("unknown welcome action parameter".to_owned());
    }
    Ok(())
}

fn enum_value(value: &str, allowed: &[&str]) -> Result<String, String> {
    if allowed.contains(&value) {
        Ok(value.to_owned())
    } else {
        Err("welcome action parameter value not allowed".to_owned())
    }
}

/// Normalize a bare host for Essentials: trim, lowercase, drop one
/// leading `www.` and one trailing dot, then require dot-separated
/// `[a-z0-9-]` labels (1..=63 bytes each, no leading/trailing hyphen),
/// at least two labels, an alphabetic TLD of 2+ bytes, and at most 253
/// bytes overall. Schemes, paths, ports, quotes, and non-ASCII input
/// all fail the charset check.
fn normalize_host(raw: &str) -> Result<String, String> {
    let invalid = || "invalid welcome essential host".to_owned();
    if !raw.is_ascii() {
        return Err(invalid());
    }
    let lowered = raw.trim().to_ascii_lowercase();
    let no_www = lowered.strip_prefix("www.").unwrap_or(lowered.as_str());
    let host = no_www.strip_suffix('.').unwrap_or(no_www);
    if host.is_empty()
        || host.len() > 253
        || host.starts_with(['.', '-'])
        || host.ends_with(['.', '-'])
    {
        return Err(invalid());
    }
    let mut labels = host.split('.');
    let mut count = 0usize;
    let mut last_len = 0usize;
    let mut last_alpha = true;
    for label in &mut labels {
        count += 1;
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(invalid());
        }
        last_len = label.len();
        last_alpha = label.bytes().all(|b| b.is_ascii_lowercase());
    }
    if count < 2 || last_len < 2 || !last_alpha {
        return Err(invalid());
    }
    Ok(host.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{parse_welcome_action, welcome_action_allowed, WelcomeAction, MAX_QUERY_BYTES};

    #[test]
    fn valid_preview_preset() {
        assert_eq!(
            parse_welcome_action("preview_preset", "preset=calm"),
            Ok(WelcomeAction::PreviewPreset("calm".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("preview_preset", "preset=privacy"),
            Ok(WelcomeAction::PreviewPreset("privacy".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("preview_preset", "preset=everything"),
            Ok(WelcomeAction::PreviewPreset("everything".to_owned()))
        );
    }

    #[test]
    fn valid_select_browser_and_origin() {
        assert_eq!(
            parse_welcome_action("select_browser", "browser=chromeedge"),
            Ok(WelcomeAction::SelectBrowser("chromeedge".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("select_browser", "browser=fresh"),
            Ok(WelcomeAction::SelectBrowser("fresh".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("preview_origin", "origin=firefoxfloorp"),
            Ok(WelcomeAction::PreviewOrigin("firefoxfloorp".to_owned()))
        );
    }

    #[test]
    fn valid_preview_custom() {
        assert_eq!(
            parse_welcome_action("preview_custom", "density=compact&saver=relaxed"),
            Ok(WelcomeAction::PreviewCustom {
                density: "compact".to_owned(),
                saver: "relaxed".to_owned(),
            })
        );
        // Order-independent.
        assert_eq!(
            parse_welcome_action("preview_custom", "saver=aggressive&density=comfortable"),
            Ok(WelcomeAction::PreviewCustom {
                density: "comfortable".to_owned(),
                saver: "aggressive".to_owned(),
            })
        );
    }

    #[test]
    fn valid_toggle_and_add_essential() {
        assert_eq!(
            parse_welcome_action("toggle_essential", "hosts=github.com,example.com"),
            Ok(WelcomeAction::ToggleEssential(vec![
                "github.com".to_owned(),
                "example.com".to_owned(),
            ]))
        );
        assert_eq!(
            parse_welcome_action("toggle_essential", "hosts="),
            Ok(WelcomeAction::ToggleEssential(Vec::new()))
        );
        assert_eq!(
            parse_welcome_action("add_essential", "host=example.com"),
            Ok(WelcomeAction::AddEssential("example.com".to_owned()))
        );
    }

    #[test]
    fn host_normalization_lowercases_and_strips_www_and_trailing_dot() {
        assert_eq!(
            parse_welcome_action("add_essential", "host=Example.COM"),
            Ok(WelcomeAction::AddEssential("example.com".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("add_essential", "host=www.example.com."),
            Ok(WelcomeAction::AddEssential("example.com".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("add_essential", "host=example%2Ecom"),
            Ok(WelcomeAction::AddEssential("example.com".to_owned()))
        );
    }

    #[test]
    fn valid_import_preview_request_and_confirm() {
        assert_eq!(
            parse_welcome_action("import_preview_request", "browser=chromeedge"),
            Ok(WelcomeAction::ImportPreviewRequest("chromeedge".to_owned()))
        );
        assert_eq!(
            parse_welcome_action("import_preview_request", "browser=firefoxfloorp"),
            Ok(WelcomeAction::ImportPreviewRequest(
                "firefoxfloorp".to_owned()
            ))
        );
        assert_eq!(
            parse_welcome_action("import_confirm", "categories=bookmarks,history"),
            Ok(WelcomeAction::ImportConfirm(vec![
                "bookmarks".to_owned(),
                "history".to_owned()
            ]))
        );
        // Deliberately ticking nothing is a valid (empty) confirm.
        assert_eq!(
            parse_welcome_action("import_confirm", "categories="),
            Ok(WelcomeAction::ImportConfirm(Vec::new()))
        );
        assert_eq!(
            parse_welcome_action(
                "import_confirm",
                "categories=bookmarks,history,cookies,passwords"
            ),
            Ok(WelcomeAction::ImportConfirm(vec![
                "bookmarks".to_owned(),
                "history".to_owned(),
                "cookies".to_owned(),
                "passwords".to_owned()
            ]))
        );
    }

    #[test]
    fn exact_browser_ids_select_and_preview_but_origin_stays_grouped() {
        // Each detected browser's own stable id selects + previews.
        for exact in [
            "zen", "chrome", "edge", "brave", "firefox", "floorp", "vivaldi",
        ] {
            assert_eq!(
                parse_welcome_action("select_browser", &format!("browser={exact}")),
                Ok(WelcomeAction::SelectBrowser(exact.to_owned())),
                "{exact} must select"
            );
            assert_eq!(
                parse_welcome_action("import_preview_request", &format!("browser={exact}")),
                Ok(WelcomeAction::ImportPreviewRequest(exact.to_owned())),
                "{exact} must preview its exact source"
            );
            // Familiar-layout origin stays a group id, never an exact
            // id — except `vivaldi`, whose exact id IS its group id
            // (sole member), so it serves both roles there.
            if exact == "vivaldi" {
                assert_eq!(
                    parse_welcome_action("preview_origin", "origin=vivaldi"),
                    Ok(WelcomeAction::PreviewOrigin("vivaldi".to_owned()))
                );
            } else {
                assert!(
                    parse_welcome_action("preview_origin", &format!("origin={exact}")).is_err(),
                    "{exact} is not an origin group"
                );
            }
        }
        // Legacy group ids keep working for select/preview (back-compat).
        assert_eq!(
            parse_welcome_action("select_browser", "browser=chromeedge"),
            Ok(WelcomeAction::SelectBrowser("chromeedge".to_owned()))
        );
    }

    #[test]
    fn invalid_import_actions() {
        // Preview request: origin groups only — `fresh` and display
        // names are refused, as are missing/extra params.
        assert!(parse_welcome_action("import_preview_request", "browser=fresh").is_err());
        assert!(parse_welcome_action("import_preview_request", "browser=Google Chrome").is_err());
        assert!(parse_welcome_action("import_preview_request", "").is_err());
        assert!(parse_welcome_action("import_preview_request", "browser=").is_err());
        assert!(parse_welcome_action("import_preview_request", "browser=chromeedge&x=1").is_err());
        // Confirm: unknown/duplicate/empty-entry categories refused.
        assert!(parse_welcome_action("import_confirm", "categories=extensions").is_err());
        assert!(parse_welcome_action("import_confirm", "categories=Bookmarks").is_err());
        assert!(parse_welcome_action("import_confirm", "categories=bookmarks,bookmarks").is_err());
        assert!(parse_welcome_action("import_confirm", "categories=bookmarks,").is_err());
        assert!(parse_welcome_action("import_confirm", "categories=,bookmarks").is_err());
        assert!(parse_welcome_action("import_confirm", "").is_err());
        assert!(parse_welcome_action("import_confirm", "categories=bookmarks&x=1").is_err());
    }

    #[test]
    fn valid_no_param_events() {
        assert_eq!(
            parse_welcome_action("complete", ""),
            Ok(WelcomeAction::Complete)
        );
        assert_eq!(
            parse_welcome_action("open_new_tab", ""),
            Ok(WelcomeAction::OpenNewTab)
        );
        assert_eq!(parse_welcome_action("skip", ""), Ok(WelcomeAction::Skip));
        assert_eq!(
            parse_welcome_action("reset_preview", ""),
            Ok(WelcomeAction::ResetPreview)
        );
    }

    #[test]
    fn invalid_unknown_event_and_values() {
        assert!(parse_welcome_action("evil_event", "").is_err());
        assert!(parse_welcome_action("", "").is_err());
        assert!(parse_welcome_action("preview_preset", "preset=../../x").is_err());
        assert!(parse_welcome_action("preview_preset", "preset=CALM").is_err());
        assert!(parse_welcome_action("preview_preset", "").is_err());
        assert!(parse_welcome_action("preview_preset", "preset=").is_err());
        assert!(parse_welcome_action("select_browser", "browser=evil").is_err());
        assert!(parse_welcome_action("preview_origin", "origin=../../x").is_err());
        assert!(parse_welcome_action("preview_custom", "density=compact").is_err());
        assert!(parse_welcome_action("preview_custom", "density=wide&saver=relaxed").is_err());
        assert!(parse_welcome_action("preview_custom", "density=compact&saver=hyper").is_err());
    }

    #[test]
    fn invalid_hosts() {
        // Quotes (raw and percent-encoded).
        assert!(parse_welcome_action("add_essential", "host=exa\"mple.com").is_err());
        assert!(parse_welcome_action("add_essential", "host=exa%22mple.com").is_err());
        assert!(parse_welcome_action("add_essential", "host='example.com'").is_err());
        // Unicode.
        assert!(parse_welcome_action("add_essential", "host=münchen.de").is_err());
        assert!(parse_welcome_action("add_essential", "host=m%C3%BCnchen.de").is_err());
        // A scheme is not a bare host, in any case.
        assert!(parse_welcome_action("add_essential", "host=HTTPS://example.com").is_err());
        assert!(parse_welcome_action("add_essential", "host=https://example.com").is_err());
        // Path/query/userinfo/port/underscore/leading hyphen/empty label.
        assert!(parse_welcome_action("add_essential", "host=example.com/x").is_err());
        assert!(parse_welcome_action("add_essential", "host=example.com?x=1").is_err());
        assert!(parse_welcome_action("add_essential", "host=user@example.com").is_err());
        assert!(parse_welcome_action("add_essential", "host=example.com:8080").is_err());
        assert!(parse_welcome_action("add_essential", "host=bad_host.com").is_err());
        assert!(parse_welcome_action("add_essential", "host=-example.com").is_err());
        assert!(parse_welcome_action("add_essential", "host=example..com").is_err());
        assert!(parse_welcome_action("add_essential", "host=localhost").is_err());
        assert!(parse_welcome_action("add_essential", "host=example.c").is_err());
        assert!(parse_welcome_action("add_essential", "").is_err());
        // Overlong host (254 bytes) and overlong label (64 bytes).
        let overlong = format!("{}.com", "a".repeat(250));
        assert_eq!(overlong.len(), 254);
        assert!(parse_welcome_action("add_essential", &format!("host={overlong}")).is_err());
        let long_label = format!("{}.com", "a".repeat(64));
        assert!(parse_welcome_action("add_essential", &format!("host={long_label}")).is_err());
        // Toggle list validates every host too.
        assert!(parse_welcome_action("toggle_essential", "hosts=github.com,bad_host").is_err());
    }

    #[test]
    fn invalid_query_shape() {
        // Over the 512-byte query cap.
        let big = format!("preset=calm&pad={}", "x".repeat(600));
        assert!(parse_welcome_action("preview_preset", &big).is_err());
        // Duplicate and unknown params are refused for param events.
        assert!(parse_welcome_action("preview_preset", "preset=calm&preset=balanced").is_err());
        assert!(parse_welcome_action("preview_preset", "preset=calm&extra=1").is_err());
        assert!(parse_welcome_action("add_essential", "hosts=example.com").is_err());
        // Malformed pair without '='.
        assert!(parse_welcome_action("preview_preset", "preset").is_err());
        // Empty hosts entries are refused (only a wholly empty list is ok).
        assert!(parse_welcome_action("toggle_essential", "hosts=example.com,").is_err());
        assert!(parse_welcome_action("toggle_essential", "hosts=,example.com").is_err());
    }

    #[test]
    fn no_param_events_reject_any_query() {
        // complete/skip/open_new_tab/reset_preview take no parameters:
        // any query at all is refused, even a well-formed one.
        for event in ["complete", "open_new_tab", "skip", "reset_preview"] {
            assert!(
                parse_welcome_action(event, "preset=calm").is_err(),
                "{event} must reject a query"
            );
            assert!(
                parse_welcome_action(event, "x=1").is_err(),
                "{event} must reject a query"
            );
        }
    }

    #[test]
    fn query_cap_boundary_with_otherwise_valid_request() {
        // Exactly 512 bytes of an otherwise-valid toggle list passes;
        // one byte more (513) is refused by the cap alone.
        let make_query = |first_label: usize| {
            let mut hosts = vec![format!("{}.co", "a".repeat(first_label))];
            hosts.extend(std::iter::repeat_n("a.co", 90).map(ToOwned::to_owned));
            format!("hosts={}", hosts.join(","))
        };
        let at_cap = make_query(53);
        assert_eq!(at_cap.len(), MAX_QUERY_BYTES, "fixture sits on the cap");
        assert!(
            parse_welcome_action("toggle_essential", &at_cap).is_ok(),
            "512-byte otherwise-valid request passes"
        );
        let over_cap = make_query(54);
        assert_eq!(over_cap.len(), MAX_QUERY_BYTES + 1);
        assert!(
            parse_welcome_action("toggle_essential", &over_cap).is_err(),
            "513-byte request refused by the cap"
        );
    }

    #[test]
    fn host_over_253_bytes_with_otherwise_valid_labels() {
        // 254 bytes total, every label within 63 and the TLD alphabetic:
        // only the total-length rule can refuse this host.
        let host254 = format!(
            "{}.{}.{}.{}.co",
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(59)
        );
        assert_eq!(host254.len(), 254);
        assert!(
            parse_welcome_action("add_essential", &format!("host={host254}")).is_err(),
            "254-byte host refused"
        );
        // The 253-byte twin is accepted (labels still valid).
        let host253 = format!(
            "{}.{}.{}.{}.co",
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(58)
        );
        assert_eq!(host253.len(), 253);
        assert_eq!(
            parse_welcome_action("add_essential", &format!("host={host253}")),
            Ok(WelcomeAction::AddEssential(host253))
        );
    }

    #[test]
    fn preview_origin_rejects_fresh() {
        // `fresh` is a select_browser id only, never an origin pack.
        assert!(parse_welcome_action("preview_origin", "origin=fresh").is_err());
    }

    #[test]
    fn welcome_url_predicates() {
        use super::{is_welcome_action_url, is_welcome_document_url, welcome_action_path};
        assert!(is_welcome_document_url("tessera://welcome"));
        assert!(is_welcome_document_url("tessera://welcome/"));
        assert!(!is_welcome_document_url("tessera://welcome/action/skip"));
        assert!(!is_welcome_document_url("tessera://settings"));
        assert!(welcome_action_path("/action/skip"));
        assert!(welcome_action_path("/action/preview_preset"));
        assert!(!welcome_action_path("/action"));
        assert!(!welcome_action_path("/favicon/github.com"));
        assert!(!welcome_action_path("/"));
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
    fn frame_gate_matrix() {
        // Welcome browser on the exact welcome document: allowed.
        assert!(welcome_action_allowed("tessera://welcome", true));
        assert!(welcome_action_allowed("tessera://welcome/", true));
        // Regular site frame: never, even in a welcome-flagged browser slot.
        assert!(!welcome_action_allowed("https://example.com", true));
        assert!(!welcome_action_allowed("https://example.com/", true));
        // Welcome URL from a non-welcome browser: never.
        assert!(!welcome_action_allowed("tessera://welcome", false));
        assert!(!welcome_action_allowed("tessera://welcome/", false));
        // Action URL itself / lookalikes / empty: never a frame URL.
        assert!(!welcome_action_allowed(
            "tessera://welcome/action/skip",
            true
        ));
        assert!(!welcome_action_allowed("tessera://welcome.evil.com/", true));
        assert!(!welcome_action_allowed("", true));
    }
}
