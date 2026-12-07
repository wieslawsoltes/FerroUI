//! The system notifications of the page (`webapp/modules/ferroui/notifications.ts`): the
//! Notifications API. Not in the original (see `browser_notifications.rs`).

use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Whether the page has the Notifications API.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = isSupported)]
    pub fn is_supported() -> bool;

    /// `Notification.permission`: 0 granted, 1 denied, 2 default.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = permission)]
    pub fn permission() -> i32;

    /// `Notification.requestPermission()`, called now; a promise of whether it is granted.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = requestPermission)]
    pub fn request_permission() -> JsObject;

    /// Shows a notification (through the service worker of the page where one controls it);
    /// returns an error message, empty when it is shown. `texts` are the title, the body, the tag
    /// of the browser, the tag and the group of the application, the icon, the image and the
    /// encoded arguments, empty for none; `flags` 1 silent, 2 until the user closes it;
    /// `timestamp` in milliseconds since the Unix epoch, negative for none; the buttons are
    /// `action_titles` with their `action_arguments`.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = show)]
    pub fn show(
        id: u32,
        texts: Vec<String>,
        flags: u32,
        timestamp: f64,
        action_titles: Vec<String>,
        action_arguments: Vec<String>,
    ) -> String;

    /// Closes the shown notifications that match: `kind` 0 the identifier, 1 the tag, 2 the tag
    /// and the group, 3 the group, 4 all.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = remove)]
    pub fn remove(kind: i32, id: u32, tag: Option<&str>, group: Option<&str>);

    /// Starts or stops reporting the clicks of notifications (`NotificationHelper_OnActivated`).
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = listen)]
    pub fn listen(listen: bool);

    /// The arguments of the notification whose click opened the page, once; removed from the
    /// address of the page.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = takeLaunchArgument)]
    pub fn take_launch_argument() -> Option<String>;
}

/// A notification of the application or one of its buttons was clicked: `argument` are the
/// encoded arguments of what was clicked.
#[wasm_bindgen(js_name = NotificationHelper_OnActivated)]
pub fn on_activated(argument: String) {
    crate::browser_notifications::activated(argument);
}
