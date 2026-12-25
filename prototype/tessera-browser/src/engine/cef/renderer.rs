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
use std::sync::Arc;

use cef::rc::Rc;
use cef::{
    wrap_load_handler, wrap_render_process_handler, Browser, CefString, Frame, ImplFrame,
    ImplListValue, ImplLoadHandler, ImplProcessMessage, ImplRenderProcessHandler, ImplV8Context,
    LoadHandler, ProcessId, ProcessMessage, RenderProcessHandler, V8Context, WrapLoadHandler,
    WrapRenderProcessHandler,
};

use super::extensions::{frame_injectable, run_at_matches, RunBucket};
use super::userfree_to_string;

thread_local! {
    /// Bundles pushed from the browser process: `(run_at, bundle_js)`.
    static EXT_BUNDLES: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

/// Replace the renderer's bundle cache (called on the renderer
/// thread when the `tessera.ext.bundles` process message arrives).
fn set_bundles(bundles: Vec<(String, String)>) {
    EXT_BUNDLES.with(|cell| {
        *cell.borrow_mut() = bundles;
    });
}

fn eval_bundles(context: &mut V8Context, url: &str, bucket: RunBucket) {
    if !frame_injectable(url) {
        return;
    }
    let bundles: Vec<String> = EXT_BUNDLES.with(|cell| {
        cell.borrow()
            .iter()
            .filter(|(run_at, _)| run_at_matches(bucket, run_at))
            .map(|(_, bundle)| bundle.clone())
            .collect()
    });
    if bundles.is_empty() {
        return;
    }
    if context.enter() == 0 {
        return;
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
            if let Some(mut context) = frame.v8_context() {
                eval_bundles(&mut context, &url, RunBucket::End);
                eval_bundles(&mut context, &url, RunBucket::Idle);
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
            let url = userfree_to_string(&frame.url());
            eval_bundles(context, &url, RunBucket::Start);
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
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
