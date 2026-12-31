//! Direct GPU swapchain presentation for Linux (X11 `XID`), Windows (`HWND`), and Android
//! (`SurfaceView` / `ANativeWindow*`) using `wgpu 31`'s native surface creation, avoiding
//! per-frame CPU framebuffer readback.

use crate::device::{ProGpuEngine, TargetFormat};
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, PresentBlit};
use crate::groups::GroupTree;
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, INativePlatformHandleSurface, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties,
    RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
#[cfg(any(windows, target_os = "android"))]
use std::num::NonZeroIsize;
#[cfg(any(target_os = "linux", target_os = "android"))]
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

#[cfg(target_os = "linux")]
const WINDOW_HANDLE_DESCRIPTORS: &[&str] = &["XID", "wl_surface"];
#[cfg(windows)]
const WINDOW_HANDLE_DESCRIPTORS: &[&str] = &["HWND", "SwapChainPanel"];
#[cfg(target_os = "android")]
const WINDOW_HANDLE_DESCRIPTORS: &[&str] = &["SurfaceView"];

fn native_handle(
    surface: &dyn IPlatformRenderSurface,
) -> Option<Rc<dyn INativePlatformHandleSurface>> {
    let kind = surface.try_get_surface_kind(TypeId::of::<dyn INativePlatformHandleSurface>())?;
    let handle = kind
        .downcast_ref::<Rc<dyn INativePlatformHandleSurface>>()?
        .clone();
    let desc = handle.handle_descriptor()?;
    (WINDOW_HANDLE_DESCRIPTORS.contains(&desc) && handle.handle() != 0).then_some(handle)
}

fn select_window_surface(
    surfaces: &[Arc<dyn IPlatformRenderSurface>],
) -> Option<&Arc<dyn IPlatformRenderSurface>> {
    // FerroUI.Wayland supplies configure-gated window surfaces alongside `WaylandPlatformHandle`.
    // Only bind a raw wgpu surface directly to `wl_surface` when the caller supplied a standalone
    // pre-configured external handle (single handle surface with no framebuffer surface).
    let allow_raw_wayland =
        surfaces.len() == 1 && surfaces.iter().all(|s| s.as_framebuffer_surface().is_none());
    surfaces.iter().find(|surface| {
        let Some(handle) = native_handle(&***surface) else {
            return false;
        };
        if cfg!(target_os = "linux")
            && handle.handle_descriptor() == Some("wl_surface")
            && !allow_raw_wayland
        {
            return false;
        }
        true
    })
}

pub(crate) fn has_window(surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
    select_window_surface(surfaces).is_some()
}

fn scene_fits_window(scene: PixelSize, window: PixelSize) -> bool {
    (scene.width - window.width).abs() <= 1 && (scene.height - window.height).abs() <= 1
}

#[cfg(target_os = "linux")]
struct XlibConnection {
    xlib: x11_dl::xlib::Xlib,
    display: NonNull<x11_dl::xlib::Display>,
}

#[cfg(target_os = "linux")]
impl Drop for XlibConnection {
    fn drop(&mut self) {
        // SAFETY: opened by `WindowDisplay::open()` and closed once after all surfaces drop.
        unsafe { (self.xlib.XCloseDisplay)(self.display.as_ptr()) };
    }
}

#[cfg(target_os = "linux")]
pub(crate) struct WindowDisplay {
    xlib: Option<XlibConnection>,
}

#[cfg(target_os = "linux")]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        let xlib = match x11_dl::xlib::Xlib::open() {
            Ok(xlib) => {
                // SAFETY: null opens the environment's X display; closed once in Drop after surfaces drop.
                NonNull::new(unsafe { (xlib.XOpenDisplay)(std::ptr::null()) })
                    .map(|display| XlibConnection { xlib, display })
            }
            Err(_) => None,
        };
        // Even without an X11 display connection, Wayland (`wl_surface`) carries its own
        // `wl_display` handle, so always allow Linux WindowDisplay construction.
        Some(Rc::new(Self { xlib }))
    }

    fn raw_handles(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<(wgpu::rwh::RawDisplayHandle, wgpu::rwh::RawWindowHandle)> {
        if handle.handle_descriptor() == Some("wl_surface") {
            let display = handle.raw_display_handle()?;
            let window = handle.raw_window_handle()?;
            return Some((display, window));
        }
        let conn = self.xlib.as_ref()?;
        let display_handle = wgpu::rwh::XlibDisplayHandle::new(Some(conn.display.cast()), 0);
        let window_handle = wgpu::rwh::XlibWindowHandle::new(handle.handle() as std::ffi::c_ulong);
        Some((
            wgpu::rwh::RawDisplayHandle::Xlib(display_handle),
            wgpu::rwh::RawWindowHandle::Xlib(window_handle),
        ))
    }
}

#[cfg(target_os = "linux")]
impl Drop for WindowDisplay {
    fn drop(&mut self) {
        self.xlib.take();
    }
}

#[cfg(windows)]
pub(crate) struct WindowDisplay;

#[cfg(windows)]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        Some(Rc::new(Self))
    }

    fn surface_target(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<wgpu::SurfaceTargetUnsafe> {
        let raw = NonZeroIsize::new(handle.handle())?;
        if handle.handle_descriptor() == Some("SwapChainPanel") {
            return Some(wgpu::SurfaceTargetUnsafe::SwapChainPanel(
                raw.get() as *mut std::ffi::c_void,
            ));
        }
        let window_handle = wgpu::rwh::Win32WindowHandle::new(raw);
        Some(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                wgpu::rwh::WindowsDisplayHandle::new(),
            )),
            raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(window_handle),
        })
    }
}

#[cfg(target_os = "android")]
pub(crate) struct WindowDisplay;

#[cfg(target_os = "android")]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        Some(Rc::new(Self))
    }

    fn raw_handles(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<(wgpu::rwh::RawDisplayHandle, wgpu::rwh::RawWindowHandle)> {
        let _ = NonZeroIsize::new(handle.handle())?;
        let ptr = NonNull::new(handle.handle() as *mut std::ffi::c_void)?;
        let window_handle = wgpu::rwh::AndroidNdkWindowHandle::new(ptr);
        Some((
            wgpu::rwh::RawDisplayHandle::Android(wgpu::rwh::AndroidDisplayHandle::new()),
            wgpu::rwh::RawWindowHandle::AndroidNdk(window_handle),
        ))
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
            // finishes releasing the `wgpu::Surface` (`VkSurfaceKHR`) even if Android's UI thread
            // concurrently executes `surfaceDestroyed()`.
            unsafe { ANativeWindow_acquire(ptr) };
            Some(Self(ptr))
        }
    }

    impl Drop for RetainedNativeWindow {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: matches the `ANativeWindow_acquire` performed in `acquire`.
                unsafe { ANativeWindow_release(self.0) };
            }
        }
    }
}

/// Whether window frames are recorded as retained groups (`FERROUI_PROGPU_GROUPS=1`).
fn groups_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FERROUI_PROGPU_GROUPS").is_ok_and(|value| value.trim() == "1"))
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
    available: &[wgpu::TextureFormat],
    hdr: RequestedHdrMode,
) -> Option<(wgpu::TextureFormat, TargetFormat)> {
    match hdr {
        RequestedHdrMode::Hdr10 if available.contains(&wgpu::TextureFormat::Rgb10a2Unorm) => {
            return Some((wgpu::TextureFormat::Rgb10a2Unorm, TargetFormat::Rgb10A2Unorm));
        }
        RequestedHdrMode::ScRgb if available.contains(&wgpu::TextureFormat::Rgba16Float) => {
            return Some((wgpu::TextureFormat::Rgba16Float, TargetFormat::Rgba16Float));
        }
        _ => {}
    }
    if available.contains(&wgpu::TextureFormat::Bgra8Unorm) {
        Some((wgpu::TextureFormat::Bgra8Unorm, TargetFormat::Bgra8))
    } else if available.contains(&wgpu::TextureFormat::Rgba8Unorm) {
        Some((wgpu::TextureFormat::Rgba8Unorm, TargetFormat::Rgba8))
    } else {
        None
    }
}

fn select_present_mode(
    available: &[wgpu::PresentMode],
    override_raw: Option<&str>,
) -> wgpu::PresentMode {
    if let Some(requested) = override_raw
        .map(|s| s.trim().to_ascii_lowercase())
        .and_then(|s| match s.as_str() {
            "fifo" | "vsync" => Some(wgpu::PresentMode::Fifo),
            "fifo_relaxed" | "fiforelaxed" | "adaptive" => Some(wgpu::PresentMode::FifoRelaxed),
            "mailbox" | "triple" => Some(wgpu::PresentMode::Mailbox),
            "immediate" | "tearing" => Some(wgpu::PresentMode::Immediate),
            _ => None,
        })
    {
        if available.contains(&requested) {
            return requested;
        }
    }
    if available.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else if available.contains(&wgpu::PresentMode::FifoRelaxed) {
        wgpu::PresentMode::FifoRelaxed
    } else {
        wgpu::PresentMode::Fifo
    }
}

#[derive(Clone)]
struct SurfaceCaps {
    base_config: wgpu::SurfaceConfiguration,
    target_format: TargetFormat,
    supports_copy_dst: bool,
}

fn query_surface_caps(
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
) -> Option<SurfaceCaps> {
    let capabilities = surface.get_capabilities(adapter);
    let (format, target_format) = select_surface_format(&capabilities.formats, requested_hdr_mode())?;
    let present_mode = select_present_mode(
        &capabilities.present_modes,
        std::env::var("FERROUI_PROGPU_PRESENT_MODE").ok().as_deref(),
    );
    let alpha_mode = if capabilities
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::Opaque)
    {
        wgpu::CompositeAlphaMode::Opaque
    } else {
        capabilities
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto)
    };
    let supports_copy_dst = capabilities.usages.contains(wgpu::TextureUsages::COPY_DST);
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if supports_copy_dst {
        usage |= wgpu::TextureUsages::COPY_DST;
    }
    if capabilities.usages.contains(wgpu::TextureUsages::COPY_SRC) {
        usage |= wgpu::TextureUsages::COPY_SRC;
    }
    let mut base_config = surface.get_default_config(adapter, 1, 1)?;
    base_config.usage = usage;
    base_config.format = format;
    base_config.present_mode = present_mode;
    base_config.desired_maximum_frame_latency = if cfg!(target_os = "android") { 2 } else { 1 };
    base_config.alpha_mode = alpha_mode;
    base_config.view_formats = vec![];
    Some(SurfaceCaps {
        base_config,
        target_format,
        supports_copy_dst,
    })
}

fn build_configuration(caps: &SurfaceCaps, width: u32, height: u32) -> wgpu::SurfaceConfiguration {
    let mut config = caps.base_config.clone();
    config.width = width.max(1);
    config.height = height.max(1);
    config
}

struct SwapChain {
    // Dropped BEFORE `_native_window` so `VkSurfaceKHR` is destroyed while `ANativeWindow` is alive.
    surface: wgpu::Surface<'static>,
    #[cfg(target_os = "android")]
    _native_window: android_native_window::RetainedNativeWindow,
    window_handle: isize,
    caps: SurfaceCaps,
    config: Option<wgpu::SurfaceConfiguration>,
    engine: Option<(wgpu::TextureFormat, Rc<ProGpuEngine>)>,
    reconfigure: bool,
}

struct WindowState {
    gpu: Rc<Gpu>,
    display: Rc<WindowDisplay>,
    swap_chain: RefCell<Option<SwapChain>>,
    tree: RefCell<GroupTree>,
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
        #[cfg(windows)]
        let target = self.display.surface_target(handle)?;
        #[cfg(not(windows))]
        let target = {
            let (raw_display_handle, raw_window_handle) = self.display.raw_handles(handle)?;
            wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(raw_display_handle),
                raw_window_handle,
            }
        };
        // SAFETY: the window/surface handle outlives the render target (or is retained by
        // `native_window` on Android), and `WindowDisplay` outlives `SwapChain` via `WindowState`.
        let surface = match unsafe { self.gpu.device().instance().create_surface_unsafe(target) } {
            Ok(surface) => surface,
            Err(error) => {
                notes::failure(&format!(
                    "ProGPU.Rust could not create a window surface: {error}"
                ));
                return None;
            }
        };
        let Some(caps) = query_surface_caps(&surface, self.gpu.device().adapter()) else {
            notes::failure("the window surface has no BGRA8/RGBA8 unorm format");
            return None;
        };
        Some(SwapChain {
            surface,
            #[cfg(target_os = "android")]
            _native_window: native_window,
            window_handle: raw_handle,
            caps,
            config: None,
            engine: None,
            reconfigure: false,
        })
    }

    /// Ensures the swap chain surface exists and returns its cached `(TargetFormat, supports_copy_dst)`
    /// so `try_create_drawing_context` allocates a format-matched `ProGpuPipelinedLayer` on Frame 1.
    fn ensure_surface_caps(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<(TargetFormat, bool)> {
        let raw_handle = handle.handle();
        if raw_handle == 0 {
            *self.swap_chain.borrow_mut() = None;
            return None;
        }
        let mut slot = self.swap_chain.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|sc| sc.window_handle != raw_handle)
        {
            *slot = None;
        }
        if slot.is_none() {
            *slot = self.create_swap_chain(handle, raw_handle);
        }
        slot.as_ref()
            .map(|sc| (sc.caps.target_format, sc.caps.supports_copy_dst))
    }

    fn configure(&self, swap_chain: &mut SwapChain, width: u32, height: u32) -> bool {
        swap_chain.config = None;
        let config = build_configuration(&swap_chain.caps, width, height);
        let target_format = swap_chain.caps.target_format;
        if swap_chain
            .engine
            .as_ref()
            .is_none_or(|(fmt, _)| *fmt != config.format)
        {
            let engine = match target_format {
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
                TargetFormat::Rgb10A2Unorm | TargetFormat::Rgba16Float => {
                    self.gpu.engine(target_format)
                }
            };
            let Some(engine) = engine else {
                return false;
            };
            swap_chain.engine = Some((config.format, engine));
        }
        swap_chain
            .surface
            .configure(self.gpu.device().device(), &config);
        swap_chain.config = Some(config);
        true
    }

    fn present(
        &self,
        handle: &dyn INativePlatformHandleSurface,
        size: PixelSize,
        recording: &mut crate::gpu::Recording,
    ) {
        if self.disposed.get() || !scene_fits_window(size, handle.size()) {
            return;
        }
        let raw_handle = handle.handle();
        if raw_handle == 0 {
            *self.swap_chain.borrow_mut() = None;
            return;
        }
        let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
        let mut slot = self.swap_chain.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|sc| sc.window_handle != raw_handle)
        {
            *slot = None;
        }
        if slot.is_none() {
            *slot = self.create_swap_chain(handle, raw_handle);
        }
        let Some(swap_chain) = slot.as_mut() else {
            return;
        };
        let stale = swap_chain.config.as_ref().is_none_or(|cfg| {
            cfg.width != width || cfg.height != height || swap_chain.reconfigure
        });
        if stale {
            swap_chain.reconfigure = false;
            if !self.configure(swap_chain, width, height) {
                return;
            }
        }

        for attempt in 0..2 {
            let (frame, suboptimal) = match swap_chain.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => (frame, false),
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated
                    if attempt == 0 =>
                {
                    if !self.configure(swap_chain, width, height) {
                        return;
                    }
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return;
                }
                status => {
                    swap_chain.config = None;
                    notes::failure(&format!("the swap chain of the window failed: {status:?}"));
                    return;
                }
            };
            // On Android Vulkan, SurfaceFlinger / emulator frequently returns `Suboptimal` on
            // every frame when `preTransform != currentTransform`; reconfiguring every frame
            // triggers `vkDeviceWaitIdle` + full swapchain rebuild and collapses throughput.
            #[cfg(not(target_os = "android"))]
            if suboptimal {
                swap_chain.reconfigure = true;
            }
            #[cfg(target_os = "android")]
            let _ = suboptimal;

            let Some((_, engine)) = swap_chain.engine.as_ref() else {
                return;
            };
            let engine = engine.clone();
            let supports_copy_dst = swap_chain.caps.supports_copy_dst;
            let use_groups = groups_on();
            let mut on_present_done: Option<Box<dyn FnOnce()>> = None;
            let mut drawn: Result<(), String> = Ok(());
            let post_blit = if let Some(present_blit) =
                recording.present_blit.take().filter(|_| supports_copy_dst)
            {
                let has_overlay = recording.scene.command_count() > 0;
                match present_blit {
                    PresentBlit::Copy(src_texture, post_blit, copy_done) => {
                        let copy_w = width.min(src_texture.width());
                        let copy_h = height.min(src_texture.height());
                        let needs_clear =
                            width > src_texture.width() || height > src_texture.height();
                        if !has_overlay && !needs_clear {
                            self.gpu.device().copy_texture(
                                src_texture.raw(),
                                &frame.texture,
                                copy_w,
                                copy_h,
                            );
                        } else {
                            let view = frame
                                .texture
                                .create_view(&wgpu::TextureViewDescriptor::default());
                            if needs_clear {
                                self.gpu.device().copy_texture_cleared(
                                    src_texture.raw(),
                                    &frame.texture,
                                    &view,
                                    copy_w,
                                    copy_h,
                                );
                            } else {
                                self.gpu.device().copy_texture(
                                    src_texture.raw(),
                                    &frame.texture,
                                    copy_w,
                                    copy_h,
                                );
                            }
                            if has_overlay {
                                drawn = recording.render(
                                    &engine,
                                    &view,
                                    Some(&frame.texture),
                                    width,
                                    height,
                                    true,
                                );
                            }
                        }
                        on_present_done = Some(copy_done);
                        Some(post_blit)
                    }
                    PresentBlit::RenderAndCopy(src_w, src_h, render_and_copy) => {
                        let needs_clear = width > src_w || height > src_h;
                        if !has_overlay && !needs_clear {
                            on_present_done = Some(render_and_copy(
                                frame.texture.clone(),
                                None,
                                width,
                                height,
                            ));
                        } else {
                            let view = frame
                                .texture
                                .create_view(&wgpu::TextureViewDescriptor::default());
                            let view_for_overlay = has_overlay.then(|| {
                                frame
                                    .texture
                                    .create_view(&wgpu::TextureViewDescriptor::default())
                            });
                            on_present_done = Some(render_and_copy(
                                frame.texture.clone(),
                                Some(view),
                                width,
                                height,
                            ));
                            if let Some(overlay_view) = view_for_overlay {
                                drawn = recording.render(
                                    &engine,
                                    &overlay_view,
                                    Some(&frame.texture),
                                    width,
                                    height,
                                    true,
                                );
                            }
                        }
                        None
                    }
                }
            } else {
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                drawn = if use_groups {
                    recording.render_whole(
                        &engine,
                        &view,
                        Some(&frame.texture),
                        width,
                        height,
                        &mut self.tree.borrow_mut(),
                    )
                } else {
                    recording.render(&engine, &view, Some(&frame.texture), width, height, false)
                };
                None
            };
            if let Some(post_blit) = post_blit {
                post_blit();
            }
            if let Err(error) = drawn {
                notes::failure(&format!("a frame of a window was not drawn: {error}"));
            } else {
                self.gpu.device().queue().present(frame);
            }
            if let Some(done) = on_present_done {
                done();
            }
            return;
        }
    }
}

pub(crate) struct WindowRenderTarget {
    state: Rc<WindowState>,
    platform_surface: Arc<dyn IPlatformRenderSurface>,
    scene: Rc<RefCell<Option<SceneBuilder>>>,
    frame_target_scaling: Rc<Cell<f64>>,
}

impl WindowRenderTarget {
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

    fn create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        match self.try_create_drawing_context(scene_info) {
            Ok(context) => context,
            Err(error) => {
                notes::failure(&format!("a frame of a window was not begun: {error}"));
                (
                    Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)),
                    RenderTargetDrawingContextProperties::default(),
                )
            }
        }
    }

    fn try_create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError>
    {
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(scene_info.scaling);
        }
        if self.state.disposed.get() {
            return Err(RenderTargetCorruptedError::new_with_message(
                "The render target of the window was disposed.",
            )
            .into());
        }
        let Some(handle) = native_handle(&*self.platform_surface) else {
            return Err(RenderTargetNotReadyError::new_with_message(
                "The surface of the window has no handle.",
            )
            .into());
        };
        let size = handle.size();
        if size.width <= 0 || size.height <= 0 || !scene_fits_window(scene_info.size, size) {
            return Err(RenderTargetNotReadyError::new().into());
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
        Ok((
            Box::new(context),
            RenderTargetDrawingContextProperties {
                previous_frame_is_retained: false,
            },
        ))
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
    fn hdr_mode_parsing_and_surface_format_fallback() {
        assert_eq!(parse_hdr_mode(None), RequestedHdrMode::Sdr);
        assert_eq!(parse_hdr_mode(Some("sdr")), RequestedHdrMode::Sdr);
        assert_eq!(parse_hdr_mode(Some("HDR10")), RequestedHdrMode::Hdr10);
        assert_eq!(parse_hdr_mode(Some("pq")), RequestedHdrMode::Hdr10);
        assert_eq!(parse_hdr_mode(Some("scRGB")), RequestedHdrMode::ScRgb);
        assert_eq!(parse_hdr_mode(Some("fp16")), RequestedHdrMode::ScRgb);

        let all = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgb10a2Unorm,
            wgpu::TextureFormat::Rgba16Float,
        ];
        assert_eq!(
            select_surface_format(&all, RequestedHdrMode::Sdr),
            Some((wgpu::TextureFormat::Bgra8Unorm, TargetFormat::Bgra8))
        );
        assert_eq!(
            select_surface_format(&all, RequestedHdrMode::Hdr10),
            Some((wgpu::TextureFormat::Rgb10a2Unorm, TargetFormat::Rgb10A2Unorm))
        );
        assert_eq!(
            select_surface_format(&all, RequestedHdrMode::ScRgb),
            Some((wgpu::TextureFormat::Rgba16Float, TargetFormat::Rgba16Float))
        );

        // Safe SDR fallback when HDR format is absent from surface capabilities.
        let sdr_only = [wgpu::TextureFormat::Rgba8Unorm];
        assert_eq!(
            select_surface_format(&sdr_only, RequestedHdrMode::Hdr10),
            Some((wgpu::TextureFormat::Rgba8Unorm, TargetFormat::Rgba8))
        );
        assert_eq!(
            select_surface_format(&sdr_only, RequestedHdrMode::ScRgb),
            Some((wgpu::TextureFormat::Rgba8Unorm, TargetFormat::Rgba8))
        );
    }

    #[test]
    fn present_mode_selection_honors_supported_override_and_defaults() {
        let modes = [
            wgpu::PresentMode::Fifo,
            wgpu::PresentMode::FifoRelaxed,
            wgpu::PresentMode::Mailbox,
        ];
        assert_eq!(select_present_mode(&modes, None), wgpu::PresentMode::Mailbox);
        assert_eq!(
            select_present_mode(&modes, Some("fifo")),
            wgpu::PresentMode::Fifo
        );
        assert_eq!(
            select_present_mode(&modes, Some("fifo_relaxed")),
            wgpu::PresentMode::FifoRelaxed
        );
        // Unsupported override falls back cleanly to default preference.
        assert_eq!(
            select_present_mode(&modes, Some("immediate")),
            wgpu::PresentMode::Mailbox
        );
    }
}
