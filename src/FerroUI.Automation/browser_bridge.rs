//! Browser WebAssembly bridge installing `window.ferroui.automation` (`handle`).
//!
//! No network listener is opened in the browser; external test drivers (such as
//! `BrowserCdpDriver`) invoke `window.ferroui.automation.handle(requestJson)` through Chrome
//! DevTools Protocol `Runtime.evaluate`.

use crate::host::{register_root, AutomationHost};
use crate::protocol::{WireRequest, WireResponse};
use ferroui_base::Ref;
use ferroui_controls::TopLevel;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(
    inline_js = "export function installFerroAutomation(handle) { const f = globalThis.ferroui ??= {}; const previous = f.automation; const bridge = { handle: message => JSON.parse(handle(typeof message === 'string' ? message : JSON.stringify(message))) }; f.automation = bridge; return () => { if (f.automation === bridge) { if (previous === undefined) delete f.automation; else f.automation = previous; } }; }"
)]
extern "C" {
    #[wasm_bindgen(js_name = installFerroAutomation)]
    fn install(handle: &JsValue) -> js_sys::Function;
}

/// Handle to the installed `window.ferroui.automation` bridge. Dropping it removes the bridge.
pub struct BrowserAutomationBridge {
    cleanup: js_sys::Function,
    _handle: Closure<dyn FnMut(String) -> String>,
}

impl BrowserAutomationBridge {
    /// Installs `window.ferroui.automation` on the hosting page for `root`.
    pub fn install(root: &Ref<TopLevel>) -> Self {
        register_root(root);
        let host = Rc::new(AutomationHost::new());
        let handle = Closure::wrap_aborting(Box::new(move |raw: String| {
            let response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match serde_json::from_str::<WireRequest>(&raw) {
                    Ok(req) => host.handle_wire(req),
                    Err(err) => WireResponse::err(0, format!("malformed request JSON: {err}")),
                }
            }))
            .unwrap_or_else(|_| WireResponse::err(0, "browser automation command panicked"));
            serde_json::to_string(&response).unwrap_or_else(|_| {
                r#"{"id":0,"ok":false,"error":"failed to serialize response"}"#.to_owned()
            })
        }) as Box<dyn FnMut(String) -> String>);
        let cleanup = install(handle.as_ref());
        Self {
            cleanup,
            _handle: handle,
        }
    }
}

impl Drop for BrowserAutomationBridge {
    fn drop(&mut self) {
        let _ = self.cleanup.call0(&JsValue::NULL);
    }
}
