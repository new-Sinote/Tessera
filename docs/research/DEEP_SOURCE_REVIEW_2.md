# Deep Source Review 2: Profiling, Passkeys, MCP, Packaging

**Date:** 2026-12-18 · **Author:** `open-source-researcher` (SubQ team),
consolidated by SubQ · **Method:** shallow clones into
`%TEMP%\opencode\research\` (commit SHAs below are clone HEADs). Our repo was
untouched. "Verified" = read in source; "Inference" = judgement; gaps are
**UNVERIFIED**.

## 1. bnema/iced-cef @ `4b3c922` - SKIP (skeleton, not an integration)

**Verified stack:** `Cargo.toml:14-18` - the crate's only dependency is
optional `mockall` (tests). No `cef`, `iced`, `wgpu` or `glow` dependencies at
all. `src/lib.rs` exports only `domain` + `application` modules. `README.md:13`
is blunt: *"Adapters for CEF runtime, input mapping, and rendering are in
progress"*; roadmap items 1-3 (`:30-32`) are exactly the missing pieces. The
stated target is "Linux Wayland ... for accelerated OSR work" (`:18`).

**Traced "texture path" (Verified):** there is none - only ports.
`src/domain/ports.rs`: `BrowserPort::{resize(w,h,scale),
dispatch_input(BrowserInputEvent)}` (`:7-12`), `FrameSourcePort::pull_latest()
-> Option<FrameEnvelope>` (`:17-18`), `RenderPort::present(FrameEnvelope) ->
PresentedFrame` (`:22-23`), plus `TelemetryPort`. Services live in
`src/application/{session_service,frame_service}.rs`, exercised by mockall
tests. No CEF paint callback or shared-texture type was found.

**Reuse/adapt:** only the port-trait decomposition (Browser/FrameSource/
Render) is a clean sketch - worth 10 minutes. **egui_glow mapping
(Inference):** glow cannot import wgpu/CEF shared textures, so even a finished
iced-cef would not transfer; we would need the CPU-upload paint path
(`OnPaint` -> `egui::TexturedMesh`/texture) regardless. MIT, no license
barrier, no code value. **Recommendation: skip.**

**Correction to the earlier shortlist:** this project was ranked #1 on the
promise of zero-copy texture sharing; the source shows no implementation.

## 2. EmbarkStudios/puffin @ `65e2bfe` - ADOPT for profiling

**Verified stack:** workspace with `puffin/`, `puffin_egui/`, `puffin_viewer/`,
`puffin_http/`; dual Apache-2.0/MIT.

**Traced feature - egui integration (Verified):** `puffin_egui/src/lib.rs:44`
`show_viewport_if_enabled(ui: &egui::Ui)` gates on `puffin::are_scopes_on()`;
`GlobalProfilerUi` (`:105`) exposes `window(ctx)`/`ui(ui)` (`:118-127`) - a
drop-in debug window, no custom viewer needed. Core API:
`puffin::profile_scope!("name")` (`puffin/src/lib.rs:374`), `set_scopes_on`
(`:54`), `GlobalProfiler::new_frame()`
(`puffin/src/global_profiler.rs:16,59`) as the per-frame boundary. The exact
end-of-frame call sequence is **UNVERIFIED** beyond `new_frame`'s existence -
confirm against `puffin/examples` before coding.

**What we write (Inference):** in our egui `App::update`, wrap (a) the whole
frame, (b) the CEF message-pump drain and (c) texture upload with
`profile_scope!`; call `puffin_egui::profiler_ui(ui)` behind a debug toggle;
disable with `set_scopes_on(false)` in release (macros are no-ops when off -
Verified by the `are_scopes_on` gate at `puffin_egui/src/lib.rs:45`).
**Recommendation: adopt** as a dev-dependency, feature-gated.

## 3. passkey-rs @ `d619c62` + keyring-rs @ `6725f25` + windows-native-keyring-store @ `10ef383` - PROTOTYPE

**Verified stack:** passkey-rs workspace (`passkey-authenticator`, `-client`,
`-crypto`, `-transports`, `-types`); dual Apache-2.0/MIT files present.
keyring-rs is feature-gated (`v1` or `cli`, `src/lib.rs:32-38`); its own docs
warn app authors to link `keyring-core` + a specific store instead (`:17-27`).

**Traced feature - authenticator -> store (Verified):**
- `passkey-authenticator/src/authenticator.rs:95,134` -
  `Authenticator<S,U,C>::new(aaguid, store, user_validation, crypto)`;
  algorithm selection `choose_algorithm(:223)`, `set_algorithms(:178)`; CTAP2
  operations split into `authenticator/{make_credential,get_assertion,
  get_info}.rs` (exact signatures **UNVERIFIED**).
- Storage contract `credential_store.rs:50-79`: async `CredentialStore` trait
  - `find_credentials(ids, rp_id, user_handle)`, `save_credential(cred, user,
  rp, options)`, `update_credential`, `get_info`. Ships only an in-memory
  `MemoryStore` (`:84`) for tests.
- Vault API: `keyring-rs/src/v1.rs:48` `Entry::new(service, username)`, `:75`
  `set_password`, `:89` `get_password`, `:103` `delete_credential`. Windows
  backend `windows-native-keyring-store/src/utils.rs:283,368` calls raw
  `CredWriteW`/`CredReadW` (`CredDeleteW:297`), wrapped by
  `store.rs:97 impl CredentialStoreApi for Store` and `cred.rs:82-126`
  (`set_password/set_secret/get_password/get_secret`).

**CEF handoff (Inference):** CEF `WebAuthn` override -> translate
`CefBrowser`/authenticator-selection request into passkey-rs
`make_credential`/`get_assertion` -> persist via a `CredentialStore` impl
backed by keyring `Entry` (service = our app id, username = credential id
hex). Private-key material then lives in Windows Credential Manager, never in
our SQLite. **Recommendation: prototype** the store-backed authenticator
behind our WebAuthn handler; budget for the CTAP2 <-> CEF translation, which
nobody here has written.

## 4. native-devtools-mcp @ `cf346e0` - STUDY (mirror the bridge, not the tools)

**Verified stack:** Rust bin crate on `rmcp 3.4` (`Cargo.toml:24`, features
`server, transport-io, macros`), tokio; modules
`src/{server,tools,cdp,windows,macos,android,cli,app_protocol}`. The `cdp`
feature (default-on, `:15,20`) pulls optional `chromiumoxide 0.9` (`:58`).

**Traced feature - transport and tools (Verified):** `src/main.rs:58` -
`server.serve(rmcp::transport::stdio())`, logs forced to stderr (`:38-41`)
because stdout is the protocol channel; CLI subcommands pre-empt server start
(`:22`). Tool surface in `src/tools/` (19 files): accessibility-tree ops
(`ax_snapshot`, `ax_click`, `ax_set_value`, `ax_select`), `navigation`,
`screenshot` (+ caches), `find_image` (SIMD/rayon features), `input`,
`probe_app`. Exact registered tool names/annotations in the ~2000-line
`src/server.rs`: **UNVERIFIED**.

**Security model (Verified + gap):** stdio-only transport means the trust
boundary is "whoever can spawn the process" - no HTTP listener, no token auth
seen in `main.rs`. A `SECURITY_AUDIT.md` exists at repo root (contents
**UNVERIFIED**).

**Mirror for us (Inference):** copy the *shape* - rmcp stdio server, stderr
logging, chromiumoxide under a `cdp` feature - but target our CEF browser's
CDP endpoint instead of OS accessibility APIs; add an explicit opt-in flag
(our server can drive logins/payments; theirs mostly reads UI trees). MIT.
**Recommendation: study/prototype** - a small spike exposing CEF CDP as MCP
tools.

## 5. cargo-packager @ `71df42d` + msixbundle-rs @ `a7acd94` - PROTOTYPE both

**Verified stack:** cargo-packager is a Rust workspace, "executable packager,
bundler and updater" (`README.md:5-6`), with its own updater crate
(`crates/updater/`). msixbundle-rs is MIT (`README.md:102`), a library + CLI
wrapping Windows SDK tools.

**Traced flows (Verified):**
- cargo-packager formats: `crates/utils/src/lib.rs:23` `enum PackageFormat`;
  Windows = **`Wix`, `Nsis`** only (`:92-103`) - **no MSIX format in
  cargo-packager**. Updater tests cover `Nsis`/`Wix` update formats
  (`crates/updater/tests/update.rs:64-89`). CLI flags/config schema:
  **UNVERIFIED**.
- msixbundle-rs flow (`README.md:86-94`): parse `AppxManifest.xml` -> optional
  `makepri.exe` resources.pri -> `MakeAppx.exe` per-arch `.msix` ->
  `bundlemap.txt` -> `.msixbundle` -> `signtool.exe` PFX signing with
  RFC3161/Authenticode timestamping -> WACK validation. CLI (`:46-52`):
  `msixbundle-cli --out-dir ./output --dir-x64 ./build/x64/AppxContent
  --dir-arm64 ... --pfx ./signing.pfx --pfx-password (~secret)`. Library:
  `locate_sdk_tools()`, `read_manifest_info()`, `pack_arch(...)` (`:64-67`).
  Requires Windows + SDK 10 (`:30-35`).

**Adaptation for CEF + exe (Inference):** stage a layout dir =
`{app.exe, *.dll (CEF runtime), resources/...}` -> cargo-packager NSIS/WiX for
a classic installer plus its updater for deltas; *or* feed the same layout as
the MSIX content dir -> `pack_arch` + signtool for Store/enterprise. Choose
MSIX vs NSIS by distribution channel, not tooling. **Recommendation:
prototype** the NSIS path first (simpler for a CEF folder), MSIX when Store
distribution is required.
