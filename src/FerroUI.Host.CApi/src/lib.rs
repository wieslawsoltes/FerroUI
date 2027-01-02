//! Standalone, strict ADR-1 Host C ABI (`ferroui-host-capi`) exposing FerroUI's decoupled
//! Layer 0–3 windowing, multi-backend 2D rendering, retained visual-tree compositor, and
//! zero-allocation `'FHE1'` / `'FHS1'` binary ring protocols.
//!
//! Zero dependencies on `ferroui-base`, `ferroui-controls`, `ferroui-capi*`, `ferroui-desktop`,
//! or any UI/markup crate.

#![allow(clippy::missing_safety_doc)]

pub mod abi;
mod compositor;
mod renderer;
mod ring;
mod store;
mod windowing;

use crate::abi::*;
use crate::compositor::{HostCompositor, HostDisplayList, HostTarget};
use crate::renderer::HostRenderer;
use crate::ring::{decode_display_list_ring, submit_and_render_scene_ring, submit_scene_ring};
use crate::store::{
    clear_last_error, get_event_loop_proxy, read_last_error_utf8, register_event_loop_proxy,
    release_any_handle, release_handle_batch, set_last_error, with_store_mut, HostObject,
};
use crate::windowing::{
    map_decorations, map_standard_cursor, map_window_state, HostEventLoop, HostUserEvent,
};
use ferroui_geometry::{PixelPoint, Size};
use std::mem::size_of;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Executes `f` inside an FFI panic boundary, converting any unexpected Rust panic into
/// `FERRO_HOST_ERR_PANIC_CAUGHT` and recording the panic message in thread-local `last_error`.
fn ffi_guard(f: impl FnOnce() -> FerroHostStatus) -> FerroHostStatus {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(status) => status,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "panic caught across FerroUI Host C ABI boundary".to_string()
            };
            set_last_error(msg);
            FERRO_HOST_ERR_PANIC_CAUGHT
        }
    }
}

unsafe fn slice_from_raw_opt<'a>(ptr: *const u8, len: u32) -> Result<&'a [u8], FerroHostStatus> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        set_last_error("null pointer passed with non-zero length");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }
    // SAFETY: Caller provides a valid readable buffer of `len` bytes.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
}

unsafe fn utf8_from_raw_opt<'a>(ptr: *const u8, len: u32) -> Result<&'a str, FerroHostStatus> {
    let bytes = unsafe { slice_from_raw_opt(ptr, len)? };
    std::str::from_utf8(bytes).map_err(|err| {
        set_last_error(format!("invalid UTF-8 string: {err}"));
        FERRO_HOST_ERR_INVALID_ARG
    })
}

// ============================================================================
// 1. Versioning, Capabilities, Handle Lifetime & Diagnostics
// ============================================================================

static HOST_API_TABLE: FerroHostApi = FerroHostApi {
    abi_version: FERRO_HOST_ABI_VERSION,
    struct_size: size_of::<FerroHostApi>() as u32,

    capabilities: ferro_host_capabilities,
    release_any: ferro_host_release_any,
    last_error_utf8: ferro_host_last_error_utf8,

    event_loop_create: ferro_host_event_loop_create,
    event_loop_pump: ferro_host_event_loop_pump,
    event_loop_wake: ferro_host_event_loop_wake,
    event_loop_post_user_event: ferro_host_event_loop_post_user_event,

    window_create: ferro_host_window_create,
    window_show: ferro_host_window_show,
    window_hide: ferro_host_window_hide,
    window_set_title_utf8: ferro_host_window_set_title_utf8,
    window_set_size: ferro_host_window_set_size,
    window_set_position: ferro_host_window_set_position,
    window_set_state: ferro_host_window_set_state,
    window_set_decorations: ferro_host_window_set_decorations,
    window_set_topmost: ferro_host_window_set_topmost,
    window_set_enabled: ferro_host_window_set_enabled,
    window_set_parent: ferro_host_window_set_parent,
    window_set_cursor: ferro_host_window_set_cursor,
    window_set_custom_cursor_rgba: ferro_host_window_set_custom_cursor_rgba,
    window_set_icon_rgba: ferro_host_window_set_icon_rgba,
    window_set_ime_rect: ferro_host_window_set_ime_rect,
    window_request_redraw: ferro_host_window_request_redraw,
    window_get_metrics: ferro_host_window_get_metrics,
    window_get_raw_handles: ferro_host_window_get_raw_handles,
    screens_enumerate: ferro_host_screens_enumerate,
    clipboard_get_text_utf8: ferro_host_clipboard_get_text_utf8,
    clipboard_set_text_utf8: ferro_host_clipboard_set_text_utf8,

    renderer_create: ferro_host_renderer_create,
    renderer_get_backend: ferro_host_renderer_get_backend,
    compositor_create: ferro_host_compositor_create,
    target_create_for_window: ferro_host_target_create_for_window,
    target_create_offscreen: ferro_host_target_create_offscreen,
    target_resize: ferro_host_target_resize,
    compositor_submit_ring: ferro_host_compositor_submit_ring,
    compositor_render_frame: ferro_host_compositor_render_frame,
    target_read_pixels_rgba: ferro_host_target_read_pixels_rgba,
    target_encode_png: ferro_host_target_encode_png,
    target_hit_test_point: ferro_host_target_hit_test_point,

    bitmap_create_rgba: ferro_host_bitmap_create_rgba,
    bitmap_decode: ferro_host_bitmap_decode,
    bitmap_get_size: ferro_host_bitmap_get_size,
    geometry_create_path: ferro_host_geometry_create_path,
    geometry_combine: ferro_host_geometry_combine,
    geometry_hit_test: ferro_host_geometry_hit_test,
    geometry_get_bounds: ferro_host_geometry_get_bounds,
    text_measure_utf8: ferro_host_text_measure_utf8,
    glyph_run_create_utf8: ferro_host_glyph_run_create_utf8,

    animation_start_scalar: ferro_host_animation_start_scalar,
    animation_start_spring: ferro_host_animation_start_spring,
    animation_stop: ferro_host_animation_stop,

    window_activate: ferro_host_window_activate,
    window_set_ime_active: ferro_host_window_set_ime_active,
    window_set_size_constraints: ferro_host_window_set_size_constraints,
    window_set_opacity: ferro_host_window_set_opacity,
    window_set_chrome_flags: ferro_host_window_set_chrome_flags,
    window_set_z_order: ferro_host_window_set_z_order,
    window_point_to_screen: ferro_host_window_point_to_screen,
    window_begin_move_drag: ferro_host_window_begin_move_drag,
    font_load_bytes: ferro_host_font_load_bytes,
    glyph_run_create_positioned: ferro_host_glyph_run_create_positioned,
    compositor_submit_and_render_ring: ferro_host_compositor_submit_and_render_ring,
    target_create_for_raw_handle: ferro_host_target_create_for_raw_handle,
    destroy_batch: ferro_host_destroy_batch,

    target_set_raw_handle: ferro_host_target_set_raw_handle,
    event_loop_inject_events: ferro_host_event_loop_inject_events,
    window_get_insets: ferro_host_window_get_insets,
    window_set_text_input_options: ferro_host_window_set_text_input_options,
    platform_get_theme: ferro_host_platform_get_theme,
    window_set_back_handled: ferro_host_window_set_back_handled,
    platform_launch_uri_utf8: ferro_host_platform_launch_uri_utf8,
    window_haptic_feedback: ferro_host_window_haptic_feedback,
    platform_open_file_dialog_async: ferro_host_platform_open_file_dialog_async,
    async_result_read: ferro_host_async_result_read,

    bitmap_update_rgba: ferro_host_bitmap_update_rgba,
    display_list_create_from_ring: ferro_host_display_list_create_from_ring,

    external_texture_import: ferro_host_external_texture_import,
    external_texture_update_lease: ferro_host_external_texture_update_lease,
    external_texture_release: ferro_host_external_texture_release,
    target_hit_test_rect: ferro_host_target_hit_test_rect,
};

#[no_mangle]
pub extern "C" fn ferro_host_get_api(abi_version: u32) -> *const FerroHostApi {
    if abi_version != FERRO_HOST_ABI_VERSION {
        set_last_error(format!(
            "ABI version mismatch: requested {abi_version}, library supports {FERRO_HOST_ABI_VERSION}"
        ));
        return std::ptr::null();
    }
    &HOST_API_TABLE as *const FerroHostApi
}

#[no_mangle]
pub extern "C" fn ferro_host_capabilities() -> u64 {
    let mut caps = FERRO_HOST_CAP_COMPOSITOR_RETAINED
        | FERRO_HOST_CAP_MOBILE_NATIVE
        | FERRO_HOST_CAP_ASYNC_DIALOGS
        | FERRO_HOST_CAP_DRAG_DROP
        | FERRO_HOST_CAP_RAW_SURFACE_REBIND
        | FERRO_HOST_CAP_BITMAP_UPDATE
        | FERRO_HOST_CAP_DISPLAY_LISTS
        | FERRO_HOST_CAP_INLINE_PATH_BATCH
        | FERRO_HOST_CAP_SCROLL_BLIT
        | FERRO_HOST_CAP_EXTERNAL_TEXTURES;

    #[cfg(feature = "headless")]
    {
        caps |= FERRO_HOST_CAP_WIN_HEADLESS;
    }
    #[cfg(all(feature = "x11", target_os = "linux"))]
    {
        caps |= FERRO_HOST_CAP_WIN_X11;
    }
    #[cfg(all(feature = "wayland", target_os = "linux"))]
    {
        caps |= FERRO_HOST_CAP_WIN_WAYLAND;
    }
    #[cfg(all(feature = "win32", windows))]
    {
        caps |= FERRO_HOST_CAP_WIN_WIN32;
    }
    #[cfg(all(feature = "macos", target_os = "macos"))]
    {
        caps |= FERRO_HOST_CAP_WIN_MACOS;
    }
    #[cfg(feature = "vnc")]
    {
        caps |= FERRO_HOST_CAP_WIN_VNC;
    }
    #[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
    {
        caps |= FERRO_HOST_CAP_WIN_LINUXFB;
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        caps |= FERRO_HOST_CAP_WIN_IOS;
    }
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        caps |= FERRO_HOST_CAP_WIN_ANDROID;
    }
    #[cfg(all(feature = "browser", target_arch = "wasm32"))]
    {
        caps |= FERRO_HOST_CAP_WIN_BROWSER;
    }
    #[cfg(feature = "vello-cpu")]
    {
        caps |= FERRO_HOST_CAP_REN_VELLO_CPU;
    }
    #[cfg(feature = "vello-hybrid")]
    {
        caps |= FERRO_HOST_CAP_REN_VELLO_HYBRID;
    }
    #[cfg(feature = "vello-gpu")]
    {
        caps |= FERRO_HOST_CAP_REN_VELLO_GPU;
    }
    #[cfg(feature = "skia")]
    {
        caps |= FERRO_HOST_CAP_REN_SKIA;
    }
    #[cfg(feature = "skia-graphite")]
    {
        if ferroui_render::skia::SkiaPlatform::is_graphite_available() {
            caps |= FERRO_HOST_CAP_REN_SKIA_GRAPHITE;
        }
    }
    #[cfg(all(feature = "direct2d", windows))]
    {
        caps |= FERRO_HOST_CAP_REN_DIRECT2D;
    }
    #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
    {
        caps |= FERRO_HOST_CAP_REN_QUARTZ;
    }
    #[cfg(feature = "progpu")]
    {
        caps |= FERRO_HOST_CAP_REN_PROGPU;
    }
    #[cfg(feature = "progpu-rust")]
    {
        caps |= FERRO_HOST_CAP_REN_PROGPU_RUST;
    }
    #[cfg(feature = "harfbuzz")]
    {
        caps |= FERRO_HOST_CAP_TEXT_HARFBUZZ;
    }

    caps
}

#[no_mangle]
pub extern "C" fn ferro_host_release_any(handle: FerroHostHandle) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        release_any_handle(handle);
    }));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_last_error_utf8(out_buf: *mut u8, capacity: u32) -> u32 {
    catch_unwind(AssertUnwindSafe(|| read_last_error_utf8(out_buf, capacity))).unwrap_or(0)
}

// ============================================================================
// 2. Event Loop & 'FHE1' Event Ring
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_event_loop_create(
    window_backend: u32,
    out_loop: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_loop.is_null() {
            set_last_error("out_loop pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let el = match HostEventLoop::create(window_backend) {
            Ok(v) => v,
            Err(code) => return code,
        };
        let proxy = el.event_loop.create_proxy();
        let handle = with_store_mut(|store| store.insert(HostObject::EventLoop(el)));
        register_event_loop_proxy(handle, proxy);
        // SAFETY: Checked non-null above.
        unsafe { *out_loop = handle };
        FERRO_HOST_OK
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_event_loop_pump(
    event_loop: FerroHostHandle,
    timeout_ms: u32,
    out_ring: *mut u8,
    ring_capacity: u32,
    out_bytes_written: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            let (status, focus_updates) = {
                let el = match store.event_loop_mut(event_loop) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let status = el.pump_into_ring(timeout_ms, out_ring, ring_capacity, out_bytes_written);
                let updates = std::mem::take(&mut el.focus_updates);
                (status, updates)
            };
            for (win_handle, focused) in focus_updates {
                if let Ok(w) = store.window_mut(win_handle) {
                    w.focused = focused;
                }
            }
            status
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_event_loop_wake(event_loop: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        let Some(proxy) = get_event_loop_proxy(event_loop) else {
            set_last_error("invalid event loop handle for wake");
            return FERRO_HOST_ERR_INVALID_HANDLE;
        };
        proxy.wake();
        FERRO_HOST_OK
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_event_loop_post_user_event(
    event_loop: FerroHostHandle,
    tag: u64,
    payload: u64,
) -> FerroHostStatus {
    ffi_guard(|| {
        let Some(proxy) = get_event_loop_proxy(event_loop) else {
            set_last_error("invalid event loop handle for post_user_event");
            return FERRO_HOST_ERR_INVALID_HANDLE;
        };
        match proxy.send_event(HostUserEvent { tag, payload }) {
            Ok(()) => FERRO_HOST_OK,
            Err(err) => {
                set_last_error(format!("{err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            }
        }
    })
}

// ============================================================================
// 3. Windows, Raw Handles, Screens & Clipboard
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_create(
    event_loop: FerroHostHandle,
    desc: *const FerroHostWindowDesc,
    out_window: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_window.is_null() {
            set_last_error("out_window pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let desc_ref = if desc.is_null() {
            None
        } else {
            // SAFETY: Caller supplies a valid pointer to `FerroHostWindowDesc`.
            let d = unsafe { &*desc };
            if d.struct_size != 0 && (d.struct_size as usize) < size_of::<FerroHostWindowDesc>() {
                set_last_error("FerroHostWindowDesc.struct_size too small");
                return FERRO_HOST_ERR_ABI_MISMATCH;
            }
            Some(d)
        };
        with_store_mut(|store| {
            let host_win = {
                let el = match store.event_loop_mut(event_loop) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match el.create_window(event_loop, desc_ref) {
                    Ok(w) => w,
                    Err(code) => return code,
                }
            };
            let wid = host_win.window.id();
            let handle = store.insert(HostObject::Window(host_win));
            if let Ok(el) = store.event_loop_mut(event_loop) {
                el.register_window(wid, handle);
            }
            unsafe { *out_window = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_show(win: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window_mut(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            if w.non_activating {
                w.window.show_unfocused();
            } else {
                w.window.show();
            }
            w.visible = true;
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_hide(win: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window_mut(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.hide();
            w.visible = false;
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_set_title_utf8(
    win: FerroHostHandle,
    utf8: *const u8,
    len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        let title = match unsafe { utf8_from_raw_opt(utf8, len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_title(title);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_size(
    win: FerroHostHandle,
    width: f32,
    height: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            set_last_error("window width and height must be positive finite values");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.resize(Size::new(width as f64, height as f64));
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_position(
    win: FerroHostHandle,
    x: i32,
    y: i32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_position(PixelPoint::new(x, y));
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_state(
    win: FerroHostHandle,
    state: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let (loop_handle, is_headless) = match store.window(win) {
                Ok(w) => {
                    w.window.set_window_state(map_window_state(state));
                    (w.loop_handle, w.is_headless)
                }
                Err(code) => return code,
            };
            if is_headless {
                if let Ok(el) = store.event_loop_mut(loop_handle) {
                    el.push_synthetic_event(FerroHostEventRecord {
                        kind: FERRO_HOST_EVT_WINDOW_STATE_CHANGED,
                        flags: state,
                        window: win,
                        i32_0: i32::from(state == FERRO_HOST_WINDOW_STATE_MINIMIZED),
                        ..Default::default()
                    });
                }
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_decorations(
    win: FerroHostHandle,
    decorations: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_decorations(map_decorations(decorations));
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_topmost(
    win: FerroHostHandle,
    topmost: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_topmost(topmost != 0);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_enabled(
    win: FerroHostHandle,
    enabled: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_enabled(enabled != 0);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_parent(
    win: FerroHostHandle,
    parent_win: FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let parent_impl = if parent_win == FERRO_HOST_HANDLE_NULL {
                None
            } else {
                match store.window(parent_win) {
                    Ok(p) => Some(p.window.raw_impl().clone()),
                    Err(code) => return code,
                }
            };
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.raw_impl().set_parent(parent_impl);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_cursor(
    win: FerroHostHandle,
    standard_cursor: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        let Some(cursor_kind) = map_standard_cursor(standard_cursor) else {
            set_last_error(format!("invalid standard cursor id: {standard_cursor}"));
            return FERRO_HOST_ERR_INVALID_ARG;
        };
        with_store_mut(|store| {
            let loop_handle = match store.window(win) {
                Ok(w) => w.loop_handle,
                Err(code) => return code,
            };
            let cursor = store
                .event_loop(loop_handle)
                .ok()
                .and_then(|el| el.event_loop.active().create_cursor(cursor_kind));
            if let Ok(w) = store.window(win) {
                w.window.set_cursor(cursor.as_ref());
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_set_custom_cursor_rgba(
    win: FerroHostHandle,
    width: u32,
    height: u32,
    hotspot_x: i32,
    hotspot_y: i32,
    rgba: *const u8,
    rgba_len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if width == 0 || height == 0 {
            set_last_error("custom cursor width and height must be > 0");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let pixels = match unsafe { slice_from_raw_opt(rgba, rgba_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let el = match store.event_loop(w.loop_handle) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.set_custom_cursor_rgba(el, width, height, hotspot_x, hotspot_y, pixels)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_set_icon_rgba(
    win: FerroHostHandle,
    width: u32,
    height: u32,
    rgba: *const u8,
    rgba_len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        let pixels = match unsafe { slice_from_raw_opt(rgba, rgba_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let el = match store.event_loop(w.loop_handle) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let renderer = store.any_renderer();
            w.set_icon_rgba(el, width, height, pixels, renderer)
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_ime_rect(
    win: FerroHostHandle,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.set_ime_rect(x, y, width, height);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_request_redraw(win: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.request_redraw();
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_get_metrics(
    win: FerroHostHandle,
    out_metrics: *mut FerroHostWindowMetrics,
) -> FerroHostStatus {
    ffi_guard(|| {
        if out_metrics.is_null() {
            set_last_error("out_metrics pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_metrics = w.metrics() };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_get_raw_handles(
    win: FerroHostHandle,
    out_handles: *mut FerroHostRawHandles,
) -> FerroHostStatus {
    ffi_guard(|| {
        if out_handles.is_null() {
            set_last_error("out_handles pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_handles = w.raw_handles() };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_screens_enumerate(
    event_loop: FerroHostHandle,
    out_screens: *mut FerroHostScreenInfo,
    cap: u32,
    out_count: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let el = match store.event_loop(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.enumerate_screens(out_screens, cap, out_count)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_clipboard_get_text_utf8(
    event_loop: FerroHostHandle,
    out_buf: *mut u8,
    cap: u32,
    out_len: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let el = match store.event_loop_mut(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.clipboard_get_text_utf8(out_buf, cap, out_len)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_clipboard_set_text_utf8(
    event_loop: FerroHostHandle,
    utf8: *const u8,
    len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        let text = match unsafe { utf8_from_raw_opt(utf8, len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let el = match store.event_loop_mut(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.clipboard_set_text_utf8(text)
        })
    })
}

// ============================================================================
// 4. Renderer, Retained Compositor, Targets & 'FHS1' Command Ring
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_renderer_create(
    render_backend: u32,
    cfg: *const FerroHostRendererConfig,
    out_renderer: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_renderer.is_null() {
            set_last_error("out_renderer pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let cfg_ref = if cfg.is_null() {
            None
        } else {
            let c = unsafe { &*cfg };
            if c.struct_size != 0 && (c.struct_size as usize) < size_of::<FerroHostRendererConfig>() {
                set_last_error("FerroHostRendererConfig.struct_size too small");
                return FERRO_HOST_ERR_ABI_MISMATCH;
            }
            Some(c)
        };
        let host_renderer = match HostRenderer::create(render_backend, cfg_ref) {
            Ok(r) => r,
            Err(code) => return code,
        };
        let handle = with_store_mut(|store| store.insert(HostObject::Renderer(host_renderer)));
        unsafe { *out_renderer = handle };
        FERRO_HOST_OK
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_renderer_get_backend(
    renderer: FerroHostHandle,
    out_backend: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if out_backend.is_null() {
            set_last_error("out_backend pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let r = match store.renderer(renderer) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_backend = r.active_backend };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_compositor_create(
    renderer: FerroHostHandle,
    cfg: *const FerroHostCompositorConfig,
    out_compositor: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_compositor.is_null() {
            set_last_error("out_compositor pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let cfg_ref = if cfg.is_null() {
            None
        } else {
            let c = unsafe { &*cfg };
            if c.struct_size != 0
                && (c.struct_size as usize) < size_of::<FerroHostCompositorConfig>()
            {
                set_last_error("FerroHostCompositorConfig.struct_size too small");
                return FERRO_HOST_ERR_ABI_MISMATCH;
            }
            Some(c)
        };
        with_store_mut(|store| {
            let r_clone = match store.renderer(renderer) {
                Ok(r) => r.renderer.clone(),
                Err(code) => return code,
            };
            let comp = HostCompositor::new(renderer, r_clone, cfg_ref);
            let handle = store.insert(HostObject::Compositor(comp));
            unsafe { *out_compositor = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_create_for_window(
    compositor: FerroHostHandle,
    window: FerroHostHandle,
    out_target: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_target.is_null() {
            set_last_error("out_target pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let renderer_clone = match store.compositor(compositor) {
                Ok(c) => c.renderer.clone(),
                Err(code) => return code,
            };
            let host_win = match store.window(window) {
                Ok(w) => w,
                Err(code) => return code,
            };
            let target = match HostTarget::create_for_window(compositor, renderer_clone, host_win) {
                Ok(t) => t,
                Err(code) => return code,
            };
            let handle = store.insert(HostObject::Target(target));
            unsafe { *out_target = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_create_offscreen(
    compositor: FerroHostHandle,
    width: u32,
    height: u32,
    scale: f32,
    out_target: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_target.is_null() {
            set_last_error("out_target pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let renderer_clone = match store.compositor(compositor) {
                Ok(c) => c.renderer.clone(),
                Err(code) => return code,
            };
            let target = match HostTarget::create_offscreen(
                compositor,
                renderer_clone,
                width,
                height,
                scale,
            ) {
                Ok(t) => t,
                Err(code) => return code,
            };
            let handle = store.insert(HostObject::Target(target));
            unsafe { *out_target = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_target_resize(
    target: FerroHostHandle,
    width: u32,
    height: u32,
    scale: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.resize(width, height, scale)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_compositor_submit_ring(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    ring_ptr: *const u8,
    ring_bytes: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        let bytes = match unsafe { slice_from_raw_opt(ring_ptr, ring_bytes) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| submit_scene_ring(store, compositor, target, bytes))
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_compositor_render_frame(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    timestamp_sec: f64,
    out_stats: *mut FerroHostFrameStats,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            let comp = match store.compositor(compositor) {
                Ok(c) => c.clone(),
                Err(code) => return code,
            };
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            match t.render_frame(&comp, timestamp_sec) {
                Ok(stats) => {
                    if !out_stats.is_null() {
                        unsafe { *out_stats = stats };
                    }
                    FERRO_HOST_OK
                }
                Err(code) => code,
            }
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_read_pixels_rgba(
    target: FerroHostHandle,
    out_rgba: *mut u8,
    capacity: u32,
    out_w: *mut u32,
    out_h: *mut u32,
    out_stride: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.read_pixels_rgba(out_rgba, capacity, out_w, out_h, out_stride)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_encode_png(
    target: FerroHostHandle,
    out_png: *mut u8,
    capacity: u32,
    out_len: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.encode_png(out_png, capacity, out_len)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_hit_test_point(
    target: FerroHostHandle,
    x: f32,
    y: f32,
    out_hits: *mut FerroHostHitResult,
    cap: u32,
    out_count: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let t = match store.target(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.hit_test_point(x, y, out_hits, cap, out_count)
        })
    })
}

// ============================================================================
// 5. Bitmaps, Geometries, Text Measurement & Glyph Runs
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_bitmap_create_rgba(
    renderer: FerroHostHandle,
    width: u32,
    height: u32,
    stride: u32,
    rgba: *const u8,
    rgba_len: u32,
    out_bitmap: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_bitmap.is_null() {
            set_last_error("out_bitmap pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let pixels = match unsafe { slice_from_raw_opt(rgba, rgba_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let bmp = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.create_bitmap_rgba(width, height, stride, pixels) {
                    Ok(b) => b,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Bitmap(bmp));
            unsafe { *out_bitmap = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_bitmap_decode(
    renderer: FerroHostHandle,
    encoded_bytes: *const u8,
    encoded_len: u32,
    out_bitmap: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_bitmap.is_null() {
            set_last_error("out_bitmap pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let encoded = match unsafe { slice_from_raw_opt(encoded_bytes, encoded_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let bmp = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.decode_bitmap(encoded) {
                    Ok(b) => b,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Bitmap(bmp));
            unsafe { *out_bitmap = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_bitmap_get_size(
    bitmap: FerroHostHandle,
    out_width: *mut u32,
    out_height: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let b = match store.bitmap(bitmap) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let sz = b.pixel_size();
            if !out_width.is_null() {
                unsafe { *out_width = sz.width.max(0) as u32 };
            }
            if !out_height.is_null() {
                unsafe { *out_height = sz.height.max(0) as u32 };
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_geometry_create_path(
    renderer: FerroHostHandle,
    verbs: *const u8,
    verb_count: u32,
    coords: *const f32,
    coord_count: u32,
    fill_rule: u32,
    out_geometry: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_geometry.is_null() {
            set_last_error("out_geometry pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let verb_slice = match unsafe { slice_from_raw_opt(verbs, verb_count) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        let coord_slice: &[f32] = if coord_count == 0 {
            &[]
        } else if coords.is_null() {
            set_last_error("coords pointer is null with non-zero coord_count");
            return FERRO_HOST_ERR_INVALID_ARG;
        } else {
            unsafe { std::slice::from_raw_parts(coords, coord_count as usize) }
        };
        with_store_mut(|store| {
            let geom = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.create_path_geometry(verb_slice, coord_slice, fill_rule) {
                    Ok(g) => g,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Geometry(geom));
            unsafe { *out_geometry = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_geometry_combine(
    renderer: FerroHostHandle,
    geom_a: FerroHostHandle,
    geom_b: FerroHostHandle,
    combine_mode: u32,
    out_geometry: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_geometry.is_null() {
            set_last_error("out_geometry pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let combined = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let ga = match store.geometry(geom_a) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let gb = match store.geometry(geom_b) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.combine_geometries(ga, gb, combine_mode) {
                    Ok(g) => g,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Geometry(combined));
            unsafe { *out_geometry = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_geometry_hit_test(
    geometry: FerroHostHandle,
    x: f32,
    y: f32,
    stroke_width: f32,
    out_hit: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if out_hit.is_null() {
            set_last_error("out_hit pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let g = match store.geometry(geometry) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_hit = u32::from(g.hit_test(x, y, stroke_width)) };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_geometry_get_bounds(
    geometry: FerroHostHandle,
    out_bounds: *mut FerroHostRectF,
) -> FerroHostStatus {
    ffi_guard(|| {
        if out_bounds.is_null() {
            set_last_error("out_bounds pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let g = match store.geometry(geometry) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_bounds = g.bounds() };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_text_measure_utf8(
    renderer: FerroHostHandle,
    family_utf8: *const u8,
    family_len: u32,
    font_size: f32,
    weight: u32,
    slant: u32,
    text_utf8: *const u8,
    text_len: u32,
    max_width: f32,
    out_metrics: *mut FerroHostTextMetrics,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_metrics.is_null() {
            set_last_error("out_metrics pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let family_str = match unsafe { utf8_from_raw_opt(family_utf8, family_len) } {
            Ok(s) => (!s.is_empty()).then_some(s),
            Err(code) => return code,
        };
        let text_str = match unsafe { utf8_from_raw_opt(text_utf8, text_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let r = match store.renderer(renderer) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let metrics = r.measure_text_utf8(family_str, font_size, weight, slant, text_str, max_width);
            unsafe { *out_metrics = metrics };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_glyph_run_create_utf8(
    renderer: FerroHostHandle,
    family_utf8: *const u8,
    family_len: u32,
    font_size: f32,
    weight: u32,
    slant: u32,
    text_utf8: *const u8,
    text_len: u32,
    out_glyph_run: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_glyph_run.is_null() {
            set_last_error("out_glyph_run pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let family_str = match unsafe { utf8_from_raw_opt(family_utf8, family_len) } {
            Ok(s) => (!s.is_empty()).then_some(s),
            Err(code) => return code,
        };
        let text_str = match unsafe { utf8_from_raw_opt(text_utf8, text_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let run = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.create_glyph_run_utf8(
                    family_str,
                    font_size,
                    weight,
                    slant,
                    text_str,
                    ferroui_geometry::Point::new(0.0, 0.0),
                ) {
                    Ok(g) => g,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::GlyphRun(crate::renderer::HostGlyphRun {
                glyph_run: run,
            }));
            unsafe { *out_glyph_run = handle };
            FERRO_HOST_OK
        })
    })
}

// ============================================================================
// 6. Declarative Visual Animations
// ============================================================================

#[no_mangle]
pub extern "C" fn ferro_host_animation_start_scalar(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    visual_id: u32,
    property_id: u32,
    from: f32,
    to: f32,
    duration_sec: f64,
    easing_kind: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            if store.compositor(compositor).is_err() {
                return FERRO_HOST_ERR_INVALID_HANDLE;
            }
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.start_scalar_animation(visual_id, property_id, from, to, duration_sec, easing_kind)
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_animation_start_spring(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    visual_id: u32,
    property_id: u32,
    from: f32,
    to: f32,
    initial_velocity: f32,
    stiffness: f32,
    damping: f32,
    mass: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            if store.compositor(compositor).is_err() {
                return FERRO_HOST_ERR_INVALID_HANDLE;
            }
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.start_spring_animation(
                visual_id,
                property_id,
                from,
                to,
                initial_velocity,
                stiffness,
                damping,
                mass,
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_animation_stop(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    visual_id: u32,
    property_id: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            if store.compositor(compositor).is_err() {
                return FERRO_HOST_ERR_INVALID_HANDLE;
            }
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.stop_animation(visual_id, property_id)
        })
    })
}

// ============================================================================
// 7. Additive Windowing, Chrome, Font & Positioned GlyphRun Extensions
// ============================================================================

#[no_mangle]
pub extern "C" fn ferro_host_window_activate(win: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window_mut(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.activate();
            w.focused = true;
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_ime_active(
    win: FerroHostHandle,
    active: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_ime_active(active != 0);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_size_constraints(
    win: FerroHostHandle,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let min = Size::new(min_w.max(0.0) as f64, min_h.max(0.0) as f64);
            let max = Size::new(
                if max_w > 0.0 && max_w.is_finite() { max_w as f64 } else { f64::INFINITY },
                if max_h > 0.0 && max_h.is_finite() { max_h as f64 } else { f64::INFINITY },
            );
            w.window.set_min_max_size(min, max);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_opacity(
    win: FerroHostHandle,
    opacity: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if !opacity.is_finite() {
            set_last_error("window opacity must be finite");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.set_opacity((opacity as f64).clamp(0.0, 1.0));
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_chrome_flags(
    win: FerroHostHandle,
    mask: u32,
    values: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window_mut(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            if (mask & FERRO_HOST_WINDOW_FLAG_RESIZABLE) != 0 {
                w.window.set_resizable((values & FERRO_HOST_WINDOW_FLAG_RESIZABLE) != 0);
            }
            if (mask & FERRO_HOST_WINDOW_FLAG_MINIMIZABLE) != 0 {
                w.window.set_minimizable((values & FERRO_HOST_WINDOW_FLAG_MINIMIZABLE) != 0);
            }
            if (mask & FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE) != 0 {
                w.window.set_maximizable((values & FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE) != 0);
            }
            if (mask & FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR) != 0 {
                w.window
                    .set_show_in_taskbar((values & FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR) != 0);
            }
            if (mask & FERRO_HOST_WINDOW_FLAG_TRANSPARENT) != 0 {
                if (values & FERRO_HOST_WINDOW_FLAG_TRANSPARENT) != 0 {
                    w.window.set_transparency_levels(&[
                        ferroui_window::WindowTransparencyLevel::transparent(),
                        ferroui_window::WindowTransparencyLevel::none(),
                    ]);
                } else {
                    w.window
                        .set_transparency_levels(&[ferroui_window::WindowTransparencyLevel::none()]);
                }
            }
            if (mask & FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING) != 0 {
                w.non_activating = (values & FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING) != 0;
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_z_order(
    win: FerroHostHandle,
    mode: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window_mut(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            match mode {
                FERRO_HOST_ZORDER_FRONT_ACTIVATE => {
                    w.window.show();
                    w.window.activate();
                    w.visible = true;
                    w.focused = true;
                }
                FERRO_HOST_ZORDER_FRONT_NO_ACTIVATE => {
                    w.window.show_unfocused();
                    w.visible = true;
                }
                FERRO_HOST_ZORDER_BACK => {
                    w.window.set_topmost(false);
                }
                _ => {
                    set_last_error(format!("invalid z-order mode: {mode}"));
                    return FERRO_HOST_ERR_INVALID_ARG;
                }
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_point_to_screen(
    win: FerroHostHandle,
    client_x: f32,
    client_y: f32,
    out_screen_x: *mut i32,
    out_screen_y: *mut i32,
) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let pt = w
                .window
                .point_to_screen(ferroui_geometry::Point::new(client_x as f64, client_y as f64));
            if !out_screen_x.is_null() {
                unsafe { *out_screen_x = pt.x };
            }
            if !out_screen_y.is_null() {
                unsafe { *out_screen_y = pt.y };
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_begin_move_drag(win: FerroHostHandle) -> FerroHostStatus {
    ffi_guard(|| {
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.window.begin_move_drag_at(None);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_font_load_bytes(
    renderer: FerroHostHandle,
    data: *const u8,
    len: u32,
    face_index: u32,
    out_font: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_font.is_null() {
            set_last_error("out_font pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let bytes = match unsafe { slice_from_raw_opt(data, len) } {
            Ok(b) => b,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let font = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.load_font_bytes(bytes, face_index) {
                    Ok(f) => f,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Font(font));
            unsafe { *out_font = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_glyph_run_create_positioned(
    renderer: FerroHostHandle,
    font_handle: FerroHostHandle,
    font_size: f32,
    glyph_ids: *const u16,
    advances: *const f32,
    offsets_xy: *const f32,
    glyph_count: u32,
    baseline_x: f32,
    baseline_y: f32,
    out_glyph_run: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_glyph_run.is_null() {
            set_last_error("out_glyph_run pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        if glyph_count > 0 && glyph_ids.is_null() {
            set_last_error("glyph_ids pointer is null with non-zero glyph_count");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let ids: &[u16] = if glyph_count == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(glyph_ids, glyph_count as usize) }
        };
        let advs: Option<&[f32]> = if glyph_count == 0 || advances.is_null() {
            None
        } else {
            Some(unsafe { std::slice::from_raw_parts(advances, glyph_count as usize) })
        };
        let offs: Option<&[f32]> = if glyph_count == 0 || offsets_xy.is_null() {
            None
        } else {
            Some(unsafe { std::slice::from_raw_parts(offsets_xy, (glyph_count as usize) * 2) })
        };
        with_store_mut(|store| {
            let run = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let f = match store.font(font_handle) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.create_glyph_run_positioned(
                    f,
                    font_size,
                    ids,
                    advs,
                    offs,
                    ferroui_geometry::Point::new(baseline_x as f64, baseline_y as f64),
                ) {
                    Ok(g) => g,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::GlyphRun(crate::renderer::HostGlyphRun {
                glyph_run: run,
            }));
            unsafe { *out_glyph_run = handle };
            FERRO_HOST_OK
        })
    })
}

// ============================================================================
// 8. Additive Fused Submit+Render, External Raw Surface & Batch Destroy (62..64)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_compositor_submit_and_render_ring(
    compositor: FerroHostHandle,
    target: FerroHostHandle,
    ring_ptr: *const u8,
    ring_bytes: u32,
    timestamp_sec: f64,
    out_stats: *mut FerroHostFrameStats,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        let bytes = match unsafe { slice_from_raw_opt(ring_ptr, ring_bytes) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            match submit_and_render_scene_ring(store, compositor, target, bytes, timestamp_sec) {
                Ok(stats) => {
                    if !out_stats.is_null() {
                        unsafe { *out_stats = stats };
                    }
                    FERRO_HOST_OK
                }
                Err(code) => code,
            }
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_create_for_raw_handle(
    compositor: FerroHostHandle,
    raw_handles: *const FerroHostRawHandles,
    width: u32,
    height: u32,
    scale: f32,
    out_target: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if raw_handles.is_null() || out_target.is_null() {
            set_last_error("raw_handles or out_target pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let handles = unsafe { *raw_handles };
        with_store_mut(|store| {
            let renderer_clone = match store.compositor(compositor) {
                Ok(c) => c.renderer.clone(),
                Err(code) => return code,
            };
            let target = match HostTarget::create_for_raw_handle(
                compositor,
                renderer_clone,
                handles,
                width,
                height,
                scale,
            ) {
                Ok(t) => t,
                Err(code) => return code,
            };
            let handle = store.insert(HostObject::Target(target));
            unsafe { *out_target = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_destroy_batch(
    handles: *const FerroHostHandle,
    count: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        if count == 0 {
            return FERRO_HOST_OK;
        }
        if handles.is_null() {
            set_last_error("handles pointer is null with non-zero count");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let slice = unsafe { std::slice::from_raw_parts(handles, count as usize) };
        release_handle_batch(slice);
        FERRO_HOST_OK
    })
}

// ============================================================================
// 9. Additive Mobile, Browser & Native Platform Integration Extensions (65..74)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_set_raw_handle(
    target: FerroHostHandle,
    raw_handles: *const FerroHostRawHandles,
    width: u32,
    height: u32,
    scale: f32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        let handles_opt = if raw_handles.is_null() {
            None
        } else {
            // SAFETY: Caller provides valid readable `FerroHostRawHandles` pointer.
            Some(unsafe { *raw_handles })
        };
        with_store_mut(|store| {
            let t = match store.target_mut(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            t.set_raw_handle(handles_opt, width, height, scale)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_event_loop_inject_events(
    event_loop: FerroHostHandle,
    events: *const FerroHostEventRecord,
    count: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if count == 0 {
            return FERRO_HOST_OK;
        }
        if events.is_null() {
            set_last_error("events pointer is null with non-zero count");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let slice = unsafe { std::slice::from_raw_parts(events, count as usize) };
        with_store_mut(|store| {
            let el = match store.event_loop_mut(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.inject_events(slice);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_get_insets(
    win: FerroHostHandle,
    out_insets: *mut FerroHostInsets,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_insets.is_null() {
            set_last_error("out_insets pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_insets = w.get_insets() };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_window_set_text_input_options(
    win: FerroHostHandle,
    options: *const FerroHostTextInputOptions,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if options.is_null() {
            set_last_error("options pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let opts = unsafe { &*options };
        if opts.struct_size != 0 && (opts.struct_size as usize) < size_of::<FerroHostTextInputOptions>() {
            set_last_error("FerroHostTextInputOptions.struct_size too small");
            return FERRO_HOST_ERR_ABI_MISMATCH;
        }
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.set_text_input_options(opts);
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_platform_get_theme(
    event_loop: FerroHostHandle,
    out_theme: *mut FerroHostThemeInfo,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_theme.is_null() {
            set_last_error("out_theme pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let el = match store.event_loop(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe { *out_theme = el.get_theme() };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_set_back_handled(
    win: FerroHostHandle,
    can_go_back: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.set_back_handled(can_go_back != 0)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_platform_launch_uri_utf8(
    event_loop: FerroHostHandle,
    uri_utf8: *const u8,
    uri_len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        let uri = match unsafe { utf8_from_raw_opt(uri_utf8, uri_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let el = match store.event_loop(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.launch_uri_utf8(uri)
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_window_haptic_feedback(
    win: FerroHostHandle,
    action_code: u32,
    feedback_type: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            let w = match store.window(win) {
                Ok(v) => v,
                Err(code) => return code,
            };
            w.haptic_feedback(action_code, feedback_type)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_platform_open_file_dialog_async(
    event_loop: FerroHostHandle,
    owner_window: FerroHostHandle,
    desc: *const FerroHostFileDialogDesc,
    out_request_id: *mut u64,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_request_id.is_null() {
            set_last_error("out_request_id pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let desc_ref = if desc.is_null() {
            None
        } else {
            let d = unsafe { &*desc };
            if d.struct_size != 0 && (d.struct_size as usize) < size_of::<FerroHostFileDialogDesc>() {
                set_last_error("FerroHostFileDialogDesc.struct_size too small");
                return FERRO_HOST_ERR_ABI_MISMATCH;
            }
            Some(d)
        };
        with_store_mut(|store| {
            // Check owner handle validity before executing.
            if owner_window != FERRO_HOST_HANDLE_NULL {
                if let Err(code) = store.window(owner_window) {
                    return code;
                }
            }
            // Temporarily extract owner's `IStorageProvider` if present, then invoke on loop.
            let owner_provider = if owner_window != FERRO_HOST_HANDLE_NULL {
                store
                    .window(owner_window)
                    .ok()
                    .and_then(|w| w.window.file_dialog().map(|d| d.raw().clone()))
            } else {
                None
            };
            let el = match store.event_loop_mut(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            match el.open_file_dialog_async(owner_provider, desc_ref) {
                Ok(id) => {
                    unsafe { *out_request_id = id };
                    FERRO_HOST_OK
                }
                Err(code) => code,
            }
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_async_result_read(
    event_loop: FerroHostHandle,
    request_id: u64,
    out_buf: *mut u8,
    cap: u32,
    out_len: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            let el = match store.event_loop_mut(event_loop) {
                Ok(v) => v,
                Err(code) => return code,
            };
            el.read_async_result(request_id, out_buf, cap, out_len)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_bitmap_update_rgba(
    renderer: FerroHostHandle,
    bitmap: FerroHostHandle,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    stride_bytes: u32,
    rgba: *const u8,
    rgba_len: u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        let slice = match unsafe { slice_from_raw_opt(rgba, rgba_len) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let r = match store.renderer(renderer) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let b = match store.bitmap(bitmap) {
                Ok(v) => v,
                Err(code) => return code,
            };
            r.update_bitmap_rgba(b, x, y, width, height, stride_bytes, slice)
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_display_list_create_from_ring(
    compositor: FerroHostHandle,
    ring_ptr: *const u8,
    ring_bytes: u32,
    out_display_list: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if out_display_list.is_null() {
            set_last_error("out_display_list pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let ring = match unsafe { slice_from_raw_opt(ring_ptr, ring_bytes) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        with_store_mut(|store| {
            let comp = match store.compositor(compositor) {
                Ok(c) => c.clone(),
                Err(code) => return code,
            };
            let cmds = match decode_display_list_ring(store, &comp, ring) {
                Ok(c) => c,
                Err(code) => return code,
            };
            let handle = store.insert(HostObject::DisplayList(HostDisplayList::new(cmds)));
            unsafe { *out_display_list = handle };
            FERRO_HOST_OK
        })
    })
}

// ============================================================================
// 10. Additive Zero-Copy External Texture & Marquee Hit-Test Rect Extensions (77..80, v1.5)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_host_external_texture_import(
    renderer: FerroHostHandle,
    desc: *const FerroHostExternalTextureDesc,
    out_bitmap: *mut FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if desc.is_null() {
            set_last_error("external texture descriptor pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        if out_bitmap.is_null() {
            set_last_error("out_bitmap pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        // SAFETY: Caller provides a valid readable pointer to `FerroHostExternalTextureDesc`.
        let desc_val = unsafe { *desc };
        with_store_mut(|store| {
            let bmp = {
                let r = match store.renderer(renderer) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                match r.import_external_texture(renderer, &desc_val) {
                    Ok(b) => b,
                    Err(code) => return code,
                }
            };
            let handle = store.insert(HostObject::Bitmap(bmp));
            // SAFETY: Checked non-null above.
            unsafe { *out_bitmap = handle };
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_external_texture_update_lease(
    renderer: FerroHostHandle,
    bitmap: FerroHostHandle,
    desc: *const FerroHostExternalTextureDesc,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if desc.is_null() {
            set_last_error("external texture descriptor pointer is null");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        // SAFETY: Caller provides a valid readable pointer to `FerroHostExternalTextureDesc`.
        let desc_val = unsafe { *desc };
        with_store_mut(|store| {
            let r = match store.renderer(renderer) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let b = match store.bitmap(bitmap) {
                Ok(v) => v,
                Err(code) => return code,
            };
            r.update_external_texture_lease(renderer, b, &desc_val)
        })
    })
}

#[no_mangle]
pub extern "C" fn ferro_host_external_texture_release(
    renderer: FerroHostHandle,
    bitmap: FerroHostHandle,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        with_store_mut(|store| {
            if let Err(code) = store.renderer(renderer) {
                return code;
            }
            let status = {
                let b = match store.bitmap(bitmap) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                HostRenderer::prepare_release_external_texture(renderer, b)
            };
            if status != FERRO_HOST_OK {
                return status;
            }
            if !store.release_now(bitmap) {
                set_last_error("invalid external texture bitmap handle");
                return FERRO_HOST_ERR_INVALID_HANDLE;
            }
            FERRO_HOST_OK
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_host_target_hit_test_rect(
    target: FerroHostHandle,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    crossing_mode: u32,
    out_hits: *mut FerroHostHitResult,
    capacity: u32,
    out_total: *mut u32,
) -> FerroHostStatus {
    ffi_guard(|| {
        clear_last_error();
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
            set_last_error("hit_test_rect coordinates and dimensions must be finite");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        if width < 0.0 || height < 0.0 {
            set_last_error("hit_test_rect width and height must be non-negative");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        if crossing_mode > FERRO_HOST_HIT_TEST_RECT_CROSSING {
            set_last_error(format!(
                "invalid hit_test_rect crossing_mode: {crossing_mode} (expected 0=WINDOW or 1=CROSSING)"
            ));
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        if capacity > 0 && out_hits.is_null() {
            set_last_error("out_hits pointer is null with non-zero capacity");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        with_store_mut(|store| {
            let t = match store.target(target) {
                Ok(v) => v,
                Err(code) => return code,
            };
            let (hits, total) = t.hit_test_rect(
                x,
                y,
                width,
                height,
                crossing_mode != FERRO_HOST_HIT_TEST_RECT_WINDOW,
                capacity as usize,
            );
            if !out_total.is_null() {
                // SAFETY: Caller supplies writable `out_total`.
                unsafe { *out_total = total };
            }
            if !out_hits.is_null() && capacity > 0 {
                let n = hits.len().min(capacity as usize);
                for (i, hit) in hits.iter().take(n).enumerate() {
                    // SAFETY: `i < capacity` and caller guarantees `out_hits` has `capacity` elements.
                    unsafe { out_hits.add(i).write(*hit) };
                }
            }
            FERRO_HOST_OK
        })
    })
}
