//! The system notifications of the page (`webapp/modules/ferroui/notifications.ts`): the
//! Notifications API, for `BrowserAppNotificationManager`. Not in the original (see
//! `browser_app_notification_manager.rs`).
//!
//! The clicks come back through the function given to [`listen`], a closure the service gives on
//! its first `show` or `register`, so that an application that does neither links none of it.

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
    /// returns an error message, empty when it is shown or handed to the service worker. `texts`
    /// are the title, the body, the tag and the group of the application, the icon, the image and
    /// the arguments string, empty for none; `flags` 1 silent, 2 until the user closes it, 4 the
    /// icon as a circle; `timestamp` in milliseconds since the Unix epoch, negative for none;
    /// `buttons` five strings for each button: its content, its arguments string, its icon, its
    /// invoke URI, empty for none, and `1` when the page handles the click without coming to the
    /// front.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = show)]
    pub fn show(id: u32, texts: Vec<String>, flags: u32, timestamp: f64, buttons: Vec<String>) -> String;

    /// Closes the shown notifications that match: `kind` 0 the id (of a notification of this
    /// page), 1 the tag, 2 the tag and the group, 3 the group, 4 all.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = remove)]
    pub fn remove(kind: i32, id: u32, tag: &str, group: &str);

    /// Reports the clicks of notifications to `handler` from now on, with the arguments string of
    /// what was clicked; `None` stops reporting them (when the service goes).
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = listen)]
    pub fn listen(handler: Option<&js_sys::Function>);

    /// The arguments of the notification whose click opened the page, once; removed from the
    /// address of the page.
    #[wasm_bindgen(js_namespace = NotificationHelper, js_name = takeLaunchArgument)]
    pub fn take_launch_argument() -> Option<String>;
}
