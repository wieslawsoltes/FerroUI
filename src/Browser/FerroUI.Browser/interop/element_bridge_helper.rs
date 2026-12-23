//! The element bridge of a view (`webapp/modules/ferroui/elementBridge.ts`):
//! the overlay layer and its pool of elements placed over controls.
//!
//! Not in the original (see `browser_element_bridge.rs`). Elements are
//! named by the number the bridge gave them; the layer keeps them.

use super::JsObject;
use crate::browser_element_bridge::DomEventKind;
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Creates the layer of the bridge in the element of the view `container`,
    /// above the canvas, and returns it.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = createLayer)]
    pub fn create_layer(container: &JsObject, top_level_id: i32) -> JsObject;

    /// Removes the layer and its elements from the page.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = removeLayer)]
    pub fn remove_layer(layer: &JsObject);

    /// Creates element `id`, a hidden and inert element of `tag`, in the layer.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = createElement)]
    pub fn create_element(layer: &JsObject, id: u32, tag: &str);

    /// Sets an attribute of the element, or removes it (`None`).
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = setAttribute)]
    pub fn set_attribute(layer: &JsObject, id: u32, name: &str, value: Option<&str>);

    #[wasm_bindgen(js_namespace = ElementBridge, js_name = setValue)]
    pub fn set_value(layer: &JsObject, id: u32, value: &str);

    /// Removes the options of a `<select>`.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = clearOptions)]
    pub fn clear_options(layer: &JsObject, id: u32);

    /// Adds an option to a `<select>`.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = addOption)]
    pub fn add_option(layer: &JsObject, id: u32, value: &str, label: &str);

    /// The box of the canvas of the view against the layer: nine numbers in
    /// the order of the fields of `BrowserViewBox`.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = measure)]
    pub fn measure(layer: &JsObject) -> Vec<f64>;

    /// Shows the element at the given bounds, in CSS pixels of the layer;
    /// a negative width hides it.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = setBounds)]
    pub fn set_bounds(layer: &JsObject, id: u32, left: f64, top: f64, width: f64, height: f64);

    /// Lets the element take pointer events and shows it to assistive
    /// technologies, or neither.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = setActive)]
    pub fn set_active(layer: &JsObject, id: u32, active: bool);

    /// The request (0 for none) the events of the element are reported
    /// with, and the code of its action (-1 for none).
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = setRequest)]
    pub fn set_request(layer: &JsObject, id: u32, request: u32, action: i32);

    /// Runs an action on the element: 0 ran, 1 no transient activation, 2
    /// not supported, 3 failed.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = run)]
    pub fn run(layer: &JsObject, id: u32, action: i32) -> i32;

    /// Gives the keyboard focus back to the element of the view when the
    /// element has it.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = releaseFocus)]
    pub fn release_focus(layer: &JsObject, id: u32);

    /// `navigator.userActivation.isActive`: 1 or 0, or -1 when the page
    /// cannot tell.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = userActivation)]
    pub fn user_activation() -> i32;

    /// Hides the element and removes everything a feature set on it.
    #[wasm_bindgen(js_namespace = ElementBridge, js_name = reset)]
    pub fn reset(layer: &JsObject, id: u32);
}

/// An event of element `element_id` of the bridge of a view, for request
/// `request_id`: `kind` 0 `input`, 1 `change`, 2 `cancel`, 3 the focus
/// left it, 4 an armed element was pressed. `value` is the value of the
/// element for `input` and `change`.
#[wasm_bindgen(js_name = ElementBridgeHelper_OnEvent)]
pub fn on_event(top_level_id: i32, element_id: u32, request_id: u32, kind: i32, value: Option<String>) {
    let Some(kind) = DomEventKind::from_code(kind) else {
        return;
    };
    if let Some(bridge) =
        BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|top_level| top_level.created_element_bridge())
    {
        bridge.on_dom_event(element_id, request_id, kind, value);
    }
}
