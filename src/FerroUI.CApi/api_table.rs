//! The function table of the ABI (#2111, docs/c-abi.md, section 28), written by
//! `scripts/capi/generate_api_table.py` from the header: do not edit. The entries are append-only.

#![allow(clippy::type_complexity)]

use crate::*;
#[allow(unused_imports)]
use std::ffi::{c_char, c_void};

/// Sets an entry when the call is selected for the table of this library (all of them, unless a
/// library for one application lists its calls): an unselected call is not named, so the linker
/// keeps none of it.
#[cfg(feature = "api-table")]
macro_rules! entry {
    ($table:ident, $field:ident, $function:ident) => {
        if const { crate::api_table_selection::selected(stringify!($function)) } {
            $table.$field = Some($function);
        }
    };
}

/// The function table of the ABI ([`ferro_get_api`]): one pointer per call, in an order that only
/// grows. An entry is null when the library does not have the call (a call of an optional group
/// the library was built without, a call a library for one application does not export). A
/// binding reads an entry only below `size` bytes, so a table of an older library is read as far as
/// it goes.
#[repr(C)]
#[derive(Default)]
pub struct FerroApi {
    /// The size of the table in bytes: the offset of the first entry the library does not have.
    pub size: u32,
    /// [`FERRO_ABI_VERSION`](crate::FERRO_ABI_VERSION).
    pub version: i32,
    /// [`ferro_api_fingerprint`](crate::ferro_api_fingerprint).
    pub fingerprint: i64,
    /// [`ferro_selection_fingerprint`](crate::ferro_selection_fingerprint): `0` for a library of every
    /// class and call.
    pub selection: i64,
    /// The optional parts the library was built with (`FERRO_FEATURE_*`).
    pub features: u64,
    /// The groups of calls the library has (`FERRO_GROUP_*`).
    pub groups: u64,
    /// The platform the library was built for (`FERRO_PLATFORM_*`).
    pub platform: i32,
    /// The number of entries of this table.
    pub count: i32,
    // ---- entries ----
    /// [`ferro_abi_version`](crate::ferro_abi_version).
    pub abi_version: Option<unsafe extern "C" fn() -> i32>,
    /// [`ferro_show`](crate::ferro_show).
    pub show: Option<unsafe extern "C" fn(window: FerroHandle) -> FerroStatus>,
    /// [`ferro_close`](crate::ferro_close).
    pub close: Option<unsafe extern "C" fn(window: FerroHandle) -> FerroStatus>,
    /// [`ferro_quit`](crate::ferro_quit).
    pub quit: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_app_run`](crate::ferro_app_run).
    pub app_run: Option<unsafe extern "C" fn(options: *const c_void, on_start: FerroStartFn, token: i64) -> FerroStatus>,
    /// [`ferro_api_features`](crate::ferro_api_features).
    pub api_features: Option<unsafe extern "C" fn() -> u64>,
    /// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted).
    pub app_init_hosted: Option<unsafe extern "C" fn(flags: i64) -> FerroStatus>,
    /// [`ferro_app_pump`](crate::ferro_app_pump).
    pub app_pump: Option<unsafe extern "C" fn(timeout_ms: i64) -> FerroStatus>,
    /// [`ferro_app_next_wake`](crate::ferro_app_next_wake).
    pub app_next_wake: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_app_set_wake`](crate::ferro_app_set_wake).
    pub app_set_wake: Option<unsafe extern "C" fn(wake: FerroWakeFn, token: i64) -> FerroStatus>,
    /// [`ferro_app_wait_handle`](crate::ferro_app_wait_handle).
    pub app_wait_handle: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_app_loop_kind`](crate::ferro_app_loop_kind).
    pub app_loop_kind: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_view_create`](crate::ferro_view_create).
    pub view_create: Option<unsafe extern "C" fn(parent: *mut c_void, kind: i64) -> FerroHandle>,
    /// [`ferro_view_native_handle`](crate::ferro_view_native_handle).
    pub view_native_handle: Option<unsafe extern "C" fn(view: FerroHandle, handle: *mut *mut c_void) -> FerroStatus>,
    /// [`ferro_view_set_bounds`](crate::ferro_view_set_bounds).
    pub view_set_bounds: Option<unsafe extern "C" fn(view: FerroHandle, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_view_close`](crate::ferro_view_close).
    pub view_close: Option<unsafe extern "C" fn(view: FerroHandle) -> FerroStatus>,
    /// [`ferro_last_error`](crate::ferro_last_error).
    pub last_error: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_last_error_code`](crate::ferro_last_error_code).
    pub last_error_code: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_clear_error`](crate::ferro_clear_error).
    pub clear_error: Option<unsafe extern "C" fn()>,
    /// [`ferro_event_x`](crate::ferro_event_x).
    pub event_x: Option<unsafe extern "C" fn(relative_to: FerroHandle) -> f64>,
    /// [`ferro_event_y`](crate::ferro_event_y).
    pub event_y: Option<unsafe extern "C" fn(relative_to: FerroHandle) -> f64>,
    /// [`ferro_event_button`](crate::ferro_event_button).
    pub event_button: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_event_key`](crate::ferro_event_key).
    pub event_key: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_focus`](crate::ferro_focus).
    pub focus: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_subscribe`](crate::ferro_subscribe).
    pub subscribe: Option<unsafe extern "C" fn(object: FerroHandle, event: i64, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_subscribe_dispatch`](crate::ferro_subscribe_dispatch).
    pub subscribe_dispatch: Option<unsafe extern "C" fn(object: FerroHandle, event: i64, tag: i64) -> i64>,
    /// [`ferro_subscribe_data`](crate::ferro_subscribe_data).
    pub subscribe_data: Option<unsafe extern "C" fn(object: FerroHandle, event: i64, function: FerroEventDataFn, user_data: *mut c_void, release: FerroReleaseFn) -> i64>,
    /// [`ferro_unsubscribe`](crate::ferro_unsubscribe).
    pub unsubscribe: Option<unsafe extern "C" fn(subscription: i64) -> FerroStatus>,
    /// [`ferro_raise`](crate::ferro_raise).
    pub raise: Option<unsafe extern "C" fn(object: FerroHandle, event: i64) -> FerroStatus>,
    /// [`ferro_layout_result`](crate::ferro_layout_result).
    pub layout_result: Option<unsafe extern "C" fn(width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_class_register`](crate::ferro_class_register).
    pub class_register: Option<unsafe extern "C" fn(name: *const c_char, length: i64, base: i32) -> i64>,
    /// [`ferro_class_on_create`](crate::ferro_class_on_create).
    pub class_on_create: Option<unsafe extern "C" fn(class_id: i64, callback: FerroCreateFn) -> FerroStatus>,
    /// [`ferro_class_on_measure`](crate::ferro_class_on_measure).
    pub class_on_measure: Option<unsafe extern "C" fn(class_id: i64, callback: FerroLayoutFn) -> FerroStatus>,
    /// [`ferro_class_on_arrange`](crate::ferro_class_on_arrange).
    pub class_on_arrange: Option<unsafe extern "C" fn(class_id: i64, callback: FerroLayoutFn) -> FerroStatus>,
    /// [`ferro_class_on_render`](crate::ferro_class_on_render).
    pub class_on_render: Option<unsafe extern "C" fn(class_id: i64, callback: FerroRenderFn) -> FerroStatus>,
    /// [`ferro_class_on_property_changed`](crate::ferro_class_on_property_changed).
    pub class_on_property_changed: Option<unsafe extern "C" fn(class_id: i64, callback: FerroNotifyFn) -> FerroStatus>,
    /// [`ferro_class_on_attached`](crate::ferro_class_on_attached).
    pub class_on_attached: Option<unsafe extern "C" fn(class_id: i64, callback: FerroNotifyFn) -> FerroStatus>,
    /// [`ferro_class_on_detached`](crate::ferro_class_on_detached).
    pub class_on_detached: Option<unsafe extern "C" fn(class_id: i64, callback: FerroNotifyFn) -> FerroStatus>,
    /// [`ferro_class_on_apply_template`](crate::ferro_class_on_apply_template).
    pub class_on_apply_template: Option<unsafe extern "C" fn(class_id: i64, callback: FerroNotifyFn) -> FerroStatus>,
    /// [`ferro_class_on_pointer`](crate::ferro_class_on_pointer).
    pub class_on_pointer: Option<unsafe extern "C" fn(class_id: i64, callback: FerroPointerFn) -> FerroStatus>,
    /// [`ferro_class_on_key`](crate::ferro_class_on_key).
    pub class_on_key: Option<unsafe extern "C" fn(class_id: i64, callback: FerroKeyFn) -> FerroStatus>,
    /// [`ferro_class_set_data`](crate::ferro_class_set_data).
    pub class_set_data: Option<unsafe extern "C" fn(class_id: i64, data: *mut c_void) -> FerroStatus>,
    /// [`ferro_object_set_data`](crate::ferro_object_set_data).
    pub object_set_data: Option<unsafe extern "C" fn(object: FerroHandle, data: *mut c_void, release: FerroReleaseDataFn) -> FerroStatus>,
    /// [`ferro_object_data`](crate::ferro_object_data).
    pub object_data: Option<unsafe extern "C" fn(object: FerroHandle) -> *mut c_void>,
    /// [`ferro_property_register`](crate::ferro_property_register).
    pub property_register: Option<unsafe extern "C" fn(owner: i64, name: *const c_char, length: i64, kind: i32, default_number: f64, default_text: *const c_char, flags: i64) -> i64>,
    /// [`ferro_layout_measure`](crate::ferro_layout_measure).
    pub layout_measure: Option<unsafe extern "C" fn(object: FerroHandle, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_layout_arrange`](crate::ferro_layout_arrange).
    pub layout_arrange: Option<unsafe extern "C" fn(object: FerroHandle, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_layout_desired_width`](crate::ferro_layout_desired_width).
    pub layout_desired_width: Option<unsafe extern "C" fn(object: FerroHandle) -> f64>,
    /// [`ferro_layout_desired_height`](crate::ferro_layout_desired_height).
    pub layout_desired_height: Option<unsafe extern "C" fn(object: FerroHandle) -> f64>,
    /// [`ferro_layout_bounds_width`](crate::ferro_layout_bounds_width).
    pub layout_bounds_width: Option<unsafe extern "C" fn(object: FerroHandle) -> f64>,
    /// [`ferro_layout_bounds_height`](crate::ferro_layout_bounds_height).
    pub layout_bounds_height: Option<unsafe extern "C" fn(object: FerroHandle) -> f64>,
    /// [`ferro_panel_child_count`](crate::ferro_panel_child_count).
    pub panel_child_count: Option<unsafe extern "C" fn(object: FerroHandle) -> i64>,
    /// [`ferro_panel_child`](crate::ferro_panel_child).
    pub panel_child: Option<unsafe extern "C" fn(object: FerroHandle, index: i64) -> FerroHandle>,
    /// [`ferro_template_part`](crate::ferro_template_part).
    pub template_part: Option<unsafe extern "C" fn(object: FerroHandle, name: *const c_char, length: i64) -> FerroHandle>,
    /// [`ferro_draw_brush`](crate::ferro_draw_brush).
    pub draw_brush: Option<unsafe extern "C" fn(argb: i64) -> i64>,
    /// [`ferro_draw_pen`](crate::ferro_draw_pen).
    pub draw_pen: Option<unsafe extern "C" fn(argb: i64, thickness: f64) -> i64>,
    /// [`ferro_draw_rect`](crate::ferro_draw_rect).
    pub draw_rect: Option<unsafe extern "C" fn(context: i64, x: f64, y: f64, width: f64, height: f64, radius_x: f64, radius_y: f64, brush: i64, pen: i64) -> FerroStatus>,
    /// [`ferro_draw_ellipse`](crate::ferro_draw_ellipse).
    pub draw_ellipse: Option<unsafe extern "C" fn(context: i64, x: f64, y: f64, width: f64, height: f64, brush: i64, pen: i64) -> FerroStatus>,
    /// [`ferro_draw_line`](crate::ferro_draw_line).
    pub draw_line: Option<unsafe extern "C" fn(context: i64, x1: f64, y1: f64, x2: f64, y2: f64, pen: i64) -> FerroStatus>,
    /// [`ferro_draw_path`](crate::ferro_draw_path).
    pub draw_path: Option<unsafe extern "C" fn(context: i64, data: *const c_char, length: i64, brush: i64, pen: i64) -> FerroStatus>,
    /// [`ferro_draw_text`](crate::ferro_draw_text).
    pub draw_text: Option<unsafe extern "C" fn(context: i64, text: *const c_char, length: i64, x: f64, y: f64, size: f64, brush: i64) -> FerroStatus>,
    /// [`ferro_draw_push_clip`](crate::ferro_draw_push_clip).
    pub draw_push_clip: Option<unsafe extern "C" fn(context: i64, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_draw_push_transform`](crate::ferro_draw_push_transform).
    pub draw_push_transform: Option<unsafe extern "C" fn(context: i64, m11: f64, m12: f64, m21: f64, m22: f64, dx: f64, dy: f64) -> FerroStatus>,
    /// [`ferro_draw_push_opacity`](crate::ferro_draw_push_opacity).
    pub draw_push_opacity: Option<unsafe extern "C" fn(context: i64, opacity: f64) -> FerroStatus>,
    /// [`ferro_draw_pop`](crate::ferro_draw_pop).
    pub draw_pop: Option<unsafe extern "C" fn(context: i64) -> FerroStatus>,
    /// [`ferro_frame_begin`](crate::ferro_frame_begin).
    pub frame_begin: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_frame_open`](crate::ferro_frame_open).
    pub frame_open: Option<unsafe extern "C" fn(type_id: i64, key: i64) -> FerroStatus>,
    /// [`ferro_frame_key_str`](crate::ferro_frame_key_str).
    pub frame_key_str: Option<unsafe extern "C" fn(text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_frame_close`](crate::ferro_frame_close).
    pub frame_close: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_frame_str`](crate::ferro_frame_str).
    pub frame_str: Option<unsafe extern "C" fn(property: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_frame_str16`](crate::ferro_frame_str16).
    pub frame_str16: Option<unsafe extern "C" fn(property: i64, text: *const u16, units: i64) -> FerroStatus>,
    /// [`ferro_frame_f64`](crate::ferro_frame_f64).
    pub frame_f64: Option<unsafe extern "C" fn(property: i64, value: f64) -> FerroStatus>,
    /// [`ferro_frame_i64`](crate::ferro_frame_i64).
    pub frame_i64: Option<unsafe extern "C" fn(property: i64, value: i64) -> FerroStatus>,
    /// [`ferro_frame_bool`](crate::ferro_frame_bool).
    pub frame_bool: Option<unsafe extern "C" fn(property: i64, value: bool) -> FerroStatus>,
    /// [`ferro_frame_on`](crate::ferro_frame_on).
    pub frame_on: Option<unsafe extern "C" fn(event: i64, tag: i64, value_property: i64) -> FerroStatus>,
    /// [`ferro_frame_bind`](crate::ferro_frame_bind).
    pub frame_bind: Option<unsafe extern "C" fn(property: i64, slot: i64) -> FerroStatus>,
    /// [`ferro_frame_memo`](crate::ferro_frame_memo).
    pub frame_memo: Option<unsafe extern "C" fn(version: i64, tag_base: i64) -> FerroStatus>,
    /// [`ferro_frame_reuse`](crate::ferro_frame_reuse).
    pub frame_reuse: Option<unsafe extern "C" fn(root: FerroHandle, key: i64, version: i64, tag_base: i64) -> i64>,
    /// [`ferro_frame_commit`](crate::ferro_frame_commit).
    pub frame_commit: Option<unsafe extern "C" fn(root: FerroHandle) -> FerroStatus>,
    /// [`ferro_frame_commit_bytes`](crate::ferro_frame_commit_bytes).
    pub frame_commit_bytes: Option<unsafe extern "C" fn(root: FerroHandle, data: *const u8, length: i64) -> FerroStatus>,
    /// [`ferro_frame_dispatcher`](crate::ferro_frame_dispatcher).
    pub frame_dispatcher: Option<unsafe extern "C" fn(function: FerroEventFn) -> FerroStatus>,
    /// [`ferro_frame_dispatch`](crate::ferro_frame_dispatch).
    pub frame_dispatch: Option<unsafe extern "C" fn(tag: i64, sender: FerroHandle, arg: i64) -> i64>,
    /// [`ferro_frame_event_text`](crate::ferro_frame_event_text).
    pub frame_event_text: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_frame_event_f64`](crate::ferro_frame_event_f64).
    pub frame_event_f64: Option<unsafe extern "C" fn() -> f64>,
    /// [`ferro_frame_find`](crate::ferro_frame_find).
    pub frame_find: Option<unsafe extern "C" fn(root: FerroHandle, key: i64) -> FerroHandle>,
    /// [`ferro_frame_clear`](crate::ferro_frame_clear).
    pub frame_clear: Option<unsafe extern "C" fn(root: FerroHandle) -> FerroStatus>,
    /// [`ferro_create`](crate::ferro_create).
    pub create: Option<unsafe extern "C" fn(type_id: i64) -> FerroHandle>,
    /// [`ferro_retain`](crate::ferro_retain).
    pub retain: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_release`](crate::ferro_release).
    pub release: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_type_of`](crate::ferro_type_of).
    pub type_of: Option<unsafe extern "C" fn(object: FerroHandle) -> i64>,
    /// [`ferro_api_fingerprint`](crate::ferro_api_fingerprint).
    pub api_fingerprint: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_selection_fingerprint`](crate::ferro_selection_fingerprint).
    pub selection_fingerprint: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_type_id`](crate::ferro_type_id).
    pub type_id: Option<unsafe extern "C" fn(name: *const c_char, length: i64) -> i64>,
    /// [`ferro_property_id`](crate::ferro_property_id).
    pub property_id: Option<unsafe extern "C" fn(name: *const c_char, length: i64) -> i64>,
    /// [`ferro_event_id`](crate::ferro_event_id).
    pub event_id: Option<unsafe extern "C" fn(name: *const c_char, length: i64) -> i64>,
    /// [`ferro_markup_load`](crate::ferro_markup_load).
    pub markup_load: Option<unsafe extern "C" fn(text: *const c_char, length: i64) -> FerroHandle>,
    /// [`ferro_markup_find`](crate::ferro_markup_find).
    pub markup_find: Option<unsafe extern "C" fn(root: FerroHandle, name: *const c_char, length: i64) -> FerroHandle>,
    /// [`ferro_signal_table`](crate::ferro_signal_table).
    pub signal_table: Option<unsafe extern "C" fn(capacity: i64) -> *const FerroSignalTable>,
    /// [`ferro_signals_init`](crate::ferro_signals_init).
    pub signals_init: Option<unsafe extern "C" fn(capacity: i64) -> FerroStatus>,
    /// [`ferro_signal_new`](crate::ferro_signal_new).
    pub signal_new: Option<unsafe extern "C" fn(kind: i32) -> i64>,
    /// [`ferro_signal_free`](crate::ferro_signal_free).
    pub signal_free: Option<unsafe extern "C" fn(slot: i64) -> FerroStatus>,
    /// [`ferro_signal_set_i64`](crate::ferro_signal_set_i64).
    pub signal_set_i64: Option<unsafe extern "C" fn(slot: i64, value: i64) -> FerroStatus>,
    /// [`ferro_signal_set_f64`](crate::ferro_signal_set_f64).
    pub signal_set_f64: Option<unsafe extern "C" fn(slot: i64, value: f64) -> FerroStatus>,
    /// [`ferro_signal_set_bool`](crate::ferro_signal_set_bool).
    pub signal_set_bool: Option<unsafe extern "C" fn(slot: i64, value: bool) -> FerroStatus>,
    /// [`ferro_signal_set_handle`](crate::ferro_signal_set_handle).
    pub signal_set_handle: Option<unsafe extern "C" fn(slot: i64, value: FerroHandle) -> FerroStatus>,
    /// [`ferro_signal_set_str`](crate::ferro_signal_set_str).
    pub signal_set_str: Option<unsafe extern "C" fn(slot: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_signal_get_i64`](crate::ferro_signal_get_i64).
    pub signal_get_i64: Option<unsafe extern "C" fn(slot: i64) -> i64>,
    /// [`ferro_signal_get_f64`](crate::ferro_signal_get_f64).
    pub signal_get_f64: Option<unsafe extern "C" fn(slot: i64) -> f64>,
    /// [`ferro_signal_get_bool`](crate::ferro_signal_get_bool).
    pub signal_get_bool: Option<unsafe extern "C" fn(slot: i64) -> bool>,
    /// [`ferro_signal_version`](crate::ferro_signal_version).
    pub signal_version: Option<unsafe extern "C" fn(slot: i64) -> i64>,
    /// [`ferro_signal_get_cstr`](crate::ferro_signal_get_cstr).
    pub signal_get_cstr: Option<unsafe extern "C" fn(slot: i64) -> *const c_char>,
    /// [`ferro_signal_bind`](crate::ferro_signal_bind).
    pub signal_bind: Option<unsafe extern "C" fn(slot: i64, object: FerroHandle, property: i64) -> i64>,
    /// [`ferro_signal_watch`](crate::ferro_signal_watch).
    pub signal_watch: Option<unsafe extern "C" fn(slot: i64, object: FerroHandle, property: i64) -> i64>,
    /// [`ferro_signal_unbind`](crate::ferro_signal_unbind).
    pub signal_unbind: Option<unsafe extern "C" fn(binding: i64) -> FerroStatus>,
    /// [`ferro_signals_apply`](crate::ferro_signals_apply).
    pub signals_apply: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_signal_take_changed`](crate::ferro_signal_take_changed).
    pub signal_take_changed: Option<unsafe extern "C" fn(slot: i64) -> bool>,
    /// [`ferro_set_values`](crate::ferro_set_values).
    pub set_values: Option<unsafe extern "C" fn(records: *mut FerroValueRecord, count: i64) -> i64>,
    /// [`ferro_set_value`](crate::ferro_set_value).
    pub set_value: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, value: *const FerroValue) -> FerroStatus>,
    /// [`ferro_get_values`](crate::ferro_get_values).
    pub get_values: Option<unsafe extern "C" fn(records: *mut FerroValueRecord, count: i64) -> i64>,
    /// [`ferro_get_value`](crate::ferro_get_value).
    pub get_value: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, kind: i32, value: *mut FerroValue) -> FerroStatus>,
    /// [`ferro_subscribe_values`](crate::ferro_subscribe_values).
    pub subscribe_values: Option<unsafe extern "C" fn(object: FerroHandle, event: i64, value_property: i64, function: FerroEventValuesFn, token: i64) -> i64>,
    /// [`ferro_init`](crate::ferro_init).
    pub init: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_is_ui_thread`](crate::ferro_is_ui_thread).
    pub is_ui_thread: Option<unsafe extern "C" fn() -> bool>,
    /// [`ferro_post`](crate::ferro_post).
    pub post: Option<unsafe extern "C" fn(function: FerroPostFn, token: i64) -> FerroStatus>,
    /// [`ferro_post_data`](crate::ferro_post_data).
    pub post_data: Option<unsafe extern "C" fn(function: FerroPostDataFn, user_data: *mut c_void) -> FerroStatus>,
    /// [`ferro_run_jobs`](crate::ferro_run_jobs).
    pub run_jobs: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_timer_start`](crate::ferro_timer_start).
    pub timer_start: Option<unsafe extern "C" fn(interval: i64, function: FerroTimerFn, token: i64) -> i64>,
    /// [`ferro_timer_stop`](crate::ferro_timer_stop).
    pub timer_stop: Option<unsafe extern "C" fn(timer: i64) -> FerroStatus>,
    /// [`ferro_add_child`](crate::ferro_add_child).
    pub add_child: Option<unsafe extern "C" fn(parent: FerroHandle, child: FerroHandle) -> FerroStatus>,
    /// [`ferro_remove_child`](crate::ferro_remove_child).
    pub remove_child: Option<unsafe extern "C" fn(parent: FerroHandle, child: FerroHandle) -> FerroStatus>,
    /// [`ferro_set_str`](crate::ferro_set_str).
    pub set_str: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_set_f64`](crate::ferro_set_f64).
    pub set_f64: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, value: f64) -> FerroStatus>,
    /// [`ferro_set_i64`](crate::ferro_set_i64).
    pub set_i64: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, value: i64) -> FerroStatus>,
    /// [`ferro_set_bool`](crate::ferro_set_bool).
    pub set_bool: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, value: bool) -> FerroStatus>,
    /// [`ferro_set_handle`](crate::ferro_set_handle).
    pub set_handle: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, value: FerroHandle) -> FerroStatus>,
    /// [`ferro_clear`](crate::ferro_clear).
    pub clear: Option<unsafe extern "C" fn(object: FerroHandle, property: i64) -> FerroStatus>,
    /// [`ferro_get_f64`](crate::ferro_get_f64).
    pub get_f64: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, result: *mut f64) -> FerroStatus>,
    /// [`ferro_get_i64`](crate::ferro_get_i64).
    pub get_i64: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, result: *mut i64) -> FerroStatus>,
    /// [`ferro_get_bool`](crate::ferro_get_bool).
    pub get_bool: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, result: *mut bool) -> FerroStatus>,
    /// [`ferro_get_str`](crate::ferro_get_str).
    pub get_str: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus>,
    /// [`ferro_get_cstr`](crate::ferro_get_cstr).
    pub get_cstr: Option<unsafe extern "C" fn(object: FerroHandle, property: i64) -> *const c_char>,
    /// [`ferro_get_handle`](crate::ferro_get_handle).
    pub get_handle: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, result: *mut FerroHandle) -> FerroStatus>,
    /// [`ferro_get_f64_or`](crate::ferro_get_f64_or).
    pub get_f64_or: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, fallback: f64) -> f64>,
    /// [`ferro_get_i64_or`](crate::ferro_get_i64_or).
    pub get_i64_or: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, fallback: i64) -> i64>,
    /// [`ferro_get_bool_or`](crate::ferro_get_bool_or).
    pub get_bool_or: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, fallback: bool) -> bool>,
    /// [`ferro_get_cstr_or`](crate::ferro_get_cstr_or).
    pub get_cstr_or: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, fallback: *const c_char) -> *const c_char>,
    /// [`ferro_set_str16`](crate::ferro_set_str16).
    pub set_str16: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, text: *const u16, units: i64) -> FerroStatus>,
    /// [`ferro_list_new`](crate::ferro_list_new).
    pub list_new: Option<unsafe extern "C" fn(kind: i64) -> i64>,
    /// [`ferro_list_release`](crate::ferro_list_release).
    pub list_release: Option<unsafe extern "C" fn(list: i64) -> FerroStatus>,
    /// [`ferro_list_count`](crate::ferro_list_count).
    pub list_count: Option<unsafe extern "C" fn(list: i64) -> i64>,
    /// [`ferro_list_key`](crate::ferro_list_key).
    pub list_key: Option<unsafe extern "C" fn(list: i64, index: i64) -> i64>,
    /// [`ferro_list_text`](crate::ferro_list_text).
    pub list_text: Option<unsafe extern "C" fn(list: i64, index: i64) -> *const c_char>,
    /// [`ferro_list_insert`](crate::ferro_list_insert).
    pub list_insert: Option<unsafe extern "C" fn(list: i64, index: i64, keys: *const i64, count: i64) -> FerroStatus>,
    /// [`ferro_list_insert_key`](crate::ferro_list_insert_key).
    pub list_insert_key: Option<unsafe extern "C" fn(list: i64, index: i64, key: i64) -> FerroStatus>,
    /// [`ferro_list_insert_text`](crate::ferro_list_insert_text).
    pub list_insert_text: Option<unsafe extern "C" fn(list: i64, index: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_list_remove`](crate::ferro_list_remove).
    pub list_remove: Option<unsafe extern "C" fn(list: i64, index: i64, count: i64) -> FerroStatus>,
    /// [`ferro_list_replace`](crate::ferro_list_replace).
    pub list_replace: Option<unsafe extern "C" fn(list: i64, index: i64, key: i64) -> FerroStatus>,
    /// [`ferro_list_replace_text`](crate::ferro_list_replace_text).
    pub list_replace_text: Option<unsafe extern "C" fn(list: i64, index: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_list_move`](crate::ferro_list_move).
    pub list_move: Option<unsafe extern "C" fn(list: i64, from: i64, to: i64) -> FerroStatus>,
    /// [`ferro_list_reset`](crate::ferro_list_reset).
    pub list_reset: Option<unsafe extern "C" fn(list: i64, keys: *const i64, count: i64) -> FerroStatus>,
    /// [`ferro_items_set_list`](crate::ferro_items_set_list).
    pub items_set_list: Option<unsafe extern "C" fn(control: FerroHandle, list: i64) -> FerroStatus>,
    /// [`ferro_items_set_template`](crate::ferro_items_set_template).
    pub items_set_template: Option<unsafe extern "C" fn(control: FerroHandle, build: FerroTemplateFn, children: FerroChildrenFn, token: i64) -> FerroStatus>,
    /// [`ferro_selection_count`](crate::ferro_selection_count).
    pub selection_count: Option<unsafe extern "C" fn(control: FerroHandle) -> i64>,
    /// [`ferro_selection_index`](crate::ferro_selection_index).
    pub selection_index: Option<unsafe extern "C" fn(control: FerroHandle, n: i64) -> i64>,
    /// [`ferro_selection_select`](crate::ferro_selection_select).
    pub selection_select: Option<unsafe extern "C" fn(control: FerroHandle, index: i64) -> FerroStatus>,
    /// [`ferro_selection_deselect`](crate::ferro_selection_deselect).
    pub selection_deselect: Option<unsafe extern "C" fn(control: FerroHandle, index: i64) -> FerroStatus>,
    /// [`ferro_selection_clear`](crate::ferro_selection_clear).
    pub selection_clear: Option<unsafe extern "C" fn(control: FerroHandle) -> FerroStatus>,
    /// [`ferro_command_new`](crate::ferro_command_new).
    pub command_new: Option<unsafe extern "C" fn(execute: FerroCommandFn, can_execute: FerroCommandFn, token: i64) -> i64>,
    /// [`ferro_command_attach`](crate::ferro_command_attach).
    pub command_attach: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, command: i64) -> FerroStatus>,
    /// [`ferro_command_changed`](crate::ferro_command_changed).
    pub command_changed: Option<unsafe extern "C" fn(command: i64) -> FerroStatus>,
    /// [`ferro_command_release`](crate::ferro_command_release).
    pub command_release: Option<unsafe extern "C" fn(command: i64) -> FerroStatus>,
    /// [`ferro_log_set_sink`](crate::ferro_log_set_sink).
    pub log_set_sink: Option<unsafe extern "C" fn(function: FerroLogFn, token: i64, minimum_level: i64) -> FerroStatus>,
    /// [`ferro_last_error_location`](crate::ferro_last_error_location).
    pub last_error_location: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_devtools_attach`](crate::ferro_devtools_attach).
    pub devtools_attach: Option<unsafe extern "C" fn(element: FerroHandle, gesture: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_diagnostics_layout`](crate::ferro_diagnostics_layout).
    pub diagnostics_layout: Option<unsafe extern "C" fn(element: FerroHandle, passes: *mut i64, last_ms: *mut f64) -> FerroStatus>,
    /// [`ferro_diagnostics_set_overlays`](crate::ferro_diagnostics_set_overlays).
    pub diagnostics_set_overlays: Option<unsafe extern "C" fn(element: FerroHandle, overlays: i64) -> FerroStatus>,
    /// [`ferro_diagnostics_overlays`](crate::ferro_diagnostics_overlays).
    pub diagnostics_overlays: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_operation_status`](crate::ferro_operation_status).
    pub operation_status: Option<unsafe extern "C" fn(operation: i64) -> FerroStatus>,
    /// [`ferro_operation_on_complete`](crate::ferro_operation_on_complete).
    pub operation_on_complete: Option<unsafe extern "C" fn(operation: i64, function: FerroCompletionFn, token: i64) -> FerroStatus>,
    /// [`ferro_operation_on_complete_data`](crate::ferro_operation_on_complete_data).
    pub operation_on_complete_data: Option<unsafe extern "C" fn(operation: i64, function: FerroCompletionDataFn, user_data: *mut c_void, release: FerroReleaseFn) -> FerroStatus>,
    /// [`ferro_operation_on_progress`](crate::ferro_operation_on_progress).
    pub operation_on_progress: Option<unsafe extern "C" fn(operation: i64, function: FerroProgressFn, token: i64) -> FerroStatus>,
    /// [`ferro_operation_progress`](crate::ferro_operation_progress).
    pub operation_progress: Option<unsafe extern "C" fn(operation: i64) -> f64>,
    /// [`ferro_operation_cancel`](crate::ferro_operation_cancel).
    pub operation_cancel: Option<unsafe extern "C" fn(operation: i64) -> FerroStatus>,
    /// [`ferro_operation_release`](crate::ferro_operation_release).
    pub operation_release: Option<unsafe extern "C" fn(operation: i64) -> FerroStatus>,
    /// [`ferro_operation_error`](crate::ferro_operation_error).
    pub operation_error: Option<unsafe extern "C" fn(operation: i64) -> *const c_char>,
    /// [`ferro_operation_value`](crate::ferro_operation_value).
    pub operation_value: Option<unsafe extern "C" fn(operation: i64) -> i64>,
    /// [`ferro_operation_count`](crate::ferro_operation_count).
    pub operation_count: Option<unsafe extern "C" fn(operation: i64) -> i64>,
    /// [`ferro_operation_str`](crate::ferro_operation_str).
    pub operation_str: Option<unsafe extern "C" fn(operation: i64, index: i64, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus>,
    /// [`ferro_operation_cstr`](crate::ferro_operation_cstr).
    pub operation_cstr: Option<unsafe extern "C" fn(operation: i64, index: i64) -> *const c_char>,
    /// [`ferro_operation_bytes`](crate::ferro_operation_bytes).
    pub operation_bytes: Option<unsafe extern "C" fn(operation: i64, index: i64, data: *mut *const u8, length: *mut i64) -> FerroStatus>,
    /// [`ferro_operation_new`](crate::ferro_operation_new).
    pub operation_new: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_operation_set_progress`](crate::ferro_operation_set_progress).
    pub operation_set_progress: Option<unsafe extern "C" fn(operation: i64, progress: f64) -> FerroStatus>,
    /// [`ferro_operation_set_value`](crate::ferro_operation_set_value).
    pub operation_set_value: Option<unsafe extern "C" fn(operation: i64, value: i64) -> FerroStatus>,
    /// [`ferro_operation_add_str`](crate::ferro_operation_add_str).
    pub operation_add_str: Option<unsafe extern "C" fn(operation: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_operation_add_bytes`](crate::ferro_operation_add_bytes).
    pub operation_add_bytes: Option<unsafe extern "C" fn(operation: i64, data: *const u8, length: i64) -> FerroStatus>,
    /// [`ferro_operation_complete`](crate::ferro_operation_complete).
    pub operation_complete: Option<unsafe extern "C" fn(operation: i64, code: FerroStatus, message: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_pick_files`](crate::ferro_pick_files).
    pub pick_files: Option<unsafe extern "C" fn(element: FerroHandle, title: *const c_char, title_length: i64, filter: *const c_char, filter_length: i64, multiple: bool) -> i64>,
    /// [`ferro_pick_save_file`](crate::ferro_pick_save_file).
    pub pick_save_file: Option<unsafe extern "C" fn(element: FerroHandle, title: *const c_char, title_length: i64, filter: *const c_char, filter_length: i64, suggested_name: *const c_char, suggested_name_length: i64) -> i64>,
    /// [`ferro_pick_folders`](crate::ferro_pick_folders).
    pub pick_folders: Option<unsafe extern "C" fn(element: FerroHandle, title: *const c_char, title_length: i64, multiple: bool) -> i64>,
    /// [`ferro_launch_uri`](crate::ferro_launch_uri).
    pub launch_uri: Option<unsafe extern "C" fn(element: FerroHandle, uri: *const c_char, length: i64) -> i64>,
    /// [`ferro_launch_file`](crate::ferro_launch_file).
    pub launch_file: Option<unsafe extern "C" fn(element: FerroHandle, path: *const c_char, length: i64) -> i64>,
    /// [`ferro_notifications_supported`](crate::ferro_notifications_supported).
    pub notifications_supported: Option<unsafe extern "C" fn() -> bool>,
    /// [`ferro_notifications_register`](crate::ferro_notifications_register).
    pub notifications_register: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_notification_show`](crate::ferro_notification_show).
    pub notification_show: Option<unsafe extern "C" fn(title: *const c_char, title_length: i64, body: *const c_char, body_length: i64, arguments_text: *const c_char, arguments_length: i64) -> i64>,
    /// [`ferro_notification_remove`](crate::ferro_notification_remove).
    pub notification_remove: Option<unsafe extern "C" fn(notification: i64) -> FerroStatus>,
    /// [`ferro_notification_remove_all`](crate::ferro_notification_remove_all).
    pub notification_remove_all: Option<unsafe extern "C" fn() -> FerroStatus>,
    /// [`ferro_notification_on_invoked`](crate::ferro_notification_on_invoked).
    pub notification_on_invoked: Option<unsafe extern "C" fn(function: FerroPostFn, token: i64) -> FerroStatus>,
    /// [`ferro_notification_argument`](crate::ferro_notification_argument).
    pub notification_argument: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_notification_input`](crate::ferro_notification_input).
    pub notification_input: Option<unsafe extern "C" fn(key: *const c_char, length: i64) -> *const c_char>,
    /// [`ferro_screen_count`](crate::ferro_screen_count).
    pub screen_count: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_screen_primary`](crate::ferro_screen_primary).
    pub screen_primary: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_screen_of`](crate::ferro_screen_of).
    pub screen_of: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_screen_rect`](crate::ferro_screen_rect).
    pub screen_rect: Option<unsafe extern "C" fn(element: FerroHandle, index: i64, kind: i64, x: *mut i64, y: *mut i64, width: *mut i64, height: *mut i64) -> FerroStatus>,
    /// [`ferro_screen_scaling`](crate::ferro_screen_scaling).
    pub screen_scaling: Option<unsafe extern "C" fn(element: FerroHandle, index: i64) -> f64>,
    /// [`ferro_screens_on_changed`](crate::ferro_screens_on_changed).
    pub screens_on_changed: Option<unsafe extern "C" fn(element: FerroHandle, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_window_position`](crate::ferro_window_position).
    pub window_position: Option<unsafe extern "C" fn(window: FerroHandle, x: *mut i64, y: *mut i64) -> FerroStatus>,
    /// [`ferro_window_set_position`](crate::ferro_window_set_position).
    pub window_set_position: Option<unsafe extern "C" fn(window: FerroHandle, x: i64, y: i64) -> FerroStatus>,
    /// [`ferro_window_client_size`](crate::ferro_window_client_size).
    pub window_client_size: Option<unsafe extern "C" fn(element: FerroHandle, width: *mut f64, height: *mut f64, scaling: *mut f64) -> FerroStatus>,
    /// [`ferro_window_activate`](crate::ferro_window_activate).
    pub window_activate: Option<unsafe extern "C" fn(window: FerroHandle) -> FerroStatus>,
    /// [`ferro_window_on_event`](crate::ferro_window_on_event).
    pub window_on_event: Option<unsafe extern "C" fn(element: FerroHandle, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_window_on_closing`](crate::ferro_window_on_closing).
    pub window_on_closing: Option<unsafe extern "C" fn(window: FerroHandle, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_window_safe_area`](crate::ferro_window_safe_area).
    pub window_safe_area: Option<unsafe extern "C" fn(element: FerroHandle, left: *mut f64, top: *mut f64, right: *mut f64, bottom: *mut f64) -> FerroStatus>,
    /// [`ferro_window_set_title_bar`](crate::ferro_window_set_title_bar).
    pub window_set_title_bar: Option<unsafe extern "C" fn(window: FerroHandle, extend: bool, title_bar_height: f64) -> FerroStatus>,
    /// [`ferro_system_setting`](crate::ferro_system_setting).
    pub system_setting: Option<unsafe extern "C" fn(setting: i64) -> i64>,
    /// [`ferro_system_on_changed`](crate::ferro_system_on_changed).
    pub system_on_changed: Option<unsafe extern "C" fn(function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_theme_set_variant`](crate::ferro_theme_set_variant).
    pub theme_set_variant: Option<unsafe extern "C" fn(target: FerroHandle, variant: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_theme_variant`](crate::ferro_theme_variant).
    pub theme_variant: Option<unsafe extern "C" fn(target: FerroHandle) -> *const c_char>,
    /// [`ferro_theme_set_accent`](crate::ferro_theme_set_accent).
    pub theme_set_accent: Option<unsafe extern "C" fn(argb: i64) -> FerroStatus>,
    /// [`ferro_resource_set_color`](crate::ferro_resource_set_color).
    pub resource_set_color: Option<unsafe extern "C" fn(target: FerroHandle, key: *const c_char, length: i64, argb: i64) -> FerroStatus>,
    /// [`ferro_resource_set_f64`](crate::ferro_resource_set_f64).
    pub resource_set_f64: Option<unsafe extern "C" fn(target: FerroHandle, key: *const c_char, length: i64, value: f64) -> FerroStatus>,
    /// [`ferro_resource_set_str`](crate::ferro_resource_set_str).
    pub resource_set_str: Option<unsafe extern "C" fn(target: FerroHandle, key: *const c_char, length: i64, value: *const c_char, value_length: i64) -> FerroStatus>,
    /// [`ferro_resource_set_handle`](crate::ferro_resource_set_handle).
    pub resource_set_handle: Option<unsafe extern "C" fn(target: FerroHandle, key: *const c_char, length: i64, object: FerroHandle) -> FerroStatus>,
    /// [`ferro_resource_remove`](crate::ferro_resource_remove).
    pub resource_remove: Option<unsafe extern "C" fn(target: FerroHandle, key: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_resources_add_dictionary`](crate::ferro_resources_add_dictionary).
    pub resources_add_dictionary: Option<unsafe extern "C" fn(target: FerroHandle, dictionary: FerroHandle, variant: *const c_char, variant_length: i64) -> FerroStatus>,
    /// [`ferro_resources_remove_dictionary`](crate::ferro_resources_remove_dictionary).
    pub resources_remove_dictionary: Option<unsafe extern "C" fn(target: FerroHandle, dictionary: FerroHandle, variant: *const c_char, variant_length: i64) -> FerroStatus>,
    /// [`ferro_resource_find_color`](crate::ferro_resource_find_color).
    pub resource_find_color: Option<unsafe extern "C" fn(element: FerroHandle, key: *const c_char, length: i64, argb: *mut i64) -> FerroStatus>,
    /// [`ferro_resource_find_f64`](crate::ferro_resource_find_f64).
    pub resource_find_f64: Option<unsafe extern "C" fn(element: FerroHandle, key: *const c_char, length: i64, value: *mut f64) -> FerroStatus>,
    /// [`ferro_resource_find_handle`](crate::ferro_resource_find_handle).
    pub resource_find_handle: Option<unsafe extern "C" fn(element: FerroHandle, key: *const c_char, length: i64, object: *mut FerroHandle) -> FerroStatus>,
    /// [`ferro_theme_on_changed`](crate::ferro_theme_on_changed).
    pub theme_on_changed: Option<unsafe extern "C" fn(element: FerroHandle, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_style_class_add`](crate::ferro_style_class_add).
    pub style_class_add: Option<unsafe extern "C" fn(element: FerroHandle, name: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_style_class_remove`](crate::ferro_style_class_remove).
    pub style_class_remove: Option<unsafe extern "C" fn(element: FerroHandle, name: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_style_class_has`](crate::ferro_style_class_has).
    pub style_class_has: Option<unsafe extern "C" fn(element: FerroHandle, name: *const c_char, length: i64) -> bool>,
    /// [`ferro_pseudo_class_set`](crate::ferro_pseudo_class_set).
    pub pseudo_class_set: Option<unsafe extern "C" fn(element: FerroHandle, name: *const c_char, length: i64, value: bool) -> FerroStatus>,
    /// [`ferro_styles_add`](crate::ferro_styles_add).
    pub styles_add: Option<unsafe extern "C" fn(target: FerroHandle, styles: FerroHandle) -> FerroStatus>,
    /// [`ferro_styles_remove`](crate::ferro_styles_remove).
    pub styles_remove: Option<unsafe extern "C" fn(target: FerroHandle, styles: FerroHandle) -> FerroStatus>,
    /// [`ferro_data_new`](crate::ferro_data_new).
    pub data_new: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_data_add_text`](crate::ferro_data_add_text).
    pub data_add_text: Option<unsafe extern "C" fn(data: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_data_add_bytes`](crate::ferro_data_add_bytes).
    pub data_add_bytes: Option<unsafe extern "C" fn(data: i64, kind: i64, name: *const c_char, name_length: i64, bytes: *const u8, length: i64) -> FerroStatus>,
    /// [`ferro_data_add_file`](crate::ferro_data_add_file).
    pub data_add_file: Option<unsafe extern "C" fn(data: i64, path: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_data_format_count`](crate::ferro_data_format_count).
    pub data_format_count: Option<unsafe extern "C" fn(data: i64) -> i64>,
    /// [`ferro_data_format`](crate::ferro_data_format).
    pub data_format: Option<unsafe extern "C" fn(data: i64, index: i64) -> *const c_char>,
    /// [`ferro_data_format_kind`](crate::ferro_data_format_kind).
    pub data_format_kind: Option<unsafe extern "C" fn(data: i64, index: i64) -> i64>,
    /// [`ferro_data_contains`](crate::ferro_data_contains).
    pub data_contains: Option<unsafe extern "C" fn(data: i64, kind: i64, name: *const c_char, length: i64) -> bool>,
    /// [`ferro_data_text`](crate::ferro_data_text).
    pub data_text: Option<unsafe extern "C" fn(data: i64) -> *const c_char>,
    /// [`ferro_data_bytes`](crate::ferro_data_bytes).
    pub data_bytes: Option<unsafe extern "C" fn(data: i64, kind: i64, name: *const c_char, name_length: i64, bytes: *mut *const u8, length: *mut i64) -> FerroStatus>,
    /// [`ferro_data_file_count`](crate::ferro_data_file_count).
    pub data_file_count: Option<unsafe extern "C" fn(data: i64) -> i64>,
    /// [`ferro_data_file`](crate::ferro_data_file).
    pub data_file: Option<unsafe extern "C" fn(data: i64, index: i64) -> *const c_char>,
    /// [`ferro_data_release`](crate::ferro_data_release).
    pub data_release: Option<unsafe extern "C" fn(data: i64) -> FerroStatus>,
    /// [`ferro_clipboard_get_text`](crate::ferro_clipboard_get_text).
    pub clipboard_get_text: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_clipboard_get_bytes`](crate::ferro_clipboard_get_bytes).
    pub clipboard_get_bytes: Option<unsafe extern "C" fn(element: FerroHandle, kind: i64, name: *const c_char, length: i64) -> i64>,
    /// [`ferro_clipboard_get_files`](crate::ferro_clipboard_get_files).
    pub clipboard_get_files: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_clipboard_get_formats`](crate::ferro_clipboard_get_formats).
    pub clipboard_get_formats: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_clipboard_set`](crate::ferro_clipboard_set).
    pub clipboard_set: Option<unsafe extern "C" fn(element: FerroHandle, data: i64) -> i64>,
    /// [`ferro_clipboard_set_text`](crate::ferro_clipboard_set_text).
    pub clipboard_set_text: Option<unsafe extern "C" fn(element: FerroHandle, text: *const c_char, length: i64) -> i64>,
    /// [`ferro_clipboard_clear`](crate::ferro_clipboard_clear).
    pub clipboard_clear: Option<unsafe extern "C" fn(element: FerroHandle) -> i64>,
    /// [`ferro_drag_start`](crate::ferro_drag_start).
    pub drag_start: Option<unsafe extern "C" fn(data: i64, allowed_effects: i64) -> i64>,
    /// [`ferro_drag_allow`](crate::ferro_drag_allow).
    pub drag_allow: Option<unsafe extern "C" fn(element: FerroHandle, allow: bool) -> FerroStatus>,
    /// [`ferro_event_drag_data`](crate::ferro_event_drag_data).
    pub event_drag_data: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_event_drag_effects`](crate::ferro_event_drag_effects).
    pub event_drag_effects: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_event_set_drag_effects`](crate::ferro_event_set_drag_effects).
    pub event_set_drag_effects: Option<unsafe extern "C" fn(effects: i64) -> FerroStatus>,
    /// [`ferro_release_any`](crate::ferro_release_any).
    pub release_any: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_release_drain`](crate::ferro_release_drain).
    pub release_drain: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_release_pending`](crate::ferro_release_pending).
    pub release_pending: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_weak_new`](crate::ferro_weak_new).
    pub weak_new: Option<unsafe extern "C" fn(object: FerroHandle) -> i64>,
    /// [`ferro_weak_get`](crate::ferro_weak_get).
    pub weak_get: Option<unsafe extern "C" fn(weak: i64) -> FerroHandle>,
    /// [`ferro_weak_free`](crate::ferro_weak_free).
    pub weak_free: Option<unsafe extern "C" fn(weak: i64) -> FerroStatus>,
    /// [`ferro_wrapper_set`](crate::ferro_wrapper_set).
    pub wrapper_set: Option<unsafe extern "C" fn(object: FerroHandle, data: *mut c_void, destroy: FerroReleaseFn) -> FerroStatus>,
    /// [`ferro_wrapper_get`](crate::ferro_wrapper_get).
    pub wrapper_get: Option<unsafe extern "C" fn(object: FerroHandle) -> *mut c_void>,
    /// [`ferro_handle_count`](crate::ferro_handle_count).
    pub handle_count: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_handle_counts`](crate::ferro_handle_counts).
    pub handle_counts: Option<unsafe extern "C" fn(capacity: i64, types: *mut i64, counts: *mut i64) -> i64>,
    /// [`ferro_asset_scheme`](crate::ferro_asset_scheme).
    pub asset_scheme: Option<unsafe extern "C" fn(scheme: *const c_char, length: i64, loader: FerroAssetFn, token: i64) -> FerroStatus>,
    /// [`ferro_asset_add_bytes`](crate::ferro_asset_add_bytes).
    pub asset_add_bytes: Option<unsafe extern "C" fn(request: i64, data: *const u8, length: i64) -> FerroStatus>,
    /// [`ferro_asset_add_borrowed`](crate::ferro_asset_add_borrowed).
    pub asset_add_borrowed: Option<unsafe extern "C" fn(request: i64, data: *const u8, length: i64, release: FerroReleaseFn, user_data: *mut c_void) -> FerroStatus>,
    /// [`ferro_asset_complete`](crate::ferro_asset_complete).
    pub asset_complete: Option<unsafe extern "C" fn(request: i64, code: FerroStatus, message: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_asset_fetch`](crate::ferro_asset_fetch).
    pub asset_fetch: Option<unsafe extern "C" fn(uri: *const c_char, length: i64, done: FerroAssetDoneFn, token: i64) -> i64>,
    /// [`ferro_asset_evict`](crate::ferro_asset_evict).
    pub asset_evict: Option<unsafe extern "C" fn(uri: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_app_frames_from_host`](crate::ferro_app_frames_from_host).
    pub app_frames_from_host: Option<unsafe extern "C" fn(request: FerroWakeFn, token: i64) -> FerroStatus>,
    /// [`ferro_app_frame`](crate::ferro_app_frame).
    pub app_frame: Option<unsafe extern "C" fn(time_us: i64) -> i64>,
    /// [`ferro_app_wants_frame`](crate::ferro_app_wants_frame).
    pub app_wants_frame: Option<unsafe extern "C" fn() -> bool>,
    /// [`ferro_app_set_clock`](crate::ferro_app_set_clock).
    pub app_set_clock: Option<unsafe extern "C" fn(clock: FerroClockFn, token: i64) -> FerroStatus>,
    /// [`ferro_compiled_load`](crate::ferro_compiled_load).
    pub compiled_load: Option<unsafe extern "C" fn(uri: *const c_char, length: i64, names: *const *const c_char, count: i64, elements: *mut FerroHandle) -> FerroHandle>,
    /// [`ferro_buffer_lock`](crate::ferro_buffer_lock).
    pub buffer_lock: Option<unsafe extern "C" fn(object: FerroHandle, access: i32, buffer: *mut FerroBuffer) -> i64>,
    /// [`ferro_buffer_field`](crate::ferro_buffer_field).
    pub buffer_field: Option<unsafe extern "C" fn(lock: i64, field: i32) -> i64>,
    /// [`ferro_buffer_release`](crate::ferro_buffer_release).
    pub buffer_release: Option<unsafe extern "C" fn(lock: i64) -> FerroStatus>,
    /// [`ferro_buffer_generation`](crate::ferro_buffer_generation).
    pub buffer_generation: Option<unsafe extern "C" fn(object: FerroHandle) -> i64>,
    /// [`ferro_buffer_read`](crate::ferro_buffer_read).
    pub buffer_read: Option<unsafe extern "C" fn(object: FerroHandle, x: i32, y: i32, width: i32, height: i32, stride: i32, pixels: *mut u8, capacity: i64) -> FerroStatus>,
    /// [`ferro_buffer_write`](crate::ferro_buffer_write).
    pub buffer_write: Option<unsafe extern "C" fn(object: FerroHandle, x: i32, y: i32, width: i32, height: i32, stride: i32, pixels: *const u8, length: i64) -> FerroStatus>,
    /// [`ferro_bitmap_create`](crate::ferro_bitmap_create).
    pub bitmap_create: Option<unsafe extern "C" fn(width: i32, height: i32, format: i32, alpha: i32) -> FerroHandle>,
    /// [`ferro_bitmap_from_pixels`](crate::ferro_bitmap_from_pixels).
    pub bitmap_from_pixels: Option<unsafe extern "C" fn(width: i32, height: i32, format: i32, alpha: i32, stride: i32, pixels: *const u8, length: i64) -> FerroHandle>,
    /// [`ferro_bitmap_decode`](crate::ferro_bitmap_decode).
    pub bitmap_decode: Option<unsafe extern "C" fn(data: *const u8, length: i64, flags: i32) -> FerroHandle>,
    /// [`ferro_bitmap_pixel_width`](crate::ferro_bitmap_pixel_width).
    pub bitmap_pixel_width: Option<unsafe extern "C" fn(bitmap: FerroHandle) -> i64>,
    /// [`ferro_bitmap_pixel_height`](crate::ferro_bitmap_pixel_height).
    pub bitmap_pixel_height: Option<unsafe extern "C" fn(bitmap: FerroHandle) -> i64>,
    /// [`ferro_bitmap_native_format`](crate::ferro_bitmap_native_format).
    pub bitmap_native_format: Option<unsafe extern "C" fn() -> i64>,
    /// [`ferro_draw_image`](crate::ferro_draw_image).
    pub draw_image: Option<unsafe extern "C" fn(context: i64, image: FerroHandle, source_x: f64, source_y: f64, source_width: f64, source_height: f64, x: f64, y: f64, width: f64, height: f64, interpolation: i32) -> FerroStatus>,
    /// [`ferro_draw_linear_gradient`](crate::ferro_draw_linear_gradient).
    pub draw_linear_gradient: Option<unsafe extern "C" fn(x1: f64, y1: f64, x2: f64, y2: f64, stops: *const FerroGradientStop, count: i32, spread: i32) -> i64>,
    /// [`ferro_draw_radial_gradient`](crate::ferro_draw_radial_gradient).
    pub draw_radial_gradient: Option<unsafe extern "C" fn(center_x: f64, center_y: f64, radius_x: f64, radius_y: f64, origin_x: f64, origin_y: f64, stops: *const FerroGradientStop, count: i32, spread: i32) -> i64>,
    /// [`ferro_draw_conic_gradient`](crate::ferro_draw_conic_gradient).
    pub draw_conic_gradient: Option<unsafe extern "C" fn(center_x: f64, center_y: f64, angle: f64, stops: *const FerroGradientStop, count: i32, spread: i32) -> i64>,
    /// [`ferro_draw_brush_object`](crate::ferro_draw_brush_object).
    pub draw_brush_object: Option<unsafe extern "C" fn(brush: FerroHandle) -> i64>,
    /// [`ferro_draw_stroke`](crate::ferro_draw_stroke).
    pub draw_stroke: Option<unsafe extern "C" fn(brush: i64, thickness: f64, cap: i32, join: i32, miter_limit: f64, dashes: *const f64, dash_count: i32, dash_offset: f64) -> i64>,
    /// [`ferro_path_begin`](crate::ferro_path_begin).
    pub path_begin: Option<unsafe extern "C" fn(fill_rule: i32) -> i64>,
    /// [`ferro_path_figure`](crate::ferro_path_figure).
    pub path_figure: Option<unsafe extern "C" fn(path: i64, x: f64, y: f64, filled: bool) -> FerroStatus>,
    /// [`ferro_path_line_to`](crate::ferro_path_line_to).
    pub path_line_to: Option<unsafe extern "C" fn(path: i64, x: f64, y: f64) -> FerroStatus>,
    /// [`ferro_path_quadratic_to`](crate::ferro_path_quadratic_to).
    pub path_quadratic_to: Option<unsafe extern "C" fn(path: i64, control_x: f64, control_y: f64, x: f64, y: f64) -> FerroStatus>,
    /// [`ferro_path_cubic_to`](crate::ferro_path_cubic_to).
    pub path_cubic_to: Option<unsafe extern "C" fn(path: i64, control1_x: f64, control1_y: f64, control2_x: f64, control2_y: f64, x: f64, y: f64) -> FerroStatus>,
    /// [`ferro_path_arc_to`](crate::ferro_path_arc_to).
    pub path_arc_to: Option<unsafe extern "C" fn(path: i64, x: f64, y: f64, radius_x: f64, radius_y: f64, rotation: f64, large_arc: bool, clockwise: bool) -> FerroStatus>,
    /// [`ferro_path_end_figure`](crate::ferro_path_end_figure).
    pub path_end_figure: Option<unsafe extern "C" fn(path: i64, closed: bool) -> FerroStatus>,
    /// [`ferro_path_finish`](crate::ferro_path_finish).
    pub path_finish: Option<unsafe extern "C" fn(path: i64) -> FerroHandle>,
    /// [`ferro_geometry_rectangle`](crate::ferro_geometry_rectangle).
    pub geometry_rectangle: Option<unsafe extern "C" fn(x: f64, y: f64, width: f64, height: f64, radius_x: f64, radius_y: f64) -> FerroHandle>,
    /// [`ferro_geometry_ellipse`](crate::ferro_geometry_ellipse).
    pub geometry_ellipse: Option<unsafe extern "C" fn(x: f64, y: f64, width: f64, height: f64) -> FerroHandle>,
    /// [`ferro_geometry_combine`](crate::ferro_geometry_combine).
    pub geometry_combine: Option<unsafe extern "C" fn(first: FerroHandle, second: FerroHandle, mode: i32) -> FerroHandle>,
    /// [`ferro_geometry_stroke_bounds`](crate::ferro_geometry_stroke_bounds).
    pub geometry_stroke_bounds: Option<unsafe extern "C" fn(geometry: FerroHandle, pen: i64, bounds: *mut FerroRect) -> FerroStatus>,
    /// [`ferro_geometry_contains`](crate::ferro_geometry_contains).
    pub geometry_contains: Option<unsafe extern "C" fn(geometry: FerroHandle, x: f64, y: f64) -> i32>,
    /// [`ferro_geometry_stroke_contains`](crate::ferro_geometry_stroke_contains).
    pub geometry_stroke_contains: Option<unsafe extern "C" fn(geometry: FerroHandle, pen: i64, x: f64, y: f64) -> i32>,
    /// [`ferro_draw_geometry`](crate::ferro_draw_geometry).
    pub draw_geometry: Option<unsafe extern "C" fn(context: i64, geometry: FerroHandle, brush: i64, pen: i64) -> FerroStatus>,
    /// [`ferro_draw_push_geometry_clip`](crate::ferro_draw_push_geometry_clip).
    pub draw_push_geometry_clip: Option<unsafe extern "C" fn(context: i64, geometry: FerroHandle) -> FerroStatus>,
    /// [`ferro_draw_shadow`](crate::ferro_draw_shadow).
    pub draw_shadow: Option<unsafe extern "C" fn(context: i64, x: f64, y: f64, width: f64, height: f64, radius: f64, brush: i64, argb: i64, offset_x: f64, offset_y: f64, blur: f64, spread: f64, inset: bool) -> FerroStatus>,
    /// [`ferro_draw_push_blur`](crate::ferro_draw_push_blur).
    pub draw_push_blur: Option<unsafe extern "C" fn(context: i64, radius: f64, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_draw_push_drop_shadow`](crate::ferro_draw_push_drop_shadow).
    pub draw_push_drop_shadow: Option<unsafe extern "C" fn(context: i64, offset_x: f64, offset_y: f64, blur: f64, argb: i64, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_text_layout_create`](crate::ferro_text_layout_create).
    pub text_layout_create: Option<unsafe extern "C" fn(text: *const c_char, length: i64, family: *const c_char, family_length: i64, size: f64, weight: i32, style: i32) -> FerroHandle>,
    /// [`ferro_text_layout_set_max_size`](crate::ferro_text_layout_set_max_size).
    pub text_layout_set_max_size: Option<unsafe extern "C" fn(layout: FerroHandle, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_text_layout_set_wrapping`](crate::ferro_text_layout_set_wrapping).
    pub text_layout_set_wrapping: Option<unsafe extern "C" fn(layout: FerroHandle, wrapping: i32) -> FerroStatus>,
    /// [`ferro_text_layout_set_trimming`](crate::ferro_text_layout_set_trimming).
    pub text_layout_set_trimming: Option<unsafe extern "C" fn(layout: FerroHandle, trimming: i32) -> FerroStatus>,
    /// [`ferro_text_layout_set_alignment`](crate::ferro_text_layout_set_alignment).
    pub text_layout_set_alignment: Option<unsafe extern "C" fn(layout: FerroHandle, alignment: i32) -> FerroStatus>,
    /// [`ferro_text_layout_set_lines`](crate::ferro_text_layout_set_lines).
    pub text_layout_set_lines: Option<unsafe extern "C" fn(layout: FerroHandle, line_height: f64, max_lines: i32) -> FerroStatus>,
    /// [`ferro_text_layout_set_brush`](crate::ferro_text_layout_set_brush).
    pub text_layout_set_brush: Option<unsafe extern "C" fn(layout: FerroHandle, brush: i64) -> FerroStatus>,
    /// [`ferro_text_layout_metrics`](crate::ferro_text_layout_metrics).
    pub text_layout_metrics: Option<unsafe extern "C" fn(layout: FerroHandle, metrics: *mut FerroTextMetrics) -> FerroStatus>,
    /// [`ferro_text_layout_width`](crate::ferro_text_layout_width).
    pub text_layout_width: Option<unsafe extern "C" fn(layout: FerroHandle) -> f64>,
    /// [`ferro_text_layout_height`](crate::ferro_text_layout_height).
    pub text_layout_height: Option<unsafe extern "C" fn(layout: FerroHandle) -> f64>,
    /// [`ferro_text_layout_line`](crate::ferro_text_layout_line).
    pub text_layout_line: Option<unsafe extern "C" fn(layout: FerroHandle, index: i64, line: *mut FerroTextLine) -> FerroStatus>,
    /// [`ferro_text_layout_hit_test`](crate::ferro_text_layout_hit_test).
    pub text_layout_hit_test: Option<unsafe extern "C" fn(layout: FerroHandle, x: f64, y: f64, flags: *mut i32) -> i64>,
    /// [`ferro_text_layout_caret_rect`](crate::ferro_text_layout_caret_rect).
    pub text_layout_caret_rect: Option<unsafe extern "C" fn(layout: FerroHandle, offset: i64, rect: *mut FerroRect) -> FerroStatus>,
    /// [`ferro_text_layout_range_rects`](crate::ferro_text_layout_range_rects).
    pub text_layout_range_rects: Option<unsafe extern "C" fn(layout: FerroHandle, start: i64, length: i64, rects: *mut FerroRect, capacity: i64) -> i64>,
    /// [`ferro_text_measure`](crate::ferro_text_measure).
    pub text_measure: Option<unsafe extern "C" fn(text: *const c_char, length: i64, size: f64, width: *mut f64, height: *mut f64) -> FerroStatus>,
    /// [`ferro_draw_text_layout`](crate::ferro_draw_text_layout).
    pub draw_text_layout: Option<unsafe extern "C" fn(context: i64, layout: FerroHandle, x: f64, y: f64) -> FerroStatus>,
    /// [`ferro_subscribe_routes`](crate::ferro_subscribe_routes).
    pub subscribe_routes: Option<unsafe extern "C" fn(object: FerroHandle, event: i64, routes: i32, handled_too: bool, function: FerroEventFn, token: i64) -> i64>,
    /// [`ferro_class_on_input`](crate::ferro_class_on_input).
    pub class_on_input: Option<unsafe extern "C" fn(class_id: i64, callback: FerroInputFn) -> FerroStatus>,
    /// [`ferro_class_set_text_input`](crate::ferro_class_set_text_input).
    pub class_set_text_input: Option<unsafe extern "C" fn(class_id: i64, enabled: bool) -> FerroStatus>,
    /// [`ferro_text_input_set_caret`](crate::ferro_text_input_set_caret).
    pub text_input_set_caret: Option<unsafe extern "C" fn(object: FerroHandle, x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_event_value`](crate::ferro_event_value).
    pub event_value: Option<unsafe extern "C" fn(field: i32) -> f64>,
    /// [`ferro_event_text`](crate::ferro_event_text).
    pub event_text: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_event_set_handled`](crate::ferro_event_set_handled).
    pub event_set_handled: Option<unsafe extern "C" fn(handled: bool) -> FerroStatus>,
    /// [`ferro_event_source`](crate::ferro_event_source).
    pub event_source: Option<unsafe extern "C" fn() -> FerroHandle>,
    /// [`ferro_event_capture`](crate::ferro_event_capture).
    pub event_capture: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_focus_move`](crate::ferro_focus_move).
    pub focus_move: Option<unsafe extern "C" fn(from: FerroHandle, direction: i32) -> FerroStatus>,
    /// [`ferro_automation_result`](crate::ferro_automation_result).
    pub automation_result: Option<unsafe extern "C" fn(value: f64) -> FerroStatus>,
    /// [`ferro_automation_result_text`](crate::ferro_automation_result_text).
    pub automation_result_text: Option<unsafe extern "C" fn(text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_automation_result_rect`](crate::ferro_automation_result_rect).
    pub automation_result_rect: Option<unsafe extern "C" fn(x: f64, y: f64, width: f64, height: f64) -> FerroStatus>,
    /// [`ferro_automation_text`](crate::ferro_automation_text).
    pub automation_text: Option<unsafe extern "C" fn() -> *const c_char>,
    /// [`ferro_class_set_automation`](crate::ferro_class_set_automation).
    pub class_set_automation: Option<unsafe extern "C" fn(class_id: i64, control_type: i32, patterns: i64, callback: FerroAutomationFn) -> FerroStatus>,
    /// [`ferro_automation_changed`](crate::ferro_automation_changed).
    pub automation_changed: Option<unsafe extern "C" fn(object: FerroHandle, query: i32) -> FerroStatus>,
    /// [`ferro_automation_announce`](crate::ferro_automation_announce).
    pub automation_announce: Option<unsafe extern "C" fn(object: FerroHandle, text: *const c_char, length: i64, politeness: i32) -> FerroStatus>,
    /// [`ferro_animation_create`](crate::ferro_animation_create).
    pub animation_create: Option<unsafe extern "C" fn(duration: f64) -> FerroHandle>,
    /// [`ferro_animation_key_frame`](crate::ferro_animation_key_frame).
    pub animation_key_frame: Option<unsafe extern "C" fn(animation: FerroHandle, cue: f64, property: i64, value: f64) -> FerroStatus>,
    /// [`ferro_animation_key_frame_str`](crate::ferro_animation_key_frame_str).
    pub animation_key_frame_str: Option<unsafe extern "C" fn(animation: FerroHandle, cue: f64, property: i64, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_animation_set_easing`](crate::ferro_animation_set_easing).
    pub animation_set_easing: Option<unsafe extern "C" fn(animation: FerroHandle, easing: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_animation_set_timing`](crate::ferro_animation_set_timing).
    pub animation_set_timing: Option<unsafe extern "C" fn(animation: FerroHandle, delay: f64, iterations: i64, direction: i32, fill: i32, speed: f64) -> FerroStatus>,
    /// [`ferro_animation_start`](crate::ferro_animation_start).
    pub animation_start: Option<unsafe extern "C" fn(animation: FerroHandle, target: FerroHandle, on_complete: FerroAnimationFn, token: i64) -> i64>,
    /// [`ferro_animation_pause`](crate::ferro_animation_pause).
    pub animation_pause: Option<unsafe extern "C" fn(run: i64) -> FerroStatus>,
    /// [`ferro_animation_resume`](crate::ferro_animation_resume).
    pub animation_resume: Option<unsafe extern "C" fn(run: i64) -> FerroStatus>,
    /// [`ferro_animation_seek`](crate::ferro_animation_seek).
    pub animation_seek: Option<unsafe extern "C" fn(run: i64, position: f64) -> FerroStatus>,
    /// [`ferro_animation_stop`](crate::ferro_animation_stop).
    pub animation_stop: Option<unsafe extern "C" fn(run: i64) -> FerroStatus>,
    /// [`ferro_animation_clock_manual`](crate::ferro_animation_clock_manual).
    pub animation_clock_manual: Option<unsafe extern "C" fn(enabled: bool) -> FerroStatus>,
    /// [`ferro_animation_clock_advance`](crate::ferro_animation_clock_advance).
    pub animation_clock_advance: Option<unsafe extern "C" fn(seconds: f64) -> FerroStatus>,
    /// [`ferro_animation_clock_attach`](crate::ferro_animation_clock_attach).
    pub animation_clock_attach: Option<unsafe extern "C" fn(object: FerroHandle, attach: bool) -> FerroStatus>,
    /// [`ferro_transition_add`](crate::ferro_transition_add).
    pub transition_add: Option<unsafe extern "C" fn(object: FerroHandle, property: i64, duration: f64, delay: f64, easing: *const c_char, easing_length: i64) -> FerroStatus>,
    /// [`ferro_transition_clear`](crate::ferro_transition_clear).
    pub transition_clear: Option<unsafe extern "C" fn(object: FerroHandle) -> FerroStatus>,
    /// [`ferro_composition_animate`](crate::ferro_composition_animate).
    pub composition_animate: Option<unsafe extern "C" fn(object: FerroHandle, property: *const c_char, length: i64, keys: *const f64, values: *const f64, count: i32, duration: f64, iterations: i32, easing: *const c_char, easing_length: i64) -> FerroStatus>,
    /// [`ferro_composition_stop`](crate::ferro_composition_stop).
    pub composition_stop: Option<unsafe extern "C" fn(object: FerroHandle, property: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_window_capture_png`](crate::ferro_window_capture_png).
    pub window_capture_png: Option<unsafe extern "C" fn(window: FerroHandle, path: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_app_set_name`](crate::ferro_app_set_name).
    pub app_set_name: Option<unsafe extern "C" fn(name: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_headless_init`](crate::ferro_headless_init).
    pub headless_init: Option<unsafe extern "C" fn(theme: i32, accent: i64) -> FerroStatus>,
    /// [`ferro_headless_resize`](crate::ferro_headless_resize).
    pub headless_resize: Option<unsafe extern "C" fn(window: FerroHandle, width: f64, height: f64, scale: f64) -> FerroStatus>,
    /// [`ferro_headless_render`](crate::ferro_headless_render).
    pub headless_render: Option<unsafe extern "C" fn(window: FerroHandle) -> i64>,
    /// [`ferro_headless_advance`](crate::ferro_headless_advance).
    pub headless_advance: Option<unsafe extern "C" fn(seconds: f64) -> FerroStatus>,
    /// [`ferro_headless_time`](crate::ferro_headless_time).
    pub headless_time: Option<unsafe extern "C" fn() -> f64>,
    /// [`ferro_headless_pointer`](crate::ferro_headless_pointer).
    pub headless_pointer: Option<unsafe extern "C" fn(window: FerroHandle, action: i32, x: f64, y: f64, button: i64, modifiers: i64) -> FerroStatus>,
    /// [`ferro_headless_wheel`](crate::ferro_headless_wheel).
    pub headless_wheel: Option<unsafe extern "C" fn(window: FerroHandle, x: f64, y: f64, delta_x: f64, delta_y: f64, modifiers: i64) -> FerroStatus>,
    /// [`ferro_headless_touch`](crate::ferro_headless_touch).
    pub headless_touch: Option<unsafe extern "C" fn(window: FerroHandle, action: i32, contact: i64, x: f64, y: f64, modifiers: i64) -> FerroStatus>,
    /// [`ferro_headless_key`](crate::ferro_headless_key).
    pub headless_key: Option<unsafe extern "C" fn(window: FerroHandle, action: i32, key: i64, physical_key: i64, modifiers: i64, device: i64) -> FerroStatus>,
    /// [`ferro_headless_text`](crate::ferro_headless_text).
    pub headless_text: Option<unsafe extern "C" fn(window: FerroHandle, text: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_headless_focused`](crate::ferro_headless_focused).
    pub headless_focused: Option<unsafe extern "C" fn(window: FerroHandle, focused: *mut FerroHandle) -> FerroStatus>,
    /// [`ferro_headless_accessibility`](crate::ferro_headless_accessibility).
    pub headless_accessibility: Option<unsafe extern "C" fn(window: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus>,
    /// [`ferro_headless_png_write`](crate::ferro_headless_png_write).
    pub headless_png_write: Option<unsafe extern "C" fn(object: FerroHandle, path: *const c_char, length: i64) -> FerroStatus>,
    /// [`ferro_headless_png_encode`](crate::ferro_headless_png_encode).
    pub headless_png_encode: Option<unsafe extern "C" fn(object: FerroHandle, data: *mut u8, capacity: i64, length: *mut i64) -> FerroStatus>,
    /// [`ferro_headless_png_read`](crate::ferro_headless_png_read).
    pub headless_png_read: Option<unsafe extern "C" fn(path: *const c_char, length: i64) -> FerroHandle>,
    /// [`ferro_headless_capture`](crate::ferro_headless_capture).
    pub headless_capture: Option<unsafe extern "C" fn(element: FerroHandle, scale: f64) -> FerroHandle>,
    /// [`ferro_headless_compare`](crate::ferro_headless_compare).
    pub headless_compare: Option<unsafe extern "C" fn(actual: FerroHandle, expected: FerroHandle, tolerance: i32, diff: *mut FerroHandle) -> i64>,
    /// [`ferro_focus_set_adorner`](crate::ferro_focus_set_adorner).
    pub focus_set_adorner: Option<unsafe extern "C" fn(control: FerroHandle, build: FerroFocusAdornerFn, user_data: *mut c_void, release: FerroReleaseFn) -> FerroStatus>,
    /// [`ferro_window_compare_frame`](crate::ferro_window_compare_frame).
    pub window_compare_frame: Option<unsafe extern "C" fn(window: FerroHandle, reference: FerroHandle, tolerance: i32, differing_pixels: *mut i64, total_pixels: *mut i64, diff_x: *mut i32, diff_y: *mut i32, diff_width: *mut i32, diff_height: *mut i32, diff_image: *mut FerroHandle) -> FerroStatus>,
    /// [`ferro_headless_set_text`](crate::ferro_headless_set_text).
    pub headless_set_text: Option<unsafe extern "C" fn(contrast: f64, gamma: f64, outlines: i32) -> FerroStatus>,
    /// [`ferro_view_create_external_dx12`](crate::ferro_view_create_external_dx12).
    pub view_create_external_dx12: Option<unsafe extern "C" fn(device: *mut c_void, command_queue: *mut c_void, width_px: i32, height_px: i32, dpi_scale: f64) -> FerroHandle>,
    /// [`ferro_view_create_external_vulkan`](crate::ferro_view_create_external_vulkan).
    pub view_create_external_vulkan: Option<unsafe extern "C" fn(device: *mut c_void, queue: *mut c_void, width_px: i32, height_px: i32, dpi_scale: f64) -> FerroHandle>,
    /// [`ferro_view_create_external_metal`](crate::ferro_view_create_external_metal).
    pub view_create_external_metal: Option<unsafe extern "C" fn(device: *mut c_void, command_queue: *mut c_void, width_px: i32, height_px: i32, dpi_scale: f64) -> FerroHandle>,
    /// [`ferro_view_create_external_wgpu`](crate::ferro_view_create_external_wgpu).
    pub view_create_external_wgpu: Option<unsafe extern "C" fn(device: *mut c_void, queue: *mut c_void, width_px: i32, height_px: i32, dpi_scale: f64) -> FerroHandle>,
    /// [`ferro_view_create_offscreen_rgba`](crate::ferro_view_create_offscreen_rgba).
    pub view_create_offscreen_rgba: Option<unsafe extern "C" fn(width_px: i32, height_px: i32, dpi_scale: f64) -> FerroHandle>,
    /// [`ferro_view_destroy_external`](crate::ferro_view_destroy_external).
    pub view_destroy_external: Option<unsafe extern "C" fn(view: FerroHandle) -> FerroStatus>,
    /// [`ferro_view_set_root_external`](crate::ferro_view_set_root_external).
    pub view_set_root_external: Option<unsafe extern "C" fn(view: FerroHandle, root: FerroHandle) -> FerroStatus>,
    /// [`ferro_view_set_modal_capture`](crate::ferro_view_set_modal_capture).
    pub view_set_modal_capture: Option<unsafe extern "C" fn(view: FerroHandle, modal_active: bool) -> FerroStatus>,
    /// [`ferro_view_resize`](crate::ferro_view_resize).
    pub view_resize: Option<unsafe extern "C" fn(view: FerroHandle, width_px: i32, height_px: i32, dpi_scale: f64) -> FerroStatus>,
    /// [`ferro_view_set_hdr_options`](crate::ferro_view_set_hdr_options).
    pub view_set_hdr_options: Option<unsafe extern "C" fn(view: FerroHandle, config: *const c_void) -> FerroStatus>,
    /// [`ferro_view_set_upscale_options`](crate::ferro_view_set_upscale_options).
    pub view_set_upscale_options: Option<unsafe extern "C" fn(view: FerroHandle, config: *const c_void) -> FerroStatus>,
    /// [`ferro_view_set_color_vision`](crate::ferro_view_set_color_vision).
    pub view_set_color_vision: Option<unsafe extern "C" fn(view: FerroHandle, config: *const c_void) -> FerroStatus>,
    /// [`ferro_view_update`](crate::ferro_view_update).
    pub view_update: Option<unsafe extern "C" fn(view: FerroHandle, dt_seconds: f64, out_token: *mut c_void) -> FerroStatus>,
    /// [`ferro_view_render_dx12`](crate::ferro_view_render_dx12).
    pub view_render_dx12: Option<unsafe extern "C" fn(view: FerroHandle, params: *const c_void) -> FerroStatus>,
    /// [`ferro_view_render_vulkan`](crate::ferro_view_render_vulkan).
    pub view_render_vulkan: Option<unsafe extern "C" fn(view: FerroHandle, params: *const c_void) -> FerroStatus>,
    /// [`ferro_view_render_metal`](crate::ferro_view_render_metal).
    pub view_render_metal: Option<unsafe extern "C" fn(view: FerroHandle, params: *const c_void) -> FerroStatus>,
    /// [`ferro_view_render_wgpu`](crate::ferro_view_render_wgpu).
    pub view_render_wgpu: Option<unsafe extern "C" fn(view: FerroHandle, params: *const c_void) -> FerroStatus>,
    /// [`ferro_view_render_offscreen_rgba`](crate::ferro_view_render_offscreen_rgba).
    pub view_render_offscreen_rgba: Option<unsafe extern "C" fn(view: FerroHandle, out_rgba: *mut c_void, capacity_bytes: i64, out_written: *mut i64) -> FerroStatus>,
    /// [`ferro_view_inject_pointer`](crate::ferro_view_inject_pointer).
    pub view_inject_pointer: Option<unsafe extern "C" fn(view: FerroHandle, kind: i32, x: f64, y: f64, _button: i32, _wheel_x: f64, _wheel_y: f64, _modifiers: i32) -> i32>,
    /// [`ferro_view_inject_key`](crate::ferro_view_inject_key).
    pub view_inject_key: Option<unsafe extern "C" fn(view: FerroHandle, _is_down: bool, _key_code: i32, _scan_code: i32, _modifiers: i32) -> i32>,
    /// [`ferro_view_inject_text`](crate::ferro_view_inject_text).
    pub view_inject_text: Option<unsafe extern "C" fn(view: FerroHandle, text_utf8: *const c_char, len: i64) -> i32>,
    /// [`ferro_view_inject_gamepad_state`](crate::ferro_view_inject_gamepad_state).
    pub view_inject_gamepad_state: Option<unsafe extern "C" fn(view: FerroHandle, packet: *const c_void) -> i32>,
    /// [`ferro_view_inject_ray3d`](crate::ferro_view_inject_ray3d).
    pub view_inject_ray3d: Option<unsafe extern "C" fn(view: FerroHandle, uv_x: f64, uv_y: f64, kind: i32, button: i32, modifiers: i32) -> i32>,
    /// [`ferro_panel_move_child`](crate::ferro_panel_move_child).
    pub panel_move_child: Option<unsafe extern "C" fn(object: FerroHandle, from_index: i64, to_index: i64) -> FerroStatus>,
    // ---- end of the entries ----
}

/// The number of entries of [`FerroApi`].
#[cfg(feature = "api-table")]
pub(crate) const ENTRIES: i32 = 424;

/// Fills the entries of the calls this library has and selects.
#[cfg(feature = "api-table")]
pub(crate) fn fill(table: &mut FerroApi) {
    entry!(table, abi_version, ferro_abi_version);
    entry!(table, show, ferro_show);
    entry!(table, close, ferro_close);
    entry!(table, quit, ferro_quit);
    entry!(table, app_run, ferro_app_run);
    #[cfg(feature = "api-table")]
    entry!(table, api_features, ferro_api_features);
    entry!(table, app_init_hosted, ferro_app_init_hosted);
    entry!(table, app_pump, ferro_app_pump);
    entry!(table, app_next_wake, ferro_app_next_wake);
    entry!(table, app_set_wake, ferro_app_set_wake);
    entry!(table, app_wait_handle, ferro_app_wait_handle);
    entry!(table, app_loop_kind, ferro_app_loop_kind);
    entry!(table, view_create, ferro_view_create);
    entry!(table, view_native_handle, ferro_view_native_handle);
    entry!(table, view_set_bounds, ferro_view_set_bounds);
    entry!(table, view_close, ferro_view_close);
    entry!(table, last_error, ferro_last_error);
    entry!(table, last_error_code, ferro_last_error_code);
    entry!(table, clear_error, ferro_clear_error);
    entry!(table, event_x, ferro_event_x);
    entry!(table, event_y, ferro_event_y);
    entry!(table, event_button, ferro_event_button);
    entry!(table, event_key, ferro_event_key);
    entry!(table, focus, ferro_focus);
    entry!(table, subscribe, ferro_subscribe);
    entry!(table, subscribe_dispatch, ferro_subscribe_dispatch);
    entry!(table, subscribe_data, ferro_subscribe_data);
    entry!(table, unsubscribe, ferro_unsubscribe);
    entry!(table, raise, ferro_raise);
    entry!(table, layout_result, ferro_layout_result);
    entry!(table, class_register, ferro_class_register);
    entry!(table, class_on_create, ferro_class_on_create);
    entry!(table, class_on_measure, ferro_class_on_measure);
    entry!(table, class_on_arrange, ferro_class_on_arrange);
    entry!(table, class_on_render, ferro_class_on_render);
    entry!(table, class_on_property_changed, ferro_class_on_property_changed);
    entry!(table, class_on_attached, ferro_class_on_attached);
    entry!(table, class_on_detached, ferro_class_on_detached);
    entry!(table, class_on_apply_template, ferro_class_on_apply_template);
    entry!(table, class_on_pointer, ferro_class_on_pointer);
    entry!(table, class_on_key, ferro_class_on_key);
    entry!(table, class_set_data, ferro_class_set_data);
    entry!(table, object_set_data, ferro_object_set_data);
    entry!(table, object_data, ferro_object_data);
    entry!(table, property_register, ferro_property_register);
    entry!(table, layout_measure, ferro_layout_measure);
    entry!(table, layout_arrange, ferro_layout_arrange);
    entry!(table, layout_desired_width, ferro_layout_desired_width);
    entry!(table, layout_desired_height, ferro_layout_desired_height);
    entry!(table, layout_bounds_width, ferro_layout_bounds_width);
    entry!(table, layout_bounds_height, ferro_layout_bounds_height);
    entry!(table, panel_child_count, ferro_panel_child_count);
    entry!(table, panel_child, ferro_panel_child);
    entry!(table, template_part, ferro_template_part);
    entry!(table, draw_brush, ferro_draw_brush);
    entry!(table, draw_pen, ferro_draw_pen);
    entry!(table, draw_rect, ferro_draw_rect);
    entry!(table, draw_ellipse, ferro_draw_ellipse);
    entry!(table, draw_line, ferro_draw_line);
    entry!(table, draw_path, ferro_draw_path);
    entry!(table, draw_text, ferro_draw_text);
    entry!(table, draw_push_clip, ferro_draw_push_clip);
    entry!(table, draw_push_transform, ferro_draw_push_transform);
    entry!(table, draw_push_opacity, ferro_draw_push_opacity);
    entry!(table, draw_pop, ferro_draw_pop);
    entry!(table, frame_begin, ferro_frame_begin);
    entry!(table, frame_open, ferro_frame_open);
    entry!(table, frame_key_str, ferro_frame_key_str);
    entry!(table, frame_close, ferro_frame_close);
    entry!(table, frame_str, ferro_frame_str);
    entry!(table, frame_str16, ferro_frame_str16);
    entry!(table, frame_f64, ferro_frame_f64);
    entry!(table, frame_i64, ferro_frame_i64);
    entry!(table, frame_bool, ferro_frame_bool);
    entry!(table, frame_on, ferro_frame_on);
    entry!(table, frame_bind, ferro_frame_bind);
    entry!(table, frame_memo, ferro_frame_memo);
    entry!(table, frame_reuse, ferro_frame_reuse);
    entry!(table, frame_commit, ferro_frame_commit);
    entry!(table, frame_commit_bytes, ferro_frame_commit_bytes);
    entry!(table, frame_dispatcher, ferro_frame_dispatcher);
    entry!(table, frame_dispatch, ferro_frame_dispatch);
    entry!(table, frame_event_text, ferro_frame_event_text);
    entry!(table, frame_event_f64, ferro_frame_event_f64);
    entry!(table, frame_find, ferro_frame_find);
    entry!(table, frame_clear, ferro_frame_clear);
    entry!(table, create, ferro_create);
    entry!(table, retain, ferro_retain);
    entry!(table, release, ferro_release);
    entry!(table, type_of, ferro_type_of);
    entry!(table, api_fingerprint, ferro_api_fingerprint);
    entry!(table, selection_fingerprint, ferro_selection_fingerprint);
    entry!(table, type_id, ferro_type_id);
    entry!(table, property_id, ferro_property_id);
    entry!(table, event_id, ferro_event_id);
    entry!(table, markup_load, ferro_markup_load);
    entry!(table, markup_find, ferro_markup_find);
    entry!(table, signal_table, ferro_signal_table);
    entry!(table, signals_init, ferro_signals_init);
    entry!(table, signal_new, ferro_signal_new);
    entry!(table, signal_free, ferro_signal_free);
    entry!(table, signal_set_i64, ferro_signal_set_i64);
    entry!(table, signal_set_f64, ferro_signal_set_f64);
    entry!(table, signal_set_bool, ferro_signal_set_bool);
    entry!(table, signal_set_handle, ferro_signal_set_handle);
    entry!(table, signal_set_str, ferro_signal_set_str);
    entry!(table, signal_get_i64, ferro_signal_get_i64);
    entry!(table, signal_get_f64, ferro_signal_get_f64);
    entry!(table, signal_get_bool, ferro_signal_get_bool);
    entry!(table, signal_version, ferro_signal_version);
    entry!(table, signal_get_cstr, ferro_signal_get_cstr);
    entry!(table, signal_bind, ferro_signal_bind);
    entry!(table, signal_watch, ferro_signal_watch);
    entry!(table, signal_unbind, ferro_signal_unbind);
    entry!(table, signals_apply, ferro_signals_apply);
    entry!(table, signal_take_changed, ferro_signal_take_changed);
    #[cfg(feature = "values")]
    entry!(table, set_values, ferro_set_values);
    #[cfg(feature = "values")]
    entry!(table, set_value, ferro_set_value);
    #[cfg(feature = "values")]
    entry!(table, get_values, ferro_get_values);
    #[cfg(feature = "values")]
    entry!(table, get_value, ferro_get_value);
    #[cfg(feature = "values")]
    entry!(table, subscribe_values, ferro_subscribe_values);
    entry!(table, init, ferro_init);
    entry!(table, is_ui_thread, ferro_is_ui_thread);
    entry!(table, post, ferro_post);
    entry!(table, post_data, ferro_post_data);
    entry!(table, run_jobs, ferro_run_jobs);
    entry!(table, timer_start, ferro_timer_start);
    entry!(table, timer_stop, ferro_timer_stop);
    entry!(table, add_child, ferro_add_child);
    entry!(table, remove_child, ferro_remove_child);
    entry!(table, set_str, ferro_set_str);
    entry!(table, set_f64, ferro_set_f64);
    entry!(table, set_i64, ferro_set_i64);
    entry!(table, set_bool, ferro_set_bool);
    entry!(table, set_handle, ferro_set_handle);
    entry!(table, clear, ferro_clear);
    entry!(table, get_f64, ferro_get_f64);
    entry!(table, get_i64, ferro_get_i64);
    entry!(table, get_bool, ferro_get_bool);
    entry!(table, get_str, ferro_get_str);
    entry!(table, get_cstr, ferro_get_cstr);
    entry!(table, get_handle, ferro_get_handle);
    entry!(table, get_f64_or, ferro_get_f64_or);
    entry!(table, get_i64_or, ferro_get_i64_or);
    entry!(table, get_bool_or, ferro_get_bool_or);
    entry!(table, get_cstr_or, ferro_get_cstr_or);
    entry!(table, set_str16, ferro_set_str16);
    #[cfg(feature = "collections")]
    entry!(table, list_new, ferro_list_new);
    #[cfg(feature = "collections")]
    entry!(table, list_release, ferro_list_release);
    #[cfg(feature = "collections")]
    entry!(table, list_count, ferro_list_count);
    #[cfg(feature = "collections")]
    entry!(table, list_key, ferro_list_key);
    #[cfg(feature = "collections")]
    entry!(table, list_text, ferro_list_text);
    #[cfg(feature = "collections")]
    entry!(table, list_insert, ferro_list_insert);
    #[cfg(feature = "collections")]
    entry!(table, list_insert_key, ferro_list_insert_key);
    #[cfg(feature = "collections")]
    entry!(table, list_insert_text, ferro_list_insert_text);
    #[cfg(feature = "collections")]
    entry!(table, list_remove, ferro_list_remove);
    #[cfg(feature = "collections")]
    entry!(table, list_replace, ferro_list_replace);
    #[cfg(feature = "collections")]
    entry!(table, list_replace_text, ferro_list_replace_text);
    #[cfg(feature = "collections")]
    entry!(table, list_move, ferro_list_move);
    #[cfg(feature = "collections")]
    entry!(table, list_reset, ferro_list_reset);
    #[cfg(feature = "collections")]
    entry!(table, items_set_list, ferro_items_set_list);
    #[cfg(feature = "collections")]
    entry!(table, items_set_template, ferro_items_set_template);
    #[cfg(feature = "collections")]
    entry!(table, selection_count, ferro_selection_count);
    #[cfg(feature = "collections")]
    entry!(table, selection_index, ferro_selection_index);
    #[cfg(feature = "collections")]
    entry!(table, selection_select, ferro_selection_select);
    #[cfg(feature = "collections")]
    entry!(table, selection_deselect, ferro_selection_deselect);
    #[cfg(feature = "collections")]
    entry!(table, selection_clear, ferro_selection_clear);
    #[cfg(feature = "collections")]
    entry!(table, command_new, ferro_command_new);
    #[cfg(feature = "collections")]
    entry!(table, command_attach, ferro_command_attach);
    #[cfg(feature = "collections")]
    entry!(table, command_changed, ferro_command_changed);
    #[cfg(feature = "collections")]
    entry!(table, command_release, ferro_command_release);
    #[cfg(feature = "diagnostics")]
    entry!(table, log_set_sink, ferro_log_set_sink);
    #[cfg(feature = "diagnostics")]
    entry!(table, last_error_location, ferro_last_error_location);
    #[cfg(feature = "diagnostics")]
    entry!(table, devtools_attach, ferro_devtools_attach);
    #[cfg(feature = "diagnostics")]
    entry!(table, diagnostics_layout, ferro_diagnostics_layout);
    #[cfg(feature = "diagnostics")]
    entry!(table, diagnostics_set_overlays, ferro_diagnostics_set_overlays);
    #[cfg(feature = "diagnostics")]
    entry!(table, diagnostics_overlays, ferro_diagnostics_overlays);
    #[cfg(feature = "operations")]
    entry!(table, operation_status, ferro_operation_status);
    #[cfg(feature = "operations")]
    entry!(table, operation_on_complete, ferro_operation_on_complete);
    #[cfg(feature = "operations")]
    entry!(table, operation_on_complete_data, ferro_operation_on_complete_data);
    #[cfg(feature = "operations")]
    entry!(table, operation_on_progress, ferro_operation_on_progress);
    #[cfg(feature = "operations")]
    entry!(table, operation_progress, ferro_operation_progress);
    #[cfg(feature = "operations")]
    entry!(table, operation_cancel, ferro_operation_cancel);
    #[cfg(feature = "operations")]
    entry!(table, operation_release, ferro_operation_release);
    #[cfg(feature = "operations")]
    entry!(table, operation_error, ferro_operation_error);
    #[cfg(feature = "operations")]
    entry!(table, operation_value, ferro_operation_value);
    #[cfg(feature = "operations")]
    entry!(table, operation_count, ferro_operation_count);
    #[cfg(feature = "operations")]
    entry!(table, operation_str, ferro_operation_str);
    #[cfg(feature = "operations")]
    entry!(table, operation_cstr, ferro_operation_cstr);
    #[cfg(feature = "operations")]
    entry!(table, operation_bytes, ferro_operation_bytes);
    #[cfg(feature = "operations")]
    entry!(table, operation_new, ferro_operation_new);
    #[cfg(feature = "operations")]
    entry!(table, operation_set_progress, ferro_operation_set_progress);
    #[cfg(feature = "operations")]
    entry!(table, operation_set_value, ferro_operation_set_value);
    #[cfg(feature = "operations")]
    entry!(table, operation_add_str, ferro_operation_add_str);
    #[cfg(feature = "operations")]
    entry!(table, operation_add_bytes, ferro_operation_add_bytes);
    #[cfg(feature = "operations")]
    entry!(table, operation_complete, ferro_operation_complete);
    #[cfg(feature = "services")]
    entry!(table, pick_files, ferro_pick_files);
    #[cfg(feature = "services")]
    entry!(table, pick_save_file, ferro_pick_save_file);
    #[cfg(feature = "services")]
    entry!(table, pick_folders, ferro_pick_folders);
    #[cfg(feature = "services")]
    entry!(table, launch_uri, ferro_launch_uri);
    #[cfg(feature = "services")]
    entry!(table, launch_file, ferro_launch_file);
    #[cfg(feature = "services")]
    entry!(table, notifications_supported, ferro_notifications_supported);
    #[cfg(feature = "services")]
    entry!(table, notifications_register, ferro_notifications_register);
    #[cfg(feature = "services")]
    entry!(table, notification_show, ferro_notification_show);
    #[cfg(feature = "services")]
    entry!(table, notification_remove, ferro_notification_remove);
    #[cfg(feature = "services")]
    entry!(table, notification_remove_all, ferro_notification_remove_all);
    #[cfg(feature = "services")]
    entry!(table, notification_on_invoked, ferro_notification_on_invoked);
    #[cfg(feature = "services")]
    entry!(table, notification_argument, ferro_notification_argument);
    #[cfg(feature = "services")]
    entry!(table, notification_input, ferro_notification_input);
    #[cfg(feature = "system")]
    entry!(table, screen_count, ferro_screen_count);
    #[cfg(feature = "system")]
    entry!(table, screen_primary, ferro_screen_primary);
    #[cfg(feature = "system")]
    entry!(table, screen_of, ferro_screen_of);
    #[cfg(feature = "system")]
    entry!(table, screen_rect, ferro_screen_rect);
    #[cfg(feature = "system")]
    entry!(table, screen_scaling, ferro_screen_scaling);
    #[cfg(feature = "system")]
    entry!(table, screens_on_changed, ferro_screens_on_changed);
    #[cfg(feature = "system")]
    entry!(table, window_position, ferro_window_position);
    #[cfg(feature = "system")]
    entry!(table, window_set_position, ferro_window_set_position);
    #[cfg(feature = "system")]
    entry!(table, window_client_size, ferro_window_client_size);
    #[cfg(feature = "system")]
    entry!(table, window_activate, ferro_window_activate);
    #[cfg(feature = "system")]
    entry!(table, window_on_event, ferro_window_on_event);
    #[cfg(feature = "system")]
    entry!(table, window_on_closing, ferro_window_on_closing);
    #[cfg(feature = "system")]
    entry!(table, window_safe_area, ferro_window_safe_area);
    #[cfg(feature = "system")]
    entry!(table, window_set_title_bar, ferro_window_set_title_bar);
    #[cfg(feature = "system")]
    entry!(table, system_setting, ferro_system_setting);
    #[cfg(feature = "system")]
    entry!(table, system_on_changed, ferro_system_on_changed);
    #[cfg(feature = "theming")]
    entry!(table, theme_set_variant, ferro_theme_set_variant);
    #[cfg(feature = "theming")]
    entry!(table, theme_variant, ferro_theme_variant);
    #[cfg(feature = "theming")]
    entry!(table, theme_set_accent, ferro_theme_set_accent);
    #[cfg(feature = "theming")]
    entry!(table, resource_set_color, ferro_resource_set_color);
    #[cfg(feature = "theming")]
    entry!(table, resource_set_f64, ferro_resource_set_f64);
    #[cfg(feature = "theming")]
    entry!(table, resource_set_str, ferro_resource_set_str);
    #[cfg(feature = "theming")]
    entry!(table, resource_set_handle, ferro_resource_set_handle);
    #[cfg(feature = "theming")]
    entry!(table, resource_remove, ferro_resource_remove);
    #[cfg(feature = "theming")]
    entry!(table, resources_add_dictionary, ferro_resources_add_dictionary);
    #[cfg(feature = "theming")]
    entry!(table, resources_remove_dictionary, ferro_resources_remove_dictionary);
    #[cfg(feature = "theming")]
    entry!(table, resource_find_color, ferro_resource_find_color);
    #[cfg(feature = "theming")]
    entry!(table, resource_find_f64, ferro_resource_find_f64);
    #[cfg(feature = "theming")]
    entry!(table, resource_find_handle, ferro_resource_find_handle);
    #[cfg(feature = "theming")]
    entry!(table, theme_on_changed, ferro_theme_on_changed);
    #[cfg(feature = "theming")]
    entry!(table, style_class_add, ferro_style_class_add);
    #[cfg(feature = "theming")]
    entry!(table, style_class_remove, ferro_style_class_remove);
    #[cfg(feature = "theming")]
    entry!(table, style_class_has, ferro_style_class_has);
    #[cfg(feature = "theming")]
    entry!(table, pseudo_class_set, ferro_pseudo_class_set);
    #[cfg(feature = "theming")]
    entry!(table, styles_add, ferro_styles_add);
    #[cfg(feature = "theming")]
    entry!(table, styles_remove, ferro_styles_remove);
    #[cfg(feature = "services")]
    entry!(table, data_new, ferro_data_new);
    #[cfg(feature = "services")]
    entry!(table, data_add_text, ferro_data_add_text);
    #[cfg(feature = "services")]
    entry!(table, data_add_bytes, ferro_data_add_bytes);
    #[cfg(feature = "services")]
    entry!(table, data_add_file, ferro_data_add_file);
    #[cfg(feature = "services")]
    entry!(table, data_format_count, ferro_data_format_count);
    #[cfg(feature = "services")]
    entry!(table, data_format, ferro_data_format);
    #[cfg(feature = "services")]
    entry!(table, data_format_kind, ferro_data_format_kind);
    #[cfg(feature = "services")]
    entry!(table, data_contains, ferro_data_contains);
    #[cfg(feature = "services")]
    entry!(table, data_text, ferro_data_text);
    #[cfg(feature = "services")]
    entry!(table, data_bytes, ferro_data_bytes);
    #[cfg(feature = "services")]
    entry!(table, data_file_count, ferro_data_file_count);
    #[cfg(feature = "services")]
    entry!(table, data_file, ferro_data_file);
    #[cfg(feature = "services")]
    entry!(table, data_release, ferro_data_release);
    #[cfg(feature = "services")]
    entry!(table, clipboard_get_text, ferro_clipboard_get_text);
    #[cfg(feature = "services")]
    entry!(table, clipboard_get_bytes, ferro_clipboard_get_bytes);
    #[cfg(feature = "services")]
    entry!(table, clipboard_get_files, ferro_clipboard_get_files);
    #[cfg(feature = "services")]
    entry!(table, clipboard_get_formats, ferro_clipboard_get_formats);
    #[cfg(feature = "services")]
    entry!(table, clipboard_set, ferro_clipboard_set);
    #[cfg(feature = "services")]
    entry!(table, clipboard_set_text, ferro_clipboard_set_text);
    #[cfg(feature = "services")]
    entry!(table, clipboard_clear, ferro_clipboard_clear);
    #[cfg(feature = "services")]
    entry!(table, drag_start, ferro_drag_start);
    #[cfg(feature = "services")]
    entry!(table, drag_allow, ferro_drag_allow);
    #[cfg(feature = "services")]
    entry!(table, event_drag_data, ferro_event_drag_data);
    #[cfg(feature = "services")]
    entry!(table, event_drag_effects, ferro_event_drag_effects);
    #[cfg(feature = "services")]
    entry!(table, event_set_drag_effects, ferro_event_set_drag_effects);
    #[cfg(feature = "lifetimes")]
    entry!(table, release_any, ferro_release_any);
    #[cfg(feature = "lifetimes")]
    entry!(table, release_drain, ferro_release_drain);
    #[cfg(feature = "lifetimes")]
    entry!(table, release_pending, ferro_release_pending);
    #[cfg(feature = "lifetimes")]
    entry!(table, weak_new, ferro_weak_new);
    #[cfg(feature = "lifetimes")]
    entry!(table, weak_get, ferro_weak_get);
    #[cfg(feature = "lifetimes")]
    entry!(table, weak_free, ferro_weak_free);
    #[cfg(feature = "lifetimes")]
    entry!(table, wrapper_set, ferro_wrapper_set);
    #[cfg(feature = "lifetimes")]
    entry!(table, wrapper_get, ferro_wrapper_get);
    #[cfg(feature = "lifetimes")]
    entry!(table, handle_count, ferro_handle_count);
    #[cfg(feature = "lifetimes")]
    entry!(table, handle_counts, ferro_handle_counts);
    #[cfg(feature = "assets")]
    entry!(table, asset_scheme, ferro_asset_scheme);
    #[cfg(feature = "assets")]
    entry!(table, asset_add_bytes, ferro_asset_add_bytes);
    #[cfg(feature = "assets")]
    entry!(table, asset_add_borrowed, ferro_asset_add_borrowed);
    #[cfg(feature = "assets")]
    entry!(table, asset_complete, ferro_asset_complete);
    #[cfg(feature = "assets")]
    entry!(table, asset_fetch, ferro_asset_fetch);
    #[cfg(feature = "assets")]
    entry!(table, asset_evict, ferro_asset_evict);
    #[cfg(feature = "host-frames")]
    entry!(table, app_frames_from_host, ferro_app_frames_from_host);
    #[cfg(feature = "host-frames")]
    entry!(table, app_frame, ferro_app_frame);
    #[cfg(feature = "host-frames")]
    entry!(table, app_wants_frame, ferro_app_wants_frame);
    #[cfg(feature = "host-frames")]
    entry!(table, app_set_clock, ferro_app_set_clock);
    #[cfg(feature = "compiled-markup")]
    entry!(table, compiled_load, ferro_compiled_load);
    #[cfg(feature = "images")]
    entry!(table, buffer_lock, ferro_buffer_lock);
    #[cfg(feature = "images")]
    entry!(table, buffer_field, ferro_buffer_field);
    #[cfg(feature = "images")]
    entry!(table, buffer_release, ferro_buffer_release);
    #[cfg(feature = "images")]
    entry!(table, buffer_generation, ferro_buffer_generation);
    #[cfg(feature = "images")]
    entry!(table, buffer_read, ferro_buffer_read);
    #[cfg(feature = "images")]
    entry!(table, buffer_write, ferro_buffer_write);
    #[cfg(feature = "images")]
    entry!(table, bitmap_create, ferro_bitmap_create);
    #[cfg(feature = "images")]
    entry!(table, bitmap_from_pixels, ferro_bitmap_from_pixels);
    #[cfg(feature = "images")]
    entry!(table, bitmap_decode, ferro_bitmap_decode);
    #[cfg(feature = "images")]
    entry!(table, bitmap_pixel_width, ferro_bitmap_pixel_width);
    #[cfg(feature = "images")]
    entry!(table, bitmap_pixel_height, ferro_bitmap_pixel_height);
    #[cfg(feature = "images")]
    entry!(table, bitmap_native_format, ferro_bitmap_native_format);
    #[cfg(feature = "images")]
    entry!(table, draw_image, ferro_draw_image);
    #[cfg(feature = "drawing")]
    entry!(table, draw_linear_gradient, ferro_draw_linear_gradient);
    #[cfg(feature = "drawing")]
    entry!(table, draw_radial_gradient, ferro_draw_radial_gradient);
    #[cfg(feature = "drawing")]
    entry!(table, draw_conic_gradient, ferro_draw_conic_gradient);
    #[cfg(feature = "drawing")]
    entry!(table, draw_brush_object, ferro_draw_brush_object);
    #[cfg(feature = "drawing")]
    entry!(table, draw_stroke, ferro_draw_stroke);
    #[cfg(feature = "drawing")]
    entry!(table, path_begin, ferro_path_begin);
    #[cfg(feature = "drawing")]
    entry!(table, path_figure, ferro_path_figure);
    #[cfg(feature = "drawing")]
    entry!(table, path_line_to, ferro_path_line_to);
    #[cfg(feature = "drawing")]
    entry!(table, path_quadratic_to, ferro_path_quadratic_to);
    #[cfg(feature = "drawing")]
    entry!(table, path_cubic_to, ferro_path_cubic_to);
    #[cfg(feature = "drawing")]
    entry!(table, path_arc_to, ferro_path_arc_to);
    #[cfg(feature = "drawing")]
    entry!(table, path_end_figure, ferro_path_end_figure);
    #[cfg(feature = "drawing")]
    entry!(table, path_finish, ferro_path_finish);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_rectangle, ferro_geometry_rectangle);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_ellipse, ferro_geometry_ellipse);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_combine, ferro_geometry_combine);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_stroke_bounds, ferro_geometry_stroke_bounds);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_contains, ferro_geometry_contains);
    #[cfg(feature = "drawing")]
    entry!(table, geometry_stroke_contains, ferro_geometry_stroke_contains);
    #[cfg(feature = "drawing")]
    entry!(table, draw_geometry, ferro_draw_geometry);
    #[cfg(feature = "drawing")]
    entry!(table, draw_push_geometry_clip, ferro_draw_push_geometry_clip);
    #[cfg(feature = "drawing")]
    entry!(table, draw_shadow, ferro_draw_shadow);
    #[cfg(feature = "drawing")]
    entry!(table, draw_push_blur, ferro_draw_push_blur);
    #[cfg(feature = "drawing")]
    entry!(table, draw_push_drop_shadow, ferro_draw_push_drop_shadow);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_create, ferro_text_layout_create);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_max_size, ferro_text_layout_set_max_size);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_wrapping, ferro_text_layout_set_wrapping);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_trimming, ferro_text_layout_set_trimming);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_alignment, ferro_text_layout_set_alignment);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_lines, ferro_text_layout_set_lines);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_set_brush, ferro_text_layout_set_brush);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_metrics, ferro_text_layout_metrics);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_width, ferro_text_layout_width);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_height, ferro_text_layout_height);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_line, ferro_text_layout_line);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_hit_test, ferro_text_layout_hit_test);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_caret_rect, ferro_text_layout_caret_rect);
    #[cfg(feature = "drawing")]
    entry!(table, text_layout_range_rects, ferro_text_layout_range_rects);
    #[cfg(feature = "drawing")]
    entry!(table, text_measure, ferro_text_measure);
    #[cfg(feature = "drawing")]
    entry!(table, draw_text_layout, ferro_draw_text_layout);
    #[cfg(feature = "input")]
    entry!(table, subscribe_routes, ferro_subscribe_routes);
    #[cfg(feature = "input")]
    entry!(table, class_on_input, ferro_class_on_input);
    #[cfg(feature = "input")]
    entry!(table, class_set_text_input, ferro_class_set_text_input);
    #[cfg(feature = "input")]
    entry!(table, text_input_set_caret, ferro_text_input_set_caret);
    #[cfg(feature = "input")]
    entry!(table, event_value, ferro_event_value);
    #[cfg(feature = "input")]
    entry!(table, event_text, ferro_event_text);
    #[cfg(feature = "input")]
    entry!(table, event_set_handled, ferro_event_set_handled);
    #[cfg(feature = "input")]
    entry!(table, event_source, ferro_event_source);
    #[cfg(feature = "input")]
    entry!(table, event_capture, ferro_event_capture);
    #[cfg(feature = "input")]
    entry!(table, focus_move, ferro_focus_move);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_result, ferro_automation_result);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_result_text, ferro_automation_result_text);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_result_rect, ferro_automation_result_rect);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_text, ferro_automation_text);
    #[cfg(feature = "accessibility")]
    entry!(table, class_set_automation, ferro_class_set_automation);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_changed, ferro_automation_changed);
    #[cfg(feature = "accessibility")]
    entry!(table, automation_announce, ferro_automation_announce);
    #[cfg(feature = "animations")]
    entry!(table, animation_create, ferro_animation_create);
    #[cfg(feature = "animations")]
    entry!(table, animation_key_frame, ferro_animation_key_frame);
    #[cfg(feature = "animations")]
    entry!(table, animation_key_frame_str, ferro_animation_key_frame_str);
    #[cfg(feature = "animations")]
    entry!(table, animation_set_easing, ferro_animation_set_easing);
    #[cfg(feature = "animations")]
    entry!(table, animation_set_timing, ferro_animation_set_timing);
    #[cfg(feature = "animations")]
    entry!(table, animation_start, ferro_animation_start);
    #[cfg(feature = "animations")]
    entry!(table, animation_pause, ferro_animation_pause);
    #[cfg(feature = "animations")]
    entry!(table, animation_resume, ferro_animation_resume);
    #[cfg(feature = "animations")]
    entry!(table, animation_seek, ferro_animation_seek);
    #[cfg(feature = "animations")]
    entry!(table, animation_stop, ferro_animation_stop);
    #[cfg(feature = "animations")]
    entry!(table, animation_clock_manual, ferro_animation_clock_manual);
    #[cfg(feature = "animations")]
    entry!(table, animation_clock_advance, ferro_animation_clock_advance);
    #[cfg(feature = "animations")]
    entry!(table, animation_clock_attach, ferro_animation_clock_attach);
    #[cfg(feature = "transitions")]
    entry!(table, transition_add, ferro_transition_add);
    #[cfg(feature = "transitions")]
    entry!(table, transition_clear, ferro_transition_clear);
    #[cfg(feature = "composition-animations")]
    entry!(table, composition_animate, ferro_composition_animate);
    #[cfg(feature = "composition-animations")]
    entry!(table, composition_stop, ferro_composition_stop);
    #[cfg(any(feature = "headless", feature = "capture"))]
    entry!(table, window_capture_png, ferro_window_capture_png);
    #[cfg(feature = "app-name")]
    entry!(table, app_set_name, ferro_app_set_name);
    #[cfg(feature = "headless")]
    entry!(table, headless_init, ferro_headless_init);
    #[cfg(feature = "headless")]
    entry!(table, headless_resize, ferro_headless_resize);
    #[cfg(feature = "headless")]
    entry!(table, headless_render, ferro_headless_render);
    #[cfg(feature = "headless")]
    entry!(table, headless_advance, ferro_headless_advance);
    #[cfg(feature = "headless")]
    entry!(table, headless_time, ferro_headless_time);
    #[cfg(feature = "headless")]
    entry!(table, headless_pointer, ferro_headless_pointer);
    #[cfg(feature = "headless")]
    entry!(table, headless_wheel, ferro_headless_wheel);
    #[cfg(feature = "headless")]
    entry!(table, headless_touch, ferro_headless_touch);
    #[cfg(feature = "headless")]
    entry!(table, headless_key, ferro_headless_key);
    #[cfg(feature = "headless")]
    entry!(table, headless_text, ferro_headless_text);
    #[cfg(feature = "headless")]
    entry!(table, headless_focused, ferro_headless_focused);
    #[cfg(feature = "headless")]
    entry!(table, headless_accessibility, ferro_headless_accessibility);
    #[cfg(feature = "headless")]
    entry!(table, headless_png_write, ferro_headless_png_write);
    #[cfg(feature = "headless")]
    entry!(table, headless_png_encode, ferro_headless_png_encode);
    #[cfg(feature = "headless")]
    entry!(table, headless_png_read, ferro_headless_png_read);
    #[cfg(feature = "headless")]
    entry!(table, headless_capture, ferro_headless_capture);
    #[cfg(feature = "headless")]
    entry!(table, headless_compare, ferro_headless_compare);
    #[cfg(feature = "input")]
    entry!(table, focus_set_adorner, ferro_focus_set_adorner);
    #[cfg(any(feature = "headless", feature = "capture"))]
    entry!(table, window_compare_frame, ferro_window_compare_frame);
    #[cfg(feature = "headless")]
    entry!(table, headless_set_text, ferro_headless_set_text);
    #[cfg(feature = "engine-host")]
    entry!(table, view_create_external_dx12, ferro_view_create_external_dx12);
    #[cfg(feature = "engine-host")]
    entry!(table, view_create_external_vulkan, ferro_view_create_external_vulkan);
    #[cfg(feature = "engine-host")]
    entry!(table, view_create_external_metal, ferro_view_create_external_metal);
    #[cfg(feature = "engine-host")]
    entry!(table, view_create_external_wgpu, ferro_view_create_external_wgpu);
    #[cfg(feature = "engine-host")]
    entry!(table, view_create_offscreen_rgba, ferro_view_create_offscreen_rgba);
    #[cfg(feature = "engine-host")]
    entry!(table, view_destroy_external, ferro_view_destroy_external);
    #[cfg(feature = "engine-host")]
    entry!(table, view_set_root_external, ferro_view_set_root_external);
    #[cfg(feature = "engine-host")]
    entry!(table, view_set_modal_capture, ferro_view_set_modal_capture);
    #[cfg(feature = "engine-host")]
    entry!(table, view_resize, ferro_view_resize);
    #[cfg(feature = "engine-host")]
    entry!(table, view_set_hdr_options, ferro_view_set_hdr_options);
    #[cfg(feature = "engine-host")]
    entry!(table, view_set_upscale_options, ferro_view_set_upscale_options);
    #[cfg(feature = "engine-host")]
    entry!(table, view_set_color_vision, ferro_view_set_color_vision);
    #[cfg(feature = "engine-host")]
    entry!(table, view_update, ferro_view_update);
    #[cfg(feature = "engine-host")]
    entry!(table, view_render_dx12, ferro_view_render_dx12);
    #[cfg(feature = "engine-host")]
    entry!(table, view_render_vulkan, ferro_view_render_vulkan);
    #[cfg(feature = "engine-host")]
    entry!(table, view_render_metal, ferro_view_render_metal);
    #[cfg(feature = "engine-host")]
    entry!(table, view_render_wgpu, ferro_view_render_wgpu);
    #[cfg(feature = "engine-host")]
    entry!(table, view_render_offscreen_rgba, ferro_view_render_offscreen_rgba);
    #[cfg(feature = "engine-host")]
    entry!(table, view_inject_pointer, ferro_view_inject_pointer);
    #[cfg(feature = "engine-host")]
    entry!(table, view_inject_key, ferro_view_inject_key);
    #[cfg(feature = "engine-host")]
    entry!(table, view_inject_text, ferro_view_inject_text);
    #[cfg(feature = "engine-host")]
    entry!(table, view_inject_gamepad_state, ferro_view_inject_gamepad_state);
    #[cfg(feature = "engine-host")]
    entry!(table, view_inject_ray3d, ferro_view_inject_ray3d);
    entry!(table, panel_move_child, ferro_panel_move_child);
}
