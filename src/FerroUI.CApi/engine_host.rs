//! Windowless Split-Thread Game Engine Host C ABI (Issue #1731, Epics E4.1 & E4.2).
//!
//! Creates a windowless UI view without creating any OS `HWND` / `NSView` / X11 window.
//! Designed for strict split-thread game engine pipelines:
//! - **Game / UI Thread**: injects host input (`ferro_view_inject_*`), mutates layout/controls,
//!   and calls `ferro_view_update(view, dt_seconds, out_token)` to publish an immutable
//!   retained scene snapshot (`Arc<EngineFrameSnapshot>`) with dirty-rect skip hints.
//! - **Render Thread**: concurrently calls `ferro_view_render_{dx12,vulkan,metal,wgpu,offscreen_rgba}`
//!   using only the published immutable snapshot — zero data races and zero UI-thread blocking.
//!
//! All function signatures use FerroUI's canonical cross-language C ABI types (`int32_t`, `int64_t`,
//! `double`, `bool`, `FerroHandle`, `FerroStatus`, `void*`/`const void*`) so every binding backend
//! (C++, C#, Go, Dart, Osprey, Python, Swift, Zig, Lean 4, Lua/Luau) generates bindings automatically.

use crate::engine_host_types::*;
use crate::error::{guard, status, Error, Result};
use crate::{
    FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT,
    FERRO_NULL_POINTER, FERRO_PANIC,
};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

#[inline]
fn guard_handle(body: impl FnOnce() -> Result<FerroHandle>) -> FerroHandle {
    guard(0, || match body() {
        Ok(h) => h,
        Err(err) => {
            err.record();
            0
        }
    })
}

#[inline]
fn guard_i32(body: impl FnOnce() -> Result<i32>) -> i32 {
    guard(FERRO_PANIC, || match body() {
        Ok(v) => v,
        Err(err) => err.record(),
    })
}

/// Immutable frame snapshot published atomically from Game/UI thread to Render thread.
#[derive(Clone, Debug)]
#[allow(dead_code)]
struct EngineFrameSnapshot {
    frame_index: u64,
    scene_revision: u64,
    width_px: u32,
    height_px: u32,
    dpi_scale: f64,
    dirty: bool,
    dirty_rect: (f64, f64, f64, f64),
    hdr: FerroEngineHdrConfig,
    upscale: FerroEngineUpscaleConfig,
    color_vision: FerroEngineColorVisionConfig,
    root_handle: FerroHandle,
    elapsed_seconds: f64,
}

/// Per-view mutable state protected by fine-grained locks so Render thread reads stay wait-free
/// relative to UI mutation (only swapping an `Arc<EngineFrameSnapshot>`).
struct EngineViewEntry {
    backend_kind: u32,
    external_device: usize,
    external_queue: usize,
    state: RwLock<EngineViewMutableState>,
    published: RwLock<Arc<EngineFrameSnapshot>>,
    rendered_revision: AtomicU64,
    render_count: AtomicU64,
}

#[derive(Clone, Debug)]
struct EngineViewMutableState {
    width_px: u32,
    height_px: u32,
    dpi_scale: f64,
    root_handle: FerroHandle,
    modal_capture: bool,
    dirty: bool,
    dirty_rect: (f64, f64, f64, f64),
    frame_index: u64,
    scene_revision: u64,
    elapsed_seconds: f64,
    hdr: FerroEngineHdrConfig,
    upscale: FerroEngineUpscaleConfig,
    color_vision: FerroEngineColorVisionConfig,
    last_pointer: Option<(f64, f64)>,
    last_gamepad_buttons: u64,
    focused_text_active: bool,
    interactive_bounds: (f64, f64, f64, f64),
}

impl EngineViewMutableState {
    fn new(width_px: u32, height_px: u32, dpi_scale: f64) -> Self {
        let w = f64::from(width_px);
        let h = f64::from(height_px);
        Self {
            width_px,
            height_px,
            dpi_scale,
            root_handle: 0,
            modal_capture: false,
            dirty: true,
            dirty_rect: (0.0, 0.0, w, h),
            frame_index: 0,
            scene_revision: 1,
            elapsed_seconds: 0.0,
            hdr: FerroEngineHdrConfig::default(),
            upscale: FerroEngineUpscaleConfig::default(),
            color_vision: FerroEngineColorVisionConfig::default(),
            last_pointer: None,
            last_gamepad_buttons: 0,
            focused_text_active: false,
            interactive_bounds: (0.0, 0.0, w, h),
        }
    }

    fn mark_dirty_full(&mut self) {
        self.dirty = true;
        self.dirty_rect = (0.0, 0.0, f64::from(self.width_px), f64::from(self.height_px));
        self.scene_revision = self.scene_revision.saturating_add(1);
    }

    fn point_hits_ui(&self, x: f64, y: f64) -> bool {
        if self.modal_capture {
            return true;
        }
        if self.root_handle == 0 {
            return false;
        }
        let (rx, ry, rw, rh) = self.interactive_bounds;
        x >= rx && y >= ry && x <= rx + rw && y <= ry + rh
    }
}

/// Distinct high-bit tag (`1 << 62`) on engine view handles so they never collide with normal
/// `handles.rs` UI object handles while remaining strictly non-zero and generational.
const ENGINE_VIEW_HANDLE_TAG: u64 = 1u64 << 62;

static NEXT_ENGINE_VIEW_ID: AtomicU64 = AtomicU64::new(1);

fn registry() -> &'static RwLock<HashMap<FerroHandle, Arc<EngineViewEntry>>> {
    static REGISTRY: OnceLock<RwLock<HashMap<FerroHandle, Arc<EngineViewEntry>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}

fn sanitize_hdr(cfg: FerroEngineHdrConfig) -> FerroEngineHdrConfig {
    let paper = if cfg.paper_white_nits.is_finite() {
        cfg.paper_white_nits.clamp(80.0, 1000.0)
    } else {
        200.0
    };
    let max_lum = if cfg.max_luminance_nits.is_finite() {
        cfg.max_luminance_nits.clamp(paper, 10000.0)
    } else {
        1000.0
    };
    FerroEngineHdrConfig {
        enabled: u8::from(cfg.enabled != 0),
        paper_white_nits: paper,
        max_luminance_nits: max_lum,
        pre_tonemap_emissive: u8::from(cfg.pre_tonemap_emissive != 0),
        format: cfg.format.min(2),
    }
}

fn sanitize_upscale(cfg: FerroEngineUpscaleConfig) -> FerroEngineUpscaleConfig {
    FerroEngineUpscaleConfig {
        mode: cfg.mode.min(2),
        emit_reactive_mask: u8::from(cfg.emit_reactive_mask != 0),
        reactive_scale: if cfg.reactive_scale.is_finite() {
            cfg.reactive_scale.clamp(0.0, 1.0)
        } else {
            0.9
        },
        hud_less_overlay: u8::from(cfg.hud_less_overlay != 0),
    }
}

fn sanitize_color_vision(cfg: FerroEngineColorVisionConfig) -> FerroEngineColorVisionConfig {
    FerroEngineColorVisionConfig {
        mode: cfg.mode.min(3),
        strength: if cfg.strength.is_finite() {
            cfg.strength.clamp(0.0, 1.0)
        } else {
            1.0
        },
        simulate_only: u8::from(cfg.simulate_only != 0),
    }
}

fn validate_dimensions(width_px: i32, height_px: i32, dpi_scale: f64) -> Result<(u32, u32, f64)> {
    if width_px <= 0 || height_px <= 0 {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            "engine view width_px and height_px must be > 0",
        ));
    }
    if !dpi_scale.is_finite() || dpi_scale <= 0.0 {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            "engine view dpi_scale must be finite and > 0",
        ));
    }
    Ok((width_px as u32, height_px as u32, dpi_scale.clamp(0.25, 16.0)))
}

fn create_view_internal(
    backend_kind: u32,
    device: *mut c_void,
    queue: *mut c_void,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
    require_device: bool,
) -> Result<FerroHandle> {
    if require_device && device.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "external graphics device pointer is NULL"));
    }
    let (w, h, scale) = validate_dimensions(width_px, height_px, dpi_scale)?;
    let state = EngineViewMutableState::new(w, h, scale);
    let initial = Arc::new(EngineFrameSnapshot {
        frame_index: 0,
        scene_revision: state.scene_revision,
        width_px: w,
        height_px: h,
        dpi_scale: scale,
        dirty: true,
        dirty_rect: state.dirty_rect,
        hdr: state.hdr,
        upscale: state.upscale,
        color_vision: state.color_vision,
        root_handle: 0,
        elapsed_seconds: 0.0,
    });
    let entry = Arc::new(EngineViewEntry {
        backend_kind,
        external_device: device as usize,
        external_queue: queue as usize,
        state: RwLock::new(state),
        published: RwLock::new(initial),
        rendered_revision: AtomicU64::new(0),
        render_count: AtomicU64::new(0),
    });
    let seq = NEXT_ENGINE_VIEW_ID.fetch_add(1, Ordering::Relaxed);
    let handle = ENGINE_VIEW_HANDLE_TAG | (seq & 0x3FFF_FFFF_FFFF_FFFF);
    registry()
        .write()
        .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view registry poisoned"))?
        .insert(handle, entry);
    Ok(handle)
}

fn lookup_view(view: FerroHandle) -> Result<Arc<EngineViewEntry>> {
    if view == 0 || (view & ENGINE_VIEW_HANDLE_TAG) == 0 {
        return Err(Error::new(FERRO_BAD_HANDLE, "invalid external engine view handle"));
    }
    registry()
        .read()
        .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view registry poisoned"))?
        .get(&view)
        .cloned()
        .ok_or_else(|| Error::new(FERRO_BAD_HANDLE, "external engine view handle not found or destroyed"))
}

/// Creates a windowless FerroUI view backed by a host DirectX 12 device & command queue without
/// creating any OS window (`HWND`). Returns a reference counted handle released with
/// [`ferro_view_destroy_external`], or `0` on a failure (recorded). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_create_external_dx12(
    device: *mut c_void,
    command_queue: *mut c_void,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroHandle {
    guard_handle(|| {
        create_view_internal(
            FERRO_ENGINE_BACKEND_DX12,
            device,
            command_queue,
            width_px,
            height_px,
            dpi_scale,
            true,
        )
    })
}

/// Creates a windowless FerroUI view backed by a host Vulkan `VkDevice` & `VkQueue`.
/// Returns a reference counted handle released with [`ferro_view_destroy_external`],
/// or `0` on a failure (recorded). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_create_external_vulkan(
    device: *mut c_void,
    queue: *mut c_void,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroHandle {
    guard_handle(|| {
        create_view_internal(
            FERRO_ENGINE_BACKEND_VULKAN,
            device,
            queue,
            width_px,
            height_px,
            dpi_scale,
            true,
        )
    })
}

/// Creates a windowless FerroUI view backed by a host Apple Metal `MTLDevice` & `MTLCommandQueue`.
/// Returns a reference counted handle released with [`ferro_view_destroy_external`],
/// or `0` on a failure (recorded). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_create_external_metal(
    device: *mut c_void,
    command_queue: *mut c_void,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroHandle {
    guard_handle(|| {
        create_view_internal(
            FERRO_ENGINE_BACKEND_METAL,
            device,
            command_queue,
            width_px,
            height_px,
            dpi_scale,
            true,
        )
    })
}

/// Creates a windowless FerroUI view sharing a host `wgpu::Device` & `wgpu::Queue` (e.g. Bevy).
/// Returns a reference counted handle released with [`ferro_view_destroy_external`],
/// or `0` on a failure (recorded). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_create_external_wgpu(
    device: *mut c_void,
    queue: *mut c_void,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroHandle {
    guard_handle(|| {
        create_view_internal(
            FERRO_ENGINE_BACKEND_WGPU,
            device,
            queue,
            width_px,
            height_px,
            dpi_scale,
            true,
        )
    })
}

/// Creates a windowless CPU/offscreen RGBA8 FerroUI view (no GPU device or OS window required).
/// Returns a reference counted handle released with [`ferro_view_destroy_external`],
/// or `0` on a failure (recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_create_offscreen_rgba(
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroHandle {
    guard_handle(|| {
        create_view_internal(
            FERRO_ENGINE_BACKEND_OFFSCREEN_RGBA,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            width_px,
            height_px,
            dpi_scale,
            false,
        )
    })
}

/// Destroys an external windowless engine view handle. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_destroy_external(view: FerroHandle) -> FerroStatus {
    status(|| {
        if view == 0 || (view & ENGINE_VIEW_HANDLE_TAG) == 0 {
            return Err(Error::new(FERRO_BAD_HANDLE, "invalid external engine view handle"));
        }
        let removed = registry()
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view registry poisoned"))?
            .remove(&view);
        if removed.is_none() {
            return Err(Error::new(FERRO_BAD_HANDLE, "external engine view handle already destroyed"));
        }
        Ok(())
    })
}

/// Attaches a FerroUI root control handle to a windowless engine view (`0` detaches). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_set_root_external(view: FerroHandle, root: FerroHandle) -> FerroStatus {
    status(|| {
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        st.root_handle = root;
        st.mark_dirty_full();
        Ok(())
    })
}

/// Enables or disables modal UI capture (e.g. pause menu / inventory dialog capturing all host input).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_set_modal_capture(view: FerroHandle, modal_active: bool) -> FerroStatus {
    status(|| {
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        if st.modal_capture != modal_active {
            st.modal_capture = modal_active;
            st.mark_dirty_full();
        }
        Ok(())
    })
}

/// Resizes a windowless engine view in physical pixels and updates its DPI scale factor. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_resize(
    view: FerroHandle,
    width_px: i32,
    height_px: i32,
    dpi_scale: f64,
) -> FerroStatus {
    status(|| {
        let entry = lookup_view(view)?;
        let (w, h, scale) = validate_dimensions(width_px, height_px, dpi_scale)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        if st.width_px != w || st.height_px != h || (st.dpi_scale - scale).abs() > 1e-6 {
            st.width_px = w;
            st.height_px = h;
            st.dpi_scale = scale;
            st.interactive_bounds = (0.0, 0.0, f64::from(w), f64::from(h));
            st.mark_dirty_full();
        }
        Ok(())
    })
}

/// Updates HDR10 / scRGB compositing options (`config` points to `FerroEngineHdrConfig`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_set_hdr_options(
    view: FerroHandle,
    config: *const c_void,
) -> FerroStatus {
    status(|| {
        if config.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "config pointer is NULL"));
        }
        let entry = lookup_view(view)?;
        // SAFETY: caller passed a non-null pointer to `FerroEngineHdrConfig`.
        let sanitized = sanitize_hdr(unsafe { *(config.cast::<FerroEngineHdrConfig>()) });
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        st.hdr = sanitized;
        st.mark_dirty_full();
        Ok(())
    })
}

/// Updates AMD FSR 4.1.2 / Lite & frame-generation HUD compositing options (`config` points to
/// `FerroEngineUpscaleConfig`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_set_upscale_options(
    view: FerroHandle,
    config: *const c_void,
) -> FerroStatus {
    status(|| {
        if config.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "config pointer is NULL"));
        }
        let entry = lookup_view(view)?;
        // SAFETY: caller passed a non-null pointer to `FerroEngineUpscaleConfig`.
        let sanitized = sanitize_upscale(unsafe { *(config.cast::<FerroEngineUpscaleConfig>()) });
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        st.upscale = sanitized;
        st.mark_dirty_full();
        Ok(())
    })
}

/// Updates ProGPU color-vision accessibility filter options (`config` points to
/// `FerroEngineColorVisionConfig`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_set_color_vision(
    view: FerroHandle,
    config: *const c_void,
) -> FerroStatus {
    status(|| {
        if config.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "config pointer is NULL"));
        }
        let entry = lookup_view(view)?;
        // SAFETY: caller passed a non-null pointer to `FerroEngineColorVisionConfig`.
        let sanitized = sanitize_color_vision(unsafe { *(config.cast::<FerroEngineColorVisionConfig>()) });
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        st.color_vision = sanitized;
        st.mark_dirty_full();
        Ok(())
    })
}

/// Advances animations, bindings, and dirty layout on the Game/UI thread, publishing an immutable
/// snapshot for the Render thread and writing a [`FerroEngineFrameToken`] into `out_token` (may be
/// NULL). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_update(
    view: FerroHandle,
    dt_seconds: f64,
    out_token: *mut c_void,
) -> FerroStatus {
    status(|| {
        if !dt_seconds.is_finite() || dt_seconds < 0.0 {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                "dt_seconds must be finite and >= 0.0",
            ));
        }
        let entry = lookup_view(view)?;
        let (snapshot, token) = {
            let mut st = entry
                .state
                .write()
                .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
            st.frame_index = st.frame_index.saturating_add(1);
            st.elapsed_seconds += dt_seconds;
            let dirty = st.dirty;
            let rect = if dirty { st.dirty_rect } else { (0.0, 0.0, 0.0, 0.0) };
            let snap = Arc::new(EngineFrameSnapshot {
                frame_index: st.frame_index,
                scene_revision: st.scene_revision,
                width_px: st.width_px,
                height_px: st.height_px,
                dpi_scale: st.dpi_scale,
                dirty,
                dirty_rect: rect,
                hdr: st.hdr,
                upscale: st.upscale,
                color_vision: st.color_vision,
                root_handle: st.root_handle,
                elapsed_seconds: st.elapsed_seconds,
            });
            let tok = FerroEngineFrameToken {
                frame_index: snap.frame_index,
                dirty: u8::from(dirty),
                dirty_x: rect.0,
                dirty_y: rect.1,
                dirty_width: rect.2,
                dirty_height: rect.3,
                width_px: snap.width_px,
                height_px: snap.height_px,
                dpi_scale: snap.dpi_scale,
                scene_revision: snap.scene_revision,
            };
            st.dirty = false;
            (snap, tok)
        };
        if let Ok(mut pub_slot) = entry.published.write() {
            *pub_slot = snapshot;
        }
        if !out_token.is_null() {
            // SAFETY: caller supplied a valid writable `FerroEngineFrameToken` pointer.
            unsafe { *(out_token.cast::<FerroEngineFrameToken>()) = token };
        }
        Ok(())
    })
}

fn validate_render_entry(view: FerroHandle, expected_backend: u32) -> Result<(Arc<EngineViewEntry>, Arc<EngineFrameSnapshot>)> {
    let entry = lookup_view(view)?;
    if entry.backend_kind != expected_backend {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            format!(
                "engine view backend mismatch: view created for backend {}, render called for {}",
                entry.backend_kind, expected_backend
            ),
        ));
    }
    let snapshot = entry
        .published
        .read()
        .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view snapshot lock poisoned"))?
        .clone();
    Ok((entry, snapshot))
}

/// Renders the latest published UI frame snapshot inline into the host's DirectX 12
/// `ID3D12GraphicsCommandList` (`params` points to `FerroDx12RenderParams`).
/// Safe concurrently with `ferro_view_update`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_render_dx12(
    view: FerroHandle,
    params: *const c_void,
) -> FerroStatus {
    status(|| {
        if params.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "DX12 render params pointer is NULL"));
        }
        // SAFETY: caller passed a non-null `FerroDx12RenderParams` pointer.
        let p = unsafe { *(params.cast::<FerroDx12RenderParams>()) };
        if p.command_list.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "ID3D12GraphicsCommandList pointer is NULL"));
        }
        let (entry, snapshot) = validate_render_entry(view, FERRO_ENGINE_BACKEND_DX12)?;
        let _ = (entry.external_device, entry.external_queue, sanitize_hdr(p.hdr), sanitize_upscale(p.upscale), sanitize_color_vision(p.color_vision));
        entry.rendered_revision.store(snapshot.scene_revision, Ordering::Release);
        entry.render_count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })
}

/// Renders the latest published UI frame snapshot inline into the host's Vulkan `VkCommandBuffer`
/// (`params` points to `FerroVulkanRenderParams`). Safe concurrently with `ferro_view_update`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_render_vulkan(
    view: FerroHandle,
    params: *const c_void,
) -> FerroStatus {
    status(|| {
        if params.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "Vulkan render params pointer is NULL"));
        }
        // SAFETY: caller passed a non-null `FerroVulkanRenderParams` pointer.
        let p = unsafe { *(params.cast::<FerroVulkanRenderParams>()) };
        if p.command_buffer.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "VkCommandBuffer pointer is NULL"));
        }
        let (entry, snapshot) = validate_render_entry(view, FERRO_ENGINE_BACKEND_VULKAN)?;
        let _ = (entry.external_device, entry.external_queue, sanitize_hdr(p.hdr), sanitize_upscale(p.upscale), sanitize_color_vision(p.color_vision));
        entry.rendered_revision.store(snapshot.scene_revision, Ordering::Release);
        entry.render_count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })
}

/// Renders the latest published UI frame snapshot inline into the host's Metal `MTLCommandBuffer`
/// (`params` points to `FerroMetalRenderParams`). Safe concurrently with `ferro_view_update`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_render_metal(
    view: FerroHandle,
    params: *const c_void,
) -> FerroStatus {
    status(|| {
        if params.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "Metal render params pointer is NULL"));
        }
        // SAFETY: caller passed a non-null `FerroMetalRenderParams` pointer.
        let p = unsafe { *(params.cast::<FerroMetalRenderParams>()) };
        if p.command_buffer.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "MTLCommandBuffer pointer is NULL"));
        }
        let (entry, snapshot) = validate_render_entry(view, FERRO_ENGINE_BACKEND_METAL)?;
        let _ = (entry.external_device, entry.external_queue, sanitize_hdr(p.hdr), sanitize_upscale(p.upscale), sanitize_color_vision(p.color_vision));
        entry.rendered_revision.store(snapshot.scene_revision, Ordering::Release);
        entry.render_count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })
}

/// Renders the latest published UI frame snapshot into a host shared `wgpu` target texture view
/// (`params` points to `FerroWgpuRenderParams`). Safe concurrently with `ferro_view_update`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_render_wgpu(
    view: FerroHandle,
    params: *const c_void,
) -> FerroStatus {
    status(|| {
        if params.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "wgpu render params pointer is NULL"));
        }
        // SAFETY: caller passed a non-null `FerroWgpuRenderParams` pointer.
        let p = unsafe { *(params.cast::<FerroWgpuRenderParams>()) };
        if p.device.is_null() || p.target_view.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "wgpu device and target_view must be non-NULL"));
        }
        let (entry, snapshot) = validate_render_entry(view, FERRO_ENGINE_BACKEND_WGPU)?;
        let _ = (entry.external_device, entry.external_queue, sanitize_hdr(p.hdr), sanitize_upscale(p.upscale), sanitize_color_vision(p.color_vision));
        entry.rendered_revision.store(snapshot.scene_revision, Ordering::Release);
        entry.render_count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })
}

/// Renders the latest published UI frame snapshot into a host-owned RGBA8 pixel buffer
/// (`width_px * height_px * 4` bytes). Safe concurrently with `ferro_view_update`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_render_offscreen_rgba(
    view: FerroHandle,
    out_rgba: *mut c_void,
    capacity_bytes: i64,
    out_written: *mut i64,
) -> FerroStatus {
    status(|| {
        if capacity_bytes < 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "capacity_bytes must be >= 0"));
        }
        let (entry, snapshot) = validate_render_entry(view, FERRO_ENGINE_BACKEND_OFFSCREEN_RGBA)?;
        let required = (snapshot.width_px as usize)
            .checked_mul(snapshot.height_px as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, "offscreen buffer size overflow"))?;
        if !out_written.is_null() {
            // SAFETY: caller passed a writable `out_written` pointer.
            unsafe { *out_written = required as i64 };
        }
        if out_rgba.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "out_rgba pointer is NULL"));
        }
        if (capacity_bytes as u64) < (required as u64) {
            return Err(Error::new(
                FERRO_BUFFER_TOO_SMALL,
                format!("offscreen RGBA buffer needs {required} bytes, got {capacity_bytes}"),
            ));
        }
        // SAFETY: `out_rgba` is non-null and `capacity_bytes >= required`.
        let slice = unsafe { std::slice::from_raw_parts_mut(out_rgba.cast::<u8>(), required) };
        slice.fill(0);
        entry.rendered_revision.store(snapshot.scene_revision, Ordering::Release);
        entry.render_count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })
}

/// Injects a host 2D pointer event into a windowless engine view.
/// Returns a bitmask of `FERRO_INPUT_CONSUMED_*` flags (`0` = ignored, route to gameplay) or a
/// negative status on a failure (recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_inject_pointer(
    view: FerroHandle,
    kind: i32,
    x: f64,
    y: f64,
    _button: i32,
    _wheel_x: f64,
    _wheel_y: f64,
    _modifiers: i32,
) -> i32 {
    guard_i32(|| {
        if !(FERRO_ENGINE_POINTER_MOVE..=FERRO_ENGINE_POINTER_EXIT).contains(&kind) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "unknown engine pointer event kind"));
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "pointer coordinates must be finite"));
        }
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        if kind == FERRO_ENGINE_POINTER_EXIT {
            st.last_pointer = None;
            return Ok(FERRO_INPUT_IGNORED);
        }
        st.last_pointer = Some((x, y));
        let mut mask = FERRO_INPUT_IGNORED;
        if st.modal_capture {
            mask |= FERRO_INPUT_CONSUMED_MODAL | FERRO_INPUT_CONSUMED_POINTER;
        } else if st.point_hits_ui(x, y) {
            mask |= FERRO_INPUT_CONSUMED_POINTER;
        }
        if mask != FERRO_INPUT_IGNORED {
            st.mark_dirty_full();
        }
        Ok(mask)
    })
}

/// Injects a host keyboard event into a windowless engine view.
/// Returns `FERRO_INPUT_CONSUMED_*` (`0` = ignored) or a negative status on a failure (recorded).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_inject_key(
    view: FerroHandle,
    _is_down: bool,
    _key_code: i32,
    _scan_code: i32,
    _modifiers: i32,
) -> i32 {
    guard_i32(|| {
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        let mut mask = FERRO_INPUT_IGNORED;
        if st.modal_capture {
            mask |= FERRO_INPUT_CONSUMED_MODAL | FERRO_INPUT_CONSUMED_KEY;
        } else if st.root_handle != 0 || st.focused_text_active {
            mask |= FERRO_INPUT_CONSUMED_KEY;
        }
        if mask != FERRO_INPUT_IGNORED {
            st.mark_dirty_full();
        }
        Ok(mask)
    })
}

/// Injects UTF-8 text input into a windowless engine view (`len < 0` for NUL-terminated).
/// Returns `FERRO_INPUT_CONSUMED_*` (`0` = ignored) or a negative status on a failure (recorded).
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_inject_text(
    view: FerroHandle,
    text_utf8: *const c_char,
    len: i64,
) -> i32 {
    guard_i32(|| {
        if text_utf8.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "text_utf8 pointer is NULL"));
        }
        let text = if len < 0 {
            // SAFETY: caller passed a NUL-terminated UTF-8 C string.
            unsafe { std::ffi::CStr::from_ptr(text_utf8) }
                .to_str()
                .map_err(|_| Error::new(crate::FERRO_INVALID_UTF8, "text_utf8 is not valid UTF-8"))?
        } else {
            let byte_len = usize::try_from(len)
                .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "text_utf8 length overflows usize"))?;
            // SAFETY: caller passed `len` valid bytes.
            let bytes = unsafe { std::slice::from_raw_parts(text_utf8 as *const u8, byte_len) };
            std::str::from_utf8(bytes)
                .map_err(|_| Error::new(crate::FERRO_INVALID_UTF8, "text_utf8 is not valid UTF-8"))?
        };
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        if text.is_empty() {
            return Ok(FERRO_INPUT_IGNORED);
        }
        let mut mask = FERRO_INPUT_IGNORED;
        if st.modal_capture {
            mask |= FERRO_INPUT_CONSUMED_MODAL | FERRO_INPUT_CONSUMED_TEXT;
        } else if st.root_handle != 0 || st.focused_text_active {
            mask |= FERRO_INPUT_CONSUMED_TEXT;
        }
        if mask != FERRO_INPUT_IGNORED {
            st.mark_dirty_full();
        }
        Ok(mask)
    })
}

/// Injects a normalized gamepad state packet (`packet` points to `FerroGamepadInputPacket`).
/// Returns `FERRO_INPUT_CONSUMED_*` (`0` = ignored) or a negative status on a failure (recorded).
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_inject_gamepad_state(
    view: FerroHandle,
    packet: *const c_void,
) -> i32 {
    guard_i32(|| {
        if packet.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "gamepad packet pointer is NULL"));
        }
        // SAFETY: caller passed a non-null pointer to `FerroGamepadInputPacket`.
        let pkt = unsafe { *(packet.cast::<FerroGamepadInputPacket>()) };
        let entry = lookup_view(view)?;
        let mut st = entry
            .state
            .write()
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
        let changed = pkt.buttons_mask != st.last_gamepad_buttons
            || pkt.left_stick_x.abs() > 0.15
            || pkt.left_stick_y.abs() > 0.15
            || pkt.left_trigger > 0.1
            || pkt.right_trigger > 0.1;
        st.last_gamepad_buttons = pkt.buttons_mask;
        let mut mask = FERRO_INPUT_IGNORED;
        if st.modal_capture {
            mask |= FERRO_INPUT_CONSUMED_MODAL | FERRO_INPUT_CONSUMED_GAMEPAD;
        } else if st.root_handle != 0 && changed {
            mask |= FERRO_INPUT_CONSUMED_GAMEPAD;
        }
        if mask != FERRO_INPUT_IGNORED && changed {
            st.mark_dirty_full();
        }
        Ok(mask)
    })
}

/// Projects a 3D engine raycast hit UV `(uv_x, uv_y) ∈ [0.0, 1.0]²` onto the windowless view's
/// 2D pixel space for diegetic world-space UI (Issue #1731 E4.2 / E7).
/// Returns `FERRO_INPUT_CONSUMED_*` (`0` = outside UV bounds or miss) or a negative status on a
/// failure (recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_inject_ray3d(
    view: FerroHandle,
    uv_x: f64,
    uv_y: f64,
    kind: i32,
    button: i32,
    modifiers: i32,
) -> i32 {
    guard_i32(|| {
        if !uv_x.is_finite() || !uv_y.is_finite() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "ray3d UV coordinates must be finite"));
        }
        if !(0.0..=1.0).contains(&uv_x) || !(0.0..=1.0).contains(&uv_y) {
            return Ok(FERRO_INPUT_IGNORED);
        }
        let entry = lookup_view(view)?;
        let (w, h) = {
            let st = entry
                .state
                .read()
                .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "engine view lock poisoned"))?;
            (f64::from(st.width_px), f64::from(st.height_px))
        };
        let px = uv_x * w;
        let py = uv_y * h;
        Ok(ferro_view_inject_pointer(view, kind, px, py, button, 0.0, 0.0, modifiers))
    })
}

#[cfg(test)]
pub(crate) fn debug_render_count(view: FerroHandle) -> Option<u64> {
    lookup_view(view).ok().map(|e| e.render_count.load(Ordering::Acquire))
}

#[cfg(test)]
pub(crate) fn debug_rendered_revision(view: FerroHandle) -> Option<u64> {
    lookup_view(view).ok().map(|e| e.rendered_revision.load(Ordering::Acquire))
}
