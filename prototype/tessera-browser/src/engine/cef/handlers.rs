use std::sync::{Arc, Mutex, OnceLock};

use cef::rc::Rc;
use cef::{
    post_task, wrap_app, wrap_audio_handler, wrap_browser_process_handler, wrap_client,
    wrap_context_menu_handler, wrap_dialog_handler, wrap_display_handler,
    wrap_download_image_callback, wrap_drag_handler, wrap_find_handler, wrap_focus_handler,
    wrap_keyboard_handler, wrap_load_handler, wrap_print_handler, AlphaType, App, AudioHandler,
    AudioParameters, Browser, BrowserProcessHandler, CefString, CefStringList, Client, ColorType,
    CommandLine, ContextMenuHandler, ContextMenuParams, DialogHandler, DisplayHandler,
    DownloadHandler, DownloadImageCallback, DragData, DragHandler, DragOperationsMask, Errorcode,
    EventFlags, FileDialogCallback, FileDialogMode, FindHandler, FocusHandler, Frame, Image,
    ImplApp, ImplAudioHandler, ImplBinaryValue, ImplBrowser, ImplBrowserHost,
    ImplBrowserProcessHandler, ImplClient, ImplCommandLine, ImplContextMenuHandler,
    ImplContextMenuParams, ImplDialogHandler, ImplDisplayHandler, ImplDownloadImageCallback,
    ImplDragData, ImplDragHandler, ImplFindHandler, ImplFocusHandler, ImplFrame, ImplImage,
    ImplKeyboardHandler, ImplLoadHandler, ImplMediaAccessCallback, ImplMenuModel, ImplPrintHandler,
    ImplRunContextMenuCallback, ImplSchemeRegistrar, JsdialogHandler, KeyEvent, KeyEventType,
    KeyboardHandler, LifeSpanHandler, LoadHandler, MenuModel, PermissionHandler, PrintHandler,
    Rect, RenderProcessHandler, RequestHandler, RunContextMenuCallback, SchemeOptions,
    SchemeRegistrar, ThreadId, TransitionType, WrapApp, WrapAudioHandler,
    WrapBrowserProcessHandler, WrapClient, WrapContextMenuHandler, WrapDialogHandler,
    WrapDisplayHandler, WrapDownloadImageCallback, WrapDragHandler, WrapFindHandler,
    WrapFocusHandler, WrapKeyboardHandler, WrapLoadHandler, WrapPrintHandler,
};

use crate::engine::cef_state::CefState;
use crate::engine::{ContextMenuEvent, ShellShortcut};

use super::context_menu::{begin_context_menu, context_probe_enabled, userfree_to_string};
use super::dialogs::{dialog_probe_enabled, CefJsDialogHandler};
use super::downloads::CefDownloadHandler;
use super::lifespan::CefLifeSpanHandler;
use super::network::{
    adblock_enabled, block_fingerprinting_enabled, cosmetic_css_injection_script,
    cosmetic_injection_allowed, cosmetic_stylesheet, FINGERPRINT_REDUCTION_SCRIPT,
};
use super::permission::{refresh_tab_suspension, CefPermissionHandler, PermissionCallback};
use super::request::{tab_url_matches, CefRequestHandler};
use super::{
    classify_load_error, favicon_url_admissible, icon_png_within_cap, lock_state, SharedState,
    UiWaker, BROWSERS, WELCOME_TAB_ID,
};

/// CRC-32 (IEEE) for PNG chunks, table-free. `png` encodes one
/// favicon; chunk count is tiny so speed is irrelevant.
fn png_crc(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    crc ^ 0xffff_ffff
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_data = Vec::with_capacity(4 + data.len());
    crc_data.extend_from_slice(kind);
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&png_crc(&crc_data).to_be_bytes());
}

/// Encode RGBA8888 pixels as a PNG (stored/uncompressed DEFLATE
/// blocks in zlib framing: valid PNG, no compression dependency for
/// a <=64px icon). Returns `None` for empty/oversized dimensions.
pub(crate) fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > 256 || height > 256 {
        return None;
    }
    let row_len = (width as usize).checked_mul(4)?;
    if rgba.len() != row_len.checked_mul(height as usize)? {
        return None;
    }
    // Raw scanlines: filter byte 0 per row.
    let mut raw = Vec::with_capacity((row_len + 1) * (height as usize));
    for row in rgba.chunks(row_len) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    // zlib: header 0x78 0x01 (no/lowest compression), stored blocks
    // (<= 65535 bytes each), Adler-32 trailer.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.extend([0x78, 0x01]);
    let mut offset = 0usize;
    loop {
        let take = (raw.len() - offset).min(65535);
        let last = offset + take >= raw.len();
        zlib.push(u8::from(last));
        let len = take as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + take]);
        offset += take;
        if last {
            break;
        }
    }
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = Vec::with_capacity(zlib.len() + 57);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]); // 8-bit RGBA, deflate, filter, no interlace
    png_chunk(&mut png, b"IHDR", &ihdr);
    png_chunk(&mut png, b"IDAT", &zlib);
    png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

/// PNG bytes for a downloaded favicon `Image` (Task 5 fallback):
/// prefers CEF `as_png`, then `as_bitmap` (RGBA, possibly
/// post-multiplied alpha) re-encoded. Returns `None` when neither
/// yields usable pixels.
/// Keep only the bytes a CEF binary read actually returned: the
/// buffer is sized from `size()` up front, so a short read would
/// otherwise leave trailing zeroes masquerading as image data
/// (Task 9 carried minor). A read count past the buffer is clamped.
fn truncate_to_read(mut bytes: Vec<u8>, read: usize) -> Vec<u8> {
    bytes.truncate(read.min(bytes.len()));
    bytes
}

fn favicon_png_bytes(image: &mut Image, probe: bool, host: &str) -> Option<Vec<u8>> {
    let (mut actual, mut pw, mut ph) = (0.0f32, 0i32, 0i32);
    let _ = image.representation_info(1.0, Some(&mut actual), Some(&mut pw), Some(&mut ph));
    let mut scales = vec![1.0f32, actual];
    scales.extend([2.0, 1.5, 3.0]);
    scales.retain(|scale| *scale > 0.0);
    scales.dedup();
    for scale in &scales {
        if let Some(binary) = image.as_png(*scale, 1, None, None) {
            // The safe wrapper passes NULL for an empty Vec, so size
            // the buffer from `size()` before reading (live-probed:
            // empty-Vec reads returned 0).
            let mut bytes = vec![0u8; binary.size()];
            let read = binary.data(Some(&mut bytes), 0);
            if read != 0 {
                let bytes = truncate_to_read(bytes, read);
                if icon_png_within_cap(&bytes) {
                    return Some(bytes);
                }
            }
        }
    }
    // Bitmap fallback (live-probed: as_png returned None at every
    // scale for the HN icon despite a valid representation).
    for scale in &scales {
        let (mut ow, mut oh) = (0i32, 0i32);
        let Some(binary) = image.as_bitmap(
            *scale,
            ColorType::RGBA_8888,
            AlphaType::POSTMULTIPLIED,
            Some(&mut ow),
            Some(&mut oh),
        ) else {
            continue;
        };
        let mut rgba = vec![0u8; binary.size()];
        let read = binary.data(Some(&mut rgba), 0);
        if probe {
            eprintln!(
                "SCHEME_PROBE welcome favicon bitmap host={host} scale={scale} read={read} ow={ow} oh={oh} len={}",
                rgba.len()
            );
        }
        if read == 0 || ow <= 0 || oh <= 0 {
            continue;
        }
        let mut rgba = truncate_to_read(rgba, read);
        // Post-multiplied -> straight alpha (guard zero alpha).
        let mut at = 0usize;
        while at + 4 <= rgba.len() {
            let (r, g, b, a) = (rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]);
            if a == 0 {
                rgba[at..at + 4].copy_from_slice(&[0, 0, 0, 0]);
            } else if a != 255 {
                let un = |c: u8| -> u8 {
                    ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                };
                rgba[at] = un(r);
                rgba[at + 1] = un(g);
                rgba[at + 2] = un(b);
            }
            at += 4;
        }
        let Some(png) = encode_png_rgba(ow as u32, oh as u32, &rgba) else {
            continue;
        };
        if icon_png_within_cap(&png) {
            return Some(png);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{encode_png_rgba, png_crc, truncate_to_read};

    #[test]
    fn truncate_to_read_keeps_only_returned_count() {
        // Task 9 carried minor: a CEF binary read may return fewer
        // bytes than the sized buffer; trailing zeroes are not data.
        assert_eq!(truncate_to_read(vec![1, 2, 3, 0, 0], 3), vec![1, 2, 3]);
        assert_eq!(truncate_to_read(vec![1, 2], 99), vec![1, 2]);
        assert!(truncate_to_read(vec![1, 2], 0).is_empty());
    }

    #[test]
    fn png_encoder_emits_valid_signature_and_chunks() {
        // 2x1 RGBA: red opaque, transparent.
        let rgba = [255u8, 0, 0, 255, 0, 0, 0, 0];
        let png = encode_png_rgba(2, 1, &rgba).expect("encodes");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // Walk chunks: CRC must match, IDAT present, ends with IEND.
        let mut at = 8usize;
        let mut saw_idat = false;
        loop {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().expect("len")) as usize;
            let kind = &png[at + 4..at + 8];
            let data = &png[at + 8..at + 8 + len];
            let crc = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().expect("crc"));
            let mut crc_data = kind.to_vec();
            crc_data.extend_from_slice(data);
            assert_eq!(crc, png_crc(&crc_data), "chunk {kind:?} crc");
            if kind == b"IHDR" {
                assert_eq!(data.len(), 13);
                assert_eq!(&data[8..13], &[8, 6, 0, 0, 0]);
            }
            if kind == b"IDAT" {
                saw_idat = true;
                // zlib stored framing over one raw row (9 bytes).
                assert_eq!(&data[..2], &[0x78, 0x01]);
                assert!(data.contains(&255u8), "pixel bytes present");
            }
            at += 12 + len;
            if kind == b"IEND" {
                break;
            }
        }
        assert!(saw_idat);
        assert_eq!(at, png.len(), "walk consumed the whole file");
        // Guards: zero/oversized dims and length mismatch refuse.
        assert_eq!(encode_png_rgba(0, 1, &[]), None);
        assert_eq!(encode_png_rgba(300, 1, &[0u8; 1200]), None);
        assert_eq!(encode_png_rgba(2, 1, &[0u8; 4]), None);
    }
}

// File chooser policy (probed): CEF's default implementation shows the
// native Windows picker, selection and cancel both behaved correctly in
// live testing, and a custom picker would be strictly worse. The
// handler therefore explicitly returns 0 (use default) — an accepted
// default, logged behind `TESSERA_DIALOG_PROBE`, not an unwired gap.
wrap_dialog_handler! {
    pub(super) struct CefDialogHandler {
        tab_id: u64,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            _callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE file_dialog tab={} mode={:?} title={} default_path={} filters_present={}",
                    self.tab_id,
                    mode,
                    title.map(CefString::to_string).unwrap_or_default(),
                    default_file_path
                        .map(CefString::to_string)
                        .unwrap_or_default(),
                    accept_filters.is_some(),
                );
            }
            0
        }
    }
}

wrap_find_handler! {
    pub(super) struct CefFindHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            {
                let mut state = lock_state(&self.shared);
                state.find_count = count;
                state.find_active_ordinal = active_match_ordinal;
            }
            self.waker.engine_wake();
        }
    }
}

wrap_print_handler! {
    pub(super) struct CefPrintHandler {
    }

    impl PrintHandler {
        // All defaults. The pinned header scopes this handler to
        // Linux; on Windows Alloy the print dialog/job flow bypasses
        // it entirely (live-verified: native dialog appears). Kept
        // minimal so no custom dialog behavior can interfere.
    }
}

wrap_audio_handler! {
    pub(super) struct CefAudioHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl AudioHandler {
        fn on_audio_stream_started(
            &self,
            _browser: Option<&mut Browser>,
            _audio_parameters: Option<&AudioParameters>,
            _channels: ::std::os::raw::c_int,
        ) {
            let mut state = lock_state(&self.shared);
            if !state.audible {
                state.audible = true;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_audio_stream_stopped(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            if state.audible {
                state.audible = false;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_download_image_callback! {
    pub(super) struct CefFaviconCallback {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        expected_url: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            http_status_code: ::std::os::raw::c_int,
            image: Option<&mut Image>,
        ) {
            if http_status_code != 200 {
                // Allow a later retry for this URL (rust-review).
                lock_state(&self.shared).icon_url = None;
                return;
            }
            let Some(image) = image else {
                return;
            };
            let Some(binary) = image.as_png(1.0, 1, None, None) else {
                return;
            };
            // Size first: the wrapper passes NULL for an empty Vec.
            let mut bytes = vec![0u8; binary.size()];
            let read = binary.data(Some(&mut bytes), 0);
            if read == 0 {
                return;
            }
            let bytes = truncate_to_read(bytes, read);
            if bytes.is_empty() {
                return;
            }
            if !icon_png_within_cap(&bytes) {
                return;
            }
            let mut state = lock_state(&self.shared);
            // Drop stale callbacks: only store when the page URL the
            // download was requested for still matches the tab.
            if state.icon_url.as_deref() != Some(self.expected_url.as_str()) {
                return;
            }
            if state.icon_png.as_deref() != Some(bytes.as_slice()) {
                state.icon_png = Some(bytes);
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

// Welcome Essentials favicon arrival (Task 5): cache the PNG for
// the scheme route, then push-notify the welcome page so the
// letter tile swaps to the real icon. Runs on CEF's UI thread
// (same callback contract as `CefFaviconCallback`).
wrap_download_image_callback! {
    pub(super) struct CefWelcomeFaviconCallback {
        host: String,
        generation: u64,
        state: Arc<CefState>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            http_status_code: ::std::os::raw::c_int,
            image: Option<&mut Image>,
        ) {
            let probe = super::scheme::scheme_probe_enabled();
            if probe {
                eprintln!(
                    "SCHEME_PROBE welcome favicon finished host={} status={http_status_code} has_image={}",
                    self.host,
                    image.is_some()
                );
            }
            let mut cached = false;
            if http_status_code == 200 {
                if let Some(image) = image {
                    if let Some(bytes) = favicon_png_bytes(image, probe, &self.host) {
                        let len = bytes.len();
                        cached = self.state.cache_welcome_favicon(&self.host, bytes);
                        if probe {
                            eprintln!(
                                "SCHEME_PROBE welcome favicon cached host={} len={len} stored={cached}",
                                self.host
                            );
                        }
                    }
                }
            }
            if cached {
                // Only the validated+normalized host may be
                // interpolated (ruling 3); re-validate here so the
                // callback can never script-inject from page input.
                if let Some(script) = super::scheme::welcome_favicon_script(&self.host) {
                    let browser = BROWSERS.with(|browsers| {
                        browsers.borrow().get(&WELCOME_TAB_ID).cloned()
                    });
                    if let Some(frame) =
                        browser.and_then(|browser| browser.main_frame())
                    {
                        let frame_url = userfree_to_string(&frame.url());
                        if crate::core::welcome_action::is_welcome_document_url(
                            &frame_url,
                        ) {
                            frame.execute_java_script(
                                Some(&CefString::from(script.as_str())),
                                None,
                                0,
                            );
                        }
                    }
                }
            }
            self.state
                .finish_welcome_favicon_fetch(&self.host, self.generation);
        }
    }
}

wrap_display_handler! {
    pub(super) struct CefDisplayHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let Some(frame) = frame else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let Some(url) = url else {
                return;
            };
            let text = url.to_string();
            let mut state = lock_state(&self.shared);
            // Ignore the initial blank document if a real navigation is
            // already expected.
            if text == "about:blank"
                && state
                    .expected_url
                    .as_deref()
                    .is_some_and(|expected| expected != "about:blank")
            {
                return;
            }
            if state.current_url.as_deref() != Some(text.as_str()) {
                state.current_url = Some(text);
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_favicon_urlchange(
            &self,
            browser: Option<&mut Browser>,
            icon_urls: Option<&mut CefStringList>,
        ) {
            let Some(browser) = browser else {
                return;
            };
            let Some(list) = icon_urls else {
                return;
            };
            // First admissible URL (http/https/data); unchanged URLs
            // skip the download (SPA churn guard). The safe wrapper
            // only exposes owned iteration, so clone the (small)
            // list and consume the clone.
            let chosen = list
                .clone()
                .into_iter()
                .find(|text| favicon_url_admissible(text));
            let Some(url) = chosen else {
                return;
            };
            {
                let state = lock_state(&self.shared);
                if state.icon_url.as_deref() == Some(url.as_str()) {
                    return;
                }
                // Do NOT latch icon_url yet: if host() is missing or
                // the download fails, a later attempt must retry.
                // The callback clears it on non-200 (below).
            }
            let Some(host) = browser.host() else {
                return;
            };
            {
                let mut state = lock_state(&self.shared);
                state.icon_url = Some(url.clone());
            }
            let mut callback = CefFaviconCallback::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                url.clone(),
            );
            host.download_image(
                Some(&CefString::from(url.as_str())),
                1,
                64,
                0,
                Some(&mut callback),
            );
        }

        fn on_media_access_change(
            &self,
            _browser: Option<&mut Browser>,
            has_video_access: ::std::os::raw::c_int,
            has_audio_access: ::std::os::raw::c_int,
        ) {
            // F15 in-use chips: mirror CEF's capture state into
            // SharedState and wake the shell (toolbar indicators).
            let video = has_video_access != 0;
            let audio = has_audio_access != 0;
            let mut state = lock_state(&self.shared);
            if state.media_video != video || state.media_audio != audio {
                state.media_video = video;
                state.media_audio = audio;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title
                .map(CefString::to_string)
                .filter(|title| !title.trim().is_empty());
            let mut state = lock_state(&self.shared);
            if state.title != title {
                state.title = title;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_load_handler! {
    pub(super) struct CefLoadHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl LoadHandler {
        fn on_load_start(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
            if !is_main {
                return;
            }
            // Extension background/popup browsers: a new main-frame
            // document invalidates the previous document's shim
            // instances (the popup browser is reused across opens).
            if let Some(view) = super::extensions::extension_view_for_tab(self.tab_id) {
                super::extensions::reset_extension_view(&self.state, &self.waker, view);
            }
            // L1 (audit): a new main-frame document invalidates any
            // in-flight favicon download from the previous page.
            {
                let mut state = lock_state(&self.shared);
                state.icon_url = None;
            }
            // A main-frame navigation dismisses pending permission
            // prompts. General prompts get CEF's own dismiss callback,
            // but media prompts have none — without this cleanup their
            // registry entry, shell prompt, and child suspension would
            // orphan on the dead document.
            for (request_id, entry) in self.state.permissions.take_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in self.state.context_menu.take_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
        }
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            // Task 4 ruling 7: the dedicated welcome browser never
            // takes fingerprint/WebRTC load-end script injection —
            // its page is first-party setup UI, not web content.
            // Small gate on the shared handler via the welcome flag.
            let is_welcome = lock_state(&self.shared).welcome;
            // Extension background page finished loading: flush the
            // messages queued while it was starting so popup/API
            // replies can flow.
            if frame.as_ref().is_some_and(|frame| frame.is_main() != 0) {
                if let Some(tessera_extensions::host::ViewId::Background(key)) =
                    super::extensions::extension_view_for_tab(self.tab_id)
                {
                    super::extensions::notify_background_loaded(
                        &self.state,
                        &self.waker,
                        key,
                    );
                }
            }
            // Detected browsers (welcome only): after the welcome
            // main-frame load, push existence-only detection names to
            // the page. Detection runs in the posted UI task, never
            // inline in this handler.
            if is_welcome {
                if let Some(frame) = &frame {
                    let is_main = frame.is_main() != 0;
                    let frame_url = userfree_to_string(&frame.url());
                    if super::scheme::welcome_detected_push_allowed(
                        is_welcome,
                        is_main,
                        &frame_url,
                    ) {
                        let mut task = super::tasks::WelcomeDetectedTask::new();
                        let _ = post_task(ThreadId::UI, Some(&mut task));
                    }
                }
            }
            // F4/B2 (audit): inject the WebRTC UDP restriction at
            // load END (the new document exists) for EVERY frame —
            // subframes own their RTCPeerConnection. CEF offers no
            // per-frame context-created hook in this binding set,
            // so load-end is the reliable point; pages creating
            // RTCPeerConnection before load-end still leak (known
            // residual, documented in CONTEXT).
            if !is_welcome {
                if let Some(frame) = &frame {
                    let page_url = userfree_to_string(&frame.url());
                    let is_private = lock_state(&self.shared).private;
                    let allow_webrtc = !is_private && {
                        let key = crate::core::shields::shields_host_key(&page_url);
                        let guard = crate::engine::cef_state::lock(&self.state.shields);
                        key.and_then(|k| guard.get(&k).copied())
                            .is_some_and(|ov| ov.allow_webrtc)
                    };
                    if !allow_webrtc {
                        frame.execute_java_script(
                            Some(&CefString::from(
                                super::network::WEBRTC_UDP_RESTRICT_SCRIPT,
                            )),
                            None,
                            0,
                        );
                    }
                }
            }
            // R6 fingerprinting reduction (best-effort, main frame):
            // narrow the most abused signals pages read without consent.
            // Canvas/WebGL *content* is left alone (breaking it breaks
            // legitimate graphics); we reduce identifying surface.
            if !is_welcome
                && block_fingerprinting_enabled()
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(frame) = &frame {
                    frame.execute_java_script(
                        Some(&CefString::from(FINGERPRINT_REDUCTION_SCRIPT)),
                        None,
                        0,
                    );
                }
            }
            // F4 cosmetic filtering (main frame): hostname-specific hide
            // rules from the adblock engine as one injected stylesheet.
            // Generichide hosts skip the generic class/id observer path
            // entirely (engine-flagged); procedural/scriptlet rules are
            // never executed. Private tabs use default overrides (no
            // relaxations), welcome browser is exempt (first-party UI).
            if !is_welcome
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(frame) = &frame {
                    let page_url = userfree_to_string(&frame.url());
                    let is_private = lock_state(&self.shared).private;
                    let override_ = if is_private {
                        crate::core::shields::SiteShieldsOverride::default()
                    } else {
                        let key = crate::core::shields::shields_host_key(&page_url);
                        let guard = crate::engine::cef_state::lock(&self.state.shields);
                        key.and_then(|k| guard.get(&k).copied())
                            .unwrap_or_default()
                    };
                    if cosmetic_injection_allowed(adblock_enabled(), is_welcome, &override_) {
                        if let Some(engine) = self.state.adblock.loaded_engine() {
                            let res = engine.url_cosmetic_resources(&page_url);
                            let css = cosmetic_stylesheet(&res.hide_selectors, &res.exceptions);
                            if !css.is_empty() {
                                let script = cosmetic_css_injection_script(&css);
                                frame.execute_java_script(
                                    Some(&CefString::from(script.as_str())),
                                    None,
                                    0,
                                );
                            }
                        }
                    }
                }
            }
            let reset = {
                let mut state = lock_state(&self.shared);
                let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
                if state.reset_scroll_on_load && is_main {
                    state.reset_scroll_on_load = false;
                    true
                } else {
                    false
                }
            };
            if reset {
                if let Some(frame) = frame {
                    // CEF/Chromium preserves the scroll offset across a
                    // reload; reset it once the new document has loaded so a
                    // reload returns the page to the top.
                    frame.execute_java_script(
                        Some(&CefString::from(
                            "window.scrollTo(0, 0);\
                             document.documentElement.scrollTop = 0;\
                             document.body.scrollTop = 0;",
                        )),
                        None,
                        0,
                    );
                }
            }
        }

        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: i32,
            _can_go_back: i32,
            _can_go_forward: i32,
        ) {
            let mut state = lock_state(&self.shared);
            let loading = is_loading != 0;
            // D2: mirror the load state for the sidebar cue.
            let mut changed = false;
            if state.loading != loading {
                state.loading = loading;
                changed = true;
            }
            if loading && state.error.is_some() {
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                changed = true;
            }
            if changed {
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if frame.is_some_and(|frame| frame.is_main() == 0) {
                return;
            }
            let code = cef::sys::cef_errorcode_t::from(error_code);
            if code == cef::sys::cef_errorcode_t::ERR_ABORTED {
                return;
            }
            let message = error_text
                .map(CefString::to_string)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("Load failed ({})", code as i32));
            let failed_url_text = failed_url.map(CefString::to_string);
            let mut state = lock_state(&self.shared);
            // Same guard as set_tab_error: never stamp a load error onto a
            // shell-closed tab or a different navigation's page.
            let applies = !state.closed
                && failed_url_text
                    .as_deref()
                    .filter(|url| !url.is_empty())
                    .map(|url| tab_url_matches(&state, url))
                    .unwrap_or(true);
            if applies && state.error.as_deref() != Some(message.as_str()) {
                state.failure = Some(classify_load_error(
                    code as i32,
                    failed_url_text.clone().unwrap_or_default(),
                    message.clone(),
                ));
                state.error_suspended = true;
                state.error = Some(message);
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_keyboard_handler! {
    pub(super) struct CefKeyboardHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else {
                return 0;
            };
            // CEF's RAWKEYDOWN corresponds to a Windows WM_KEYDOWN; handling
            // it here forwards shell shortcuts before the page consumes them.
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let ctrl = event.modifiers & 4 != 0; // EVENTFLAG_CONTROL_DOWN
            let alt = event.modifiers & 8 != 0; // EVENTFLAG_ALT_DOWN
            let shift = event.modifiers & 2 != 0; // EVENTFLAG_SHIFT_DOWN
            let key = event.windows_key_code as u32;
            // Esc closes the find bar (only while it is open on this
            // tab); otherwise Esc belongs to the page.
            const VK_ESCAPE: u32 = 0x1B;
            // Esc closes the extension popup when this browser IS the
            // popup (flagged at creation); the shell owns the close +
            // focus restore.
            if key == VK_ESCAPE
                && !ctrl
                && !alt
                && !shift
                && lock_state(&self.shared).ext_popup
            {
                self.waker.shortcut(ShellShortcut::CloseExtPopup);
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                return 1;
            }
            if key == VK_ESCAPE
                && !ctrl
                && !alt
                && !shift
                && lock_state(&self.shared).find_bar_open
            {
                self.waker.shortcut(ShellShortcut::CloseFind);
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                return 1;
            }
            let Some(shortcut) = ShellShortcut::from_virtual_key(ctrl, alt, shift, key) else {
                return 0;
            };
            self.waker.shortcut(shortcut);
            if let Some(flag) = is_keyboard_shortcut {
                *flag = 1;
            }
            1
        }
    }
}

wrap_focus_handler! {
    pub(super) struct CefFocusHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            state.page_focus = true;
            if state.programmatic_focus {
                state.programmatic_focus = false;
            } else {
                state.focus_epoch = state.focus_epoch.wrapping_add(1);
            }
            drop(state);
            self.waker.engine_wake();
        }
    }
}

wrap_client! {
    pub(super) struct CefClient {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        initial_url: String,
        parent_hwnd: isize,
        popup: bool,
        state: Arc<CefState>,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(CefDisplayHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn audio_handler(&self) -> Option<AudioHandler> {
            Some(CefAudioHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(CefLifeSpanHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                self.initial_url.clone(),
                self.parent_hwnd,
                self.popup,
                Arc::clone(&self.state),
            ))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(CefLoadHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(CefKeyboardHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(CefFocusHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(CefJsDialogHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(CefDialogHandler::new(self.tab_id))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(CefRequestHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(CefPermissionHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(CefDownloadHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            Some(CefDragHandler::new(self.tab_id))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(CefContextMenuHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                Arc::clone(&self.state),
            ))
        }

        fn find_handler(&self) -> Option<FindHandler> {
            Some(CefFindHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn print_handler(&self) -> Option<PrintHandler> {
            // Defaults only (handler is Linux-scoped; Windows Alloy
            // bypasses it — see CefPrintHandler).
            Some(CefPrintHandler::new())
        }
    }
}

wrap_context_menu_handler! {
    pub(super) struct CefContextMenuHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            // The default model is left untouched and unused: the shell
            // builds its menu from the params snapshot in run_context_menu.
            if context_probe_enabled() {
                if let Some(params) = params {
                    eprintln!(
                        "CONTEXT_PROBE before tab={} x={} y={} type_flags={:?} link={} src={} page={} selection={:?} editable={} media={:?} model_count={}",
                        self.tab_id,
                        params.xcoord(),
                        params.ycoord(),
                        params.type_flags(),
                        userfree_to_string(&params.link_url()),
                        userfree_to_string(&params.source_url()),
                        userfree_to_string(&params.page_url()),
                        userfree_to_string(&params.selection_text()),
                        params.is_editable(),
                        params.media_type(),
                        model.map(|model| model.count() as i32).unwrap_or(-1),
                    );
                }
            }
        }

        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let Some(params) = params else {
                return 0;
            };
            let edit_bits = cef::sys::cef_context_menu_edit_state_flags_t::from(
                params.edit_state_flags(),
            )
            .0;
            let event = ContextMenuEvent {
                request_id: 0,
                tab_id: self.tab_id,
                x: params.xcoord(),
                y: params.ycoord(),
                link_url: userfree_to_string(&params.link_url()),
                unfiltered_link_url: userfree_to_string(&params.unfiltered_link_url()),
                source_url: userfree_to_string(&params.source_url()),
                page_url: userfree_to_string(&params.page_url()),
                selection_text: userfree_to_string(&params.selection_text()),
                is_editable: params.is_editable() != 0,
                can_undo: edit_bits & 1 != 0,
                can_redo: edit_bits & 2 != 0,
                can_cut: edit_bits & 4 != 0,
                can_copy: edit_bits & 8 != 0,
                can_paste: edit_bits & 16 != 0,
                can_delete: edit_bits & 32 != 0,
                can_select_all: edit_bits & 64 != 0,
            };
            if context_probe_enabled() {
                eprintln!(
                    "CONTEXT_PROBE run_context_menu tab={} x={} y={} link={}",
                    self.tab_id, event.x, event.y, event.link_url
                );
            }
            if begin_context_menu(
                &self.state,
                self.tab_id,
                &self.shared,
                &self.waker,
                event,
                callback,
            ) {
                1
            } else {
                // Another modal is pending (or shutdown/rollback): show
                // no menu at all rather than CEF's default over a hidden
                // shell modal stack. Count it so the following
                // on_context_menu_dismissed is not mistaken for the
                // pending menu's dismissal.
                self.state.context_menu.note_suppressed(self.tab_id);
                callback.cont(0, EventFlags::default());
                1
            }
        }

        fn on_context_menu_command(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            if context_probe_enabled() {
                eprintln!(
                    "CONTEXT_PROBE command tab={} id={command_id} (default handling)",
                    self.tab_id
                );
            }
            0
        }

        fn on_context_menu_dismissed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
        ) {
            if context_probe_enabled() {
                eprintln!("CONTEXT_PROBE dismissed tab={}", self.tab_id);
            }
            if self.state.context_menu.consume_suppressed(self.tab_id) {
                return;
            }
            for (request_id, _) in self.state.context_menu.take_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
        }
    }
}

/// Temporary drag-probe logging switch (`TESSERA_DRAG_PROBE=1`). The
/// handler is logging-only in the probe phase: it returns 0 (allow the
/// drag, CEF default) and records what entered the browser.
static DRAG_PROBE: OnceLock<bool> = OnceLock::new();

fn drag_probe_enabled() -> bool {
    *DRAG_PROBE.get_or_init(|| {
        std::env::var("TESSERA_DRAG_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

// Drag policy: allow every drag type into web content (links, text
// fragments, OS files) — probed live for internal link/text drags; no
// type filtering in M1. The handler exists to make that an explicit
// decision (and to log via TESSERA_DRAG_PROBE), not a missing getter.
wrap_drag_handler! {
    pub(super) struct CefDragHandler {
        tab_id: u64,
    }

    impl DragHandler {
        fn on_drag_enter(
            &self,
            _browser: Option<&mut Browser>,
            drag_data: Option<&mut DragData>,
            mask: DragOperationsMask,
        ) -> ::std::os::raw::c_int {
            if drag_probe_enabled() {
                let (is_link, is_file, is_fragment, link, file) = match drag_data {
                    Some(data) => (
                        data.is_link() != 0,
                        data.is_file() != 0,
                        data.is_fragment() != 0,
                        userfree_to_string(&data.link_url()),
                        userfree_to_string(&data.file_name()),
                    ),
                    None => (false, false, false, String::new(), String::new()),
                };
                // Note: get_file_name covers files dragged OUT of the
                // browser; inbound OS files arrive via get_file_names(),
                // which the safe CefStringList wrapper cannot read back.
                // is_file still distinguishes the case in logs.
                eprintln!(
                    "DRAG_PROBE drag_enter tab={} mask={mask:?} link={is_link} file={is_file} fragment={is_fragment} link_url={link} file_name={file}",
                    self.tab_id
                );
            }
            0
        }
    }
}

wrap_app! {
    pub(super) struct CefHostApp {
        state: Arc<CefState>,
    }

    impl App {
        /// Register the `tessera` custom scheme before init completes
        /// (CEF invokes this while initializing; verified shape in
        /// pinned cef 158.1.1: `add_custom_scheme(name, options: i32)`).
        /// STANDARD gives host/path URL semantics, SECURE treats it like
        /// https, DISPLAY_ISOLATED keeps other origins from displaying
        /// it, FETCH_ENABLED allows the page's same-origin action fetch.
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            let options = SchemeOptions::STANDARD.get_raw()
                | SchemeOptions::SECURE.get_raw()
                | SchemeOptions::DISPLAY_ISOLATED.get_raw()
                | SchemeOptions::FETCH_ENABLED.get_raw();
            if let Some(registrar) = registrar {
                registrar.add_custom_scheme(Some(&CefString::from("tessera")), options);
                // Extension pages (`tessera-extension://<host>/...`):
                // STANDARD host/path semantics + SECURE (extension
                // pages are privileged) + FETCH_ENABLED (same-origin
                // fetch from extension pages). Registered in EVERY
                // process like `tessera` (init.rs preflight note).
                let ext_options = SchemeOptions::STANDARD.get_raw()
                    | SchemeOptions::SECURE.get_raw()
                    | SchemeOptions::DISPLAY_ISOLATED.get_raw()
                    | SchemeOptions::CORS_ENABLED.get_raw()
                    | SchemeOptions::FETCH_ENABLED.get_raw();
                registrar.add_custom_scheme(Some(&CefString::from("tessera-extension")), ext_options);
            }
        }

        /// Phase 6D: low-RAM/fast-startup baseline switches are
        /// appended for the browser process on every launch:
        /// `--disable-extensions` (no extension runtime exists),
        /// `--disable-background-networking`, `--no-pings`, and
        /// `--disable-sync` (no accounts/sync by product rule —
        /// closed network inventory). Background timer throttling
        /// is deliberately left ON (no disable flags). The PDF
        /// viewer plugin is NOT disabled. Benchmark-gated switches
        /// (`--renderer-process-limit`,
        /// `--enable-low-end-device-mode`, V8
        /// `--max_old_space_size`) are intentionally absent until
        /// `BENCHMARKS.md` measurements exist — never claim
        /// unmeasured savings.
        ///
        /// R2: hardware GPU is attempted by default. The software
        /// compositor (`--disable-gpu`) is only forced when
        /// `TESSERA_DISABLE_GPU=1` or `--safe-mode` — the escape
        /// hatch for machines where the GPU helper fails
        /// (historically `0x80000003` at startup in the test
        /// environment; see probes doc).
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            // Browser process only: helpers inherit browser switches,
            // and CEF warns against modifying non-browser command lines.
            let is_browser_process = match process_type {
                None => true,
                Some(kind) => CefString::to_string(kind).is_empty(),
            };
            if !is_browser_process {
                return;
            }
            let Some(command_line) = command_line else {
                return;
            };
            for switch in [
                "disable-extensions",
                "disable-background-networking",
                "no-pings",
                "disable-sync",
            ] {
                command_line.append_switch(Some(&CefString::from(switch)));
            }
            // F4 safe mode: software rendering for this run (persisted
            // settings untouched; extensions/CSS don't exist yet).
            let safe_mode = std::env::args().any(|arg| arg == "--safe-mode");
            if safe_mode || std::env::var("TESSERA_DISABLE_GPU").as_deref() == Ok("1") {
                command_line.append_switch(Some(&CefString::from("disable-gpu")));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(CefBrowserProcessHandler::new(Arc::clone(&self.state)))
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(super::renderer::CefRenderProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    pub(super) struct CefBrowserProcessHandler {
        state: Arc<CefState>,
    }

    impl BrowserProcessHandler {
        /// UI thread, after init, before browsers exist: register the
        /// `tessera://welcome` factory here (verified pinned shape:
        /// `register_scheme_handler_factory(scheme, domain, factory)`).
        fn on_context_initialized(&self) {
            let registered = super::scheme::register_welcome_factory(&self.state);
            if registered == 0 {
                eprintln!("tessera: tessera scheme factory registration failed");
            }
            let ext_registered = super::extensions::register_extension_factory(&self.state);
            if ext_registered == 0 {
                eprintln!("tessera: tessera-extension scheme factory registration failed");
            }
            // WebExtension host: construct + first-run bundled install +
            // persistent-background startup (CEF UI thread). The shell
            // waker was published into CefState before init.
            let waker = crate::engine::cef_state::lock(&self.state.waker)
                .clone()
                .unwrap_or_else(|| {
                    crate::engine::UiWaker::with_sender(
                        Arc::new(|_| true),
                        Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    )
                });
            let mut ops = super::extensions::CefOps::new(Arc::clone(&self.state), waker);
            super::extensions::install_bundled_extensions(&self.state, &mut ops);
            super::extensions::ensure_host_started(&self.state, &mut ops);
        }
    }
}
