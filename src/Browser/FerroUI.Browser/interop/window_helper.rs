use super::{non_null, JsObject};
use crate::browser_activatable_lifetime::BrowserActivatableLifetime;
use crate::browser_app_state::BrowserAppState;
use crate::browser_platform_lifetime_events::BrowserPlatformLifetimeEvents;
use crate::browser_window_impl::BrowserWindowImpl;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use wasm_bindgen::prelude::*;

pub const HOST_KIND_PENDING: i32 = 0;
pub const HOST_KIND_MAIN_PAGE: i32 = 1;
pub const HOST_KIND_POPUP: i32 = 2;
pub const HOST_KIND_IN_PAGE_OVERLAY: i32 = 3;

pub const FALLBACK_IN_PAGE_OVERLAY: i32 = 0;
pub const FALLBACK_CANCEL: i32 = 1;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Result of `BrowserWindowManager.openWindow` or `WindowHelper_OnHostChanged`.
    pub type BrowserWindowHostResult;

    #[wasm_bindgen(method, getter, js_name = hostKind)]
    pub fn host_kind(this: &BrowserWindowHostResult) -> i32;

    #[wasm_bindgen(method, getter, js_name = container)]
    fn container_raw(this: &BrowserWindowHostResult) -> JsObject;

    #[wasm_bindgen(method, getter, js_name = nativeHost)]
    fn native_host_raw(this: &BrowserWindowHostResult) -> JsObject;

    #[wasm_bindgen(method, getter, js_name = inputElement)]
    fn input_element_raw(this: &BrowserWindowHostResult) -> JsObject;

    #[wasm_bindgen(method, getter, js_name = accessibilityHost)]
    fn accessibility_host_raw(this: &BrowserWindowHostResult) -> JsObject;

    #[wasm_bindgen(method, getter)]
    pub fn blocked(this: &BrowserWindowHostResult) -> bool;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = openWindow)]
    fn open_window_raw(options: &JsObject) -> BrowserWindowHostResult;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = promoteOverlayToPopup)]
    fn promote_overlay_to_popup_raw(window_id: i32) -> bool;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = hideWindow)]
    fn hide_window_raw(window_id: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = closeWindow)]
    fn close_window_raw(window_id: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setTitle)]
    fn set_title_raw(window_id: i32, title: &str);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setIcon)]
    fn set_icon_raw(window_id: i32, data_url: Option<&str>);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setThemeVariant)]
    fn set_theme_variant_raw(window_id: i32, theme_variant: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = moveWindow)]
    fn move_window_raw(window_id: i32, x: f64, y: f64);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = resizeWindow)]
    fn resize_window_raw(window_id: i32, width: f64, height: f64);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setWindowState)]
    fn set_window_state_raw(window_id: i32, state: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = activate)]
    fn activate_raw(window_id: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setTopmost)]
    fn set_topmost_raw(window_id: i32, topmost: bool);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = setEnabled)]
    fn set_enabled_raw(window_id: i32, enabled: bool);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = beginMoveDrag)]
    fn begin_move_drag_raw(window_id: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = beginResizeDrag)]
    fn begin_resize_drag_raw(window_id: i32, edge: i32);

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = getWindowBounds)]
    fn get_window_bounds_raw(window_id: i32) -> Vec<f64>;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = getClientScreenOrigin)]
    fn get_client_screen_origin_raw(window_id: i32) -> Vec<f64>;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = getViewportScreenOriginForElement)]
    fn get_viewport_screen_origin_for_element_raw(element: &JsObject) -> Vec<f64>;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = getWindowHostKind)]
    fn get_window_host_kind_raw(window_id: i32) -> i32;

    #[wasm_bindgen(js_namespace = BrowserWindowManager, js_name = isPopupWindowOpen)]
    fn is_popup_window_open_raw(window_id: i32) -> bool;

    // AppStateHelper safe Web Storage wrappers
    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = isSessionStorageAvailable)]
    fn is_session_storage_available_raw() -> bool;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = isLocalStorageAvailable)]
    fn is_local_storage_available_raw() -> bool;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = saveSession)]
    fn save_session_raw(key: &str, value: &str) -> bool;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = loadSession)]
    fn load_session_raw(key: &str) -> Option<String>;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = removeSession)]
    fn remove_session_raw(key: &str);

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = savePersistent)]
    fn save_persistent_raw(key: &str, value: &str) -> bool;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = loadPersistent)]
    fn load_persistent_raw(key: &str) -> Option<String>;

    #[wasm_bindgen(js_namespace = AppStateHelper, js_name = removePersistent)]
    fn remove_persistent_raw(key: &str);
}

impl BrowserWindowHostResult {
    pub fn container(&self) -> Option<JsObject> {
        non_null(self.container_raw())
    }

    pub fn native_host(&self) -> Option<JsObject> {
        non_null(self.native_host_raw())
    }

    pub fn input_element(&self) -> Option<JsObject> {
        non_null(self.input_element_raw())
    }

    pub fn accessibility_host(&self) -> Option<JsObject> {
        non_null(self.accessibility_host_raw())
    }
}

/// Parameters passed to `BrowserWindowManager.openWindow`.
pub struct OpenWindowParams<'a> {
    pub window_id: i32,
    pub host_element_id: Option<&'a str>,
    pub title: &'a str,
    pub x: f64,
    pub y: f64,
    pub has_position: bool,
    pub width: f64,
    pub height: f64,
    pub min_width: f64,
    pub min_height: f64,
    pub max_width: f64,
    pub max_height: f64,
    pub can_resize: bool,
    pub decorations: i32,
    pub activate: bool,
    pub is_dialog: bool,
    pub show_in_taskbar: bool,
    pub topmost: bool,
    pub hit_test_visible: bool,
    pub fallback_policy: i32,
    pub theme_variant: i32,
    pub icon_data_url: Option<&'a str>,
}

/// Unpacked host elements returned by `BrowserWindowManager.openWindow` or `OnHostChanged`.
pub struct OpenedWindowHost {
    pub host_kind: i32,
    pub container: Option<JsObject>,
    pub native_host: Option<JsObject>,
    pub input_element: Option<JsObject>,
    pub accessibility_host: Option<JsObject>,
    pub blocked: bool,
}

#[cfg(target_arch = "wasm32")]
fn set_prop(obj: &js_sys::Object, key: &str, value: JsValue) {
    let _ = js_sys::Reflect::set(obj, &JsValue::from_str(key), &value);
}

#[cfg(target_arch = "wasm32")]
pub fn open_window(params: &OpenWindowParams<'_>) -> OpenedWindowHost {
    let obj = js_sys::Object::new();
    set_prop(&obj, "windowId", JsValue::from_f64(params.window_id as f64));
    set_prop(
        &obj,
        "hostElementId",
        params.host_element_id.map(JsValue::from_str).unwrap_or(JsValue::NULL),
    );
    set_prop(&obj, "title", JsValue::from_str(params.title));
    set_prop(&obj, "x", JsValue::from_f64(params.x));
    set_prop(&obj, "y", JsValue::from_f64(params.y));
    set_prop(&obj, "hasPosition", JsValue::from_bool(params.has_position));
    set_prop(&obj, "width", JsValue::from_f64(params.width));
    set_prop(&obj, "height", JsValue::from_f64(params.height));
    set_prop(&obj, "minWidth", JsValue::from_f64(params.min_width));
    set_prop(&obj, "minHeight", JsValue::from_f64(params.min_height));
    set_prop(&obj, "maxWidth", JsValue::from_f64(params.max_width));
    set_prop(&obj, "maxHeight", JsValue::from_f64(params.max_height));
    set_prop(&obj, "canResize", JsValue::from_bool(params.can_resize));
    set_prop(&obj, "decorations", JsValue::from_f64(params.decorations as f64));
    set_prop(&obj, "activate", JsValue::from_bool(params.activate));
    set_prop(&obj, "isDialog", JsValue::from_bool(params.is_dialog));
    set_prop(&obj, "showInTaskbar", JsValue::from_bool(params.show_in_taskbar));
    set_prop(&obj, "topmost", JsValue::from_bool(params.topmost));
    set_prop(&obj, "hitTestVisible", JsValue::from_bool(params.hit_test_visible));
    set_prop(&obj, "fallbackPolicy", JsValue::from_f64(params.fallback_policy as f64));
    set_prop(&obj, "themeVariant", JsValue::from_f64(params.theme_variant as f64));
    set_prop(
        &obj,
        "iconDataUrl",
        params.icon_data_url.map(JsValue::from_str).unwrap_or(JsValue::NULL),
    );

    let js_obj: JsObject = obj.into();
    let result = open_window_raw(&js_obj);
    OpenedWindowHost {
        host_kind: result.host_kind(),
        container: result.container(),
        native_host: result.native_host(),
        input_element: result.input_element(),
        accessibility_host: result.accessibility_host(),
        blocked: result.blocked(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_window(params: &OpenWindowParams<'_>) -> OpenedWindowHost {
    let host_kind = if params.host_element_id.is_some() {
        HOST_KIND_MAIN_PAGE
    } else if !params.activate && !params.show_in_taskbar && !params.is_dialog && params.decorations == 0 {
        HOST_KIND_IN_PAGE_OVERLAY
    } else {
        HOST_KIND_POPUP
    };
    OpenedWindowHost {
        host_kind,
        container: None,
        native_host: None,
        input_element: None,
        accessibility_host: None,
        blocked: false,
    }
}

pub fn promote_overlay_to_popup(window_id: i32) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        promote_overlay_to_popup_raw(window_id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_id;
        false
    }
}

pub fn hide_window(window_id: i32) {
    #[cfg(target_arch = "wasm32")]
    hide_window_raw(window_id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = window_id;
}

pub fn close_window(window_id: i32) {
    #[cfg(target_arch = "wasm32")]
    close_window_raw(window_id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = window_id;
}

pub fn set_title(window_id: i32, title: &str) {
    #[cfg(target_arch = "wasm32")]
    set_title_raw(window_id, title);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, title);
}

pub fn set_icon(window_id: i32, data_url: Option<&str>) {
    #[cfg(target_arch = "wasm32")]
    set_icon_raw(window_id, data_url);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, data_url);
}

pub fn set_theme_variant(window_id: i32, theme_variant: i32) {
    #[cfg(target_arch = "wasm32")]
    set_theme_variant_raw(window_id, theme_variant);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, theme_variant);
}

pub fn move_window(window_id: i32, x: f64, y: f64) {
    #[cfg(target_arch = "wasm32")]
    move_window_raw(window_id, x, y);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, x, y);
}

pub fn resize_window(window_id: i32, width: f64, height: f64) {
    #[cfg(target_arch = "wasm32")]
    resize_window_raw(window_id, width, height);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, width, height);
}

pub fn set_window_state(window_id: i32, state: i32) {
    #[cfg(target_arch = "wasm32")]
    set_window_state_raw(window_id, state);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, state);
}

pub fn activate(window_id: i32) {
    #[cfg(target_arch = "wasm32")]
    activate_raw(window_id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = window_id;
}

pub fn set_topmost(window_id: i32, topmost: bool) {
    #[cfg(target_arch = "wasm32")]
    set_topmost_raw(window_id, topmost);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, topmost);
}

pub fn set_enabled(window_id: i32, enabled: bool) {
    #[cfg(target_arch = "wasm32")]
    set_enabled_raw(window_id, enabled);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, enabled);
}

pub fn begin_move_drag(window_id: i32) {
    #[cfg(target_arch = "wasm32")]
    begin_move_drag_raw(window_id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = window_id;
}

pub fn begin_resize_drag(window_id: i32, edge: i32) {
    #[cfg(target_arch = "wasm32")]
    begin_resize_drag_raw(window_id, edge);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (window_id, edge);
}

/// Returns `[screen_x, screen_y, inner_width, inner_height, outer_width, outer_height]`.
pub fn get_window_bounds(window_id: i32) -> [f64; 6] {
    #[cfg(target_arch = "wasm32")]
    {
        let values = get_window_bounds_raw(window_id);
        let mut out = [0.0; 6];
        for (slot, val) in out.iter_mut().zip(values.into_iter()) {
            *slot = val;
        }
        out
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_id;
        [0.0; 6]
    }
}

pub fn get_client_screen_origin(window_id: i32) -> (f64, f64) {
    #[cfg(target_arch = "wasm32")]
    {
        let values = get_client_screen_origin_raw(window_id);
        match values.as_slice() {
            [x, y, ..] => (*x, *y),
            _ => (0.0, 0.0),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_id;
        (0.0, 0.0)
    }
}

pub fn get_viewport_screen_origin_for_element(element: &JsObject) -> (f64, f64) {
    #[cfg(target_arch = "wasm32")]
    {
        let values = get_viewport_screen_origin_for_element_raw(element);
        match values.as_slice() {
            [x, y, ..] => (*x, *y),
            _ => (0.0, 0.0),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = element;
        (0.0, 0.0)
    }
}

pub fn get_window_host_kind(window_id: i32) -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        get_window_host_kind_raw(window_id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_id;
        HOST_KIND_PENDING
    }
}

pub fn is_popup_window_open(window_id: i32) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        is_popup_window_open_raw(window_id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_id;
        false
    }
}

pub fn is_session_storage_available() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        is_session_storage_available_raw()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

pub fn is_local_storage_available() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        is_local_storage_available_raw()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

pub fn save_session(key: &str, value: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        save_session_raw(key, value)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::browser_app_state::host_storage_save_session(key, value)
    }
}

pub fn load_session(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        load_session_raw(key)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::browser_app_state::host_storage_load_session(key)
    }
}

pub fn remove_session(key: &str) {
    #[cfg(target_arch = "wasm32")]
    remove_session_raw(key);
    #[cfg(not(target_arch = "wasm32"))]
    crate::browser_app_state::host_storage_remove_session(key);
}

pub fn save_persistent(key: &str, value: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        save_persistent_raw(key, value)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::browser_app_state::host_storage_save_persistent(key, value)
    }
}

pub fn load_persistent(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        load_persistent_raw(key)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::browser_app_state::host_storage_load_persistent(key)
    }
}

pub fn remove_persistent(key: &str) {
    #[cfg(target_arch = "wasm32")]
    remove_persistent_raw(key);
    #[cfg(not(target_arch = "wasm32"))]
    crate::browser_app_state::host_storage_remove_persistent(key);
}

// --- Exports invoked by `BrowserWindowManager` ---

#[wasm_bindgen(js_name = WindowHelper_OnActivated)]
pub fn on_activated(window_id: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_activated_from_js();
    }
    if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
        lifetime.on_window_activated(window_id);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnDeactivated)]
pub fn on_deactivated(window_id: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_deactivated_from_js();
    }
    if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
        lifetime.on_window_deactivated(window_id);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnPositionChanged)]
pub fn on_position_changed(window_id: i32, x: i32, y: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_position_changed_from_js(x, y);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnWindowStateChanged)]
pub fn on_window_state_changed(window_id: i32, state: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_window_state_changed_from_js(state);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnClosing)]
pub fn on_closing(window_id: i32, reason: i32) -> bool {
    BrowserWindowImpl::try_get_window(window_id)
        .is_some_and(|window| window.on_closing_from_js(reason))
}

#[wasm_bindgen(js_name = WindowHelper_OnClosed)]
pub fn on_closed(window_id: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_closed_from_js();
    }
    if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
        lifetime.on_window_closed(window_id);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnGotInputWhenDisabled)]
pub fn on_got_input_when_disabled(window_id: i32) {
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_got_input_when_disabled_from_js();
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnHostChanged)]
pub fn on_host_changed(window_id: i32, host_kind: i32, host_result: JsObject) {
    #[cfg(target_arch = "wasm32")]
    let host = {
        let res: BrowserWindowHostResult = host_result.unchecked_into();
        OpenedWindowHost {
            host_kind,
            container: res.container(),
            native_host: res.native_host(),
            input_element: res.input_element(),
            accessibility_host: res.accessibility_host(),
            blocked: res.blocked(),
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let host = {
        let _ = host_result;
        OpenedWindowHost {
            host_kind,
            container: None,
            native_host: None,
            input_element: None,
            accessibility_host: None,
            blocked: false,
        }
    };
    if let Some(window) = BrowserWindowImpl::try_get_window(window_id) {
        window.on_host_changed_from_js(host);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnPopupBlocked)]
pub fn on_popup_blocked(window_id: i32) {
    if let Some(state) = FerroLocator::current().get_service::<BrowserAppState>() {
        state.notify_window_blocked(window_id);
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnShutdownRequested)]
pub fn on_shutdown_requested() -> bool {
    FerroLocator::current()
        .get_service::<BrowserPlatformLifetimeEvents>()
        .is_some_and(|events| events.raise_shutdown_requested())
}

#[wasm_bindgen(js_name = WindowHelper_OnBeforeUnload)]
pub fn on_before_unload() {
    if let Some(state) = FerroLocator::current().get_service::<BrowserAppState>() {
        state.handle_before_unload();
    }
}

#[wasm_bindgen(js_name = WindowHelper_OnWindowVisibilityChanged)]
pub fn on_window_visibility_changed(window_id: i32, visible: bool) {
    if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
        lifetime.on_window_visibility_changed(window_id, visible);
    }
}
