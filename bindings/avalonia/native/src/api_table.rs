//! Versioned C ABI function-pointer table (`FerroAvaloniaApiTable`) enabling
//! .NET 11 to resolve every core `ferroui-capi` and `ferroui-avalonia-native`
//! entry point in a single call and invoke hot paths via `delegate* unmanaged`.

use crate::backend::{
    ferro_avalonia_active_renderer, ferro_avalonia_active_theme, ferro_avalonia_active_windowing,
    ferro_avalonia_capabilities, ferro_avalonia_element_arrange,
    ferro_avalonia_element_bounds, ferro_avalonia_element_measure,
    ferro_avalonia_element_update_layout,
    ferro_avalonia_headless_key, ferro_avalonia_headless_mouse, ferro_avalonia_headless_touch, ferro_avalonia_headless_wheel, ferro_avalonia_headless_text_input, ferro_avalonia_headless_tick, ferro_avalonia_init_backend, ferro_avalonia_invalidate,
    ferro_avalonia_render_scaling,
    ferro_avalonia_set_theme,
    ferro_avalonia_textblock_set_inlines, ferro_avalonia_window_render_capture,
    ferro_avalonia_window_show, FerroAvaloniaFramebuffer,
};
use crate::values::{ferro_avalonia_set_handle, ferro_avalonia_set_number, ferro_avalonia_set_text};
use crate::custom_draw::{
    ferro_avalonia_ctx_draw_custom,
    ferro_avalonia_skia_api_table,
    FerroCustomDrawDisposeFn, FerroCustomDrawHitTestFn, FerroCustomDrawRenderFn,
};
use crate::managed::*;
use crate::managed_events::InputEvent;
use crate::managed_input::*;
use crate::errors::ferro_avalonia_error_text;
use crate::managed_popups::*;
use crate::managed_reports::{ferro_avalonia_report, ferro_avalonia_report_value, ferro_avalonia_watch_classes};
use crate::managed_scroll::ferro_avalonia_scroll_invalidated;
use crate::ring::{ferro_avalonia_ring_flush, ferro_avalonia_ring_init, FerroAvaloniaRing};
use crate::{
    ferro_avalonia_batch_create, ferro_avalonia_batch_release, ferro_avalonia_create_by_name,
    ferro_avalonia_registered_type_count,
};
use ferroui_capi::*;
use std::ffi::{c_char, c_void};

pub const FERRO_AVALONIA_API_TABLE_VERSION: u32 = 19;

/// Versioned function-pointer table returned by [`ferro_avalonia_api_table`].
/// Every field is a direct `extern "C"` function pointer with stable layout.
#[repr(C)]
pub struct FerroAvaloniaApiTable {
    pub version: u32,
    pub struct_size: u32,

    // Core lifecycle & diagnostics
    pub init: extern "C" fn() -> FerroStatus,
    pub is_ui_thread: extern "C" fn() -> bool,
    pub api_fingerprint: extern "C" fn() -> i64,
    pub error_text: extern "C" fn(FerroStatus) -> *const c_char,

    // ID resolution
    pub property_id: unsafe extern "C" fn(*const c_char, i64) -> i64,

    // Handles & tree
    pub create: extern "C" fn(i64) -> FerroHandle,
    pub retain: extern "C" fn(FerroHandle) -> FerroStatus,
    pub release: extern "C" fn(FerroHandle) -> FerroStatus,
    pub type_of: extern "C" fn(FerroHandle) -> i64,
    pub add_child: extern "C" fn(FerroHandle, FerroHandle) -> FerroStatus,
    pub remove_child: extern "C" fn(FerroHandle, FerroHandle) -> FerroStatus,

    // Scalar & UTF-16 property setters/getters
    pub set_f64: extern "C" fn(FerroHandle, i64, f64) -> FerroStatus,
    pub set_i64: extern "C" fn(FerroHandle, i64, i64) -> FerroStatus,
    pub set_bool: extern "C" fn(FerroHandle, i64, bool) -> FerroStatus,
    pub set_handle: extern "C" fn(FerroHandle, i64, FerroHandle) -> FerroStatus,
    pub set_str16: unsafe extern "C" fn(FerroHandle, i64, *const u16, i64) -> FerroStatus,
    pub clear: extern "C" fn(FerroHandle, i64) -> FerroStatus,
    pub get_f64_or: extern "C" fn(FerroHandle, i64, f64) -> f64,
    pub get_bool_or: extern "C" fn(FerroHandle, i64, bool) -> bool,
    pub get_str: unsafe extern "C" fn(FerroHandle, i64, *mut c_char, i64, *mut i64) -> FerroStatus,

    // Events & single-dispatcher subscription
    pub raise: extern "C" fn(FerroHandle, i64) -> FerroStatus,
    pub subscribe_dispatch: extern "C" fn(FerroHandle, i64, i64) -> i64,
    pub unsubscribe: extern "C" fn(i64) -> FerroStatus,

    // Shared-memory signals
    pub signal_table: extern "C" fn(i64) -> *const FerroSignalTable,
    pub signal_new: extern "C" fn(i32) -> i64,
    pub signal_free: extern "C" fn(i64) -> FerroStatus,
    pub signal_bind: extern "C" fn(i64, FerroHandle, i64) -> i64,
    pub signal_unbind: extern "C" fn(i64) -> FerroStatus,
    pub signals_apply: extern "C" fn() -> i64,

    // Shared-memory frames
    pub frame_dispatcher: extern "C" fn(FerroEventFn) -> FerroStatus,
    pub frame_commit_bytes: unsafe extern "C" fn(FerroHandle, *const u8, i64) -> FerroStatus,

    // Theming & markup
    pub theme_set_variant: unsafe extern "C" fn(FerroHandle, *const c_char, i64) -> FerroStatus,
    pub markup_load: unsafe extern "C" fn(*const c_char, i64) -> FerroHandle,

    // Avalonia shared-memory command ring
    pub ring_init: extern "C" fn(u32) -> *const FerroAvaloniaRing,
    pub ring_flush: extern "C" fn() -> i64,

    // Avalonia multi-backend router & headless shared-memory framebuffer
    pub capabilities: extern "C" fn() -> u64,
    pub active_windowing: extern "C" fn() -> i32,
    pub active_renderer: extern "C" fn() -> i32,
    pub active_theme: extern "C" fn() -> i32,
    pub init_backend: extern "C" fn(i32, i32, i32, u64) -> FerroStatus,
    pub set_theme: extern "C" fn(i32) -> FerroStatus,
    pub window_show: extern "C" fn(FerroHandle, FerroHandle, bool) -> FerroStatus,
    pub element_bounds: unsafe extern "C" fn(FerroHandle, *mut f64, *mut f64, *mut f64, *mut f64) -> FerroStatus,
    pub window_render_capture: unsafe extern "C" fn(FerroHandle, *mut FerroAvaloniaFramebuffer) -> FerroStatus,
    pub headless_mouse: extern "C" fn(FerroHandle, i32, f64, f64, i32, u32) -> FerroStatus,
    pub headless_text_input: unsafe extern "C" fn(FerroHandle, *const c_char, i64) -> FerroStatus,
    pub headless_tick: extern "C" fn(i32) -> FerroStatus,

    // Batch creation & crate metadata
    pub batch_create: unsafe extern "C" fn(*const i64, i64, *mut FerroHandle) -> i64,
    pub create_by_name: unsafe extern "C" fn(*const c_char, i64) -> FerroHandle,
    pub registered_type_count: extern "C" fn() -> i64,

    // v2: Desktop run loop, animation frames, custom fonts, zero-parse native setters
    pub render_scaling: extern "C" fn(FerroHandle) -> f64,
    pub text_block_set_inlines: unsafe extern "C" fn(FerroHandle, *const FerroHandle, i32) -> FerroStatus,
    pub invalidate: extern "C" fn(FerroHandle, i32) -> FerroStatus,
    pub element_measure: extern "C" fn(FerroHandle, f64, f64) -> FerroStatus,
    pub element_arrange: extern "C" fn(FerroHandle, f64, f64, f64, f64) -> FerroStatus,

    // v3: Unified Skia C ABI table & live Skia ICustomDrawOperation bridge
    pub skia_api_table: extern "C" fn() -> *const c_void,
    pub ctx_draw_custom: unsafe extern "C" fn(
        i64,
        f64,
        f64,
        f64,
        f64,
        i64,
        FerroCustomDrawRenderFn,
        FerroCustomDrawHitTestFn,
        FerroCustomDrawDisposeFn,
    ) -> FerroStatus,

    // v4: Batched handle release (drains GC-finalized handles + transform caches in 1 call)
    pub batch_release: unsafe extern "C" fn(*const FerroHandle, *const *mut c_void, i64) -> i64,

    // v5: gradient fills of the shapes a control draws itself, and the pending layout of a root
    pub element_update_layout: extern "C" fn(FerroHandle) -> FerroStatus,
    // The .NET half of an element (`managed.rs`).
    pub managed_callbacks: unsafe extern "C" fn(*const ManagedCallbacks) -> FerroStatus,
    pub managed_attach: extern "C" fn(FerroHandle, *mut c_void, u32) -> FerroStatus,
    pub managed_data: extern "C" fn(FerroHandle) -> *mut c_void,
    pub base_measure: unsafe extern "C" fn(FerroHandle, f64, f64, *mut f64) -> FerroStatus,
    pub base_arrange: unsafe extern "C" fn(FerroHandle, f64, f64, *mut f64) -> FerroStatus,
    pub apply_template: extern "C" fn(FerroHandle) -> FerroStatus,
    pub layout_events: extern "C" fn(FerroHandle, i32, bool) -> FerroStatus,
    pub set_template: extern "C" fn(FerroHandle, i32, i64) -> FerroStatus,
    pub items_changed: extern "C" fn(FerroHandle, i32, i32, i32, i32) -> FerroStatus,
    pub items_templated: extern "C" fn(FerroHandle, bool) -> FerroStatus,
    pub scroll_invalidated: extern "C" fn(FerroHandle) -> FerroStatus,
    pub window_close: extern "C" fn(FerroHandle) -> FerroStatus,
    pub window_hide: extern "C" fn(FerroHandle) -> FerroStatus,
    pub window_set_scaling: extern "C" fn(FerroHandle, f64) -> FerroStatus,
    // The input of the elements of .NET (`managed_input.rs`).
    pub input_base: extern "C" fn(FerroHandle, i32, i64, bool) -> bool,
    pub input_raise: unsafe extern "C" fn(FerroHandle, *mut InputEvent, FerroHandle) -> FerroStatus,
    pub pointer_capture: extern "C" fn(i32, i32, bool, FerroHandle) -> FerroStatus,
    pub pointer_captured: extern "C" fn(i32) -> *mut c_void,
    pub pointer_skip_gestures: extern "C" fn(i32, i32) -> bool,
    pub pointer_release: extern "C" fn(i32),
    pub input_focus: extern "C" fn(FerroHandle, i32, i32) -> bool,
    pub pointer_over: extern "C" fn(FerroHandle) -> *mut c_void,
    pub member: extern "C" fn(FerroHandle, i32) -> FerroStatus,
    pub command: extern "C" fn(FerroHandle, bool) -> FerroStatus,
    pub report_value: extern "C" fn(FerroHandle, i64, i32) -> FerroStatus,
    pub watch_classes: extern "C" fn(FerroHandle) -> FerroStatus,
    pub flyout_show: extern "C" fn(FerroHandle, FerroHandle, bool) -> FerroStatus,
    pub flyout_hide: extern "C" fn(FerroHandle, bool) -> FerroStatus,
    pub report: extern "C" fn(FerroHandle, i64, i32) -> FerroStatus,
    pub headless_wheel: extern "C" fn(FerroHandle, f64, f64, f64, f64, u32) -> FerroStatus,
    pub headless_touch: extern "C" fn(FerroHandle, i32, i32, f64, f64, u32) -> FerroStatus,
    pub headless_key: unsafe extern "C" fn(FerroHandle, bool, i32, i32, u32, *const c_char, i64) -> FerroStatus,
}

static API_TABLE: FerroAvaloniaApiTable = FerroAvaloniaApiTable {
    version: FERRO_AVALONIA_API_TABLE_VERSION,
    struct_size: std::mem::size_of::<FerroAvaloniaApiTable>() as u32,
    init: ferro_init,
    is_ui_thread: ferro_is_ui_thread,
    api_fingerprint: ferro_api_fingerprint,
    error_text: ferro_avalonia_error_text,
    property_id: ferro_property_id,
    create: ferro_create,
    retain: ferro_retain,
    release: ferro_release,
    type_of: ferro_type_of,
    add_child: ferro_add_child,
    remove_child: ferro_remove_child,
    set_f64: ferro_set_f64,
    set_i64: ferro_avalonia_set_number,
    set_bool: ferro_set_bool,
    set_handle: ferro_avalonia_set_handle,
    set_str16: ferro_avalonia_set_text,
    clear: ferro_clear,
    get_f64_or: ferro_get_f64_or,
    get_bool_or: ferro_get_bool_or,
    get_str: ferro_get_str,
    raise: ferro_raise,
    subscribe_dispatch: ferro_subscribe_dispatch,
    unsubscribe: ferro_unsubscribe,
    signal_table: ferro_signal_table,
    signal_new: ferro_signal_new,
    signal_free: ferro_signal_free,
    signal_bind: ferro_signal_bind,
    signal_unbind: ferro_signal_unbind,
    signals_apply: ferro_signals_apply,
    frame_dispatcher: ferro_frame_dispatcher,
    frame_commit_bytes: ferro_frame_commit_bytes,
    theme_set_variant: ferro_theme_set_variant,
    markup_load: ferro_markup_load,
    ring_init: ferro_avalonia_ring_init,
    ring_flush: ferro_avalonia_ring_flush,
    capabilities: ferro_avalonia_capabilities,
    active_windowing: ferro_avalonia_active_windowing,
    active_renderer: ferro_avalonia_active_renderer,
    active_theme: ferro_avalonia_active_theme,
    init_backend: ferro_avalonia_init_backend,
    set_theme: ferro_avalonia_set_theme,
    window_show: ferro_avalonia_window_show,
    element_bounds: ferro_avalonia_element_bounds,
    window_render_capture: ferro_avalonia_window_render_capture,
    headless_mouse: ferro_avalonia_headless_mouse,
    headless_text_input: ferro_avalonia_headless_text_input,
    headless_tick: ferro_avalonia_headless_tick,
    batch_create: ferro_avalonia_batch_create,
    create_by_name: ferro_avalonia_create_by_name,
    registered_type_count: ferro_avalonia_registered_type_count,
    render_scaling: ferro_avalonia_render_scaling,
    text_block_set_inlines: ferro_avalonia_textblock_set_inlines,
    invalidate: ferro_avalonia_invalidate,
    element_measure: ferro_avalonia_element_measure,
    element_arrange: ferro_avalonia_element_arrange,
    skia_api_table: ferro_avalonia_skia_api_table,
    ctx_draw_custom: ferro_avalonia_ctx_draw_custom,
    batch_release: ferro_avalonia_batch_release,
    element_update_layout: ferro_avalonia_element_update_layout,
    managed_callbacks: ferro_avalonia_managed_callbacks,
    managed_attach: ferro_avalonia_managed_attach,
    managed_data: ferro_avalonia_managed_data,
    base_measure: ferro_avalonia_base_measure,
    base_arrange: ferro_avalonia_base_arrange,
    apply_template: ferro_avalonia_apply_template,
    layout_events: ferro_avalonia_layout_events,
    set_template: ferro_avalonia_set_template,
    items_changed: ferro_avalonia_items_changed,
    items_templated: ferro_avalonia_items_templated,
    scroll_invalidated: ferro_avalonia_scroll_invalidated,
    window_close: ferro_avalonia_window_close,
    window_hide: ferro_avalonia_window_hide,
    window_set_scaling: ferro_avalonia_window_set_scaling,
    input_base: ferro_avalonia_input_base,
    input_raise: ferro_avalonia_input_raise,
    pointer_capture: ferro_avalonia_pointer_capture,
    pointer_captured: ferro_avalonia_pointer_captured,
    pointer_skip_gestures: ferro_avalonia_pointer_skip_gestures,
    pointer_release: ferro_avalonia_pointer_release,
    input_focus: ferro_avalonia_focus,
    pointer_over: ferro_avalonia_pointer_over,
    member: ferro_avalonia_member,
    command: ferro_avalonia_command,
    report_value: ferro_avalonia_report_value,
    watch_classes: ferro_avalonia_watch_classes,
    flyout_show: ferro_avalonia_flyout_show,
    flyout_hide: ferro_avalonia_flyout_hide,
    report: ferro_avalonia_report,
    headless_wheel: ferro_avalonia_headless_wheel,
    headless_touch: ferro_avalonia_headless_touch,
    headless_key: ferro_avalonia_headless_key,
};

/// Returns the static versioned function-pointer table owned by the library for the
/// lifetime of the process. Who calls over it has all the library has: every window system, renderer
/// and theme is offered. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_api_table() -> *const FerroAvaloniaApiTable {
    crate::offered::all();
    &API_TABLE
}

/// Whether a program this library is linked into was generated for it: by the version of the table, the
/// fingerprint of the numbers of the types, properties and events, and the one of the functions it calls.
/// Such a program calls the functions themselves, and this names none of them, so that the linker leaves
/// out what the program does not call. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_linked(version: u32, numbers: i64, functions: u64) -> bool {
    version == FERRO_AVALONIA_API_TABLE_VERSION && numbers == ferro_api_fingerprint() && functions == crate::bound::FINGERPRINT
}
