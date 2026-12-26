//! Renderer-process content-script injection (Task 6).
//!
//! Sandboxed renderers cannot read profile files, so bundles travel
//! browser→renderer as CEF process messages (`tessera.ext.bundles`
//! with a JSON array of `{run_at, bundle}`), cached in a
//! thread-local in the renderer. `on_context_created` evaluates the
//! document-start bundles for the frame's URL in its V8 context;
//! document-end/idle bundles evaluate when the render load handler
//! fires (`on_document_loaded`, main frame only — subframes rely on
//! their own context-created document-start pass).
//!
//! The bundles themselves are self-filtering (Ren `content.js`
//! checks `location` against manifest matches), so a stale cache can
//! only evaluate code the extension already ships; tokens inside the
//! bundle still gate every API call.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use cef::rc::Rc;
use cef::{
    wrap_load_handler, wrap_render_process_handler, Browser, CefString, Frame, ImplBrowser,
    ImplFrame, ImplListValue, ImplLoadHandler, ImplProcessMessage, ImplRenderProcessHandler,
    ImplV8Context, LoadHandler, ProcessId, ProcessMessage, RenderProcessHandler, V8Context,
    WrapLoadHandler, WrapRenderProcessHandler,
};

use super::extensions::{frame_injectable, run_at_matches, RunBucket};
use super::userfree_to_string;

const BUCKET_START: u8 = 1;
const BUCKET_END: u8 = 2;
const BUCKET_IDLE: u8 = 4;

thread_local! {
    /// Bundles pushed from the browser process: `(run_at, bundle_js)`.
    static EXT_BUNDLES: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// Injection buckets already evaluated for each live frame document.
    /// Dynamic `scripting.registerContentScripts` (uBlock Origin Lite)
    /// registers after the first document may exist; late bundles then
    /// evaluate only buckets that never saw a bundle for that document.
    static EVALUATED: RefCell<HashMap<String, u8>> = RefCell::new(HashMap::new());
}

/// Replace the renderer's bundle cache (called on the renderer
/// thread when the `tessera.ext.bundles` process message arrives).
fn set_bundles(bundles: Vec<(String, String)>) {
    EXT_BUNDLES.with(|cell| {
        *cell.borrow_mut() = bundles;
    });
}

fn bucket_bit(bucket: RunBucket) -> u8 {
    match bucket {
        RunBucket::Start => BUCKET_START,
        RunBucket::End => BUCKET_END,
        RunBucket::Idle => BUCKET_IDLE,
    }
}

fn frame_key(frame: &Frame) -> String {
    userfree_to_string(&frame.identifier())
}

fn mark_evaluated(key: &str, bucket: RunBucket) {
    let bit = bucket_bit(bucket);
    EVALUATED.with(|cell| {
        *cell.borrow_mut().entry(key.to_owned()).or_insert(0) |= bit;
    });
}

fn already_evaluated(key: &str, bucket: RunBucket) -> bool {
    let bit = bucket_bit(bucket);
    EVALUATED.with(|cell| cell.borrow().get(key).is_some_and(|mask| mask & bit != 0))
}

fn reset_evaluated(key: &str) {
    EVALUATED.with(|cell| {
        cell.borrow_mut().remove(key);
    });
}

/// Evaluate bundles matching `bucket` in `context`. Returns `true` when
/// at least one bundle ran.
fn eval_bundles(context: &mut V8Context, url: &str, bucket: RunBucket) -> bool {
    if !frame_injectable(url) {
        return false;
    }
    let bundles: Vec<String> = EXT_BUNDLES.with(|cell| {
        cell.borrow()
            .iter()
            .filter(|(run_at, _)| run_at_matches(bucket, run_at))
            .map(|(_, bundle)| bundle.clone())
            .collect()
    });
    if bundles.is_empty() {
        return false;
    }
    if context.enter() == 0 {
        return false;
    }
    for bundle in &bundles {
        let code = CefString::from(bundle.as_str());
        let script_url = CefString::from(url);
        let mut retval: Option<cef::V8Value> = None;
        let mut exception: Option<cef::V8Exception> = None;
        context.eval(
            Some(&code),
            Some(&script_url),
            0,
            Some(&mut retval),
            Some(&mut exception),
        );
    }
    context.exit();
    true
}

/// Evaluate any newly delivered bundles into an already-created frame
/// document, skipping buckets that already evaluated this document.
fn evaluate_pending_for_frame(frame: &mut Frame) {
    let url = userfree_to_string(&frame.url());
    if !frame_injectable(&url) {
        return;
    }
    let key = frame_key(frame);
    let Some(mut context) = frame.v8_context() else {
        return;
    };
    for bucket in [RunBucket::Start, RunBucket::End, RunBucket::Idle] {
        if already_evaluated(&key, bucket) {
            continue;
        }
        if eval_bundles(&mut context, &url, bucket) {
            mark_evaluated(&key, bucket);
        }
    }
}

wrap_load_handler! {
    pub(super) struct CefRendererLoadHandler {
    }

    impl LoadHandler {
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: ::std::os::raw::c_int,
        ) {
            let Some(frame) = frame else {
                return;
            };
            let url = userfree_to_string(&frame.url());
            if !frame_injectable(&url) {
                return;
            }
            let key = frame_key(frame);
            if let Some(mut context) = frame.v8_context() {
                if eval_bundles(&mut context, &url, RunBucket::End) {
                    mark_evaluated(&key, RunBucket::End);
                }
                if eval_bundles(&mut context, &url, RunBucket::Idle) {
                    mark_evaluated(&key, RunBucket::Idle);
                }
            }
        }
    }
}

wrap_render_process_handler! {
    pub(super) struct CefRenderProcessHandler {
    }

    impl RenderProcessHandler {
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(CefRendererLoadHandler::new())
        }
        fn on_context_created(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let _ = browser;
            let (Some(frame), Some(context)) = (frame, context) else {
                return;
            };
            let key = frame_key(frame);
            reset_evaluated(&key);
            let url = userfree_to_string(&frame.url());
            if eval_bundles(context, &url, RunBucket::Start) {
                mark_evaluated(&key, RunBucket::Start);
            }
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let Some(message) = message else {
                return 0;
            };
            if userfree_to_string(&message.name()) != "tessera.ext.bundles" {
                return 0;
            }
            let Some(args) = message.argument_list() else {
                return 0;
            };
            let json = userfree_to_string(&args.string(0));
            let parsed: Vec<(String, String)> =
                serde_json::from_str(&json).unwrap_or_default();
            set_bundles(parsed);
            if let Some(frame) = frame {
                evaluate_pending_for_frame(frame);
            }
            1
        }
    }
}

/// Parse the browser-side bundles payload (kept here so the wire
/// format lives next to its receiver). The browser sends a JSON
/// array of `[run_at, bundle]` pairs.
pub(super) fn bundles_payload(bundles: &[(String, String)]) -> Result<String, serde_json::Error> {
    serde_json::to_string(bundles)
}

/// Push the current enabled-extension bundles to a frame's renderer.
/// Called on the CEF UI thread.
pub(super) fn push_bundles_to_frame(frame: &mut Frame, bundles: &[(String, String)]) {
    let Ok(json) = bundles_payload(bundles) else {
        return;
    };
    let Some(mut message) =
        cef::process_message_create(Some(&CefString::from("tessera.ext.bundles")))
    else {
        return;
    };
    if let Some(args) = message.argument_list() {
        args.set_string(0, Some(&CefString::from(json.as_str())));
    }
    frame.send_process_message(cef::ProcessId::RENDERER, Some(&mut message));
}

/// Collect `(run_at, bundle)` pairs for every enabled extension.
/// The host bundle is a single self-filtering string per extension;
/// run-at is taken from its manifest entry (first content_scripts
/// entry; uBOLite registers dynamically at document_start through
/// scripting, so dynamic bundles arrive via the same cache).
pub(super) fn collect_bundles(
    state: &Arc<crate::engine::cef_state::CefState>,
) -> Vec<(String, String)> {
    let handle = super::extensions::ensure_host(state);
    let guard = crate::engine::cef_state::lock(&handle);
    let mut out = Vec::new();
    for summary in guard.extensions() {
        if !summary.enabled {
            continue;
        }
        if let Some(bundle) = guard.user_script(summary.key) {
            out.push(("document_idle".to_owned(), bundle));
        }
    }
    out
}

/// Re-push the current bundle cache to every live tab browser. Called
/// after `content_scripts_changed` (dynamic `scripting.registerContentScripts`
/// such as uBlock Origin Lite registers after the first tab may already
/// exist) and when an extension is enabled/disabled/uninstalled.
pub(super) fn push_bundles_to_all_tabs(state: &Arc<crate::engine::cef_state::CefState>) {
    let bundles = collect_bundles(state);
    let targets: Vec<Browser> = super::BROWSERS.with(|browsers| {
        browsers
            .borrow()
            .iter()
            .filter(|(tab_id, _)| super::extensions::extension_view_for_tab(**tab_id).is_none())
            .map(|(_, browser)| browser.clone())
            .collect()
    });
    for browser in targets {
        if let Some(mut frame) = browser.main_frame() {
            push_bundles_to_frame(&mut frame, &bundles);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::bucket_bit;
    use crate::engine::cef::extensions::RunBucket;

    #[test]
    fn bucket_bits_are_distinct() {
        let bits = [
            bucket_bit(RunBucket::Start),
            bucket_bit(RunBucket::End),
            bucket_bit(RunBucket::Idle),
        ];
        assert_eq!(bits, [1, 2, 4]);
        assert_eq!(bits[0] | bits[1] | bits[2], 7);
    }
}
