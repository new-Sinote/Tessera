# Subsystem Integration Research: Adblock, CDP, Downloads, Storage

**Date:** 2026-12-18 · **Author:** `technical-researcher` (SubQ team),
consolidated by SubQ · **Method:** shallow clones of `brave/adblock-rust`
(`9e7edab`, v0.13.7), `mattsse/chromiumoxide` (`afcc3a4`), `dashn9/rustenium`
(`772a440`), `hungry-detective/downloadcraft` (`21844cf`), `rusqlite/rusqlite`
(`e11a67c`, 0.44.0) into `%TEMP%\opencode\research\`; CEF headers/docs from
`%TEMP%\opencode\cef-research\`. Labels: **[src]** read in source ·
**[doc]** upstream docs · **[inf]** inference · **[unverified]** not checked.
No benchmarks were run.

## 1. brave/adblock-rust (MPL-2.0)

**[src] `Cargo.toml`:** v0.13.7, edition 2024, `license = "MPL-2.0"`,
`default = ["embedded-domain-resolver", "full-regex-handling",
"single-thread"]`; the `single-thread` comment says it *"disables `Send` and
`Sync` on `Engine`"*. `src/lib.rs:58-66` asserts `Engine: Sync` only
`#[cfg(not(feature = "single-thread"))]`. **Consequence: build with
`default-features = false, features =
["embedded-domain-resolver","full-regex-handling"]`** or the engine cannot live
on a worker thread.

**[src] Architecture** - `src/engine.rs`: `Engine::new_with_list_text` (:88),
`new_with_parsed_rules` (:106), `check_network_request(&Request) ->
BlockerResult` (:254), `get_csp_directives` (:287),
`url_cosmetic_resources(&str) -> UrlSpecificResources` (:381),
`hidden_class_id_selectors` (:367), `use_resources` (:331),
`set_regex_discard_policy` (:396), `serialize`/`deserialize` (:436/:450).
Matching core is `src/blocker.rs` (`Blocker::check` :98,
`BlockerResult{filter, exception, important, redirect, rewritten_url}`
:20-63, `should_block()` :64). Parsing/optimisation:
`src/filters/network.rs` (49 KB), `src/filters/token_selector.rs`,
`src/optimizer.rs`, `src/lists.rs` (`FilterSet`). Regexes are compiled lazily
and evicted (`src/regex_manager.rs`, `RegexManagerDiscardPolicy`) - the
memory-control mechanism.

**[src] Request model:** `Request::new(url, source_url, request_type,
method) -> Result<Request, RequestError>` (`src/request.rs:187`);
`RequestType` enum `Beacon...Subdocument` (:42); `is_third_party` computed
from the registrable domain via `addr` (the `embedded-domain-resolver`
feature; otherwise a resolver must be supplied).

**[src] Cosmetic + resources:** `UrlSpecificResources{hide_selectors,
procedural_actions, exceptions, injected_script, generichide}`
(`src/cosmetic_filter_cache.rs`); `Resource{name, aliases, kind,
content(base64)}` (`src/resources/mod.rs:133`); `resource_assembler.rs`
builds them from uBO `resources.json`.

**[src] Performance/memory design:** flatbuffers serialized filter format
(`src/flatbuffers/`, `fb_network_filter.fbs`), hash-indexed token buckets,
`serialize()` for a precompiled cache, and dedicated benches (`bench_memory`,
`bench_serialization`, `bench_redirect_performance` in `Cargo.toml`). No
numbers were run.

**Our state:** nothing. `CefRequestHandler`
(`prototype/tessera-browser/src/engine/cef.rs:1141-1307`) implements only
cert/auth/client-cert/renderer-termination; there is no
`get_resource_request_handler`.

**Integration:** build `Request` inside
`CefResourceRequestHandler::OnBeforeResourceLoad`
(`cef_resource_request_handler.h`) from `CefRequest::get_url/get_method`, the
frame URL as source, and CEF's resource type mapped to `RequestType`. Then:
`should_block()` -> `RV_CANCEL`; `rewritten_url` -> `request.set_url()`
(header documents URL modification as a redirect); `redirect` -> serve
replacement bytes from `GetResourceHandler` (a `CefStreamResourceHandler` over
the resource body - do **not** rewrite to `data:` URLs). **Cosmetic filtering
is the part CEF does not give you:** there is no CSS-injection API, so
`hide_selectors`/`injected_script` must be injected with
`frame.execute_java_script` (the pattern already used at `cef.rs:1697`),
ideally at `OnLoadStart`/document-created rather than `OnLoadEnd`, or via a
render-process message router. That timing and per-frame bookkeeping is ours.

**Risks:** EasyList-scale memory (measure before shipping); regex discard
policy needs tuning; cosmetic injection before DOM readiness can break sites;
MPL-2.0 is file-level copyleft - linking the unmodified crate is fine, but
patching its files obliges publishing those files.

**Recommendation:** adopt as a dependency, network blocking first; treat
cosmetic/scriptlet injection as our own CEF-side feature.

## 2. chromiumoxide (Apache-2.0) vs rustenium (MIT)

**[src] chromiumoxide** is a CDP client that can attach to an existing
endpoint: `Browser::connect(url)` (`src/browser/mod.rs:80`),
`connect_with_config` (:87), `launch` (:154); `BrowserConfig::builder()`
(`src/browser/config.rs:128`) with `.port()` (:208), `.arg()` (:283),
`.with_head()` (:176), `.no_sandbox()` (:171), `.user_data_dir()` (:233).
`Page` API (`src/page.rs`): `goto` (:364), `content` (:1332), `evaluate`
(:1142), `screenshot` (:681), `pdf` (:723), `find_element` (:497),
`wait_for_navigation` (:356). Async/tokio, typed per-domain handlers in
`src/handler/*`.

**[doc] The CEF hook exists:** `docs/general_usage.md:549` -
`remote_debugging_port` "Set to a value between 1024 and 65535 to enable
remote debugging... CEF can be remotely debugged from any CEF or Chrome
browser window" (also the `--remote-debugging-port` switch). So chromiumoxide
can drive *our* browser with no handler changes:
`Browser::connect("http://127.0.0.1:9222")`. That makes it the right choice
for (a) an in-app DevTools host and (b) E2E tests asserting real page state.

**Caveat verifiable today:** DevTools UI needs `devtools_resources.pak`;
`general_usage.md:547` says `resources_dir_path` must point at
`cef.pak`/`devtools_resources.pak`, and our build ships neither (`Cargo.toml`
has no resources feature; `cef`'s `resources` feature is disabled by
`default-features = false`). A DevTools window would 404 until fixed. CEF's
CDP is Chromium's: `Page.captureScreenshot`/`Runtime.evaluate` are fine, but
`Target`/`Browser` semantics differ (one browser per tab, no browser-context
model) - **[inf]** some chromiumoxide `Target` helpers will not map cleanly.

**[src] rustenium** is a WebDriver/BiDi library, not an attach-to-any-CDP
client: workspace members `rustenium, rustenium-core,
rustenium-cdp-definitions, rustenium-bidi-definitions, rustenium-macros,
rustenium-generator`; `rustenium/src/lib.rs` quick-start builds
`ChromeConfig{ driver_executable_path: "chromedriver" }` and
`ChromeBrowser::new(config)`. `rustenium-core` has `transport.rs`,
`session.rs`, `connection.rs`, `network/{cdp,bidi}.rs`. Useful to *read*:
`input/human_mouse.rs` + `trajectory.rs` (Bezier mouse paths),
`input/cdp/keymap.rs` (23 KB key mapping), `conduit/cdp/target_manager.rs`,
`downloader.rs`. Not usable against CEF without a chromedriver that speaks to
CEF - **[unverified]** whether any CEF-compatible driver exists.

**thirtyfour / rust-headless-chrome:** not cloned - **[unverified]**; both are
WebDriver-based (driver binary required) and share rustenium's limitation,
unlike chromiumoxide's `connect()`.

**Recommendation:** chromiumoxide as a dev-only dependency behind a feature
flag (`devtools`/`e2e`), with `remote_debugging_port` set only when that flag
is on (an open CDP port is full control of the browser). Skip
rustenium/thirtyfour for CEF. (An MCP/agent bridge was considered and
removed 2026-12-19 at the owner's direction: the browser is built for
humans, not AI agents, and no such product surface is planned.)

## 3. downloadcraft-engine (MIT)

**[src] `crates/downloadcraft-engine`** - v0.1.0, `license = "MIT"`,
"Multi-connection HTTP download engine with dynamic segmentation (work
stealing), crash-safe resume and link refresh". **Not on crates.io** (API
404), so it must be vendored as a path/git dependency. Deps: tokio
(rt/fs/time/sync), reqwest 0.12 (stream), serde, flate2; on Windows
`windows-sys` with `Win32_System_Ioctl` (sparse/preallocation).

**[src] Public API (`src/lib.rs`):** `Config{connections, min_split,
max_request, stall_timeout, max_retries, journal_interval, durable,
slow_restart_after, slow_ratio, reject_html, write_buffer, size_identity,
ignore_modified}`; `Job{url, dest, size_hint, ranges_hint, resume_key,
work_dir, mirrors}` with builders (:166-188); `Control{pause,resume,cancel}`
(:204-224); `Progress{downloaded,total,resumable,connections,segments}`;
`Outcome{path,size,final_url,content_type,filename,resumed,peak_connections,
url_refreshed,detected}`; `Event::{Resumed,Connecting,RangesUnsupported,...}`
(:305); entry point `Engine::download(job, progress, control)` (:558).

**[src] Internals:** `src/segments.rs` - segmentation with work stealing
(`whole/even/from_remaining` :80-102, `claim` :224, `take` :320,
`mark_written` :332, `journal_ranges` :213). `src/journal.rs` -
`<file>.dcdata` data file + `<file>.dcjournal` JSON listing *remaining*
`[from,to)` ranges plus `etag`/`last_modified`, written atomically (temp +
rename) after flush every `journal_interval`, so a crash loses seconds.
`src/limiter.rs` `RateLimiter`; `src/sniff.rs` content sniffing; `src/zip.rs`
extraction.

**[src] The blocker for CEF integration:** `include/cef_download_item.h`
exposes only metadata - `GetUrl`, `GetOriginalUrl`, `GetFullPath`,
`GetReceivedBytes`, `GetTotalBytes`, `IsPaused`, `IsCanceled`, `IsInterrupted`,
`GetSuggestedFileName`, `GetMimeType`. There is **no byte stream and no "hand
me the response body" callback**. Chromium writes the file itself after
`on_before_download` conts a path (`cef.rs:773-812`). Adopting downloadcraft
therefore means: detect a Tessera-managed download in
`can_download`/`on_before_download`, cancel CEF's copy, and re-fetch with our
own HTTP client carrying cookies (`CefCookieManager`), UA and referrer.

**Risks:** `blob:`/POST/one-shot/auth-signed URLs cannot be re-fetched (our
probe suite used blob downloads - `docs/prototype/CEF_HANDLER_PROBES.md:332-362`);
duplicate side effects for non-idempotent endpoints; we lose Chromium's
safe-browsing verdicts; two download paths to keep consistent.

**Recommendation:** keep CEF's downloader as default with native pause/resume
(`IsPaused`/`CanResume`); use downloadcraft only for explicitly "accelerated"
large `http(s)` GETs, and copy its journal/segment design for our M4 manager
even if we do not link the crate.

## 4. rusqlite + SQLite for the profile DB

**[src] rusqlite 0.44.0** (`Cargo.toml`): `license = "MIT"`,
`rust-version = "1.89.0"`; features `bundled`, `backup`, `blob`, `cache`
(prepared-statement cache), `functions`, `hooks`, `limits`, `serialize`,
`session`, `trace`, `vtab`, `wal`, `modern_sqlite`, `load_extension`, `codec`.
`src/wal.rs` exposes `Connection::wal_checkpoint_v2` with
`CheckpointMode::{PASSIVE, FULL, RESTART, TRUNCATE}`. Re-exports
`Transaction/TransactionBehavior`, `CachedStatement`, `backup`, `blob`,
`functions`, `hooks`. This is exactly the crate
`docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md` already recommends
(rusqlite 0.44.0 + rusqlite_migration 2.9.0), so no decision reversal.

**Our state:** no database at all. Settings are JSON via `SettingsStore`
(`src/core/settings.rs:141 load`, `:177 save`, `:204` path);
history/bookmarks exist only as shell `InternalPage` variants
(`src/core/mod.rs:25-27,107-108`) with no persistence. `Cargo.toml` has no
`rusqlite`.

**Minimal schema** (superset of docs/13, deduplicating URLs - its draft stores
a URL string per visit):

```sql
PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
PRAGMA busy_timeout=5000;
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);      -- schema_version
CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT DEFAULT '');
CREATE TABLE visits(id INTEGER PRIMARY KEY, url_id INTEGER NOT NULL REFERENCES urls(id),
                    visit_time INTEGER NOT NULL, transition TEXT, origin TEXT);
CREATE INDEX idx_visits_time ON visits(visit_time DESC);
CREATE VIRTUAL TABLE urls_fts USING fts5(url, title, content='urls',
                    content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TABLE bookmark_folders(id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES bookmark_folders(id)
                    ON DELETE CASCADE, name TEXT, position INTEGER, created_at INTEGER, updated_at INTEGER);
CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, folder_id INTEGER REFERENCES bookmark_folders(id)
                    ON DELETE SET NULL, url TEXT NOT NULL, title TEXT, position INTEGER);
CREATE TABLE downloads(id INTEGER PRIMARY KEY, url TEXT, path TEXT, received INTEGER, total INTEGER,
                    state TEXT, started_at INTEGER, finished_at INTEGER);
CREATE TABLE permissions(origin TEXT, kind INTEGER, decision INTEGER, PRIMARY KEY(origin, kind));
```

Migrations: `PRAGMA user_version` or `rusqlite_migration`, each migration in
one transaction, `Connection::backup` (feature `backup`) before migrating,
`PRAGMA quick_check` at startup with rotating backups per docs/13 principle 3.
Search: `SELECT u.url FROM urls_fts f JOIN urls u ON u.id=f.rowid WHERE
urls_fts MATCH ?1 ORDER BY bm25(urls_fts) LIMIT 50` (prefix queries need
`token*`).

**[doc] WAL concurrency** (https://sqlite.org/wal.html): "readers do not
block writers and a writer does not block readers. Reading and writing can
proceed concurrently"; one writer at a time; section 9 is literally
"Sometimes Queries Return SQLITE_BUSY In WAL Mode"; WAL does not work over
network filesystems; checkpointing is required to bound WAL growth. So: **one
writer connection owned by a dedicated storage thread; a second read-only
connection (`PRAGMA query_only=ON`) for UI queries; never open a connection on
the CEF IO thread.** Our adblock/filter code runs on CEF's IO thread -
blocking it stalls every network request - so it must post to the storage
worker through a channel (matching docs/13's concurrency paragraph). Periodic
`wal_checkpoint(PASSIVE)` + `PRAGMA optimize`; avoid long-lived read
transactions that block checkpointing.

**Risks:** bundled SQLite version pinned by the crate; WAL files must live
beside the DB (not a synced folder); two connections means two `busy_timeout`
policies to tune; FTS5 tokenizer choice affects non-Latin search - test the
CJK/Arabic cases docs/13 cares about.

## Not verified

- No benchmarks: adblock memory/throughput on EasyList, downloadcraft
  throughput, FTS5 query latency, SQLite write amplification - all unmeasured.
- `thirtyfour` / `rust-headless-chrome` internals not read.
- CEF CDP domain coverage for chromiumoxide's `Target`/`Browser` helpers not
  tested against a running CEF 158 build.
- Whether any chromedriver-compatible bridge exists for CEF (rustenium path).

## Bottom line

Adopt **adblock-rust** (non-default features, network blocking first,
cosmetic injection written by us); **chromiumoxide** behind a dev feature for
DevTools/tests (needs `remote_debugging_port` + `devtools_resources.pak`);
keep **CEF's downloader** with downloadcraft's journal/segment design as the
reference for our own manager (vendoring only for explicit accelerated GETs);
and **rusqlite 0.44.0 + WAL + one writer thread**, exactly as
`docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md` already specifies.
