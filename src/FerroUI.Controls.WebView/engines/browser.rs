//! An iframe in the browser; see `browser.js` for what the browser allows it to do.
//!
//! The frame is sandboxed from the application. A document given as text has the full page
//! interface. For a page from an address the browser reports only that a load ended: not its
//! errors, its navigations inside the frame, its title or its history, and scripts are refused.
//! What such a page posts to its parent window is a message from its origin, and a page that
//! keeps its own origin ([`WebViewFrameAccess::OwnOrigin`]) gets the messages of the application.
//!
//! A document given as text also reports the link under the pointer as the status text, and its
//! requests for new windows (links with a target and `window.open`), which open nothing of their
//! own. Sign-in runs in a popup window of the browser ([`authenticate`]).

use super::{bridge, SystemAuthenticationCompletion, SystemAuthenticationOutcome};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine, IWebViewEngineEvents,
    IWebViewEngineFactory, ScriptCompletion, WebViewCapabilities, WebViewError, WebViewFrameAccess,
    WebViewNavigation,
};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_browser::JsObjectControlHandle;
use ferroui_controls::platform::IPlatformHandle;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

const POST_MESSAGE: &str =
    "function(text){parent.postMessage({ferrouiWebView:true,type:'message',text:text},'*');}";
const TEXT_DOCUMENT: &str = "about:srcdoc";

#[wasm_bindgen(module = "/engines/browser.js")]
extern "C" {
    type WebFrame;
    #[wasm_bindgen(constructor)]
    fn new(
        bridge_script: &str,
        access: u32,
        on_load: &Closure<dyn FnMut()>,
        on_message: &Closure<dyn FnMut(String)>,
        on_result: &Closure<dyn FnMut(f64, String)>,
        on_title: &Closure<dyn FnMut(String)>,
        on_status: &Closure<dyn FnMut(String)>,
        on_new_window: &Closure<dyn FnMut(String, bool)>,
        on_foreign_message: &Closure<dyn FnMut(String, String)>,
    ) -> WebFrame;
    #[wasm_bindgen(method, getter)]
    fn element(this: &WebFrame) -> JsValue;
    #[wasm_bindgen(method)]
    fn navigate(this: &WebFrame, uri: &str);
    #[wasm_bindgen(method, js_name = navigateToString)]
    fn navigate_to_string(this: &WebFrame, html: &str);
    #[wasm_bindgen(method)]
    fn reload(this: &WebFrame);
    #[wasm_bindgen(method, js_name = executeScript)]
    fn execute_script(this: &WebFrame, id: f64, script: &str);
    #[wasm_bindgen(method, js_name = postMessage)]
    fn post_message(this: &WebFrame, json: &str);
    #[wasm_bindgen(method)]
    fn close(this: &WebFrame);
    #[wasm_bindgen(js_name = frameBridge)]
    fn frame_bridge() -> String;
    #[wasm_bindgen(js_name = openAuthentication)]
    fn open_authentication(request_uri: &str, callback_uri: &str, done: &JsValue) -> bool;
}

/// Starts a sign-in in a popup window; see `openAuthentication` in `browser.js`.
pub(super) fn authenticate(
    request_uri: &str,
    callback_uri: &str,
    completion: SystemAuthenticationCompletion,
) -> Result<(), WebViewError> {
    let completion = Rc::new(RefCell::new(Some(completion)));
    let answer = std::panic::AssertUnwindSafe(completion.clone());
    let done = Closure::once_into_js(move |kind: u32, text: String| {
        if let Some(completion) = (*answer).borrow_mut().take() {
            completion(if kind == 0 {
                SystemAuthenticationOutcome::Callback(text)
            } else {
                SystemAuthenticationOutcome::Canceled
            });
        }
    });
    if open_authentication(request_uri, callback_uri, &done) {
        Ok(())
    } else {
        // Not called: the closure is freed with the page.
        completion.borrow_mut().take();
        Err(WebViewError::Unavailable("the browser blocked the sign-in window".to_owned()))
    }
}

struct State {
    events: Rc<dyn IWebViewEngineEvents>,
    scripts: RefCell<HashMap<u64, ScriptCompletion>>,
    next_script: Cell<u64>,
    next_navigation: Cell<u64>,
    /// The navigation whose load event is awaited; 0 for none.
    navigation: Cell<u64>,
    source: RefCell<String>,
}

impl State {
    /// Asks whether a navigation may start and makes it the current one.
    fn announce(&self, uri: &str) -> bool {
        let id = self.next_navigation.get();
        self.next_navigation.set(id + 1);
        let allowed = self.events.navigation_starting(&WebViewNavigation {
            id,
            uri: uri.to_owned(),
            is_user_initiated: false,
            is_redirected: false,
        });
        if allowed {
            self.navigation.set(id);
            *self.source.borrow_mut() = uri.to_owned();
        }
        allowed
    }
}

struct BrowserEngine {
    frame: WebFrame,
    state: Rc<State>,
    control: Rc<JsObjectControlHandle>,
    is_closed: Rc<Cell<bool>>,
    document_script: String,
    _on_load: Closure<dyn FnMut()>,
    _on_message: Closure<dyn FnMut(String)>,
    _on_result: Closure<dyn FnMut(f64, String)>,
    _on_title: Closure<dyn FnMut(String)>,
    _on_status: Closure<dyn FnMut(String)>,
    _on_new_window: Closure<dyn FnMut(String, bool)>,
    _on_foreign_message: Closure<dyn FnMut(String, String)>,
}

impl IWebViewEngine for BrowserEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        self.control.clone()
    }

    fn close(&self) {
        if self.is_closed.replace(true) {
            return;
        }
        self.frame.close();
        let scripts = std::mem::take(&mut *self.state.scripts.borrow_mut());
        for (_, completion) in scripts {
            completion(Err(WebViewError::Closed));
        }
    }

    fn navigate(&self, uri: &str) {
        if self.state.announce(uri) && !self.is_closed.get() {
            self.frame.navigate(uri);
            self.state.events.source_changed(uri);
        }
    }

    fn navigate_to_string(&self, html: &str) {
        if self.state.announce(TEXT_DOCUMENT) && !self.is_closed.get() {
            self.frame.navigate_to_string(&bridge::with_document_script(html, &self.document_script));
            self.state.events.source_changed(TEXT_DOCUMENT);
        }
    }

    fn reload(&self) {
        let source = self.state.source.borrow().clone();
        if !source.is_empty() && self.state.announce(&source) && !self.is_closed.get() {
            self.frame.reload();
        }
    }

    /// A frame cannot be stopped from outside its origin.
    fn stop(&self) {}

    /// The history of a frame of another origin cannot be read or moved.
    fn go_back(&self) {}

    /// The history of a frame of another origin cannot be read or moved.
    fn go_forward(&self) {}

    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        if self.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        let id = self.state.next_script.get();
        self.state.next_script.set(id + 1);
        self.state.scripts.borrow_mut().insert(id, completion);
        self.frame.execute_script(id as f64, &bridge::result_script(script));
    }

    fn post_web_message_as_json(&self, json: &str) {
        if !self.is_closed.get() {
            self.frame.post_message(json);
        }
    }

    fn capabilities(&self) -> WebViewCapabilities {
        factory_capabilities()
    }
}

/// The status text and new-window requests, for documents given as text.
fn factory_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        status_text: true,
        new_window_requests: true,
        ..WebViewCapabilities::default()
    }
}

impl Drop for BrowserEngine {
    fn drop(&mut self) {
        self.close();
    }
}

/// Creates engines on an iframe.
pub(super) struct BrowserEngineFactory;

impl IWebViewEngineFactory for BrowserEngineFactory {
    fn capabilities(&self) -> WebViewCapabilities {
        factory_capabilities()
    }

    fn create(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        self.create_with_options(parent, events, &CoreWebView2EnvironmentOptions::default())
    }

    fn create_with_options(
        &self,
        _parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
        options: &CoreWebView2EnvironmentOptions,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        let state = Rc::new(State {
            events: events.clone(),
            scripts: RefCell::new(HashMap::new()),
            next_script: Cell::new(1),
            next_navigation: Cell::new(1),
            navigation: Cell::new(0),
            source: RefCell::new(String::new()),
        });
        // The bridge to this page comes first: what the application adds may use it.
        let document_script =
            format!("{}{}", frame_bridge(), bridge::document_script_with(POST_MESSAGE, options.document_script.as_deref()));

        let load_state = std::panic::AssertUnwindSafe(state.clone());
        let on_load = Closure::<dyn FnMut()>::new(move || {
            let state = &*load_state;
            let id = state.navigation.replace(0);
            if id != 0 {
                // The browser does not say whether the load of a frame failed.
                state.events.navigation_completed(id, true, CoreWebView2WebErrorStatus::Unknown);
            }
        });
        let message_state = std::panic::AssertUnwindSafe(state.clone());
        let on_message = Closure::<dyn FnMut(String)>::new(move |json: String| {
            let state = &*message_state;
            let source = state.source.borrow().clone();
            state.events.web_message_received(&source, &json);
        });
        let result_state = std::panic::AssertUnwindSafe(state.clone());
        let on_result = Closure::<dyn FnMut(f64, String)>::new(move |id: f64, text: String| {
            let state = &*result_state;
            let completion = state.scripts.borrow_mut().remove(&(id as u64));
            if let Some(completion) = completion {
                completion(bridge::parse_result(&text));
            }
        });
        let title_state = std::panic::AssertUnwindSafe(state.clone());
        let on_title = Closure::<dyn FnMut(String)>::new(move |title: String| {
            let state = &*title_state;
            state.events.document_title_changed(&title);
        });

        let status_state = std::panic::AssertUnwindSafe(state.clone());
        let on_status = Closure::<dyn FnMut(String)>::new(move |text: String| {
            let state = &*status_state;
            state.events.status_text_changed(&text);
        });
        let window_state = std::panic::AssertUnwindSafe(state.clone());
        let on_new_window = Closure::<dyn FnMut(String, bool)>::new(move |uri: String, is_user_initiated: bool| {
            let state = &*window_state;
            state.events.new_window_requested(&uri, is_user_initiated);
        });

        let foreign_state = std::panic::AssertUnwindSafe(state.clone());
        let on_foreign_message = Closure::<dyn FnMut(String, String)>::new(move |origin: String, json: String| {
            let state = &*foreign_state;
            state.events.web_message_received(&origin, &json);
        });

        let access = match options.frame_access {
            WebViewFrameAccess::Isolated => 0,
            WebViewFrameAccess::OwnOrigin => 1,
            WebViewFrameAccess::Document => 2,
        };
        let frame = WebFrame::new(
            &document_script,
            access,
            &on_load,
            &on_message,
            &on_result,
            &on_title,
            &on_status,
            &on_new_window,
            &on_foreign_message,
        );
        let control = Rc::new(JsObjectControlHandle::new(frame.element()));
        let is_closed = Rc::new(Cell::new(false));
        let engine = Rc::new(BrowserEngine {
            frame,
            state,
            control,
            is_closed: is_closed.clone(),
            document_script,
            _on_load: on_load,
            _on_message: on_message,
            _on_result: on_result,
            _on_title: on_title,
            _on_status: on_status,
            _on_new_window: on_new_window,
            _on_foreign_message: on_foreign_message,
        });
        Dispatcher::ui_thread().post_local(
            move || {
                if !is_closed.get() {
                    events.initialized(Ok(()));
                }
            },
            DispatcherPriority::NORMAL,
        );
        Ok(engine)
    }
}
