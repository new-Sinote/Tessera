# CEF Privacy, Security and Profile Research

**Date:** 2026-12-18 · **Author:** `technical-researcher` (SubQ team),
consolidated by SubQ · **Method:** read our `engine/cef.rs`,
`core/settings.rs`, `ui/content.rs`; CEF headers from
`chromiumembedded/cef` master in `%TEMP%\opencode\cef-research\cefinc\`; CEF
docs (`general_usage.md`, `crash_reporting.md`, `sandbox_setup.md`,
`api_versioning.md`). Labels: **[doc]** upstream contract · **[src]** verified
in our or CEF source · **[inf]** inference · **[unverified]** not checked.

## 1. Cookies and request contexts

**[src] Our state:** zero occurrences of `request_context`, `cookie`,
`incognito` or `proxy` in `cef.rs` except `is_proxy` parameters
(`cef.rs:1193,1233`). `browser_host_create_browser(..., None, None)` passes
**no request context** (`cef.rs:2370-2377`), so every tab uses the global
context. Cache dir is `%LOCALAPPDATA%\Tessera\cef-cache` (`cef.rs:61-66`)
assigned to both `cache_path` and `root_cache_path` (`cef.rs:290-291`). No
cookie-clearing API or UI exists.

**[doc] CEF surface** (`cef_request_context.h`): `GetGlobalContext()` (:114),
`CreateContext(CefRequestContextSettings, handler)` (:121/:130),
`GetCachePath()` (:166), `GetCookieManager()` (:174),
`RegisterSchemeHandlerFactory` (:191), `ClearCertificateExceptions` (:212),
`ClearHttpCache` (:221), `ClearHttpAuthCredentials` (:230),
`CloseAllConnections` (:240), `ResolveHost` (:248), per-origin
`GetWebsiteSetting`/`SetWebsiteSetting` (:267/:288) and
`GetContentSetting`/`SetContentSetting` (:301/:321) - the CEF-native place for
persistent permission decisions.

**[doc] Incognito is a documented mode:** `internal_cef_types.h`,
`cef_request_context_settings_t.cache_path`: *"If this value is empty then
browsers will be created in 'incognito mode' where in-memory caches are used
for storage and no profile-specific data is persisted to disk... HTML5
databases such as localStorage will only persist across sessions if a cache
path is specified."* The same struct documents `persist_session_cookies`
(default off; "most Web browsers do not persist them") and
`cookieable_schemes_list`.

**Design:** one `CefRequestContextSettings` per profile with `cache_path`
under our `root_cache_path` (`...\cef-cache\profiles\<id>`); private windows
use `CreateContext` with an empty `cache_path` (and no
`persist_session_cookies`); clear cookies via
`context.GetCookieManager().DeleteCookies("", "")` (`cef_cookie.h:116`), cache
via `ClearHttpCache` (:221), certificate exceptions via
`ClearCertificateExceptions` (:212). **[inf]** Per-context cookies are
isolated only with distinct cache paths; sharing `cache_path` shares the
cookie store.

## 2. Proxy, DNS, HTTPS-first

**[doc] `docs/general_usage.md:1218-1257`:** "Proxy settings are configured in
CEF3 using the same command-line flags as Google Chrome" - `--proxy-server=
host:port`, per-scheme mapping, bypass list. No typed proxy API exists in any
fetched header **[src]**: the runtime lever is
`CefPreferenceManager::GetGlobalPreferenceManager()` (`cef_preference.h:152`)
with `GetPreference`/`SetPreference`/`GetAllPreferences` (:180, browser UI
thread), plus `CefBrowserProcessHandler::OnRegisterCustomPreferences`
(`cef_browser_process_handler.h:78`). The preference keys are not enumerated
in CEF docs **[unverified which keys work]**; the documented path is the
command line in `on_before_command_line_processing` (`cef.rs:324-332`), which
is init-time only - proxy changes need a restart. Proxy auth goes through
`auth_credentials(is_proxy)`; we deny it (`cef.rs:1226-1227`).

**DNS/DoH:** grep of every fetched header and `general_usage.md` for
`dns-over-https|doh|SecureDns` returns **0 hits** **[src]** - there is no CEF
API for DoH. `ResolveHost` (:248) only probes the existing resolver. Chromium
DoH switches could be appended to the command line, but they are not part of
CEF's documented surface **[unverified]**, so we must not ship a "Secure DNS"
toggle claiming otherwise.

**HTTPS-first:** no CEF API; only `cef_response.h:156` notes the resolved URL
may change "as a result of HSTS". It is implementable only as a Tessera-side
navigation rewrite (omnibox/`OnBeforeBrowse`), not a CEF setting.

## 3. Certificate handling

**[doc] `cef_request_handler.h:176-196`:** `OnCertificateError` - "Return true
and call CefCallback methods either in this method or at a later time to
continue or cancel the request. Return false to cancel the request
immediately. If `cef_settings_t.ignore_certificate_errors` is set all invalid
certificates will be accepted without calling this method."

**[src] Our handler** (`cef.rs:1149-1187`): sets `error`, calls
`callback.cancel()`, returns 1, and ignores `_ssl_info` (:1154). Our own
comment records the probe result: returning 0 or 1 without cont still leaves
Chromium's interstitial, whose **Proceed link loads the page**
(`cef.rs:1158-1168`, `CEF_HANDLER_PROBES.md:254-266`). The embedder callback
cancels the *request*, not the *decision point* - the interstitial is
Chromium's, and "never continues a bad cert" is true only of Tessera-initiated
continuations.

**Honest warning page:** use `ssl_info` (`cef_ssl_info.h`) to show
subject/issuer/expiry instead of a numeric code; if the product wants no
Proceed path, remember denied hosts and cancel in `OnBeforeBrowse` (documented
as an M6 option at `cef.rs:1167`). HSTS is not manageable: no API, only the
`cef_response.h:156` mention **[src]**.

## 4. Permissions

**[doc] `cef_permission_handler.h`:** `on_request_media_access_permission`,
`on_show_permission_prompt`, `on_dismiss_permission_prompt`;
`internal_cef_types.h` defines `cef_permission_request_types_t` bits
`1<<1 ... 1<<29` (camera PTZ, clipboard, geolocation, mic, notifications, ...)
and results `ACCEPT/DENY/DISMISS/IGNORE`.

**[src] Ours** (`cef.rs:963-1091`): both callbacks, one pending prompt per
tab, default-deny when registration fails, in-memory decisions keyed by
(origin, media, mask) - `CEF_HANDLER_PROBES.md:279-330`. Decisions are lost on
restart; the label table is hand-copied (`engine/mod.rs:210-249`) and should be
generated from the enum to avoid drift.

**Persistence:** two options - `CefRequestContext::SetContentSetting/
GetContentSetting` (`cef_request_context.h:301/321`) stored inside the
profile, or our own SQLite `permissions` table (storage plan doc 13).
Recommendation: our table as source of truth (exportable, profile-portable,
survives CEF upgrades), with write-through to CEF content settings only where
Chromium itself needs to know (e.g. notifications widget behaviour).

## 5. What CEF stores vs what we own

**[doc]** `cache_path` holds the cookie store and site storage ("localStorage
will only persist ... if a cache path is specified"); `ClearHttpCache` implies
the HTTP cache there; GPU/shader cache also lives under `root_cache_path`
**[inf]** - a live profile directory was not dumped **[unverified exact
subfolder names]**. Split: CEF owns cookies, local/session storage,
IndexedDB, HTTP cache, cert exceptions and HSTS state - all clearable as a
unit and never duplicated by us. Tessera owns history, bookmarks, downloads,
permissions and settings - `docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md`
already places `profile.db` in `%APPDATA%` and caches in `%LOCALAPPDATA%`,
matching `cef.rs:61-66`. No profile DB exists yet (`core/settings.rs` is JSON
only).

## 6. Download safety

**[src]** No "safe browsing"/"dangerous" API exists in any fetched CEF header.
`can_download` returns 1 unconditionally (`cef.rs:742-771`) and
`on_before_download` conts an explicit Downloads path with `show_dialog = 0`
(`cef.rs:773-812`) - no Save-As prompt, no executable/HTML type warning, no
user confirmation. Filename sanitisation (`cef.rs:644-733`) is good but is not
a safety policy. The embedder must implement: type gating (`.exe/.msi/.scr/
.js/.hta...`), a keep/discard prompt for risky types, and Mark-of-the-Web
preservation. **[inf]** Chromium sets `Zone.Identifier` for its own downloads;
after re-pathing, verify it survives and re-apply if not.

## 7. Update, crash reporting, signing

**[doc] `docs/crash_reporting.md:20-24`:** Crashpad on Windows, configured by
`crash_reporter.cfg` **next to the executable**;
`CefCrashReportingEnabled()`/`CefSetCrashKeyValue()` in `cef_crash_util.h`;
`CefBrowserProcessHandler::OnBeforeChildProcessLaunch`
(`cef_browser_process_handler.h:97`) modifies child command lines.
**[src] We have none of this:** `log_severity: DISABLE` (`cef.rs:292`),
`no_sandbox: 1` (`cef.rs:288`), no `crash_reporter.cfg`, no crash keys, no
updater. Version pinning is handled (`pin_api_version` `cef.rs:252-254`,
preflight `cef.rs:259-276`; `docs/api_versioning.md`). **[doc]**
`internal_cef_types.h` `root_cache_path`: multiple instances on one root path
"could result in data corruption", with a singleton lock since v120 and an
expected `OnAlreadyRunningAppRelaunch`
(`cef_browser_process_handler.h:119`) - we implement neither, while both of
our instances use the same directory (`cef.rs:65`). Code signing: CEF's
`docs/code_signing.md` exists; not read this pass.

## 8. Top six fixes, ranked

1. **Privacy toggles are decorative.** `PrivacySettings{block_ads_trackers,
   block_third_party_cookies, https_first, block_fingerprinting}` default
   `true` (`core/settings.rs:65-78`), are rendered as working switches with
   promises (`ui/content.rs:885-919`), and are **read by nothing outside
   settings/UI** (grep: only `settings.rs` and `content.rs`). The ads row at
   least says "planned, not bundled"; the other three do not. Fix: wire them
   (adblock-rust in `OnBeforeResourceLoad`; third-party cookies via command
   line/context settings; HTTPS-first in omnibox/`OnBeforeBrowse`) or relabel
   them "planned" immediately - the design system's honesty rule makes this
   blocking.
2. **No sandbox, no crash reporting.** `cef.rs:288` plus `Cargo.toml`
   `default-features = false` disable both; add the `sandbox` feature with the
   bootstrap layout (`docs/sandbox_setup.md:35-38`) and a `crash_reporter.cfg`
   with `CefSetCrashKeyValue` in `OnContextInitialized`.
3. **Private windows need a real context.** Every browser shares the global
   context (`cef.rs:2370-2377`). Add `CreateContext` with an empty
   `cache_path` for private tabs (documented incognito semantics) and
   per-profile contexts with distinct paths.
4. **Cert UX overstates itself.** `cef.rs:1149-1187`: `_ssl_info` discarded,
   message says "connection blocked" while Proceed still loads. Use
   `ssl_info` and either render our own warning page with no continue path or
   reword the error to match Chrome's interstitial behaviour.
5. **Download safety is default-allow.** `can_download` always 1 and no
   Save-As (`cef.rs:742-812`): add extension/MIME gating, a "keep/discard"
   prompt, and MOTW verification before M4 ships.
6. **Profile directory is shared without a singleton.** `root_cache_path` is
   documented as corruption-prone without `OnAlreadyRunningAppRelaunch`
   (`cef_browser_process_handler.h:119`); implement relaunch handling or
   per-instance cache roots.

## Unverified

Runtime proxy preference keys; whether Chromium DoH switches work under CEF;
exact contents of `cef-cache`; MOTW behaviour after path redirect; the
code-signing procedure.
