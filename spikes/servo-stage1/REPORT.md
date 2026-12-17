# Stage 1 Servo Spike Report

Date: 2026-12-17 (build/test machine local time, UTC+04:00)
Scope: isolated Stage 1 spike only, in `spikes/servo-stage1/`. The existing
`prototype/tessera-browser/` and all existing docs were left unchanged.

## Verdict

Servo 0.9.0 can host a local HTML page in a plain `winit` 0.30 window and
handle real OS mouse clicks, keyboard typing, wheel scrolling, window resizing
and a clean WM_CLOSE exit on this Windows 11 machine. All eight scripted
checks passed in the final run, followed by a clean exit code 0.

This was tested with one local `file://` page at 100% scale in a single
process. It is not yet a browser shell: navigation, tabs, network isolation,
HiDPI, full keyboard/IME coverage and accessibility were not tested.

## Version and API research (done before coding)

- `servo` latest on crates.io: **0.9.0** (published 2026-12-11; confirmed via
  crates.io API, `cargo search`/`cargo info`, and GitHub `v0.9.0` release/tag).
- Embedding docs (`book.servo.org`) describe embedding as maturing and point
  at `servoshell`, `tauri-runtime-verso`, and `servo-gtk`. The 0.9.0 crate
  ships `examples/winit_minimal.rs`, which was used as the API baseline.
- API surface used: `ServoBuilder`, `EventLoopWaker`, `WebViewBuilder`,
  `WindowRenderingContext`, `RenderingContext` paint/present/resize, and
  `WebView::notify_input_event` with `InputEvent::{MouseMove, MouseButton,
  Wheel, Keyboard, Ime}`.
- `servoshell`'s `headed_window.rs` and `keyutils.rs` from the `v0.9.0` tag
  were read for wheel scaling (76 px per line) and winit-to-Servo input
  mapping.
- Locked versions used in the build: `servo 0.9.0`, `servo-embedder-traits
  0.9.0`, `winit 0.30.13`, `keyboard-types 0.8.3`, `euclid 0.22.14`,
  `url 2.5.9`, `rustls 0.23.49`, `mozjs_sys 153.8.0-0`.

## What was built

- `Cargo.toml` / `Cargo.lock`: binary crate `servo-stage1-spike` with
  `servo = "=0.9.0"`, `winit = "0.30.13"`, `euclid`, `url`, `rustls`.
- `src/main.rs`: `#![forbid(unsafe_code)]`; one `winit` window, one Servo
  `WebView`, `WindowRenderingContext` OpenGL surface, event-loop waker,
  winit-to-Servo mouse/wheel/keyboard/IME event forwarding, resize and focus
  forwarding, paint/present on `RedrawRequested`, and window title mirroring
  of the page title. No `unwrap`/`expect` on runtime paths.
- `test-page.html`: local-only page with CSS, JS, a click counter, a text
  input, 3200 px of scrollable content, a viewport readout, and
  `document.title` mirroring `clicks`, `typed`, `scrollY`, and viewport size.
- `scripts/interact.ps1`: PowerShell 5.1 harness using Win32 P/Invoke
  (`SetCursorPos`, `mouse_event`, `keybd_event`, `MoveWindow`,
  `GetWindowText`, `GetClientRect`, etc.) to focus the window, send real OS
  input, verify the title state after each action, capture client-area
  screenshots, sample memory from `Win32_Process`, and verify WM_CLOSE exit.
- `evidence/`: screenshots, `interaction-results.json`, `stderr.log`,
  `stdout.log`.

## Build environment

- OS: Microsoft Windows 11 Pro.
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, stable
  `x86_64-pc-windows-msvc`.
- MSVC BuildTools 14.44.35207 and Windows SDK 10.0.26100 present.
- No system LLVM/libclang, CMake or NASM was found. An attempt to download a
  portable LLVM archive into the ignored `.tools/` folder failed because the
  environment's `HTTPS_PROXY` (`127.0.0.1:41987`) rejected the release-asset
  connection; the partial download was deleted. It was not needed: the
  `mozjs_sys` build script used the prebuilt SpiderMonkey archive and the
  build succeeded.
- No global tools, PATH entries, or configuration were changed.

## Commands run and results

### Verification gate (from `spikes/servo-stage1/`)

| Command | Result |
| --- | --- |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` | exit 0, 5 passed, 0 failed (279.99 s / 4m 39s compile+run) |

Unit tests cover mouse-button mapping, modifier mapping, key/code mapping,
line-delta-to-pixel wheel conversion, and pixel-delta wheel pass-through.

### Release build

| Attempt | Command | Result | Time |
| --- | --- | --- | --- |
| 1 | `cargo build --release` | exit 101 | 483.12 s |
| 2 | `cargo build --release` after seeding the cached archive | exit 0 | 524.87 s |

Attempt 1 failure:

```
warning: mozjs_sys@153.8.0-0: Failed to link pre-built archive by entity not found. Building from source instead.
error: failed to run custom build command for `mozjs_sys v153.8.0-0`
...
thread 'main' panicked at ...mozjs_sys-153.8.0-0\build.rs:754:5:
  MozTools or MozillaBuild not found!
```

The `mozjs_sys` build script runs `curl` itself. The archive had already
downloaded successfully (90,836,001 bytes, reported download time 5293 ms)
during the earlier `cargo check` into
`target/debug/build/mozjs_sys/b4c5ca3686f085fb/out/libmozjs-x86_64-pc-windows-msvc.tar.gz`.
For attempt 2 that exact cached file was copied to
`.tools/mozjs/` (ignored) and into the release build-script `OUT_DIR`
(`target/release/build/mozjs_sys/c7c0a40f4b9731ef/out/`). The build script
then found the archive, skipped the curl download, and completed.

- Total release compilation wall time across both invocations: **1,007.99 s
  (~16m 48s)**.
- Cargo's own summary for the successful invocation: `Finished 'release'
  profile [optimized] target(s) in 8m 44s`.
- Final binary: `target/release/servo-stage1-spike.exe`, 117,075,968 bytes
  (111.65 MiB), SHA-256
  `E6E6F2F4489EE9EE1EAD1E2A8F0A96142BA630CABD925A7558684119D2135940`.
- Adding the `#[cfg(test)]` tests changed `main.rs`; an incremental
  `cargo build --release` afterwards took 10.14 s and rebuilt the same-size
  binary above.

### Runtime interaction test

Command (from `spikes/servo-stage1/`):

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\interact.ps1
```

Final run result: **script exit 0**, 8/8 steps passed, clean exit code 0.
Window was explicitly brought to the foreground and verified with
`GetForegroundWindow` before input (the first attempt with redirected stdio
started behind the terminal and failed clicks/typing until focus was forced).

| Step | Expected | Actual | Screenshot |
| --- | --- | --- | --- |
| window brought to foreground | foreground=True | foreground=True | - |
| local page loaded and painted | `clicks=0 typed=- scroll=0 size=<w>x<h>` | `stage1 clicks=0 typed=- scroll=0 size=1000x700` | `evidence/01-loaded.png` |
| initial memory sample | process tree readable | working_set=191.98 MB private=285.49 MB processes=1 | - |
| mouse click on button | `clicks=1` | `stage1 clicks=1 typed=- scroll=0 size=1000x700` | `evidence/02-after-click.png` |
| keyboard typing in text input | `typed=tessera` | `stage1 clicks=1 typed=tessera scroll=0 size=1000x700` | `evidence/03-after-typing.png` |
| mouse wheel scrolling | `scroll > 0` | `stage1 clicks=1 typed=tessera scroll=456 size=1000x700` | `evidence/04-after-scroll.png` |
| window resize updates viewport | `size=820x570` (initial 1000x700) | `stage1 clicks=1 typed=tessera scroll=456 size=820x570` | `evidence/05-after-resize.png` |
| final memory sample | process tree readable | working_set=194.95 MB private=280.85 MB processes=1 | - |
| WM_CLOSE exit | clean exit code 0 | clean exit code 0 | - |

Screenshots were visually checked: the button label changes to `Click target
(1)`, the HUD updates, `tessera` appears in the input with focus outline,
marker 02 is visible after scrolling, and the layout reflows at 820x570.

Input was real OS-level input: cursor moved and clicked with `mouse_event`,
text typed with `keybd_event` (`tessera`), six wheel notches of -120 sent
with `mouse_event`, then `MoveWindow` shrank the outer window by 180x130.

### Memory use

Measured from `Win32_Process` for the spike process and its descendants
(final run):

| Phase | Process count | Working set | Private bytes |
| --- | --- | --- | --- |
| loaded, idle (after initial load and ~0.7 s wait) | 1 | 191.98 MB | 285.49 MB |
| after click/typing/scroll/resize (~0.7 s wait) | 1 | 194.95 MB | 280.85 MB |

Only `servo-stage1-spike.exe` was in the process tree. No content process
was spawned; Servo's default config has `multiprocess: false`. An earlier
run of the same build measured a higher post-interaction snapshot
(254.22 MB working set / 336.46 MB private for the app, plus a 14.14 MB
`conhost.exe` created by that launch method), so treat these as one-run
snapshots rather than a peak or benchmark. Build-process peak memory was not
measured.

## What worked

- Rendering a local page with CSS, layout, fonts and JavaScript via Servo
  0.9.0 in a `winit` 0.30 window.
- Title sync from `WebView::page_title` to the native window title, used as
  machine-readable state for every interaction check.
- Real OS mouse click on an HTML button, real OS typing into a focused HTML
  `<input>`, real OS wheel scrolling, and live resize (rendering context and
  page viewport both updated).
- Clean shutdown via native window close (WM_CLOSE) with exit code 0.

## What failed, and limitations

- **Build-script download through the local proxy failed in release.**
  `mozjs_sys`'s internal `curl` failed on the second invocation, causing a
  fallback to a full SpiderMonkey source build that requires MozTools or
  MozillaBuild (not installed). Worked around using the already-downloaded
  prebuilt archive. A fresh machine build therefore depends on either a
  working download of the prebuilt archive or installed MozTools/MozillaBuild.
- **No `libclang`/LLVM found system-wide**, and the portable LLVM download
  attempt failed through the proxy. It turned out not to be needed for this
  build (the prebuilt archive path succeeded without changing global tools),
  but the full source-build path was never exercised.
- **Not tested:** HiDPI / non-100% scale factors, IME composition (the event
  mapping only forwards `Preedit` as Composition update and `Commit`; it was
  not exercised), dead keys, function keys and full keyboard layout coverage
  (only common named keys, letters, digits and punctuation via character
  keys), touch/pen, clipboard, accessibility, gamepad, network pages,
  multi-tab or child webviews.
- **Resize** was tested only once from 1000x700 to 820x570; zero-size/minimize
  and maximize transitions were not asserted by the script.
- **Input automation depends on the window being foreground and the cursor
  being undisturbed.** While the window opened behind the terminal, the
  script reported the failure (clicks stayed 0); moving the physical mouse
  during a run also corrupted synthetic clicks. The final script forces and
  verifies foreground focus first.
- No performance, frame-rate, PDF/media, or long-running leak testing was
  done.

## Files added (all under `spikes/servo-stage1/`)

- `Cargo.toml`, `Cargo.lock`, `.gitignore`
- `src/main.rs`
- `test-page.html`
- `scripts/interact.ps1`
- `evidence/01-loaded.png` ... `evidence/05-after-resize.png`
- `evidence/interaction-results.json`
- `REPORT.md` (this file)

Ignored local build artifacts: `.tools/` (contains the cached mozjs archive
copy), `target/`, and root build logs. The repo-level `.gitignore` also
ignores `*.log`, so `evidence/stdout.log` and `evidence/stderr.log` remain
local-only files and are not committed.
