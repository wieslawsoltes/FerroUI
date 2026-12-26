use crate::{BrowserNavigationHistory, BrowserSystemNavigationManagerImpl};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use wasm_bindgen::prelude::*;

pub const NAV_MODE_STATE_ONLY: i32 = 0;
pub const NAV_MODE_HASH: i32 = 1;
pub const NAV_MODE_PATH: i32 = 2;

pub const NAV_KIND_POP: i32 = 0;
pub const NAV_KIND_HASH_CHANGE: i32 = 1;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Makes the back navigation of the browser a back request of the
    /// framework: an entry is pushed onto the history of the page, and going
    /// back from it calls `NavigationHelper_OnBackRequested`. When the
    /// request is not handled the page goes back.
    ///
    /// The original passes the callback as a function; here the page calls
    /// the export.
    ///
    /// It is installed once: a second call, or a call while a
    /// [`BrowserNavigationHistory`] is active, has no effect.
    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = addBackHandler)]
    pub fn add_back_handler();

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = startHistory, catch)]
    pub(crate) fn start_history(initial_route: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = startHistoryWithOptions, catch)]
    pub(crate) fn start_history_with_options(
        initial_route: &str,
        mode: i32,
        base_path: &str,
        state_json: Option<&str>,
    ) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = pushHistory, catch)]
    pub(crate) fn push_history(route: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = pushHistoryWithState, catch)]
    pub(crate) fn push_history_with_state(route: &str, state_json: Option<&str>) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = replaceHistory, catch)]
    pub(crate) fn replace_history(route: &str, state_json: Option<&str>) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = go)]
    pub(crate) fn go(delta: i32);

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = goBack)]
    pub(crate) fn go_back();

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = goForward)]
    pub(crate) fn go_forward();

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = getPosition)]
    pub(crate) fn get_position() -> i32;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = getMaxPosition)]
    pub(crate) fn get_max_position() -> i32;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = getCurrentRoute)]
    pub(crate) fn get_current_route() -> Option<String>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = getCurrentState)]
    pub(crate) fn get_current_state() -> Option<String>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = readInitialRoute)]
    pub(crate) fn read_initial_route(mode: i32, base_path: &str) -> Option<String>;

    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = stopHistory)]
    pub(crate) fn stop_history();

    /// Opens a URI in a browsing context (`window.open`). Returns whether a
    /// context was opened.
    #[wasm_bindgen(js_namespace = NavigationHelper, js_name = openUri)]
    pub fn window_open(uri: &str, target: &str) -> bool;
}

/// The user asked to go back. Returns whether the request was handled.
// The original answers with a task; here the answer is synchronous.
#[wasm_bindgen(js_name = NavigationHelper_OnBackRequested)]
pub fn on_back_requested() -> bool {
    let handled = FerroLocator::current()
        .get_service::<BrowserSystemNavigationManagerImpl>()
        .is_some_and(|manager| manager.on_back_requested());
    if handled {
        return true;
    }
    // When a `BrowserNavigationHistory` router is active and the user invokes Back
    // from a child browser window (`BrowserBack` / `Alt+Left` / mouse XButton1),
    // traverse app history back cleanly without navigating the child window away.
    BrowserNavigationHistory::try_handle_back_request()
}

/// The browser moved to an entry of the app history of a
/// [`BrowserNavigationHistory`]: `route` is the route of that entry, and `delta`
/// the change of the position in the app history (negative for Back).
#[wasm_bindgen(js_name = NavigationHelper_OnHistoryTraversed)]
pub fn on_history_traversed(route: &str, delta: i32) {
    BrowserNavigationHistory::on_traversed(route, delta, None, NAV_KIND_POP);
}

/// Enhanced history callback carrying optional serialized state JSON and traversal kind
/// (browser `popstate` vs `hashchange`).
#[wasm_bindgen(js_name = NavigationHelper_OnHistoryChanged)]
pub fn on_history_changed(route: &str, delta: i32, state_json: Option<String>, kind: i32) {
    BrowserNavigationHistory::on_traversed(route, delta, state_json.as_deref(), kind);
}
