//! The function table of the ABI (#2111, docs/c-abi.md, section 27), written by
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
    pub handle_counts: Option<unsafe extern "C" fn(types: *mut i64, counts: *mut i64, capacity: i64) -> i64>,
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
    // ---- end of the entries ----
}

/// The number of entries of [`FerroApi`].
#[cfg(feature = "api-table")]
pub(crate) const ENTRIES: i32 = 168;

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
}
