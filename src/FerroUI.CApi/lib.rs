//! The universal C ABI of FerroUI (#636): one set of `extern "C"` functions over opaque integer
//! handles that every language binds to, the way SQLite, Skia and wgpu-native are consumed. The C
//! header `include/ferroui.h` is generated from this crate by cbindgen (never written by hand),
//! and a unit test fails when it is out of date (`tests/header_tests.rs`). The design, the rules
//! and a hello world are in docs/c-abi.md.
//!
//! Not from upstream: the framework this one is ported from has no C ABI.
//!
//! # The rules, in short
//!
//! - **Handles** ([`FerroHandle`]) are 64-bit integers: a slot of the handle table of the UI
//!   thread and a generation, so a stale handle is a checked error ([`FERRO_BAD_HANDLE`]) and
//!   never a dangling pointer. `0` is no object. A handle counts references
//!   ([`ferro_retain`], [`ferro_release`]); one object has one handle at a time.
//! - **IDs.** Types, properties and events are addressed by integer IDs resolved once by name
//!   ([`ferro_type_id`], [`ferro_property_id`], [`ferro_event_id`]), never by a string on every
//!   call. A name is UTF-8 with a length; a negative length means NUL-terminated.
//! - **Values** cross as scalars: a setter and a getter per kind ([`ferro_set_str`],
//!   [`ferro_set_f64`], [`ferro_set_i64`] (enumerations as integers), [`ferro_set_bool`],
//!   [`ferro_set_handle`]), which cover every property without a function per control. A
//!   [`FerroValue`] is the one tagged shape of a value (text, numbers, handles, colours,
//!   thicknesses, points, sizes, rectangles, enumerations, buffer views), and
//!   [`ferro_set_values`] and [`ferro_get_values`] write and read many properties of many objects
//!   in one call.
//! - **Errors.** Functions return a [`FerroStatus`] (`0` is success, errors are negative), and
//!   [`ferro_last_error`] gives the message of the last failure on the calling thread. Nothing
//!   unwinds across the boundary: every exported function catches a panic and returns
//!   [`FERRO_PANIC`]; the shipped profiles abort on a panic instead, and the checks before every
//!   write (handle, thread, type, read-only, validation) turn what would panic into a status.
//! - **Threads.** UI objects belong to the UI thread: the thread that called [`ferro_init`] (or
//!   [`ferro_app_run`], which calls it). A call from another thread returns
//!   [`FERRO_WRONG_THREAD`]; [`ferro_post`] runs work on the UI thread from any thread. The ID
//!   lookups work on any thread.
//! - **Frames** ([`ferro_frame_commit`]): an interface described again on every update as records
//!   (open an element, set scalars, bind events to message tags, close), reconciled into the
//!   retained tree of a root; events call one dispatcher with their tag
//!   ([`ferro_frame_dispatcher`]). For Elm-like bindings (docs/bindings-design.md).
//! - **Event data.** A handler receives scalars; what a routed event carries beyond them (the
//!   position and button of a pointer event, the key of a key event) is read from inside the
//!   handler ([`ferro_event_x`], [`ferro_event_button`], [`ferro_event_key`]).
//! - **Host-driven mode** ([`ferro_app_init_hosted`]): a host that owns the loop of its thread
//!   (Flutter, a native application) sets the framework up without a loop, pumps it from its own
//!   loop ([`ferro_app_pump`], [`ferro_app_next_wake`], [`ferro_app_set_wake`]) and shows content
//!   in views placed in its windows ([`ferro_view_create`]).
//! - **Asynchronous calls** return an operation ID ([`ferro_operation_status`]) with one completion
//!   callback on the UI thread ([`ferro_operation_on_complete`]) or polling, cancellation and
//!   progress, and a result read from the operation until it is released.
//! - **Platform services**: the clipboard and drag and drop with data in several formats
//!   ([`ferro_data_new`], [`ferro_clipboard_set`], [`ferro_drag_start`]), the file and folder
//!   pickers ([`ferro_pick_files`]), the launcher ([`ferro_launch_uri`]) and notifications
//!   ([`ferro_notification_show`]).
//! - **Collections**: lists of keys or texts that feed items controls ([`ferro_list_new`],
//!   [`ferro_items_set_list`]), templates that make the control of a visible item
//!   ([`ferro_items_set_template`]), selection by index, and commands ([`ferro_command_new`]).
//! - **Themes and resources**: the theme variant and the accent colour ([`ferro_theme_set_variant`]),
//!   resources and dictionaries ([`ferro_resource_set_color`], [`ferro_resource_find_color`]),
//!   style classes and pseudo-classes, styles from markup ([`ferro_styles_add`]) and change
//!   notifications ([`ferro_theme_on_changed`]).
//! - **Screens, windows and system settings**: screens and their scaling ([`ferro_screen_rect`]),
//!   window position, events and close requests ([`ferro_window_on_event`],
//!   [`ferro_window_on_closing`]), safe areas, and settings such as dark mode and reduced motion
//!   ([`ferro_system_setting`]).
//! - **Diagnostics**: the framework's log records through a C sink ([`ferro_log_set_sink`]), where a
//!   failure was detected ([`ferro_last_error_location`]), DevTools ([`ferro_devtools_attach`]) and
//!   the layout counters and debug overlays of a window.
//! - **Lifetimes for garbage-collected languages**: [`ferro_release_any`] from a finalizer on any
//!   thread, weak handles ([`ferro_weak_new`]), one wrapper pointer per object with a destroy
//!   function ([`ferro_wrapper_set`]) and leak counts ([`ferro_handle_counts`]).
//! - **Host integration**: assets of URI schemes of the host ([`ferro_asset_scheme`]), frames paced
//!   by the host and its clock ([`ferro_app_frames_from_host`]), and the host-driven mode on iOS and
//!   in the browser (`FERRO_VIEW_UIVIEW`, `FERRO_VIEW_BROWSER`).
//! - **Compiled markup** ([`ferro_compiled_load`]): documents compiled into a library for one
//!   application, created by URI with their named elements.
//! - **Function table** ([`ferro_get_api`]): one versioned, append-only table of every call of the
//!   library for a binding that opens it at run time, with what the library has (feature
//!   discovery).
//! - **Callbacks** are a C function pointer and an `int64_t` token ([`FerroEventFn`]), which
//!   every language can make (a language without closures dispatches on the token), or a
//!   function with a `void *` and a release function for it ([`FerroEventDataFn`]).

#![allow(clippy::missing_safety_doc)]

/// The platform [`ferro_app_run`] sets its application up on (`app.rs`, `platform`). Without the
/// features `headless` and `app-name` the platform of the operating system, as the plain chain.
#[cfg(not(any(feature = "headless", feature = "app-name")))]
#[cfg_attr(not(all(feature = "desktop-base", not(target_os = "android"))), allow(unused_macros))]
macro_rules! app_platform {
    ($builder:expr) => {
        $builder.use_platform_detect()
    };
}

/// With `headless` or `app-name`: the platform of `app::platform`, with the name of
/// `ferro_app_set_name`.
#[cfg(any(feature = "headless", feature = "app-name"))]
#[cfg_attr(not(all(feature = "desktop-base", not(target_os = "android"))), allow(unused_macros))]
macro_rules! app_platform {
    ($builder:expr) => {
        crate::app::platform(&$builder)
    };
}

/// Has a builder give its application the name of `ferro_app_set_name` (`app_name.rs`), in the
/// area `app-name`; without its feature nothing.
#[cfg(not(feature = "app-name"))]
#[cfg_attr(not(all(feature = "desktop-base", not(target_os = "android"))), allow(unused_macros))]
macro_rules! name_application {
    ($builder:expr) => {};
}

/// In the area `app-name`: the hook of `app_name::name_application`.
#[cfg(feature = "app-name")]
#[cfg_attr(not(all(feature = "desktop-base", not(target_os = "android"))), allow(unused_macros))]
macro_rules! name_application {
    ($builder:expr) => {
        crate::app_name::name_application($builder)
    };
}

/// The capture of a shown window on a platform other than the headless one, in
/// `ferro_window_capture_png` (`app.rs`, `capture`). Without the feature `capture` the refusal it has
/// always had: the frame of such a window is captured only in the area `capture`.
#[cfg(all(feature = "headless-core", not(feature = "capture")))]
macro_rules! capture_shown {
    ($window:expr, $path:expr) => {
        Err(Error::new(
            crate::FERRO_NOT_SUPPORTED,
            "a window is captured on the headless platform: ferro_headless_init, or FERROUI_HEADLESS=1",
        ))
    };
}

/// In the area `capture`: the hook of `capture::capture_shown`, which reads the frame back from the
/// renderer of the window.
#[cfg(all(feature = "headless-core", feature = "capture"))]
macro_rules! capture_shown {
    ($window:expr, $path:expr) => {
        crate::capture::capture_shown($window, $path)
    };
}

// Times and easings the animation areas share (#2078).
#[cfg(any(feature = "animations", feature = "transitions", feature = "composition-animations"))]
mod animation_values;
// Animations: key frames, runs and the manual clock (#2078).
#[cfg(feature = "animations")]
mod animations;
// Transitions on property changes (#2078).
#[cfg(feature = "transitions")]
mod transitions;
// Animations of the composition visual, run by the compositor (#2078).
#[cfg(feature = "composition-animations")]
mod composition_animations;
mod app;
// The capture of a shown window from the renderer that drew it (#2257, the area `capture`).
#[cfg(feature = "capture")]
mod capture;
// The name of the application (the area `app-name`).
#[cfg(feature = "app-name")]
mod app_name;
// Compiled markup through the ABI (#2114), behind the feature `compiled-markup`.
#[cfg(feature = "compiled-markup")]
mod compiled;
// Assets served by the host (#2113), behind the feature `assets`.
#[cfg(feature = "assets")]
mod assets;
// Frames paced by the host and its clock (#2113), behind the feature `host-frames`.
#[cfg(feature = "host-frames")]
mod host_frames;
// The function table and feature discovery (#2111).
mod api;
// The function table, written by scripts/capi/generate_api_table.py.
mod api_table;
// The calls of the table of this library (build.rs).
#[cfg(feature = "api-table")]
mod api_table_selection {
    include!(concat!(env!("OUT_DIR"), "/api_table_selection.rs"));
}
// Automation peers of classes written in another language (#2077).
#[cfg(feature = "accessibility")]
mod automation;
// The headless API: deterministic rendering, frames, input and tests without a window server (#2042),
// behind the feature `headless` (or `headless-quartz` on macOS).
#[cfg(feature = "headless-core")]
mod headless;
// The host-driven mode: the loop of a host, views in its windows (#1490).
mod hosted;
// The stable IDs of the API model, generated (scripts/generate_api_model.py).
mod api_ids;
// The entries of the classes of the model, generated (tests/types_tests.rs).
mod api_types;
// Lists, items sources, templates, selection and commands (#2071).
#[cfg(feature = "collections")]
mod collections;
// The log sink, failure locations, DevTools and performance counters (#2079).
#[cfg(feature = "diagnostics")]
mod diagnostics;
// The shared-buffer pattern: memory of pixels locked, used in place and released (#2069).
#[cfg(feature = "buffers")]
mod buffers;
mod error;
mod event_data;
mod events;
mod foreign;
mod frame;
// Paths, geometries, gradients, strokes and effects for custom drawing (#2074).
#[cfg(feature = "drawing")]
mod geometry;
mod handles;
// The callback types and constants of host integration (#2113), in every library.
mod host_types;
mod ids;
// Handle lifetimes for languages with a garbage collector (#2112), behind the feature `lifetimes`.
#[cfg(feature = "lifetimes")]
mod lifetimes;
// Bitmaps from pixels, encoded bytes or writeable, and drawing them (#2069).
#[cfg(feature = "images")]
pub mod images;
// The data of input events, pointer capture, the handled flag and routes, focus moves (#2070).
#[cfg(feature = "input")]
mod input;
mod markup;
// Asynchronous operations: one completion pattern for every asynchronous call (#2073).
#[cfg(feature = "operations")]
mod operation;
#[cfg(feature = "services")]
mod services;
mod signals;
// What the generated functions of the area crates share (docs/c-abi-generator.md, #2096); only
// with the feature `shim`, which the area crates turn on.
#[cfg(feature = "shim")]
pub mod shim;
mod strings;
// Screens, windows and system settings (#2076).
#[cfg(feature = "system")]
mod system;
// Themes, resources and styles at run time (#2075).
#[cfg(feature = "theming")]
mod theming;
// Tagged values and batches of property values (#2110): the calls, behind the feature `values`.
#[cfg(feature = "values")]
mod tagged;
// Text layouts for custom drawing: measure, lines, hit testing (#2074).
#[cfg(feature = "drawing")]
mod text;
mod thread;
mod timer;
// The window of an element, for the areas that act on one.
#[cfg(any(feature = "services", feature = "system", feature = "diagnostics"))]
mod top_level;
// Data in several formats: the clipboard, drag and drop (#2072).
#[cfg(feature = "services")]
mod transfer;
mod tree;
mod types;
// The shapes of tagged values (#2110): types and constants, in every library.
mod value_types;
// The C types of the areas of #2069-#2078 that the function table names, in every library.
mod area_types;
// The C types of the windowless game-engine host API (#1731 E4.1-E4.2), in every library.
mod engine_host_types;
// Windowless split-thread game-engine host API (#1731 E4.1-E4.2), behind feature `engine-host`.
#[cfg(feature = "engine-host")]
mod engine_host;
mod values;

pub use api::*;
pub use engine_host_types::*;
#[cfg(feature = "engine-host")]
pub use engine_host::{
    ferro_view_create_external_dx12, ferro_view_create_external_metal, ferro_view_create_external_vulkan,
    ferro_view_create_external_wgpu, ferro_view_create_offscreen_rgba, ferro_view_destroy_external,
    ferro_view_inject_gamepad_state, ferro_view_inject_key, ferro_view_inject_pointer, ferro_view_inject_ray3d,
    ferro_view_inject_text, ferro_view_render_dx12, ferro_view_render_metal, ferro_view_render_offscreen_rgba,
    ferro_view_render_vulkan, ferro_view_render_wgpu, ferro_view_resize, ferro_view_set_color_vision,
    ferro_view_set_hdr_options, ferro_view_set_modal_capture, ferro_view_set_root_external,
    ferro_view_set_upscale_options, ferro_view_update,
};
pub use api_table::FerroApi;
#[cfg(feature = "assets")]
pub use assets::{
    ferro_asset_add_borrowed, ferro_asset_add_bytes, ferro_asset_complete, ferro_asset_evict, ferro_asset_fetch,
    ferro_asset_scheme,
};
#[cfg(feature = "host-frames")]
pub use host_frames::{ferro_app_frame, ferro_app_frames_from_host, ferro_app_set_clock, ferro_app_wants_frame};
pub use host_types::*;
#[cfg(feature = "compiled-markup")]
pub use compiled::ferro_compiled_load;
pub use app::{ferro_app_run, ferro_close, ferro_quit, ferro_show};
#[cfg(any(feature = "headless-core", feature = "capture"))]
pub use app::{ferro_window_capture_png, ferro_window_compare_frame};
#[cfg(feature = "app-name")]
pub use app_name::ferro_app_set_name;
pub use hosted::{
    ferro_app_init_hosted, ferro_app_loop_kind, ferro_app_next_wake, ferro_app_pump, ferro_app_set_wake,
    ferro_app_wait_handle, ferro_view_close, ferro_view_create, ferro_view_native_handle, ferro_view_set_bounds,
};
#[cfg(feature = "collections")]
pub use collections::{
    ferro_command_attach, ferro_command_changed, ferro_command_new, ferro_command_release, ferro_items_set_list,
    ferro_items_set_template, ferro_list_count, ferro_list_insert, ferro_list_insert_key, ferro_list_insert_text,
    ferro_list_key, ferro_list_move, ferro_list_new, ferro_list_release, ferro_list_remove, ferro_list_replace,
    ferro_list_replace_text, ferro_list_reset, ferro_list_text, ferro_selection_clear, ferro_selection_count,
    ferro_selection_deselect, ferro_selection_index, ferro_selection_select,
    FERRO_LIST_KEYS, FERRO_LIST_TEXT,
};
#[cfg(feature = "diagnostics")]
pub use diagnostics::{
    ferro_devtools_attach, ferro_diagnostics_layout, ferro_diagnostics_overlays, ferro_diagnostics_set_overlays,
    ferro_last_error_location, ferro_log_set_sink, FERRO_LOG_DEBUG, FERRO_LOG_ERROR, FERRO_LOG_FATAL,
    FERRO_LOG_INFORMATION, FERRO_LOG_VERBOSE, FERRO_LOG_WARNING, FERRO_OVERLAY_DIRTY_RECTS, FERRO_OVERLAY_FPS,
    FERRO_OVERLAY_LAYOUT_TIME, FERRO_OVERLAY_RENDER_TIME,
};
#[cfg(feature = "animations")]
pub use animations::*;
#[cfg(feature = "composition-animations")]
pub use composition_animations::*;
#[cfg(feature = "transitions")]
pub use transitions::*;
#[cfg(feature = "accessibility")]
pub use automation::*;
#[cfg(feature = "buffers")]
pub use buffers::*;
pub use error::{call, ferro_clear_error, ferro_last_error, ferro_last_error_code, guard, last_error_is_range};
pub use event_data::{ferro_event_button, ferro_event_key, ferro_event_x, ferro_event_y, ferro_focus, handling};
#[cfg(feature = "input")]
pub use events::ferro_subscribe_routes;
pub use events::{ferro_raise, ferro_subscribe, ferro_subscribe_data, ferro_subscribe_dispatch, ferro_unsubscribe};
pub use foreign::*;
#[cfg(feature = "headless-core")]
pub use headless::*;
#[cfg(feature = "drawing")]
pub use geometry::*;
pub use frame::{
    ferro_frame_begin, ferro_frame_bind, ferro_frame_bool, ferro_frame_clear, ferro_frame_close, ferro_frame_commit,
    ferro_frame_commit_bytes, ferro_frame_dispatch, ferro_frame_dispatcher, ferro_frame_event_f64,
    ferro_frame_event_text, ferro_frame_f64, ferro_frame_find, ferro_frame_i64, ferro_frame_key_str, ferro_frame_memo,
    ferro_frame_on, ferro_frame_open, ferro_frame_reuse, ferro_frame_str, ferro_frame_str16,
};
pub use handles::{ferro_create, ferro_release, ferro_retain, ferro_type_of, fetch_all, handle_of, handles_of, known_handle, object_of, on_last_release, release_all, RELEASED_AT_ONCE};
#[cfg(feature = "lifetimes")]
pub use lifetimes::{
    ferro_handle_count, ferro_handle_counts, ferro_release_any, ferro_release_drain, ferro_release_pending, ferro_weak_free,
    ferro_weak_get, ferro_weak_new, ferro_wrapper_get, ferro_wrapper_set,
};
#[cfg(feature = "images")]
pub use images::*;
#[cfg(feature = "input")]
pub use input::*;
pub use ids::{base_type_of, ferro_api_fingerprint, ferro_event_id, ferro_property_id, ferro_selection_fingerprint, ferro_type_id, is_entered, property_named, property_of, routed_event_of, type_of};
pub use markup::{ferro_markup_find, ferro_markup_load};
#[cfg(feature = "operations")]
pub use operation::{
    ferro_operation_add_bytes, ferro_operation_add_str, ferro_operation_bytes, ferro_operation_cancel,
    ferro_operation_complete, ferro_operation_count, ferro_operation_cstr, ferro_operation_error, ferro_operation_new,
    ferro_operation_on_complete, ferro_operation_on_complete_data, ferro_operation_on_progress,
    ferro_operation_progress, ferro_operation_release, ferro_operation_set_progress, ferro_operation_set_value,
    ferro_operation_status, ferro_operation_str, ferro_operation_value,
};
pub use signals::{
    ferro_signal_bind, ferro_signal_free, ferro_signal_get_bool, ferro_signal_get_cstr, ferro_signal_get_f64,
    ferro_signal_get_i64, ferro_signal_new, ferro_signal_set_bool, ferro_signal_set_f64, ferro_signal_set_handle,
    ferro_signal_set_i64, ferro_signal_set_str, ferro_signal_table, ferro_signal_take_changed, ferro_signal_unbind,
    ferro_signal_version, ferro_signal_watch, ferro_signals_apply, ferro_signals_init, FerroSignalTable,
    FERRO_SIGNAL_BOOL, FERRO_SIGNAL_F64, FERRO_SIGNAL_FREE, FERRO_SIGNAL_HANDLE, FERRO_SIGNAL_I64, FERRO_SIGNAL_LAYOUT,
    FERRO_SIGNAL_TEXT,
};
#[cfg(feature = "services")]
pub use services::{
    ferro_launch_file, ferro_launch_uri, ferro_notification_argument, ferro_notification_input,
    ferro_notification_on_invoked, ferro_notification_remove, ferro_notification_remove_all, ferro_notification_show,
    ferro_notifications_register, ferro_notifications_supported, ferro_pick_files, ferro_pick_folders,
    ferro_pick_save_file, pick, Picker,
};
#[cfg(feature = "system")]
pub use system::{
    ferro_screen_count, ferro_screen_of, ferro_screen_primary, ferro_screen_rect, ferro_screen_scaling,
    ferro_screens_on_changed, ferro_system_on_changed, ferro_system_setting, ferro_window_activate,
    ferro_window_client_size, ferro_window_on_closing, ferro_window_on_event, ferro_window_position,
    ferro_window_safe_area, ferro_window_set_position, ferro_window_set_title_bar, FERRO_SCREEN_BOUNDS,
    FERRO_SCREEN_WORKING_AREA, FERRO_SETTING_ACCENT_COLOR, FERRO_SETTING_DARK_MODE, FERRO_SETTING_ENERGY_SAVER,
    FERRO_SETTING_HIGH_CONTRAST, FERRO_SETTING_REDUCED_MOTION, FERRO_SETTING_TRANSPARENCY, FERRO_WINDOW_ACTIVATED,
    FERRO_WINDOW_DEACTIVATED, FERRO_WINDOW_MOVED, FERRO_WINDOW_RESIZED, FERRO_WINDOW_SAFE_AREA, FERRO_WINDOW_SCALING,
};
#[cfg(feature = "theming")]
pub use theming::{
    ferro_pseudo_class_set, ferro_resource_find_color, ferro_resource_find_f64, ferro_resource_find_handle,
    ferro_resource_remove, ferro_resource_set_color, ferro_resource_set_f64, ferro_resource_set_handle,
    ferro_resource_set_str, ferro_resources_add_dictionary, ferro_resources_remove_dictionary, ferro_style_class_add,
    ferro_style_class_has, ferro_style_class_remove, ferro_styles_add, ferro_styles_remove, ferro_theme_on_changed,
    ferro_theme_set_accent, ferro_theme_set_variant, ferro_theme_variant,
};
#[cfg(feature = "values")]
pub use tagged::{ferro_get_value, ferro_get_values, ferro_set_value, ferro_set_values, ferro_subscribe_values};
pub use value_types::*;
pub use area_types::*;
#[cfg(feature = "drawing")]
pub use text::*;
pub use thread::{ferro_init, ferro_is_ui_thread, ferro_post, ferro_post_data, ferro_run_jobs, on_ui_thread};
pub use timer::{ferro_timer_start, ferro_timer_stop};
#[cfg(feature = "services")]
pub use transfer::{
    ferro_clipboard_clear, ferro_clipboard_get_bytes, ferro_clipboard_get_files, ferro_clipboard_get_formats,
    ferro_clipboard_get_text, ferro_clipboard_set, ferro_clipboard_set_text, ferro_data_add_bytes, ferro_data_add_file,
    ferro_data_add_text, ferro_data_bytes, ferro_data_contains, ferro_data_file, ferro_data_file_count,
    ferro_data_format, ferro_data_format_count, ferro_data_format_kind, ferro_data_new, ferro_data_release,
    ferro_data_text, ferro_drag_allow, ferro_drag_start, ferro_event_drag_data, ferro_event_drag_effects,
    ferro_event_set_drag_effects, FERRO_DRAG_COPY, FERRO_DRAG_LINK, FERRO_DRAG_MOVE, FERRO_FORMAT_APPLICATION,
    FERRO_FORMAT_IN_PROCESS, FERRO_FORMAT_PLATFORM, FERRO_FORMAT_UNIVERSAL, transfer_of,
};
pub use tree::{ferro_add_child, ferro_remove_child};
pub use api_types::*;
pub use types::register_theme_units;
pub use values::{
    ferro_clear, ferro_get_bool, ferro_get_bool_or, ferro_get_cstr, ferro_get_cstr_or, ferro_get_f64, ferro_get_f64_or,
    ferro_get_handle, ferro_get_i64, ferro_get_i64_or, ferro_get_str, ferro_set_bool, ferro_set_f64, ferro_set_handle,
    ferro_set_i64, ferro_set_str, ferro_set_str16, value_of_object, value_of_text,
};

use std::ffi::{c_char, c_void};

/// An object of the UI thread: a slot of the handle table and its generation. `0` is no object.
pub type FerroHandle = u64;

/// The result of a call: [`FERRO_OK`] (`0`), or a negative error code.
pub type FerroStatus = i32;

/// The version of the ABI this library implements ([`ferro_abi_version`]). Additions keep the
/// version; a change that breaks a binding raises it.
pub const FERRO_ABI_VERSION: i32 = 1;

/// The call succeeded.
pub const FERRO_OK: FerroStatus = 0;
/// A failure that no other code describes; the message says what happened.
pub const FERRO_ERROR: FerroStatus = -1;
/// An argument is out of range (an ID that is not positive, an empty name, a negative capacity).
pub const FERRO_INVALID_ARGUMENT: FerroStatus = -2;
/// A pointer argument that must not be `NULL` is `NULL`.
pub const FERRO_NULL_POINTER: FerroStatus = -3;
/// A string argument is not UTF-8.
pub const FERRO_INVALID_UTF8: FerroStatus = -4;
/// No type, property or event has the name or ID.
pub const FERRO_NOT_FOUND: FerroStatus = -5;
/// The handle is `0`, was released, or was never issued.
pub const FERRO_BAD_HANDLE: FerroStatus = -6;
/// The function was called on a thread that is not the UI thread.
pub const FERRO_WRONG_THREAD: FerroStatus = -7;
/// No thread has been made the UI thread yet ([`ferro_init`], [`ferro_app_run`]).
pub const FERRO_NOT_INITIALIZED: FerroStatus = -8;
/// The value cannot be converted to the type of the property, or the object is not of the kind
/// the function needs (a child that is not a control, a window that is not a window).
pub const FERRO_TYPE_MISMATCH: FerroStatus = -9;
/// The property is read-only.
pub const FERRO_READ_ONLY: FerroStatus = -10;
/// The value is of the right type but the property rejects it (its validation).
pub const FERRO_INVALID_VALUE: FerroStatus = -11;
/// The operation is not available: in this build (`ferro_app_run` without the desktop
/// platform), or for this object (a child for an object that holds none).
pub const FERRO_NOT_SUPPORTED: FerroStatus = -12;
/// The operation does not fit the current state (a second `ferro_app_run`, a content that is
/// already set, a window shown before the application runs).
pub const FERRO_INVALID_STATE: FerroStatus = -13;
/// The buffer given to a getter is too small; the length it needs is written.
pub const FERRO_BUFFER_TOO_SMALL: FerroStatus = -14;
/// The framework panicked inside the call; the message is the panic message. Only builds that
/// unwind report it: the shipped profiles abort on a panic.
pub const FERRO_PANIC: FerroStatus = -15;
/// The start callback of [`ferro_app_run`] returned a value other than `0`.
pub const FERRO_START_FAILED: FerroStatus = -16;
/// The operation was canceled ([`ferro_operation_cancel`]), or the user dismissed what it showed (a
/// picker closed without a choice).
pub const FERRO_CANCELED: FerroStatus = -17;
/// [`ferro_operation_status`]: the operation has not ended yet. Positive: not a failure.
pub const FERRO_PENDING: FerroStatus = 1;
/// The platform or the user does not allow the operation (a read of the clipboard, notifications
/// that are turned off, a file the application may not open).
pub const FERRO_ACCESS_DENIED: FerroStatus = -18;

/// A flag of [`ferro_app_init_hosted`] on Linux: the events of the platform are a source of the
/// main context of GLib, which a GTK host (a Flutter application) runs. Without it they come
/// through [`ferro_app_pump`] and [`ferro_app_wait_handle`]. Ignored elsewhere.
pub const FERRO_HOSTED_GLIB: i64 = 1;
/// A flag of [`ferro_app_init_hosted`] in the browser (`wasm32-unknown-emscripten`): enable the
/// DOM accessibility tree immediately (`BrowserAccessibilityMode::Enabled`) instead of waiting for
/// the hidden activation button (#2371). Ignored elsewhere.
pub const FERRO_HOSTED_ACCESSIBILITY_ENABLED: i64 = 1 << 1;
/// A flag of [`ferro_app_init_hosted`] in the browser (`wasm32-unknown-emscripten`): allow
/// software WebGL contexts (`fail_if_major_performance_caveat = false`), such as SwiftShader on
/// headless CI runners (#2371). Ignored elsewhere.
pub const FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL: i64 = 1 << 2;
/// [`ferro_app_next_wake`]: nothing is scheduled; the wake callback tells when that changes.
pub const FERRO_WAKE_NONE: i64 = 9223372036854775807;
/// [`ferro_app_loop_kind`]: the host's loop of the system (the run loop of the main thread, the
/// message queue of the thread, the main looper, the main context of GLib) delivers the events of
/// the platform; [`ferro_app_pump`] is optional.
pub const FERRO_LOOP_SYSTEM: i64 = 0;
/// [`ferro_app_loop_kind`]: the events of the platform come only through [`ferro_app_pump`].
pub const FERRO_LOOP_PUMPED: i64 = 1;
/// [`ferro_view_create`]: a view not placed in a parent yet (`parent` is `NULL`).
pub const FERRO_VIEW_DETACHED: i64 = 0;
/// [`ferro_view_create`]: `parent` is an `NSView *` (macOS).
pub const FERRO_VIEW_NSVIEW: i64 = 1;
/// [`ferro_view_create`]: `parent` is an `HWND` (Windows).
pub const FERRO_VIEW_HWND: i64 = 2;
/// [`ferro_view_create`]: `parent` is an X11 `Window` (Linux).
pub const FERRO_VIEW_X11: i64 = 3;
/// [`ferro_view_create`]: `parent` is the native handle of a `FerroView` (Android).
pub const FERRO_VIEW_ANDROID: i64 = 4;
/// [`ferro_view_create`]: `parent` is a `UIView *` (iOS, the feature `ios`); the view is added as
/// its subview.
pub const FERRO_VIEW_UIVIEW: i64 = 5;
/// [`ferro_view_create`]: `parent` is the NUL-terminated ID of an element of the page (the
/// browser, the feature `browser`); the view shows its content in the element.
pub const FERRO_VIEW_BROWSER: i64 = 6;

/// The start callback of [`ferro_app_run`]: called on the UI thread once the application is set
/// up, with the token given to `ferro_app_run`. It returns `0` to run the main loop; any other
/// value ends `ferro_app_run` with [`FERRO_START_FAILED`].
pub type FerroStartFn = Option<unsafe extern "C" fn(token: i64) -> i64>;

/// The wake callback of a host-driven application ([`ferro_app_set_wake`]): called with its token
/// on any thread when the UI thread needs [`ferro_app_pump`]. It returns nothing, so that a
/// language can make it a message to its event loop (a listener of Dart).
pub type FerroWakeFn = Option<unsafe extern "C" fn(token: i64)>;
/// Work posted to the UI thread with [`ferro_post`]: called with its token. The result is
/// ignored (a function that returns `int64_t` is what every language can make).
pub type FerroPostFn = Option<unsafe extern "C" fn(token: i64) -> i64>;

/// Work posted to the UI thread with [`ferro_post_data`]: called once with its user data.
pub type FerroPostDataFn = Option<unsafe extern "C" fn(user_data: *mut c_void)>;

/// The function of a timer ([`ferro_timer_start`]): called on the UI thread with the token of the
/// timer and the time since its previous tick (or its start) in microseconds. It returns `0` to go
/// on ticking; any other value stops the timer.
pub type FerroTimerFn = Option<unsafe extern "C" fn(token: i64, elapsed: i64) -> i64>;

/// The handler of an event ([`ferro_subscribe`]): called on the UI thread with the token of the
/// subscription, the handle of the object the handler is attached to (borrowed for the call:
/// [`ferro_retain`] it to keep it) and an argument (`0` for routed events in ABI version 1). A
/// result other than `0` marks a routed event as handled.
pub type FerroEventFn = Option<unsafe extern "C" fn(token: i64, sender: FerroHandle, arg: i64) -> i64>;

/// The handler of an event with user data ([`ferro_subscribe_data`]): as [`FerroEventFn`], with
/// the user data in place of the token.
pub type FerroEventDataFn = Option<unsafe extern "C" fn(user_data: *mut c_void, sender: FerroHandle, arg: i64) -> i64>;

/// Releases the user data of a subscription ([`ferro_subscribe_data`]) once the handler is
/// removed: by [`ferro_unsubscribe`], or when the object goes away.
pub type FerroReleaseFn = Option<unsafe extern "C" fn(user_data: *mut c_void)>;

/// Builds a custom focus adorner control for `control` ([`ferro_focus_set_adorner`]): `control` is
/// a borrowed handle to the focused control, and the returned handle is a `Control` whose ownership
/// transfers to FerroUI (`0` paints no focus adorner).
pub type FerroFocusAdornerFn = Option<unsafe extern "C" fn(user_data: *mut c_void, control: FerroHandle) -> FerroHandle>;

/// The completion callback of an asynchronous operation ([`ferro_operation_on_complete`]): called
/// once on the UI thread with its token, the operation ID and the status the operation ended with
/// ([`FERRO_OK`], [`FERRO_CANCELED`] or the failure). The result is ignored.
pub type FerroCompletionFn = Option<unsafe extern "C" fn(token: i64, operation: i64, status: FerroStatus) -> i64>;

// The callback types of the areas behind features (collections, diagnostics) are in every library,
// as the other callback types are: the function table (`api_table.rs`) names them in every build.

/// The callback of a template ([`ferro_items_set_template`]): returns the control for the item
/// `key` with one reference (the template takes it over), or `0` for none. `existing` is `0` to
/// make a new control, or a control this template made before, given back for another item (its
/// handle is borrowed for the call): the callback updates it for `key` and returns it, or returns a
/// new control.
pub type FerroTemplateFn = Option<unsafe extern "C" fn(token: i64, key: i64, existing: FerroHandle) -> FerroHandle>;

/// The children callback of a tree template ([`ferro_items_set_template`]): the list of the
/// children of the item `key` ([`ferro_list_new`]; the item holds a reference of its own, and the
/// caller keeps its ID), or `0` for an item without children.
pub type FerroChildrenFn = Option<unsafe extern "C" fn(token: i64, key: i64) -> i64>;

/// The callback of a command ([`ferro_command_new`]): called on the UI thread with the token of the
/// command and its parameter (the `CommandParameter` of the control when it is an integer, else
/// `0`). For can-execute a result other than `0` means the command can run; for execute the result
/// is ignored.
pub type FerroCommandFn = Option<unsafe extern "C" fn(token: i64, parameter: i64) -> i64>;

/// The function of a log sink ([`ferro_log_set_sink`]): called with its token, the level of the
/// record (`0` verbose to `5` fatal), the area (`Layout`, `Binding`, `Visual`, ...) and the message,
/// both NUL-terminated and borrowed for the call. It is called on the thread that logs, which may
/// be any thread. The result is ignored.
pub type FerroLogFn =
    Option<unsafe extern "C" fn(token: i64, level: i64, area: *const c_char, message: *const c_char) -> i64>;

/// The completion callback with user data ([`ferro_operation_on_complete_data`]): as
/// [`FerroCompletionFn`], with the user data in place of the token.
pub type FerroCompletionDataFn =
    Option<unsafe extern "C" fn(user_data: *mut c_void, operation: i64, status: FerroStatus) -> i64>;

/// The progress callback of an asynchronous operation ([`ferro_operation_on_progress`]): called on
/// the UI thread with its token, the operation ID and the progress in `0..=1`. The result is
/// ignored.
pub type FerroProgressFn = Option<unsafe extern "C" fn(token: i64, operation: i64, progress: f64) -> i64>;

/// The version of the ABI ([`FERRO_ABI_VERSION`]). A binding checks it before its first call.
/// Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_abi_version() -> i32 {
    FERRO_ABI_VERSION
}

#[cfg(test)]
mod tests;
