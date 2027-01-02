//! The windows of the Linux, Windows, and Android platforms: a surface of the WebGPU
//! implementation made from the handle of the window, which the platform hands out as a render
//! surface (`INativePlatformHandleSurface`: an `XID` on X11, a `wl_surface` on Wayland, an `HWND`
//! or `SwapChainPanel` on Windows, a `SurfaceView` on Android). The device is the backend's own,
//! on Vulkan or on Direct3D 12 (`ProGpuDevice::new`); on X11 the surface is made with a connection
//! to the X server of the backend's own, as an `XID` names the window on every connection, while
//! on Wayland the surface carries its own `wl_display` and `wl_surface` via `raw-window-handle`.
//!
//! A texture of the swap chain holds nothing of the frame before and the target keeps no copy,
//! so every frame draws the whole scene, as on a Metal surface.
//!
//! **Resizing.** A frame is drawn for the size of the window when it starts, and is not presented
//! if the window has another size by the time it is done: a swap chain of the old size would be
//! stretched to the window. While the sizes differ the target is not ready, the compositor skips
//! the frame and the platform renders the scene of the new size itself when it resizes.
//!
//! This file has `unsafe` for the handles of the window and the calls of the WebGPU C ABI.

use crate::device::{thread_is_ending, ProGpuEngine, TargetFormat};
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, PresentBlit};
use crate::groups::GroupTree;
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, INativePlatformHandleSurface, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo,
};
#[cfg(target_os = "linux")]
use ferroui_rendering_contracts::platform_core::raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use ferroui_rendering_contracts::rendering::composition::effects::{
    effect_prewarm_all_effects_since, effect_prewarm_generation,
};
use ferroui_rendering_contracts::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use progpu_native_sys::webgpu::*;
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

/// Whether a platform handle descriptor names a window/panel surface supported on this platform.
#[cfg(target_os = "linux")]
fn is_supported_window_descriptor(descriptor: Option<&str>) -> bool {
    matches!(descriptor, Some("XID") | Some("wl_surface"))
}
#[cfg(windows)]
fn is_supported_window_descriptor(descriptor: Option<&str>) -> bool {
    matches!(descriptor, Some("HWND") | Some("SwapChainPanel"))
}
#[cfg(target_os = "android")]
fn is_supported_window_descriptor(descriptor: Option<&str>) -> bool {
    descriptor == Some("SurfaceView")
}

/// The handle of the window a render surface is, when it is one of the kind of this platform.
fn native_handle(surface: &dyn IPlatformRenderSurface) -> Option<Rc<dyn INativePlatformHandleSurface>> {
    let kind = surface.try_get_surface_kind(TypeId::of::<dyn INativePlatformHandleSurface>())?;
    let handle = kind.downcast_ref::<Rc<dyn INativePlatformHandleSurface>>()?.clone();
    if !is_supported_window_descriptor(handle.handle_descriptor()) || handle.handle() == 0 {
        return None;
    }
    #[cfg(target_os = "linux")]
    if handle.handle_descriptor() == Some("wl_surface")
        && (!matches!(handle.raw_display_handle(), Some(RawDisplayHandle::Wayland(_)))
            || !matches!(handle.raw_window_handle(), Some(RawWindowHandle::Wayland(_))))
    {
        return None;
    }
    Some(handle)
}

/// Selects the native window handle surface to compose onto directly.
fn select_window_surface(
    surfaces: &[Arc<dyn IPlatformRenderSurface>],
) -> Option<&Arc<dyn IPlatformRenderSurface>> {
    // FerroUI.Wayland supplies configure-gated window surfaces alongside `WaylandPlatformHandle`.
    // Only bind a raw WebGPU surface directly to `wl_surface` when the caller supplied a
    // standalone pre-configured external handle (single handle surface with no framebuffer
    // surface), or when explicitly requested via `FERROUI_PROGPU_WAYLAND_DIRECT=1`.
    #[cfg(target_os = "linux")]
    let allow_raw_wayland = (surfaces.len() == 1
        && surfaces.iter().all(|s| s.as_framebuffer_surface().is_none()))
        || std::env::var("FERROUI_PROGPU_WAYLAND_DIRECT")
            .is_ok_and(|value| matches!(value.trim(), "1" | "true" | "TRUE" | "yes"));
    surfaces.iter().find(|surface| {
        let Some(handle) = native_handle(&***surface) else {
            return false;
        };
        #[cfg(target_os = "linux")]
        if handle.handle_descriptor() == Some("wl_surface") && !allow_raw_wayland {
            return false;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = handle;
        true
    })
}

/// Whether one of the surfaces is a window this module draws.
pub(crate) fn has_window(surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
    select_window_surface(surfaces).is_some()
}

/// Whether a scene of `scene` pixels is the one for a window of `window` pixels: the same size, or
/// one pixel off in either direction, the rounding between the logical size of the scene and the
/// pixels of the window.
fn scene_fits_window(scene: PixelSize, window: PixelSize) -> bool {
    (scene.width - window.width).abs() <= 1 && (scene.height - window.height).abs() <= 1
}

/// Native WebGPU surface source chain for Linux (`XID` on X11 or `wl_surface` on Wayland).
#[cfg(target_os = "linux")]
enum LinuxSurfaceSource {
    Xlib(WGPUSurfaceSourceXlibWindow),
    Wayland(WGPUSurfaceSourceWaylandSurface),
}

#[cfg(target_os = "linux")]
impl LinuxSurfaceSource {
    fn chain_ptr(&self) -> *mut WGPUChainedStruct {
        match self {
            LinuxSurfaceSource::Xlib(source) => {
                &source.chain as *const WGPUChainedStruct as *mut WGPUChainedStruct
            }
            LinuxSurfaceSource::Wayland(source) => {
                &source.chain as *const WGPUChainedStruct as *mut WGPUChainedStruct
            }
        }
    }
}

#[cfg(target_os = "linux")]
struct XlibConnection {
    xlib: x11_dl::xlib::Xlib,
    display: ptr::NonNull<x11_dl::xlib::Display>,
}

#[cfg(target_os = "linux")]
impl Drop for XlibConnection {
    fn drop(&mut self) {
        // SAFETY: the display was opened by `WindowDisplay::open` and is closed once after all
        // swapchain surfaces referencing it have dropped.
        unsafe { (self.xlib.XCloseDisplay)(self.display.as_ptr()) };
    }
}

/// What the surfaces of a context are made with on Linux: an optional Xlib display connection for
/// X11 `XID` windows; Wayland `wl_surface` windows carry their own `wl_display` handle.
#[cfg(target_os = "linux")]
pub(crate) struct WindowDisplay {
    xlib: Option<XlibConnection>,
}

#[cfg(target_os = "linux")]
impl WindowDisplay {
    /// Opens an X11 display connection when available (`DISPLAY`), while always succeeding on
    /// Linux so pure Wayland sessions without X11/XWayland can create `wl_surface` swapchains.
    pub(crate) fn open() -> Option<Rc<Self>> {
        let xlib = match x11_dl::xlib::Xlib::open() {
            Ok(xlib) => {
                // SAFETY: a null name opens the display of the environment; the connection is
                // closed when `XlibConnection` is dropped, after the surfaces made with it.
                ptr::NonNull::new(unsafe { (xlib.XOpenDisplay)(ptr::null()) })
                    .map(|display| XlibConnection { xlib, display })
            }
            Err(_) => None,
        };
        Some(Rc::new(Self { xlib }))
    }

    fn source(&self, handle: &dyn INativePlatformHandleSurface) -> Option<LinuxSurfaceSource> {
        if handle.handle_descriptor() == Some("wl_surface") {
            let RawDisplayHandle::Wayland(wl_display) = handle.raw_display_handle()? else {
                return None;
            };
            let RawWindowHandle::Wayland(wl_surface) = handle.raw_window_handle()? else {
                return None;
            };
            return Some(LinuxSurfaceSource::Wayland(WGPUSurfaceSourceWaylandSurface {
                chain: WGPUChainedStruct {
                    next: ptr::null_mut(),
                    sType: WGPUSType_SurfaceSourceWaylandSurface,
                },
                display: wl_display.display.as_ptr(),
                surface: wl_surface.surface.as_ptr(),
            }));
        }
        let Some(conn) = self.xlib.as_ref() else {
            notes::note_once(
                "no-x11",
                "no X11 display connection for XID window handle, windows are read back",
            );
            return None;
        };
        Some(LinuxSurfaceSource::Xlib(WGPUSurfaceSourceXlibWindow {
            chain: WGPUChainedStruct { next: ptr::null_mut(), sType: WGPUSType_SurfaceSourceXlibWindow },
            display: conn.display.as_ptr().cast(),
            window: handle.handle() as u64,
        }))
    }
}

#[cfg(target_os = "linux")]
impl Drop for WindowDisplay {
    fn drop(&mut self) {
        self.xlib.take();
    }
}

/// Native WebGPU surface source chain for Windows (`HWND` or `ISwapChainPanelNative`).
#[cfg(windows)]
enum WindowsSurfaceSource {
    Hwnd(WGPUSurfaceSourceWindowsHWND),
    SwapChainPanel(WGPUSurfaceSourceSwapChainPanel),
}

#[cfg(windows)]
impl WindowsSurfaceSource {
    fn chain_ptr(&self) -> *mut WGPUChainedStruct {
        match self {
            WindowsSurfaceSource::Hwnd(source) => {
                &source.chain as *const WGPUChainedStruct as *mut WGPUChainedStruct
            }
            WindowsSurfaceSource::SwapChainPanel(source) => {
                &source.chain as *const WGPUChainedStruct as *mut WGPUChainedStruct
            }
        }
    }
}

/// What the surfaces of a context are made with: nothing on Windows.
#[cfg(windows)]
pub(crate) struct WindowDisplay;

#[cfg(windows)]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        Some(Rc::new(Self))
    }

    fn source(&self, handle: &dyn INativePlatformHandleSurface) -> WindowsSurfaceSource {
        if handle.handle_descriptor() == Some("SwapChainPanel") {
            WindowsSurfaceSource::SwapChainPanel(WGPUSurfaceSourceSwapChainPanel {
                chain: WGPUChainedStruct {
                    next: ptr::null_mut(),
                    sType: WGPUSType_SurfaceSourceSwapChainPanel,
                },
                panelNative: handle.handle() as *mut _,
            })
        } else {
            WindowsSurfaceSource::Hwnd(WGPUSurfaceSourceWindowsHWND {
                chain: WGPUChainedStruct {
                    next: ptr::null_mut(),
                    sType: WGPUSType_SurfaceSourceWindowsHWND,
                },
                hinstance: ptr::null_mut(),
                hwnd: handle.handle() as *mut _,
            })
        }
    }
}

/// What the surfaces of a context are made with: nothing on Android (`ANativeWindow*`).
#[cfg(target_os = "android")]
pub(crate) struct WindowDisplay;

#[cfg(target_os = "android")]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        Some(Rc::new(Self))
    }

    fn source(&self, handle: &dyn INativePlatformHandleSurface) -> WGPUSurfaceSourceAndroidNativeWindow {
        WGPUSurfaceSourceAndroidNativeWindow {
            chain: WGPUChainedStruct { next: ptr::null_mut(), sType: WGPUSType_SurfaceSourceAndroidNativeWindow },
            window: handle.handle() as *mut _,
        }
    }
}

#[cfg(target_os = "android")]
mod android_native_window {
    use std::ffi::c_void;

    #[link(name = "android")]
    unsafe extern "C" {
        fn ANativeWindow_acquire(window: *mut c_void);
        fn ANativeWindow_release(window: *mut c_void);
    }

    pub(super) struct RetainedNativeWindow(*mut c_void);

    impl RetainedNativeWindow {
        pub(super) fn acquire(raw: isize) -> Option<Self> {
            let ptr = raw as *mut c_void;
            if ptr.is_null() {
                return None;
            }
            // SAFETY: caller passes a live `ANativeWindow*` from `SurfaceViewHandle::handle()`.
            // Acquiring a strong reference keeps the native window alive until `SwapChain::drop`
            // finishes releasing `WGPUSurface` (`VkSurfaceKHR`) even if Android's UI thread
            // concurrently runs `surfaceDestroyed()`.
            unsafe { ANativeWindow_acquire(ptr) };
            Some(Self(ptr))
        }
    }

    impl Drop for RetainedNativeWindow {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: matches `ANativeWindow_acquire` in `acquire`.
                unsafe { ANativeWindow_release(self.0) };
            }
        }
    }
}

/// Whether frames of windows are sent as groups: with `FERROUI_PROGPU_GROUPS=1`.
fn groups_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FERROUI_PROGPU_GROUPS").is_ok_and(|value| value.trim() == "1"))
}

fn custom_effect_prewarm_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FERROUI_PROGPU_PREWARM").as_deref() != Ok("0"))
}

/// What a surface is configured with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Configuration {
    format: WGPUTextureFormat,
    present_mode: WGPUPresentMode,
    alpha_mode: WGPUCompositeAlphaMode,
}

/// Cached capabilities queried once per `WGPUSurface`.
#[derive(Clone, Copy)]
struct SurfaceCaps {
    configuration: Configuration,
    target_format: TargetFormat,
    usage: WGPUTextureUsage,
    supports_copy_dst: bool,
}

/// Opt-in HDR swapchain format request controlled by `FERROUI_PROGPU_HDR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestedHdrMode {
    /// Standard 8-bit SDR (`BGRA8Unorm` / `RGBA8Unorm`).
    Sdr,
    /// 10-bit HDR10 BT.2100 PQ (`RGB10A2Unorm`) when exposed by the surface, else SDR fallback.
    Hdr10,
    /// 16-bit linear extended-range scRGB (`RGBA16Float`) when exposed by the surface, else SDR fallback.
    ScRgb,
}

fn parse_hdr_mode(raw: Option<&str>) -> RequestedHdrMode {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("hdr10" | "pq" | "bt2100" | "rgb10a2") => RequestedHdrMode::Hdr10,
        Some("scrgb" | "fp16" | "rgba16f" | "rgba16float" | "extended") => RequestedHdrMode::ScRgb,
        _ => RequestedHdrMode::Sdr,
    }
}

fn requested_hdr_mode() -> RequestedHdrMode {
    static MODE: std::sync::OnceLock<RequestedHdrMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| parse_hdr_mode(std::env::var("FERROUI_PROGPU_HDR").ok().as_deref()))
}

fn select_surface_format(
    formats: &[WGPUTextureFormat],
    hdr: RequestedHdrMode,
) -> Option<(WGPUTextureFormat, TargetFormat)> {
    match hdr {
        RequestedHdrMode::Hdr10 if formats.contains(&WGPUTextureFormat_RGB10A2Unorm) => {
            return Some((WGPUTextureFormat_RGB10A2Unorm, TargetFormat::Rgb10A2Unorm));
        }
        RequestedHdrMode::ScRgb if formats.contains(&WGPUTextureFormat_RGBA16Float) => {
            return Some((WGPUTextureFormat_RGBA16Float, TargetFormat::Rgba16Float));
        }
        _ => {}
    }
    if formats.contains(&WGPUTextureFormat_BGRA8Unorm) {
        Some((WGPUTextureFormat_BGRA8Unorm, TargetFormat::Bgra8))
    } else if formats.contains(&WGPUTextureFormat_RGBA8Unorm) {
        Some((WGPUTextureFormat_RGBA8Unorm, TargetFormat::Rgba8))
    } else {
        None
    }
}

fn select_present_mode(
    present_modes: &[WGPUPresentMode],
    override_raw: Option<&str>,
) -> WGPUPresentMode {
    if let Some(requested) = override_raw
        .map(|s| s.trim().to_ascii_lowercase())
        .and_then(|s| match s.as_str() {
            "fifo" | "vsync" => Some(WGPUPresentMode_Fifo),
            "fifo_relaxed" | "fiforelaxed" | "adaptive" => Some(WGPUPresentMode_FifoRelaxed),
            "mailbox" | "triple" => Some(WGPUPresentMode_Mailbox),
            "immediate" | "tearing" => Some(WGPUPresentMode_Immediate),
            _ => None,
        })
    {
        if present_modes.contains(&requested) {
            return requested;
        }
    }
    if present_modes.contains(&WGPUPresentMode_Mailbox) {
        WGPUPresentMode_Mailbox
    } else if present_modes.contains(&WGPUPresentMode_FifoRelaxed) {
        WGPUPresentMode_FifoRelaxed
    } else {
        WGPUPresentMode_Fifo
    }
}

/// The format, the presentation and the alpha of a swap chain out of what a surface offers, with
/// optional HDR format (`FERROUI_PROGPU_HDR`) and present-mode (`FERROUI_PROGPU_PRESENT_MODE`)
/// overrides and safe SDR/FIFO fallbacks.
fn choose_configuration_with_options(
    formats: &[WGPUTextureFormat],
    present_modes: &[WGPUPresentMode],
    alpha_modes: &[WGPUCompositeAlphaMode],
    hdr: RequestedHdrMode,
    present_mode_override: Option<&str>,
) -> Option<(Configuration, TargetFormat)> {
    let (format, target_format) = select_surface_format(formats, hdr)?;
    let present_mode = select_present_mode(present_modes, present_mode_override);
    let alpha_mode = if alpha_modes.contains(&WGPUCompositeAlphaMode_Opaque) {
        WGPUCompositeAlphaMode_Opaque
    } else {
        alpha_modes.first().copied().unwrap_or(WGPUCompositeAlphaMode_Auto)
    };
    Some((Configuration { format, present_mode, alpha_mode }, target_format))
}

/// Default SDR swap-chain configuration selection.
#[cfg(test)]
fn choose_configuration(
    formats: &[WGPUTextureFormat],
    present_modes: &[WGPUPresentMode],
    alpha_modes: &[WGPUCompositeAlphaMode],
) -> Option<Configuration> {
    choose_configuration_with_options(
        formats,
        present_modes,
        alpha_modes,
        RequestedHdrMode::Sdr,
        None,
    )
    .map(|(configuration, _)| configuration)
}

/// What to do with the status of a texture asked of a swap chain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Acquired {
    /// Draw into it.
    Texture,
    /// Draw into it, and configure the swap chain again before the next frame.
    Suboptimal,
    /// Configure the swap chain again and ask once more.
    Reconfigure,
    /// The window shows no frame now (it is hidden, or the wait timed out).
    Skip,
    /// Something failed, which is logged.
    Failed,
}

fn acquired(status: WGPUSurfaceGetCurrentTextureStatus) -> Acquired {
    // The constants of the C header under upper-case names, as constants in patterns are named.
    use progpu_native_sys::webgpu::{
        WGPUSurfaceGetCurrentTextureStatus_Lost as LOST,
        WGPUSurfaceGetCurrentTextureStatus_Occluded as OCCLUDED,
        WGPUSurfaceGetCurrentTextureStatus_Outdated as OUTDATED,
        WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal as SUCCESS_OPTIMAL,
        WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal as SUCCESS_SUBOPTIMAL,
        WGPUSurfaceGetCurrentTextureStatus_Timeout as TIMEOUT,
    };
    match status {
        SUCCESS_OPTIMAL => Acquired::Texture,
        SUCCESS_SUBOPTIMAL => Acquired::Suboptimal,
        OUTDATED | LOST => Acquired::Reconfigure,
        TIMEOUT | OCCLUDED => Acquired::Skip,
        _ => Acquired::Failed,
    }
}

/// The surface of a window with the configuration of its swap chain and the engine for its format.
struct SwapChain {
    surface: WGPUSurface,
    #[cfg(target_os = "android")]
    _native_window: android_native_window::RetainedNativeWindow,
    window_handle: isize,
    caps: SurfaceCaps,
    configured: bool,
    size: (u32, u32),
    engine: Option<(WGPUTextureFormat, Rc<ProGpuEngine>)>,
    reconfigure: bool,
}

impl Drop for SwapChain {
    fn drop(&mut self) {
        if thread_is_ending() {
            return;
        }
        // SAFETY: the surface is owned here; `_native_window` (on Android) and `WindowDisplay`
        // (on Linux) drop AFTER this `Drop::drop` body finishes.
        unsafe { wgpuSurfaceRelease(self.surface) };
    }
}

/// A texture of the swap chain, for one frame.
struct WindowFrame {
    texture: WGPUTexture,
    engine: Rc<ProGpuEngine>,
    supports_copy_dst: bool,
}

/// What a target and the frames it has begun share.
struct WindowState {
    // Field drop order matters on X11: `swap_chain` must drop first so `wgpuSurfaceRelease` runs
    // while the X11 `Display*` inside `display` and the `WGPUInstance` inside `gpu` are still live.
    swap_chain: RefCell<Option<SwapChain>>,
    display: Rc<WindowDisplay>,
    gpu: Rc<Gpu>,
    tree: RefCell<GroupTree>,
    seen_effect_generation: Cell<u64>,
    disposed: Cell<bool>,
}

impl WindowState {
    fn create_swap_chain(
        &self,
        handle: &dyn INativePlatformHandleSurface,
        raw_handle: isize,
    ) -> Option<SwapChain> {
        #[cfg(target_os = "android")]
        let native_window = android_native_window::RetainedNativeWindow::acquire(raw_handle)?;
        #[cfg(target_os = "linux")]
        let source = self.display.source(handle)?;
        #[cfg(not(target_os = "linux"))]
        let source = self.display.source(handle);
        #[cfg(any(target_os = "linux", windows))]
        let next_in_chain = source.chain_ptr();
        #[cfg(not(any(target_os = "linux", windows)))]
        let next_in_chain = &source.chain as *const WGPUChainedStruct as *mut WGPUChainedStruct;
        let descriptor = WGPUSurfaceDescriptor {
            nextInChain: next_in_chain,
            label: WGPUStringView { data: ptr::null(), length: 0 },
        };
        // SAFETY: the handle is the window of a top-level of the platform (and retained on Android
        // by `native_window`), and the target releases the surface when it is disposed; the
        // connection is held by the target; the descriptor and its chain are borrowed for the call.
        let surface = unsafe { wgpuInstanceCreateSurface(self.gpu.device().instance(), &descriptor) };
        if surface.is_null() {
            notes::failure("the WebGPU implementation made no surface for the window");
            return None;
        }
        // SAFETY: an all-zero value is the empty capabilities the call fills in.
        let mut capabilities: WGPUSurfaceCapabilities = unsafe { std::mem::zeroed() };
        // SAFETY: the surface and the adapter are alive; the capabilities are written by the call
        // and their members freed below.
        let status = unsafe { wgpuSurfaceGetCapabilities(surface, self.gpu.device().adapter(), &mut capabilities) };
        if status != WGPUStatus_Success {
            unsafe { wgpuSurfaceRelease(surface) };
            notes::failure("the surface of the window reports no capabilities");
            return None;
        }
        let usages = capabilities.usages;
        let present_override = std::env::var("FERROUI_PROGPU_PRESENT_MODE").ok();
        // SAFETY: the call succeeded, so each array holds its count of values until it is freed.
        let chosen = unsafe {
            choose_configuration_with_options(
                raw_slice(capabilities.formats, capabilities.formatCount),
                raw_slice(capabilities.presentModes, capabilities.presentModeCount),
                raw_slice(capabilities.alphaModes, capabilities.alphaModeCount),
                requested_hdr_mode(),
                present_override.as_deref(),
            )
        };
        // SAFETY: the members were allocated by the call above.
        unsafe { wgpuSurfaceCapabilitiesFreeMembers(capabilities) };
        let Some((configuration, target_format)) = chosen else {
            unsafe { wgpuSurfaceRelease(surface) };
            notes::failure("the surface of the window has no supported SDR/HDR color format");
            return None;
        };
        let supports_copy_dst = (usages & WGPUTextureUsage_CopyDst) != 0;
        let mut usage = WGPUTextureUsage_RenderAttachment;
        if supports_copy_dst {
            usage |= WGPUTextureUsage_CopyDst;
        }
        if (usages & WGPUTextureUsage_CopySrc) != 0 {
            usage |= WGPUTextureUsage_CopySrc;
        }
        Some(SwapChain {
            surface,
            #[cfg(target_os = "android")]
            _native_window: native_window,
            window_handle: raw_handle,
            caps: SurfaceCaps { configuration, target_format, usage, supports_copy_dst },
            configured: false,
            size: (0, 0),
            engine: None,
            reconfigure: false,
        })
    }

    /// Ensures the swap chain surface exists and returns its cached `(TargetFormat, supports_copy_dst)`.
    fn ensure_surface_caps(&self, handle: &dyn INativePlatformHandleSurface) -> Option<(TargetFormat, bool)> {
        let raw_handle = handle.handle();
        if raw_handle == 0 {
            *self.swap_chain.borrow_mut() = None;
            return None;
        }
        let mut slot = self.swap_chain.borrow_mut();
        if slot.as_ref().is_some_and(|sc| sc.window_handle != raw_handle) {
            *slot = None;
        }
        if slot.is_none() {
            *slot = self.create_swap_chain(handle, raw_handle);
        }
        slot.as_ref().map(|sc| (sc.caps.target_format, sc.caps.supports_copy_dst))
    }

    /// Configures the swap chain for `width` by `height` pixels using cached `SurfaceCaps`.
    fn configure(&self, swap_chain: &mut SwapChain, width: u32, height: u32) -> bool {
        swap_chain.configured = false;
        let configuration = swap_chain.caps.configuration;
        let format = swap_chain.caps.target_format;
        if swap_chain.engine.as_ref().is_none_or(|(engine_format, _)| *engine_format != configuration.format) {
            let engine = match format {
                TargetFormat::Bgra8 => {
                    if groups_on() {
                        self.gpu.engine(TargetFormat::Bgra8)
                    } else {
                        self.gpu.bgra_layer().cloned()
                    }
                }
                TargetFormat::Rgba8 => {
                    if groups_on() {
                        self.gpu.engine(TargetFormat::Rgba8)
                    } else {
                        self.gpu.offscreen().cloned()
                    }
                }
                TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => self.gpu.engine(format),
            };
            let Some(engine) = engine else { return false };
            swap_chain.engine = Some((configuration.format, engine));
        }

        let config = WGPUSurfaceConfiguration {
            nextInChain: ptr::null_mut(),
            device: self.gpu.device().device(),
            format: configuration.format,
            usage: swap_chain.caps.usage,
            width,
            height,
            viewFormatCount: 0,
            viewFormats: ptr::null(),
            alphaMode: configuration.alpha_mode,
            presentMode: configuration.present_mode,
        };
        // SAFETY: the surface and the device are alive; the configuration is borrowed. A failure
        // leaves the surface unconfigured, which the next texture asked of it reports.
        unsafe { wgpuSurfaceConfigure(swap_chain.surface, &config) };
        swap_chain.configured = true;
        swap_chain.size = (width, height);
        true
    }

    /// The texture of the swap chain the frame is drawn into, at `width` by `height`, or `None`
    /// when the window shows no frame now.
    fn acquire(&self, handle: &dyn INativePlatformHandleSurface, width: u32, height: u32) -> Option<WindowFrame> {
        let mut slot = self.swap_chain.borrow_mut();
        let raw_handle = handle.handle();
        if raw_handle == 0 {
            *slot = None;
            return None;
        }
        if slot.as_ref().is_some_and(|sc| sc.window_handle != raw_handle) {
            *slot = None;
        }
        if slot.is_none() {
            *slot = self.create_swap_chain(handle, raw_handle);
        }
        let swap_chain = slot.as_mut()?;
        let stale = !swap_chain.configured || swap_chain.size != (width, height) || swap_chain.reconfigure;
        if stale {
            swap_chain.reconfigure = false;
            if !self.configure(swap_chain, width, height) {
                return None;
            }
        }
        for attempt in 0..2 {
            // SAFETY: an all-zero value is the empty result the call fills in.
            let mut result: WGPUSurfaceTexture = unsafe { std::mem::zeroed() };
            // SAFETY: the surface is alive and configured; the result is written by the call.
            unsafe { wgpuSurfaceGetCurrentTexture(swap_chain.surface, &mut result) };
            let action = if result.texture.is_null() && matches!(acquired(result.status), Acquired::Texture | Acquired::Suboptimal) {
                Acquired::Failed
            } else {
                acquired(result.status)
            };
            // A texture that comes with a status that is not drawn to is given back.
            if !result.texture.is_null() && !matches!(action, Acquired::Texture | Acquired::Suboptimal) {
                // SAFETY: the reference of the result is owned here.
                unsafe { wgpuTextureRelease(result.texture) };
            }
            match action {
                Acquired::Texture | Acquired::Suboptimal => {
                    // On Android Vulkan, SurfaceFlinger / emulator frequently returns `Suboptimal`
                    // on every frame when `preTransform != currentTransform`; reconfiguring every
                    // frame triggers `vkDeviceWaitIdle` + full swapchain rebuild.
                    #[cfg(not(target_os = "android"))]
                    {
                        swap_chain.reconfigure = action == Acquired::Suboptimal;
                    }
                    let engine = swap_chain.engine.as_ref()?.1.clone();
                    return Some(WindowFrame {
                        texture: result.texture,
                        engine,
                        supports_copy_dst: swap_chain.caps.supports_copy_dst,
                    });
                }
                Acquired::Reconfigure if attempt == 0 => {
                    if !self.configure(swap_chain, width, height) {
                        return None;
                    }
                }
                Acquired::Failed => {
                    // A configuration that failed reports here: the next frame configures again.
                    swap_chain.configured = false;
                    notes::failure("the swap chain of the window gave no texture");
                    return None;
                }
                _ => return None,
            }
        }
        None
    }

    /// Draws what was recorded into the swap chain and presents it, unless the window has another
    /// size by now.
    fn present(&self, handle: &dyn INativePlatformHandleSurface, size: PixelSize, recording: &mut crate::gpu::Recording) {
        if self.disposed.get() || !scene_fits_window(size, handle.size()) {
            return;
        }
        let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
        let Some(frame) = self.acquire(handle, width, height) else { return };
        let use_groups = groups_on();
        let mut on_present_done: Option<Box<dyn FnOnce()>> = None;
        let mut drawn: Result<(), String> = Ok(());
        let post_blit = if let Some(present_blit) =
            recording.present_blit.take().filter(|_| frame.supports_copy_dst)
        {
            let has_overlay = recording.scene.command_count() > 0;
            match present_blit {
                PresentBlit::Copy(src_texture, post_blit, copy_done) => {
                    let copy_w = width.min(src_texture.width());
                    let copy_h = height.min(src_texture.height());
                    let needs_clear = width > src_texture.width() || height > src_texture.height();
                    if !has_overlay && !needs_clear {
                        self.gpu.device().copy_texture(src_texture.raw(), frame.texture, copy_w, copy_h);
                    } else {
                        // SAFETY: `frame.texture` is the current swapchain texture for this frame.
                        let view = unsafe { wgpuTextureCreateView(frame.texture, ptr::null()) };
                        if needs_clear {
                            self.gpu.device().copy_texture_cleared(
                                src_texture.raw(),
                                frame.texture,
                                view,
                                copy_w,
                                copy_h,
                            );
                        } else {
                            self.gpu.device().copy_texture(src_texture.raw(), frame.texture, copy_w, copy_h);
                        }
                        if has_overlay {
                            drawn = recording.render(&frame.engine, view, width, height, true);
                        }
                        unsafe { wgpuTextureViewRelease(view) };
                    }
                    on_present_done = Some(copy_done);
                    Some(post_blit)
                }
                PresentBlit::RenderAndCopy(src_w, src_h, render_and_copy) => {
                    let needs_clear = width > src_w || height > src_h;
                    if !has_overlay && !needs_clear {
                        on_present_done = Some(render_and_copy(frame.texture, None, width, height));
                    } else {
                        // SAFETY: `frame.texture` is the current swapchain texture for this frame.
                        let view = unsafe { wgpuTextureCreateView(frame.texture, ptr::null()) };
                        on_present_done = Some(render_and_copy(frame.texture, Some(view), width, height));
                        if has_overlay {
                            drawn = recording.render(&frame.engine, view, width, height, true);
                        }
                        unsafe { wgpuTextureViewRelease(view) };
                    }
                    None
                }
            }
        } else {
            // SAFETY: `frame.texture` is the current swapchain texture for this frame.
            let view = unsafe { wgpuTextureCreateView(frame.texture, ptr::null()) };
            drawn = if use_groups {
                recording.render_whole(&frame.engine, view, width, height, &mut self.tree.borrow_mut())
            } else {
                recording.render(&frame.engine, view, width, height, false)
            };
            unsafe { wgpuTextureViewRelease(view) };
            None
        };
        if let Some(post_blit) = post_blit {
            post_blit();
        }
        if let Err(error) = &drawn {
            notes::failure(&format!("a frame of a window was not drawn: {error}"));
        } else if let Some(swap_chain) = self.swap_chain.borrow().as_ref() {
            // SAFETY: the texture is the current one of this surface and was rendered to.
            if unsafe { wgpuSurfacePresent(swap_chain.surface) } != WGPUStatus_Success {
                notes::failure("the frame of a window was not presented");
            }
        }
        // SAFETY: the reference of the texture is owned here; the swap chain keeps the texture.
        unsafe { wgpuTextureRelease(frame.texture) };
        if let Some(done) = on_present_done {
            done();
        }
        if custom_effect_prewarm_enabled() {
            let gen = effect_prewarm_generation();
            let seen = self.seen_effect_generation.get();
            if gen > seen {
                self.seen_effect_generation.set(gen);
                let effects = effect_prewarm_all_effects_since(seen);
                if !effects.is_empty() {
                    if let Some(layer_effects) = self.gpu.effects() {
                        for effect in &effects {
                            let _ = layer_effects.prewarm_custom_effect(effect);
                        }
                    }
                }
            }
        }
    }
}

/// A slice of what a C call returned.
///
/// # Safety
/// With a count that is not zero, `data` points at that many values, alive for `'a`.
unsafe fn raw_slice<'a, T>(data: *const T, count: usize) -> &'a [T] {
    if count == 0 || data.is_null() {
        &[]
    } else {
        // SAFETY: the contract of this function.
        unsafe { std::slice::from_raw_parts(data, count) }
    }
}

/// The render target of a window of the Linux, Windows, or Android platform, drawn through a
/// surface of the WebGPU implementation.
pub(crate) struct WindowRenderTarget {
    state: Rc<WindowState>,
    platform_surface: Arc<dyn IPlatformRenderSurface>,
    scene: Rc<RefCell<Option<SceneBuilder>>>,
    frame_target_scaling: Rc<Cell<f64>>,
}

impl WindowRenderTarget {
    /// The target of the first surface that is a window, if one is.
    pub(crate) fn try_new(
        gpu: &Rc<Gpu>,
        display: &Rc<WindowDisplay>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Option<Self> {
        let surface = select_window_surface(surfaces)?;
        Some(Self {
            state: Rc::new(WindowState {
                gpu: gpu.clone(),
                display: display.clone(),
                swap_chain: RefCell::new(None),
                tree: RefCell::new(GroupTree::new()),
                seen_effect_generation: Cell::new(0),
                disposed: Cell::new(false),
            }),
            platform_surface: surface.clone(),
            scene: Rc::new(RefCell::new(None)),
            frame_target_scaling: Rc::new(Cell::new(1.0)),
        })
    }
}

impl IRenderTarget for WindowRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties {
            retains_previous_frame_contents: false,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }

    fn prepare_frame_ahead(&self, _scene_info: &RenderTargetSceneInfo) -> bool {
        if _scene_info.scaling.is_finite() && _scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(_scene_info.scaling);
        }
        !groups_on()
    }

    fn clips_regions_per_draw(&self) -> bool {
        false
    }

    fn create_drawing_context(&self, scene_info: &RenderTargetSceneInfo) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        match self.try_create_drawing_context(scene_info) {
            Ok(context) => context,
            Err(error) => {
                notes::failure(&format!("a frame of a window was not begun: {error}"));
                (Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)), RenderTargetDrawingContextProperties::default())
            }
        }
    }

    fn try_create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
        if self.state.disposed.get() {
            return Err(RenderTargetCorruptedError::new_with_message("The render target of the window was disposed.").into());
        }
        let Some(handle) = native_handle(&*self.platform_surface) else {
            return Err(RenderTargetNotReadyError::new_with_message("The surface of the window has no handle.").into());
        };
        let size = handle.size();
        if size.width <= 0 || size.height <= 0 || !scene_fits_window(scene_info.size, size) {
            return Err(RenderTargetNotReadyError::new().into());
        }
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(scene_info.scaling);
        }

        let use_groups = groups_on();
        let surface_caps = self.state.ensure_surface_caps(&*handle);
        let scene = self.scene.borrow_mut().take().unwrap_or_default();
        let (state, slot) = (self.state.clone(), self.scene.clone());
        let mut context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.state.gpu.clone()),
            Some(Box::new(move |mut recording| {
                state.present(&*handle, size, &mut recording);
                crate::perf::window_frame();
                *slot.borrow_mut() = Some(recording.scene);
            })),
        )
        .with_target_size(size.width as u32, size.height as u32)
        .with_scene_info(scene_info)
        .with_frame_target_scaling(self.frame_target_scaling.clone());
        if use_groups {
            context = context.with_groups();
        } else if let Some((target_format, true)) = surface_caps {
            context = context.with_pipelined_target(target_format);
        }
        Ok((Box::new(context), RenderTargetDrawingContextProperties { previous_frame_is_retained: false }))
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        if self.state.disposed.get() {
            PlatformRenderTargetState::DISPOSED
        } else if native_handle(&*self.platform_surface).is_none() {
            PlatformRenderTargetState::NOT_READY_TRY_LATER
        } else {
            PlatformRenderTargetState::READY
        }
    }

    fn dispose(&self) {
        self.state.disposed.set(true);
        *self.scene.borrow_mut() = None;
        *self.state.swap_chain.borrow_mut() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_fits_a_window_of_its_size_up_to_a_pixel_of_rounding() {
        let window = PixelSize::new(1400, 1000);
        assert!(scene_fits_window(PixelSize::new(1400, 1000), window));
        assert!(scene_fits_window(PixelSize::new(1399, 1001), window));
        assert!(!scene_fits_window(PixelSize::new(1026, 671), window));
        assert!(!scene_fits_window(PixelSize::new(1400, 1002), window));
    }

    #[test]
    fn a_swap_chain_prefers_bgra_without_waiting_and_opaque() {
        let chosen = choose_configuration(
            &[WGPUTextureFormat_RGBA8UnormSrgb, WGPUTextureFormat_RGBA8Unorm, WGPUTextureFormat_BGRA8Unorm],
            &[WGPUPresentMode_Fifo, WGPUPresentMode_Mailbox],
            &[WGPUCompositeAlphaMode_Premultiplied, WGPUCompositeAlphaMode_Opaque],
        );
        assert_eq!(
            Some(Configuration {
                format: WGPUTextureFormat_BGRA8Unorm,
                present_mode: WGPUPresentMode_Mailbox,
                alpha_mode: WGPUCompositeAlphaMode_Opaque,
            }),
            chosen
        );
    }

    #[test]
    fn a_swap_chain_takes_what_a_surface_has() {
        let chosen = choose_configuration(
            &[WGPUTextureFormat_RGBA8Unorm],
            &[WGPUPresentMode_Fifo],
            &[WGPUCompositeAlphaMode_Premultiplied],
        );
        assert_eq!(
            Some(Configuration {
                format: WGPUTextureFormat_RGBA8Unorm,
                present_mode: WGPUPresentMode_Fifo,
                alpha_mode: WGPUCompositeAlphaMode_Premultiplied,
            }),
            chosen
        );
        assert_eq!(None, choose_configuration(&[WGPUTextureFormat_RGBA8UnormSrgb], &[WGPUPresentMode_Fifo], &[]));
    }

    #[test]
    fn the_status_of_a_texture_says_what_to_do() {
        assert_eq!(Acquired::Texture, acquired(WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal));
        assert_eq!(Acquired::Suboptimal, acquired(WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal));
        assert_eq!(Acquired::Reconfigure, acquired(WGPUSurfaceGetCurrentTextureStatus_Outdated));
        assert_eq!(Acquired::Reconfigure, acquired(WGPUSurfaceGetCurrentTextureStatus_Lost));
        assert_eq!(Acquired::Skip, acquired(WGPUSurfaceGetCurrentTextureStatus_Timeout));
        assert_eq!(Acquired::Skip, acquired(WGPUSurfaceGetCurrentTextureStatus_Occluded));
        assert_eq!(Acquired::Failed, acquired(WGPUSurfaceGetCurrentTextureStatus_Error));
    }

    #[test]
    fn hdr_and_present_mode_selection_fall_back_safely() {
        assert_eq!(parse_hdr_mode(None), RequestedHdrMode::Sdr);
        assert_eq!(parse_hdr_mode(Some("hdr10")), RequestedHdrMode::Hdr10);
        assert_eq!(parse_hdr_mode(Some("pq")), RequestedHdrMode::Hdr10);
        assert_eq!(parse_hdr_mode(Some("scRGB")), RequestedHdrMode::ScRgb);
        assert_eq!(parse_hdr_mode(Some("fp16")), RequestedHdrMode::ScRgb);

        let formats = [
            WGPUTextureFormat_BGRA8Unorm,
            WGPUTextureFormat_RGB10A2Unorm,
            WGPUTextureFormat_RGBA16Float,
        ];
        assert_eq!(
            select_surface_format(&formats, RequestedHdrMode::Hdr10),
            Some((WGPUTextureFormat_RGB10A2Unorm, TargetFormat::Rgb10A2Unorm))
        );
        assert_eq!(
            select_surface_format(&formats, RequestedHdrMode::ScRgb),
            Some((WGPUTextureFormat_RGBA16Float, TargetFormat::Rgba16Float))
        );
        assert_eq!(
            select_surface_format(&[WGPUTextureFormat_BGRA8Unorm], RequestedHdrMode::Hdr10),
            Some((WGPUTextureFormat_BGRA8Unorm, TargetFormat::Bgra8))
        );

        let modes = [
            WGPUPresentMode_Fifo,
            WGPUPresentMode_Mailbox,
            WGPUPresentMode_Immediate,
        ];
        assert_eq!(select_present_mode(&modes, Some("vsync")), WGPUPresentMode_Fifo);
        assert_eq!(select_present_mode(&modes, Some("immediate")), WGPUPresentMode_Immediate);
        assert_eq!(select_present_mode(&modes, Some("adaptive")), WGPUPresentMode_Mailbox);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_wayland_surface_source_builds_without_x11_connection() {
        use ferroui_rendering_contracts::platform::IPlatformHandle;
        use ferroui_rendering_contracts::platform_core::raw_window_handle::{
            WaylandDisplayHandle, WaylandWindowHandle,
        };
        use std::any::Any;
        use std::ffi::c_void;
        use std::ptr::NonNull;

        #[derive(Clone)]
        struct FakeWaylandSurface {
            display: usize,
            surface: usize,
        }

        impl IPlatformHandle for FakeWaylandSurface {
            fn handle(&self) -> isize {
                self.surface as isize
            }

            fn handle_descriptor(&self) -> Option<&str> {
                Some("wl_surface")
            }

            fn as_any(&self) -> &dyn Any {
                self
            }

            fn raw_display_handle(&self) -> Option<RawDisplayHandle> {
                NonNull::new(self.display as *mut c_void)
                    .map(|ptr| RawDisplayHandle::Wayland(WaylandDisplayHandle::new(ptr)))
            }

            fn raw_window_handle(&self) -> Option<RawWindowHandle> {
                NonNull::new(self.surface as *mut c_void)
                    .map(|ptr| RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr)))
            }
        }

        impl IPlatformRenderSurface for FakeWaylandSurface {
            fn is_ready(&self) -> bool {
                self.display != 0 && self.surface != 0
            }

            fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
                (kind == TypeId::of::<dyn INativePlatformHandleSurface>()).then(|| {
                    let handle: Rc<dyn INativePlatformHandleSurface> = Rc::new(self.clone());
                    Rc::new(handle) as Rc<dyn Any>
                })
            }

            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl INativePlatformHandleSurface for FakeWaylandSurface {
            fn size(&self) -> PixelSize {
                PixelSize::new(1280, 720)
            }

            fn scaling(&self) -> f64 {
                2.0
            }
        }

        assert!(is_supported_window_descriptor(Some("XID")));
        assert!(is_supported_window_descriptor(Some("wl_surface")));
        assert!(!is_supported_window_descriptor(Some("HWND")));

        let wayland_surface = FakeWaylandSurface {
            display: 0x1000_2000,
            surface: 0x3000_4000,
        };
        let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![Arc::new(wayland_surface.clone())];
        assert!(has_window(&surfaces));

        // Pure Wayland session without X11 still resolves a valid Wayland WebGPU surface source.
        let display_without_x11 = WindowDisplay { xlib: None };
        let source = display_without_x11
            .source(&wayland_surface)
            .expect("Wayland surface source should build even without X11");
        match source {
            LinuxSurfaceSource::Wayland(wl) => {
                assert_eq!(wl.chain.sType, WGPUSType_SurfaceSourceWaylandSurface);
                assert_eq!(wl.display as usize, 0x1000_2000);
                assert_eq!(wl.surface as usize, 0x3000_4000);
            }
            LinuxSurfaceSource::Xlib(_) => panic!("expected Wayland surface source, got Xlib"),
        }

        // Missing wl_display handle must be rejected cleanly.
        let missing_display = FakeWaylandSurface {
            display: 0,
            surface: 0x3000_4000,
        };
        let missing_surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![Arc::new(missing_display.clone())];
        assert!(!has_window(&missing_surfaces));
        assert!(display_without_x11.source(&missing_display).is_none());
    }
}
